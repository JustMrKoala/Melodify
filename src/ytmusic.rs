//! YouTube Music search through the same internal API its website uses. It
//! returns official songs with their real artist, album and length, and
//! artist pages with their popular songs. Downloads still go through yt-dlp.

use crate::ytdlp::SearchResult;
use serde_json::{json, Value};
use std::time::Duration;

const SONGS: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA==";
const ARTISTS: &str = "EgWKAQIgAWoKEAkQChAFEAMQBA==";

#[derive(Clone, Debug, Default)]
pub struct Artist {
    pub id: String,
    pub name: String,
    /// "118M monthly audience" and the like
    pub audience: String,
    pub thumbnail: String,
}

#[derive(Clone, Debug, Default)]
pub struct ArtistPage {
    pub artist: Artist,
    pub songs: Vec<SearchResult>,
}

fn call(endpoint: &str, mut body: Value) -> Result<Value, String> {
    body["context"] = json!({ "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20241127.01.00", "hl": "en", "gl": "US" } });
    let resp = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(12))
        .build()
        .post(&format!("https://music.youtube.com/youtubei/v1/{endpoint}?prettyPrint=false"))
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .set("Origin", "https://music.youtube.com")
        .send_json(body)
        .map_err(|e| format!("YouTube Music: {e}"))?;
    resp.into_json().map_err(|e| format!("YouTube Music: {e}"))
}

fn text(v: &Value) -> String {
    v.get("runs")
        .and_then(|r| r.as_array())
        .map(|r| r.iter().filter_map(|x| x.get("text").and_then(|t| t.as_str())).collect())
        .unwrap_or_default()
}

fn page_type(run: &Value) -> &str {
    run.pointer("/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
        .and_then(|p| p.as_str())
        .unwrap_or("")
}

fn browse_id(run: &Value) -> Option<String> {
    run.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(|b| b.as_str()).map(str::to_string)
}

/// Largest thumbnail, asked for at 544 px for the square covers.
fn thumbnail(v: &Value) -> String {
    let list = v
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .or_else(|| v.pointer("/thumbnail/croppedSquareThumbnailRenderer/thumbnail/thumbnails"))
        .and_then(|t| t.as_array());
    let url = list.and_then(|l| l.last()).and_then(|t| t.get("url")).and_then(|u| u.as_str()).unwrap_or("");
    match url.rfind('=') {
        Some(i) if url.contains("googleusercontent") && url[i + 1..].starts_with('w') => format!("{}=w544-h544-l90-rj", &url[..i]),
        _ => url.to_string(),
    }
}

fn parse_duration(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    parts.iter().try_fold(0.0, |acc, p| p.parse::<u32>().ok().map(|n| acc * 60.0 + n as f64))
}

/// "1.3B plays" becomes 1_300_000_000.
fn parse_count(s: &str) -> Option<u64> {
    let word = s.split_whitespace().next()?;
    let (num, mult) = match word.chars().last()? {
        'K' => (&word[..word.len() - 1], 1e3),
        'M' => (&word[..word.len() - 1], 1e6),
        'B' => (&word[..word.len() - 1], 1e9),
        _ => (word, 1.0),
    };
    let n: f64 = num.replace(',', "").parse().ok()?;
    Some((n * mult) as u64)
}

fn columns(item: &Value) -> Vec<&Value> {
    item.get("flexColumns")
        .and_then(|c| c.as_array())
        .map(|c| c.iter().filter_map(|x| x.pointer("/musicResponsiveListItemFlexColumnRenderer/text")).collect())
        .unwrap_or_default()
}

/// The right hand columns (playlists put the length there).
fn fixed_columns(item: &Value) -> Vec<&Value> {
    item.get("fixedColumns")
        .and_then(|c| c.as_array())
        .map(|c| c.iter().filter_map(|x| x.pointer("/musicResponsiveListItemFixedColumnRenderer/text")).collect())
        .unwrap_or_default()
}

/// One row of a song list (search results or an artist's top songs).
fn parse_song(item: &Value) -> Option<SearchResult> {
    let id = item
        .pointer("/playlistItemData/videoId")
        .or_else(|| item.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
        .and_then(|v| v.as_str())?
        .to_string();
    let cols = columns(item);
    let title = text(cols.first()?);
    let mut artists: Vec<String> = Vec::new();
    let mut artist_id = None;
    let mut album = None;
    let mut duration = 0.0;
    let mut views = None;
    for col in cols.iter().skip(1) {
        let runs = col.get("runs").and_then(|r| r.as_array()).cloned().unwrap_or_default();
        for run in &runs {
            let t = run.get("text").and_then(|t| t.as_str()).unwrap_or("").trim();
            match page_type(run) {
                "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" => {
                    if artist_id.is_none() {
                        artist_id = browse_id(run);
                    }
                    artists.push(t.to_string());
                }
                "MUSIC_PAGE_TYPE_ALBUM" => album = Some(t.to_string()),
                _ => {
                    if let Some(d) = parse_duration(t) {
                        duration = d;
                    } else if t.ends_with("plays") || t.ends_with("views") {
                        views = parse_count(t);
                    }
                }
            }
        }
        // artists without a page are plain text in front of the first dot
        if artists.is_empty() {
            if let Some(first) = runs.first().and_then(|r| r.get("text")).and_then(|t| t.as_str()) {
                let first = first.trim();
                if !first.is_empty() && first != "Song" && first != "Video" && parse_duration(first).is_none() && !first.ends_with("plays") {
                    artists.push(first.to_string());
                }
            }
        }
    }
    if duration == 0.0 {
        duration = fixed_columns(item).iter().find_map(|c| parse_duration(&text(c))).unwrap_or(0.0);
    }
    let artist = artists.join(", ");
    if title.is_empty() || artist.is_empty() {
        return None;
    }
    let cover = thumbnail(item);
    Some(SearchResult {
        thumbnail: if cover.is_empty() { format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg") } else { cover.clone() },
        cover: (!cover.is_empty()).then_some(cover),
        channel: artist.clone(),
        artist: Some(artist),
        artist_id,
        album,
        duration,
        views,
        id,
        title,
    })
}

fn shelves(v: &Value) -> Vec<&Value> {
    let list = v
        .pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .or_else(|| v.pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents"))
        .or_else(|| v.pointer("/contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer/contents"))
        .and_then(|c| c.as_array());
    list.map(|l| l.iter().filter_map(|s| s.get("musicShelfRenderer").or_else(|| s.get("musicPlaylistShelfRenderer"))).collect())
        .unwrap_or_default()
}

fn shelf_items(shelf: &Value) -> impl Iterator<Item = &Value> {
    shelf
        .get("contents")
        .and_then(|c| c.as_array())
        .into_iter()
        .flatten()
        .filter_map(|i| i.get("musicResponsiveListItemRenderer"))
}

/// Official songs for a query, best match first.
pub fn search_songs(query: &str) -> Result<Vec<SearchResult>, String> {
    let v = call("search", json!({ "query": query, "params": SONGS }))?;
    Ok(shelves(&v).into_iter().flat_map(shelf_items).filter_map(parse_song).collect())
}

pub fn search_artists(query: &str) -> Result<Vec<Artist>, String> {
    let v = call("search", json!({ "query": query, "params": ARTISTS }))?;
    Ok(shelves(&v)
        .into_iter()
        .flat_map(shelf_items)
        .filter_map(|item| {
            let id = item.pointer("/navigationEndpoint/browseEndpoint/browseId")?.as_str()?.to_string();
            let cols = columns(item);
            let name = text(cols.first()?);
            let sub = cols.get(1).map(|c| text(c)).unwrap_or_default();
            let audience = sub.split(" \u{2022} ").nth(1).unwrap_or("").to_string();
            Some(Artist { id, name, audience, thumbnail: thumbnail(item) })
        })
        .collect())
}

/// Lower case letters and digits only, for comparing names.
pub fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Finds an artist by name and collects their popular songs: the top songs
/// from their page first, then more of their songs from a search.
pub fn artist_page(name: &str) -> Result<ArtistPage, String> {
    let found = search_artists(name)?;
    let key = norm(name);
    let mut artist = found
        .iter()
        .find(|a| norm(&a.name) == key)
        .or_else(|| found.first())
        .cloned()
        .ok_or_else(|| format!("No artist called \"{name}\" on YouTube Music"))?;

    let mut songs: Vec<SearchResult> = Vec::new();
    if let Ok(page) = call("browse", json!({ "browseId": artist.id })) {
        if let Some(h) = page.get("header").and_then(|h| h.as_object()).and_then(|h| h.values().next()) {
            let listeners = text(h.get("monthlyListenerCount").unwrap_or(&Value::Null));
            if !listeners.is_empty() {
                artist.audience = listeners;
            }
        }
        let top = shelves(&page).into_iter().next();
        // the shelf title links to the full "Top songs" list, sorted by plays
        let full = top
            .and_then(|t| t.pointer("/title/runs/0/navigationEndpoint/browseEndpoint/browseId"))
            .and_then(|b| b.as_str())
            .and_then(|b| call("browse", json!({ "browseId": b })).ok());
        match &full {
            Some(list) => songs.extend(shelves(list).into_iter().flat_map(shelf_items).filter_map(parse_song)),
            None => songs.extend(top.into_iter().flat_map(shelf_items).filter_map(parse_song)),
        }
    }
    let akey = norm(&artist.name);
    if songs.len() < 10 {
        let more = search_songs(&artist.name).unwrap_or_default();
        songs.extend(more.into_iter().filter(|s| {
            s.artist_id.as_deref() == Some(artist.id.as_str()) || s.artist.as_deref().is_some_and(|a| norm(a).contains(&akey))
        }));
    }
    // one entry per song: the same track exists as single and album version
    let mut seen = std::collections::HashSet::new();
    songs.retain(|s| seen.insert(norm(&s.title)) && !s.title.to_lowercase().contains("instrumental"));
    songs.truncate(30);
    Ok(ArtistPage { artist, songs })
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_and_times() {
        assert_eq!(super::parse_count("1.3B plays"), Some(1_300_000_000));
        assert_eq!(super::parse_count("82 plays"), Some(82));
        assert_eq!(super::parse_duration("4:14"), Some(254.0));
        assert_eq!(super::parse_duration("1:02:03"), Some(3723.0));
        assert_eq!(super::parse_duration("AM"), None);
    }

    #[test]
    #[ignore]
    fn online_music_search() {
        let songs = super::search_songs("505 arctic monkeys").expect("songs");
        for s in songs.iter().take(6) {
            println!("{} | {} | {:?} | {:?} | {} | {:?}", s.id, s.title, s.artist, s.album, s.duration, s.views);
        }
        assert_eq!(songs[0].artist.as_deref(), Some("Arctic Monkeys"));
        let page = super::artist_page("arctic monkeys").expect("artist");
        println!("{} ({}) {}", page.artist.name, page.artist.audience, page.artist.thumbnail);
        for s in &page.songs {
            println!("  {} | {:?} | {}", s.title, s.album, s.duration);
        }
        assert!(page.songs.len() >= 5);
    }
}

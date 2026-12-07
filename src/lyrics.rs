//! Synced and plain lyrics from lrclib.net, cached on disk.

use crate::paths::paths;
use crossbeam_channel::{unbounded, Receiver, Sender};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Lyrics {
    pub plain: Option<String>,
    pub synced: Vec<(f64, String)>,
    pub instrumental: bool,
}

impl Lyrics {
    pub fn is_empty(&self) -> bool {
        self.plain.as_deref().map_or(true, |p| p.trim().is_empty()) && self.synced.is_empty() && !self.instrumental
    }

    /// Index of the synced line active at `t` seconds.
    pub fn line_at(&self, t: f64) -> Option<usize> {
        if self.synced.is_empty() || t < self.synced[0].0 {
            return None;
        }
        Some(self.synced.partition_point(|(s, _)| *s <= t).saturating_sub(1))
    }
}

#[derive(Serialize, Deserialize)]
struct CacheEntry {
    found: bool,
    lyrics: Lyrics,
}

#[derive(Clone)]
pub enum LyricsState {
    Loading,
    Found(Lyrics),
    NotFound,
    Error(String),
}

pub struct Request {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration: f64,
    pub force: bool,
}

pub struct LyricsService {
    tx: Sender<Request>,
    pub rx: Receiver<(String, LyricsState)>,
}

impl LyricsService {
    pub fn new(ctx: eframe::egui::Context) -> Self {
        let (tx, req_rx) = unbounded::<Request>();
        let (res_tx, rx) = unbounded();
        std::thread::Builder::new()
            .name("lyrics".into())
            .spawn(move || {
                for r in req_rx {
                    let state = resolve(&r);
                    let _ = res_tx.send((r.id, state));
                    ctx.request_repaint();
                }
            })
            .expect("lyrics thread");
        Self { tx, rx }
    }

    pub fn request(&self, r: Request) {
        let _ = self.tx.send(r);
    }
}

fn cache_path(id: &str) -> std::path::PathBuf {
    let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    paths().lyrics.join(format!("{safe}.json"))
}

/// Fetches lyrics for songs that have none on disk yet, slowly and in the
/// background, so they also show without internet later. Songs where the
/// lookup failed (no connection) are tried again on the next start.
pub fn backfill(songs: Vec<(String, String, String, f64)>) {
    let todo: Vec<_> = songs.into_iter().filter(|(id, ..)| !cache_path(id).exists()).collect();
    if todo.is_empty() {
        return;
    }
    std::thread::Builder::new()
        .name("lyrics-backfill".into())
        .spawn(move || {
            // let the start up settle first
            std::thread::sleep(Duration::from_secs(15));
            let mut errors = 0;
            for (id, title, artist, duration) in todo {
                if cache_path(&id).exists() {
                    continue;
                }
                if let LyricsState::Error(_) = resolve(&Request { id, title, artist, duration, force: false }) {
                    errors += 1;
                    if errors >= 3 {
                        // offline: stop and try again next time
                        return;
                    }
                }
                std::thread::sleep(Duration::from_millis(700));
            }
        })
        .ok();
}

pub fn save_custom(id: &str, lyrics: &Lyrics) {
    let entry = CacheEntry { found: true, lyrics: lyrics.clone() };
    if let Ok(s) = serde_json::to_string(&entry) {
        let _ = std::fs::write(cache_path(id), s);
    }
}

fn resolve(r: &Request) -> LyricsState {
    let path = cache_path(&r.id);
    if !r.force {
        if let Some(entry) = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<CacheEntry>(&s).ok()) {
            return if entry.found { LyricsState::Found(entry.lyrics) } else { LyricsState::NotFound };
        }
    }
    match fetch(&r.title, &r.artist, r.duration) {
        Ok(res) => {
            let entry = CacheEntry { found: res.is_some(), lyrics: res.clone().unwrap_or_default() };
            if let Ok(s) = serde_json::to_string(&entry) {
                let _ = std::fs::write(&path, s);
            }
            match res {
                Some(l) => LyricsState::Found(l),
                None => LyricsState::NotFound,
            }
        }
        Err(e) => LyricsState::Error(e),
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .user_agent("Melodify/2.0")
        .build()
}

fn from_json(v: &serde_json::Value) -> Lyrics {
    let plain = v.get("plainLyrics").and_then(|p| p.as_str()).map(str::to_string).filter(|s| !s.trim().is_empty());
    let synced = v.get("syncedLyrics").and_then(|p| p.as_str()).map(parse_lrc).unwrap_or_default();
    let instrumental = v.get("instrumental").and_then(|p| p.as_bool()).unwrap_or(false);
    Lyrics { plain, synced, instrumental }
}

pub fn fetch(title: &str, artist: &str, duration: f64) -> Result<Option<Lyrics>, String> {
    let a = agent();
    let enc = |s: &str| urlencoding::encode(s).into_owned();

    // 1. exact lookup
    let mut url = format!(
        "https://lrclib.net/api/get?track_name={}&artist_name={}",
        enc(title),
        enc(artist)
    );
    if duration > 0.0 {
        url.push_str(&format!("&duration={}", duration.round() as i64));
    }
    match a.get(&url).call() {
        Ok(resp) => {
            let v: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
            let l = from_json(&v);
            if !l.is_empty() {
                return Ok(Some(l));
            }
        }
        Err(ureq::Error::Status(_, _)) => {}
        Err(e) => return Err(e.to_string()),
    }

    // 2. search, prefer synced results with a close duration
    let queries = [
        format!("https://lrclib.net/api/search?track_name={}&artist_name={}", enc(title), enc(artist)),
        format!("https://lrclib.net/api/search?q={}", enc(&format!("{artist} {title}"))),
        format!("https://lrclib.net/api/search?track_name={}", enc(title)),
    ];
    for q in queries {
        let Ok(resp) = a.get(&q).call() else { continue };
        let Ok(arr) = resp.into_json::<Vec<serde_json::Value>>() else { continue };
        let mut best: Option<(i64, Lyrics)> = None;
        for v in arr.iter().take(15) {
            let l = from_json(v);
            if l.is_empty() {
                continue;
            }
            let d = v.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0);
            let mut score = 0i64;
            if !l.synced.is_empty() {
                score += 50;
            }
            if duration > 0.0 && d > 0.0 {
                score -= ((d - duration).abs() as i64).min(60);
                if (d - duration).abs() > 20.0 {
                    score -= 40;
                }
            }
            if best.as_ref().map_or(true, |(b, _)| score > *b) {
                best = Some((score, l));
            }
        }
        if let Some((score, l)) = best {
            if score > -40 {
                return Ok(Some(l));
            }
        }
    }
    Ok(None)
}

/// Parses `[mm:ss.xx] text` lines. Supports several timestamps per line.
pub fn parse_lrc(s: &str) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for line in s.lines() {
        let mut rest = line.trim();
        let mut stamps = Vec::new();
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else { break };
            let tag = &rest[1..end];
            rest = &rest[end + 1..];
            if let Some((m, sec)) = tag.split_once(':') {
                if let (Ok(m), Ok(sec)) = (m.trim().parse::<f64>(), sec.trim().parse::<f64>()) {
                    stamps.push(m * 60.0 + sec);
                }
            }
        }
        for t in stamps {
            out.push((t, rest.trim().to_string()));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lrc() {
        let l = parse_lrc("[00:01.50] hello\n[00:03.00][00:10.00] again\n");
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].1, "hello");
        let ly = Lyrics { synced: l, ..Default::default() };
        assert_eq!(ly.line_at(0.5), None);
        assert_eq!(ly.line_at(2.0), Some(0));
        assert_eq!(ly.line_at(11.0), Some(2));
    }
}

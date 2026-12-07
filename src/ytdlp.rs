//! Thin wrapper around the `yt-dlp` and `ffmpeg` executables.

use crate::util::hidden_command;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct SearchResult {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration: f64,
    pub thumbnail: String,
    pub views: Option<u64>,
    /// Set for official songs from YouTube Music: the real artist and album.
    pub artist: Option<String>,
    pub artist_id: Option<String>,
    pub album: Option<String>,
    /// Square album cover (official songs only).
    pub cover: Option<String>,
}

impl SearchResult {
    /// An official release (from YouTube Music) rather than an upload by anyone.
    pub fn is_official(&self) -> bool {
        self.artist.is_some()
    }

    pub fn url(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.id)
    }
}

fn which(name: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) { &["exe", "cmd", "bat"] } else { &[""] };
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for ext in exts {
            let mut p = dir.join(name);
            if !ext.is_empty() {
                p.set_extension(ext);
            }
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn candidates(name: &str) -> Vec<PathBuf> {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let mut v = Vec::new();
    if let Ok(cur) = std::env::current_exe() {
        if let Some(dir) = cur.parent() {
            v.push(dir.join(&exe));
            v.push(dir.join("bin").join(&exe));
        }
    }
    v.push(crate::paths::paths().root.join("bin").join(&exe));
    if let Some(home) = dirs::home_dir() {
        v.push(home.join("scoop").join("shims").join(&exe));
    }
    v
}

pub fn find_tool(name: &str, override_path: &str) -> Option<PathBuf> {
    if !override_path.trim().is_empty() {
        let p = PathBuf::from(override_path.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(p) = which(name) {
        return Some(p);
    }
    candidates(name).into_iter().find(|p| p.is_file())
}

pub fn version(bin: &Path) -> Option<String> {
    let out = hidden_command(bin).arg("--version").output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.lines().next().map(|l| l.trim().to_string())
}

fn parse_entry(e: &Value) -> Option<SearchResult> {
    let id = e.get("id")?.as_str()?.to_string();
    if id.len() != 11 {
        // channels and playlists inside results are skipped
        return None;
    }
    let title = e.get("title").and_then(|t| t.as_str()).unwrap_or("Unknown").to_string();
    if title == "[Private video]" || title == "[Deleted video]" {
        return None;
    }
    let channel = e
        .get("channel")
        .or_else(|| e.get("uploader"))
        .and_then(|c| c.as_str())
        .unwrap_or("Unknown")
        .to_string();
    Some(SearchResult {
        thumbnail: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
        duration: e.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0),
        views: e.get("view_count").and_then(|d| d.as_u64()),
        id,
        title,
        channel,
        ..Default::default()
    })
}

fn run_json(bin: &Path, target: &str) -> Result<Value, String> {
    let out = hidden_command(bin)
        .args(["--flat-playlist", "-J", "--no-warnings", "--ignore-errors"])
        .arg(target)
        .output()
        .map_err(|e| format!("Could not start yt-dlp: {e}"))?;
    if out.stdout.is_empty() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err.lines().rev().find(|l| l.contains("ERROR")).unwrap_or(err.trim());
        return Err(if line.is_empty() { "yt-dlp returned nothing".into() } else { line.to_string() });
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("Bad yt-dlp output: {e}"))
}

pub fn search(bin: &Path, query: &str, n: usize) -> Result<Vec<SearchResult>, String> {
    let v = run_json(bin, &format!("ytsearch{n}:{query}"))?;
    Ok(v.get("entries")
        .and_then(|e| e.as_array())
        .map(|a| a.iter().filter_map(parse_entry).collect())
        .unwrap_or_default())
}

pub fn looks_like_url(s: &str) -> bool {
    let s = s.trim();
    s.starts_with("http://") || s.starts_with("https://") || s.starts_with("www.") || s.starts_with("youtu")
}

/// Resolves a pasted URL. Works for single videos and whole playlists.
pub fn resolve_url(bin: &Path, url: &str) -> Result<(String, Vec<SearchResult>), String> {
    let v = run_json(bin, url.trim())?;
    if let Some(entries) = v.get("entries").and_then(|e| e.as_array()) {
        let title = v.get("title").and_then(|t| t.as_str()).unwrap_or("Playlist").to_string();
        Ok((title, entries.iter().filter_map(parse_entry).collect()))
    } else {
        let r = parse_entry(&v).ok_or("That link is not a playable video")?;
        Ok((r.title.clone(), vec![r]))
    }
}

/// Words that mark a remake of a song rather than the song itself.
const REMAKES: [&str; 14] = [
    "slowed", "sped up", "speed up", "nightcore", "reverb", "8d", "karaoke", "cover", "instrumental", "piano version",
    "1 hour", "tiktok", "bass boosted", "lofi",
];

/// Orders official songs: the ones that match the search come first, and
/// remakes (slowed, nightcore, covers) only when the search asks for them.
pub fn rank_songs(mut songs: Vec<SearchResult>, query: &str) -> Vec<SearchResult> {
    let q = query.to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let asks_remake = REMAKES.iter().any(|b| q.contains(b));
    let score = |i: usize, r: &SearchResult| -> i64 {
        let t = r.title.to_lowercase();
        let a = r.artist.as_deref().unwrap_or("").to_lowercase();
        let mut s = words.iter().filter(|w| t.contains(*w) || a.contains(*w)).count() as i64 * 10;
        let remake = REMAKES.iter().any(|b| t.contains(b) || a.contains(b));
        if remake && !asks_remake {
            s -= 60;
        }
        // plays settle near ties: a billion plays is worth about one word
        s += r.views.map_or(0, |v| ((v.max(1) as f64).log10() as i64).min(10));
        s - i as i64 * 2
    };
    let mut scored: Vec<(i64, SearchResult)> = songs.drain(..).enumerate().map(|(i, r)| (score(i, &r), r)).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, r)| r).collect()
}

/// Scores how likely a result is the "real" song for a query.
pub fn best_match(results: &[SearchResult], query: &str) -> Option<usize> {
    let q = query.to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut best: Option<(usize, i32)> = None;
    for (i, r) in results.iter().take(8).enumerate() {
        let t = r.title.to_lowercase();
        let c = r.channel.to_lowercase();
        let mut s = 0i32;
        s += words.iter().filter(|w| t.contains(*w) || c.contains(*w)).count() as i32 * 10;
        if c.ends_with(" - topic") {
            s += 25;
        }
        if c.contains("vevo") || t.contains("official audio") {
            s += 18;
        }
        if t.contains("official") {
            s += 8;
        }
        for bad in REMAKES.iter().copied().chain(["reaction", "tutorial"]) {
            if t.contains(bad) && !q.contains(bad) {
                s -= 30;
            }
        }
        if r.duration > 600.0 {
            s -= 20;
        }
        s -= i as i32 * 3;
        if best.map_or(true, |(_, b)| s > b) {
            best = Some((i, s));
        }
    }
    best.map(|(i, _)| i)
}

/// Builds the download command. Output lines starting with `MDLP ` carry
/// progress, `MDLF ` carries the final file path.
pub fn download_command(
    bin: &Path,
    ffmpeg: Option<&Path>,
    url: &str,
    out_dir: &Path,
    format: crate::library::AudioFormat,
) -> std::process::Command {
    use crate::library::AudioFormat;
    let mut cmd = hidden_command(bin);
    cmd.args([
        "--no-playlist",
        "--newline",
        "--progress",
        "--no-warnings",
        "--no-mtime",
        "--windows-filenames",
        "--progress-template",
        "download:MDLP %(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s",
        "--print",
        "after_move:MDLF %(filepath)s",
    ]);
    cmd.arg("-o").arg(out_dir.join("%(title).90B [%(id)s].%(ext)s"));
    match (ffmpeg, format) {
        (Some(ff), AudioFormat::Mp3) => {
            cmd.args(["-f", "bestaudio/best", "-x", "--audio-format", "mp3", "--audio-quality", "0"]);
            cmd.arg("--ffmpeg-location").arg(ff);
        }
        (Some(ff), AudioFormat::M4a) => {
            cmd.args(["-f", "bestaudio[ext=m4a]/bestaudio/best", "-x", "--audio-format", "m4a"]);
            cmd.arg("--ffmpeg-location").arg(ff);
        }
        (Some(ff), AudioFormat::Original) => {
            // m4a plays natively; anything else (opus/webm) is converted.
            cmd.args(["-f", "bestaudio[ext=m4a]/bestaudio/best", "-x", "--audio-format", "m4a"]);
            cmd.arg("--ffmpeg-location").arg(ff);
        }
        (None, _) => {
            cmd.args(["-f", "bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/bestaudio[ext=mp3]/bestaudio"]);
        }
    }
    cmd.arg(url);
    cmd
}

pub fn parse_progress(line: &str) -> Option<(f32, String, String)> {
    let rest = line.trim().strip_prefix("MDLP")?.trim();
    let mut parts = rest.split('|');
    let pct = parts.next()?.trim().trim_end_matches('%').trim().parse::<f32>().ok()?;
    let speed = parts.next().unwrap_or("").trim().to_string();
    let eta = parts.next().unwrap_or("").trim().to_string();
    Some((pct / 100.0, speed, eta))
}

/// Runs `yt-dlp -U`. Returns the output text.
pub fn self_update(bin: &Path) -> String {
    match hidden_command(bin).arg("-U").output() {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).to_string();
            s.push_str(&String::from_utf8_lossy(&o.stderr));
            s.lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("Done").to_string()
        }
        Err(e) => e.to_string(),
    }
}

/// Re-encodes a file to a small mono MP3 (for rarely played songs).
pub fn compress(ffmpeg: &Path, file: &Path) -> Result<PathBuf, String> {
    let out = file.with_extension("small.mp3");
    let status = hidden_command(ffmpeg)
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(file)
        .args(["-vn", "-ar", "32000", "-ac", "1", "-b:a", "80k"])
        .arg(&out)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        let _ = std::fs::remove_file(&out);
        return Err("ffmpeg failed".into());
    }
    let final_path = file.with_extension("mp3");
    if file != final_path {
        let _ = std::fs::remove_file(file);
    }
    std::fs::rename(&out, &final_path).map_err(|e| e.to_string())?;
    Ok(final_path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn remakes_go_down() {
        let song = |t: &str, a: &str, v: u64| super::SearchResult { title: t.into(), artist: Some(a.into()), views: Some(v), ..Default::default() };
        let r = super::rank_songs(
            vec![song("505 (slowed + reverb)", "someone", 4_500), song("505", "Arctic Monkeys", 1_300_000_000), song("Arabella", "Arctic Monkeys", 300_000_000)],
            "505",
        );
        assert_eq!(r[0].title, "505");
        assert_eq!(r[2].title, "505 (slowed + reverb)");
        let r = super::rank_songs(vec![song("505", "Arctic Monkeys", 1), song("505 (slowed + reverb)", "x", 1)], "505 slowed");
        assert_eq!(r[0].title, "505 (slowed + reverb)");
    }

    #[test]
    #[ignore]
    fn online_search_and_lyrics() {
        let bin = super::find_tool("yt-dlp", "").expect("yt-dlp");
        let r = super::search(&bin, "Daft Punk Get Lucky", 5).expect("search");
        for x in &r {
            println!("{} | {} | {} | {}s", x.id, x.title, x.channel, x.duration);
        }
        println!("best: {:?}", super::best_match(&r, "Daft Punk Get Lucky").map(|i| &r[i].title));
        assert!(!r.is_empty());
        let l = crate::lyrics::fetch("Get Lucky", "Daft Punk", 248.0).expect("lyrics").expect("found");
        println!("synced lines: {}, first: {:?}", l.synced.len(), l.synced.first());
        assert!(!l.synced.is_empty());
    }
}

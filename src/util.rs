//! Small helpers shared across the app.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::process::Command;

/// Formats seconds as `m:ss` or `h:mm:ss`.
pub fn fmt_time(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "0:00".into();
    }
    let total = secs.floor() as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Long human readable duration, for stats ("3 h 12 min").
pub fn fmt_long(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    let (d, h, m) = (total / 86400, (total % 86400) / 3600, (total % 3600) / 60);
    if d > 0 {
        format!("{d} d {h} h")
    } else if h > 0 {
        format!("{h} h {m} min")
    } else {
        format!("{m} min")
    }
}

pub fn hash_str(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

const NOISE: &[&str] = &[
    "official", "video", "audio", "lyric", "visualizer", "visualiser", "hd", "hq", "4k", "mv",
    "m/v", "explicit", "clean", "remaster", "color coded", "music video", "performance video",
    "out now", "full song", "with lyrics", "letra", "legendado", "tiktok", "sped up", "slowed",
];

const KEEP: &[&str] = &["remix", "live", "acoustic", "feat", "ft.", "edit", "version", "cover", "sped up", "slowed"];

/// Removes YouTube noise such as "(Official Music Video)" or "[Lyrics]".
/// Musically meaningful tags like "(Remix)" or "(Live)" are kept.
pub fn clean_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let chars: Vec<char> = title.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let close = match c {
            '(' => Some(')'),
            '[' => Some(']'),
            '\u{3010}' => Some('\u{3011}'),
            _ => None,
        };
        if let Some(close) = close {
            if let Some(rel) = chars[i + 1..].iter().position(|&x| x == close) {
                let inner: String = chars[i + 1..i + 1 + rel].iter().collect();
                let low = inner.to_lowercase();
                let keep = KEEP.iter().any(|k| low.contains(k)) && !low.contains("official");
                let noise = NOISE.iter().any(|k| low.contains(k));
                if noise && !keep {
                    i += rel + 2;
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
    }
    // "Song | Official Video" style suffixes
    if let Some(idx) = out.find(" | ") {
        let tail = out[idx..].to_lowercase();
        if NOISE.iter().any(|k| tail.contains(k)) {
            out.truncate(idx);
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed
        .trim_matches(|c: char| c == '-' || c == '|' || c == '\u{2013}' || c == '\u{2014}' || c.is_whitespace())
        .to_string();
    if trimmed.is_empty() {
        title.trim().to_string()
    } else {
        trimmed
    }
}

/// Cleans a YouTube channel name so it reads like an artist.
pub fn clean_channel(channel: &str) -> String {
    let mut c = channel.trim().to_string();
    for suffix in [" - Topic", "VEVO", "Vevo", " Official", " official", "Official"] {
        if c.ends_with(suffix) && c.len() > suffix.len() {
            c.truncate(c.len() - suffix.len());
        }
    }
    for prefix in ["Official ", "official "] {
        if c.starts_with(prefix) && c.len() > prefix.len() + 2 {
            c = c[prefix.len()..].to_string();
        }
    }
    c.trim().to_string()
}

/// Splits "Artist - Title (Official Video)" into ("Artist", "Title").
/// Falls back to the channel name as artist.
pub fn split_artist_title(raw_title: &str, channel: &str) -> (String, String) {
    let cleaned = clean_title(raw_title);
    for sep in [" - ", " \u{2013} ", " \u{2014} ", " ~ "] {
        if let Some(idx) = cleaned.find(sep) {
            let artist = cleaned[..idx].trim();
            let title = cleaned[idx + sep.len()..].trim();
            if !artist.is_empty() && !title.is_empty() && artist.chars().count() <= 60 {
                return (artist.to_string(), clean_title(title));
            }
        }
    }
    let artist = clean_channel(channel);
    (if artist.is_empty() { "Unknown artist".into() } else { artist }, cleaned)
}

/// Subsequence fuzzy match. Higher is better, None means no match.
pub fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let text_low: String = t.iter().collect();
    let mut score = 0i32;
    if text_low.contains(&query.to_lowercase()) {
        score += 100;
        if text_low.starts_with(&query.to_lowercase()) {
            score += 50;
        }
    }
    let mut qi = 0;
    let mut last_match: Option<usize> = None;
    for (ti, &c) in t.iter().enumerate() {
        if qi < q.len() && c == q[qi] {
            score += 3;
            if let Some(l) = last_match {
                if l + 1 == ti {
                    score += 5;
                }
            }
            if ti == 0 || !t[ti - 1].is_alphanumeric() {
                score += 8;
            }
            last_match = Some(ti);
            qi += 1;
        }
    }
    if qi == q.len() {
        Some(score - (t.len() as i32 / 8))
    } else {
        None
    }
}

/// A `Command` that never flashes a console window on Windows.
pub fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
    cmd
}

/// Opens Explorer with the file selected (or just opens the folder elsewhere).
pub fn reveal_in_folder(path: &std::path::Path) {
    #[cfg(windows)]
    {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path.as_os_str());
        let _ = hidden_command("explorer").arg(arg).spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(parent) = path.parent() {
            let _ = open::that(parent);
        }
    }
}

pub fn now() -> chrono::DateTime<chrono::Local> {
    chrono::Local::now()
}

pub fn greeting() -> &'static str {
    use chrono::Timelike;
    match now().hour() {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        18..=22 => "Good evening",
        _ => "Up late?",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_titles() {
        assert_eq!(clean_title("Shy Smith - Soaked (Official Video)"), "Shy Smith - Soaked");
        assert_eq!(clean_title("Song [Official Music Video] (Remix)"), "Song (Remix)");
        assert_eq!(clean_title("Track | Official Audio"), "Track");
    }

    #[test]
    fn splits_artist() {
        let (a, t) = split_artist_title("Shy Smith - Soaked (Official Video)", "Shy Smith");
        assert_eq!((a.as_str(), t.as_str()), ("Shy Smith", "Soaked"));
        let (a, t) = split_artist_title("Blinding Lights", "The Weeknd - Topic");
        assert_eq!((a.as_str(), t.as_str()), ("The Weeknd", "Blinding Lights"));
    }

    #[test]
    fn formats_time() {
        assert_eq!(fmt_time(206.0), "3:26");
        assert_eq!(fmt_time(3725.0), "1:02:05");
    }

    #[test]
    fn fuzzy() {
        assert!(fuzzy_score("sbl", "Shy Smith Blah").is_some());
        assert!(fuzzy_score("zzz", "abc").is_none());
    }
}

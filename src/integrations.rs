//! Discord Rich Presence and the Windows media overlay (SMTC / media keys).

use crossbeam_channel::{unbounded, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

pub const DISCORD_CLIENT_ID: &str = "1489985312204525671";

#[derive(Clone, PartialEq, Debug)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub image_url: Option<String>,
    pub youtube_url: Option<String>,
    pub position: f64,
    pub duration: f64,
    pub paused: bool,
    /// the synced lyric line being sung right now
    pub lyric: Option<String>,
}

enum DiscordMsg {
    Update(Option<NowPlaying>),
    Enable(bool),
}

pub struct Discord {
    tx: Sender<DiscordMsg>,
    last: Option<NowPlaying>,
}

impl Discord {
    pub fn new(enabled: bool) -> Self {
        let (tx, rx) = unbounded();
        std::thread::Builder::new()
            .name("discord".into())
            .spawn(move || discord_thread(rx, enabled))
            .expect("discord thread");
        Self { tx, last: None }
    }

    pub fn set_enabled(&self, on: bool) {
        let _ = self.tx.send(DiscordMsg::Enable(on));
    }

    /// Only forwards meaningful changes (song, pause state or a seek).
    pub fn update(&mut self, np: Option<NowPlaying>) {
        let changed = match (&self.last, &np) {
            (None, None) => false,
            (Some(a), Some(b)) => {
                a.title != b.title
                    || a.artist != b.artist
                    || a.paused != b.paused
                    || a.image_url != b.image_url
                    || a.lyric != b.lyric
                    || (!b.paused && ((b.position - a.position).abs() > 3.0))
            }
            _ => true,
        };
        // position naturally advances; rebase our reference so only jumps count
        if let (Some(a), Some(b)) = (&mut self.last, &np) {
            if !changed && !b.paused {
                a.position = b.position;
            }
        }
        if changed {
            self.last = np.clone();
            let _ = self.tx.send(DiscordMsg::Update(np));
        }
    }
}

fn discord_thread(rx: Receiver<DiscordMsg>, mut enabled: bool) {
    use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
    let mut client: Option<DiscordIpcClient> = None;
    let mut state: Option<NowPlaying> = None;
    let mut state_at = Instant::now();
    let mut dirty = false;
    let mut last_attempt: Option<Instant> = None;
    // Discord accepts about one update every few seconds; lyric lines can
    // change faster, so updates are spaced out and only the newest is sent
    const MIN_GAP: Duration = Duration::from_millis(2500);
    let mut last_sent: Option<Instant> = None;

    loop {
        let wait = match last_sent {
            Some(t) if dirty => MIN_GAP.saturating_sub(t.elapsed()).max(Duration::from_millis(50)),
            _ => Duration::from_secs(5),
        };
        match rx.recv_timeout(wait) {
            Ok(DiscordMsg::Update(np)) => {
                state = np;
                state_at = Instant::now();
                dirty = true;
            }
            Ok(DiscordMsg::Enable(on)) => {
                enabled = on;
                dirty = true;
                if !on {
                    if let Some(mut c) = client.take() {
                        let _ = c.clear_activity();
                        let _ = c.close();
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if !enabled {
            continue;
        }
        // Discord may start after Melodify, so keep trying every few seconds
        if client.is_none() && last_attempt.map_or(true, |t| t.elapsed() > Duration::from_secs(10)) {
            last_attempt = Some(Instant::now());
            let mut c = DiscordIpcClient::new(DISCORD_CLIENT_ID);
            if c.connect().is_ok() {
                log::info!("discord: connected");
                client = Some(c);
                dirty = true;
            }
        }
        if !dirty || last_sent.is_some_and(|t| t.elapsed() < MIN_GAP) {
            continue;
        }
        let Some(c) = client.as_mut() else { continue };
        last_sent = Some(Instant::now());
        let pos = state.as_ref().map(|np| np.position + if np.paused { 0.0 } else { state_at.elapsed().as_secs_f64() });
        let res = match &state {
            None => c.clear_activity(),
            Some(np) => c.set_activity(build_activity(np, pos.unwrap_or(0.0))),
        };
        // Discord answers every command. Reading the reply keeps the pipe from
        // filling up (after which Discord silently stops listening) and tells
        // us whether the update was accepted.
        let res = res.and_then(|_| c.recv());
        match res {
            Ok((_, reply)) => {
                if reply.get("evt").and_then(|e| e.as_str()) == Some("ERROR") {
                    log::warn!("discord rejected the update: {reply}");
                }
                dirty = false;
            }
            Err(e) => {
                log::warn!("discord: connection lost ({e})");
                let _ = c.close();
                client = None;
                last_attempt = None;
            }
        }
    }
}

/// Logo shown when a song has no cover of its own, and as the small badge.
pub const DISCORD_LOGO_URL: &str = "https://raw.githubusercontent.com/JustMrKoala/Melodify/main/assets/discord.png";

fn build_activity(np: &NowPlaying, pos: f64) -> discord_rich_presence::activity::Activity<'static> {
    use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, Timestamps};
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let start = now - pos as i64;
    let cover = np.image_url.clone().unwrap_or_else(|| DISCORD_LOGO_URL.to_string());
    let mut assets = Assets::new().large_image(cover).large_text(clamp(&format!("{} by {}", np.title, np.artist), 128));
    assets = if np.paused {
        assets.small_image(DISCORD_LOGO_URL).small_text("Paused")
    } else if np.image_url.is_some() {
        assets.small_image(DISCORD_LOGO_URL).small_text("MelodifyX")
    } else {
        assets
    };
    // The status line reads "Listening to MelodifyX" (the app's name). The
    // card uses Unicode letter styles, like the Python version did: the line
    // being sung in bold, the artist in italics.
    let (details, state) = match (&np.lyric, np.paused) {
        (_, true) => (
            fancy::bold(&np.title),
            format!(
                "\u{23F8} {} \u{2022} {} {} / {}",
                fancy::small_caps("paused"),
                fancy::bar(pos, np.duration, 10),
                fancy::time(pos),
                fancy::time(np.duration)
            ),
        ),
        (Some(line), false) => (format!("\u{266B} {}", fancy::bold(line)), format!("{} \u{2022} {}", np.title, fancy::italic(&np.artist))),
        (None, false) => (fancy::bold(&np.title), format!("\u{266A} {}", fancy::italic(&format!("by {}", np.artist)))),
    };
    let mut act = Activity::new()
        .activity_type(ActivityType::Listening)
        .details(clamp(&details, 128))
        .state(clamp(&state, 128))
        .assets(assets);
    if !np.paused && np.duration > 0.0 {
        act = act.timestamps(Timestamps::new().start(start).end(start + np.duration as i64));
    }
    if let Some(u) = &np.youtube_url {
        act = act.details_url(u.clone()).buttons(vec![Button::new("Listen on YouTube", u.clone())]);
    }
    act
}

/// Discord counts text length in UTF-16 units (styled letters take two) and
/// ignores fields shorter than two characters.
fn clamp(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut units = 0;
    for ch in s.chars() {
        units += ch.len_utf16();
        if units > n {
            break;
        }
        out.push(ch);
    }
    if out.chars().count() < 2 {
        out.push_str("  ");
    }
    out
}

/// Unicode letter styles for the Discord card.
mod fancy {
    fn map(text: &str, upper: u32, lower: u32, digit: Option<u32>) -> String {
        text.chars()
            .map(|c| {
                let o = c as u32;
                let styled = match c {
                    'A'..='Z' => char::from_u32(upper + o - 'A' as u32),
                    'a'..='z' => char::from_u32(lower + o - 'a' as u32),
                    '0'..='9' => digit.and_then(|d| char::from_u32(d + o - '0' as u32)),
                    _ => None,
                };
                styled.unwrap_or(c)
            })
            .collect()
    }

    /// Mathematical bold letters and digits.
    pub fn bold(text: &str) -> String {
        map(text, 0x1D400, 0x1D41A, Some(0x1D7CE))
    }

    /// Sans serif italic letters.
    pub fn italic(text: &str) -> String {
        map(text, 0x1D608, 0x1D622, None)
    }

    /// Small capitals.
    pub fn small_caps(text: &str) -> String {
        const SC: [char; 26] = [
            '\u{1D00}', '\u{0299}', '\u{1D04}', '\u{1D05}', '\u{1D07}', '\u{A730}', '\u{0262}', '\u{029C}', '\u{026A}',
            '\u{1D0A}', '\u{1D0B}', '\u{029F}', '\u{1D0D}', '\u{0274}', '\u{1D0F}', '\u{1D18}', '\u{01EB}', '\u{0280}',
            's', '\u{1D1B}', '\u{1D1C}', '\u{1D20}', '\u{1D21}', 'x', '\u{028F}', '\u{1D22}',
        ];
        text.chars()
            .map(|c| if c.is_ascii_alphabetic() { SC[(c.to_ascii_lowercase() as u8 - b'a') as usize] } else { c })
            .collect()
    }

    /// Progress drawn with filled and empty parallelograms.
    pub fn bar(pos: f64, dur: f64, width: usize) -> String {
        let frac = if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) } else { 0.0 };
        let filled = (frac * width as f64).round() as usize;
        format!("{}{}", "\u{25B0}".repeat(filled), "\u{25B1}".repeat(width - filled))
    }

    pub fn time(secs: f64) -> String {
        let s = secs.max(0.0) as u64;
        format!("{}:{:02}", s / 60, s % 60)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn styles() {
            assert_eq!(super::bold("Hi 5!"), "\u{1D407}\u{1D422} \u{1D7D3}!");
            assert_eq!(super::italic("Ab"), "\u{1D608}\u{1D623}");
            assert_eq!(super::small_caps("paused"), "\u{1D18}\u{1D00}\u{1D1C}s\u{1D07}\u{1D05}");
            assert_eq!(super::bar(50.0, 100.0, 4), "\u{25B0}\u{25B0}\u{25B1}\u{25B1}");
            // non latin text stays as it is
            assert_eq!(super::bold("\u{041F}\u{0440}\u{0438}"), "\u{041F}\u{0440}\u{0438}");
        }
    }
}

// ---------------------------------------------------------------------------
// System media controls (Windows overlay, hardware media keys)
// ---------------------------------------------------------------------------

pub use souvlaki::MediaControlEvent;

pub struct MediaControls {
    inner: Option<souvlaki::MediaControls>,
    pub rx: Receiver<MediaControlEvent>,
    last_meta: Option<(String, String, Option<String>)>,
    last_state: Option<(bool, i64)>,
}

impl MediaControls {
    pub fn new(hwnd: Option<*mut std::ffi::c_void>, ctx: eframe::egui::Context) -> Self {
        let (tx, rx) = unbounded();
        let inner = (|| {
            let config = souvlaki::PlatformConfig { display_name: "Melodify", dbus_name: "melodify", hwnd };
            #[cfg(windows)]
            config.hwnd?;
            let mut c = souvlaki::MediaControls::new(config).ok()?;
            c.attach(move |e| {
                let _ = tx.send(e);
                ctx.request_repaint();
            })
            .ok()?;
            Some(c)
        })();
        Self { inner, rx, last_meta: None, last_state: None }
    }

    pub fn update(&mut self, np: Option<&NowPlaying>, cover_file: Option<&std::path::Path>) {
        let Some(c) = self.inner.as_mut() else { return };
        match np {
            None => {
                if self.last_state.is_some() {
                    let _ = c.set_playback(souvlaki::MediaPlayback::Stopped);
                    self.last_state = None;
                    self.last_meta = None;
                }
            }
            Some(np) => {
                let cover = cover_file.map(|p| format!("file://{}", p.to_string_lossy().replace('\\', "/")));
                let meta_key = (np.title.clone(), np.artist.clone(), cover.clone());
                if self.last_meta.as_ref() != Some(&meta_key) {
                    let _ = c.set_metadata(souvlaki::MediaMetadata {
                        title: Some(&np.title),
                        artist: Some(&np.artist),
                        album: None,
                        cover_url: cover.as_deref(),
                        duration: (np.duration > 0.0).then(|| Duration::from_secs_f64(np.duration)),
                    });
                    self.last_meta = Some(meta_key);
                    self.last_state = None;
                }
                let key = (np.paused, (np.position / 5.0) as i64);
                if self.last_state != Some(key) {
                    let progress = Some(souvlaki::MediaPosition(Duration::from_secs_f64(np.position.max(0.0))));
                    let pb = if np.paused {
                        souvlaki::MediaPlayback::Paused { progress }
                    } else {
                        souvlaki::MediaPlayback::Playing { progress }
                    };
                    let _ = c.set_playback(pb);
                    self.last_state = Some(key);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shows a fake song on Discord for 10 seconds and prints Discord's reply.
    #[test]
    #[ignore]
    fn discord_probe() {
        use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
        let mut c = DiscordIpcClient::new(DISCORD_CLIENT_ID);
        c.connect().expect("is Discord running?");
        let np = NowPlaying {
            title: "505".into(),
            artist: "Arctic Monkeys".into(),
            image_url: Some("https://i.ytimg.com/vi/qU9mHegkTc4/hqdefault.jpg".into()),
            youtube_url: Some("https://www.youtube.com/watch?v=qU9mHegkTc4".into()),
            position: 30.0,
            duration: 253.0,
            paused: false,
            lyric: Some("Test lyric line".into()),
        };
        c.set_activity(build_activity(&np, 30.0)).unwrap();
        let (_, reply) = c.recv().unwrap();
        println!("{reply}");
        assert_ne!(reply.get("evt").and_then(|e| e.as_str()), Some("ERROR"));
        std::thread::sleep(Duration::from_secs(10));
        let _ = c.close();
    }
}

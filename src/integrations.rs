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

    loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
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
        if !dirty {
            continue;
        }
        let Some(c) = client.as_mut() else { continue };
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
    use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps};
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let start = now - pos as i64;
    let cover = np.image_url.clone().unwrap_or_else(|| DISCORD_LOGO_URL.to_string());
    let mut assets = Assets::new().large_image(cover).large_text(clamp(&np.title, 128));
    assets = if np.paused {
        assets.small_image(DISCORD_LOGO_URL).small_text("Paused")
    } else if np.image_url.is_some() {
        assets.small_image(DISCORD_LOGO_URL).small_text("Melodify")
    } else {
        assets
    };
    let mut act = Activity::new()
        .activity_type(ActivityType::Listening)
        .status_display_type(StatusDisplayType::Details)
        .details(clamp(&np.title, 128))
        .state(clamp(&if np.paused { format!("{} (paused)", np.artist) } else { np.artist.clone() }, 128))
        .assets(assets);
    if !np.paused && np.duration > 0.0 {
        act = act.timestamps(Timestamps::new().start(start).end(start + np.duration as i64));
    }
    if let Some(u) = &np.youtube_url {
        act = act.details_url(u.clone()).buttons(vec![Button::new("Listen on YouTube", u.clone())]);
    }
    act
}

fn clamp(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if out.chars().count() < 2 {
        out.push_str("  ");
    }
    out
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
        };
        c.set_activity(build_activity(&np, 30.0)).unwrap();
        let (_, reply) = c.recv().unwrap();
        println!("{reply}");
        assert_ne!(reply.get("evt").and_then(|e| e.as_str()), Some("ERROR"));
        std::thread::sleep(Duration::from_secs(10));
        let _ = c.close();
    }
}

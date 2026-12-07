//! Application state and all non visual logic: playback queue, library
//! actions, background services and persistence.

use crate::artwork::{self, ArtworkService};
use crate::audio::{self, Cmd, Engine, Spectrum};
use crate::downloads::{DownloadManager, StartParams};
use crate::integrations::{Discord, MediaControlEvent, MediaControls, NowPlaying};
use crate::library::{Library, Repeat, SortKey, Song};
use crate::lyrics::{self, LyricsService, LyricsState};
use crate::util;
use crate::ytdlp::{self, SearchResult};
use crossbeam_channel::Receiver;
use eframe::egui::{self, Color32};
use rand::seq::SliceRandom;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
pub enum View {
    Home,
    Search,
    Library,
    Liked,
    Playlist(String),
    Artist(String),
    History,
    Stats,
    Downloads,
    Settings,
    NowPlaying,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LibChip {
    All,
    MostPlayed,
    RecentlyAdded,
    NeverPlayed,
    YouTube,
    Local,
}

impl LibChip {
    pub const ALL: [LibChip; 6] = [
        LibChip::All,
        LibChip::MostPlayed,
        LibChip::RecentlyAdded,
        LibChip::NeverPlayed,
        LibChip::YouTube,
        LibChip::Local,
    ];
    pub fn label(self) -> &'static str {
        match self {
            LibChip::All => "All songs",
            LibChip::MostPlayed => "Most played",
            LibChip::RecentlyAdded => "Recently added",
            LibChip::NeverPlayed => "Never played",
            LibChip::YouTube => "From YouTube",
            LibChip::Local => "Local files",
        }
    }
}

pub struct Player {
    pub current: Option<String>,
    pub gen: u64,
    pub queue: Vec<String>,
    pub original: Vec<String>,
    pub pos: usize,
    pub up_next: VecDeque<String>,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub volume: f32,
    pub muted: bool,
    pub position: f64,
    pub duration: f64,
    pub playing: bool,
    pub loaded: bool,
    pub crossfaded_gen: u64,
    pub listened: f64,
    pub context: String,
    pub seek_preview: Option<f64>,
    pub song_started: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchTab {
    #[default]
    All,
    Songs,
    Videos,
    Artists,
}

/// What a search found: official songs and artists from YouTube Music, and
/// uploads by anyone (videos) from YouTube.
#[derive(Default)]
pub struct SearchOutcome {
    pub playlist_title: Option<String>,
    pub songs: Vec<SearchResult>,
    pub videos: Vec<SearchResult>,
    pub artists: Vec<crate::ytmusic::Artist>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub enum TopResult {
    Artist(crate::ytmusic::Artist),
    Song(SearchResult),
}

pub struct SearchState {
    pub query: String,
    pub last_query: String,
    /// uploads from YouTube (or the videos of a pasted playlist)
    pub results: Vec<SearchResult>,
    /// official songs from YouTube Music
    pub songs: Vec<SearchResult>,
    pub artists: Vec<crate::ytmusic::Artist>,
    pub top: Option<TopResult>,
    pub tab: SearchTab,
    pub playlist_title: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
    pub rx: Option<Receiver<SearchOutcome>>,
    pub started: Instant,
}

pub enum ArtistOnline {
    Loading,
    Ready(crate::ytmusic::ArtistPage),
    Failed(String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub born: Instant,
}

pub enum Modal {
    None,
    NewPlaylist { name: String, add: Vec<String> },
    RenamePlaylist { id: String, name: String, description: String },
    EditSong { id: String, title: String, artist: String, album: String },
    DeleteSongs { ids: Vec<String>, delete_files: bool },
    DeletePlaylist { id: String },
    EditLyrics { id: String, text: String },
    SleepTimer,
    Shortcuts,
}

pub struct Palette {
    pub query: String,
    pub selected: usize,
    pub just_opened: bool,
}

#[derive(Clone)]
pub enum SleepTimer {
    At(Instant),
    EndOfSong,
}

#[derive(Clone, Debug)]
pub struct SongDrag {
    pub id: String,
    pub origin: Option<(String, usize)>,
}

pub enum Action {
    PlayList { ids: Vec<String>, start: usize, context: String },
    PlayShuffled { ids: Vec<String>, context: String },
    PlayNext(Vec<String>),
    AddToQueue(Vec<String>),
    JumpQueue(usize),
    JumpUpNext(usize),
    RemoveQueue(usize),
    RemoveUpNext(usize),
    ClearQueue,
    ToggleLike(String),
    AddToPlaylist { pid: String, ids: Vec<String> },
    NewPlaylistWith(Vec<String>),
    RemoveFromPlaylist { pid: String, index: usize },
    MoveInPlaylist { pid: String, from: usize, to: usize },
    EditSong(String),
    DeleteSongs(Vec<String>),
    Reveal(String),
    OpenUrl(String),
    Navigate(View),
    Download { item: SearchResult, play: bool, playlist: Option<String> },
    DownloadMany { items: Vec<SearchResult>, new_playlist: Option<String> },
    Search(String),
    RefetchLyrics(String),
    EditLyrics(String),
    RenamePlaylist(String),
    DeletePlaylist(String),
    ExportPlaylist(String),
    ImportFiles,
    TogglePlay,
    Next,
    Seek(f64),
    Toast(String),
}

pub struct App {
    pub lib: Library,
    pub dirty: bool,
    last_save: Instant,
    pub engine: Engine,
    pub spectrum: Spectrum,
    pub p: Player,
    pub view: View,
    back: Vec<View>,
    fwd: Vec<View>,
    pub search: SearchState,
    /// artist pages from YouTube Music, by lower case name
    pub artists_online: HashMap<String, ArtistOnline>,
    artist_tx: crossbeam_channel::Sender<(String, Result<crate::ytmusic::ArtistPage, String>)>,
    artist_rx: Receiver<(String, Result<crate::ytmusic::ArtistPage, String>)>,
    pub dl: DownloadManager,
    lyrics_svc: LyricsService,
    pub lyrics: HashMap<String, LyricsState>,
    art_svc: ArtworkService,
    art_pending: HashSet<String>,
    discord: Discord,
    media: Option<MediaControls>,
    pub hwnd: Option<isize>,
    pub tray: Option<crate::desktop::Tray>,
    /// set by "Quit" in the tray menu so closing really exits
    pub quitting: bool,
    /// cached state of the Windows startup entry
    pub autostart: bool,
    /// frames left before a tray start hides the window (see handle_tray)
    tray_start: u8,
    /// a second start of Melodify asks this one to show itself
    show_rx: crossbeam_channel::Receiver<()>,
    /// the window is hidden in the tray, so frames only run the player
    pub hidden: bool,
    pub toasts: Vec<Toast>,
    pub modal: Modal,
    pub palette: Option<Palette>,
    pub actions: Vec<Action>,
    pub lib_filter: String,
    pub lib_sort: SortKey,
    pub lib_desc: bool,
    pub lib_chip: LibChip,
    pub show_queue: bool,
    pub sleep: Option<SleepTimer>,
    pub ytdlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub ytdlp_version: Option<String>,
    version_rx: Option<Receiver<Option<String>>>,
    pub updating_ytdlp: bool,
    update_rx: Option<Receiver<String>>,
    compress_rx: Option<Receiver<(String, Result<PathBuf, String>)>>,
    pub mini: Option<egui::Vec2>,
    pub focus_search: bool,
    last_frame: Instant,
    pub lyrics_follow: bool,
    pub lyrics_last_line: Option<usize>,
    /// `theme::script` flags of the fallback fonts that are loaded
    pub fonts_loaded: u8,
    pub accent: Color32,
    pub ctx: egui::Context,
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        let ctx = cc.egui_ctx.clone();
        egui_extras::install_image_loaders(&ctx);
        // The progress bar moves every frame while playing. With this on, egui
        // sees "a widget moved" and redraws at full frame rate forever.
        ctx.options_mut(|o| o.repaint_on_widget_change = false);

        let (mut lib, msg) = Library::load();
        let s = lib.settings.clone();
        crate::ui::theme::apply(&ctx, s.accent, s.ui_scale);

        let engine = Engine::new(ctx.clone());
        engine.send(Cmd::FadeOnPause(s.fade_on_pause));
        engine.send(Cmd::Speed(s.speed));
        engine.eq.set(s.eq_enabled, s.eq_gains);

        let ytdlp = ytdlp::find_tool("yt-dlp", &s.ytdlp_path);
        let ffmpeg = ytdlp::find_tool("ffmpeg", "");
        let version_rx = ytdlp.clone().map(|bin| {
            let (tx, rx) = crossbeam_channel::bounded(1);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(ytdlp::version(&bin));
                ctx.request_repaint();
            });
            rx
        });

        // Windows media overlay needs the native window handle
        let hwnd = window_handle(cc);
        let media = if s.media_controls { Some(MediaControls::new(hwnd, ctx.clone())) } else { None };
        let hwnd_id = hwnd.map(|h| h as isize);
        crate::desktop::apply_glass(hwnd_id);
        let tray = if s.tray_icon { crate::desktop::Tray::new(hwnd_id, ctx.clone()) } else { None };
        // started hidden by autostart: without a tray icon there would be no
        // way back to the window
        // put the window back where it was
        if let Some([x, y, w, h]) = s.window_rect {
            let sane = w >= 600.0 && h >= 400.0 && x > -5000.0 && y > -5000.0 && x < 20000.0 && y < 20000.0;
            if sane {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
            }
        }
        if s.window_maximized {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        let tray_start = crate::desktop::started_in_tray() && tray.is_some();
        if tray_start {
            // eframe always shows the window after its first frame; keep it
            // invisible until it has been hidden again
            crate::desktop::cloak_window(hwnd_id, true);
        }
        crate::desktop::refresh_autostart();

        let session = lib.session.clone();
        let volume = if session.volume > 0.0 { session.volume } else { 0.8 };
        engine.send(Cmd::Volume(volume));

        let (artist_tx, artist_rx) = crossbeam_channel::unbounded();
        let mut app = Self {
            dirty: false,
            last_save: Instant::now(),
            spectrum: Spectrum::new(64),
            p: Player {
                current: None,
                gen: 0,
                queue: Vec::new(),
                original: Vec::new(),
                pos: 0,
                up_next: VecDeque::new(),
                shuffle: session.shuffle,
                repeat: session.repeat,
                volume,
                muted: false,
                position: 0.0,
                duration: 0.0,
                playing: false,
                loaded: false,
                crossfaded_gen: 0,
                listened: 0.0,
                context: String::new(),
                seek_preview: None,
                song_started: Instant::now(),
            },
            view: View::Home,
            back: Vec::new(),
            fwd: Vec::new(),
            search: SearchState {
                query: String::new(),
                last_query: String::new(),
                results: Vec::new(),
                songs: Vec::new(),
                artists: Vec::new(),
                top: None,
                tab: SearchTab::All,
                playlist_title: None,
                loading: false,
                error: None,
                rx: None,
                started: Instant::now(),
            },
            artists_online: HashMap::new(),
            artist_tx,
            artist_rx,
            dl: DownloadManager::default(),
            lyrics_svc: LyricsService::new(ctx.clone()),
            lyrics: HashMap::new(),
            art_svc: ArtworkService::new(ctx.clone()),
            art_pending: HashSet::new(),
            discord: Discord::new(s.discord_presence),
            media,
            hwnd: hwnd_id,
            tray,
            quitting: false,
            autostart: crate::desktop::autostart_enabled(),
            tray_start: if tray_start { 2 } else { 0 },
            show_rx: crate::desktop::listen_for_show(hwnd_id, ctx.clone()),
            hidden: tray_start,
            toasts: Vec::new(),
            modal: Modal::None,
            palette: None,
            actions: Vec::new(),
            lib_filter: String::new(),
            lib_sort: SortKey::Added,
            lib_desc: true,
            lib_chip: LibChip::All,
            show_queue: false,
            sleep: None,
            ytdlp,
            ffmpeg,
            ytdlp_version: None,
            version_rx,
            updating_ytdlp: false,
            update_rx: None,
            compress_rx: None,
            mini: None,
            focus_search: false,
            last_frame: Instant::now(),
            lyrics_follow: true,
            lyrics_last_line: None,
            fonts_loaded: 0,
            accent: Color32::from_rgb(s.accent[0], s.accent[1], s.accent[2]),
            engine,
            ctx,
            lib: Library::default(),
        };
        std::mem::swap(&mut app.lib, &mut lib);
        {
            let mut need = 0;
            for s in app.lib.songs.values() {
                need |= crate::ui::theme::scripts_in(&s.title) | crate::ui::theme::scripts_in(&s.artist);
            }
            for p in &app.lib.playlists {
                need |= crate::ui::theme::scripts_in(&p.name);
            }
            app.fonts_loaded = need;
            crate::ui::theme::install_fonts(&app.ctx, need);
        }

        if let Some(m) = msg {
            app.toast(m, ToastKind::Info);
        }
        if app.ytdlp.is_none() {
            app.toast("yt-dlp not found: searching and downloading are disabled. See Settings.", ToastKind::Error);
        }

        // restore the previous session, paused at the same spot
        if s.restore_session && !session.queue.is_empty() {
            let valid = |id: &String| app.lib.songs.contains_key(id);
            app.p.queue = session.queue.iter().filter(|i| valid(i)).cloned().collect();
            app.p.original = session.original_queue.iter().filter(|i| valid(i)).cloned().collect();
            if app.p.original.is_empty() {
                app.p.original = app.p.queue.clone();
            }
            app.p.up_next = session.up_next.iter().filter(|i| valid(i)).cloned().collect();
            app.p.context = session.context.clone();
            if !app.p.queue.is_empty() {
                app.p.pos = session.queue_pos.min(app.p.queue.len() - 1);
                app.load_current(session.position, true, 0.0);
            }
        }

        app.backfill_artwork();
        if app.lib.settings.auto_lyrics {
            // fetch lyrics of downloaded songs that have none yet, so they work offline
            let todo = app.lib.songs.values().map(|s| (s.id.clone(), s.title.clone(), s.artist.clone(), s.duration)).collect();
            lyrics::backfill(todo);
        }
        app.start_compression();
        if std::env::var_os("MELODIFY_BENCH").is_some() {
            // debug aid for measuring CPU while playing: plays muted
            app.p.muted = true;
            app.engine.send(Cmd::Volume(0.0));
            app.toggle_play();
        }
        app
    }

    // ------------------------------------------------------------------
    // helpers
    // ------------------------------------------------------------------

    pub fn toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toasts.push(Toast { text: text.into(), kind, born: Instant::now() });
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }

    pub fn current_song(&self) -> Option<&Song> {
        self.p.current.as_ref().and_then(|id| self.lib.song(id))
    }

    pub fn navigate(&mut self, v: View) {
        if self.view != v {
            let old = std::mem::replace(&mut self.view, v);
            self.back.push(old);
            if self.back.len() > 50 {
                self.back.remove(0);
            }
            self.fwd.clear();
        }
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_forward(&self) -> bool {
        !self.fwd.is_empty()
    }
    pub fn go_back(&mut self) {
        if let Some(v) = self.back.pop() {
            let cur = std::mem::replace(&mut self.view, v);
            self.fwd.push(cur);
        }
    }
    pub fn go_forward(&mut self) {
        if let Some(v) = self.fwd.pop() {
            let cur = std::mem::replace(&mut self.view, v);
            self.back.push(cur);
        }
    }

    /// Loads extra fallback fonts the first time text needs them.
    pub fn ensure_fonts(&mut self, need: u8) {
        if need & !self.fonts_loaded != 0 {
            self.fonts_loaded |= need;
            crate::ui::theme::install_fonts(&self.ctx, self.fonts_loaded);
        }
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn save_now(&mut self) {
        self.write_session();
        if let Err(e) = self.lib.save() {
            self.toast(format!("Could not save library: {e}"), ToastKind::Error);
        }
        self.dirty = false;
        self.last_save = Instant::now();
    }

    fn write_session(&mut self) {
        self.lib.session.queue = self.p.queue.clone();
        self.lib.session.original_queue = self.p.original.clone();
        self.lib.session.queue_pos = self.p.pos;
        self.lib.session.up_next = self.p.up_next.iter().cloned().collect();
        self.lib.session.position = self.p.position;
        self.lib.session.shuffle = self.p.shuffle;
        self.lib.session.repeat = self.p.repeat;
        self.lib.session.volume = self.p.volume;
        self.lib.session.context = self.p.context.clone();
    }

    pub fn set_accent(&mut self, c: [u8; 3]) {
        self.lib.settings.accent = c;
        self.accent = Color32::from_rgb(c[0], c[1], c[2]);
        crate::ui::theme::apply(&self.ctx, c, self.lib.settings.ui_scale);
        self.mark_dirty();
    }

    // ------------------------------------------------------------------
    // playback
    // ------------------------------------------------------------------

    pub fn effective_volume(&self) -> f32 {
        if self.p.muted {
            0.0
        } else {
            self.p.volume
        }
    }

    pub fn set_volume(&mut self, v: f32) {
        self.p.volume = v.clamp(0.0, 1.0);
        if self.p.volume > 0.0 {
            self.p.muted = false;
        }
        self.engine.send(Cmd::Volume(self.effective_volume()));
        self.mark_dirty();
    }

    pub fn toggle_mute(&mut self) {
        self.p.muted = !self.p.muted;
        self.engine.send(Cmd::Volume(self.effective_volume()));
    }

    fn finalize_listen(&mut self, skipped: bool) {
        let Some(id) = self.p.current.clone() else { return };
        let listened = self.p.listened;
        let dur = self.p.duration.max(1.0);
        if listened >= 30.0_f64.min(dur * 0.5) {
            self.lib.record_play(&id, listened);
            self.mark_dirty();
        } else if skipped && listened > 1.0 {
            self.lib.record_skip(&id, listened);
            self.mark_dirty();
        }
        self.p.listened = 0.0;
    }

    /// Loads `queue[pos]` into the engine.
    pub fn load_current(&mut self, start_at: f64, paused: bool, crossfade: f32) {
        let Some(id) = self.p.queue.get(self.p.pos).cloned() else {
            self.stop();
            return;
        };
        let Some(song) = self.lib.song(&id).cloned() else {
            self.stop();
            return;
        };
        if !song.exists() {
            self.toast(format!("File for \"{}\" is missing", song.title), ToastKind::Error);
            self.p.queue.remove(self.p.pos);
            if self.p.pos < self.p.queue.len() {
                self.load_current(0.0, paused, 0.0);
            } else {
                self.stop();
            }
            return;
        }
        self.p.gen += 1;
        self.p.current = Some(id.clone());
        self.p.position = start_at;
        self.p.duration = song.duration;
        self.p.playing = !paused;
        self.p.loaded = true;
        self.p.listened = 0.0;
        self.p.song_started = Instant::now();
        self.lyrics_last_line = None;
        self.lyrics_follow = true;
        self.engine.send(Cmd::Load { path: song.file.clone(), gen: self.p.gen, start_at, paused, crossfade });
        self.ensure_lyrics(&song, false);
        self.ensure_artwork(&song);
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Title(format!("{} \u{00b7} {}", song.title, song.artist)));
        self.mark_dirty();
    }

    pub fn stop(&mut self) {
        self.finalize_listen(false);
        self.engine.send(Cmd::Stop);
        self.p.current = None;
        self.p.playing = false;
        self.p.loaded = false;
        self.p.position = 0.0;
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Title("Melodify".into()));
    }

    pub fn play_list(&mut self, ids: Vec<String>, start: usize, context: &str) {
        if ids.is_empty() {
            return;
        }
        self.finalize_listen(true);
        let start = start.min(ids.len() - 1);
        self.p.original = ids.clone();
        self.p.context = context.to_string();
        if self.p.shuffle {
            let first = ids[start].clone();
            let mut rest: Vec<String> = ids.into_iter().enumerate().filter(|(i, _)| *i != start).map(|(_, s)| s).collect();
            rest.shuffle(&mut rand::thread_rng());
            rest.insert(0, first);
            self.p.queue = rest;
            self.p.pos = 0;
        } else {
            self.p.queue = ids;
            self.p.pos = start;
        }
        self.load_current(0.0, false, 0.0);
    }

    pub fn play_shuffled(&mut self, ids: Vec<String>, context: &str) {
        if ids.is_empty() {
            return;
        }
        self.p.shuffle = true;
        let start = rand::random::<usize>() % ids.len();
        self.play_list(ids, start, context);
    }

    pub fn toggle_play(&mut self) {
        if !self.p.loaded {
            if !self.p.queue.is_empty() {
                let pos = self.p.position;
                self.load_current(pos, false, 0.0);
            } else {
                let mut ids = self.lib.songs_sorted(self.lib.all_ids(), SortKey::Added, true);
                if !ids.is_empty() {
                    ids.truncate(500);
                    self.play_list(ids, 0, "Your Library");
                }
            }
            return;
        }
        if self.p.playing {
            self.engine.send(Cmd::Pause);
            self.p.playing = false;
        } else {
            self.engine.send(Cmd::Play);
            self.p.playing = true;
        }
    }

    pub fn next(&mut self, user: bool, crossfade: f32) {
        self.finalize_listen(user);
        if let Some(id) = self.p.up_next.pop_front() {
            let at = (self.p.pos + 1).min(self.p.queue.len());
            self.p.queue.insert(at, id);
            self.p.pos = at;
        } else if self.p.pos + 1 < self.p.queue.len() {
            self.p.pos += 1;
        } else if self.p.repeat == Repeat::All && !self.p.queue.is_empty() {
            if self.p.shuffle {
                self.p.queue.shuffle(&mut rand::thread_rng());
            }
            self.p.pos = 0;
        } else if self.autoplay_extend() {
            self.p.pos += 1;
        } else {
            self.stop();
            if !self.p.queue.is_empty() {
                self.p.pos = 0;
            }
            return;
        }
        let paused = !user && !self.p.playing && self.p.loaded;
        self.load_current(0.0, paused, crossfade);
    }

    /// When the queue runs out, adds songs that fit what was playing.
    fn autoplay_extend(&mut self) -> bool {
        if !self.lib.settings.autoplay {
            return false;
        }
        let Some(cur) = self.current_song().cloned() else { return false };
        let recent: HashSet<String> = self.p.queue.iter().rev().take(60).cloned().collect();
        let mut pool: Vec<(f64, String)> = self
            .lib
            .songs
            .values()
            .filter(|s| !recent.contains(&s.id) && s.exists())
            .map(|s| {
                let mut w = 1.0 + (s.play_count as f64).sqrt();
                if s.artist == cur.artist {
                    w *= 3.0;
                }
                if self.lib.is_liked(&s.id) {
                    w *= 1.8;
                }
                w *= 1.0 / (1.0 + s.skip_count as f64 * 0.4);
                (w * rand::random::<f64>(), s.id.clone())
            })
            .collect();
        if pool.is_empty() {
            return false;
        }
        pool.sort_by(|a, b| b.0.total_cmp(&a.0));
        let picks: Vec<String> = pool.into_iter().take(15).map(|(_, id)| id).collect();
        self.p.queue.extend(picks);
        self.p.context = "Autoplay".into();
        self.toast("Autoplay: added songs similar to what you were playing", ToastKind::Info);
        true
    }

    pub fn prev(&mut self) {
        if self.p.position > 3.0 || self.p.pos == 0 {
            self.seek(0.0);
            return;
        }
        self.finalize_listen(true);
        self.p.pos -= 1;
        self.load_current(0.0, false, 0.0);
    }

    pub fn seek(&mut self, secs: f64) {
        if self.p.loaded {
            self.engine.send(Cmd::Seek(secs));
            self.p.position = secs;
        } else {
            self.p.position = secs;
        }
        self.lyrics_follow = true;
    }

    pub fn toggle_shuffle(&mut self) {
        self.p.shuffle = !self.p.shuffle;
        let cur = self.p.queue.get(self.p.pos).cloned();
        if self.p.shuffle {
            let mut rest: Vec<String> = self.p.queue.iter().enumerate().filter(|(i, _)| *i != self.p.pos).map(|(_, s)| s.clone()).collect();
            rest.shuffle(&mut rand::thread_rng());
            if let Some(c) = cur {
                rest.insert(0, c);
            }
            self.p.queue = rest;
            self.p.pos = 0;
        } else if !self.p.original.is_empty() {
            self.p.queue = self.p.original.clone();
            self.p.pos = cur.and_then(|c| self.p.queue.iter().position(|x| *x == c)).unwrap_or(0);
        }
        self.mark_dirty();
    }

    pub fn cycle_repeat(&mut self) {
        self.p.repeat = self.p.repeat.next();
        self.mark_dirty();
    }

    fn on_finished(&mut self) {
        if matches!(self.sleep, Some(SleepTimer::EndOfSong)) {
            self.sleep = None;
            self.finalize_listen(false);
            self.p.loaded = false;
            self.p.playing = false;
            self.p.position = 0.0;
            self.toast("Sleep timer: playback stopped", ToastKind::Info);
            return;
        }
        if self.p.repeat == Repeat::One {
            self.finalize_listen(false);
            self.load_current(0.0, false, 0.0);
        } else {
            self.next(false, 0.0);
        }
    }

    pub fn upcoming(&self) -> Vec<String> {
        let mut v: Vec<String> = self.p.up_next.iter().cloned().collect();
        v.extend(self.p.queue.iter().skip(self.p.pos + 1).cloned());
        v
    }

    // ------------------------------------------------------------------
    // services
    // ------------------------------------------------------------------

    pub fn ensure_lyrics(&mut self, song: &Song, force: bool) {
        if !force && (!self.lib.settings.auto_lyrics || self.lyrics.contains_key(&song.id)) {
            return;
        }
        self.lyrics.insert(song.id.clone(), LyricsState::Loading);
        self.lyrics_svc.request(lyrics::Request {
            id: song.id.clone(),
            title: song.title.clone(),
            artist: song.artist.clone(),
            duration: song.duration,
            force,
        });
    }

    pub fn ensure_artwork(&mut self, song: &Song) {
        if song.artwork.as_ref().is_some_and(|p| p.exists()) || self.art_pending.contains(&song.id) {
            return;
        }
        let mut sources = Vec::new();
        // a square album cover beats a cropped video frame
        if let Some(u) = song.thumbnail_url.as_ref().filter(|u| u.contains("googleusercontent")) {
            sources.push(artwork::Source::Url(u.clone()));
        }
        if let Some(v) = &song.video_id {
            sources.push(artwork::Source::VideoId(v.clone()));
        }
        if let Some(t) = &song.legacy_thumb {
            sources.push(artwork::Source::File(t.clone()));
        }
        if let Some(u) = &song.thumbnail_url {
            sources.push(artwork::Source::Url(u.clone()));
        }
        sources.push(artwork::Source::Embedded(song.file.clone()));
        self.art_pending.insert(song.id.clone());
        self.art_svc.request(artwork::Job { song_id: song.id.clone(), sources });
    }

    fn backfill_artwork(&mut self) {
        // currently playing first, then most played
        let mut songs: Vec<Song> = self.lib.songs.values().cloned().collect();
        songs.sort_by(|a, b| b.play_count.cmp(&a.play_count));
        if let Some(c) = self.current_song().cloned() {
            songs.insert(0, c);
        }
        let fulls: Vec<PathBuf> = songs.iter().filter_map(|s| s.artwork.clone()).filter(|p| p.exists()).collect();
        for s in songs {
            self.ensure_artwork(&s);
        }
        // small covers for libraries made before they existed
        let ctx = self.ctx.clone();
        crate::artwork::backfill_small(fulls, move |small| {
            ctx.forget_image(&format!("file://{}", small.display()));
            ctx.request_repaint();
        });
    }

    fn start_compression(&mut self) {
        let days = self.lib.settings.compress_after_days;
        let Some(ff) = self.ffmpeg.clone() else { return };
        if days == 0 {
            return;
        }
        let threshold = util::now() - chrono::Duration::days(days as i64);
        let cur = self.p.current.clone();
        let jobs: Vec<(String, PathBuf)> = self
            .lib
            .songs
            .values()
            .filter(|s| !s.compressed && s.exists() && Some(&s.id) != cur.as_ref())
            .filter(|s| s.last_played.unwrap_or(s.added_at) < threshold)
            .map(|s| (s.id.clone(), s.file.clone()))
            .collect();
        if jobs.is_empty() {
            return;
        }
        let (tx, rx) = crossbeam_channel::unbounded();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            for (id, file) in jobs {
                let _ = tx.send((id, ytdlp::compress(&ff, &file)));
                ctx.request_repaint();
            }
        });
        self.compress_rx = Some(rx);
    }

    /// Loads an artist's page from YouTube Music once per session.
    pub fn ensure_artist_page(&mut self, name: &str) {
        let key = name.to_lowercase();
        if matches!(self.artists_online.get(&key), Some(ArtistOnline::Ready(_) | ArtistOnline::Loading)) {
            return;
        }
        self.artists_online.insert(key.clone(), ArtistOnline::Loading);
        let tx = self.artist_tx.clone();
        let ctx = self.ctx.clone();
        let name = name.to_string();
        std::thread::spawn(move || {
            let _ = tx.send((key, crate::ytmusic::artist_page(&name)));
            ctx.request_repaint();
        });
    }

    pub fn run_search(&mut self, q: String) {
        let q = q.trim().to_string();
        if q.is_empty() {
            return;
        }
        if self.view != View::Search {
            self.navigate(View::Search);
        }
        self.search.query = q.clone();
        let Some(bin) = self.ytdlp.clone() else {
            self.search.error = Some("yt-dlp is not installed, so YouTube search is unavailable.".into());
            self.search.results.clear();
            return;
        };
        self.lib.recent_searches.retain(|s| s != &q);
        self.lib.recent_searches.insert(0, q.clone());
        self.lib.recent_searches.truncate(12);
        self.mark_dirty();

        let (tx, rx) = crossbeam_channel::bounded(1);
        let n = self.lib.settings.search_results.clamp(5, 50);
        let ctx = self.ctx.clone();
        let query = q.clone();
        std::thread::spawn(move || {
            let mut out = SearchOutcome::default();
            if ytdlp::looks_like_url(&query) {
                match ytdlp::resolve_url(&bin, &query) {
                    Ok((t, r)) => {
                        out.playlist_title = (r.len() > 1).then_some(t);
                        out.videos = r;
                    }
                    Err(e) => out.error = Some(e),
                }
            } else {
                // the three lookups run side by side
                let (q1, q2) = (query.clone(), query.clone());
                let songs = std::thread::spawn(move || crate::ytmusic::search_songs(&q1));
                let artists = std::thread::spawn(move || crate::ytmusic::search_artists(&q2));
                let videos = ytdlp::search(&bin, &query, n);
                let songs = songs.join().unwrap_or_else(|_| Err("search failed".into()));
                let artists = artists.join().unwrap_or_else(|_| Err("search failed".into()));
                if let Ok(s) = songs {
                    out.songs = ytdlp::rank_songs(s, &query);
                }
                out.artists = artists.unwrap_or_default();
                match videos {
                    Ok(v) => out.videos = v,
                    Err(e) if out.songs.is_empty() => out.error = Some(e),
                    Err(_) => {}
                }
            }
            let _ = tx.send(out);
            ctx.request_repaint();
        });
        self.search.tab = SearchTab::All;
        self.search.rx = Some(rx);
        self.search.loading = true;
        self.search.error = None;
        self.search.last_query = q;
        self.search.started = Instant::now();
    }

    pub fn start_ytdlp_update(&mut self) {
        let Some(bin) = self.ytdlp.clone() else { return };
        let (tx, rx) = crossbeam_channel::bounded(1);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(ytdlp::self_update(&bin));
            ctx.request_repaint();
        });
        self.updating_ytdlp = true;
        self.update_rx = Some(rx);
    }

    pub fn redetect_tools(&mut self) {
        self.ytdlp = ytdlp::find_tool("yt-dlp", &self.lib.settings.ytdlp_path);
        self.ffmpeg = ytdlp::find_tool("ffmpeg", "");
        self.ytdlp_version = self.ytdlp.as_ref().and_then(|b| ytdlp::version(b));
    }

    fn song_from_download(&self, item: &SearchResult, file: PathBuf) -> Song {
        let (artist, title) = if let Some(a) = &item.artist {
            // official songs already carry the real artist and title
            (a.clone(), item.title.clone())
        } else if self.lib.settings.clean_titles {
            util::split_artist_title(&item.title, &item.channel)
        } else {
            (item.channel.clone(), item.title.clone())
        };
        let (_, _, _, tag_dur) = if item.duration <= 0.0 { crate::library::read_tags(&file) } else { (None, None, None, 0.0) };
        Song {
            id: item.id.clone(),
            title,
            artist,
            album: item.album.clone().unwrap_or_default(),
            file,
            duration: if item.duration > 0.0 { item.duration } else { tag_dur },
            video_id: Some(item.id.clone()),
            source_title: Some(item.title.clone()),
            thumbnail_url: Some(item.cover.clone().unwrap_or_else(|| item.thumbnail.clone())),
            artwork: None,
            legacy_thumb: None,
            color: None,
            added_at: util::now(),
            last_played: None,
            play_count: 0,
            skip_count: 0,
            listened_secs: 0.0,
            compressed: false,
            lyrics_offset: 0.0,
        }
    }

    pub fn import_paths(&mut self, paths: Vec<PathBuf>) {
        let mut files = Vec::new();
        for p in paths {
            if p.is_dir() {
                collect_audio(&p, &mut files, 0);
            } else {
                files.push(p);
            }
        }
        let mut added = Vec::new();
        for f in files {
            if let Some(id) = self.lib.import_local_file(&f) {
                added.push(id);
            }
        }
        if added.is_empty() {
            self.toast("No new audio files found", ToastKind::Info);
        } else {
            self.toast(format!("Added {} local songs", added.len()), ToastKind::Success);
            for id in &added {
                if let Some(s) = self.lib.song(id).cloned() {
                    self.ensure_artwork(&s);
                }
            }
            self.mark_dirty();
        }
    }

    pub fn now_playing_info(&self) -> Option<NowPlaying> {
        let s = self.current_song()?;
        if !self.p.loaded {
            return None;
        }
        let lyric = match self.lyrics.get(&s.id) {
            Some(LyricsState::Found(l)) => l
                .line_at(self.p.position - s.lyrics_offset + 0.15)
                .and_then(|i| l.synced.get(i))
                .map(|(_, line)| line.trim().to_string())
                .filter(|line| !line.is_empty()),
            _ => None,
        };
        Some(NowPlaying {
            lyric,
            title: s.title.clone(),
            artist: s.artist.clone(),
            image_url: s.video_id.as_ref().map(|v| format!("https://i.ytimg.com/vi/{v}/hqdefault.jpg")),
            youtube_url: s.youtube_url(),
            position: self.p.position,
            duration: self.p.duration,
            paused: !self.p.playing,
        })
    }

    // ------------------------------------------------------------------
    // per frame update
    // ------------------------------------------------------------------

    pub fn tick(&mut self, ctx: &egui::Context) {
        let dt = self.last_frame.elapsed().as_secs_f64().min(0.5);
        self.last_frame = Instant::now();

        // audio status
        let st = self.engine.status();
        if let Some(e) = &st.device_error {
            if !self.toasts.iter().any(|t| &t.text == e) && self.p.gen <= 1 {
                self.toast(e.clone(), ToastKind::Error);
            }
        }
        if st.gen == self.p.gen && self.p.loaded {
            self.p.position = st.position;
            self.p.playing = st.playing;
            if let Some(d) = st.duration {
                if self.p.duration <= 0.0 || (self.p.duration - d).abs() > 2.0 && d > 1.0 {
                    if self.p.duration <= 0.0 {
                        self.p.duration = d;
                        if let Some(id) = self.p.current.clone() {
                            if let Some(s) = self.lib.songs.get_mut(&id) {
                                s.duration = d;
                            }
                        }
                    }
                }
            }
            if self.p.playing {
                self.p.listened += dt;
            }
        }
        if let Some((gen, err)) = st.error.clone() {
            if gen == self.p.gen && self.p.loaded {
                self.engine.status.lock().error = None;
                let title = self.current_song().map(|s| s.title.clone()).unwrap_or_default();
                self.toast(format!("Cannot play \"{title}\": {err}"), ToastKind::Error);
                // only skip ahead when the user was actually listening;
                // a failed restore at startup must not start music by itself
                let was_playing = self.p.playing;
                self.p.loaded = false;
                if was_playing && self.p.pos + 1 < self.p.queue.len() {
                    self.next(true, 0.0);
                } else {
                    self.p.playing = false;
                }
            }
        }
        if st.finished_gen == Some(self.p.gen) && self.p.loaded {
            self.engine.status.lock().finished_gen = None;
            self.on_finished();
        }

        // crossfade into the next song before this one ends
        let cf = self.lib.settings.crossfade_secs as f64;
        if cf > 0.05
            && self.p.playing
            && self.p.duration > cf * 2.0 + 5.0
            && self.p.position >= self.p.duration - cf
            && self.p.crossfaded_gen != self.p.gen
            && self.p.repeat != Repeat::One
            && !matches!(self.sleep, Some(SleepTimer::EndOfSong))
        {
            self.p.crossfaded_gen = self.p.gen + 1;
            self.next(false, cf as f32);
        }

        // sleep timer
        if let Some(SleepTimer::At(t)) = self.sleep {
            if Instant::now() >= t {
                self.sleep = None;
                if self.p.playing {
                    self.toggle_play();
                }
                self.toast("Sleep timer: playback paused. Good night!", ToastKind::Info);
            }
        }

        self.poll_services(ctx);
        self.handle_media_events();

        let np = self.now_playing_info();
        self.discord.update(np.clone());
        let cover = self.current_song().and_then(|s| s.artwork.clone());
        if let Some(m) = self.media.as_mut() {
            m.update(np.as_ref(), cover.as_deref());
        }

        // visualizer
        let want_tap = self.lib.settings.show_visualizer && (self.view == View::NowPlaying || self.mini.is_some());
        self.engine.tap.enabled.store(want_tap, std::sync::atomic::Ordering::Relaxed);
        if want_tap {
            self.spectrum.update(&self.engine.tap, dt as f32, self.p.playing);
        }

        // keep animating while something moves
        if self.p.playing {
            // 30 fps is plenty for the visualizer and halves the GPU work
            let ms = if want_tap { 33 } else if self.view == View::NowPlaying { 50 } else { 250 };
            ctx.request_repaint_after(Duration::from_millis(ms));
        }
        if self.dl.active_count() > 0 || self.search.loading || !self.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        self.toasts.retain(|t| t.born.elapsed() < Duration::from_millis(4200));

        if self.dirty && self.last_save.elapsed() > Duration::from_secs(3) {
            self.save_now();
        } else if self.p.playing && self.last_save.elapsed() > Duration::from_secs(20) {
            // keep the resume position fresh
            self.save_now();
        }
    }

    fn poll_services(&mut self, ctx: &egui::Context) {
        // search
        if let Some(rx) = &self.search.rx {
            if let Ok(res) = rx.try_recv() {
                self.search.loading = false;
                self.search.rx = None;
                let mut need = 0;
                for r in res.songs.iter().chain(&res.videos) {
                    need |= crate::ui::theme::scripts_in(&r.title) | crate::ui::theme::scripts_in(&r.channel);
                }
                for a in &res.artists {
                    need |= crate::ui::theme::scripts_in(&a.name);
                }
                self.ensure_fonts(need);
                let q = crate::ytmusic::norm(&self.search.last_query);
                // an artist wins when the search is just their name
                let artist = res.artists.iter().find(|a| crate::ytmusic::norm(&a.name) == q).cloned();
                self.search.top = if res.playlist_title.is_some() {
                    None
                } else if let Some(a) = artist {
                    Some(TopResult::Artist(a))
                } else if let Some(s) = res.songs.first() {
                    Some(TopResult::Song(s.clone()))
                } else {
                    ytdlp::best_match(&res.videos, &self.search.last_query).map(|i| TopResult::Song(res.videos[i].clone()))
                };
                self.search.error = res.error;
                if self.search.error.is_none() && res.songs.is_empty() && res.videos.is_empty() && res.artists.is_empty() {
                    self.search.error = Some("No results found".into());
                }
                self.search.playlist_title = res.playlist_title;
                self.search.results = res.videos;
                self.search.songs = res.songs;
                self.search.artists = res.artists;
            }
        }

        // downloads
        let settings = &self.lib.settings;
        let (done, failed) = self.dl.update(StartParams {
            ytdlp: self.ytdlp.as_ref(),
            ffmpeg: self.ffmpeg.as_ref(),
            out_dir: &settings.download_dir,
            format: settings.audio_format,
            concurrency: settings.concurrent_downloads,
            ctx,
        });
        for f in done {
            let song = self.song_from_download(&f.item, f.file);
            let id = song.id.clone();
            let title = song.title.clone();
            // replace an older copy of the same video
            if let Some(old) = self.lib.songs.get(&id) {
                if old.file != song.file {
                    let _ = std::fs::remove_file(&old.file);
                }
            }
            let mut song = song;
            if let Some(old) = self.lib.songs.get(&id) {
                song.play_count = old.play_count;
                song.added_at = old.added_at;
                song.artwork = old.artwork.clone();
                song.color = old.color;
            }
            self.lib.add_song(song.clone());
            if let Some(pid) = &f.playlist {
                self.lib.add_to_playlist(pid, &[id.clone()]);
            }
            self.ensure_artwork(&song);
            if self.lib.settings.auto_lyrics {
                // warm the cache so lyrics appear instantly later
                self.ensure_lyrics(&song, false);
            }
            if self.lib.settings.notify_downloads {
                self.toast(format!("Downloaded \"{title}\""), ToastKind::Success);
            }
            if f.play_when_done {
                self.play_song_now(&id);
            }
            self.mark_dirty();
        }
        for (title, err) in failed {
            self.toast(format!("Download failed: {title} ({err})"), ToastKind::Error);
        }

        // artist pages
        while let Ok((key, res)) = self.artist_rx.try_recv() {
            let state = match res {
                Ok(page) => {
                    let mut need = crate::ui::theme::scripts_in(&page.artist.name);
                    for s in &page.songs {
                        need |= crate::ui::theme::scripts_in(&s.title);
                    }
                    self.ensure_fonts(need);
                    ArtistOnline::Ready(page)
                }
                Err(e) => ArtistOnline::Failed(e),
            };
            self.artists_online.insert(key, state);
        }

        // lyrics
        while let Ok((id, state)) = self.lyrics_svc.rx.try_recv() {
            if let LyricsState::Found(l) = &state {
                let need = l.plain.as_deref().map_or(0, crate::ui::theme::scripts_in)
                    | l.synced.iter().take(40).fold(0, |a, (_, t)| a | crate::ui::theme::scripts_in(t));
                self.ensure_fonts(need);
            }
            self.lyrics.insert(id, state);
        }

        // artwork
        while let Ok(done) = self.art_svc.rx.try_recv() {
            self.art_pending.remove(&done.song_id);
            if let Some(s) = self.lib.songs.get_mut(&done.song_id) {
                if done.path.is_some() {
                    if let Some(p) = &done.path {
                        ctx.forget_image(&format!("file://{}", p.display()));
                        ctx.forget_image(&format!("file://{}", crate::artwork::small_path(p).display()));
                    }
                    s.artwork = done.path;
                    s.color = done.color;
                    self.dirty = true;
                }
            }
        }

        // tools
        if let Some(rx) = &self.version_rx {
            if let Ok(v) = rx.try_recv() {
                self.ytdlp_version = v;
                self.version_rx = None;
            }
        }
        if let Some(rx) = &self.update_rx {
            if let Ok(msg) = rx.try_recv() {
                self.updating_ytdlp = false;
                self.update_rx = None;
                self.toast(format!("yt-dlp: {msg}"), ToastKind::Info);
                self.ytdlp_version = self.ytdlp.as_ref().and_then(|b| ytdlp::version(b));
            }
        }
        let mut compressed = Vec::new();
        if let Some(rx) = &self.compress_rx {
            while let Ok(r) = rx.try_recv() {
                compressed.push(r);
            }
        }
        for (id, res) in compressed {
            if let (Ok(path), Some(s)) = (res, self.lib.songs.get_mut(&id)) {
                s.file = path;
                s.compressed = true;
                self.dirty = true;
            }
        }
    }

    /// Tray menu commands, and closing the window into the tray.
    pub fn handle_tray(&mut self, ctx: &egui::Context) {
        use crate::desktop::TrayCmd;
        let mut cmds: Vec<TrayCmd> = self.tray.as_ref().map(|t| t.rx.try_iter().collect()).unwrap_or_default();
        if self.show_rx.try_iter().count() > 0 {
            cmds.push(TrayCmd::Show);
        }
        for c in cmds {
            match c {
                TrayCmd::Show => self.show_from_tray(ctx),
                TrayCmd::PlayPause => self.toggle_play(),
                TrayCmd::Next => self.next(true, 0.0),
                TrayCmd::Prev => self.prev(),
                TrayCmd::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        // tray start: eframe shows the (cloaked) window after frame 1, so it
        // moves into the tray on frame 2
        if self.tray_start > 0 {
            self.tray_start -= 1;
            if self.tray_start == 0 {
                crate::desktop::hide_to_tray(self.hwnd);
            } else {
                ctx.request_repaint();
            }
        }
        let close = ctx.input(|i| i.viewport().close_requested());
        if close && !self.quitting && self.tray.is_some() && self.lib.settings.close_to_tray {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            crate::desktop::hide_to_tray(self.hwnd);
            self.hidden = true;
            // save now: a hidden app may be ended by a shutdown without warning
            self.save_now();
        }
        let song = self.current_song().map(|s| (s.title.clone(), s.artist.clone()));
        let playing = self.p.playing;
        if let Some(t) = self.tray.as_mut() {
            t.update(song.as_ref().map(|(a, b)| (a.as_str(), b.as_str())), playing);
        }
    }

    /// Remembers the window position and size, but only while the window is
    /// shown normally (a minimized window reports a bogus spot far off screen).
    pub fn track_window(&mut self, ctx: &egui::Context) {
        if self.hidden || self.tray_start > 0 || self.mini.is_some() {
            return;
        }
        let vp = ctx.input(|i| i.viewport().clone());
        if vp.minimized == Some(true) {
            return;
        }
        let maximized = vp.maximized == Some(true);
        let s = &mut self.lib.settings;
        if s.window_maximized != maximized {
            s.window_maximized = maximized;
        }
        if maximized {
            return;
        }
        if let (Some(outer), Some(inner)) = (vp.outer_rect, vp.inner_rect) {
            let r = [outer.min.x, outer.min.y, inner.width(), inner.height()];
            if r[2] >= 600.0 && r[3] >= 400.0 && r[0] > -5000.0 && r[1] > -5000.0 && s.window_rect != Some(r) {
                s.window_rect = Some(r);
            }
        }
    }

    pub fn set_tray(&mut self, ctx: &egui::Context, on: bool) {
        if on && self.tray.is_none() {
            self.tray = crate::desktop::Tray::new(self.hwnd, ctx.clone());
            if self.tray.is_none() {
                self.toast("Could not create the tray icon", ToastKind::Error);
            }
        } else if !on {
            // dropping the icon removes it from the notification area
            self.tray = None;
        }
    }

    /// Opens Now Playing, or goes back to where you were when it is open.
    pub fn toggle_now_playing(&mut self) {
        if self.view == View::NowPlaying {
            self.go_back();
        } else {
            self.navigate(View::NowPlaying);
        }
    }

    pub fn show_from_tray(&mut self, ctx: &egui::Context) {
        self.tray_start = 0;
        self.hidden = false;
        crate::desktop::show_window(self.hwnd);
        ctx.request_repaint();
    }

    fn handle_media_events(&mut self) {
        let events: Vec<MediaControlEvent> = match &self.media {
            Some(m) => m.rx.try_iter().collect(),
            None => return,
        };
        for e in events {
            match e {
                MediaControlEvent::Play => {
                    if !self.p.playing {
                        self.toggle_play()
                    }
                }
                MediaControlEvent::Pause => {
                    if self.p.playing {
                        self.toggle_play()
                    }
                }
                MediaControlEvent::Toggle => self.toggle_play(),
                MediaControlEvent::Next => self.next(true, 0.0),
                MediaControlEvent::Previous => self.prev(),
                MediaControlEvent::Stop => self.stop(),
                MediaControlEvent::SetPosition(p) => self.seek(p.0.as_secs_f64()),
                MediaControlEvent::SeekBy(dir, d) => {
                    let delta = d.as_secs_f64();
                    let t = match dir {
                        souvlaki::SeekDirection::Forward => self.p.position + delta,
                        souvlaki::SeekDirection::Backward => self.p.position - delta,
                    };
                    self.seek(t.max(0.0));
                }
                MediaControlEvent::Seek(dir) => {
                    let t = match dir {
                        souvlaki::SeekDirection::Forward => self.p.position + 10.0,
                        souvlaki::SeekDirection::Backward => self.p.position - 10.0,
                    };
                    self.seek(t.max(0.0));
                }
                MediaControlEvent::SetVolume(v) => self.set_volume(v as f32),
                MediaControlEvent::Raise => self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus),
                MediaControlEvent::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                MediaControlEvent::OpenUri(_) => {}
            }
        }
    }

    pub fn discord_enable(&mut self, on: bool) {
        self.discord.set_enabled(on);
    }

    pub fn set_media_controls(&mut self, on: bool) {
        self.lib.settings.media_controls = on;
        if !on {
            self.media = None;
        }
        self.mark_dirty();
    }

    /// Plays a song immediately, keeping the current queue around it.
    pub fn play_song_now(&mut self, id: &str) {
        if self.p.queue.is_empty() {
            self.play_list(vec![id.to_string()], 0, "Single");
            return;
        }
        self.finalize_listen(true);
        let at = if self.p.loaded { (self.p.pos + 1).min(self.p.queue.len()) } else { self.p.pos.min(self.p.queue.len()) };
        self.p.queue.insert(at, id.to_string());
        self.p.pos = at;
        self.load_current(0.0, false, 0.0);
    }

    // ------------------------------------------------------------------
    // actions from the UI
    // ------------------------------------------------------------------

    pub fn process_actions(&mut self) {
        let actions = std::mem::take(&mut self.actions);
        for a in actions {
            self.apply(a);
        }
    }

    fn apply(&mut self, a: Action) {
        match a {
            Action::PlayList { ids, start, context } => self.play_list(ids, start, &context),
            Action::PlayShuffled { ids, context } => self.play_shuffled(ids, &context),
            Action::PlayNext(ids) => {
                for id in ids.into_iter().rev() {
                    self.p.up_next.push_front(id);
                }
                self.toast("Will play next", ToastKind::Success);
                self.mark_dirty();
            }
            Action::AddToQueue(ids) => {
                let n = ids.len();
                self.p.up_next.extend(ids);
                self.toast(if n == 1 { "Added to queue".into() } else { format!("Added {n} songs to queue") }, ToastKind::Success);
                self.mark_dirty();
            }
            Action::JumpQueue(i) => {
                // index into queue after the current position
                let target = self.p.pos + 1 + i;
                if target < self.p.queue.len() {
                    self.finalize_listen(true);
                    self.p.pos = target;
                    self.load_current(0.0, false, 0.0);
                }
            }
            Action::JumpUpNext(i) => {
                if i < self.p.up_next.len() {
                    let drained: Vec<String> = self.p.up_next.drain(..=i).collect();
                    if let Some(id) = drained.last() {
                        self.play_song_now(id);
                    }
                }
            }
            Action::RemoveQueue(i) => {
                let target = self.p.pos + 1 + i;
                if target < self.p.queue.len() {
                    let id = self.p.queue.remove(target);
                    if let Some(o) = self.p.original.iter().position(|x| *x == id) {
                        self.p.original.remove(o);
                    }
                    self.mark_dirty();
                }
            }
            Action::RemoveUpNext(i) => {
                if i < self.p.up_next.len() {
                    self.p.up_next.remove(i);
                }
            }
            Action::ClearQueue => {
                self.p.up_next.clear();
                self.p.queue.truncate(self.p.pos + 1);
                self.mark_dirty();
            }
            Action::ToggleLike(id) => {
                let liked = self.lib.toggle_like(&id);
                self.toast(if liked { "Added to Liked Songs" } else { "Removed from Liked Songs" }, ToastKind::Success);
                self.mark_dirty();
            }
            Action::AddToPlaylist { pid, ids } => {
                let n = self.lib.add_to_playlist(&pid, &ids);
                let name = self.lib.playlist(&pid).map(|p| p.name.clone()).unwrap_or_default();
                if n == 0 {
                    self.toast(format!("Already in {name}"), ToastKind::Info);
                } else {
                    self.toast(format!("Added to {name}"), ToastKind::Success);
                }
                self.mark_dirty();
            }
            Action::NewPlaylistWith(ids) => self.modal = Modal::NewPlaylist { name: String::new(), add: ids },
            Action::RemoveFromPlaylist { pid, index } => {
                if let Some(p) = self.lib.playlist_mut(&pid) {
                    if index < p.songs.len() {
                        p.songs.remove(index);
                    }
                }
                self.mark_dirty();
            }
            Action::MoveInPlaylist { pid, from, to } => {
                if let Some(p) = self.lib.playlist_mut(&pid) {
                    if from < p.songs.len() {
                        let id = p.songs.remove(from);
                        let to = if to > from { to - 1 } else { to }.min(p.songs.len());
                        p.songs.insert(to, id);
                    }
                }
                self.mark_dirty();
            }
            Action::EditSong(id) => {
                if let Some(s) = self.lib.song(&id) {
                    self.modal = Modal::EditSong { id, title: s.title.clone(), artist: s.artist.clone(), album: s.album.clone() };
                }
            }
            Action::DeleteSongs(ids) => self.modal = Modal::DeleteSongs { ids, delete_files: true },
            Action::Reveal(id) => {
                if let Some(s) = self.lib.song(&id) {
                    util::reveal_in_folder(&s.file);
                }
            }
            Action::OpenUrl(u) => {
                let _ = open::that(u);
            }
            Action::Navigate(v) => {
                self.navigate(v);
            }
            Action::Download { item, play, playlist } => {
                if self.dl.enqueue(item, playlist, play) {
                    self.ctx.request_repaint();
                }
            }
            Action::DownloadMany { items, new_playlist } => {
                let pid = new_playlist.map(|name| self.lib.create_playlist(&name));
                let mut n = 0;
                for it in items {
                    if self.lib.songs.contains_key(&it.id) {
                        if let Some(pid) = &pid {
                            self.lib.add_to_playlist(pid, &[it.id.clone()]);
                        }
                        continue;
                    }
                    if self.dl.enqueue(it, pid.clone(), false) {
                        n += 1;
                    }
                }
                self.toast(format!("Queued {n} downloads"), ToastKind::Success);
                self.mark_dirty();
            }
            Action::Search(q) => self.run_search(q),
            Action::RefetchLyrics(id) => {
                if let Some(s) = self.lib.song(&id).cloned() {
                    self.ensure_lyrics(&s, true);
                }
            }
            Action::EditLyrics(id) => {
                let text = match self.lyrics.get(&id) {
                    Some(LyricsState::Found(l)) => l.plain.clone().unwrap_or_else(|| l.synced.iter().map(|(_, t)| t.clone()).collect::<Vec<_>>().join("\n")),
                    _ => String::new(),
                };
                self.modal = Modal::EditLyrics { id, text };
            }
            Action::RenamePlaylist(id) => {
                if let Some(p) = self.lib.playlist(&id) {
                    self.modal = Modal::RenamePlaylist { id, name: p.name.clone(), description: p.description.clone() };
                }
            }
            Action::DeletePlaylist(id) => self.modal = Modal::DeletePlaylist { id },
            Action::ExportPlaylist(id) => self.export_playlist(&id),
            Action::ImportFiles => {
                if let Some(files) = rfd::FileDialog::new()
                    .add_filter("Audio", &["mp3", "m4a", "aac", "flac", "wav", "ogg"])
                    .set_title("Import audio files")
                    .pick_files()
                {
                    self.import_paths(files);
                }
            }
            Action::TogglePlay => self.toggle_play(),
            Action::Next => self.next(true, 0.0),
            Action::Seek(t) => self.seek(t),
            Action::Toast(t) => self.toast(t, ToastKind::Info),
        }
    }

    fn export_playlist(&mut self, id: &str) {
        let Some(p) = self.lib.playlist(id).cloned() else { return };
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{}.m3u8", p.name))
            .add_filter("M3U playlist", &["m3u8", "m3u"])
            .save_file()
        else {
            return;
        };
        let mut out = String::from("#EXTM3U\n");
        for sid in &p.songs {
            if let Some(s) = self.lib.song(sid) {
                out.push_str(&format!("#EXTINF:{},{} - {}\n{}\n", s.duration as i64, s.artist, s.title, s.file.display()));
            }
        }
        match std::fs::write(&path, out) {
            Ok(_) => self.toast(format!("Exported {}", p.name), ToastKind::Success),
            Err(e) => self.toast(format!("Export failed: {e}"), ToastKind::Error),
        }
    }

    pub fn delete_songs(&mut self, ids: &[String], delete_files: bool) {
        let mut n = 0;
        for id in ids {
            if self.p.current.as_deref() == Some(id.as_str()) {
                self.stop();
                self.p.current = None;
            }
            if let Some(pos) = self.p.queue.iter().position(|x| x == id) {
                self.p.queue.remove(pos);
                if pos < self.p.pos {
                    self.p.pos -= 1;
                }
            }
            if let Some(s) = self.lib.remove_song(id) {
                // files the user imported themselves are never deleted
                if delete_files && !s.is_local() {
                    let _ = std::fs::remove_file(&s.file);
                }
                if let Some(a) = &s.artwork {
                    let _ = std::fs::remove_file(a);
                }
                n += 1;
            }
        }
        self.p.original.retain(|x| self.lib.songs.contains_key(x));
        self.p.up_next.retain(|x| self.lib.songs.contains_key(x));
        self.p.pos = self.p.pos.min(self.p.queue.len().saturating_sub(1));
        self.toast(if n == 1 { "Song removed".into() } else { format!("{n} songs removed") }, ToastKind::Success);
        self.mark_dirty();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.finalize_listen(false);
        self.write_session();
        let _ = self.lib.save();
    }
}

fn collect_audio(dir: &std::path::Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_audio(&p, out, depth + 1);
        } else {
            out.push(p);
        }
    }
}

fn window_handle(cc: &eframe::CreationContext) -> Option<*mut std::ffi::c_void> {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let h = cc.window_handle().ok()?;
        if let RawWindowHandle::Win32(w) = h.as_raw() {
            return Some(w.hwnd.get() as *mut std::ffi::c_void);
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = cc;
        None
    }
}

pub fn audio_eq_presets() -> &'static [(&'static str, [f32; 5])] {
    &[
        ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0]),
        ("Bass boost", [6.0, 3.5, 0.0, 0.0, 0.5]),
        ("Bass reducer", [-6.0, -3.0, 0.0, 0.0, 0.0]),
        ("Vocal", [-2.0, -1.0, 3.0, 3.5, 1.0]),
        ("Treble boost", [0.0, 0.0, 0.5, 3.5, 6.0]),
        ("Loudness", [5.0, 1.5, -1.0, 2.0, 5.0]),
        ("Acoustic", [3.0, 1.0, 1.5, 2.5, 2.0]),
        ("Electronic", [4.5, 2.0, -1.5, 2.0, 4.0]),
        ("Lo-fi", [2.0, 1.0, 0.0, -4.0, -8.0]),
    ]
}

pub const _EQ_BANDS: usize = audio::EQ_FREQS.len();

//! Audio engine. A dedicated thread owns the output stream and the sinks;
//! the UI talks to it through commands and reads a shared status.
//! Features: smooth fades on pause and play, crossfading between tracks,
//! a live 5 band equalizer and a sample tap for the spectrum visualizer.

use crossbeam_channel::{unbounded, Receiver, RecvTimeoutError, Sender};
use parking_lot::Mutex;
use rodio::source::SeekError;
use rodio::{OutputStream, Sink, Source};
use std::collections::VecDeque;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const EQ_FREQS: [f32; 5] = [60.0, 250.0, 1000.0, 4000.0, 12000.0];
pub const EQ_LABELS: [&str; 5] = ["60", "250", "1k", "4k", "12k"];
pub const TAP_SIZE: usize = 4096;

pub enum Cmd {
    Load { path: PathBuf, gen: u64, start_at: f64, paused: bool, crossfade: f32 },
    Play,
    Pause,
    Stop,
    Seek(f64),
    Volume(f32),
    Speed(f32),
    FadeOnPause(bool),
}

#[derive(Clone, Default, Debug)]
pub struct Status {
    pub gen: u64,
    pub loaded: bool,
    pub playing: bool,
    pub position: f64,
    pub duration: Option<f64>,
    pub finished_gen: Option<u64>,
    pub error: Option<(u64, String)>,
    pub device_error: Option<String>,
}

pub struct EqParams {
    pub enabled: AtomicBool,
    gains: [AtomicU32; 5],
    version: AtomicU32,
}

impl EqParams {
    fn new() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            gains: Default::default(),
            version: AtomicU32::new(1),
        }
    }
    pub fn set(&self, enabled: bool, gains: [f32; 5]) {
        self.enabled.store(enabled, Ordering::Relaxed);
        for (a, g) in self.gains.iter().zip(gains) {
            a.store(g.to_bits(), Ordering::Relaxed);
        }
        self.version.fetch_add(1, Ordering::Relaxed);
    }
    fn gains(&self) -> [f32; 5] {
        let mut g = [0.0; 5];
        for (o, a) in g.iter_mut().zip(&self.gains) {
            *o = f32::from_bits(a.load(Ordering::Relaxed));
        }
        g
    }
}

pub struct Tap {
    pub enabled: AtomicBool,
    pub buf: Mutex<VecDeque<f32>>,
    pub sample_rate: AtomicU32,
}

pub struct Engine {
    tx: Sender<Cmd>,
    pub status: Arc<Mutex<Status>>,
    pub eq: Arc<EqParams>,
    pub tap: Arc<Tap>,
}

impl Engine {
    pub fn new(ctx: eframe::egui::Context) -> Self {
        let (tx, rx) = unbounded();
        let status = Arc::new(Mutex::new(Status::default()));
        let eq = Arc::new(EqParams::new());
        let tap = Arc::new(Tap {
            enabled: AtomicBool::new(false),
            buf: Mutex::new(VecDeque::with_capacity(TAP_SIZE)),
            sample_rate: AtomicU32::new(44100),
        });
        {
            let status = status.clone();
            let eq = eq.clone();
            let tap = tap.clone();
            std::thread::Builder::new()
                .name("audio".into())
                .spawn(move || audio_thread(rx, status, eq, tap, ctx))
                .expect("audio thread");
        }
        Self { tx, status, eq, tap }
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn status(&self) -> Status {
        self.status.lock().clone()
    }
}

struct Track {
    sink: Sink,
    gen: u64,
    gain: f32,
    target: f32,
    rate: f32,
    pause_when_silent: bool,
    duration: Option<f64>,
}

impl Track {
    fn apply(&self, master: f32) {
        // equal power curve sounds natural for fades
        let g = (self.gain.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2).sin();
        self.sink.set_volume(master * master * g);
    }
}

/// Runs the engine and restarts it if it ever panics, so one bad file can
/// not leave the app silent until the next launch.
fn audio_thread(
    rx: Receiver<Cmd>,
    status: Arc<Mutex<Status>>,
    eq: Arc<EqParams>,
    tap: Arc<Tap>,
    ctx: eframe::egui::Context,
) {
    // survives restarts so volume and speed stay as the user set them
    let mut cfg = (0.8f32, 1.0f32, true);
    loop {
        let run = std::panic::AssertUnwindSafe(|| engine_loop(&rx, &status, &eq, &tap, &ctx, &mut cfg));
        if std::panic::catch_unwind(run).is_ok() {
            return;
        }
        {
            let mut st = status.lock();
            let gen = st.gen;
            st.error = Some((gen, "The audio engine hit an error and was restarted".into()));
            st.loaded = false;
            st.playing = false;
        }
        ctx.request_repaint();
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn engine_loop(
    rx: &Receiver<Cmd>,
    status: &Arc<Mutex<Status>>,
    eq: &Arc<EqParams>,
    tap: &Arc<Tap>,
    ctx: &eframe::egui::Context,
    cfg: &mut (f32, f32, bool),
) {
    let (stream, handle) = match OutputStream::try_default() {
        Ok(s) => s,
        Err(e) => {
            status.lock().device_error = Some(format!("No audio output device: {e}"));
            // keep draining commands so senders never block
            while rx.recv().is_ok() {}
            return;
        }
    };
    let _keep = stream;
    let (mut master, mut speed, mut fade_on_pause) = *cfg;
    let mut current: Option<Track> = None;
    let mut fading: Vec<Track> = Vec::new();
    let mut last = Instant::now();
    const PAUSE_FADE: f32 = 0.14;

    loop {
        // fast ticks only while sound is moving; a paused track needs none
        let busy = !fading.is_empty()
            || current.as_ref().is_some_and(|t| !t.sink.is_paused() || (t.gain - t.target).abs() > f32::EPSILON);
        let timeout = if busy { 15 } else { 250 };
        match rx.recv_timeout(Duration::from_millis(timeout)) {
            Ok(cmd) => match cmd {
                Cmd::Load { path, gen, start_at, paused, crossfade } => {
                    match open_source(&path, eq.clone(), tap.clone()) {
                        Ok((src, duration)) => {
                            let sink = match Sink::try_new(&handle) {
                                Ok(s) => s,
                                Err(e) => {
                                    status.lock().error = Some((gen, e.to_string()));
                                    continue;
                                }
                            };
                            sink.set_speed(speed);
                            sink.append(src);
                            if start_at > 0.5 {
                                let _ = sink.try_seek(Duration::from_secs_f64(start_at));
                            }
                            let mut track = Track {
                                sink,
                                gen,
                                gain: 1.0,
                                target: 1.0,
                                rate: 0.0,
                                pause_when_silent: false,
                                duration,
                            };
                            if let Some(mut old) = current.take() {
                                let old_playing = !old.sink.is_paused();
                                if crossfade > 0.05 && old_playing && !paused {
                                    old.target = 0.0;
                                    old.rate = 1.0 / crossfade;
                                    old.pause_when_silent = false;
                                    fading.push(old);
                                    track.gain = 0.0;
                                    track.rate = 1.0 / crossfade;
                                } else {
                                    old.sink.stop();
                                }
                            }
                            if paused {
                                track.sink.pause();
                            }
                            track.apply(master);
                            current = Some(track);
                            let mut st = status.lock();
                            st.gen = gen;
                            st.loaded = true;
                            st.duration = duration;
                            st.position = start_at;
                            st.playing = !paused;
                            st.error = None;
                        }
                        Err(e) => {
                            let mut st = status.lock();
                            st.error = Some((gen, e));
                        }
                    }
                }
                Cmd::Play => {
                    if let Some(t) = current.as_mut() {
                        t.pause_when_silent = false;
                        if t.sink.is_paused() {
                            if fade_on_pause {
                                t.gain = 0.0;
                                t.rate = 1.0 / PAUSE_FADE;
                            } else {
                                t.gain = 1.0;
                            }
                            t.apply(master);
                            t.sink.play();
                        }
                        t.target = 1.0;
                        t.rate = 1.0 / PAUSE_FADE;
                    }
                }
                Cmd::Pause => {
                    if let Some(t) = current.as_mut() {
                        if fade_on_pause && !t.sink.is_paused() {
                            t.target = 0.0;
                            t.rate = 1.0 / PAUSE_FADE;
                            t.pause_when_silent = true;
                        } else {
                            t.sink.pause();
                        }
                    }
                    for f in fading.drain(..) {
                        f.sink.stop();
                    }
                }
                Cmd::Stop => {
                    if let Some(t) = current.take() {
                        t.sink.stop();
                    }
                    for f in fading.drain(..) {
                        f.sink.stop();
                    }
                    let mut st = status.lock();
                    st.loaded = false;
                    st.playing = false;
                    st.position = 0.0;
                }
                Cmd::Seek(secs) => {
                    if let Some(t) = current.as_ref() {
                        let mut target = secs.max(0.0);
                        if let Some(d) = t.duration {
                            target = target.min((d - 0.25).max(0.0));
                        }
                        if t.sink.try_seek(Duration::from_secs_f64(target)).is_ok() {
                            status.lock().position = target;
                        }
                        tap.buf.lock().clear();
                    }
                }
                Cmd::Volume(v) => {
                    master = v.clamp(0.0, 1.0);
                    if let Some(t) = &current {
                        t.apply(master);
                    }
                    for f in &fading {
                        f.apply(master);
                    }
                }
                Cmd::Speed(s) => {
                    speed = s.clamp(0.5, 2.0);
                    if let Some(t) = &current {
                        t.sink.set_speed(speed);
                    }
                }
                Cmd::FadeOnPause(b) => fade_on_pause = b,
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        *cfg = (master, speed, fade_on_pause);
        let dt = last.elapsed().as_secs_f32();
        last = Instant::now();

        // fades
        if let Some(t) = current.as_mut() {
            if (t.gain - t.target).abs() > f32::EPSILON {
                let step = t.rate * dt;
                t.gain = if t.gain < t.target { (t.gain + step).min(t.target) } else { (t.gain - step).max(t.target) };
                t.apply(master);
            }
            if t.pause_when_silent && t.gain <= 0.0 {
                t.sink.pause();
                t.pause_when_silent = false;
            }
        }
        fading.retain_mut(|f| {
            f.gain = (f.gain - f.rate * dt).max(0.0);
            f.apply(master);
            if f.gain <= 0.0 || f.sink.empty() {
                f.sink.stop();
                false
            } else {
                true
            }
        });

        // status
        let mut repaint = false;
        if let Some(t) = &current {
            let mut st = status.lock();
            if t.sink.empty() {
                st.finished_gen = Some(t.gen);
                st.playing = false;
                st.loaded = false;
                repaint = true;
            } else {
                st.position = t.sink.get_pos().as_secs_f64();
                st.playing = !t.sink.is_paused() && !t.pause_when_silent;
            }
        }
        if current.as_ref().is_some_and(|t| t.sink.empty()) {
            current = None;
        }
        if repaint {
            ctx.request_repaint();
        }
    }
}

fn open_source(
    path: &PathBuf,
    eq: Arc<EqParams>,
    tap: Arc<Tap>,
) -> Result<(impl Source<Item = f32> + Send + 'static, Option<f64>), String> {
    // A decoder bug must never take the whole audio thread down.
    let dec = std::panic::catch_unwind(|| FileDecoder::open(path))
        .map_err(|_| "The decoder crashed on this file".to_string())??;
    let duration = dec.total.map(|d| d.as_secs_f64()).filter(|d| *d > 0.0);
    let src = Equalizer::new(dec, eq);
    tap.sample_rate.store(src.sample_rate(), Ordering::Relaxed);
    Ok((TapSource::new(src, tap), duration))
}

// ---------------------------------------------------------------------------
// Decoder: Symphonia straight from the file. rodio's own wrapper panics on
// some valid M4A files, so this one reports errors instead of crashing.
// ---------------------------------------------------------------------------

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder as CodecDecoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

struct FileDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn CodecDecoder>,
    track_id: u32,
    buf: Option<SampleBuffer<f32>>,
    pos: usize,
    len: usize,
    skip: usize,
    channels: u16,
    sample_rate: u32,
    total: Option<Duration>,
    errors: u32,
}

impl FileDecoder {
    fn open(path: &PathBuf) -> Result<Self, String> {
        match Self::open_with(path, true) {
            Ok(d) => Ok(d),
            // some files only probe without gapless trimming
            Err(_) => Self::open_with(path, false),
        }
    }

    fn open_with(path: &PathBuf, gapless: bool) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("Cannot open file: {e}"))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let opts = FormatOptions { enable_gapless: gapless, ..Default::default() };
        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &opts, &MetadataOptions::default())
            .map_err(|e| format!("Unsupported audio: {e}"))?;
        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or("No playable audio track")?;
        let params = track.codec_params.clone();
        let decoder = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|e| format!("Unsupported codec: {e}"))?;
        let total = params.time_base.zip(params.n_frames).map(|(tb, n)| {
            let t = tb.calc_time(n);
            Duration::from_secs(t.seconds) + Duration::from_secs_f64(t.frac)
        });
        let mut d = Self {
            track_id: track.id,
            format,
            decoder,
            buf: None,
            pos: 0,
            len: 0,
            skip: 0,
            channels: params.channels.map(|c| c.count() as u16).unwrap_or(2).max(1),
            sample_rate: params.sample_rate.unwrap_or(44100),
            total,
            errors: 0,
        };
        // decode the first packet now so a broken file fails here, not mid playback
        if !d.refill() {
            return Err("The file contains no audio".into());
        }
        Ok(d)
    }

    /// Decodes packets until there are samples. Returns false at the end.
    fn refill(&mut self) -> bool {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => return false,
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(audio) => {
                    let spec = *audio.spec();
                    let cap = audio.capacity() as u64;
                    let fits = self.buf.as_ref().is_some_and(|b| b.capacity() as u64 >= cap * spec.channels.count() as u64)
                        && self.channels as usize == spec.channels.count();
                    if !fits {
                        self.buf = Some(SampleBuffer::new(cap, spec));
                    }
                    self.channels = spec.channels.count().max(1) as u16;
                    self.sample_rate = spec.rate;
                    let buf = self.buf.as_mut().unwrap();
                    buf.copy_interleaved_ref(audio);
                    self.len = buf.len();
                    self.pos = 0;
                    if self.skip > 0 {
                        let n = self.skip.min(self.len);
                        self.pos = n;
                        self.skip -= n;
                    }
                    if self.pos < self.len {
                        self.errors = 0;
                        return true;
                    }
                }
                Err(SymError::DecodeError(_)) | Err(SymError::IoError(_)) => {
                    // skip a corrupt packet, give up after many in a row
                    self.errors += 1;
                    if self.errors > 50 {
                        return false;
                    }
                }
                Err(SymError::ResetRequired) => {
                    self.decoder.reset();
                }
                Err(_) => return false,
            }
        }
    }
}

impl Iterator for FileDecoder {
    type Item = f32;
    #[inline]
    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.len && !self.refill() {
            return None;
        }
        let s = self.buf.as_ref()?.samples()[self.pos];
        self.pos += 1;
        Some(s)
    }
}

impl Source for FileDecoder {
    // Channels and sample rate never change within a file, so this is one
    // endless span. Reporting packet sized spans made rodio restart its
    // resampler every packet (and sometimes mid frame), which turned every
    // song that needs resampling into noise.
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.total
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let time = Time::new(pos.as_secs(), pos.subsec_nanos() as f64 / 1e9);
        let seeked = self
            .format
            .seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track_id) })
            .map_err(|e| SeekError::Other(Box::new(std::io::Error::other(e.to_string()))))?;
        self.decoder.reset();
        // the reader lands on a packet boundary; drop frames up to the exact spot
        let frames = seeked.required_ts.saturating_sub(seeked.actual_ts) as usize;
        self.skip = frames * self.channels as usize;
        self.pos = 0;
        self.len = 0;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Equalizer: low shelf, three peaking bands, high shelf (RBJ biquads)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Coeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

#[derive(Clone, Copy, Default)]
struct BiquadState {
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

fn design(kind: usize, freq: f32, gain_db: f32, sr: f32) -> Coeffs {
    let a = 10f32.powf(gain_db / 40.0);
    let w0 = 2.0 * std::f32::consts::PI * (freq / sr).min(0.49);
    let (sin, cos) = w0.sin_cos();
    let (b0, b1, b2, a0, a1, a2);
    match kind {
        0 => {
            // low shelf, slope 1
            let alpha = sin / 2.0 * (2.0f32).sqrt();
            let sq = 2.0 * a.sqrt() * alpha;
            b0 = a * ((a + 1.0) - (a - 1.0) * cos + sq);
            b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos);
            b2 = a * ((a + 1.0) - (a - 1.0) * cos - sq);
            a0 = (a + 1.0) + (a - 1.0) * cos + sq;
            a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos);
            a2 = (a + 1.0) + (a - 1.0) * cos - sq;
        }
        4 => {
            let alpha = sin / 2.0 * (2.0f32).sqrt();
            let sq = 2.0 * a.sqrt() * alpha;
            b0 = a * ((a + 1.0) + (a - 1.0) * cos + sq);
            b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos);
            b2 = a * ((a + 1.0) + (a - 1.0) * cos - sq);
            a0 = (a + 1.0) - (a - 1.0) * cos + sq;
            a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos);
            a2 = (a + 1.0) - (a - 1.0) * cos - sq;
        }
        _ => {
            let q = 1.1;
            let alpha = sin / (2.0 * q);
            b0 = 1.0 + alpha * a;
            b1 = -2.0 * cos;
            b2 = 1.0 - alpha * a;
            a0 = 1.0 + alpha / a;
            a1 = -2.0 * cos;
            a2 = 1.0 - alpha / a;
        }
    }
    Coeffs { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
}

const MAX_CH: usize = 8;

struct Equalizer<S> {
    inner: S,
    params: Arc<EqParams>,
    seen_version: u32,
    active: bool,
    coeffs: [Coeffs; 5],
    state: [[BiquadState; 5]; MAX_CH],
    preamp: f32,
    channel: usize,
    counter: u32,
}

impl<S: Source<Item = f32>> Equalizer<S> {
    fn new(inner: S, params: Arc<EqParams>) -> Self {
        let mut e = Self {
            inner,
            params,
            seen_version: 0,
            active: false,
            coeffs: [Coeffs::default(); 5],
            state: [[BiquadState::default(); 5]; MAX_CH],
            preamp: 1.0,
            channel: 0,
            counter: 0,
        };
        e.refresh();
        e
    }

    fn refresh(&mut self) {
        let v = self.params.version.load(Ordering::Relaxed);
        if v == self.seen_version {
            return;
        }
        self.seen_version = v;
        let gains = self.params.gains();
        let enabled = self.params.enabled.load(Ordering::Relaxed);
        self.active = enabled && gains.iter().any(|g| g.abs() > 0.05);
        let sr = self.inner.sample_rate() as f32;
        for i in 0..5 {
            self.coeffs[i] = design(i, EQ_FREQS[i], gains[i], sr);
        }
        let max_boost = gains.iter().cloned().fold(0.0f32, f32::max);
        self.preamp = 10f32.powf(-max_boost * 0.7 / 20.0);
    }
}

impl<S: Source<Item = f32>> Iterator for Equalizer<S> {
    type Item = f32;
    #[inline]
    fn next(&mut self) -> Option<f32> {
        let x = self.inner.next()?;
        self.counter = self.counter.wrapping_add(1);
        if self.counter % 1024 == 0 {
            self.refresh();
        }
        let channels = (self.inner.channels() as usize).clamp(1, MAX_CH);
        let ch = self.channel % channels;
        self.channel = (ch + 1) % channels;
        if !self.active {
            return Some(x);
        }
        let mut y = x * self.preamp;
        for b in 0..5 {
            let c = self.coeffs[b];
            let s = &mut self.state[ch][b];
            let out = c.b0 * y + c.b1 * s.x1 + c.b2 * s.x2 - c.a1 * s.y1 - c.a2 * s.y2;
            s.x2 = s.x1;
            s.x1 = y;
            s.y2 = s.y1;
            s.y1 = out;
            y = out;
        }
        // gentle soft clip so boosts never crackle
        Some(if y.abs() > 0.95 { y.signum() * (0.95 + (y.abs() - 0.95).tanh() * 0.05) } else { y })
    }
}

impl<S: Source<Item = f32>> Source for Equalizer<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.inner.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.state = [[BiquadState::default(); 5]; MAX_CH];
        self.channel = 0;
        self.inner.try_seek(pos)
    }
}

// ---------------------------------------------------------------------------
// Tap: copies a mono mix of the signal for the visualizer
// ---------------------------------------------------------------------------

struct TapSource<S> {
    inner: S,
    tap: Arc<Tap>,
    local: Vec<f32>,
    acc: f32,
    channel: usize,
}

impl<S: Source<Item = f32>> TapSource<S> {
    fn new(inner: S, tap: Arc<Tap>) -> Self {
        Self { inner, tap, local: Vec::with_capacity(1024), acc: 0.0, channel: 0 }
    }
}

impl<S: Source<Item = f32>> Iterator for TapSource<S> {
    type Item = f32;
    #[inline]
    fn next(&mut self) -> Option<f32> {
        let x = self.inner.next()?;
        if self.tap.enabled.load(Ordering::Relaxed) {
            let channels = self.inner.channels().max(1) as usize;
            self.acc += x;
            self.channel += 1;
            if self.channel >= channels {
                self.local.push(self.acc / channels as f32);
                self.acc = 0.0;
                self.channel = 0;
                if self.local.len() >= 512 {
                    let mut b = self.tap.buf.lock();
                    b.extend(self.local.drain(..));
                    let excess = b.len().saturating_sub(TAP_SIZE);
                    b.drain(..excess);
                }
            }
        }
        Some(x)
    }
}

impl<S: Source<Item = f32>> Source for TapSource<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.inner.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.local.clear();
        self.channel = 0;
        self.acc = 0.0;
        self.inner.try_seek(pos)
    }
}

/// Turns the tapped samples into smoothed spectrum bars (0..1).
pub struct Spectrum {
    fft: Arc<dyn rustfft::Fft<f32>>,
    pub bars: Vec<f32>,
    pub peak: f32,
}

impl Spectrum {
    pub const N: usize = 2048;

    pub fn new(bars: usize) -> Self {
        let mut planner = rustfft::FftPlanner::new();
        Self { fft: planner.plan_fft_forward(Self::N), bars: vec![0.0; bars], peak: 0.0 }
    }

    pub fn update(&mut self, tap: &Tap, dt: f32, playing: bool) {
        use rustfft::num_complex::Complex;
        let samples: Vec<f32> = {
            let b = tap.buf.lock();
            if b.len() < Self::N || !playing {
                Vec::new()
            } else {
                b.iter().skip(b.len() - Self::N).cloned().collect()
            }
        };
        let n_bars = self.bars.len();
        let mut target = vec![0.0f32; n_bars];
        if !samples.is_empty() {
            let mut buf: Vec<Complex<f32>> = samples
                .iter()
                .enumerate()
                .map(|(i, &s)| {
                    let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (Self::N as f32 - 1.0)).cos();
                    Complex::new(s * w, 0.0)
                })
                .collect();
            self.fft.process(&mut buf);
            let sr = tap.sample_rate.load(Ordering::Relaxed).max(8000) as f32;
            let bin_hz = sr / Self::N as f32;
            let (f_lo, f_hi) = (40.0f32, 16000.0f32.min(sr / 2.0));
            for (i, t) in target.iter_mut().enumerate() {
                let a = f_lo * (f_hi / f_lo).powf(i as f32 / n_bars as f32);
                let b = f_lo * (f_hi / f_lo).powf((i + 1) as f32 / n_bars as f32);
                let lo = ((a / bin_hz) as usize).max(1);
                let hi = ((b / bin_hz) as usize).max(lo + 1).min(Self::N / 2);
                let mut m = 0.0f32;
                for c in &buf[lo..hi] {
                    m = m.max(c.norm());
                }
                let db = 20.0 * (m / (Self::N as f32 / 4.0) + 1e-9).log10();
                // tilt so highs are visible
                let tilt = (i as f32 / n_bars as f32) * 12.0;
                *t = ((db + tilt + 62.0) / 58.0).clamp(0.0, 1.0);
            }
        }
        let mut peak = 0.0f32;
        for (bar, t) in self.bars.iter_mut().zip(target) {
            let k = if t > *bar { 1.0 - (-dt * 28.0).exp() } else { 1.0 - (-dt * 7.0).exp() };
            *bar += (t - *bar) * k;
            peak = peak.max(*bar);
        }
        self.peak = peak;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 48 kHz file played on a 44.1 kHz device must come out clean.
    /// This used to turn into noise because rodio restarted its resampler
    /// on every packet.
    #[test]
    fn resampling_stays_clean() {
        let rate = 48000u32;
        let freq = 440.0f32;
        let n = (rate * 3) as usize;
        let mut pcm: Vec<u8> = Vec::with_capacity(n * 4);
        for i in 0..n {
            let v = ((2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin() * 0.5 * 32767.0) as i16;
            pcm.extend_from_slice(&v.to_le_bytes());
            pcm.extend_from_slice(&v.to_le_bytes());
        }
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(&pcm);
        let path = std::env::temp_dir().join(format!("melodify-resample-{}.wav", std::process::id()));
        std::fs::write(&path, wav).unwrap();

        let dec = FileDecoder::open(&path).unwrap();
        let src = Equalizer::new(dec, Arc::new(EqParams::new()));
        let out: Vec<f32> = rodio::source::UniformSourceIterator::<_, f32>::new(src, 2, 44100).collect();
        let _ = std::fs::remove_file(&path);

        // compare the middle second against an ideal 44.1 kHz sine
        let (mut sig, mut err) = (0.0f64, 0.0f64);
        for i in 44100..88200 {
            let ideal = (2.0 * std::f32::consts::PI * freq * i as f32 / 44100.0).sin() * 0.5;
            for ch in 0..2 {
                let y = out[i * 2 + ch];
                sig += (ideal * ideal) as f64;
                err += ((y - ideal) * (y - ideal)) as f64;
            }
        }
        let snr = 10.0 * (sig / err).log10();
        println!("snr {snr:.1} dB");
        assert!(snr > 40.0, "resampled output is noisy: {snr:.1} dB");
    }

    /// `cargo test engine_plays -- --ignored --nocapture`: plays a library
    /// file for a moment, seeks, pauses and checks the reported position.
    #[test]
    #[ignore]
    fn engine_plays() {
        let dir = crate::paths::paths().music.clone();
        let file = match std::env::var_os("MELODIFY_TEST_FILE") {
            Some(f) => PathBuf::from(f),
            None => {
                let Some(f) = std::fs::read_dir(&dir).ok().and_then(|mut d| d.find_map(|e| e.ok().map(|e| e.path()))) else {
                    return;
                };
                f
            }
        };
        println!("file: {}", file.display());
        let engine = Engine::new(eframe::egui::Context::default());
        engine.send(Cmd::Volume(0.15));
        engine.eq.set(true, [4.0, 1.0, 0.0, 1.0, 3.0]);
        engine.tap.enabled.store(true, Ordering::Relaxed);
        engine.send(Cmd::Load { path: file, gen: 1, start_at: 0.0, paused: false, crossfade: 0.0 });
        std::thread::sleep(Duration::from_millis(1500));
        let a = engine.status();
        println!("after 1.5s: {a:?}");
        assert!(a.error.is_none() && a.device_error.is_none());
        assert!(a.playing && a.position > 0.8, "position should advance");
        engine.send(Cmd::Seek(60.0));
        std::thread::sleep(Duration::from_millis(600));
        let b = engine.status();
        println!("after seek: {b:?}");
        assert!(b.position >= 60.0 && b.position < 62.0);
        let mut spec = Spectrum::new(32);
        spec.update(&engine.tap, 0.1, true);
        println!("spectrum peak: {:.2}", spec.peak);
        assert!(spec.peak > 0.0);
        engine.send(Cmd::Pause);
        std::thread::sleep(Duration::from_millis(500));
        let c = engine.status();
        println!("after pause: {c:?}");
        assert!(!c.playing);
    }

    /// `cargo test decodes_library -- --ignored --nocapture`: opens every
    /// file in the music folder, decodes a second and seeks to the middle.
    #[test]
    #[ignore]
    fn decodes_library() {
        let mut bad = Vec::new();
        let mut n = 0;
        for e in std::fs::read_dir(&crate::paths::paths().music).unwrap().flatten() {
            let path = e.path();
            n += 1;
            match FileDecoder::open(&path) {
                Ok(mut d) => {
                    let rate = d.sample_rate() as usize * d.channels() as usize;
                    let got = d.by_ref().take(rate).count();
                    let mid = d.total.map(|t| t / 2).unwrap_or(Duration::from_secs(10));
                    let seek = d.try_seek(mid);
                    if got < rate / 2 || seek.is_err() || d.next().is_none() {
                        bad.push(format!("{}: decoded {got}, seek {:?}", path.display(), seek.err().map(|e| e.to_string())));
                    }
                }
                Err(err) => bad.push(format!("{}: {err}", path.display())),
            }
        }
        println!("{n} files, {} problems", bad.len());
        for b in &bad {
            println!("  {b}");
        }
        assert!(bad.is_empty());
    }
}

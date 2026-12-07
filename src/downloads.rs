//! Download queue with concurrent workers and live progress.

use crate::library::AudioFormat;
use crate::ytdlp::{self, SearchResult};
use crossbeam_channel::{unbounded, Receiver, Sender};
use parking_lot::Mutex;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobState {
    Queued,
    Running,
    Converting,
    Done,
    Failed,
    Cancelled,
}

impl JobState {
    pub fn is_active(self) -> bool {
        matches!(self, JobState::Queued | JobState::Running | JobState::Converting)
    }
}

pub struct Job {
    pub key: u64,
    pub item: SearchResult,
    pub state: JobState,
    pub progress: f32,
    pub speed: String,
    pub eta: String,
    pub error: Option<String>,
    pub playlist: Option<String>,
    pub play_when_done: bool,
    pub finished_at: Option<Instant>,
    child: Option<Arc<Mutex<Option<Child>>>>,
}

pub enum DlEvent {
    Progress { key: u64, pct: f32, speed: String, eta: String },
    Converting { key: u64 },
    Finished { key: u64, file: PathBuf },
    Failed { key: u64, error: String },
}

pub struct Finished {
    pub item: SearchResult,
    pub file: PathBuf,
    pub playlist: Option<String>,
    pub play_when_done: bool,
}

pub struct DownloadManager {
    pub jobs: Vec<Job>,
    next_key: u64,
    tx: Sender<DlEvent>,
    rx: Receiver<DlEvent>,
}

impl Default for DownloadManager {
    fn default() -> Self {
        let (tx, rx) = unbounded();
        Self { jobs: Vec::new(), next_key: 1, tx, rx }
    }
}

pub struct StartParams<'a> {
    pub ytdlp: Option<&'a PathBuf>,
    pub ffmpeg: Option<&'a PathBuf>,
    pub out_dir: &'a PathBuf,
    pub format: AudioFormat,
    pub concurrency: usize,
    pub ctx: &'a eframe::egui::Context,
}

impl DownloadManager {
    pub fn is_queued(&self, video_id: &str) -> bool {
        self.jobs.iter().any(|j| j.item.id == video_id && j.state.is_active())
    }

    pub fn job_for(&self, video_id: &str) -> Option<&Job> {
        self.jobs.iter().rev().find(|j| j.item.id == video_id)
    }

    pub fn enqueue(&mut self, item: SearchResult, playlist: Option<String>, play_when_done: bool) -> bool {
        if self.is_queued(&item.id) {
            return false;
        }
        self.jobs.push(Job {
            key: self.next_key,
            item,
            state: JobState::Queued,
            progress: 0.0,
            speed: String::new(),
            eta: String::new(),
            error: None,
            playlist,
            play_when_done,
            finished_at: None,
            child: None,
        });
        self.next_key += 1;
        true
    }

    pub fn active_count(&self) -> usize {
        self.jobs.iter().filter(|j| j.state.is_active()).count()
    }

    pub fn overall_progress(&self) -> Option<f32> {
        let active: Vec<&Job> = self.jobs.iter().filter(|j| j.state.is_active()).collect();
        if active.is_empty() {
            return None;
        }
        Some(active.iter().map(|j| j.progress).sum::<f32>() / active.len() as f32)
    }

    pub fn cancel(&mut self, key: u64) {
        if let Some(j) = self.jobs.iter_mut().find(|j| j.key == key) {
            if let Some(c) = &j.child {
                if let Some(child) = c.lock().as_mut() {
                    let _ = child.kill();
                }
            }
            if j.state.is_active() {
                j.state = JobState::Cancelled;
            }
        }
    }

    pub fn retry(&mut self, key: u64) {
        if let Some(j) = self.jobs.iter_mut().find(|j| j.key == key) {
            if matches!(j.state, JobState::Failed | JobState::Cancelled) {
                j.state = JobState::Queued;
                j.progress = 0.0;
                j.error = None;
            }
        }
    }

    pub fn clear_finished(&mut self) {
        self.jobs.retain(|j| j.state.is_active());
    }

    /// Processes worker events, starts queued jobs. Returns finished downloads.
    pub fn update(&mut self, p: StartParams) -> (Vec<Finished>, Vec<(String, String)>) {
        let mut done = Vec::new();
        let mut failed = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                DlEvent::Progress { key, pct, speed, eta } => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.key == key) {
                        if j.state == JobState::Running {
                            j.progress = pct.clamp(0.0, 1.0) * 0.95;
                            j.speed = speed;
                            j.eta = eta;
                        }
                    }
                }
                DlEvent::Converting { key } => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.key == key) {
                        if j.state == JobState::Running {
                            j.state = JobState::Converting;
                            j.progress = 0.96;
                        }
                    }
                }
                DlEvent::Finished { key, file } => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.key == key) {
                        j.child = None;
                        if j.state != JobState::Cancelled {
                            j.state = JobState::Done;
                            j.progress = 1.0;
                            j.finished_at = Some(Instant::now());
                            done.push(Finished {
                                item: j.item.clone(),
                                file,
                                playlist: j.playlist.clone(),
                                play_when_done: j.play_when_done,
                            });
                        }
                    }
                }
                DlEvent::Failed { key, error } => {
                    if let Some(j) = self.jobs.iter_mut().find(|j| j.key == key) {
                        j.child = None;
                        if j.state != JobState::Cancelled {
                            j.state = JobState::Failed;
                            failed.push((j.item.title.clone(), error.clone()));
                            j.error = Some(error);
                        }
                    }
                }
            }
        }

        let running = self
            .jobs
            .iter()
            .filter(|j| matches!(j.state, JobState::Running | JobState::Converting))
            .count();
        let free = p.concurrency.max(1).saturating_sub(running);
        let to_start: Vec<u64> = self
            .jobs
            .iter()
            .filter(|j| j.state == JobState::Queued)
            .take(free)
            .map(|j| j.key)
            .collect();
        for key in to_start {
            let Some(bin) = p.ytdlp.cloned() else {
                if let Some(j) = self.jobs.iter_mut().find(|j| j.key == key) {
                    j.state = JobState::Failed;
                    j.error = Some("yt-dlp was not found. Install it or set its path in Settings.".into());
                }
                continue;
            };
            let Some(j) = self.jobs.iter_mut().find(|j| j.key == key) else { continue };
            j.state = JobState::Running;
            let slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
            j.child = Some(slot.clone());
            let url = j.item.url();
            let tx = self.tx.clone();
            let ctx = p.ctx.clone();
            let out_dir = p.out_dir.clone();
            let ffmpeg = p.ffmpeg.cloned();
            let format = p.format;
            std::thread::spawn(move || {
                let res = run_job(&bin, ffmpeg.as_deref(), &url, &out_dir, format, key, &tx, &ctx, &slot);
                let _ = tx.send(match res {
                    Ok(file) => DlEvent::Finished { key, file },
                    Err(error) => DlEvent::Failed { key, error },
                });
                ctx.request_repaint();
            });
        }
        (done, failed)
    }
}

#[allow(clippy::too_many_arguments)]
fn run_job(
    bin: &std::path::Path,
    ffmpeg: Option<&std::path::Path>,
    url: &str,
    out_dir: &std::path::Path,
    format: AudioFormat,
    key: u64,
    tx: &Sender<DlEvent>,
    ctx: &eframe::egui::Context,
    slot: &Arc<Mutex<Option<Child>>>,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let mut cmd = ytdlp::download_command(bin, ffmpeg, url, out_dir, format);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("Could not start yt-dlp: {e}"))?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let stderr = child.stderr.take();
    *slot.lock() = Some(child);

    let err_buf = Arc::new(Mutex::new(String::new()));
    if let Some(stderr) = stderr {
        let err_buf = err_buf.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut b = err_buf.lock();
                b.push_str(&line);
                b.push('\n');
            }
        });
    }

    let mut final_file: Option<PathBuf> = None;
    let mut last_repaint = Instant::now();
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if let Some((pct, speed, eta)) = ytdlp::parse_progress(&line) {
            let _ = tx.send(DlEvent::Progress { key, pct, speed, eta });
        } else if let Some(f) = line.trim().strip_prefix("MDLF ") {
            final_file = Some(PathBuf::from(f.trim()));
        } else if line.contains("[ExtractAudio]") || line.contains("[Fixup") {
            let _ = tx.send(DlEvent::Converting { key });
        }
        if last_repaint.elapsed().as_millis() > 100 {
            ctx.request_repaint();
            last_repaint = Instant::now();
        }
    }
    let status = {
        let mut guard = slot.lock();
        match guard.as_mut() {
            Some(c) => c.wait().map_err(|e| e.to_string())?,
            None => return Err("Cancelled".into()),
        }
    };
    *slot.lock() = None;
    if !status.success() {
        let err = err_buf.lock().clone();
        let line = err
            .lines()
            .rev()
            .find(|l| l.contains("ERROR"))
            .map(|l| l.replace("ERROR: ", ""))
            .unwrap_or_else(|| "Download failed".into());
        return Err(line);
    }
    match final_file {
        Some(f) if f.exists() => Ok(f),
        _ => Err("yt-dlp finished but produced no file".into()),
    }
}

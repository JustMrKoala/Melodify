//! Builds square cover art (trims YouTube letterboxing) and extracts a
//! dominant colour for gradients. Runs on a background thread.

use crate::paths::paths;
use crossbeam_channel::{unbounded, Receiver, Sender};
use image::{imageops::FilterType, DynamicImage, GenericImageView, RgbImage};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub enum Source {
    VideoId(String),
    Url(String),
    File(PathBuf),
    Embedded(PathBuf),
}

pub struct Job {
    pub song_id: String,
    pub sources: Vec<Source>,
}

pub struct Done {
    pub song_id: String,
    pub path: Option<PathBuf>,
    pub color: Option<[u8; 3]>,
}

pub struct ArtworkService {
    tx: Sender<Job>,
    pub rx: Receiver<Done>,
}

impl ArtworkService {
    pub fn new(ctx: eframe::egui::Context) -> Self {
        let (tx, jobs) = unbounded::<Job>();
        let (done_tx, rx) = unbounded();
        std::thread::Builder::new()
            .name("artwork".into())
            .spawn(move || {
                for job in jobs {
                    let out = paths().artwork.join(format!("{}.jpg", safe(&job.song_id)));
                    let mut result = Done { song_id: job.song_id.clone(), path: None, color: None };
                    for src in job.sources {
                        if let Some(img) = load(&src) {
                            let sq = square(&img);
                            if sq.save_with_format(&out, image::ImageFormat::Jpeg).is_ok() {
                                save_small(&sq, &out);
                                result.color = Some(dominant(&sq));
                                result.path = Some(out.clone());
                                break;
                            }
                        }
                    }
                    let _ = done_tx.send(result);
                    ctx.request_repaint();
                }
            })
            .expect("artwork thread");
        Self { tx, rx }
    }

    pub fn request(&self, job: Job) {
        let _ = self.tx.send(job);
    }
}

/// Side of the small cover used for rows and cards. Big covers cost about
/// 1 MB of memory each once decoded, small ones about 160 KB.
pub const SMALL_SIDE: u32 = 200;

/// `artwork/x.jpg` becomes `artwork/small/x.jpg`.
pub fn small_path(full: &Path) -> PathBuf {
    let name = full.file_name().unwrap_or_default();
    full.parent().unwrap_or(Path::new(".")).join("small").join(name)
}

fn save_small(img: &DynamicImage, full: &Path) -> bool {
    let out = small_path(full);
    if let Some(dir) = out.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    img.resize_exact(SMALL_SIDE, SMALL_SIDE, FilterType::CatmullRom)
        .to_rgb8()
        .save_with_format(&out, image::ImageFormat::Jpeg)
        .is_ok()
}

/// Creates missing small covers for existing artwork (older libraries).
/// Calls `done` with the small file path of each one it made.
pub fn backfill_small(fulls: Vec<PathBuf>, done: impl Fn(&Path) + Send + 'static) {
    let todo: Vec<PathBuf> = fulls.into_iter().filter(|f| !small_path(f).exists()).collect();
    if todo.is_empty() {
        return;
    }
    std::thread::Builder::new()
        .name("artwork-small".into())
        .spawn(move || {
            for f in todo {
                if let Ok(img) = image::open(&f) {
                    if save_small(&img, &f) {
                        done(&small_path(&f));
                    }
                }
            }
        })
        .ok();
}

fn safe(id: &str) -> String {
    id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect()
}

fn http_image(url: &str) -> Option<DynamicImage> {
    let resp = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .build()
        .get(url)
        .call()
        .ok()?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes).ok()?;
    image::load_from_memory(&bytes).ok()
}

fn load(src: &Source) -> Option<DynamicImage> {
    match src {
        Source::VideoId(id) => {
            for q in ["maxresdefault", "hq720", "sddefault", "hqdefault"] {
                if let Some(img) = http_image(&format!("https://i.ytimg.com/vi/{id}/{q}.jpg")) {
                    // YouTube serves a 120x90 grey placeholder for missing sizes
                    if img.width() > 200 {
                        return Some(img);
                    }
                }
            }
            None
        }
        Source::Url(u) => http_image(u),
        Source::File(p) => image::open(p).ok(),
        Source::Embedded(p) => embedded(p),
    }
}

fn embedded(path: &Path) -> Option<DynamicImage> {
    use lofty::prelude::*;
    let tagged = lofty::read_from_path(path).ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let pic = tag.pictures().first()?;
    image::load_from_memory(pic.data()).ok()
}

fn luma(p: &image::Rgb<u8>) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}

/// Trims black bars, then crops the centre square and resizes to 512.
pub fn square(img: &DynamicImage) -> DynamicImage {
    let rgb: RgbImage = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    let row_dark = |y: u32| (0..w).step_by(4).map(|x| luma(rgb.get_pixel(x, y))).sum::<f32>() / (w as f32 / 4.0) < 14.0;
    let col_dark = |x: u32| (0..h).step_by(4).map(|y| luma(rgb.get_pixel(x, y))).sum::<f32>() / (h as f32 / 4.0) < 14.0;
    let (mut top, mut bottom, mut left, mut right) = (0, h, 0, w);
    while top < h / 3 && row_dark(top) {
        top += 1;
    }
    while bottom > h * 2 / 3 && row_dark(bottom - 1) {
        bottom -= 1;
    }
    while left < w / 3 && col_dark(left) {
        left += 1;
    }
    while right > w * 2 / 3 && col_dark(right - 1) {
        right -= 1;
    }
    let (cw, ch) = (right - left, bottom - top);
    let side = cw.min(ch).max(1);
    let x = left + (cw - side) / 2;
    let y = top + (ch - side) / 2;
    img.crop_imm(x, y, side, side).resize_exact(512, 512, FilterType::Lanczos3)
}

/// A vivid but dark enough colour that works behind white text.
pub fn dominant(img: &DynamicImage) -> [u8; 3] {
    let small = img.resize_exact(24, 24, FilterType::Triangle);
    let (mut r, mut g, mut b, mut wsum) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (_, _, p) in small.pixels() {
        let (pr, pg, pb) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        let max = pr.max(pg).max(pb);
        let min = pr.min(pg).min(pb);
        let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
        let w = 0.05 + sat * sat * (0.3 + max);
        r += pr * w;
        g += pg * w;
        b += pb * w;
        wsum += w;
    }
    let (r, g, b) = (r / wsum, g / wsum, b / wsum);
    let (h, s, v) = rgb_to_hsv(r, g, b);
    let (r, g, b) = hsv_to_rgb(h, s.clamp(0.25, 0.85), v.clamp(0.35, 0.62));
    [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
}

pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

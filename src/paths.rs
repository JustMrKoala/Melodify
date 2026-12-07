//! Locations of every file Melodify reads or writes.

use std::path::PathBuf;
use std::sync::OnceLock;

pub struct Paths {
    pub root: PathBuf,
    pub music: PathBuf,
    pub artwork: PathBuf,
    pub lyrics: PathBuf,
    pub tmp: PathBuf,
    pub library_file: PathBuf,
    pub legacy_file: PathBuf,
}

static PATHS: OnceLock<Paths> = OnceLock::new();

pub fn paths() -> &'static Paths {
    PATHS.get_or_init(|| {
        let root = dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".melodify");
        let p = Paths {
            music: root.join("music"),
            artwork: root.join("artwork"),
            lyrics: root.join("lyrics"),
            tmp: root.join("tmp"),
            library_file: root.join("library.json"),
            legacy_file: root.join("data.json"),
            root,
        };
        for d in [&p.root, &p.music, &p.artwork, &p.lyrics, &p.tmp] {
            let _ = std::fs::create_dir_all(d);
        }
        p
    })
}

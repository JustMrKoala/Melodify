//! The pages shown in the main area.

use super::theme::{self, *};
use super::widgets::*;
use crate::app::{audio_eq_presets, Action, App, ArtistOnline, LibChip, Modal, SearchTab, TopResult, View};
use crate::ytmusic::Artist;
use crate::downloads::JobState;
use crate::library::{AudioFormat, Library, SortKey, Song};
use crate::lyrics::LyricsState;
use crate::util::{self, fmt_long, fmt_time};
use crate::ytdlp::SearchResult;
use chrono::{Datelike, Local, Timelike};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui,
};

const GENRES: &[(&str, &str, [u8; 3])] = &[
    ("Top hits", "top hits this week", [233, 30, 99]),
    ("Hip hop", "hip hop hits", [255, 112, 67]),
    ("Pop", "pop hits", [124, 77, 255]),
    ("Lo-fi", "lofi beats", [0, 150, 136]),
    ("Rock", "rock classics", [198, 40, 40]),
    ("Dance", "dance hits", [41, 121, 255]),
    ("Chill", "chill vibes playlist", [56, 142, 60]),
    ("Throwback", "2000s throwback hits", [245, 124, 0]),
    ("Workout", "workout music", [211, 47, 47]),
    ("Acoustic", "acoustic covers", [141, 110, 99]),
    ("Phonk", "phonk", [94, 53, 177]),
    ("R&B", "r&b hits", [173, 20, 87]),
];

fn row_ctx<'a>(lib: &'a Library, accent: Color32, current: Option<&'a str>, playing: bool, time: f64) -> RowCtx<'a> {
    RowCtx { lib, accent, current, playing, compact: lib.settings.compact_rows, time }
}

fn list_header(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    let p = ui.painter();
    let cy = rect.center().y;
    let c = TEXT_FAINT;
    let f = font(12.5);
    p.text(pos2(rect.left() + 24.0, cy), Align2::CENTER_CENTER, "#", f.clone(), c);
    p.text(pos2(rect.left() + 46.0, cy), Align2::LEFT_CENTER, "Title", f.clone(), c);
    let mut right = rect.right() - 8.0 - 34.0;
    p.text(pos2(right, cy), Align2::RIGHT_CENTER, "\u{23F1}", f.clone(), c);
    right -= 54.0 + 32.0;
    if width > 640.0 {
        p.text(pos2(right - 10.0, cy), Align2::RIGHT_CENTER, "Plays", f.clone(), c);
        right -= 64.0;
    }
    if width > 820.0 {
        p.text(pos2(right - 110.0, cy), Align2::LEFT_CENTER, "Date added", f, c);
    }
    p.line_segment([rect.left_bottom() + vec2(8.0, 0.0), rect.right_bottom() - vec2(8.0, 0.0)], Stroke::new(1.0_f32, BORDER));
    ui.add_space(6.0);
}

fn song_list(ui: &mut Ui, rc: &RowCtx, ids: &[String], context: &str, kind: &RowKind, actions: &mut Vec<Action>) {
    list_header(ui);
    for (i, id) in ids.iter().enumerate() {
        if let Some(s) = rc.lib.song(id) {
            song_row(ui, rc, s, i, ids, context, kind, actions);
        }
    }
}

/// Big header used by playlists, artists and Liked Songs.
fn collection_header(ui: &mut Ui, kind: &str, title: &str, subtitle: &str, description: &str, paint_cover: impl FnOnce(&Ui, Rect)) -> egui::Response {
    ui.add_space(12.0);
    let mut title_resp = None;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(196.0, 196.0), Sense::hover());
        // soft shadow
        for i in 0..6 {
            let e = i as f32 * 3.0;
            ui.painter().rect_filled(rect.expand(e).translate(vec2(0.0, 6.0)), 10.0 + e, Color32::from_black_alpha(18));
        }
        paint_cover(ui, rect);
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.add_space(70.0 - if description.is_empty() { 0.0 } else { 14.0 });
            ui.label(RichText::new(kind).font(font_bold(12.5)).color(TEXT));
            let size = if title.chars().count() > 26 { 40.0 } else { 60.0 };
            title_resp = Some(ui.add(egui::Label::new(RichText::new(title).font(font_bold(size)).color(TEXT)).truncate().sense(Sense::click())));
            if !description.is_empty() {
                ui.label(RichText::new(description).color(TEXT_DIM));
            }
            ui.label(RichText::new(subtitle).color(TEXT_DIM).font(font(13.5)));
        });
    });
    ui.add_space(18.0);
    title_resp.unwrap()
}

fn action_bar(ui: &mut Ui, accent: Color32, playing_here: bool, shuffle_on: bool) -> (bool, bool, egui::Response) {
    let mut play = false;
    let mut shuffle = false;
    let r = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            if play_button(ui, 56.0, playing_here, accent).clicked() {
                play = true;
            }
            if tool_btn(ui, Icon::Shuffle, 40.0, shuffle_on, accent, "Shuffle play").clicked() {
                shuffle = true;
            }
            glyph_btn(ui, "\u{22EF}", 40.0, false, accent, "More options")
        })
        .inner;
    ui.add_space(10.0);
    (play, shuffle, r)
}

fn card(ui: &mut Ui, song: &Song, w: f32, accent: Color32, round: bool) -> (egui::Response, egui::Response) {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, w + 58.0), Sense::click());
    let mut play_resp = resp.clone();
    if ui.is_rect_visible(rect) {
        // contains_pointer, not hovered: the play button covers part of the
        // card, and hovering it used to hide it again (flicker)
        let hovered = resp.contains_pointer();
        let t = ui.ctx().animate_bool(resp.id.with("hov"), hovered);
        if t > 0.0 {
            ui.painter().rect_filled(rect.expand(8.0), 10.0, with_alpha(CARD_HOVER, t));
        }
        let art_rect = Rect::from_min_size(rect.min, vec2(w, w));
        if round {
            paint_art(ui, art_rect, Some(song), w / 2.0);
        } else {
            for i in 0..3 {
                ui.painter().rect_filled(art_rect.expand(i as f32 * 2.0).translate(vec2(0.0, 4.0)), 8.0, Color32::from_black_alpha(14));
            }
            paint_art(ui, art_rect, Some(song), 8.0);
        }
        if !round {
            // the button always exists (at its resting spot) so the layout of
            // widgets never changes between frames
            let rest = pos2(art_rect.right() - 30.0, art_rect.bottom() - 30.0);
            play_resp = ui.interact(Rect::from_center_size(rest, vec2(46.0, 46.0)), resp.id.with("play"), Sense::click());
            if t > 0.0 {
                let ph = ui.ctx().animate_bool_with_time(play_resp.id.with("h"), play_resp.hovered(), 0.12);
                let c = rest + vec2(0.0, (1.0 - t) * 8.0);
                let r = 23.0 * (1.0 + ph * 0.06);
                ui.painter().circle_filled(c + vec2(0.0, 3.0), r, Color32::from_black_alpha((80.0 * t) as u8));
                ui.painter().circle_filled(c, r, with_alpha(accent, t));
                paint_icon(ui.painter(), Icon::Play, c + vec2(1.5, 0.0), 18.0, with_alpha(on_accent(accent), t));
            }
        }
        let ty = art_rect.bottom() + 10.0;
        let g = truncate_galley(ui.painter(), &song.title, font_bold(14.5), TEXT, w);
        if round {
            ui.painter().galley(pos2(rect.center().x - g.size().x / 2.0, ty), g, TEXT);
        } else {
            ui.painter().galley(pos2(rect.left(), ty), g, TEXT);
            let g = truncate_galley(ui.painter(), &song.artist, font(12.5), TEXT_DIM, w);
            ui.painter().galley(pos2(rect.left(), ty + 21.0), g, TEXT_DIM);
        }
    }
    (resp.on_hover_cursor(egui::CursorIcon::PointingHand), play_resp)
}

impl App {
    fn rc_parts(&self, ui: &Ui) -> (f64, Option<String>) {
        (ui.input(|i| i.time), self.p.current.clone())
    }

    fn card_row(&mut self, ui: &mut Ui, ids: &[String], context: &str) {
        let gap = 22.0;
        let avail = ui.available_width();
        let n = (((avail + gap) / (176.0 + gap)).floor() as usize).clamp(2, 8);
        let w = (avail - gap * (n as f32 - 1.0)) / n as f32;
        let accent = self.accent;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (i, id) in ids.iter().take(n).enumerate() {
                let Some(s) = self.lib.song(id).cloned() else { continue };
                let (resp, play) = card(ui, &s, w, accent, false);
                if play.clicked() || resp.clicked() {
                    self.actions.push(Action::PlayList { ids: ids.to_vec(), start: i, context: context.to_string() });
                }
                let lib = &self.lib;
                let actions = &mut self.actions;
                resp.context_menu(|ui| {
                    ui.set_min_width(220.0);
                    song_menu(ui, lib, &s, &RowKind::Normal, i, actions);
                });
            }
        });
        ui.add_space(10.0);
    }

    // ------------------------------------------------------------------
    pub fn ui_home(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new(util::greeting()).font(font_bold(32.0)).color(TEXT));
        ui.add_space(14.0);

        if self.lib.songs.is_empty() {
            self.ui_welcome(ui);
            return;
        }

        // quick tiles
        let mut tiles: Vec<(String, Option<String>, Vec<String>, View)> = Vec::new();
        if !self.lib.liked.is_empty() {
            tiles.push(("Liked Songs".into(), None, self.lib.liked.clone(), View::Liked));
        }
        let mut pls = self.lib.playlists.clone();
        pls.sort_by(|a, b| b.songs.len().cmp(&a.songs.len()));
        for p in pls.iter().take(3) {
            tiles.push((p.name.clone(), None, p.songs.clone(), View::Playlist(p.id.clone())));
        }
        for id in self.lib.recently_played(8) {
            if tiles.len() >= 8 {
                break;
            }
            if let Some(s) = self.lib.song(&id) {
                tiles.push((s.title.clone(), Some(id.clone()), vec![id.clone()], View::Artist(s.artist.clone())));
            }
        }
        let cols = if ui.available_width() > 1100.0 { 4 } else if ui.available_width() > 640.0 { 3 } else { 2 };
        let gap = 12.0;
        let tw = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let accent = self.accent;
        for chunk in tiles.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (name, single, ids, view) in chunk {
                    let (rect, resp) = ui.allocate_exact_size(vec2(tw, 60.0), Sense::click());
                    let hovered = resp.contains_pointer();
                    ui.painter().rect_filled(rect, 6.0, if hovered { with_alpha(Color32::WHITE, 0.16) } else { with_alpha(Color32::WHITE, 0.08) });
                    let cover = Rect::from_min_size(rect.min, vec2(60.0, 60.0));
                    let cr = CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 };
                    match (single, view) {
                        (None, View::Liked) => {
                            ui.painter().rect_filled(cover, cr, Color32::from_rgb(88, 56, 196));
                            hgradient(ui.painter(), cover, Color32::from_rgb(70, 40, 190), Color32::from_rgb(150, 190, 200));
                            paint_icon(ui.painter(), Icon::Heart, cover.center(), 24.0, Color32::WHITE);
                        }
                        (Some(id), _) => paint_art(ui, cover, self.lib.song(id), 6.0),
                        _ => paint_mosaic(ui, cover, &self.lib, ids, 6.0, color_for(name)),
                    }
                    let g = truncate_galley(ui.painter(), name, font_bold(14.0), TEXT, tw - 120.0);
                    ui.painter().galley(pos2(cover.right() + 14.0, rect.center().y - g.size().y / 2.0), g, TEXT);
                    if hovered {
                        let c = pos2(rect.right() - 28.0, rect.center().y);
                        ui.painter().circle_filled(c, 18.0, accent);
                        paint_icon(ui.painter(), Icon::Play, c + vec2(1.0, 0.0), 14.0, on_accent(accent));
                    }
                    let play_rect = Rect::from_center_size(pos2(rect.right() - 28.0, rect.center().y), vec2(36.0, 36.0));
                    let on_play = ui.interact(play_rect, resp.id.with("p"), Sense::click()).clicked();
                    if on_play || (resp.clicked() && single.is_some()) {
                        if let Some(id) = single {
                            self.actions.push(Action::PlayList { ids: vec![id.clone()], start: 0, context: name.clone() });
                        } else {
                            self.actions.push(Action::PlayList { ids: ids.clone(), start: 0, context: name.clone() });
                        }
                    } else if resp.clicked() {
                        self.actions.push(Action::Navigate(view.clone()));
                    }
                }
            });
            ui.add_space(gap - 6.0);
        }

        let recent = self.lib.recently_played(12);
        if !recent.is_empty() {
            section_title(ui, "Jump back in");
            self.card_row(ui, &recent, "Recently played");
        }
        let mut top: Vec<&Song> = self.lib.songs.values().filter(|s| s.play_count > 0).collect();
        top.sort_by(|a, b| b.play_count.cmp(&a.play_count));
        let top: Vec<String> = top.into_iter().take(12).map(|s| s.id.clone()).collect();
        if top.len() >= 3 {
            section_title(ui, "Your top songs");
            self.card_row(ui, &top, "Your top songs");
        }

        let artists = self.lib.top_artists(10);
        if artists.len() >= 2 {
            section_title(ui, "Your artists");
            let gap = 22.0;
            let avail = ui.available_width();
            let n = (((avail + gap) / (150.0 + gap)).floor() as usize).clamp(2, 8);
            let w = (avail - gap * (n as f32 - 1.0)) / n as f32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (artist, _, _) in artists.iter().take(n) {
                    let first = self.lib.songs_by_artist(artist).first().cloned();
                    let Some(s) = first.and_then(|f| self.lib.song(&f).cloned()) else { continue };
                    let mut shown = s.clone();
                    shown.title = artist.clone();
                    let (resp, _) = card(ui, &shown, w, accent, true);
                    if resp.clicked() {
                        self.actions.push(Action::Navigate(View::Artist(artist.clone())));
                    }
                }
            });
            ui.add_space(10.0);
        }

        let recent_added = self.lib.songs_sorted(self.lib.all_ids(), SortKey::Added, true);
        section_title(ui, "Recently added");
        self.card_row(ui, &recent_added[..recent_added.len().min(12)], "Recently added");

        // discovery
        section_title(ui, "Discover something new");
        ui.horizontal_wrapped(|ui| {
            for (artist, _, _) in artists.iter().take(5) {
                if chip(ui, &format!("More like {artist}"), false, accent).clicked() {
                    self.actions.push(Action::Search(format!("{artist} similar artists songs")));
                }
            }
            for (label, q, _) in GENRES.iter().take(4) {
                if chip(ui, label, false, accent).clicked() {
                    self.actions.push(Action::Search(q.to_string()));
                }
            }
        });
    }

    fn ui_welcome(&mut self, ui: &mut Ui) {
        Frame::new().fill(CARD).corner_radius(16).inner_margin(Margin::same(28)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                brand_logo(ui, 40.0);
                ui.add_space(6.0);
                ui.label(RichText::new("Welcome to Melodify").font(font_bold(28.0)));
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Your music, offline, beautifully organised. Here's how to get started:").color(TEXT_DIM));
            ui.add_space(16.0);
            for (g, t, d) in [
                ("\u{1F50D}", "Search", "Type any song or artist in the search bar and download it with one click."),
                ("\u{1F517}", "Paste a link", "Paste a YouTube video or playlist link to grab it all at once."),
                ("\u{1F4C2}", "Drop files", "Drag MP3, M4A or FLAC files (or a whole folder) onto this window."),
                ("\u{2318}", "Ctrl + K", "Open the command palette to jump anywhere instantly."),
            ] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(g).font(font(22.0)).color(self.accent));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(t).font(font_bold(15.0)));
                        ui.label(RichText::new(d).color(TEXT_DIM));
                    });
                });
                ui.add_space(8.0);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if accent_button(ui, "Start searching", self.accent).clicked() {
                    self.focus_search = true;
                }
                if ghost_button(ui, "Import files").clicked() {
                    self.actions.push(Action::ImportFiles);
                }
            });
        });
    }

    // ------------------------------------------------------------------
    pub fn ui_search(&mut self, ui: &mut Ui) {
        let time = ui.input(|i| i.time);
        let accent = self.accent;
        ui.add_space(4.0);

        if self.search.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(format!("Searching for \"{}\"\u{2026}", self.search.last_query)).color(TEXT_DIM));
            });
            ui.add_space(10.0);
            for _ in 0..8 {
                skeleton_row(ui, time);
            }
            return;
        }

        let q = self.search.query.trim().to_string();
        // matches already in the library
        if !q.is_empty() && !crate::ytdlp::looks_like_url(&q) {
            let mut local: Vec<(i32, String)> = self
                .lib
                .songs
                .values()
                .filter_map(|s| util::fuzzy_score(&q, &format!("{} {}", s.title, s.artist)).map(|sc| (sc, s.id.clone())))
                .filter(|(sc, _)| *sc > 40)
                .collect();
            local.sort_by(|a, b| b.0.cmp(&a.0));
            let ids: Vec<String> = local.into_iter().take(4).map(|(_, id)| id).collect();
            if !ids.is_empty() {
                section_title(ui, "In your library");
                let (time, cur) = self.rc_parts(ui);
                let rc = row_ctx(&self.lib, accent, cur.as_deref(), self.p.playing, time);
                for (i, id) in ids.iter().enumerate() {
                    if let Some(s) = self.lib.song(id) {
                        song_row(ui, &rc, s, i, &ids, "Search", &RowKind::Normal, &mut self.actions);
                    }
                }
                ui.add_space(8.0);
            }
            if self.search.last_query != q && self.ytdlp.is_some() {
                ui.horizontal(|ui| {
                    if accent_button(ui, &format!("\u{1F50D}  Search YouTube for \"{q}\""), accent).clicked() {
                        self.actions.push(Action::Search(q.clone()));
                    }
                    ui.label(RichText::new("or press Enter").color(TEXT_FAINT));
                });
                ui.add_space(10.0);
            }
        }

        if let Some(err) = self.search.error.clone() {
            Frame::new().fill(CARD).corner_radius(12).inner_margin(Margin::same(18)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("\u{26A0}  Something went wrong").font(font_bold(17.0)));
                ui.label(RichText::new(&err).color(TEXT_DIM));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if self.ytdlp.is_some() && ghost_button(ui, "Try again").clicked() {
                        let q = self.search.last_query.clone();
                        self.actions.push(Action::Search(q));
                    }
                    if self.ytdlp.is_some() && ghost_button(ui, "Update yt-dlp").clicked() {
                        self.start_ytdlp_update();
                    }
                    if self.ytdlp.is_none() && ghost_button(ui, "How to install yt-dlp").clicked() {
                        let _ = open::that("https://github.com/yt-dlp/yt-dlp#installation");
                    }
                });
            });
            ui.add_space(12.0);
        }

        if self.search.results.is_empty() {
            self.ui_browse(ui);
            return;
        }

        let results = self.search.results.clone();
        if let Some(title) = self.search.playlist_title.clone() {
            Frame::new().fill(with_alpha(accent, 0.12)).corner_radius(14).inner_margin(Margin::same(18)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("PLAYLIST").font(font_bold(12.0)).color(TEXT_DIM));
                ui.label(RichText::new(&title).font(font_bold(26.0)));
                let total: f64 = results.iter().map(|r| r.duration).sum();
                ui.label(RichText::new(format!("{} videos \u{00b7} {}", results.len(), fmt_long(total))).color(TEXT_DIM));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, &format!("\u{2B07}  Download all ({})", results.len()), accent).clicked() {
                        self.actions.push(Action::DownloadMany { items: results.clone(), new_playlist: None });
                    }
                    if ghost_button(ui, "Download into a new playlist").clicked() {
                        self.actions.push(Action::DownloadMany { items: results.clone(), new_playlist: Some(title.clone()) });
                    }
                });
            });
            ui.add_space(14.0);
            section_title(ui, "Videos");
            for (i, r) in results.iter().enumerate() {
                self.result_row(ui, r, i, time);
            }
            return;
        }

        let songs = self.search.songs.clone();
        let artists = self.search.artists.clone();
        ui.horizontal(|ui| {
            let tabs = [
                (SearchTab::All, "All", 1),
                (SearchTab::Songs, "Songs", songs.len()),
                (SearchTab::Videos, "Videos", results.len()),
                (SearchTab::Artists, "Artists", artists.len()),
            ];
            for (tab, label, n) in tabs {
                if n > 0 && chip(ui, label, self.search.tab == tab, accent).clicked() {
                    self.search.tab = tab;
                }
            }
        });
        ui.add_space(12.0);

        match self.search.tab {
            SearchTab::All => {
                if let Some(top) = self.search.top.clone() {
                    section_title(ui, "Top result");
                    match top {
                        TopResult::Artist(a) => self.top_artist(ui, &a),
                        TopResult::Song(r) => self.top_result(ui, &r),
                    }
                    ui.add_space(8.0);
                }
                if !songs.is_empty() {
                    if section_more(ui, "Songs", "Official releases", songs.len() > 5) {
                        self.search.tab = SearchTab::Songs;
                    }
                    for (i, r) in songs.iter().take(5).enumerate() {
                        self.result_row(ui, r, i, time);
                    }
                    ui.add_space(10.0);
                }
                if !artists.is_empty() {
                    if section_more(ui, "Artists", "", artists.len() > 5) {
                        self.search.tab = SearchTab::Artists;
                    }
                    self.artist_cards(ui, &artists[..artists.len().min(5)], true);
                    ui.add_space(10.0);
                }
                if !results.is_empty() {
                    if section_more(ui, "Videos", "Uploads by anyone: covers, live versions, edits", results.len() > 6) {
                        self.search.tab = SearchTab::Videos;
                    }
                    for (i, r) in results.iter().take(6).enumerate() {
                        self.result_row(ui, r, i, time);
                    }
                }
            }
            SearchTab::Songs => {
                section_title(ui, "Songs");
                for (i, r) in songs.iter().enumerate() {
                    self.result_row(ui, r, i, time);
                }
            }
            SearchTab::Videos => {
                section_title(ui, "Videos");
                for (i, r) in results.iter().enumerate() {
                    self.result_row(ui, r, i, time);
                }
            }
            SearchTab::Artists => {
                section_title(ui, "Artists");
                self.artist_cards(ui, &artists, false);
            }
        }
    }

    /// Round artist pictures with their name. `one_row` keeps them on a single line.
    fn artist_cards(&mut self, ui: &mut Ui, artists: &[Artist], one_row: bool) {
        let gap = 18.0;
        let avail = ui.available_width();
        let cols = (((avail + gap) / (170.0 + gap)).floor() as usize).clamp(2, 8);
        let w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
        let list = if one_row { &artists[..artists.len().min(cols)] } else { artists };
        for chunk in list.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for a in chunk {
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, w + 52.0), Sense::click());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                    ui.painter().rect_filled(rect, 10.0, with_alpha(CARD_HOVER, t));
                    let pic = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(w - 24.0, w - 24.0));
                    ui.painter().circle_filled(pic.center(), pic.width() / 2.0, CARD_HOVER);
                    ui.painter().text(pic.center(), Align2::CENTER_CENTER, "\u{266B}", font(pic.width() * 0.3), TEXT_FAINT);
                    if !a.thumbnail.is_empty() {
                        egui::Image::new(a.thumbnail.as_str())
                            .corner_radius(CornerRadius::same((pic.width() / 2.0).min(255.0) as u8))
                            .show_loading_spinner(false)
                            .paint_at(ui, pic);
                    }
                    let p = ui.painter();
                    let name = truncate_galley(p, &a.name, font_bold(14.5), TEXT, w - 20.0);
                    p.galley(pos2(rect.left() + 12.0, pic.bottom() + 10.0), name, TEXT);
                    p.text(pos2(rect.left() + 12.0, pic.bottom() + 32.0), Align2::LEFT_TOP, "Artist", font(12.5), TEXT_DIM);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.actions.push(Action::Navigate(View::Artist(a.name.clone())));
                    }
                }
            });
            ui.add_space(gap - 8.0);
        }
    }

    fn top_artist(&mut self, ui: &mut Ui, a: &Artist) {
        let accent = self.accent;
        Frame::new().fill(CARD).corner_radius(14).inner_margin(Margin::same(18)).show(ui, |ui| {
            ui.set_width(ui.available_width().min(560.0));
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(112.0, 112.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 56.0, CARD_HOVER);
                if !a.thumbnail.is_empty() {
                    egui::Image::new(a.thumbnail.as_str()).corner_radius(56).paint_at(ui, rect);
                }
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    ui.add(egui::Label::new(RichText::new(&a.name).font(font_bold(26.0))).truncate());
                    let mut sub = "Artist".to_string();
                    if !a.audience.is_empty() {
                        sub.push_str(&format!(" \u{00b7} {}", a.audience));
                    }
                    ui.label(RichText::new(sub).color(TEXT_DIM));
                    ui.add_space(10.0);
                    if accent_button(ui, "Open artist", accent).clicked() {
                        self.actions.push(Action::Navigate(View::Artist(a.name.clone())));
                    }
                });
            });
        });
    }

    fn ui_browse(&mut self, ui: &mut Ui) {
        let accent = self.accent;
        if !self.lib.recent_searches.is_empty() {
            ui.horizontal(|ui| {
                section_title(ui, "Recent searches");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("Clear").color(TEXT_DIM)).frame(false)).clicked() {
                        self.lib.recent_searches.clear();
                        self.mark_dirty();
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                for q in self.lib.recent_searches.clone() {
                    if chip(ui, &format!("\u{1F552}  {q}"), false, accent).clicked() {
                        self.actions.push(Action::Search(q));
                    }
                }
            });
            ui.add_space(10.0);
        }
        section_title(ui, "Browse all");
        let gap = 18.0;
        let avail = ui.available_width();
        let cols = (((avail + gap) / (200.0 + gap)).floor() as usize).clamp(2, 6);
        let w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
        for chunk in GENRES.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (label, q, c) in chunk {
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, w * 0.56), Sense::click());
                    let col = Color32::from_rgb(c[0], c[1], c[2]);
                    let t = ui.ctx().animate_bool(resp.id, resp.hovered());
                    ui.painter().rect_filled(rect, 10.0, theme::lerp_color(col, Color32::WHITE, t * 0.08));
                    hgradient(ui.painter(), rect.shrink(2.0), with_alpha(Color32::WHITE, 0.0), with_alpha(Color32::BLACK, 0.18));
                    ui.painter().text(rect.min + vec2(16.0, 14.0), Align2::LEFT_TOP, *label, font_bold(20.0), Color32::WHITE);
                    // decorative tilted note
                    ui.painter().text(rect.right_bottom() - vec2(30.0, 30.0) + vec2(0.0, -t * 4.0), Align2::CENTER_CENTER, "\u{266B}", font(54.0), with_alpha(Color32::WHITE, 0.25));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.search.query = q.to_string();
                        self.actions.push(Action::Search(q.to_string()));
                    }
                }
            });
            ui.add_space(gap - 6.0);
        }
        if self.ytdlp.is_none() {
            ui.add_space(10.0);
            ui.label(RichText::new("YouTube search needs yt-dlp. Install it (for example: winget install yt-dlp) and restart Melodify.").color(TEXT_DIM));
        }
    }

    fn top_result(&mut self, ui: &mut Ui, r: &SearchResult) {
        let accent = self.accent;
        let in_lib = self.lib.songs.contains_key(&r.id);
        Frame::new().fill(CARD).corner_radius(14).inner_margin(Margin::same(18)).show(ui, |ui| {
            ui.set_width(ui.available_width().min(560.0));
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(112.0, 112.0), Sense::hover());
                ui.painter().rect_filled(rect, 10.0, CARD_HOVER);
                let uv = if r.cover.is_some() { Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)) } else { Rect::from_min_max(pos2(0.21875, 0.0), pos2(0.78125, 1.0)) };
                egui::Image::new(r.thumbnail.as_str()).uv(uv).corner_radius(10).paint_at(ui, rect);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    let (artist, title) = match &r.artist {
                        Some(a) => (a.clone(), r.title.clone()),
                        None => util::split_artist_title(&r.title, &r.channel),
                    };
                    ui.add_space(8.0);
                    ui.add(egui::Label::new(RichText::new(&title).font(font_bold(26.0))).truncate());
                    let mut sub = format!("Song \u{00b7} {artist}");
                    if let Some(al) = &r.album {
                        sub.push_str(&format!(" \u{00b7} {al}"));
                    }
                    if r.duration > 0.0 {
                        sub.push_str(&format!(" \u{00b7} {}", fmt_time(r.duration)));
                    }
                    ui.label(RichText::new(sub).color(TEXT_DIM));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if in_lib {
                            if accent_button(ui, "\u{25B6}  Play", accent).clicked() {
                                self.actions.push(Action::PlayList { ids: vec![r.id.clone()], start: 0, context: "Search".into() });
                            }
                        } else if let Some(j) = self.dl.job_for(&r.id).filter(|j| j.state.is_active()) {
                            ui.add(egui::ProgressBar::new(j.progress).desired_width(200.0).show_percentage());
                        } else if accent_button(ui, "\u{2B07}  Download and play", accent).clicked() {
                            self.actions.push(Action::Download { item: r.clone(), play: true, playlist: None });
                        }
                    });
                });
            });
        });
    }

    fn result_row(&mut self, ui: &mut Ui, r: &SearchResult, i: usize, time: f64) {
        let accent = self.accent;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let hovered = resp.hovered() || resp.context_menu_opened();
        let p = ui.painter().clone();
        if hovered {
            p.rect_filled(rect, 8.0, ROW_HOVER);
        }
        let cy = rect.center().y;
        p.text(pos2(rect.left() + 20.0, cy), Align2::CENTER_CENTER, (i + 1).to_string(), font(13.0), TEXT_DIM);
        let square = r.cover.is_some();
        let thumb = Rect::from_min_size(pos2(rect.left() + 40.0, cy - 27.0), vec2(if square { 54.0 } else { 96.0 }, 54.0));
        p.rect_filled(thumb, 6.0, CARD_HOVER);
        egui::Image::new(r.thumbnail.as_str()).corner_radius(6).show_loading_spinner(false).paint_at(ui, thumb);
        if r.duration > 0.0 && !square {
            let g = p.layout_no_wrap(fmt_time(r.duration), font_bold(10.5), Color32::WHITE);
            let br = Rect::from_min_size(thumb.right_bottom() - g.size() - vec2(8.0, 6.0), g.size() + vec2(6.0, 2.0));
            p.rect_filled(br, 3.0, Color32::from_black_alpha(200));
            p.galley(br.min + vec2(3.0, 1.0), g, Color32::WHITE);
        }

        let actions_w = 230.0;
        let tx = thumb.right() + 14.0;
        let tw = (rect.right() - actions_w - tx).max(60.0);
        let in_lib = self.lib.songs.contains_key(&r.id);
        let tc = if self.p.current.as_deref() == Some(r.id.as_str()) { accent } else { TEXT };
        p.galley(pos2(tx, cy - 19.0), truncate_galley(&p, &r.title, font(14.5), tc, tw), tc);
        let mut sub = r.channel.clone();
        if r.is_official() {
            if let Some(al) = r.album.as_ref().filter(|al| **al != r.title) {
                sub.push_str(&format!("  \u{00b7}  {al}"));
            }
            if r.duration > 0.0 {
                sub.push_str(&format!("  \u{00b7}  {}", fmt_time(r.duration)));
            }
            if let Some(v) = r.views {
                sub.push_str(&format!("  \u{00b7}  {} plays", compact_number(v)));
            }
        } else if let Some(v) = r.views {
            sub.push_str(&format!("  \u{00b7}  {} views", compact_number(v)));
        }
        p.galley(pos2(tx, cy + 3.0), truncate_galley(&p, &sub, font(12.5), TEXT_DIM, tw), TEXT_DIM);

        // right side: state dependent actions
        let area = Rect::from_min_max(pos2(rect.right() - actions_w, rect.top()), rect.max);
        let job = self.dl.job_for(&r.id).map(|j| (j.key, j.state, j.progress, j.speed.clone(), j.eta.clone(), j.error.clone()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(area.shrink2(vec2(8.0, 0.0))).layout(Layout::right_to_left(Align::Center)), |ui| {
            let menu = glyph_btn(ui, "\u{22EF}", 30.0, false, accent, "");
            let popup = resp.id.with("menu");
            if menu.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup));
            }
            egui::popup::popup_below_widget(ui, popup, &menu, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.set_min_width(220.0);
                self.result_menu(ui, r);
            });
            match job {
                _ if in_lib => {
                    if ghost_button(ui, "\u{25B6}  Play").clicked() {
                        self.actions.push(Action::PlayList { ids: vec![r.id.clone()], start: 0, context: "Search".into() });
                    }
                    ui.label(RichText::new("\u{2713} In library").color(SUCCESS).small());
                }
                Some((key, st, prog, speed, eta, _)) if st.is_active() => {
                    if glyph_btn(ui, "\u{2715}", 26.0, false, accent, "Cancel").clicked() {
                        self.dl.cancel(key);
                    }
                    ui.vertical(|ui| {
                        ui.add_space(14.0);
                        let label = match st {
                            JobState::Queued => "Waiting\u{2026}".to_string(),
                            JobState::Converting => "Converting\u{2026}".to_string(),
                            _ => format!("{:.0}%  {speed}  {eta}", prog * 100.0),
                        };
                        ui.label(RichText::new(label).small().color(TEXT_DIM));
                        progress_line(ui, 140.0, prog, accent, time, st == JobState::Queued);
                    });
                }
                Some((key, JobState::Failed, _, _, _, err)) => {
                    if ghost_button(ui, "Retry").clicked() {
                        self.dl.retry(key);
                    }
                    ui.label(RichText::new("\u{26A0} Failed").color(DANGER).small()).on_hover_text(err.unwrap_or_default());
                }
                _ => {
                    if accent_button(ui, "\u{2B07}  Download", accent).clicked() {
                        self.actions.push(Action::Download { item: r.clone(), play: false, playlist: None });
                    }
                }
            }
        });

        if resp.double_clicked() {
            if in_lib {
                self.actions.push(Action::PlayList { ids: vec![r.id.clone()], start: 0, context: "Search".into() });
            } else {
                self.actions.push(Action::Download { item: r.clone(), play: true, playlist: None });
            }
        }
        resp.context_menu(|ui| {
            ui.set_min_width(220.0);
            self.result_menu(ui, r);
        });
    }

    fn result_menu(&mut self, ui: &mut Ui, r: &SearchResult) {
        if menu_item(ui, "\u{25B6}  Download and play") {
            self.actions.push(Action::Download { item: r.clone(), play: true, playlist: None });
        }
        ui.menu_button("\u{2630}  Download to playlist", |ui| {
            ui.set_min_width(200.0);
            for p in self.lib.playlists.clone() {
                if menu_item(ui, &p.name) {
                    if self.lib.songs.contains_key(&r.id) {
                        self.actions.push(Action::AddToPlaylist { pid: p.id.clone(), ids: vec![r.id.clone()] });
                    } else {
                        self.actions.push(Action::Download { item: r.clone(), play: false, playlist: Some(p.id.clone()) });
                    }
                }
            }
            if self.lib.playlists.is_empty() {
                ui.label(RichText::new("No playlists yet").color(TEXT_DIM));
            }
        });
        if let Some(a) = &r.artist {
            if menu_item(ui, "\u{1F464}  Go to artist") {
                let first = a.split(", ").next().unwrap_or(a).to_string();
                self.actions.push(Action::Navigate(View::Artist(first)));
            }
        } else if menu_item(ui, "\u{1F50D}  More from this channel") {
            self.actions.push(Action::Search(util::clean_channel(&r.channel)));
        }
        if menu_item(ui, "\u{1F310}  Open on YouTube") {
            self.actions.push(Action::OpenUrl(r.url()));
        }
        if menu_item(ui, "\u{1F517}  Copy link") {
            ui.ctx().copy_text(r.url());
            self.actions.push(Action::Toast("Link copied".into()));
        }
    }

    // ------------------------------------------------------------------
    pub fn ui_library(&mut self, ui: &mut Ui) {
        let accent = self.accent;
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Your Library").font(font_bold(32.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, "\u{2795}  Import files").clicked() {
                    self.actions.push(Action::ImportFiles);
                }
            });
        });
        let total = self.lib.total_duration(&self.lib.songs.keys().cloned().collect::<Vec<_>>());
        ui.label(RichText::new(format!("{} songs \u{00b7} {} \u{00b7} {} playlists", self.lib.songs.len(), fmt_long(total), self.lib.playlists.len())).color(TEXT_DIM));
        ui.add_space(12.0);

        ui.horizontal_wrapped(|ui| {
            for c in LibChip::ALL {
                if chip(ui, c.label(), self.lib_chip == c, accent).clicked() {
                    self.lib_chip = c;
                    match c {
                        LibChip::MostPlayed => {
                            self.lib_sort = SortKey::Plays;
                            self.lib_desc = true;
                        }
                        LibChip::RecentlyAdded => {
                            self.lib_sort = SortKey::Added;
                            self.lib_desc = true;
                        }
                        _ => {}
                    }
                }
            }
        });
        ui.add_space(10.0);

        // filtered list
        let filter = self.lib_filter.trim().to_lowercase();
        let week_ago = Local::now() - chrono::Duration::days(14);
        let ids = self.lib.songs_sorted(self.lib.all_ids(), self.lib_sort, self.lib_desc);
        let ids: Vec<String> = ids
            .into_iter()
            .filter(|id| {
                let s = &self.lib.songs[id];
                let chip_ok = match self.lib_chip {
                    LibChip::All => true,
                    LibChip::MostPlayed => s.play_count > 0,
                    LibChip::RecentlyAdded => s.added_at > week_ago,
                    LibChip::NeverPlayed => s.play_count == 0,
                    LibChip::YouTube => !s.is_local(),
                    LibChip::Local => s.is_local(),
                };
                chip_ok
                    && (filter.is_empty()
                        || s.title.to_lowercase().contains(&filter)
                        || s.artist.to_lowercase().contains(&filter)
                        || s.album.to_lowercase().contains(&filter))
            })
            .collect();

        ui.horizontal(|ui| {
            let (play, shuffle, _) = {
                let mut play = false;
                let mut shuffle = false;
                if play_button(ui, 48.0, false, accent).on_hover_text("Play").clicked() {
                    play = true;
                }
                if tool_btn(ui, Icon::Shuffle, 38.0, false, accent, "Shuffle play").clicked() {
                    shuffle = true;
                }
                (play, shuffle, ())
            };
            if play {
                self.actions.push(Action::PlayList { ids: ids.clone(), start: 0, context: "Your Library".into() });
            }
            if shuffle {
                self.actions.push(Action::PlayShuffled { ids: ids.clone(), context: "Your Library".into() });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let arrow = if self.lib_desc { "\u{2193}" } else { "\u{2191}" };
                if glyph_btn(ui, arrow, 30.0, false, accent, "Sort direction").clicked() {
                    self.lib_desc = !self.lib_desc;
                }
                egui::ComboBox::from_id_salt("sort")
                    .selected_text(self.lib_sort.label())
                    .show_ui(ui, |ui| {
                        for k in SortKey::ALL {
                            ui.selectable_value(&mut self.lib_sort, k, k.label());
                        }
                    });
                Frame::new().fill(FIELD).corner_radius(8).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.lib_filter).hint_text("\u{1F50D}  Filter").frame(false).desired_width(180.0));
                });
            });
        });
        ui.add_space(8.0);

        if ids.is_empty() {
            if self.lib.songs.is_empty() {
                empty_state(ui, "\u{1F4DA}", "Your library is empty", "Search for songs or drop audio files here.");
            } else {
                empty_state(ui, "\u{1F50D}", "Nothing matches", "Try another filter.");
            }
            return;
        }
        let (time, cur) = self.rc_parts(ui);
        let rc = row_ctx(&self.lib, accent, cur.as_deref(), self.p.playing, time);
        song_list(ui, &rc, &ids, "Your Library", &RowKind::Normal, &mut self.actions);
    }

    // ------------------------------------------------------------------
    pub fn ui_liked(&mut self, ui: &mut Ui) {
        let accent = self.accent;
        let ids: Vec<String> = self.lib.liked.iter().rev().cloned().collect();
        let total = self.lib.total_duration(&ids);
        collection_header(ui, "PLAYLIST", "Liked Songs", &format!("{} songs \u{00b7} {}", ids.len(), fmt_long(total)), "", |ui, rect| {
            ui.painter().rect_filled(rect, 10.0, Color32::from_rgb(70, 40, 190));
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(rect.left_top(), Color32::from_rgb(68, 36, 190));
            mesh.colored_vertex(rect.right_top(), Color32::from_rgb(110, 90, 210));
            mesh.colored_vertex(rect.left_bottom(), Color32::from_rgb(120, 110, 200));
            mesh.colored_vertex(rect.right_bottom(), Color32::from_rgb(160, 210, 205));
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(1, 2, 3);
            ui.painter().add(egui::Shape::mesh(mesh));
            paint_icon(ui.painter(), Icon::Heart, rect.center(), 76.0, Color32::WHITE);
        });
        let playing_here = self.p.context == "Liked Songs" && self.p.playing;
        let (play, shuffle, _) = action_bar(ui, accent, playing_here, false);
        if play {
            if playing_here {
                self.actions.push(Action::TogglePlay);
            } else {
                self.actions.push(Action::PlayList { ids: ids.clone(), start: 0, context: "Liked Songs".into() });
            }
        }
        if shuffle {
            self.actions.push(Action::PlayShuffled { ids: ids.clone(), context: "Liked Songs".into() });
        }
        if ids.is_empty() {
            empty_state(ui, "\u{2661}", "Songs you like will appear here", "Save songs by tapping the heart icon.");
            return;
        }
        let (time, cur) = self.rc_parts(ui);
        let rc = row_ctx(&self.lib, accent, cur.as_deref(), self.p.playing, time);
        song_list(ui, &rc, &ids, "Liked Songs", &RowKind::Normal, &mut self.actions);
    }

    // ------------------------------------------------------------------
    pub fn ui_playlist(&mut self, ui: &mut Ui, pid: &str) {
        let accent = self.accent;
        let Some(pl) = self.lib.playlist(pid).cloned() else {
            empty_state(ui, "\u{2630}", "Playlist not found", "It may have been deleted.");
            return;
        };
        let total = self.lib.total_duration(&pl.songs);
        let sub = format!("{} songs \u{00b7} {} \u{00b7} created {}", pl.songs.len(), fmt_long(total), pl.created.format("%d %b %Y"));
        let lib = &self.lib;
        let title = collection_header(ui, "PLAYLIST", &pl.name, &sub, &pl.description, |ui, rect| {
            paint_mosaic(ui, rect, lib, &pl.songs, 10.0, color_for(&pl.name));
        });
        if title.on_hover_text("Click to edit").clicked() {
            self.actions.push(Action::RenamePlaylist(pid.to_string()));
        }
        let playing_here = self.p.context == pl.name && self.p.playing;
        let (play, shuffle, more) = action_bar(ui, accent, playing_here, false);
        if play {
            if playing_here {
                self.actions.push(Action::TogglePlay);
            } else {
                self.actions.push(Action::PlayList { ids: pl.songs.clone(), start: 0, context: pl.name.clone() });
            }
        }
        if shuffle {
            self.actions.push(Action::PlayShuffled { ids: pl.songs.clone(), context: pl.name.clone() });
        }
        let popup = Id::new("pl-more");
        if more.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        egui::popup::popup_below_widget(ui, popup, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(200.0);
            if menu_item(ui, "\u{2795}  Add to queue") {
                self.actions.push(Action::AddToQueue(pl.songs.clone()));
            }
            if menu_item(ui, "\u{270F}  Edit details") {
                self.actions.push(Action::RenamePlaylist(pid.to_string()));
            }
            if menu_item(ui, "\u{1F4E4}  Export as M3U") {
                self.actions.push(Action::ExportPlaylist(pid.to_string()));
            }
            if menu_item(ui, "\u{1F5D1}  Delete playlist") {
                self.actions.push(Action::DeletePlaylist(pid.to_string()));
            }
        });

        let (time, cur) = self.rc_parts(ui);
        if !pl.songs.is_empty() {
            ui.label(RichText::new("Tip: drag songs to reorder, or drag any song onto a playlist in the sidebar.").small().color(TEXT_FAINT));
            let rc = row_ctx(&self.lib, accent, cur.as_deref(), self.p.playing, time);
            song_list(ui, &rc, &pl.songs, &pl.name, &RowKind::Playlist(pid.to_string()), &mut self.actions);
        } else {
            empty_state(ui, "\u{266B}", "Let's find something for your playlist", "Add songs from your library below, or search YouTube.");
        }

        // recommendations from the library
        let in_pl: std::collections::HashSet<&String> = pl.songs.iter().collect();
        let artists: std::collections::HashSet<String> = pl.songs.iter().filter_map(|i| self.lib.song(i)).map(|s| s.artist.clone()).collect();
        let mut recs: Vec<&Song> = self.lib.songs.values().filter(|s| !in_pl.contains(&s.id)).collect();
        recs.sort_by(|a, b| {
            let sa = artists.contains(&a.artist) as u32 * 1000 + a.play_count;
            let sb = artists.contains(&b.artist) as u32 * 1000 + b.play_count;
            sb.cmp(&sa)
        });
        let recs: Vec<Song> = recs.into_iter().take(6).cloned().collect();
        if !recs.is_empty() {
            ui.add_space(16.0);
            section_title(ui, "Recommended");
            ui.label(RichText::new("Based on what's in this playlist").color(TEXT_DIM).small());
            ui.add_space(4.0);
            for s in recs {
                ui.horizontal(|ui| {
                    art(ui, Some(&s), 40.0, 4.0);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 100.0).max(80.0));
                        ui.add(egui::Label::new(RichText::new(&s.title).strong()).truncate());
                        ui.add(egui::Label::new(RichText::new(&s.artist).color(TEXT_DIM).small()).truncate());
                    });
                    if ghost_button(ui, "Add").clicked() {
                        self.actions.push(Action::AddToPlaylist { pid: pid.to_string(), ids: vec![s.id.clone()] });
                    }
                });
            }
        }
    }

    // ------------------------------------------------------------------
    pub fn ui_artist(&mut self, ui: &mut Ui, artist: &str) {
        let accent = self.accent;
        let time = ui.input(|i| i.time);
        self.ensure_artist_page(artist);
        let ids = self.lib.songs_by_artist(artist);
        let plays: u32 = ids.iter().filter_map(|i| self.lib.song(i)).map(|s| s.play_count).sum();
        let first = ids.first().and_then(|i| self.lib.song(i)).cloned();
        let (online, failed) = match self.artists_online.get(&artist.to_lowercase()) {
            Some(ArtistOnline::Ready(p)) => (Some(p.clone()), None),
            Some(ArtistOnline::Failed(e)) => (None, Some(e.clone())),
            _ => (None, None),
        };
        let name = online.as_ref().map_or(artist.to_string(), |p| p.artist.name.clone());
        let mut sub = Vec::new();
        if let Some(a) = online.as_ref().map(|p| &p.artist.audience).filter(|a| !a.is_empty()) {
            sub.push(a.clone());
        }
        sub.push(if ids.is_empty() {
            "None in your library yet".to_string()
        } else {
            let n = if ids.len() == 1 { "1 song".to_string() } else { format!("{} songs", ids.len()) };
            format!("{n} in your library \u{00b7} {plays} plays")
        });
        let picture = online.as_ref().map(|p| p.artist.thumbnail.clone()).filter(|t| !t.is_empty());
        collection_header(ui, "ARTIST", &name, &sub.join(" \u{00b7} "), "", |ui, rect| match &picture {
            Some(url) => {
                ui.painter().circle_filled(rect.center(), rect.width() / 2.0, CARD_HOVER);
                egui::Image::new(url.as_str())
                    .corner_radius(CornerRadius::same((rect.width() / 2.0).min(255.0) as u8))
                    .paint_at(ui, rect);
            }
            None => paint_art(ui, rect, first.as_ref(), rect.width() / 2.0),
        });
        let popular = online.as_ref().map(|p| p.songs.clone()).unwrap_or_default();
        let playing_here = self.p.context == artist && self.p.playing;
        let (play, shuffle, more) = action_bar(ui, accent, playing_here, false);
        if play {
            if !ids.is_empty() {
                self.actions.push(Action::PlayList { ids: ids.clone(), start: 0, context: artist.to_string() });
            } else if let Some(top) = popular.first() {
                self.actions.push(Action::Download { item: top.clone(), play: true, playlist: None });
            }
        }
        if shuffle && !ids.is_empty() {
            self.actions.push(Action::PlayShuffled { ids: ids.clone(), context: artist.to_string() });
        }
        if more.clicked() {
            self.actions.push(Action::Search(artist.to_string()));
        }
        ui.add_space(8.0);
        if !ids.is_empty() {
            section_title(ui, "In your library");
            let (time, cur) = self.rc_parts(ui);
            let rc = row_ctx(&self.lib, accent, cur.as_deref(), self.p.playing, time);
            song_list(ui, &rc, &ids, artist, &RowKind::Normal, &mut self.actions);
            ui.add_space(14.0);
        }
        ui.horizontal(|ui| {
            section_title(ui, "Popular");
            let missing: Vec<SearchResult> = popular.iter().take(10).filter(|r| !self.lib.songs.contains_key(&r.id)).cloned().collect();
            if !missing.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_button(ui, &format!("\u{2B07}  Download top {}", missing.len())).clicked() {
                        self.actions.push(Action::DownloadMany { items: missing.clone(), new_playlist: None });
                    }
                });
            }
        });
        if let Some(e) = failed {
            ui.label(RichText::new(format!("Could not load popular songs: {e}")).color(TEXT_DIM));
            if ghost_button(ui, "Try again").clicked() {
                self.artists_online.remove(&artist.to_lowercase());
            }
        } else if online.is_none() {
            for _ in 0..5 {
                skeleton_row(ui, time);
            }
        } else if popular.is_empty() {
            ui.label(RichText::new("No songs found on YouTube Music").color(TEXT_DIM));
        }
        for (i, r) in popular.iter().enumerate() {
            self.result_row(ui, r, i, time);
        }
    }

    // ------------------------------------------------------------------
    pub fn ui_history(&mut self, ui: &mut Ui) {
        let accent = self.accent;
        ui.add_space(8.0);
        ui.label(RichText::new("History").font(font_bold(32.0)));
        ui.label(RichText::new("Everything you listened to, newest first").color(TEXT_DIM));
        ui.add_space(12.0);
        if self.lib.history.is_empty() {
            empty_state(ui, "\u{1F552}", "Nothing here yet", "Songs you listen to for more than 30 seconds show up here.");
            return;
        }
        let today = Local::now().date_naive();
        let entries: Vec<_> = self.lib.history.iter().take(400).cloned().collect();
        let (time, cur) = self.rc_parts(ui);
        let rc = row_ctx(&self.lib, accent, cur.as_deref(), self.p.playing, time);
        let mut last_day = None;
        let mut group: Vec<String> = Vec::new();
        let mut group_times: Vec<String> = Vec::new();
        let flush = |ui: &mut Ui, group: &mut Vec<String>, times: &mut Vec<String>, actions: &mut Vec<Action>| {
            for (i, id) in group.iter().enumerate() {
                if let Some(s) = rc.lib.song(id) {
                    song_row(ui, &rc, s, i, group, "History", &RowKind::History(times[i].clone()), actions);
                }
            }
            group.clear();
            times.clear();
        };
        for e in entries {
            let day = e.at.date_naive();
            if last_day != Some(day) {
                flush(ui, &mut group, &mut group_times, &mut self.actions);
                let label = if day == today {
                    "Today".to_string()
                } else if Some(day) == today.pred_opt() {
                    "Yesterday".to_string()
                } else if (today - day).num_days() < 7 {
                    e.at.format("%A").to_string()
                } else {
                    e.at.format("%A %d %B %Y").to_string()
                };
                section_title(ui, &label);
                last_day = Some(day);
            }
            group.push(e.id.clone());
            group_times.push(e.at.format("%H:%M").to_string());
        }
        flush(ui, &mut group, &mut group_times, &mut self.actions);
    }

    // ------------------------------------------------------------------
    pub fn ui_stats(&mut self, ui: &mut Ui) {
        let accent = self.accent;
        ui.add_space(8.0);
        ui.label(RichText::new("Your stats").font(font_bold(32.0)));
        ui.label(RichText::new("A look at how you listen").color(TEXT_DIM));
        ui.add_space(14.0);

        let total_secs: f64 = self.lib.songs.values().map(|s| s.listened_secs).sum();
        let plays: u32 = self.lib.songs.values().map(|s| s.play_count).sum();
        let artists = self.lib.top_artists(usize::MAX);
        let lib_secs: f64 = self.lib.songs.values().map(|s| s.duration).sum();

        let tiles = [
            ("Listening time", fmt_long(total_secs), "\u{23F1}"),
            ("Plays", plays.to_string(), "\u{25B6}"),
            ("Songs", format!("{} ({})", self.lib.songs.len(), fmt_long(lib_secs)), "\u{266B}"),
            ("Artists", artists.len().to_string(), "\u{1F464}"),
        ];
        let gap = 14.0;
        let cols = if ui.available_width() > 900.0 { 4 } else { 2 };
        let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
        for chunk in tiles.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (label, value, glyph) in chunk {
                    let (rect, _) = ui.allocate_exact_size(vec2(w, 96.0), Sense::hover());
                    ui.painter().rect_filled(rect, 12.0, CARD);
                    hgradient(ui.painter(), rect.shrink(1.0), with_alpha(accent, 0.12), with_alpha(accent, 0.0));
                    ui.painter().text(rect.min + vec2(18.0, 18.0), Align2::LEFT_TOP, *label, font(13.0), TEXT_DIM);
                    ui.painter().text(rect.min + vec2(18.0, 42.0), Align2::LEFT_TOP, value, font_bold(26.0), TEXT);
                    ui.painter().text(rect.right_top() + vec2(-22.0, 26.0), Align2::CENTER_CENTER, *glyph, font(22.0), with_alpha(accent, 0.8));
                }
            });
            ui.add_space(gap - 6.0);
        }

        // last 14 days
        section_title(ui, "Last 14 days");
        let today = Local::now().date_naive();
        let mut days = [0.0f64; 14];
        let mut hours = [0.0f64; 24];
        for h in &self.lib.history {
            let d = (today - h.at.date_naive()).num_days();
            if (0..14).contains(&d) {
                days[13 - d as usize] += h.secs / 60.0;
            }
            hours[h.at.hour() as usize] += h.secs / 60.0;
        }
        let labels: Vec<String> = (0..14)
            .map(|i| {
                let d = today - chrono::Duration::days(13 - i as i64);
                if i == 13 {
                    "Today".into()
                } else {
                    d.format("%a").to_string()
                }
            })
            .collect();
        bar_chart(ui, &days, &labels, accent, |v| format!("{:.0} min", v));

        section_title(ui, "When you listen");
        let hl: Vec<String> = (0..24).map(|h| if h % 3 == 0 { format!("{h}:00") } else { String::new() }).collect();
        bar_chart(ui, &hours, &hl, accent, |v| format!("{:.0} min", v));

        ui.add_space(8.0);
        let half = (ui.available_width() - 24.0) / 2.0;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(half);
                section_title(ui, "Top songs");
                let mut top: Vec<&Song> = self.lib.songs.values().filter(|s| s.play_count > 0).collect();
                top.sort_by(|a, b| b.play_count.cmp(&a.play_count));
                let max = top.first().map(|s| s.play_count).unwrap_or(1).max(1);
                let ids: Vec<String> = top.iter().take(10).map(|s| s.id.clone()).collect();
                for (i, s) in top.iter().take(10).enumerate() {
                    let r = ranked_row(ui, i, Some(s), &s.title, &s.artist, s.play_count, max, accent, false);
                    if r.double_clicked() {
                        self.actions.push(Action::PlayList { ids: ids.clone(), start: i, context: "Top songs".into() });
                    }
                }
                if top.is_empty() {
                    ui.label(RichText::new("Play some music first!").color(TEXT_DIM));
                }
            });
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.set_width(half);
                section_title(ui, "Top artists");
                let max = artists.first().map(|a| a.1).unwrap_or(1).max(1);
                for (i, (a, p, n)) in artists.iter().take(10).enumerate() {
                    let first = self.lib.songs_by_artist(a).first().and_then(|id| self.lib.song(id)).cloned();
                    let r = ranked_row(ui, i, first.as_ref(), a, &format!("{n} songs"), *p, max, accent, true);
                    if r.clicked() {
                        self.actions.push(Action::Navigate(View::Artist(a.clone())));
                    }
                }
            });
        });

        // fun facts
        ui.add_space(10.0);
        let most_skipped = self.lib.songs.values().filter(|s| s.skip_count > 2).max_by_key(|s| s.skip_count);
        let weekday = {
            let mut w = [0.0f64; 7];
            for h in &self.lib.history {
                w[h.at.weekday().num_days_from_monday() as usize] += h.secs;
            }
            let names = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
            w.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).filter(|(_, v)| **v > 0.0).map(|(i, _)| names[i])
        };
        Frame::new().fill(CARD).corner_radius(12).inner_margin(Margin::same(16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Fun facts").font(font_bold(16.0)));
            if let Some(d) = weekday {
                ui.label(RichText::new(format!("\u{2022} {d} is your biggest listening day.")).color(TEXT_DIM));
            }
            if let Some(h) = hours.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).filter(|(_, v)| **v > 0.0) {
                ui.label(RichText::new(format!("\u{2022} You listen most around {}:00.", h.0)).color(TEXT_DIM));
            }
            if let Some(s) = most_skipped {
                ui.label(RichText::new(format!("\u{2022} You skip \"{}\" a lot ({} times). Maybe time to let it go?", s.title, s.skip_count)).color(TEXT_DIM));
            }
            let never = self.lib.songs.values().filter(|s| s.play_count == 0).count();
            if never > 0 {
                ui.label(RichText::new(format!("\u{2022} {never} songs in your library were never played.")).color(TEXT_DIM));
            }
        });
    }

    // ------------------------------------------------------------------
    pub fn ui_downloads(&mut self, ui: &mut Ui) {
        let accent = self.accent;
        let time = ui.input(|i| i.time);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Downloads").font(font_bold(32.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.dl.jobs.iter().any(|j| !j.state.is_active()) && ghost_button(ui, "Clear finished").clicked() {
                    self.dl.clear_finished();
                }
            });
        });
        ui.add_space(10.0);

        // tool status
        Frame::new().fill(CARD).corner_radius(12).inner_margin(Margin::same(14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (ok, text) = match (&self.ytdlp, &self.ytdlp_version) {
                    (Some(_), Some(v)) => (true, format!("yt-dlp {v}")),
                    (Some(_), None) => (true, "yt-dlp found".into()),
                    (None, _) => (false, "yt-dlp not found".into()),
                };
                ui.label(RichText::new(if ok { "\u{25CF}" } else { "\u{25CF}" }).color(if ok { SUCCESS } else { DANGER }));
                ui.label(text);
                ui.add_space(16.0);
                let ff = self.ffmpeg.is_some();
                ui.label(RichText::new("\u{25CF}").color(if ff { SUCCESS } else { Color32::from_rgb(250, 190, 80) }));
                ui.label(if ff { "ffmpeg found" } else { "ffmpeg not found (downloads stay in their original format)" });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.updating_ytdlp {
                        ui.spinner();
                    } else if self.ytdlp.is_some() && ghost_button(ui, "Update yt-dlp").clicked() {
                        self.start_ytdlp_update();
                    }
                });
            });
        });
        ui.add_space(12.0);

        if self.dl.jobs.is_empty() {
            empty_state(ui, "\u{2B07}", "No downloads", "Songs you download from search show up here.");
            return;
        }
        let mut cancel = None;
        let mut retry = None;
        let mut play = None;
        for j in self.dl.jobs.iter().rev() {
            Frame::new().fill(PANEL).corner_radius(10).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(80.0, 45.0), Sense::hover());
                    ui.painter().rect_filled(rect, 6.0, CARD_HOVER);
                    egui::Image::new(j.item.thumbnail.as_str()).corner_radius(6).paint_at(ui, rect);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 130.0).max(100.0));
                        ui.add(egui::Label::new(RichText::new(&j.item.title).strong()).truncate());
                        let (txt, col) = match j.state {
                            JobState::Queued => ("Waiting in queue".to_string(), TEXT_DIM),
                            JobState::Running => (format!("{:.0}%  \u{00b7}  {}  \u{00b7}  {} left", j.progress * 100.0, j.speed, j.eta), TEXT_DIM),
                            JobState::Converting => ("Converting audio\u{2026}".to_string(), TEXT_DIM),
                            JobState::Done => ("\u{2713} Downloaded".to_string(), SUCCESS),
                            JobState::Failed => (format!("\u{26A0} {}", j.error.clone().unwrap_or_default()), DANGER),
                            JobState::Cancelled => ("Cancelled".to_string(), TEXT_FAINT),
                        };
                        ui.add(egui::Label::new(RichText::new(txt).small().color(col)).truncate());
                        if j.state.is_active() {
                            progress_line(ui, ui.available_width(), j.progress, accent, time, j.state == JobState::Queued);
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| match j.state {
                        s if s.is_active() => {
                            if ghost_button(ui, "Cancel").clicked() {
                                cancel = Some(j.key);
                            }
                        }
                        JobState::Failed | JobState::Cancelled => {
                            if ghost_button(ui, "Retry").clicked() {
                                retry = Some(j.key);
                            }
                        }
                        JobState::Done => {
                            if ghost_button(ui, "\u{25B6} Play").clicked() {
                                play = Some(j.item.id.clone());
                            }
                        }
                        _ => {}
                    });
                });
            });
            ui.add_space(6.0);
        }
        if let Some(k) = cancel {
            self.dl.cancel(k);
        }
        if let Some(k) = retry {
            self.dl.retry(k);
        }
        if let Some(id) = play {
            self.actions.push(Action::PlayList { ids: vec![id], start: 0, context: "Downloads".into() });
        }
    }

    // ------------------------------------------------------------------
    pub fn ui_settings(&mut self, ui: &mut Ui) {
        let accent = self.accent;
        ui.add_space(8.0);
        ui.label(RichText::new("Settings").font(font_bold(32.0)));
        ui.add_space(10.0);
        let mut changed = false;

        settings_card(ui, "Appearance", |ui| {
            ui.label(RichText::new("Accent colour").color(TEXT_DIM));
            ui.horizontal_wrapped(|ui| {
                for (name, c) in ACCENTS {
                    let col = Color32::from_rgb(c[0], c[1], c[2]);
                    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                    ui.painter().circle_filled(r.center(), 15.0, col);
                    if self.lib.settings.accent == *c {
                        ui.painter().circle_stroke(r.center(), 17.0, Stroke::new(2.0_f32, TEXT));
                    }
                    if resp.on_hover_text(*name).clicked() {
                        self.set_accent(*c);
                    }
                }
                let mut rgb = self.lib.settings.accent;
                if ui.color_edit_button_srgb(&mut rgb).on_hover_text("Custom colour").changed() {
                    self.set_accent(rgb);
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Interface size");
                let mut s = self.lib.settings.ui_scale;
                if ui.add(egui::Slider::new(&mut s, 0.8..=1.5).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).drag_stopped() {
                    self.lib.settings.ui_scale = s;
                    let a = self.lib.settings.accent;
                    theme::apply(&self.ctx, a, s);
                    changed = true;
                } else {
                    self.lib.settings.ui_scale = s;
                }
            });
            changed |= ui.checkbox(&mut self.lib.settings.compact_rows, "Compact song rows").changed();
            changed |= ui.checkbox(&mut self.lib.settings.show_visualizer, "Show audio visualizer").changed();
        });

        settings_card(ui, "Playback", |ui| {
            ui.horizontal(|ui| {
                ui.label("Crossfade");
                changed |= ui
                    .add(egui::Slider::new(&mut self.lib.settings.crossfade_secs, 0.0..=12.0).step_by(0.5).custom_formatter(|v, _| if v == 0.0 { "Off".into() } else { format!("{v:.1} s") }))
                    .changed();
            });
            if ui.checkbox(&mut self.lib.settings.fade_on_pause, "Smooth fade when pausing and resuming").changed() {
                self.engine.send(crate::audio::Cmd::FadeOnPause(self.lib.settings.fade_on_pause));
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.label("Playback speed");
                if ui.add(egui::Slider::new(&mut self.lib.settings.speed, 0.5..=2.0).step_by(0.05).custom_formatter(|v, _| format!("{v:.2}\u{00d7}"))).changed() {
                    self.engine.send(crate::audio::Cmd::Speed(self.lib.settings.speed));
                    changed = true;
                }
                if ui.small_button("Reset").clicked() {
                    self.lib.settings.speed = 1.0;
                    self.engine.send(crate::audio::Cmd::Speed(1.0));
                    changed = true;
                }
            });
            ui.label(RichText::new("Speed also changes pitch, like a record player (nightcore at 1.25\u{00d7}).").small().color(TEXT_FAINT));
            changed |= ui.checkbox(&mut self.lib.settings.autoplay, "Autoplay similar songs when the queue ends").changed();
            changed |= ui.checkbox(&mut self.lib.settings.restore_session, "Resume where you left off on startup").changed();
        });

        settings_card(ui, "Equalizer", |ui| {
            let mut eq_changed = ui.checkbox(&mut self.lib.settings.eq_enabled, "Enable equalizer").changed();
            ui.add_space(6.0);
            ui.add_enabled_ui(self.lib.settings.eq_enabled, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (name, gains) in audio_eq_presets() {
                        let sel = self.lib.settings.eq_gains == *gains;
                        if chip(ui, name, sel, accent).clicked() {
                            self.lib.settings.eq_gains = *gains;
                            eq_changed = true;
                        }
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for i in 0..5 {
                        ui.vertical(|ui| {
                            ui.set_width(56.0);
                            let r = ui.add(
                                egui::Slider::new(&mut self.lib.settings.eq_gains[i], -12.0..=12.0)
                                    .vertical()
                                    .step_by(0.5)
                                    .show_value(false),
                            );
                            eq_changed |= r.changed();
                            ui.label(RichText::new(format!("{:+.1}", self.lib.settings.eq_gains[i])).small().color(TEXT_DIM));
                            ui.label(RichText::new(crate::audio::EQ_LABELS[i]).small().strong());
                        });
                    }
                });
            });
            if eq_changed {
                self.engine.eq.set(self.lib.settings.eq_enabled, self.lib.settings.eq_gains);
                changed = true;
            }
        });

        settings_card(ui, "Downloads", |ui| {
            ui.horizontal(|ui| {
                ui.label("Save music to");
                ui.label(RichText::new(self.lib.settings.download_dir.display().to_string()).color(TEXT_DIM));
            });
            ui.horizontal(|ui| {
                if ghost_button(ui, "Change folder\u{2026}").clicked() {
                    if let Some(d) = rfd::FileDialog::new().set_directory(&self.lib.settings.download_dir).pick_folder() {
                        self.lib.settings.download_dir = d;
                        changed = true;
                    }
                }
                if ghost_button(ui, "Open folder").clicked() {
                    let _ = open::that(&self.lib.settings.download_dir);
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Audio format");
                egui::ComboBox::from_id_salt("fmt")
                    .selected_text(match self.lib.settings.audio_format {
                        AudioFormat::Original => "Best quality (M4A)",
                        AudioFormat::M4a => "M4A",
                        AudioFormat::Mp3 => "MP3 (best compatibility)",
                    })
                    .show_ui(ui, |ui| {
                        changed |= ui.selectable_value(&mut self.lib.settings.audio_format, AudioFormat::Original, "Best quality (M4A)").changed();
                        changed |= ui.selectable_value(&mut self.lib.settings.audio_format, AudioFormat::M4a, "M4A").changed();
                        changed |= ui.selectable_value(&mut self.lib.settings.audio_format, AudioFormat::Mp3, "MP3 (best compatibility)").changed();
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Parallel downloads");
                changed |= ui.add(egui::Slider::new(&mut self.lib.settings.concurrent_downloads, 1..=6)).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Search results");
                changed |= ui.add(egui::Slider::new(&mut self.lib.settings.search_results, 5..=50)).changed();
            });
            changed |= ui.checkbox(&mut self.lib.settings.clean_titles, "Clean up titles (removes \"Official Video\" and splits artist from title)").changed();
            changed |= ui.checkbox(&mut self.lib.settings.notify_downloads, "Show a notification when a download finishes").changed();
        });

        settings_card(ui, "Windows", |ui| {
            let mut auto = self.autostart;
            if ui.checkbox(&mut auto, "Start Melodify when Windows starts (in the tray, without a window)").changed() {
                match crate::desktop::set_autostart(auto) {
                    Ok(()) => self.autostart = auto,
                    Err(e) => self.toast(e, crate::app::ToastKind::Error),
                }
            }
            let mut tray = self.lib.settings.tray_icon;
            if ui.checkbox(&mut tray, "Show Melodify in the notification area").changed() {
                self.lib.settings.tray_icon = tray;
                self.set_tray(ui.ctx(), tray);
                changed = true;
            }
            ui.add_enabled_ui(self.lib.settings.tray_icon, |ui| {
                changed |= ui
                    .checkbox(&mut self.lib.settings.close_to_tray, "Keep playing in the tray when the window is closed")
                    .changed();
            });
            ui.label(RichText::new("Quit for real from the tray icon menu.").small().color(TEXT_FAINT));
        });

        settings_card(ui, "Integrations", |ui| {
            if ui.checkbox(&mut self.lib.settings.discord_presence, "Show what you're listening to on Discord").changed() {
                self.discord_set(self.lib.settings.discord_presence);
                changed = true;
            }
            let mut mc = self.lib.settings.media_controls;
            if ui.checkbox(&mut mc, "Windows media overlay and media keys").changed() {
                self.set_media_controls(mc);
                if mc {
                    self.toast("Restart Melodify to enable media controls", crate::app::ToastKind::Info);
                }
            }
            changed |= ui.checkbox(&mut self.lib.settings.auto_lyrics, "Fetch lyrics automatically (lrclib.net)").changed();
        });

        settings_card(ui, "Storage", |ui| {
            ui.horizontal(|ui| {
                ui.label("Shrink songs not played for");
                let mut d = self.lib.settings.compress_after_days;
                if ui
                    .add_enabled(self.ffmpeg.is_some(), egui::Slider::new(&mut d, 0..=365).custom_formatter(|v, _| if v == 0.0 { "Never".into() } else { format!("{v:.0} days") }))
                    .changed()
                {
                    self.lib.settings.compress_after_days = d;
                    changed = true;
                }
            });
            ui.label(RichText::new("Saves disk space by re-encoding rarely played songs to a smaller mono file. Needs ffmpeg. Runs at startup.").small().color(TEXT_FAINT));
            ui.add_space(6.0);
            let size: u64 = self.lib.songs.values().filter_map(|s| std::fs::metadata(&s.file).ok()).map(|m| m.len()).sum();
            ui.label(format!("Library size on disk: {:.1} MB", size as f64 / 1_048_576.0));
            ui.horizontal(|ui| {
                if ghost_button(ui, "Remove missing files").clicked() {
                    let removed = self.lib.prune_missing();
                    self.toast(format!("Removed {} missing songs", removed.len()), crate::app::ToastKind::Info);
                    changed = true;
                }
                if ghost_button(ui, "Open data folder").clicked() {
                    let _ = open::that(&crate::paths::paths().root);
                }
                if ghost_button(ui, "Clear lyrics cache").clicked() {
                    let _ = std::fs::remove_dir_all(&crate::paths::paths().lyrics);
                    let _ = std::fs::create_dir_all(&crate::paths::paths().lyrics);
                    self.lyrics.clear();
                    self.toast("Lyrics cache cleared", crate::app::ToastKind::Info);
                }
            });
        });

        settings_card(ui, "Tools", |ui| {
            ui.horizontal(|ui| {
                ui.label("yt-dlp:");
                match (&self.ytdlp, &self.ytdlp_version) {
                    (Some(p), v) => {
                        ui.label(RichText::new(format!("{} {}", p.display(), v.clone().unwrap_or_default())).color(TEXT_DIM));
                    }
                    (None, _) => {
                        ui.label(RichText::new("not found").color(DANGER));
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("ffmpeg:");
                match &self.ffmpeg {
                    Some(p) => ui.label(RichText::new(p.display().to_string()).color(TEXT_DIM)),
                    None => ui.label(RichText::new("not found (optional)").color(TEXT_FAINT)),
                };
            });
            ui.horizontal(|ui| {
                ui.label("Custom yt-dlp path");
                let r = ui.add(egui::TextEdit::singleline(&mut self.lib.settings.ytdlp_path).hint_text("auto detect").desired_width(320.0));
                if r.lost_focus() {
                    changed = true;
                    self.redetect_tools();
                }
            });
            ui.horizontal(|ui| {
                if ghost_button(ui, "Detect again").clicked() {
                    self.redetect_tools();
                }
                if self.ytdlp.is_some() {
                    if self.updating_ytdlp {
                        ui.spinner();
                    } else if ghost_button(ui, "Update yt-dlp").clicked() {
                        self.start_ytdlp_update();
                    }
                } else if ghost_button(ui, "Get yt-dlp").clicked() {
                    let _ = open::that("https://github.com/yt-dlp/yt-dlp#installation");
                }
            });
            ui.label(RichText::new("Tip: put yt-dlp.exe and ffmpeg.exe next to Melodify.exe, or install them with winget or scoop.").small().color(TEXT_FAINT));
        });

        settings_card(ui, "About", |ui| {
            ui.horizontal(|ui| {
                brand_logo(ui, 22.0);
                ui.label(RichText::new(format!("Melodify {}", env!("CARGO_PKG_VERSION"))).strong());
            });
            ui.label(RichText::new("Rewritten from scratch in Rust. Lyrics by lrclib.net. Search and downloads by yt-dlp.").color(TEXT_DIM));
            ui.horizontal(|ui| {
                if ghost_button(ui, "Keyboard shortcuts").clicked() {
                    self.modal = Modal::Shortcuts;
                }
            });
        });

        if changed {
            self.mark_dirty();
        }
    }

    fn discord_set(&mut self, on: bool) {
        // the Discord client lives on its own thread
        self.discord_enable(on);
    }

    // ------------------------------------------------------------------
    pub fn ui_now_playing(&mut self, ui: &mut Ui) {
        let accent = self.accent;
        let Some(song) = self.current_song().cloned() else {
            ui.add_space(60.0);
            empty_state(ui, "\u{266B}", "Nothing is playing", "Pick a song from your library to get going.");
            return;
        };
        let full = ui.max_rect();
        let vis_h = if self.lib.settings.show_visualizer { 70.0 } else { 0.0 };
        let content = Rect::from_min_max(full.min + vec2(28.0, 6.0), full.max - vec2(28.0, 16.0 + vis_h));
        let left_w = (content.width() * 0.42).clamp(260.0, 460.0);
        let left = Rect::from_min_size(content.min, vec2(left_w, content.height()));
        let right = Rect::from_min_max(pos2(left.right() + 36.0, content.top()), content.max);

        // left: cover + info
        ui.scope_builder(egui::UiBuilder::new().max_rect(left).layout(Layout::top_down(Align::Min)), |ui| {
            let size = left_w.min(content.height() - 150.0).max(160.0);
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            let pulse = if self.p.playing { self.spectrum.peak * 0.012 } else { 0.0 };
            let rect = rect.expand(size * pulse);
            for i in 0..8 {
                let e = i as f32 * 4.0;
                ui.painter().rect_filled(rect.expand(e).translate(vec2(0.0, 10.0)), 12.0 + e, Color32::from_black_alpha(14));
            }
            paint_art(ui, rect, Some(&song), 12.0);
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(size - 40.0);
                    ui.add(egui::Label::new(RichText::new(&song.title).font(font_bold(28.0))).truncate());
                    let a = ui.add(egui::Label::new(RichText::new(&song.artist).font(font(17.0)).color(TEXT_DIM)).truncate().sense(Sense::click()));
                    if a.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.actions.push(Action::Navigate(View::Artist(song.artist.clone())));
                    }
                });
                if heart(ui, self.lib.is_liked(&song.id), 34.0, true).clicked() {
                    self.actions.push(Action::ToggleLike(song.id.clone()));
                }
            });
            ui.add_space(8.0);
            let next = self.upcoming().first().and_then(|id| self.lib.song(id)).cloned();
            if let Some(n) = next {
                let (r, resp) = ui.allocate_exact_size(vec2(size, 52.0), Sense::click());
                ui.painter().rect_filled(r, 10.0, if resp.hovered() { with_alpha(Color32::WHITE, 0.12) } else { with_alpha(Color32::WHITE, 0.06) });
                paint_art(ui, Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(36.0, 36.0)), Some(&n), 4.0);
                ui.painter().text(r.min + vec2(54.0, 10.0), Align2::LEFT_TOP, "NEXT UP", font_bold(10.5), TEXT_DIM);
                let g = truncate_galley(ui.painter(), &format!("{}  \u{00b7}  {}", n.title, n.artist), font(13.5), TEXT, r.width() - 64.0);
                ui.painter().galley(r.min + vec2(54.0, 26.0), g, TEXT);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.actions.push(Action::Next);
                }
            }
        });

        // right: lyrics
        ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(Layout::top_down(Align::Min)), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Lyrics").font(font_bold(20.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let menu = glyph_btn(ui, "\u{22EF}", 30.0, false, accent, "Lyrics options");
                    let popup = Id::new("lyr-menu");
                    if menu.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(popup));
                    }
                    egui::popup::popup_below_widget(ui, popup, &menu, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                        ui.set_min_width(200.0);
                        if menu_item(ui, "\u{21BB}  Search again") {
                            self.actions.push(Action::RefetchLyrics(song.id.clone()));
                        }
                        if menu_item(ui, "\u{270F}  Edit lyrics\u{2026}") {
                            self.actions.push(Action::EditLyrics(song.id.clone()));
                        }
                    });
                    let has_synced = matches!(self.lyrics.get(&song.id), Some(LyricsState::Found(l)) if !l.synced.is_empty());
                    if has_synced {
                        let off = song.lyrics_offset;
                        if ui.small_button("+0.5s").on_hover_text("Lyrics are early: show them later").clicked() {
                            self.adjust_offset(&song.id, 0.5);
                        }
                        ui.label(RichText::new(format!("{off:+.1}s")).small().color(TEXT_DIM));
                        if ui.small_button("\u{2212}0.5s").on_hover_text("Lyrics are late: show them earlier").clicked() {
                            self.adjust_offset(&song.id, -0.5);
                        }
                        if !self.lyrics_follow && ghost_button(ui, "\u{21BA} Sync").clicked() {
                            self.lyrics_follow = true;
                            self.lyrics_last_line = None;
                        }
                    }
                });
            });
            ui.add_space(8.0);
            self.ui_lyrics_body(ui, &song);
        });

        // visualizer
        if vis_h > 0.0 {
            let vr = Rect::from_min_max(pos2(full.left() + 28.0, full.bottom() - vis_h - 6.0), pos2(full.right() - 28.0, full.bottom() - 6.0));
            let n = self.spectrum.bars.len();
            let gap = 3.0;
            let bw = (vr.width() - gap * (n as f32 - 1.0)) / n as f32;
            let tint = song_color(Some(&song), accent);
            let top_col = theme::lerp_color(tint, Color32::WHITE, 0.45);
            for (i, b) in self.spectrum.bars.iter().enumerate() {
                let h = (b * vr.height()).max(2.0);
                let x = vr.left() + i as f32 * (bw + gap);
                let r = Rect::from_min_max(pos2(x, vr.bottom() - h), pos2(x + bw, vr.bottom()));
                vgradient(ui.painter(), r, with_alpha(top_col, 0.85), with_alpha(tint, 0.25));
            }
        }
    }

    fn adjust_offset(&mut self, id: &str, delta: f64) {
        if let Some(s) = self.lib.songs.get_mut(id) {
            s.lyrics_offset = ((s.lyrics_offset + delta) * 10.0).round() / 10.0;
            self.dirty = true;
        }
    }

    fn ui_lyrics_body(&mut self, ui: &mut Ui, song: &Song) {
        let state = self.lyrics.get(&song.id).cloned();
        match state {
            None => {
                if !self.lib.settings.auto_lyrics {
                    ui.label(RichText::new("Automatic lyrics are turned off.").color(TEXT_DIM));
                    if ghost_button(ui, "Find lyrics").clicked() {
                        self.actions.push(Action::RefetchLyrics(song.id.clone()));
                    }
                } else {
                    let s = song.clone();
                    self.ensure_lyrics(&s, false);
                }
            }
            Some(LyricsState::Loading) => {
                ui.add_space(30.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Looking for lyrics\u{2026}").color(TEXT_DIM));
                });
            }
            Some(LyricsState::NotFound) | Some(LyricsState::Error(_)) => {
                ui.add_space(30.0);
                let err = matches!(state, Some(LyricsState::Error(_)));
                ui.label(RichText::new(if err { "Couldn't reach the lyrics service" } else { "No lyrics found for this song" }).font(font_bold(22.0)));
                let detail = match &state {
                    Some(LyricsState::Error(e)) => format!("Check your connection and try again. ({e})"),
                    _ => "Fix the title or artist, or paste the lyrics yourself.".to_string(),
                };
                ui.label(RichText::new(detail).color(TEXT_DIM));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ghost_button(ui, "Try again").clicked() {
                        self.actions.push(Action::RefetchLyrics(song.id.clone()));
                    }
                    if ghost_button(ui, "Edit song details").clicked() {
                        self.actions.push(Action::EditSong(song.id.clone()));
                    }
                    if ghost_button(ui, "Add lyrics").clicked() {
                        self.actions.push(Action::EditLyrics(song.id.clone()));
                    }
                });
            }
            Some(LyricsState::Found(l)) => {
                if l.instrumental && l.synced.is_empty() && l.plain.is_none() {
                    ui.add_space(30.0);
                    ui.label(RichText::new("\u{266B} Instrumental").font(font_bold(26.0)).color(TEXT_DIM));
                    return;
                }
                let area = ui.available_rect_before_wrap();
                let user_scrolled = ui.rect_contains_pointer(area) && ui.input(|i| i.raw_scroll_delta.y != 0.0);
                if user_scrolled {
                    self.lyrics_follow = false;
                }
                if !l.synced.is_empty() {
                    let t = self.p.seek_preview.unwrap_or(self.p.position) - song.lyrics_offset;
                    let cur = l.line_at(t + 0.15);
                    let changed = cur != self.lyrics_last_line;
                    self.lyrics_last_line = cur;
                    let follow = self.lyrics_follow;
                    let mut seek_to = None;
                    egui::ScrollArea::vertical().id_salt("lyrics").auto_shrink([false, false]).show(ui, |ui| {
                        ui.add_space(area.height() * 0.3);
                        for (i, (ts, line)) in l.synced.iter().enumerate() {
                            let is_cur = Some(i) == cur;
                            let past = cur.is_some_and(|c| i < c);
                            let target = if is_cur { 1.0 } else { 0.0 };
                            let k = ui.ctx().animate_value_with_time(Id::new(("lyr", &song.id, i)), target, 0.25);
                            let color = if is_cur {
                                TEXT
                            } else if past {
                                with_alpha(TEXT, 0.42)
                            } else {
                                with_alpha(TEXT, 0.6)
                            };
                            let text = if line.trim().is_empty() { "\u{266A}" } else { line.as_str() };
                            let size = 25.0 + k * 3.0;
                            let r = ui.add(egui::Label::new(RichText::new(text).font(font_bold(size)).color(color)).wrap().sense(Sense::click()));
                            let line_rect = r.rect;
                            if r.hovered() {
                                ui.painter().rect_stroke(r.rect.expand(4.0), 6.0, Stroke::new(1.0_f32, with_alpha(TEXT, 0.15)), StrokeKind::Outside);
                            }
                            if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(fmt_time(*ts)).clicked() {
                                seek_to = Some(ts + song.lyrics_offset);
                            }
                            if is_cur && follow && changed {
                                ui.scroll_to_rect(line_rect, Some(Align::Center));
                            }
                            ui.add_space(10.0);
                        }
                        ui.add_space(area.height() * 0.5);
                    });
                    if let Some(t) = seek_to {
                        self.lyrics_follow = true;
                        self.lyrics_last_line = None;
                        self.actions.push(Action::Seek(t.max(0.0)));
                    }
                } else if let Some(plain) = &l.plain {
                    egui::ScrollArea::vertical().id_salt("lyrics-plain").auto_shrink([false, false]).show(ui, |ui| {
                        for line in plain.lines() {
                            ui.label(RichText::new(line).font(font_bold(21.0)).color(with_alpha(TEXT, 0.85)));
                        }
                        ui.add_space(10.0);
                        ui.label(RichText::new("These lyrics aren't synced to the music yet.").small().color(TEXT_FAINT));
                    });
                }
            }
        }
    }
}

/// A section title with a hint and an optional "Show all" link. Returns true
/// when the link was clicked.
fn section_more(ui: &mut Ui, title: &str, hint: &str, more: bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        section_title(ui, title);
        if !hint.is_empty() {
            ui.label(RichText::new(hint).color(TEXT_FAINT).small());
        }
        if more {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let r = ui.add(egui::Label::new(RichText::new("Show all").color(TEXT_DIM).font(font_bold(13.0))).sense(Sense::click()));
                clicked = r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            });
        }
    });
    clicked
}

fn settings_card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    Frame::new().fill(CARD).corner_radius(14).inner_margin(Margin::same(18)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).font(font_bold(18.0)));
        ui.add_space(8.0);
        add(ui);
    });
    ui.add_space(12.0);
}

fn progress_line(ui: &mut Ui, w: f32, frac: f32, accent: Color32, time: f64, indeterminate: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(w, 4.0), Sense::hover());
    ui.painter().rect_filled(r, 2.0, FIELD);
    if indeterminate {
        let t = (time * 0.8).fract() as f32;
        let x0 = r.left() + r.width() * (t * 1.3 - 0.3);
        let seg = Rect::from_min_max(pos2(x0.max(r.left()), r.top()), pos2((x0 + r.width() * 0.3).min(r.right()), r.bottom()));
        ui.painter().rect_filled(seg, 2.0, with_alpha(accent, 0.7));
    } else {
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * frac.clamp(0.0, 1.0), 4.0)), 2.0, accent);
    }
}

fn bar_chart(ui: &mut Ui, values: &[f64], labels: &[String], accent: Color32, fmt: impl Fn(f64) -> String) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 12.0, CARD);
    let inner = rect.shrink2(vec2(16.0, 14.0));
    let chart = Rect::from_min_max(inner.min, pos2(inner.right(), inner.bottom() - 18.0));
    let max = values.iter().cloned().fold(0.0, f64::max).max(1.0);
    let n = values.len();
    let gap = 6.0;
    let bw = (chart.width() - gap * (n as f32 - 1.0)) / n as f32;
    let hover = resp.hover_pos();
    for (i, v) in values.iter().enumerate() {
        let x = chart.left() + i as f32 * (bw + gap);
        let h = ((v / max) as f32 * chart.height()).max(3.0);
        let r = Rect::from_min_max(pos2(x, chart.bottom() - h), pos2(x + bw, chart.bottom()));
        let hov = hover.is_some_and(|h| h.x >= x && h.x <= x + bw);
        let c = if hov { theme::lerp_color(accent, Color32::WHITE, 0.25) } else { accent };
        p.rect_filled(r, CornerRadius { nw: 4, ne: 4, sw: 1, se: 1 }, if *v > 0.0 { c } else { FIELD });
        if let Some(l) = labels.get(i).filter(|l| !l.is_empty()) {
            p.text(pos2(x + bw / 2.0, chart.bottom() + 10.0), Align2::CENTER_CENTER, l, font(11.0), TEXT_FAINT);
        }
        if hov {
            let g = p.layout_no_wrap(fmt(*v), font_bold(12.0), TEXT);
            let br = Rect::from_center_size(pos2(x + bw / 2.0, r.top() - 14.0), g.size() + vec2(10.0, 4.0));
            p.rect_filled(br, 5.0, Color32::from_rgb(50, 50, 64));
            p.galley(br.min + vec2(5.0, 2.0), g, TEXT);
        }
    }
    ui.add_space(6.0);
}

#[allow(clippy::too_many_arguments)]
fn ranked_row(ui: &mut Ui, i: usize, song: Option<&Song>, title: &str, sub: &str, value: u32, max: u32, accent: Color32, round: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 8.0, ROW_HOVER);
    }
    p.text(pos2(rect.left() + 16.0, rect.center().y), Align2::CENTER_CENTER, (i + 1).to_string(), font_bold(15.0), if i < 3 { accent } else { TEXT_DIM });
    let ar = Rect::from_min_size(pos2(rect.left() + 34.0, rect.top() + 6.0), vec2(38.0, 38.0));
    paint_art(ui, ar, song, if round { 19.0 } else { 4.0 });
    let tw = rect.width() - 34.0 - 50.0 - 90.0;
    let p = ui.painter();
    p.galley(pos2(ar.right() + 10.0, rect.top() + 8.0), truncate_galley(p, title, font(14.0), TEXT, tw), TEXT);
    p.galley(pos2(ar.right() + 10.0, rect.top() + 27.0), truncate_galley(p, sub, font(12.0), TEXT_DIM, tw), TEXT_DIM);
    let bar = Rect::from_min_size(pos2(rect.right() - 86.0, rect.center().y - 3.0), vec2(56.0, 6.0));
    p.rect_filled(bar, 3.0, FIELD);
    p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * value as f32 / max as f32, 6.0)), 3.0, accent);
    p.text(pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, value.to_string(), font(12.0), TEXT_DIM);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn compact_number(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1}K", n as f64 / 1e3),
        1_000_000..=999_999_999 => format!("{:.1}M", n as f64 / 1e6),
        _ => format!("{:.1}B", n as f64 / 1e9),
    }
}

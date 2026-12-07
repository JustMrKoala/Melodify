//! Window layout: sidebar, top bar, player bar, queue, overlays.

pub mod theme;
pub mod views;
pub mod widgets;

use crate::app::{Action, App, Modal, Palette, SleepTimer, SongDrag, ToastKind, View};
use crate::library::Repeat;
use crate::util::{self, fmt_time};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, Frame, Id, Key, Layout, Margin, Rect, RichText, Sense,
    Stroke, StrokeKind, UiBuilder,
};
use theme::*;
use widgets::*;

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(log) = std::env::var_os("MELODIFY_REPAINT_LOG") {
            // debug aid: records why each frame was drawn
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
                let _ = writeln!(f, "{:.3} {:?}", ctx.input(|i| i.time), ctx.repaint_causes());
            }
        }
        self.tick(ctx);
        self.handle_tray(ctx);
        self.track_window(ctx);
        if self.hidden {
            // nobody can see the window: keep the player running, skip the UI
            let ms = if self.p.playing { 250 } else { 1000 };
            ctx.request_repaint_after(std::time::Duration::from_millis(ms));
            return;
        }
        self.handle_shortcuts(ctx);
        self.handle_file_drop(ctx);

        if self.mini.is_some() {
            self.ui_mini(ctx);
        } else {
            egui::TopBottomPanel::bottom("player")
                .exact_height(92.0)
                .frame(Frame::new().fill(SIDEBAR).inner_margin(Margin::symmetric(14, 10)))
                .show_separator_line(false)
                .show(ctx, |ui| self.ui_player_bar(ui));

            egui::SidePanel::left("sidebar")
                .exact_width(244.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::new().fill(SIDEBAR).inner_margin(Margin { left: 10, right: 10, top: 14, bottom: 8 }))
                .show(ctx, |ui| self.ui_sidebar(ui));

            if self.show_queue {
                egui::SidePanel::right("queue")
                    .default_width(340.0)
                    .min_width(280.0)
                    .max_width(520.0)
                    .show_separator_line(false)
                    .frame(Frame::new().fill(PANEL).inner_margin(Margin::symmetric(12, 14)))
                    .show(ctx, |ui| self.ui_queue(ui));
            }

            egui::CentralPanel::default()
                .frame(Frame::new().fill(BG).inner_margin(Margin::ZERO))
                .show(ctx, |ui| {
                    self.ui_main(ui);
                });
        }

        self.ui_modal(ctx);
        self.ui_palette(ctx);
        self.ui_toasts(ctx);
        self.ui_drag_preview(ctx);
        self.process_actions();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_now();
    }
}

impl App {
    // ------------------------------------------------------------------
    // input
    // ------------------------------------------------------------------

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.wants_keyboard_input();
        let modal_open = !matches!(self.modal, Modal::None) || self.palette.is_some();
        let (cmd_k, cmd_f, mouse_back, mouse_fwd) = ctx.input(|i| {
            (
                i.modifiers.command && (i.key_pressed(Key::K) || i.key_pressed(Key::P)),
                i.modifiers.command && i.key_pressed(Key::F),
                i.pointer.button_pressed(egui::PointerButton::Extra1),
                i.pointer.button_pressed(egui::PointerButton::Extra2),
            )
        });
        if cmd_k {
            self.palette = if self.palette.is_some() { None } else { Some(Palette { query: String::new(), selected: 0, just_opened: true }) };
        }
        if cmd_f && !modal_open {
            self.focus_search = true;
        }
        if mouse_back {
            self.go_back();
        }
        if mouse_fwd {
            self.go_forward();
        }
        if typing || modal_open {
            return;
        }
        let input = ctx.input(|i| i.clone());
        let m = input.modifiers;
        let pressed = |k: Key| input.key_pressed(k);
        if pressed(Key::Space) {
            self.toggle_play();
        }
        if m.command && pressed(Key::ArrowRight) {
            self.next(true, 0.0);
        } else if pressed(Key::ArrowRight) {
            self.seek((self.p.position + if m.shift { 30.0 } else { 5.0 }).min(self.p.duration.max(0.0)));
        }
        if m.command && pressed(Key::ArrowLeft) {
            self.prev();
        } else if m.alt && pressed(Key::ArrowLeft) {
            self.go_back();
        } else if pressed(Key::ArrowLeft) {
            self.seek((self.p.position - if m.shift { 30.0 } else { 5.0 }).max(0.0));
        }
        if pressed(Key::ArrowUp) {
            self.set_volume(self.p.volume + 0.05);
        }
        if pressed(Key::ArrowDown) {
            self.set_volume(self.p.volume - 0.05);
        }
        if pressed(Key::M) {
            self.toggle_mute();
        }
        if pressed(Key::S) && !m.command {
            self.toggle_shuffle();
        }
        if pressed(Key::R) && !m.command {
            self.cycle_repeat();
        }
        if pressed(Key::L) && !m.command {
            if let Some(id) = self.p.current.clone() {
                self.actions.push(Action::ToggleLike(id));
            }
        }
        if pressed(Key::Q) {
            self.show_queue = !self.show_queue;
        }
        if pressed(Key::N) && !m.command {
            if self.view == View::NowPlaying {
                self.go_back();
            } else {
                self.navigate(View::NowPlaying);
            }
        }
        if m.command && pressed(Key::M) {
            self.toggle_mini();
        }
        if pressed(Key::Escape) {
            if self.mini.is_some() {
                self.toggle_mini();
            } else if self.view != View::Home {
                self.go_back();
            }
        }
        if pressed(Key::Questionmark) || (m.shift && pressed(Key::Slash)) {
            self.modal = Modal::Shortcuts;
        }
    }

    fn handle_file_drop(&mut self, ctx: &egui::Context) {
        let (dropped, hovering) = ctx.input(|i| {
            (
                i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>(),
                !i.raw.hovered_files.is_empty(),
            )
        });
        if !dropped.is_empty() {
            self.import_paths(dropped);
        }
        if hovering {
            let screen = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("drop")));
            painter.rect_filled(screen, 0.0, Color32::from_black_alpha(190));
            painter.rect_stroke(screen.shrink(24.0), 18.0, Stroke::new(2.0_f32, self.accent), StrokeKind::Inside);
            painter.text(screen.center() - vec2(0.0, 14.0), Align2::CENTER_CENTER, "Drop to add to your library", font_bold(28.0), TEXT);
            painter.text(screen.center() + vec2(0.0, 22.0), Align2::CENTER_CENTER, "MP3, M4A, FLAC, WAV, OGG or whole folders", font(15.0), TEXT_DIM);
        }
    }

    pub fn toggle_mini(&mut self) {
        let ctx = self.ctx.clone();
        if let Some(prev) = self.mini.take() {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(940.0, 620.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(prev));
        } else {
            let size = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size())).unwrap_or(vec2(1280.0, 800.0));
            self.mini = Some(size);
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(320.0, 110.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(460.0, 136.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }
    }

    // ------------------------------------------------------------------
    // sidebar
    // ------------------------------------------------------------------

    fn nav_item(&mut self, ui: &mut egui::Ui, glyph: &str, label: &str, target: View, badge: Option<String>) -> egui::Response {
        let selected = self.view == target;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
        let p = ui.painter();
        if selected {
            p.rect_filled(rect, 8.0, Color32::from_rgb(26, 26, 34));
            p.rect_filled(Rect::from_min_size(rect.min + vec2(0.0, 9.0), vec2(3.0, 20.0)), 2.0, self.accent);
        } else if resp.hovered() {
            p.rect_filled(rect, 8.0, Color32::from_rgb(20, 20, 27));
        }
        let color = if selected || resp.hovered() { TEXT } else { TEXT_DIM };
        p.text(rect.left_center() + vec2(22.0, 0.0), Align2::CENTER_CENTER, glyph, font(17.0), if selected { self.accent } else { color });
        p.text(rect.left_center() + vec2(44.0, 0.0), Align2::LEFT_CENTER, label, if selected { font_bold(14.5) } else { font(14.5) }, color);
        if let Some(b) = badge {
            let g = p.layout_no_wrap(b, font_bold(11.0), on_accent(self.accent));
            let r = Rect::from_center_size(rect.right_center() - vec2(22.0, 0.0), g.size() + vec2(12.0, 4.0));
            p.rect_filled(r, r.height() / 2.0, self.accent);
            p.galley(r.center() - g.size() / 2.0, g, TEXT);
        }
        if resp.clicked() {
            self.navigate(target);
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn ui_sidebar(&mut self, ui: &mut egui::Ui) {
        // logo
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            widgets::brand_logo(ui, 30.0);
            ui.add_space(2.0);
            ui.label(RichText::new("Melodify").font(font_bold(22.0)).color(TEXT));
        });
        ui.add_space(14.0);

        self.nav_item(ui, "\u{2302}", "Home", View::Home, None);
        self.nav_item(ui, "\u{1F50D}", "Search", View::Search, None);
        self.nav_item(ui, "\u{1F4DA}", "Your Library", View::Library, None);
        let liked = self.lib.liked.len();
        let resp = self.nav_item(ui, "\u{2665}", "Liked Songs", View::Liked, (liked > 0).then(|| liked.to_string()));
        if let Some(p) = resp.dnd_release_payload::<SongDrag>() {
            if !self.lib.is_liked(&p.id) {
                self.actions.push(Action::ToggleLike(p.id.clone()));
            }
        }
        drop_highlight(ui, &resp, self.accent);
        self.nav_item(ui, "\u{1F552}", "History", View::History, None);
        self.nav_item(ui, "\u{1F4CA}", "Stats", View::Stats, None);
        let active = self.dl.active_count();
        self.nav_item(ui, "\u{2B07}", "Downloads", View::Downloads, (active > 0).then(|| active.to_string()));
        if let Some(pr) = self.dl.overall_progress() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
            let r = r.shrink2(vec2(14.0, 0.0));
            ui.painter().rect_filled(r, 2.0, FIELD);
            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * pr, r.height())), 2.0, self.accent);
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(RichText::new("PLAYLISTS").font(font_bold(11.5)).color(TEXT_FAINT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                if glyph_btn(ui, "+", 26.0, false, self.accent, "Create playlist").clicked() {
                    self.modal = Modal::NewPlaylist { name: String::new(), add: Vec::new() };
                }
            });
        });
        ui.add_space(4.0);

        let settings_h = 44.0;
        let list_h = (ui.available_height() - settings_h).max(60.0);
        egui::ScrollArea::vertical().max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
            if self.lib.playlists.is_empty() {
                ui.add_space(6.0);
                Frame::new().fill(CARD).corner_radius(10).inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.label(RichText::new("Create your first playlist").font(font_bold(14.0)));
                    ui.label(RichText::new("It's easy, we'll help you.").color(TEXT_DIM).small());
                    ui.add_space(6.0);
                    if accent_button(ui, "Create playlist", TEXT).clicked() {
                        self.modal = Modal::NewPlaylist { name: String::new(), add: Vec::new() };
                    }
                });
            }
            let playlists = self.lib.playlists.clone();
            for pl in &playlists {
                let selected = self.view == View::Playlist(pl.id.clone());
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
                let hovered = resp.hovered();
                if selected {
                    ui.painter().rect_filled(rect, 8.0, Color32::from_rgb(26, 26, 34));
                } else if hovered {
                    ui.painter().rect_filled(rect, 8.0, Color32::from_rgb(20, 20, 27));
                }
                let cover = Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(38.0, 38.0));
                paint_mosaic(ui, cover, &self.lib, &pl.songs, 5.0, color_for(&pl.name));
                let tx = cover.right() + 10.0;
                let w = rect.right() - tx - 6.0;
                let g = truncate_galley(ui.painter(), &pl.name, font(14.0), if selected { self.accent } else { TEXT }, w);
                ui.painter().galley(pos2(tx, rect.top() + 8.0), g, TEXT);
                let playing_here = self.p.context == pl.name && self.p.playing;
                let sub = format!("{}Playlist \u{00b7} {} songs", if playing_here { "\u{266A} " } else { "" }, pl.songs.len());
                let g = truncate_galley(ui.painter(), &sub, font(12.0), if playing_here { self.accent } else { TEXT_DIM }, w);
                ui.painter().galley(pos2(tx, rect.top() + 28.0), g, TEXT_DIM);
                if resp.clicked() {
                    self.navigate(View::Playlist(pl.id.clone()));
                }
                if resp.double_clicked() {
                    self.actions.push(Action::PlayList { ids: pl.songs.clone(), start: 0, context: pl.name.clone() });
                }
                if let Some(payload) = resp.dnd_release_payload::<SongDrag>() {
                    self.actions.push(Action::AddToPlaylist { pid: pl.id.clone(), ids: vec![payload.id.clone()] });
                }
                drop_highlight(ui, &resp, self.accent);
                resp.context_menu(|ui| {
                    ui.set_min_width(200.0);
                    if menu_item(ui, "\u{25B6}  Play") {
                        self.actions.push(Action::PlayList { ids: pl.songs.clone(), start: 0, context: pl.name.clone() });
                    }
                    if menu_item(ui, "\u{1F500}  Shuffle play") {
                        self.actions.push(Action::PlayShuffled { ids: pl.songs.clone(), context: pl.name.clone() });
                    }
                    if menu_item(ui, "\u{2795}  Add to queue") {
                        self.actions.push(Action::AddToQueue(pl.songs.clone()));
                    }
                    ui.separator();
                    if menu_item(ui, "\u{270F}  Rename\u{2026}") {
                        self.actions.push(Action::RenamePlaylist(pl.id.clone()));
                    }
                    if menu_item(ui, "\u{1F4E4}  Export as M3U\u{2026}") {
                        self.actions.push(Action::ExportPlaylist(pl.id.clone()));
                    }
                    if ui.add(egui::Button::new(RichText::new("\u{1F5D1}  Delete").color(DANGER)).frame(false)).clicked() {
                        self.actions.push(Action::DeletePlaylist(pl.id.clone()));
                        ui.close_menu();
                    }
                });
            }
        });

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            self.nav_item(ui, "\u{2699}", "Settings", View::Settings, None);
        });
    }

    // ------------------------------------------------------------------
    // main area
    // ------------------------------------------------------------------

    fn ui_main(&mut self, ui: &mut egui::Ui) {
        let full = ui.max_rect();
        // tinted header gradient behind every page
        let tint = match &self.view {
            View::Liked => Color32::from_rgb(88, 56, 196),
            View::Playlist(id) => {
                let first = self.lib.playlist(id).and_then(|p| p.songs.first().cloned());
                song_color(first.as_deref().and_then(|i| self.lib.song(i)), color_for(id))
            }
            View::Artist(a) => {
                let first = self.lib.songs_by_artist(a).first().cloned();
                song_color(first.as_deref().and_then(|i| self.lib.song(i)), color_for(a))
            }
            View::NowPlaying => song_color(self.current_song(), self.accent),
            View::Settings | View::Downloads | View::Stats => Color32::from_rgb(40, 40, 54),
            _ => song_color(self.current_song(), self.accent).gamma_multiply(0.8),
        };
        let tint_anim = animate_color(ui.ctx(), Id::new("tint"), tint);
        let grad_h = if self.view == View::NowPlaying { full.height() } else { 340.0 };
        vgradient(
            ui.painter(),
            Rect::from_min_size(full.min, vec2(full.width(), grad_h)),
            with_alpha(tint_anim, if self.view == View::NowPlaying { 0.55 } else { 0.42 }),
            with_alpha(BG, 0.0),
        );

        // top bar
        let top = Rect::from_min_size(full.min, vec2(full.width(), 60.0));
        ui.scope_builder(UiBuilder::new().max_rect(top.shrink2(vec2(20.0, 12.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
            self.ui_topbar(ui);
        });

        let content = Rect::from_min_max(pos2(full.left(), top.bottom()), full.max);
        ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            let view = self.view.clone();
            if view == View::NowPlaying {
                self.ui_now_playing(ui);
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(format!("{view:?}"))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    Frame::new().inner_margin(Margin { left: 26, right: 22, top: 0, bottom: 30 }).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match view {
                            View::Home => self.ui_home(ui),
                            View::Search => self.ui_search(ui),
                            View::Library => self.ui_library(ui),
                            View::Liked => self.ui_liked(ui),
                            View::Playlist(id) => self.ui_playlist(ui, &id),
                            View::Artist(a) => self.ui_artist(ui, &a),
                            View::History => self.ui_history(ui),
                            View::Stats => self.ui_stats(ui),
                            View::Downloads => self.ui_downloads(ui),
                            View::Settings => self.ui_settings(ui),
                            View::NowPlaying => {}
                        }
                    });
                });
        });
    }

    fn ui_topbar(&mut self, ui: &mut egui::Ui) {
        for (glyph, enabled, back) in [("\u{2039}", self.can_back(), true), ("\u{203A}", self.can_forward(), false)] {
            let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
            ui.painter().circle_filled(r.center(), 16.0, Color32::from_black_alpha(if resp.hovered() && enabled { 200 } else { 140 }));
            ui.painter().text(r.center() - vec2(0.0, 2.0), Align2::CENTER_CENTER, glyph, font_bold(24.0), if enabled { TEXT } else { TEXT_FAINT });
            if resp.clicked() && enabled {
                if back {
                    self.go_back();
                } else {
                    self.go_forward();
                }
            }
        }
        ui.add_space(10.0);

        // search box
        let w = (ui.available_width() - 200.0).clamp(220.0, 440.0);
        let frame = Frame::new()
            .fill(Color32::from_rgb(34, 34, 43))
            .corner_radius(CornerRadius::same(20))
            .inner_margin(Margin::symmetric(14, 6));
        let resp = frame
            .show(ui, |ui| {
                ui.set_width(w);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("\u{1F50D}").color(TEXT_DIM));
                    let te = egui::TextEdit::singleline(&mut self.search.query)
                        .hint_text("What do you want to play? Paste a YouTube link too")
                        .frame(false)
                        .desired_width(ui.available_width() - 24.0)
                        .font(font(14.5));
                    let r = ui.add(te);
                    if self.focus_search {
                        r.request_focus();
                        self.focus_search = false;
                        if self.view != View::Search {
                            self.navigate(View::Search);
                        }
                    }
                    if r.gained_focus() && self.view != View::Search {
                        self.navigate(View::Search);
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let q = self.search.query.clone();
                        self.run_search(q);
                    }
                    if !self.search.query.is_empty() && ui.add(egui::Button::new(RichText::new("\u{2715}").color(TEXT_DIM)).frame(false)).clicked() {
                        self.search.query.clear();
                    }
                });
            })
            .response;
        let _ = resp;

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if glyph_btn(ui, "\u{2318}", 32.0, false, self.accent, "Command palette (Ctrl+K)").clicked() {
                self.palette = Some(Palette { query: String::new(), selected: 0, just_opened: true });
            }
            if self.ytdlp.is_none() {
                let r = ui.add(egui::Button::new(RichText::new("\u{26A0} yt-dlp missing").color(Color32::from_rgb(250, 190, 80))).frame(false));
                if r.on_hover_text("Search and downloads need yt-dlp. Click for details.").clicked() {
                    self.navigate(View::Settings);
                }
            }
        });
    }

    // ------------------------------------------------------------------
    // player bar
    // ------------------------------------------------------------------

    fn ui_player_bar(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let third = rect.width() / 3.0;
        let left = Rect::from_min_max(rect.min, pos2(rect.left() + third.min(360.0), rect.bottom()));
        let right_w = third.min(330.0);
        let right = Rect::from_min_max(pos2(rect.right() - right_w, rect.top()), rect.max);
        let center = Rect::from_min_max(pos2(left.right() + 10.0, rect.top()), pos2(right.left() - 10.0, rect.bottom()));
        let song = self.current_song().cloned();

        // left: song info
        ui.scope_builder(UiBuilder::new().max_rect(left).layout(Layout::left_to_right(Align::Center)), |ui| {
            if let Some(s) = &song {
                let np_open = self.view == View::NowPlaying;
                let r = art(ui, Some(s), 58.0, 6.0).on_hover_text(if np_open { "Close Now Playing" } else { "Open Now Playing" });
                if r.clicked() {
                    self.toggle_now_playing();
                }
                ui.add_space(4.0);
                let text_w = (ui.available_width() - 44.0).max(60.0);
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    ui.set_width(text_w);
                    let t = ui.add(egui::Label::new(RichText::new(&s.title).font(font_bold(14.5)).color(TEXT)).truncate().sense(Sense::click()));
                    if t.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.toggle_now_playing();
                    }
                    let a = ui.add(egui::Label::new(RichText::new(&s.artist).font(font(12.5)).color(TEXT_DIM)).truncate().sense(Sense::click()));
                    if a.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.navigate(View::Artist(s.artist.clone()));
                    }
                });
                if heart(ui, self.lib.is_liked(&s.id), 28.0, true).clicked() {
                    self.actions.push(Action::ToggleLike(s.id.clone()));
                }
            } else {
                ui.label(RichText::new("Nothing playing").color(TEXT_FAINT));
            }
        });

        // centre: transport + seek
        ui.scope_builder(UiBuilder::new().max_rect(center).layout(Layout::top_down(Align::Center)), |ui| {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let total = 32.0 * 4.0 + 40.0 + 14.0 * 4.0;
                ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                ui.spacing_mut().item_spacing.x = 14.0;
                if tool_btn(ui, Icon::Shuffle, 32.0, self.p.shuffle, self.accent, "Shuffle (S)").clicked() {
                    self.toggle_shuffle();
                }
                if icon_btn(ui, Icon::Prev, 32.0, TEXT_DIM, "Previous (Ctrl+\u{2190})").clicked() {
                    self.prev();
                }
                if play_button(ui, 40.0, self.p.playing, TEXT).on_hover_text("Play/Pause (Space)").clicked() {
                    self.toggle_play();
                }
                if icon_btn(ui, Icon::Next, 32.0, TEXT_DIM, "Next (Ctrl+\u{2192})").clicked() {
                    self.next(true, 0.0);
                }
                let (icon, tip) = match self.p.repeat {
                    Repeat::Off => (Icon::Repeat, "Repeat: off (R)"),
                    Repeat::All => (Icon::Repeat, "Repeat: all (R)"),
                    Repeat::One => (Icon::RepeatOne, "Repeat: one (R)"),
                };
                if tool_btn(ui, icon, 32.0, self.p.repeat != Repeat::Off, self.accent, tip).clicked() {
                    self.cycle_repeat();
                }
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let w = ui.available_width().min(620.0);
                ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                let shown = self.p.seek_preview.unwrap_or(self.p.position);
                ui.add_sized(vec2(42.0, 18.0), egui::Label::new(RichText::new(fmt_time(shown)).font(font(11.5)).color(TEXT_DIM)));
                let out = track_slider(ui, w - 100.0, self.p.position, self.p.duration, self.accent, true);
                self.p.seek_preview = out.preview;
                if let Some(c) = out.commit {
                    self.seek(c);
                }
                let remaining = ui.input(|i| i.modifiers.alt);
                let dur_text = if remaining { format!("-{}", fmt_time(self.p.duration - shown)) } else { fmt_time(self.p.duration) };
                ui.add_sized(vec2(42.0, 18.0), egui::Label::new(RichText::new(dur_text).font(font(11.5)).color(TEXT_DIM)));
            });
        });

        // right: extras + volume
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let vol_resp = track_slider(ui, 96.0, self.effective_volume() as f64, 1.0, self.accent, false);
            if let Some(v) = vol_resp.preview.or(vol_resp.commit) {
                self.set_volume(v as f32);
            }
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if vol_resp.response.hovered() && scroll != 0.0 {
                self.set_volume(self.p.volume + scroll.signum() * 0.04);
            }
            let level = if self.p.muted || self.p.volume == 0.0 {
                0
            } else if self.p.volume < 0.35 {
                1
            } else if self.p.volume < 0.7 {
                2
            } else {
                3
            };
            if tool_btn(ui, Icon::Volume(level), 32.0, false, self.accent, &format!("Volume {}% (M to mute)", (self.p.volume * 100.0).round())).clicked() {
                self.toggle_mute();
            }
            if tool_btn(ui, Icon::MiniPlayer, 32.0, false, self.accent, "Mini player (Ctrl+M)").clicked() {
                self.toggle_mini();
            }
            let sleep_active = self.sleep.is_some();
            let sleep_tip = match &self.sleep {
                Some(SleepTimer::At(t)) => format!("Sleep timer: {} left", fmt_time(t.saturating_duration_since(std::time::Instant::now()).as_secs_f64())),
                Some(SleepTimer::EndOfSong) => "Sleep timer: end of this song".into(),
                None => "Sleep timer".into(),
            };
            if tool_btn(ui, Icon::Moon, 32.0, sleep_active, self.accent, &sleep_tip).clicked() {
                self.modal = Modal::SleepTimer;
            }
            if tool_btn(ui, Icon::Queue, 32.0, self.show_queue, self.accent, "Queue (Q)").clicked() {
                self.show_queue = !self.show_queue;
            }
            let np = self.view == View::NowPlaying;
            if tool_btn(ui, Icon::Lyrics, 32.0, np, self.accent, "Lyrics and Now Playing (N)").clicked() {
                self.toggle_now_playing();
            }
        });
    }

    // ------------------------------------------------------------------
    // queue panel
    // ------------------------------------------------------------------

    fn ui_queue(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Queue").font(font_bold(18.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if glyph_btn(ui, "\u{2715}", 28.0, false, self.accent, "Close").clicked() {
                    self.show_queue = false;
                }
                if !self.upcoming().is_empty() && ui.add(egui::Button::new(RichText::new("Clear").color(TEXT_DIM)).frame(false)).clicked() {
                    self.actions.push(Action::ClearQueue);
                }
            });
        });
        ui.add_space(6.0);
        let time = ui.input(|i| i.time);
        let up_next: Vec<String> = self.p.up_next.iter().cloned().collect();
        let rest: Vec<String> = self.p.queue.iter().skip(self.p.pos + 1).take(300).cloned().collect();
        let current = self.p.current.clone();
        let lib = &self.lib;
        let actions = &mut self.actions;
        let rc = RowCtx { lib, accent: self.accent, current: current.as_deref(), playing: self.p.playing, compact: true, time };

        let resp = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if let Some(s) = current.as_deref().and_then(|c| lib.song(c)) {
                ui.label(RichText::new("Now playing").font(font_bold(13.0)).color(TEXT_DIM));
                song_row(ui, &rc, s, 0, &[], "", &RowKind::Queue { up_next: false }, &mut Vec::new());
                ui.add_space(8.0);
            }
            if !up_next.is_empty() {
                ui.label(RichText::new("Next in queue").font(font_bold(13.0)).color(TEXT_DIM));
                for (i, id) in up_next.iter().enumerate() {
                    if let Some(s) = lib.song(id) {
                        song_row(ui, &rc, s, i, &up_next, "Queue", &RowKind::Queue { up_next: true }, actions);
                    }
                }
                ui.add_space(8.0);
            }
            if !rest.is_empty() {
                let ctx_name = if self.p.context.is_empty() { "your queue".to_string() } else { self.p.context.clone() };
                ui.label(RichText::new(format!("Next from: {ctx_name}")).font(font_bold(13.0)).color(TEXT_DIM));
                for (i, id) in rest.iter().enumerate() {
                    if let Some(s) = lib.song(id) {
                        song_row(ui, &rc, s, i, &rest, "", &RowKind::Queue { up_next: false }, actions);
                    }
                }
            }
            if up_next.is_empty() && rest.is_empty() {
                empty_state(ui, "\u{2630}", "Queue is empty", "Right click a song and pick \"Add to queue\".");
            }
            ui.allocate_space(vec2(ui.available_width(), 40.0));
        });
        let r = ui.interact(resp.inner_rect, Id::new("queue-drop"), Sense::hover());
        if let Some(p) = r.dnd_release_payload::<SongDrag>() {
            self.actions.push(Action::AddToQueue(vec![p.id.clone()]));
        }
    }

    // ------------------------------------------------------------------
    // mini player
    // ------------------------------------------------------------------

    fn ui_mini(&mut self, ctx: &egui::Context) {
        let song = self.current_song().cloned();
        let tint = song_color(song.as_ref(), self.accent);
        egui::CentralPanel::default().frame(Frame::new().fill(BG)).show(ctx, |ui| {
            let full = ui.max_rect();
            hgradient(ui.painter(), full, with_alpha(tint, 0.7), with_alpha(BG, 0.4));
            // visualizer glow in the background
            if self.lib.settings.show_visualizer {
                let n = self.spectrum.bars.len();
                let bw = full.width() / n as f32;
                for (i, b) in self.spectrum.bars.iter().enumerate() {
                    let h = b * full.height() * 0.8;
                    let r = Rect::from_min_max(pos2(full.left() + i as f32 * bw, full.bottom() - h), pos2(full.left() + (i + 1) as f32 * bw - 1.0, full.bottom()));
                    ui.painter().rect_filled(r, 1.0, with_alpha(Color32::WHITE, 0.07));
                }
            }
            let inner = full.shrink(12.0);
            ui.scope_builder(UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)), |ui| {
                let s = (inner.height() - 6.0).min(100.0);
                art(ui, song.as_ref(), s, 8.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 34.0;
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            let title = song.as_ref().map(|s| s.title.clone()).unwrap_or_else(|| "Nothing playing".into());
                            let artist = song.as_ref().map(|s| s.artist.clone()).unwrap_or_default();
                            ui.add(egui::Label::new(RichText::new(title).font(font_bold(15.0))).truncate());
                            ui.add(egui::Label::new(RichText::new(artist).color(TEXT_DIM).small()).truncate());
                        });
                        if glyph_btn(ui, "\u{2922}", 28.0, false, self.accent, "Back to full window (Esc)").clicked() {
                            self.toggle_mini();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if icon_btn(ui, Icon::Prev, 28.0, TEXT_DIM, "").clicked() {
                            self.prev();
                        }
                        if play_button(ui, 34.0, self.p.playing, TEXT).clicked() {
                            self.toggle_play();
                        }
                        if icon_btn(ui, Icon::Next, 28.0, TEXT_DIM, "").clicked() {
                            self.next(true, 0.0);
                        }
                        if let Some(s) = &song {
                            if heart(ui, self.lib.is_liked(&s.id), 26.0, false).clicked() {
                                self.actions.push(Action::ToggleLike(s.id.clone()));
                            }
                        }
                    });
                    let w = ui.available_width();
                    let out = track_slider(ui, w, self.p.position, self.p.duration, self.accent, true);
                    if let Some(c) = out.commit {
                        self.seek(c);
                    }
                });
            });
        });
    }

    // ------------------------------------------------------------------
    // overlays
    // ------------------------------------------------------------------

    fn ui_toasts(&mut self, ctx: &egui::Context) {
        if self.toasts.is_empty() {
            return;
        }
        let bottom = if self.mini.is_some() { 10.0 } else { 108.0 };
        egui::Area::new(Id::new("toasts"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-18.0, -bottom))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .show(ctx, |ui| {
                ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
                    for t in self.toasts.iter().rev() {
                        let age = t.born.elapsed().as_secs_f32();
                        let alpha = (age / 0.18).min(1.0) * ((4.2 - age) / 0.4).clamp(0.0, 1.0);
                        ui.scope(|ui| {
                            ui.multiply_opacity(alpha);
                            let stripe = match t.kind {
                                ToastKind::Info => self.accent,
                                ToastKind::Success => SUCCESS,
                                ToastKind::Error => DANGER,
                            };
                            Frame::new()
                                .fill(Color32::from_rgb(34, 34, 44))
                                .corner_radius(10)
                                .shadow(egui::Shadow { offset: [0, 4], blur: 18, spread: 0, color: Color32::from_black_alpha(120) })
                                .inner_margin(Margin { left: 16, right: 16, top: 10, bottom: 10 })
                                .show(ui, |ui| {
                                    ui.set_max_width(380.0);
                                    ui.horizontal(|ui| {
                                        let (r, _) = ui.allocate_exact_size(vec2(4.0, 18.0), Sense::hover());
                                        ui.painter().rect_filled(r, 2.0, stripe);
                                        ui.add(egui::Label::new(RichText::new(&t.text).color(TEXT)).wrap());
                                    });
                                });
                        });
                        ui.add_space(6.0);
                    }
                });
            });
    }

    fn ui_drag_preview(&mut self, ctx: &egui::Context) {
        let Some(p) = egui::DragAndDrop::payload::<SongDrag>(ctx) else { return };
        let Some(pos) = ctx.pointer_hover_pos() else { return };
        let title = self.lib.song(&p.id).map(|s| s.title.clone()).unwrap_or_default();
        egui::Area::new(Id::new("drag-preview"))
            .fixed_pos(pos + vec2(14.0, 10.0))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .show(ctx, |ui| {
                Frame::new().fill(self.accent).corner_radius(8).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                    ui.label(RichText::new(format!("\u{266A}  {title}")).color(on_accent(self.accent)).strong());
                });
            });
    }

    fn ui_modal(&mut self, ctx: &egui::Context) {
        if matches!(self.modal, Modal::None) {
            return;
        }
        let accent = self.accent;
        let mut close = false;
        let mut modal = std::mem::replace(&mut self.modal, Modal::None);
        let resp = egui::Modal::new(Id::new("modal")).backdrop_color(Color32::from_black_alpha(170)).show(ctx, |ui| {
            ui.set_width(420.0);
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            match &mut modal {
                Modal::None => {}
                Modal::NewPlaylist { name, add } => {
                    ui.label(RichText::new("New playlist").font(font_bold(20.0)));
                    ui.add_space(8.0);
                    let r = ui.add(egui::TextEdit::singleline(name).hint_text("My Playlist").desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
                    r.request_focus();
                    if !add.is_empty() {
                        ui.label(RichText::new(format!("{} song(s) will be added", add.len())).color(TEXT_DIM).small());
                    }
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if accent_button(ui, "Create", accent).clicked() || enter {
                            let id = self.lib.create_playlist(name);
                            if !add.is_empty() {
                                self.lib.add_to_playlist(&id, add);
                            }
                            self.mark_dirty();
                            self.navigate(View::Playlist(id));
                            close = true;
                        }
                        if ghost_button(ui, "Cancel").clicked() {
                            close = true;
                        }
                    });
                }
                Modal::RenamePlaylist { id, name, description } => {
                    ui.label(RichText::new("Edit playlist").font(font_bold(20.0)));
                    ui.add_space(8.0);
                    ui.add(egui::TextEdit::singleline(name).hint_text("Name").desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
                    ui.add_space(6.0);
                    ui.add(egui::TextEdit::multiline(description).hint_text("Add an optional description").desired_rows(3).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if accent_button(ui, "Save", accent).clicked() {
                            if let Some(p) = self.lib.playlist_mut(id) {
                                if !name.trim().is_empty() {
                                    p.name = name.trim().to_string();
                                }
                                p.description = description.trim().to_string();
                            }
                            self.mark_dirty();
                            close = true;
                        }
                        if ghost_button(ui, "Cancel").clicked() {
                            close = true;
                        }
                    });
                }
                Modal::EditSong { id, title, artist, album } => {
                    ui.label(RichText::new("Edit details").font(font_bold(20.0)));
                    ui.add_space(8.0);
                    let song = self.lib.song(id).cloned();
                    ui.horizontal(|ui| {
                        art(ui, song.as_ref(), 96.0, 8.0);
                        ui.vertical(|ui| {
                            for (label, val) in [("Title", &mut *title), ("Artist", &mut *artist), ("Album", &mut *album)] {
                                ui.label(RichText::new(label).small().color(TEXT_DIM));
                                ui.add(egui::TextEdit::singleline(val).desired_width(f32::INFINITY).margin(vec2(8.0, 5.0)));
                            }
                        });
                    });
                    if let Some(src) = song.as_ref().and_then(|s| s.source_title.clone()) {
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("Original: {src}")).small().color(TEXT_FAINT));
                    }
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if accent_button(ui, "Save", accent).clicked() {
                            if let Some(s) = self.lib.songs.get_mut(id.as_str()) {
                                let changed = s.title != *title || s.artist != *artist;
                                s.title = title.trim().to_string();
                                s.artist = artist.trim().to_string();
                                s.album = album.trim().to_string();
                                if changed {
                                    self.lyrics.remove(id.as_str());
                                    let s = s.clone();
                                    self.ensure_lyrics(&s, true);
                                }
                            }
                            self.mark_dirty();
                            close = true;
                        }
                        if ghost_button(ui, "Cancel").clicked() {
                            close = true;
                        }
                    });
                }
                Modal::DeleteSongs { ids, delete_files } => {
                    let title = if ids.len() == 1 {
                        self.lib.song(&ids[0]).map(|s| format!("Delete \"{}\"?", s.title)).unwrap_or_default()
                    } else {
                        format!("Delete {} songs?", ids.len())
                    };
                    ui.label(RichText::new(title).font(font_bold(20.0)));
                    ui.add_space(6.0);
                    ui.label(RichText::new("This removes it from your library and every playlist.").color(TEXT_DIM));
                    ui.add_space(6.0);
                    ui.checkbox(delete_files, "Also delete the downloaded audio file");
                    ui.label(RichText::new("Files you imported yourself are never deleted from disk.").small().color(TEXT_FAINT));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if pill(ui, "Delete", DANGER, Color32::WHITE).clicked() {
                            let (ids, df) = (ids.clone(), *delete_files);
                            self.delete_songs(&ids, df);
                            close = true;
                        }
                        if ghost_button(ui, "Cancel").clicked() {
                            close = true;
                        }
                    });
                }
                Modal::DeletePlaylist { id } => {
                    let name = self.lib.playlist(id).map(|p| p.name.clone()).unwrap_or_default();
                    ui.label(RichText::new(format!("Delete \"{name}\"?")).font(font_bold(20.0)));
                    ui.add_space(6.0);
                    ui.label(RichText::new("The songs stay in your library.").color(TEXT_DIM));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if pill(ui, "Delete", DANGER, Color32::WHITE).clicked() {
                            self.lib.playlists.retain(|p| &p.id != id);
                            if self.view == View::Playlist(id.clone()) {
                                self.navigate(View::Library);
                            }
                            self.mark_dirty();
                            self.toast(format!("Deleted {name}"), ToastKind::Success);
                            close = true;
                        }
                        if ghost_button(ui, "Cancel").clicked() {
                            close = true;
                        }
                    });
                }
                Modal::EditLyrics { id, text } => {
                    ui.set_width(520.0);
                    ui.label(RichText::new("Edit lyrics").font(font_bold(20.0)));
                    ui.label(RichText::new("Paste plain lyrics, or LRC with [mm:ss.xx] timestamps for synced lyrics.").small().color(TEXT_DIM));
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(text).desired_rows(14).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
                    });
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if accent_button(ui, "Save", accent).clicked() {
                            let synced = crate::lyrics::parse_lrc(text);
                            let l = crate::lyrics::Lyrics {
                                plain: if synced.is_empty() { Some(text.clone()) } else { None },
                                synced,
                                instrumental: false,
                            };
                            crate::lyrics::save_custom(id, &l);
                            self.lyrics.insert(id.clone(), crate::lyrics::LyricsState::Found(l));
                            close = true;
                        }
                        if ghost_button(ui, "Search again online").clicked() {
                            self.actions.push(Action::RefetchLyrics(id.clone()));
                            close = true;
                        }
                        if ghost_button(ui, "Cancel").clicked() {
                            close = true;
                        }
                    });
                }
                Modal::SleepTimer => {
                    ui.label(RichText::new("Sleep timer").font(font_bold(20.0)));
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        for mins in [5u64, 10, 15, 30, 45, 60, 90] {
                            if chip(ui, &format!("{mins} min"), false, accent).clicked() {
                                self.sleep = Some(SleepTimer::At(std::time::Instant::now() + std::time::Duration::from_secs(mins * 60)));
                                self.toast(format!("Sleep timer set for {mins} minutes"), ToastKind::Success);
                                close = true;
                            }
                        }
                        if chip(ui, "End of song", false, accent).clicked() {
                            self.sleep = Some(SleepTimer::EndOfSong);
                            self.toast("Playback stops after this song", ToastKind::Success);
                            close = true;
                        }
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if self.sleep.is_some() && pill(ui, "Turn off", DANGER, Color32::WHITE).clicked() {
                            self.sleep = None;
                            close = true;
                        }
                        if ghost_button(ui, "Close").clicked() {
                            close = true;
                        }
                    });
                }
                Modal::Shortcuts => {
                    ui.label(RichText::new("Keyboard shortcuts").font(font_bold(20.0)));
                    ui.add_space(8.0);
                    egui::Grid::new("keys").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                        for (k, d) in SHORTCUTS {
                            ui.label(RichText::new(*k).font(font_bold(13.0)).color(accent));
                            ui.label(RichText::new(*d).color(TEXT_DIM));
                            ui.end_row();
                        }
                    });
                    ui.add_space(10.0);
                    if ghost_button(ui, "Close").clicked() {
                        close = true;
                    }
                }
            }
        });
        if resp.should_close() {
            close = true;
        }
        if !close {
            self.modal = modal;
        }
    }

    fn ui_palette(&mut self, ctx: &egui::Context) {
        let Some(mut pal) = self.palette.take() else { return };
        let accent = self.accent;
        let mut close = false;
        let mut chosen: Option<PaletteItem> = None;

        let items = self.palette_items(&pal.query);
        let (up, down, enter) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter)));
        if down {
            pal.selected = (pal.selected + 1).min(items.len().saturating_sub(1));
        }
        if up {
            pal.selected = pal.selected.saturating_sub(1);
        }
        pal.selected = pal.selected.min(items.len().saturating_sub(1));

        let resp = egui::Modal::new(Id::new("palette")).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(560.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut pal.query)
                    .hint_text("Search songs, playlists, commands\u{2026}")
                    .font(font(17.0))
                    .frame(false)
                    .desired_width(f32::INFINITY),
            );
            if pal.just_opened {
                r.request_focus();
                pal.just_opened = false;
            }
            if r.changed() {
                pal.selected = 0;
            }
            ui.separator();
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                for (i, item) in items.iter().enumerate() {
                    let sel = i == pal.selected;
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                    if sel || resp.hovered() {
                        ui.painter().rect_filled(rect, 8.0, if sel { with_alpha(accent, 0.22) } else { ROW_HOVER });
                    }
                    if resp.hovered() && ui.input(|i| i.pointer.delta().length() > 0.0) {
                        pal.selected = i;
                    }
                    let (glyph, title, sub) = self.palette_label(item);
                    ui.painter().text(rect.left_center() + vec2(18.0, 0.0), Align2::CENTER_CENTER, glyph, font(16.0), if sel { accent } else { TEXT_DIM });
                    ui.painter().text(rect.left_center() + vec2(40.0, -1.0), Align2::LEFT_CENTER, &title, font(14.5), TEXT);
                    ui.painter().text(rect.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, &sub, font(12.0), TEXT_FAINT);
                    if sel {
                        ui.scroll_to_rect(rect, None);
                    }
                    if resp.clicked() {
                        chosen = Some(item.clone());
                    }
                }
                if items.is_empty() {
                    ui.label(RichText::new("No matches").color(TEXT_DIM));
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new("\u{2191}\u{2193} to navigate   Enter to select   Esc to close").small().color(TEXT_FAINT));
        });
        if enter {
            chosen = items.get(pal.selected).cloned();
        }
        if resp.should_close() {
            close = true;
        }
        if let Some(item) = chosen {
            self.run_palette(item);
            close = true;
        }
        if !close {
            self.palette = Some(pal);
        }
    }

    fn palette_items(&self, q: &str) -> Vec<PaletteItem> {
        let mut scored: Vec<(i32, PaletteItem)> = Vec::new();
        let q = q.trim();
        for (cmd, label) in COMMANDS {
            if let Some(s) = util::fuzzy_score(q, label) {
                scored.push((s + 5, PaletteItem::Command(*cmd)));
            }
        }
        for (v, label) in [
            (View::Home, "Home"),
            (View::Search, "Search"),
            (View::Library, "Your Library"),
            (View::Liked, "Liked Songs"),
            (View::History, "History"),
            (View::Stats, "Stats"),
            (View::Downloads, "Downloads"),
            (View::Settings, "Settings"),
            (View::NowPlaying, "Now Playing and Lyrics"),
        ] {
            if let Some(s) = util::fuzzy_score(q, label) {
                scored.push((s + 8, PaletteItem::View(v, label)));
            }
        }
        for p in &self.lib.playlists {
            if let Some(s) = util::fuzzy_score(q, &p.name) {
                scored.push((s + 6, PaletteItem::Playlist(p.id.clone())));
            }
        }
        if !q.is_empty() {
            for s in self.lib.songs.values() {
                let hay = format!("{} {}", s.title, s.artist);
                if let Some(sc) = util::fuzzy_score(q, &hay) {
                    scored.push((sc + (s.play_count as i32).min(20), PaletteItem::Song(s.id.clone())));
                }
            }
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        let mut out: Vec<PaletteItem> = scored.into_iter().map(|(_, i)| i).take(40).collect();
        if !q.is_empty() {
            out.insert(0, PaletteItem::YouTube(q.to_string()));
        }
        out
    }

    fn palette_label(&self, item: &PaletteItem) -> (&'static str, String, String) {
        match item {
            PaletteItem::Song(id) => {
                let s = self.lib.song(id);
                ("\u{266A}", s.map(|s| s.title.clone()).unwrap_or_default(), s.map(|s| s.artist.clone()).unwrap_or_default())
            }
            PaletteItem::Playlist(id) => (
                "\u{2630}",
                self.lib.playlist(id).map(|p| p.name.clone()).unwrap_or_default(),
                "Playlist".into(),
            ),
            PaletteItem::View(_, label) => ("\u{2192}", label.to_string(), "Go to".into()),
            PaletteItem::Command(c) => (
                "\u{2318}",
                COMMANDS.iter().find(|(x, _)| x == c).map(|(_, l)| l.to_string()).unwrap_or_default(),
                "Command".into(),
            ),
            PaletteItem::YouTube(q) => ("\u{1F50D}", format!("Search YouTube for \"{q}\""), "Enter".into()),
        }
    }

    fn run_palette(&mut self, item: PaletteItem) {
        match item {
            PaletteItem::Song(id) => self.play_song_now(&id),
            PaletteItem::Playlist(id) => self.navigate(View::Playlist(id)),
            PaletteItem::View(v, _) => self.navigate(v),
            PaletteItem::YouTube(q) => {
                self.search.query = q.clone();
                self.run_search(q);
            }
            PaletteItem::Command(c) => match c {
                Cmd::PlayPause => self.toggle_play(),
                Cmd::Next => self.next(true, 0.0),
                Cmd::Prev => self.prev(),
                Cmd::Shuffle => self.toggle_shuffle(),
                Cmd::Repeat => self.cycle_repeat(),
                Cmd::Queue => self.show_queue = !self.show_queue,
                Cmd::Mini => self.toggle_mini(),
                Cmd::Sleep => self.modal = Modal::SleepTimer,
                Cmd::Import => self.actions.push(Action::ImportFiles),
                Cmd::NewPlaylist => self.modal = Modal::NewPlaylist { name: String::new(), add: Vec::new() },
                Cmd::UpdateYtdlp => self.start_ytdlp_update(),
                Cmd::Shortcuts => self.modal = Modal::Shortcuts,
                Cmd::ShuffleAll => {
                    let ids: Vec<String> = self.lib.songs.keys().cloned().collect();
                    self.play_shuffled(ids, "Your Library");
                }
                Cmd::PlayLiked => {
                    let ids = self.lib.liked.clone();
                    self.play_list(ids, 0, "Liked Songs");
                }
                Cmd::Like => {
                    if let Some(id) = self.p.current.clone() {
                        self.actions.push(Action::ToggleLike(id));
                    }
                }
                Cmd::OpenData => {
                    let _ = open::that(&crate::paths::paths().root);
                }
            },
        }
    }
}

#[derive(Clone)]
enum PaletteItem {
    Song(String),
    Playlist(String),
    View(View, &'static str),
    Command(Cmd),
    YouTube(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Cmd {
    PlayPause,
    Next,
    Prev,
    Shuffle,
    Repeat,
    Queue,
    Mini,
    Sleep,
    Import,
    NewPlaylist,
    UpdateYtdlp,
    Shortcuts,
    ShuffleAll,
    PlayLiked,
    Like,
    OpenData,
}

const COMMANDS: &[(Cmd, &str)] = &[
    (Cmd::PlayPause, "Play / Pause"),
    (Cmd::Next, "Next song"),
    (Cmd::Prev, "Previous song"),
    (Cmd::Shuffle, "Toggle shuffle"),
    (Cmd::Repeat, "Cycle repeat mode"),
    (Cmd::Like, "Like current song"),
    (Cmd::Queue, "Show queue"),
    (Cmd::Mini, "Mini player"),
    (Cmd::Sleep, "Sleep timer"),
    (Cmd::ShuffleAll, "Shuffle entire library"),
    (Cmd::PlayLiked, "Play Liked Songs"),
    (Cmd::Import, "Import audio files"),
    (Cmd::NewPlaylist, "New playlist"),
    (Cmd::UpdateYtdlp, "Update yt-dlp"),
    (Cmd::OpenData, "Open data folder"),
    (Cmd::Shortcuts, "Keyboard shortcuts"),
];

pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Space", "Play / pause"),
    ("Ctrl + \u{2192} / \u{2190}", "Next / previous song"),
    ("\u{2192} / \u{2190}", "Seek 5 seconds (Shift: 30)"),
    ("\u{2191} / \u{2193}", "Volume up / down"),
    ("M", "Mute"),
    ("S", "Shuffle"),
    ("R", "Repeat mode"),
    ("L", "Like current song"),
    ("Q", "Toggle queue"),
    ("N", "Now Playing and lyrics"),
    ("Ctrl + K", "Command palette"),
    ("Ctrl + F", "Search"),
    ("Ctrl + M", "Mini player"),
    ("Alt + \u{2190}, Mouse back", "Go back"),
    ("Esc", "Back / leave mini player"),
    ("?", "This list"),
];

fn drop_highlight(ui: &egui::Ui, resp: &egui::Response, accent: Color32) {
    if resp.dnd_hover_payload::<SongDrag>().is_some() {
        ui.painter().rect_stroke(resp.rect, 8.0, Stroke::new(2.0_f32, accent), StrokeKind::Inside);
    }
}

/// Smoothly animates between colours (for the page tint).
pub fn animate_color(ctx: &egui::Context, id: Id, target: Color32) -> Color32 {
    let r = ctx.animate_value_with_time(id.with("r"), target.r() as f32, 0.6);
    let g = ctx.animate_value_with_time(id.with("g"), target.g() as f32, 0.6);
    let b = ctx.animate_value_with_time(id.with("b"), target.b() as f32, 0.6);
    Color32::from_rgb(r as u8, g as u8, b as u8)
}

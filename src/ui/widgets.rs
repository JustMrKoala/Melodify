//! Custom painted widgets: artwork, icons, sliders, song rows and menus.

use super::theme::{self, *};
use crate::app::{Action, SongDrag, View};
use crate::library::{Library, Song};
use crate::util::fmt_time;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind,
    Ui,
};

// ---------------------------------------------------------------------------
// painting helpers
// ---------------------------------------------------------------------------

pub fn vgradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub fn hgradient(painter: &egui::Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// The Melodify logo (gradient tile with the equalizer M).
pub fn brand_logo(ui: &mut Ui, size: f32) -> Response {
    ui.add(
        egui::Image::from_bytes("bytes://melodify-logo.png", include_bytes!("../../assets/logo_128.png").as_slice())
            .fit_to_exact_size(vec2(size, size)),
    )
}

pub fn song_color(song: Option<&Song>, fallback: Color32) -> Color32 {
    match song {
        Some(s) => match s.color {
            Some([r, g, b]) => Color32::from_rgb(r, g, b),
            None => theme::color_for(&s.artist),
        },
        None => fallback,
    }
}

/// Paints the song artwork into `rect`, with a pretty placeholder fallback.
pub fn paint_art(ui: &Ui, rect: Rect, song: Option<&Song>, radius: f32) {
    let r = CornerRadius::from(radius);
    let base = song.map(|s| theme::color_for(&format!("{}{}", s.artist, s.title))).unwrap_or(CARD_HOVER);
    let painter = ui.painter();
    painter.rect_filled(rect, r, base.gamma_multiply(0.55));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "\u{266B}",
        font(rect.height() * 0.42),
        with_alpha(TEXT, 0.55),
    );
    let Some(s) = song else { return };
    if let Some(a) = s.artwork.as_ref() {
        egui::Image::new(art_uri(ui, a, rect.width()))
            .corner_radius(r)
            .show_loading_spinner(false)
            .paint_at(ui, rect);
    } else if let Some(u) = &s.thumbnail_url {
        let uv = if u.contains("ytimg") { Rect::from_min_max(pos2(0.21875, 0.0), pos2(0.78125, 1.0)) } else { Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)) };
        egui::Image::new(u.as_str())
            .uv(uv)
            .corner_radius(r)
            .show_loading_spinner(false)
            .paint_at(ui, rect);
    }
}

/// Picks the small cover for anything that is drawn small on screen.
/// No disk access here: this runs for every visible cover every frame.
pub fn art_uri(ui: &Ui, full: &std::path::Path, width: f32) -> String {
    let px = width * ui.ctx().pixels_per_point();
    if px <= crate::artwork::SMALL_SIDE as f32 * 1.1 {
        format!("file://{}", crate::artwork::small_path(full).display())
    } else {
        format!("file://{}", full.display())
    }
}

pub fn art(ui: &mut Ui, song: Option<&Song>, size: f32, radius: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        paint_art(ui, rect, song, radius);
    }
    resp
}

/// 2x2 mosaic cover for playlists.
pub fn paint_mosaic(ui: &Ui, rect: Rect, lib: &Library, ids: &[String], radius: f32, fallback: Color32) {
    let songs: Vec<&Song> = ids.iter().filter_map(|i| lib.song(i)).take(4).collect();
    if songs.len() < 4 {
        if let Some(s) = songs.first() {
            paint_art(ui, rect, Some(s), radius);
        } else {
            let p = ui.painter();
            let r = CornerRadius::from(radius);
            p.rect_filled(rect, r, fallback);
            vgradient(p, rect.shrink(radius * 0.3), with_alpha(Color32::WHITE, 0.08), with_alpha(Color32::BLACK, 0.25));
            p.text(rect.center(), Align2::CENTER_CENTER, "\u{266B}", font(rect.height() * 0.45), with_alpha(TEXT, 0.8));
        }
        return;
    }
    let half = rect.width() / 2.0;
    for (i, s) in songs.iter().enumerate() {
        let x = rect.left() + (i % 2) as f32 * half;
        let y = rect.top() + (i / 2) as f32 * half;
        let r = Rect::from_min_size(pos2(x, y), vec2(half, half));
        let cr = match i {
            0 => CornerRadius { nw: radius as u8, ..Default::default() },
            1 => CornerRadius { ne: radius as u8, ..Default::default() },
            2 => CornerRadius { sw: radius as u8, ..Default::default() },
            _ => CornerRadius { se: radius as u8, ..Default::default() },
        };
        ui.painter().rect_filled(r, cr, CARD_HOVER);
        if let Some(a) = s.artwork.as_ref() {
            egui::Image::new(art_uri(ui, a, r.width())).corner_radius(cr).show_loading_spinner(false).paint_at(ui, r);
        } else {
            paint_art(ui, r, Some(s), 0.0);
        }
    }
}

// ---------------------------------------------------------------------------
// vector icons (crisp at any scale, no font dependency)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Heart,
    HeartOutline,
    Shuffle,
    Repeat,
    RepeatOne,
    Lyrics,
    Queue,
    Moon,
    MiniPlayer,
    /// speaker with 0 to 3 waves; 0 shows the muted cross
    Volume(u8),
}

/// Maps a point on a 24 by 24 icon grid (centre 12, 12) to the screen.
fn grid(c: Pos2, s: f32) -> impl Fn(f32, f32) -> Pos2 {
    move |x, y| pos2(c.x + (x - 12.0) * s / 24.0, c.y + (y - 12.0) * s / 24.0)
}

fn arc(g: &impl Fn(f32, f32) -> Pos2, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
            g(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn cubic(out: &mut Vec<Pos2>, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)) {
    for i in 1..=10 {
        let t = i as f32 / 10.0;
        let u = 1.0 - t;
        let x = u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0;
        let y = u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1;
        out.push(pos2(x, y));
    }
}

/// Heart outline on the 24 grid (rounded lobes, soft point).
fn heart_points() -> Vec<Pos2> {
    let mut v = vec![pos2(12.0, 20.6)];
    cubic(&mut v, (12.0, 20.6), (6.0, 16.2), (2.6, 13.0), (2.6, 8.9));
    cubic(&mut v, (2.6, 8.9), (2.6, 5.9), (4.9, 3.7), (7.7, 3.7));
    cubic(&mut v, (7.7, 3.7), (9.5, 3.7), (11.1, 4.7), (12.0, 6.2));
    cubic(&mut v, (12.0, 6.2), (12.9, 4.7), (14.5, 3.7), (16.3, 3.7));
    cubic(&mut v, (16.3, 3.7), (19.1, 3.7), (21.4, 5.9), (21.4, 8.9));
    cubic(&mut v, (21.4, 8.9), (21.4, 13.0), (18.0, 16.2), (12.0, 20.6));
    v.pop(); // the last point repeats the first
    v
}

pub fn paint_icon(p: &egui::Painter, icon: Icon, c: Pos2, s: f32, color: Color32) {
    let g = grid(c, s);
    // line icons share one stroke weight, like a single icon family
    let stroke = Stroke::new((s / 24.0 * 1.9).max(1.2), color);
    let line = |pts: Vec<Pos2>| p.add(Shape::line(pts, stroke));
    match icon {
        Icon::Play => {
            let h = s * 0.5;
            let pts = vec![pos2(c.x - h * 0.62, c.y - h), pos2(c.x + h * 0.95, c.y), pos2(c.x - h * 0.62, c.y + h)];
            p.add(Shape::convex_polygon(pts.clone(), color, Stroke::NONE));
            // soften the sharp corners a little
            p.add(Shape::closed_line(pts, Stroke::new(s * 0.06, color)));
        }
        Icon::Pause => {
            let w = s * 0.22;
            let h = s * 0.5;
            let gap = s * 0.12;
            let r = (w * 0.35) as u8;
            p.rect_filled(Rect::from_min_max(pos2(c.x - gap - w, c.y - h), pos2(c.x - gap, c.y + h)), r, color);
            p.rect_filled(Rect::from_min_max(pos2(c.x + gap, c.y - h), pos2(c.x + gap + w, c.y + h)), r, color);
        }
        Icon::Next | Icon::Prev => {
            let dir = if icon == Icon::Next { 1.0 } else { -1.0 };
            let h = s * 0.4;
            let pts = vec![
                pos2(c.x - dir * h * 0.8, c.y - h),
                pos2(c.x + dir * h * 0.55, c.y),
                pos2(c.x - dir * h * 0.8, c.y + h),
            ];
            let pts = if dir < 0.0 { vec![pts[0], pts[2], pts[1]] } else { pts };
            p.add(Shape::convex_polygon(pts.clone(), color, Stroke::NONE));
            p.add(Shape::closed_line(pts, Stroke::new(s * 0.06, color)));
            let bx = c.x + dir * h * 0.78;
            p.rect_filled(Rect::from_center_size(pos2(bx, c.y), vec2(s * 0.14, h * 2.0)), s * 0.07, color);
        }
        Icon::Heart | Icon::HeartOutline => {
            let pts: Vec<Pos2> = heart_points().into_iter().map(|q| g(q.x, q.y)).collect();
            if icon == Icon::Heart {
                // concave shape: fan from a point that sees the whole outline
                let mut mesh = Mesh::default();
                mesh.colored_vertex(g(12.0, 11.5), color);
                for pt in &pts {
                    mesh.colored_vertex(*pt, color);
                }
                let n = pts.len() as u32;
                for i in 0..n {
                    mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
                }
                p.add(Shape::mesh(mesh));
                // anti aliased edge
                p.add(Shape::closed_line(pts, Stroke::new(1.0_f32, color)));
            } else {
                p.add(Shape::closed_line(pts, stroke));
            }
        }
        Icon::Shuffle => {
            let mut a = vec![g(3.0, 17.0), g(5.5, 17.0)];
            let mut b = vec![g(3.0, 7.0), g(5.5, 7.0)];
            let mut top: Vec<Pos2> = Vec::new();
            cubic(&mut top, (5.5, 17.0), (10.5, 17.0), (11.5, 7.0), (16.5, 7.0));
            a.extend(top.into_iter().map(|q| g(q.x, q.y)));
            a.push(g(20.5, 7.0));
            let mut bot: Vec<Pos2> = Vec::new();
            cubic(&mut bot, (5.5, 7.0), (10.5, 7.0), (11.5, 17.0), (16.5, 17.0));
            b.extend(bot.into_iter().map(|q| g(q.x, q.y)));
            b.push(g(20.5, 17.0));
            line(a);
            line(b);
            line(vec![g(17.5, 4.0), g(20.5, 7.0), g(17.5, 10.0)]);
            line(vec![g(17.5, 14.0), g(20.5, 17.0), g(17.5, 20.0)]);
        }
        Icon::Repeat | Icon::RepeatOne => {
            // a rounded loop with an arrow on each side
            let mut top = vec![g(4.0, 12.0), g(4.0, 10.5)];
            top.extend(arc(&g, 7.5, 10.5, 3.5, 180.0, 270.0, 8));
            top.push(g(20.0, 7.0));
            line(top);
            line(vec![g(17.0, 4.0), g(20.0, 7.0), g(17.0, 10.0)]);
            let mut bot = vec![g(20.0, 12.0), g(20.0, 13.5)];
            bot.extend(arc(&g, 16.5, 13.5, 3.5, 0.0, 90.0, 8));
            bot.push(g(4.0, 17.0));
            line(bot);
            line(vec![g(7.0, 14.0), g(4.0, 17.0), g(7.0, 20.0)]);
            if icon == Icon::RepeatOne {
                p.text(g(12.0, 12.2), Align2::CENTER_CENTER, "1", FontId::new(s * 0.36, super::theme::bold()), color);
            }
        }
        Icon::Lyrics => {
            // microphone: capsule, cradle and stand
            p.add(Shape::rect_stroke(
                Rect::from_min_max(g(9.0, 2.5), g(15.0, 13.5)),
                CornerRadius::same((s / 24.0 * 3.0) as u8),
                stroke,
                StrokeKind::Middle,
            ));
            let mut cradle = vec![g(18.5, 10.0)];
            cradle.extend(arc(&g, 12.0, 11.0, 6.5, 0.0, 180.0, 16));
            cradle.push(g(5.5, 10.0));
            line(cradle);
            line(vec![g(12.0, 17.5), g(12.0, 21.5)]);
        }
        Icon::Queue => {
            line(vec![g(3.0, 6.0), g(15.0, 6.0)]);
            line(vec![g(3.0, 12.0), g(12.0, 12.0)]);
            line(vec![g(3.0, 18.0), g(11.0, 18.0)]);
            // note
            p.add(Shape::circle_stroke(g(17.5, 17.5), s / 24.0 * 2.6, stroke));
            line(vec![g(20.1, 17.5), g(20.1, 7.0), g(22.0, 7.8)]);
        }
        Icon::Moon => {
            // crescent: a big circle with a smaller one cut out of its corner
            let (x1, y1, r1) = (11.5f32, 12.5f32, 8.5f32);
            let (x2, y2, r2) = (17.5f32, 6.5f32, 6.5f32);
            let d = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
            let (ux, uy) = ((x2 - x1) / d, (y2 - y1) / d);
            let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
            let h = (r1 * r1 - a * a).max(0.0).sqrt();
            let (mx, my) = (x1 + a * ux, y1 + a * uy);
            let pp = (mx - h * uy, my + h * ux);
            let qq = (mx + h * uy, my - h * ux);
            let ang = |cx: f32, cy: f32, q: (f32, f32)| (q.1 - cy).atan2(q.0 - cx).to_degrees();
            let norm = |x: f32| x.rem_euclid(360.0);
            // sweep from a0 to a1 (counter clockwise) unless that passes `avoid`
            let sweep = |a0: f32, a1: f32, avoid: f32| {
                let ccw = norm(a1 - a0);
                if norm(avoid - a0) < ccw { a0 - (360.0 - ccw) } else { a0 + ccw }
            };
            let toward_c2 = uy.atan2(ux).to_degrees();
            let toward_c1 = (-uy).atan2(-ux).to_degrees();
            let o0 = ang(x1, y1, pp);
            let o1 = sweep(o0, ang(x1, y1, qq), toward_c2);
            let mut pts = arc(&g, x1, y1, r1, o0, o1, 48);
            // inner edge: the cut-out circle from Q back to P, facing the big circle
            let i0 = ang(x2, y2, qq);
            let ip = ang(x2, y2, pp);
            let ccw = norm(ip - i0);
            let i1 = if norm(toward_c1 - i0) < ccw { i0 + ccw } else { i0 - (360.0 - ccw) };
            let mut inner = arc(&g, x2, y2, r2, i0, i1, 32);
            inner.pop();
            pts.extend(inner.into_iter().skip(1));
            p.add(Shape::closed_line(pts, stroke));
        }
        Icon::MiniPlayer => {
            p.add(Shape::rect_stroke(
                Rect::from_min_max(g(2.5, 4.5), g(21.5, 19.5)),
                CornerRadius::same((s / 24.0 * 2.5) as u8),
                stroke,
                StrokeKind::Middle,
            ));
            p.rect_filled(Rect::from_min_max(g(12.0, 11.5), g(18.5, 16.5)), CornerRadius::same((s / 24.0 * 1.2) as u8), color);
        }
        Icon::Volume(level) => {
            let speaker = vec![g(3.0, 9.0), g(7.0, 9.0), g(11.5, 4.8), g(11.5, 19.2), g(7.0, 15.0), g(3.0, 15.0)];
            p.add(Shape::closed_line(speaker, stroke));
            if level == 0 {
                line(vec![g(16.0, 9.5), g(21.0, 14.5)]);
                line(vec![g(21.0, 9.5), g(16.0, 14.5)]);
            }
            if level >= 1 {
                line(arc(&g, 12.5, 12.0, 3.8, -50.0, 50.0, 10));
            }
            if level >= 2 {
                line(arc(&g, 12.5, 12.0, 7.0, -52.0, 52.0, 14));
            }
            if level >= 3 {
                line(arc(&g, 12.5, 12.0, 10.2, -54.0, 54.0, 18));
            }
        }
    }
}

/// Round button with a painted icon.
pub fn icon_btn(ui: &mut Ui, icon: Icon, size: f32, color: Color32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
        let c = theme::lerp_color(color, TEXT, t);
        let scale = if resp.is_pointer_button_down_on() { 0.9 } else { 1.0 + t * 0.04 };
        paint_icon(ui.painter(), icon, rect.center(), size * 0.62 * scale, c);
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

/// Line icon button for the player bar: a soft round highlight fades in on
/// hover, and an active toggle shows in the accent colour with a dot.
pub fn tool_btn(ui: &mut Ui, icon: Icon, size: f32, active: bool, accent: Color32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.14);
        let on = ui.ctx().animate_bool_with_time(resp.id.with("on"), active, 0.18);
        let p = ui.painter();
        if t > 0.0 {
            p.circle_filled(rect.center(), size * 0.5, with_alpha(Color32::WHITE, 0.08 * t));
        }
        let idle = theme::lerp_color(TEXT_DIM, TEXT, t);
        let color = theme::lerp_color(idle, accent, on);
        let press = if resp.is_pointer_button_down_on() { 0.9 } else { 1.0 };
        let dy = if active { -1.5 * on } else { 0.0 };
        paint_icon(p, icon, rect.center() + vec2(0.0, dy), size * 0.56 * press, color);
        if on > 0.0 {
            p.circle_filled(pos2(rect.center().x, rect.bottom() - 2.5), 2.0 * on, with_alpha(accent, on));
        }
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

/// Text glyph button (for symbols such as shuffle and repeat).
pub fn glyph_btn(ui: &mut Ui, glyph: &str, size: f32, active: bool, accent: Color32, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        if hovered {
            ui.painter().circle_filled(rect.center(), size * 0.5, with_alpha(Color32::WHITE, 0.07));
        }
        let color = if active {
            accent
        } else if hovered {
            TEXT
        } else {
            TEXT_DIM
        };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, font(size * 0.52), color);
        if active {
            ui.painter().circle_filled(pos2(rect.center().x, rect.bottom() - 1.0), 2.0, accent);
        }
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

/// The big round play button.
pub fn play_button(ui: &mut Ui, size: f32, playing: bool, fill: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool(resp.id.with("h"), resp.hovered());
        let radius = size * 0.5 * (1.0 + t * 0.05) * if resp.is_pointer_button_down_on() { 0.94 } else { 1.0 };
        ui.painter().circle_filled(rect.center(), radius, fill);
        let icon = if playing { Icon::Pause } else { Icon::Play };
        paint_icon(ui.painter(), icon, rect.center() + vec2(if playing { 0.0 } else { size * 0.03 }, 0.0), size * 0.42, on_accent(fill));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn heart(ui: &mut Ui, liked: bool, size: f32, tooltip: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_with_time(resp.id.with("pop"), liked, 0.3);
        let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
        // a quick bounce while the like animates in
        let pop = 1.0 + (t * std::f32::consts::PI).sin() * 0.22 * if liked { 1.0 } else { 0.4 };
        let press = if resp.is_pointer_button_down_on() { 0.88 } else { 1.0 + h * 0.06 };
        let p = ui.painter();
        let c = rect.center();
        if liked && t < 1.0 {
            // ring burst when a song gets liked
            p.circle_stroke(c, size * (0.3 + 0.35 * t), Stroke::new(2.0 * (1.0 - t), with_alpha(LIKED, 1.0 - t)));
        }
        let s = size * 0.66 * pop * press;
        if liked {
            p.circle_filled(c, size * 0.42, with_alpha(LIKED, 0.12 * h));
            paint_icon(p, Icon::Heart, c, s, LIKED);
        } else {
            paint_icon(p, Icon::HeartOutline, c, s, theme::lerp_color(TEXT_DIM, TEXT, h));
        }
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tooltip {
        resp.on_hover_text(if liked { "Remove from Liked Songs" } else { "Save to Liked Songs" })
    } else {
        resp
    }
}

// ---------------------------------------------------------------------------
// sliders
// ---------------------------------------------------------------------------

pub struct SliderOut {
    pub response: Response,
    pub preview: Option<f64>,
    pub commit: Option<f64>,
}

/// Spotify style slider: thin track, accent and thumb on hover.
pub fn track_slider(ui: &mut Ui, width: f32, value: f64, max: f64, accent: Color32, show_time: bool) -> SliderOut {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click_and_drag());
    let max = max.max(0.001);
    let mut preview = None;
    let mut commit = None;
    let pointer_t = resp
        .interact_pointer_pos()
        .or_else(|| resp.hover_pos())
        .map(|p| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64);
    if resp.dragged() || resp.is_pointer_button_down_on() {
        preview = pointer_t.map(|t| t * max);
    }
    if resp.drag_stopped() || resp.clicked() {
        commit = pointer_t.map(|t| t * max);
    }
    if ui.is_rect_visible(rect) {
        let active = resp.hovered() || resp.dragged();
        let h = ui.ctx().animate_bool(resp.id.with("hh"), active);
        let shown = preview.unwrap_or(value);
        let frac = (shown / max).clamp(0.0, 1.0) as f32;
        let th = 4.0 + h * 1.5;
        let track = Rect::from_center_size(rect.center(), vec2(rect.width(), th));
        let p = ui.painter();
        p.rect_filled(track, th / 2.0, Color32::from_rgb(72, 72, 86));
        let fill = Rect::from_min_max(track.min, pos2(track.left() + track.width() * frac, track.max.y));
        p.rect_filled(fill, th / 2.0, theme::lerp_color(TEXT, accent, h));
        if h > 0.01 {
            p.circle_filled(pos2(fill.right(), track.center().y), 6.5 * h, Color32::WHITE);
        }
        if show_time && active {
            if let Some(t) = pointer_t {
                let x = rect.left() + rect.width() * t as f32;
                let label = fmt_time(t * max);
                let galley = p.layout_no_wrap(label, font(11.5), TEXT);
                let bg = Rect::from_center_size(pos2(x, rect.top() - 14.0), galley.size() + vec2(10.0, 4.0));
                p.rect_filled(bg, 5.0, Color32::from_rgb(40, 40, 52));
                p.galley(bg.min + vec2(5.0, 2.0), galley, TEXT);
            }
        }
    }
    SliderOut { response: resp.on_hover_cursor(egui::CursorIcon::PointingHand), preview, commit }
}

// ---------------------------------------------------------------------------
// buttons and chips
// ---------------------------------------------------------------------------

pub fn pill(ui: &mut Ui, text: &str, fill: Color32, fg: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), font_bold(14.0), fg);
    let size = galley.size() + vec2(32.0, 16.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool(resp.id.with("h"), resp.hovered());
        let rect = rect.expand(t * 1.0);
        let fill = if fill == Color32::TRANSPARENT { fill } else { theme::lerp_color(fill, Color32::WHITE, t * 0.12) };
        ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
        if fill == Color32::TRANSPARENT {
            ui.painter().rect_stroke(rect, rect.height() / 2.0, Stroke::new(1.0_f32, if resp.hovered() { TEXT } else { TEXT_FAINT }), StrokeKind::Inside);
        }
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn accent_button(ui: &mut Ui, text: &str, accent: Color32) -> Response {
    pill(ui, text, accent, on_accent(accent))
}

pub fn ghost_button(ui: &mut Ui, text: &str) -> Response {
    pill(ui, text, Color32::TRANSPARENT, TEXT)
}

pub fn chip(ui: &mut Ui, text: &str, selected: bool, accent: Color32) -> Response {
    let fg = if selected { on_accent(accent) } else { TEXT };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font(13.5), fg);
    let size = galley.size() + vec2(24.0, 12.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            accent
        } else if resp.hovered() {
            CARD_HOVER
        } else {
            FIELD
        };
        ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Animated "now playing" bars.
pub fn paint_eq_bars(p: &egui::Painter, center: Pos2, size: f32, color: Color32, time: f64, animate: bool) {
    let w = size / 5.0;
    for i in 0..3 {
        let phase = i as f64 * 1.7;
        let h = if animate {
            (0.35 + 0.65 * (((time * (5.0 + i as f64 * 1.3) + phase).sin() * 0.5 + 0.5) as f32)) * size
        } else {
            size * [0.5, 0.8, 0.35][i]
        };
        let x = center.x - size / 2.0 + w * 0.5 + i as f32 * w * 1.8;
        let r = Rect::from_min_max(pos2(x, center.y + size / 2.0 - h), pos2(x + w, center.y + size / 2.0));
        p.rect_filled(r, 1.0, color);
    }
}

pub fn skeleton_row(ui: &mut Ui, time: f64) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    let a = 0.05 + 0.04 * ((time * 3.0).sin() as f32 * 0.5 + 0.5);
    let c = with_alpha(Color32::WHITE, a);
    let p = ui.painter();
    p.rect_filled(Rect::from_min_size(rect.min + vec2(12.0, 8.0), vec2(72.0, 40.0)), 6.0, c);
    p.rect_filled(Rect::from_min_size(rect.min + vec2(96.0, 14.0), vec2(rect.width() * 0.35, 12.0)), 4.0, c);
    p.rect_filled(Rect::from_min_size(rect.min + vec2(96.0, 34.0), vec2(rect.width() * 0.2, 10.0)), 4.0, c);
}

pub fn section_title(ui: &mut Ui, title: &str) {
    ui.add_space(10.0);
    ui.label(egui::RichText::new(title).font(font_bold(21.0)).color(TEXT));
    ui.add_space(6.0);
}

pub fn empty_state(ui: &mut Ui, glyph: &str, title: &str, body: &str) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(glyph).font(font(46.0)).color(TEXT_FAINT));
        ui.add_space(8.0);
        ui.label(egui::RichText::new(title).font(font_bold(20.0)).color(TEXT));
        ui.add_space(2.0);
        ui.label(egui::RichText::new(body).color(TEXT_DIM));
    });
    ui.add_space(20.0);
}

// ---------------------------------------------------------------------------
// song rows
// ---------------------------------------------------------------------------

pub struct RowCtx<'a> {
    pub lib: &'a Library,
    pub accent: Color32,
    pub current: Option<&'a str>,
    pub playing: bool,
    pub compact: bool,
    pub time: f64,
}

#[derive(Clone)]
pub enum RowKind {
    Normal,
    Playlist(String),
    Queue { up_next: bool },
    History(String),
}

pub fn row_height(compact: bool) -> f32 {
    if compact {
        44.0
    } else {
        58.0
    }
}

#[allow(clippy::too_many_arguments)]
pub fn song_row(
    ui: &mut Ui,
    rc: &RowCtx,
    song: &Song,
    index: usize,
    list: &[String],
    context: &str,
    kind: &RowKind,
    actions: &mut Vec<Action>,
) {
    let h = row_height(rc.compact);
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, h), Sense::click_and_drag());
    let id = resp.id;
    if !ui.is_rect_visible(rect) {
        return;
    }
    let is_current = rc.current == Some(song.id.as_str());
    // contains_pointer: the play, heart and menu buttons sit on top of the
    // row, and hovering them must not count as leaving the row
    let hovered = resp.contains_pointer() || resp.context_menu_opened();
    let painter = ui.painter().clone();

    // drag to playlists / reorder
    let origin = match kind {
        RowKind::Playlist(pid) => Some((pid.clone(), index)),
        _ => None,
    };
    resp.dnd_set_drag_payload(SongDrag { id: song.id.clone(), origin: origin.clone() });
    if let RowKind::Playlist(pid) = kind {
        if let Some(payload) = resp.dnd_hover_payload::<SongDrag>() {
            if payload.origin.as_ref().is_some_and(|(p, _)| p == pid) {
                let below = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| p.y > rect.center().y);
                let y = if below { rect.bottom() } else { rect.top() };
                painter.line_segment([pos2(rect.left() + 8.0, y), pos2(rect.right() - 8.0, y)], Stroke::new(2.0_f32, rc.accent));
            }
        }
        if let Some(payload) = resp.dnd_release_payload::<SongDrag>() {
            if let Some((p, from)) = &payload.origin {
                if p == pid {
                    let below = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| p.y > rect.center().y);
                    let to = if below { index + 1 } else { index };
                    actions.push(Action::MoveInPlaylist { pid: pid.clone(), from: *from, to });
                }
            }
        }
    }

    if hovered || is_current {
        painter.rect_filled(rect, 8.0, if hovered { ROW_HOVER } else { with_alpha(Color32::WHITE, 0.03) });
    }

    let cy = rect.center().y;
    let mut x = rect.left() + 10.0;

    // index / play / bars
    let idx_rect = Rect::from_center_size(pos2(x + 14.0, cy), vec2(28.0, 28.0));
    let idx_resp = ui.interact(idx_rect, id.with("idx"), Sense::click());
    if hovered {
        let icon = if is_current && rc.playing { Icon::Pause } else { Icon::Play };
        paint_icon(&painter, icon, idx_rect.center(), 13.0, TEXT);
    } else if is_current {
        paint_eq_bars(&painter, idx_rect.center(), 14.0, rc.accent, rc.time, rc.playing);
    } else {
        painter.text(idx_rect.center(), Align2::CENTER_CENTER, (index + 1).to_string(), font(13.5), TEXT_DIM);
    }
    x += 36.0;

    // artwork
    let art_size = h - 14.0;
    let art_rect = Rect::from_min_size(pos2(x, cy - art_size / 2.0), vec2(art_size, art_size));
    paint_art(ui, art_rect, Some(song), 5.0);
    x += art_size + 12.0;

    // right side columns
    let mut right = rect.right() - 8.0;
    let menu_rect = Rect::from_center_size(pos2(right - 14.0, cy), vec2(28.0, 28.0));
    right -= 34.0;
    let dur_rect = Rect::from_min_max(pos2(right - 46.0, cy - 10.0), pos2(right, cy + 10.0));
    right -= 54.0;
    let heart_rect = Rect::from_center_size(pos2(right - 12.0, cy), vec2(26.0, 26.0));
    right -= 32.0;
    let show_plays = width > 640.0;
    let show_date = width > 820.0;
    let plays_x = right - 50.0;
    if show_plays {
        right -= 64.0;
    }
    let date_x = right - 110.0;
    if show_date {
        right -= 124.0;
    }

    // title + artist
    let text_w = (right - x - 8.0).max(40.0);
    let title_color = if is_current { rc.accent } else { TEXT };
    let title_g = truncate_galley(&painter, &song.title, font(14.5), title_color, text_w);
    let artist_color = TEXT_DIM;
    let mut artist_text = song.artist.clone();
    if let RowKind::History(when) = kind {
        artist_text = format!("{}  \u{00b7}  {when}", song.artist);
    }
    let artist_g = truncate_galley(&painter, &artist_text, font(12.5), artist_color, text_w);
    let (ty, ay) = if rc.compact { (cy - 17.0, cy + 1.0) } else { (cy - 19.0, cy + 2.0) };
    painter.galley(pos2(x, ty), title_g, title_color);
    let artist_rect = Rect::from_min_size(pos2(x, ay), artist_g.size());
    let artist_resp = ui.interact(artist_rect, id.with("artist"), Sense::click());
    if artist_resp.hovered() {
        painter.line_segment([artist_rect.left_bottom(), artist_rect.right_bottom()], Stroke::new(1.0_f32, TEXT_DIM));
    }
    painter.galley(artist_rect.min, artist_g, if artist_resp.hovered() { TEXT } else { artist_color });
    if artist_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        actions.push(Action::Navigate(View::Artist(song.artist.clone())));
    }

    if show_date {
        painter.text(pos2(date_x, cy), Align2::LEFT_CENTER, song.added_at.format("%d %b %Y").to_string(), font(12.5), TEXT_DIM);
    }
    if show_plays {
        let plays = if song.play_count == 0 { "\u{2013}".to_string() } else { song.play_count.to_string() };
        painter.text(pos2(plays_x + 40.0, cy), Align2::RIGHT_CENTER, plays, font(12.5), TEXT_DIM);
    }

    // heart
    let liked = rc.lib.is_liked(&song.id);
    if liked || hovered {
        let hr = ui.interact(heart_rect, id.with("heart"), Sense::click());
        let color = if liked { LIKED } else if hr.hovered() { TEXT } else { TEXT_DIM };
        paint_icon(&painter, if liked { Icon::Heart } else { Icon::HeartOutline }, heart_rect.center(), 15.0, color);
        if hr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            actions.push(Action::ToggleLike(song.id.clone()));
        }
    }
    painter.text(dur_rect.right_center(), Align2::RIGHT_CENTER, fmt_time(song.duration), font(13.0), TEXT_DIM);

    // menu button
    let menu_resp = ui.interact(menu_rect, id.with("menu"), Sense::click());
    if hovered || menu_resp.hovered() {
        if menu_resp.hovered() {
            painter.circle_filled(menu_rect.center(), 13.0, with_alpha(Color32::WHITE, 0.08));
        }
        painter.text(menu_rect.center(), Align2::CENTER_CENTER, "\u{22EF}", font(18.0), TEXT);
    }
    let popup_id = id.with("popup");
    if menu_resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    egui::popup::popup_below_widget(ui, popup_id, &menu_resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(220.0);
        song_menu(ui, rc.lib, song, kind, index, actions);
    });

    // interactions
    let play = |actions: &mut Vec<Action>| match kind {
        RowKind::Queue { up_next: true } => actions.push(Action::JumpUpNext(index)),
        RowKind::Queue { up_next: false } => actions.push(Action::JumpQueue(index)),
        _ => actions.push(Action::PlayList { ids: list.to_vec(), start: index, context: context.to_string() }),
    };
    if idx_resp.clicked() {
        if is_current {
            actions.push(Action::TogglePlay);
        } else {
            play(actions);
        }
    } else if resp.double_clicked() {
        play(actions);
    }
    resp.context_menu(|ui| {
        ui.set_min_width(220.0);
        song_menu(ui, rc.lib, song, kind, index, actions);
    });
}

pub fn truncate_galley(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    painter.layout_job(job)
}

pub fn song_menu(ui: &mut Ui, lib: &Library, song: &Song, kind: &RowKind, index: usize, actions: &mut Vec<Action>) {
    let ids = vec![song.id.clone()];
    if menu_item(ui, "\u{25B6}  Play now") {
        actions.push(Action::PlayList { ids: ids.clone(), start: 0, context: song.title.clone() });
    }
    if menu_item(ui, "\u{2934}  Play next") {
        actions.push(Action::PlayNext(ids.clone()));
    }
    if menu_item(ui, "\u{2795}  Add to queue") {
        actions.push(Action::AddToQueue(ids.clone()));
    }
    ui.separator();
    ui.menu_button("\u{2630}  Add to playlist", |ui| {
        ui.set_min_width(200.0);
        if menu_item(ui, "\u{2728}  New playlist\u{2026}") {
            actions.push(Action::NewPlaylistWith(ids.clone()));
        }
        if !lib.playlists.is_empty() {
            ui.separator();
        }
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for p in &lib.playlists {
                let has = p.songs.contains(&song.id);
                let label = if has { format!("\u{2713}  {}", p.name) } else { format!("     {}", p.name) };
                if menu_item(ui, &label) {
                    actions.push(Action::AddToPlaylist { pid: p.id.clone(), ids: ids.clone() });
                }
            }
        });
    });
    let liked = lib.is_liked(&song.id);
    if menu_item(ui, if liked { "\u{2665}  Remove from Liked Songs" } else { "\u{2661}  Save to Liked Songs" }) {
        actions.push(Action::ToggleLike(song.id.clone()));
    }
    if menu_item(ui, "\u{1F464}  Go to artist") {
        actions.push(Action::Navigate(View::Artist(song.artist.clone())));
    }
    ui.separator();
    if menu_item(ui, "\u{270F}  Edit details\u{2026}") {
        actions.push(Action::EditSong(song.id.clone()));
    }
    if menu_item(ui, "\u{1F3A4}  Edit lyrics\u{2026}") {
        actions.push(Action::EditLyrics(song.id.clone()));
    }
    if menu_item(ui, "\u{1F4C2}  Show in folder") {
        actions.push(Action::Reveal(song.id.clone()));
    }
    if let Some(url) = song.youtube_url() {
        if menu_item(ui, "\u{1F310}  Open on YouTube") {
            actions.push(Action::OpenUrl(url.clone()));
        }
        if menu_item(ui, "\u{1F517}  Copy link") {
            ui.ctx().copy_text(url);
            actions.push(Action::Toast("Link copied".into()));
        }
    }
    ui.separator();
    match kind {
        RowKind::Playlist(pid) => {
            if menu_item(ui, "\u{2796}  Remove from this playlist") {
                actions.push(Action::RemoveFromPlaylist { pid: pid.clone(), index });
            }
            if index > 0 && menu_item(ui, "\u{2191}  Move up") {
                actions.push(Action::MoveInPlaylist { pid: pid.clone(), from: index, to: index - 1 });
            }
            if menu_item(ui, "\u{2193}  Move down") {
                actions.push(Action::MoveInPlaylist { pid: pid.clone(), from: index, to: index + 2 });
            }
        }
        RowKind::Queue { up_next } => {
            if menu_item(ui, "\u{2716}  Remove from queue") {
                actions.push(if *up_next { Action::RemoveUpNext(index) } else { Action::RemoveQueue(index) });
            }
        }
        _ => {}
    }
    let resp = ui.add(egui::Button::new(egui::RichText::new("\u{1F5D1}  Delete from library\u{2026}").color(DANGER)).frame(false));
    if resp.clicked() {
        actions.push(Action::DeleteSongs(ids));
        ui.close_menu();
    }
}

pub fn menu_item(ui: &mut Ui, text: &str) -> bool {
    let r = ui.add(egui::Button::new(text).frame(false).min_size(vec2(ui.available_width(), 26.0)));
    if r.clicked() {
        ui.close_menu();
        true
    } else {
        false
    }
}

//! Colours, fonts and egui style.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(11, 11, 15);
pub const SIDEBAR: Color32 = Color32::from_rgb(6, 6, 9);
pub const PANEL: Color32 = Color32::from_rgb(17, 17, 22);
pub const CARD: Color32 = Color32::from_rgb(24, 24, 31);
pub const CARD_HOVER: Color32 = Color32::from_rgb(36, 36, 46);
pub const ROW_HOVER: Color32 = Color32::from_rgb(30, 30, 39);
pub const FIELD: Color32 = Color32::from_rgb(30, 30, 38);
pub const BORDER: Color32 = Color32::from_rgb(40, 40, 50);
pub const TEXT: Color32 = Color32::from_rgb(244, 244, 247);
pub const TEXT_DIM: Color32 = Color32::from_rgb(166, 166, 180);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(100, 100, 116);
pub const LIKED: Color32 = Color32::from_rgb(244, 63, 130);
pub const DANGER: Color32 = Color32::from_rgb(239, 68, 68);
pub const SUCCESS: Color32 = Color32::from_rgb(34, 197, 94);

/// Brand colours: the logo runs from violet to pink.
pub const BRAND_VIOLET: [u8; 3] = [0x7B, 0x61, 0xFF];
pub const BRAND_PINK: [u8; 3] = [0xFF, 0x4F, 0x8B];

pub const ACCENTS: &[(&str, [u8; 3])] = &[
    ("Melodify", BRAND_VIOLET),
    ("Melodify pink", BRAND_PINK),
    ("Mint", [0x1D, 0xB9, 0x54]),
    ("Ocean", [0x3B, 0x82, 0xF6]),
    ("Sky", [0x0E, 0xA5, 0xE9]),
    ("Teal", [0x14, 0xB8, 0xA6]),
    ("Rose", [0xEC, 0x48, 0x99]),
    ("Sunset", [0xF9, 0x73, 0x16]),
    ("Crimson", [0xEF, 0x44, 0x44]),
    ("Gold", [0xEA, 0xB3, 0x08]),
];

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, bold())
}

/// Scripts that need a large fallback font. Each of these fonts costs
/// 10 to 20 MB of memory, so they are only loaded when some text needs them.
pub mod script {
    pub const KOREAN: u8 = 1;
    pub const JAPANESE: u8 = 2;
    pub const CHINESE: u8 = 4;
    pub const INDIC: u8 = 8;
    pub const AFRICAN: u8 = 16;
}

/// Returns the `script` flags needed to draw `text`.
pub fn scripts_in(text: &str) -> u8 {
    let mut f = 0;
    let mut han = false;
    for c in text.chars() {
        let u = c as u32;
        if u < 0x0900 {
            continue;
        }
        match u {
            0x0900..=0x0DFF => f |= script::INDIC,
            0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => f |= script::KOREAN,
            0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F => f |= script::JAPANESE,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF => han = true,
            0x07C0..=0x07FF | 0x1200..=0x139F | 0xA500..=0xA63F => f |= script::AFRICAN,
            _ => {}
        }
    }
    // kanji next to kana is Japanese, otherwise Chinese
    if han && f & script::JAPANESE == 0 {
        f |= script::CHINESE;
    }
    f
}

pub fn install_fonts(ctx: &egui::Context, scripts: u8) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())).join("Fonts");
    let load = |name: &str| std::fs::read(dir.join(name)).ok();

    let mut regular: Vec<String> = Vec::new();
    let mut boldv: Vec<String> = Vec::new();

    if let Some(b) = load("segoeui.ttf") {
        fonts.font_data.insert("segoe".into(), Arc::new(FontData::from_owned(b)));
        regular.push("segoe".into());
    }
    if let Some(b) = load("seguisb.ttf").or_else(|| load("segoeuib.ttf")) {
        fonts.font_data.insert("segoe-bold".into(), Arc::new(FontData::from_owned(b)));
        boldv.push("segoe-bold".into());
    }
    // fallbacks for symbols and non latin scripts (Segoe UI already covers
    // Latin, Greek, Cyrillic, Arabic and Hebrew)
    let mut fallbacks: Vec<String> = Vec::new();
    for (key, file, need) in [
        ("seguisym", "seguisym.ttf", 0),
        ("malgun", "malgun.ttf", script::KOREAN),
        ("yugoth", "YuGothM.ttc", script::JAPANESE),
        ("msyh", "msyh.ttc", script::CHINESE),
        ("nirmala", "Nirmala.ttf", script::INDIC),
        ("ebrima", "ebrima.ttf", script::AFRICAN),
    ] {
        if need != 0 && scripts & need == 0 {
            continue;
        }
        if let Some(b) = load(file) {
            fonts.font_data.insert(key.into(), Arc::new(FontData::from_owned(b)));
            fallbacks.push(key.into());
        }
    }

    let defaults = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    // Proportional: Segoe UI, then egui defaults (icons + emoji), then the rest
    let mut prop = regular.clone();
    prop.extend(defaults.iter().cloned());
    prop.extend(fallbacks.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, prop.clone());

    let mut b = boldv;
    b.extend(prop);
    fonts.families.insert(bold(), b);

    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context, accent: [u8; 3], scale: f32) {
    let accent = Color32::from_rgb(accent[0], accent[1], accent[2]);
    ctx.set_zoom_factor(scale.clamp(0.75, 1.75));
    ctx.style_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, font(11.5)),
            (TextStyle::Body, font(14.0)),
            (TextStyle::Button, font(14.0)),
            (TextStyle::Heading, font_bold(26.0)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
        let s = &mut style.spacing;
        s.item_spacing = egui::vec2(8.0, 6.0);
        s.button_padding = egui::vec2(12.0, 6.0);
        s.interact_size.y = 30.0;
        s.slider_rail_height = 4.0;
        s.combo_width = 160.0;
        s.scroll = egui::style::ScrollStyle::floating();
        s.scroll.bar_width = 8.0;
        s.menu_margin = egui::Margin::same(8);
        s.window_margin = egui::Margin::same(18);

        style.animation_time = 0.14;
        style.interaction.selectable_labels = false;

        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = None;
        v.panel_fill = BG;
        v.window_fill = Color32::from_rgb(22, 22, 29);
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        v.window_corner_radius = CornerRadius::same(14);
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_shadow = egui::Shadow { offset: [0, 10], blur: 40, spread: 0, color: Color32::from_black_alpha(160) };
        v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(140) };
        v.extreme_bg_color = FIELD;
        v.faint_bg_color = PANEL;
        v.code_bg_color = FIELD;
        v.hyperlink_color = accent;
        v.selection.bg_fill = accent.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0_f32, accent);
        v.text_cursor.stroke = Stroke::new(2.0_f32, accent);
        v.slider_trailing_fill = true;
        v.handle_shape = egui::style::HandleShape::Circle;

        let r = CornerRadius::same(8);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = PANEL;
        w.noninteractive.weak_bg_fill = PANEL;
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_DIM);
        w.noninteractive.corner_radius = r;

        w.inactive.bg_fill = FIELD;
        w.inactive.weak_bg_fill = FIELD;
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        w.inactive.corner_radius = r;

        w.hovered.bg_fill = CARD_HOVER;
        w.hovered.weak_bg_fill = CARD_HOVER;
        w.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(60, 60, 74));
        w.hovered.fg_stroke = Stroke::new(1.5_f32, TEXT);
        w.hovered.corner_radius = r;
        w.hovered.expansion = 0.0;

        w.active.bg_fill = Color32::from_rgb(52, 52, 66);
        w.active.weak_bg_fill = Color32::from_rgb(52, 52, 66);
        w.active.bg_stroke = Stroke::new(1.0_f32, accent);
        w.active.fg_stroke = Stroke::new(1.5_f32, TEXT);
        w.active.corner_radius = r;

        w.open.bg_fill = CARD_HOVER;
        w.open.weak_bg_fill = CARD_HOVER;
        w.open.corner_radius = r;
    });
}

pub fn with_alpha(c: Color32, a: f32) -> Color32 {
    let [r, g, b, _] = c.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Readable text colour on top of an accent fill.
pub fn on_accent(c: Color32) -> Color32 {
    let l = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if l > 150.0 {
        Color32::from_rgb(10, 10, 12)
    } else {
        Color32::WHITE
    }
}

/// Deterministic pleasant colour from a string (for placeholders).
pub fn color_for(s: &str) -> Color32 {
    let h = crate::util::hash_str(s);
    let hue = (h % 360) as f32;
    let (r, g, b) = crate::artwork::hsv_to_rgb(hue, 0.55, 0.55);
    Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

//! Grundgestaltung: klassische, dichte Arbeitsoberflaeche. Hell und dunkel; ohne Vorgabe gilt
//! die Systemeinstellung.

use egui::{Color32, CornerRadius, FontFamily, FontId, Shadow, Stroke, TextStyle, Theme as EguiTheme, ThemePreference, Ui};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn preference(self) -> ThemePreference {
        match self {
            Theme::System => ThemePreference::System,
            Theme::Light => ThemePreference::Light,
            Theme::Dark => ThemePreference::Dark,
        }
    }
}

/// Die Farben einer Darstellung.
#[derive(Clone, Copy)]
pub struct Palette {
    pub panel: Color32,
    pub panel_2: Color32,
    pub band: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub accent_text: Color32,
    pub changed: Color32,
    pub changed_soft: Color32,
    pub warn_bg: Color32,
    pub warn_line: Color32,
    pub warn_text: Color32,
    pub ok: Color32,
    pub ok_soft: Color32,
    pub field: Color32,
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub const LIGHT: Palette = Palette {
    panel: hex(0xffffff),
    panel_2: hex(0xf7f8fa),
    band: hex(0xeef0f3),
    hover: hex(0xf1f4f8),
    line: hex(0xe1e4e9),
    line_strong: hex(0xc6ccd6),
    text: hex(0x1a202b),
    muted: hex(0x5f6b7c),
    faint: hex(0x8d97a6),
    accent: hex(0x1d4ed8),
    accent_soft: hex(0xe4ecff),
    accent_text: hex(0x1a44c2),
    changed: hex(0xc2620a),
    changed_soft: hex(0xfff1dd),
    warn_bg: hex(0xfff7e6),
    warn_line: hex(0xf2c97d),
    warn_text: hex(0x7a4b00),
    ok: hex(0x15803d),
    ok_soft: hex(0xe3f6e9),
    field: hex(0xffffff),
};

pub const DARK: Palette = Palette {
    panel: hex(0x1c2028),
    panel_2: hex(0x20252e),
    band: hex(0x252a34),
    hover: hex(0x262c37),
    line: hex(0x2d333f),
    line_strong: hex(0x414957),
    text: hex(0xe5e8ee),
    muted: hex(0x9aa4b4),
    faint: hex(0x6c7686),
    accent: hex(0x5b8cff),
    accent_soft: hex(0x1e2d52),
    accent_text: hex(0xa4c0ff),
    changed: hex(0xf0a94a),
    changed_soft: hex(0x3b2c12),
    warn_bg: hex(0x33290f),
    warn_line: hex(0x6b5216),
    warn_text: hex(0xf4d58a),
    ok: hex(0x4ade80),
    ok_soft: hex(0x173524),
    field: hex(0x161a21),
};

/// Die Farben der Darstellung, in der `ui` gerade gezeichnet wird.
pub fn pal(ui: &Ui) -> &'static Palette {
    if ui.visuals().dark_mode { &DARK } else { &LIGHT }
}

fn visuals(p: &Palette, dark: bool) -> egui::Visuals {
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.override_text_color = Some(p.text);
    v.weak_text_color = Some(p.muted);
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(10);
    v.window_shadow = Shadow { offset: [0, 12], blur: 30, spread: 0, color: Color32::from_black_alpha(if dark { 110 } else { 60 }) };
    v.menu_corner_radius = CornerRadius::same(6);
    v.faint_bg_color = p.panel_2;
    v.extreme_bg_color = p.field;
    v.text_edit_bg_color = Some(p.field);
    v.hyperlink_color = p.accent_text;
    v.warn_fg_color = p.changed;
    v.error_fg_color = p.changed;
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.accent_text);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.weak_bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.bg_fill = p.field;
    w.inactive.weak_bg_fill = p.panel_2;
    w.inactive.bg_stroke = Stroke::new(1.0, p.line_strong);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.bg_fill = p.hover;
    w.hovered.weak_bg_fill = p.hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    w.hovered.fg_stroke = Stroke::new(1.0, p.text);
    w.active.bg_fill = p.accent_soft;
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.active.fg_stroke = Stroke::new(1.0, p.text);
    w.open.bg_fill = p.hover;
    w.open.weak_bg_fill = p.hover;
    w.open.bg_stroke = Stroke::new(1.0, p.line_strong);
    w.open.fg_stroke = Stroke::new(1.0, p.text);
    for wv in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        wv.corner_radius = CornerRadius::same(5);
        wv.expansion = 0.0;
    }
    v
}

/// Richtet Schriften und beide Darstellungen ein.
pub fn install(ctx: &egui::Context, theme: Theme) {
    ctx.set_visuals_of(EguiTheme::Light, visuals(&LIGHT, false));
    ctx.set_visuals_of(EguiTheme::Dark, visuals(&DARK, true));
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Heading, FontId::new(21.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(9.0, 4.0);
        style.spacing.interact_size.y = 24.0;
        style.spacing.scroll.bar_width = 8.0;
        style.interaction.tooltip_delay = 0.4;
    });
    ctx.set_theme(theme.preference());
}

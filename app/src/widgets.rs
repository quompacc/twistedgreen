//! Bausteine der Oberflaeche: Symbole, Tabellen mit verstellbaren Spalten, ziehbare Trenner,
//! Text zum Aendern an Ort und Stelle, Hinweise und Abzeichen.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use egui::text::{CCursor, CCursorRange};
use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontId, Id, ImageSource, Key, Layout, Margin, Rect, Response, RichText, Sense,
    Shape, Stroke, TextEdit, Ui, UiBuilder, pos2, vec2,
};

use crate::prefs::Prefs;
use crate::theme::pal;

// ---------------------------------------------------------------------------------------------
// Symbole: einfache Linien im 24er Raster, eigens fuer dieses Werkzeug gezeichnet.

const PATHS: &[(&str, &str)] = &[
    ("home", "M3 11.5 12 4l9 7.5M5.5 10v9.5h13V10M10 19.5v-5h4v5"),
    ("topology", "M9.5 3.5h5v4.5h-5zM3.5 16h5v4.5h-5zM15.5 16h5v4.5h-5zM12 8v4M6 16v-4h12v4"),
    ("area", "M4 5h16v14H4zM4 10h16M9 10v9"),
    ("line", "M3 12h18M7 8.5v7M12 8.5v7M17 8.5v7"),
    ("device", "M4.5 4.5h15v15h-15zM8 9h8M8 12h8M8 15h8"),
    ("groups", "M4.5 3.5h5v5h-5zM14.5 3.5h5v5h-5zM9.5 15.5h5v5h-5zM7 8.5v3.5h10V8.5M12 12v3.5"),
    ("group", "M7 4.5h10v15H7zM10 9h4M10 12h4M10 15h4"),
    ("catalog", "M12 3.5 21 8l-9 4.5L3 8zM3 12.5l9 4.5 9-4.5M3 16.5 12 21l9-4.5"),
    ("folder", "M3.5 6.5h6l2 2h9v10h-17z"),
    ("product", "M4.5 7.5 12 4l7.5 3.5v9L12 20l-7.5-3.5zM4.5 7.5 12 11l7.5-3.5M12 11v9"),
    ("search", "M10.5 4.5a6 6 0 1 0 0 12a6 6 0 0 0 0-12zM19.5 19.5l-4.7-4.7"),
    ("right", "M9.5 6l6 6-6 6"),
    ("down", "M6 9.5l6 6 6-6"),
    ("close", "M7 7l10 10M17 7 7 17"),
    ("up", "M12 19V6M6.5 11.5 12 6l5.5 5.5"),
    ("reset", "M5 12a7 7 0 1 0 2.1-5M5 4.5V9h4.5"),
    ("refresh", "M19.5 11.5a7.5 7.5 0 1 0-2.2 5.3M19.5 5v6.5H13"),
    ("sources", "M3.5 7.5h6l2 2h9v9h-17zM3.5 7.5v-2h6l2 2"),
    ("edit", "M4.5 19.5h4L19 9l-4-4L4.5 15.5zM13 7l4 4"),
    ("save", "M5 4.5h11l3.5 3.5v11.5H5zM8 4.5v5h7v-5M8 19.5v-6h8v6"),
    ("sun", "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8zM12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M18.7 5.3l-1.4 1.4M6.7 17.3l-1.4 1.4"),
    ("moon", "M19.5 14.5A8 8 0 0 1 9.5 4.5a8 8 0 1 0 10 10z"),
    ("system", "M3.5 5h17v11h-17zM8.5 20h7M12 16v4"),
    ("check", "M5 12.5l4.5 4.5L19 7"),
    ("filter", "M4 5.5h16l-6 7.5v5.5l-4-2V13z"),
    ("info", "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17zM12 11v5.5M12 7.5v.6"),
    ("list", "M4.5 5h15v14h-15zM8 9h8M8 12h8M8 15h5"),
    ("send", "M4 12h13M12 6.5l5.5 5.5-5.5 5.5"),
    ("listen", "M20 12H7M12 6.5 6.5 12l5.5 5.5"),
];

/// Die Symbole als SVG (weiss; eingefaerbt wird beim Zeichnen).
fn svg(name: &str) -> Arc<[u8]> {
    static ALL: OnceLock<HashMap<&'static str, Arc<[u8]>>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        PATHS
            .iter()
            .map(|(name, d)| {
                let text = format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="{d}"/></svg>"##
                );
                (*name, Arc::from(text.into_bytes().into_boxed_slice()))
            })
            .collect()
    });
    all.get(name).or_else(|| all.get("info")).cloned().expect("Symbol fehlt")
}

/// Ein Symbol als Bild, zum Zeichnen oder fuer Knoepfe.
pub fn icon_image(name: &str, size: f32, color: Color32) -> egui::Image<'static> {
    egui::Image::new(ImageSource::Bytes { uri: format!("bytes://symbol/{name}.svg").into(), bytes: svg(name).into() })
        .fit_to_exact_size(vec2(size, size))
        .tint(color)
}

pub fn icon(ui: &mut Ui, name: &str, size: f32) -> Response {
    let color = ui.visuals().text_color();
    ui.add(icon_image(name, size, color))
}

pub fn icon_colored(ui: &mut Ui, name: &str, size: f32, color: Color32) -> Response {
    ui.add(icon_image(name, size, color))
}

// ---------------------------------------------------------------------------------------------
// Texte

pub fn size_text(bits: Option<u32>) -> String {
    match bits {
        None => "variabel".into(),
        Some(b) if b < 8 => format!("{b} Bit"),
        Some(8) => "1 Byte".into(),
        Some(b) => format!("{} Bytes", b / 8),
    }
}

/// Zahl mit Tausenderpunkten wie im Deutschen.
pub fn de_number(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

pub fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text).monospace()
}

// ---------------------------------------------------------------------------------------------
// Rahmen

/// Gelber Hinweis.
pub fn notice<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.warn_bg)
        .stroke(Stroke::new(1.0, p.warn_line))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.visuals_mut().override_text_color = Some(p.warn_text);
            add(ui)
        })
        .inner
}

pub fn notice_text(ui: &mut Ui, text: &str) {
    notice(ui, |ui| {
        ui.add(egui::Label::new(text).wrap());
    });
}

#[derive(Clone, Copy, PartialEq)]
pub enum BadgeKind {
    Plain,
    Changed,
    Ok,
    Warn,
    Accent,
}

pub fn badge(ui: &mut Ui, kind: BadgeKind, text: &str, with_check: bool) -> Response {
    let p = pal(ui);
    let (fill, fg, line) = match kind {
        BadgeKind::Plain => (p.band, p.muted, p.line_strong),
        BadgeKind::Changed => (p.changed_soft, p.changed, p.changed),
        BadgeKind::Ok => (p.ok_soft, p.ok, p.ok),
        BadgeKind::Warn => (p.warn_bg, p.warn_text, p.warn_line),
        BadgeKind::Accent => (p.accent_soft, p.accent_text, p.accent),
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, line.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(9, 2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal(|ui| {
                if with_check {
                    icon_colored(ui, "check", 13.0, fg);
                }
                ui.label(RichText::new(text).size(12.5).color(fg));
            });
        })
        .response
}

/// Knopf mit Hervorhebung (Hauptaktion eines Dialogs).
pub fn primary_button(ui: &mut Ui, enabled: bool, text: &str) -> Response {
    let p = pal(ui);
    let button = egui::Button::new(RichText::new(text).color(if enabled { Color32::WHITE } else { p.faint }))
        .fill(if enabled { p.accent } else { p.band })
        .stroke(Stroke::new(1.0, if enabled { p.accent } else { p.line_strong }));
    ui.add_enabled(enabled, button)
}

/// Knopf mit Symbol und Text.
pub fn tool_button(ui: &mut Ui, enabled: bool, symbol: &str, text: &str, pressed: bool) -> Response {
    let p = pal(ui);
    let color = if !enabled {
        p.faint
    } else if pressed {
        p.accent_text
    } else {
        p.text
    };
    let mut button = egui::Button::new((icon_image(symbol, 18.0, color), RichText::new(text).color(color))).frame_when_inactive(pressed);
    if pressed {
        button = button.fill(p.accent_soft).stroke(Stroke::new(1.0, p.accent));
    }
    ui.add_enabled(enabled, button)
}

// ---------------------------------------------------------------------------------------------
// Trenner

/// Ziehbarer Trenner zwischen zwei Bereichen. `vertical`: Linie von oben nach unten (verstellt
/// die Breite). Doppelklick setzt beim Aufrufer zurueck.
pub fn splitter(ui: &mut Ui, id: Id, rect: Rect, vertical: bool, label: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click_and_drag()).on_hover_text(format!("{label}: ziehen. Doppelklick: zurücksetzen."));
    let p = pal(ui);
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(if vertical { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical });
    }
    let color = if active { p.accent } else { p.line };
    let width = if active { 2.0 } else { 1.0 };
    if vertical {
        ui.painter().vline(rect.center().x, rect.y_range(), Stroke::new(width, color));
    } else {
        ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(width, color));
    }
    response
}

// ---------------------------------------------------------------------------------------------
// Text zum Aendern an Ort und Stelle: Stift oder Doppelklick oeffnet das Feld, Eingabetaste oder
// Verlassen uebernimmt, Escape verwirft.

#[derive(Clone)]
struct Draft {
    text: String,
    fresh: bool,
}

/// Zeigt `value`; liefert den neuen Text, wenn er geaendert und uebernommen wurde.
pub fn editable_text(ui: &mut Ui, id: Id, value: &str, label: &str, placeholder: &str, mono: bool, size: f32) -> Option<String> {
    let draft: Option<Draft> = ui.data(|d| d.get_temp(id));
    let font = if mono { FontId::monospace(size) } else { FontId::proportional(size) };
    let Some(mut draft) = draft else {
        let p = pal(ui);
        let mut start = false;
        ui.horizontal(|ui| {
            let text = if value.is_empty() {
                RichText::new(placeholder).font(font.clone()).color(p.faint).italics()
            } else {
                RichText::new(value).font(font.clone()).strong()
            };
            let shown = ui.add(egui::Label::new(text).sense(Sense::click()));
            if shown.double_clicked() {
                start = true;
            }
            let pencil = ui
                .add(egui::Button::new(icon_image("edit", 15.0, p.muted)).frame_when_inactive(false))
                .on_hover_text(format!("{label} ändern"));
            if pencil.clicked() {
                start = true;
            }
        });
        if start {
            ui.data_mut(|d| d.insert_temp(id, Draft { text: value.to_string(), fresh: true }));
        }
        return None;
    };
    let edit_id = id.with("feld");
    let chars = draft.text.chars().count().max(8) + 2;
    let response = ui.add(
        TextEdit::singleline(&mut draft.text)
            .id(edit_id)
            .font(font.clone())
            .desired_width(chars as f32 * size * 0.55),
    );
    if draft.fresh {
        response.request_focus();
        if let Some(mut state) = TextEdit::load_state(ui.ctx(), edit_id) {
            state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(draft.text.chars().count()))));
            state.store(ui.ctx(), edit_id);
        }
        draft.fresh = false;
    }
    if response.lost_focus() {
        ui.data_mut(|d| d.remove::<Draft>(id));
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            return None;
        }
        let next = draft.text.trim().to_string();
        return (next != value).then_some(next);
    }
    ui.data_mut(|d| d.insert_temp(id, draft));
    None
}

// ---------------------------------------------------------------------------------------------
// Tabellen: Kopfzeile mit Griffen zum Verstellen der Spaltenbreiten; die letzte Spalte nimmt den
// Rest. Ein Doppelklick auf einen Griff stellt die Vorgabe wieder her. Die Breiten werden unter
// dem Schluessel der Tabelle gemerkt. Zeilen sind so hoch wie ihr hoechster Inhalt.

const CELL_X: f32 = 8.0;
const CELL_Y: f32 = 5.0;

pub struct Table<'a> {
    key: &'a str,
    heads: &'a [&'a str],
    /// Vorgabebreiten aller Spalten ausser der letzten.
    defaults: &'a [f32],
}

impl<'a> Table<'a> {
    pub fn new(key: &'a str, heads: &'a [&'a str], defaults: &'a [f32]) -> Self {
        debug_assert_eq!(heads.len(), defaults.len() + 1);
        Table { key, heads, defaults }
    }

    fn widths(&self, prefs: &Prefs) -> Vec<f32> {
        match prefs.columns.get(self.key) {
            Some(w) if w.len() == self.defaults.len() => w.clone(),
            _ => self.defaults.to_vec(),
        }
    }

    /// Zeichnet die Tabelle in den verbleibenden Platz; `body` fuegt die Zeilen an.
    pub fn show(self, ui: &mut Ui, prefs: &mut Prefs, body: impl FnOnce(&mut TableBody)) {
        let mut widths = self.widths(prefs);
        let available = ui.available_width();
        let fixed: f32 = widths.iter().sum();
        widths.push((available - fixed).max(120.0));
        let total: f32 = widths.iter().sum();
        let key = self.key.to_string();
        egui::ScrollArea::horizontal().id_salt(("tabelle", &key)).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_min_width(total);
            let mut changed: Option<Option<Vec<f32>>> = None;
            // Kopfzeile
            {
                let p = pal(ui);
                let top = ui.cursor().min;
                let height = 26.0;
                let rect = Rect::from_min_size(top, vec2(total, height));
                ui.painter().rect_filled(rect, 0.0, p.panel_2);
                ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line_strong));
                let mut x = top.x;
                for (i, head) in self.heads.iter().enumerate() {
                    let w = widths[i];
                    let cell = Rect::from_min_size(pos2(x + CELL_X, top.y), vec2(w - 2.0 * CELL_X, height));
                    ui.painter().with_clip_rect(cell).text(
                        pos2(cell.left(), cell.center().y),
                        egui::Align2::LEFT_CENTER,
                        *head,
                        FontId::proportional(13.0),
                        p.muted,
                    );
                    if i + 1 < self.heads.len() {
                        let edge = x + w;
                        let grip = Rect::from_x_y_ranges(edge - 3.0..=edge + 3.0, top.y..=top.y + height);
                        let r = ui
                            .interact(grip, Id::unique(("spaltengriff", &key, i)), Sense::click_and_drag())
                            .on_hover_text("Ziehen, um die Spaltenbreite zu ändern. Doppelklick: selbsttätig.");
                        if r.hovered() || r.dragged() {
                            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                        }
                        ui.painter().vline(edge, top.y + 5.0..=top.y + height - 5.0, Stroke::new(1.0, if r.hovered() || r.dragged() { p.accent } else { p.line }));
                        if r.dragged() {
                            let mut next: Vec<f32> = widths[..widths.len() - 1].to_vec();
                            next[i] = (next[i] + r.drag_delta().x).max(48.0).round();
                            changed = Some(Some(next));
                        }
                        if r.double_clicked() {
                            changed = Some(None);
                        }
                    }
                    x += w;
                }
                ui.allocate_rect(rect, Sense::hover());
            }
            egui::ScrollArea::vertical().id_salt(("tabelle-zeilen", &key)).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut b = TableBody { ui, widths: &widths, total };
                body(&mut b);
            });
            match changed {
                Some(Some(w)) => {
                    prefs.columns.insert(key.clone(), w);
                }
                Some(None) => {
                    prefs.columns.remove(&key);
                }
                None => {}
            }
        });
    }
}

pub struct TableBody<'u, 'w> {
    ui: &'u mut Ui,
    widths: &'w [f32],
    total: f32,
}

impl TableBody<'_, '_> {
    /// Eine Zeile; `fill` hinterlegt sie farbig.
    pub fn row(&mut self, fill: Option<Color32>, cells: impl FnOnce(&mut Row)) -> Response {
        let ui = &mut *self.ui;
        let top = ui.cursor().min;
        let background = ui.painter().add(Shape::Noop);
        let mut row = Row { ui, widths: self.widths, x: top.x, top: top.y, col: 0, height: 14.0 };
        cells(&mut row);
        let height = row.height + 2.0 * CELL_Y;
        let rect = Rect::from_min_size(top, vec2(self.total, height));
        let response = ui.allocate_rect(rect, Sense::hover());
        let p = pal(ui);
        if let Some(fill) = fill {
            ui.painter().set(background, Shape::rect_filled(rect, 0.0, fill));
        } else if response.contains_pointer() {
            ui.painter().set(background, Shape::rect_filled(rect, 0.0, p.hover));
        }
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line));
        response
    }

    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }
}

pub struct Row<'u, 'w> {
    ui: &'u mut Ui,
    widths: &'w [f32],
    x: f32,
    top: f32,
    col: usize,
    height: f32,
}

impl Row<'_, '_> {
    pub fn cell(&mut self, add: impl FnOnce(&mut Ui)) {
        self.span(1, add);
    }

    /// Eine Zelle ueber `n` Spalten.
    pub fn span(&mut self, n: usize, add: impl FnOnce(&mut Ui)) {
        let end = (self.col + n).min(self.widths.len());
        let w: f32 = self.widths[self.col..end].iter().sum();
        let inner = Rect::from_min_size(pos2(self.x + CELL_X, self.top + CELL_Y), vec2((w - 2.0 * CELL_X).max(1.0), 4000.0));
        let mut child = self.ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
        let clip = child.clip_rect().intersect(Rect::from_x_y_ranges(self.x..=self.x + w - 2.0, f32::NEG_INFINITY..=f32::INFINITY));
        child.set_clip_rect(clip);
        child.spacing_mut().item_spacing.y = 3.0;
        add(&mut child);
        self.height = self.height.max(child.min_rect().height());
        self.x += w;
        self.col = end;
    }
}

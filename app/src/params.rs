//! Parameter eines Geraets: links die Seiten, rechts die Parameter der gewaehlten Seite als
//! Tabelle mit Bezeichnung, Feld, Einheit und Standardwert. Bei Geraeten im Projekt sind die Felder
//! Eingaben; bei Produkten aus dem Katalog zeigen sie nur an.

use egui::{Align, Color32, CornerRadius, CursorIcon, FontId, Id, Key, Layout, Margin, Rect, RichText, Sense, Shape, Stroke, TextEdit, Ui, UiBuilder, pos2, vec2};
use twistedgreen_kern::view::{ParamView, ViewNode};

use crate::prefs::Prefs;
use crate::theme::pal;
use crate::widgets::splitter;

pub struct Page {
    pub key: String,
    pub title: String,
    /// Einrueckung in der Navigation.
    pub depth: usize,
    /// Reine Ueberschrift ohne eigenen Inhalt (Kanal oder Sammelseite).
    pub heading: bool,
    /// Parameter, Trennzeilen und eingebettete Gruppen der Seite.
    pub items: Vec<ViewNode>,
    pub changed_count: usize,
}

/// Anzahl der Parameter und der geaenderten darunter. Hinweistexte ohne Wert zaehlen nicht.
pub fn count_params(nodes: &[ViewNode]) -> (usize, usize) {
    let mut all = 0;
    let mut changed = 0;
    for n in nodes {
        match n {
            ViewNode::Param(p) => {
                if p.control != "none" {
                    all += 1;
                }
                if p.changed {
                    changed += 1;
                }
            }
            ViewNode::Channel { children, .. } | ViewNode::Block { children, .. } => {
                let (a, c) = count_params(children);
                all += a;
                changed += c;
            }
            ViewNode::Separator { .. } => {}
        }
    }
    (all, changed)
}

/// Macht aus dem Baum der Parameteransicht eine Seitenliste fuer die Navigation.
pub fn build_pages(nodes: &[ViewNode]) -> Vec<Page> {
    struct Builder {
        pages: Vec<Page>,
        loose: Vec<ViewNode>,
        // Der Schluessel einer Seite ist ihre Kennung im Katalog (bei mehrfachem Vorkommen mit
        // laufender Nummer). So bleibt die gewaehlte Seite dieselbe, wenn eine Aenderung Seiten
        // hinzufuegt oder entfernt oder wenn sich ihr Titel aendert.
        used: std::collections::HashMap<String, usize>,
    }
    impl Builder {
        fn add(&mut self, id: &str, title: String, depth: usize) -> usize {
            let n = self.used.entry(id.to_string()).or_insert(0);
            let key = if *n == 0 { id.to_string() } else { format!("{id} #{}", *n + 1) };
            *n += 1;
            self.pages.push(Page { key, title, depth, heading: false, items: Vec::new(), changed_count: 0 });
            self.pages.len() - 1
        }

        fn visit(&mut self, list: &[ViewNode], depth: usize, target: Option<usize>) {
            for n in list {
                match n {
                    ViewNode::Channel { id, title, children } => {
                        let title = title.trim();
                        if !title.is_empty() {
                            self.add(id, title.to_string(), depth);
                        }
                        self.visit(children, if title.is_empty() { depth } else { depth + 1 }, None);
                    }
                    ViewNode::Block { id, title, inline: false, children } => {
                        // Manche Kataloge ruecken Unterseiten mit fuehrenden Leerzeichen im Titel ein.
                        let lead = title.chars().count() - title.trim_start().chars().count();
                        let indent = (lead / 4).min(2);
                        let t = title.trim();
                        let page = self.add(id, if t.is_empty() { "Allgemein".into() } else { t.to_string() }, depth + indent);
                        self.visit(children, depth + indent + 1, Some(page));
                    }
                    other => match target {
                        Some(i) => self.pages[i].items.push(other.clone()),
                        None => self.loose.push(other.clone()),
                    },
                }
            }
        }
    }
    let mut b = Builder { pages: Vec::new(), loose: Vec::new(), used: Default::default() };
    b.visit(nodes, 0, None);
    let mut pages = b.pages;
    if !b.loose.is_empty() {
        pages.insert(0, Page { key: "allgemein".into(), title: "Allgemein".into(), depth: 0, heading: false, items: b.loose, changed_count: 0 });
    }
    for page in &mut pages {
        page.changed_count = count_params(&page.items).1;
        page.heading = page.items.is_empty();
    }
    pages
}

/// Zustand der Parameteransicht eines Geraets.
#[derive(Default)]
pub struct PaneState {
    pub selected: Option<String>,
    pub initial_page: usize,
}

/// Ueberschriften bleiben stehen, solange darunter eine Seite mit Aenderungen folgt.
fn has_changed_below(pages: &[Page], index: usize) -> bool {
    let depth = pages[index].depth;
    pages[index + 1..].iter().take_while(|p| p.depth > depth).any(|p| p.changed_count > 0)
}

fn visible(list: &[ViewNode], only_changed: bool) -> Vec<&ViewNode> {
    list.iter()
        .filter(|n| {
            !only_changed
                || match n {
                    ViewNode::Param(p) => p.changed,
                    ViewNode::Block { children, .. } => !visible(children, true).is_empty(),
                    _ => false,
                }
        })
        .collect()
}

/// Zwei kurze Moeglichkeiten zeigt die Oberflaeche als Umschalter statt als Liste.
fn is_switch(p: &ParamView) -> bool {
    p.control == "choice"
        && p.options.len() == 2
        && p.options.iter().all(|o| !o.is_empty())
        && p.options[0].chars().count() + p.options[1].chars().count() <= 26
}

fn range(p: &ParamView) -> String {
    match (p.control, p.min, p.max, p.max_length) {
        ("number", Some(min), Some(max), _) => {
            format!("{min} bis {max}{}", p.suffix.as_ref().map(|s| format!(" {s}")).unwrap_or_default())
        }
        ("text", _, _, Some(n)) => format!("höchstens {n} Zeichen"),
        _ => String::new(),
    }
}

fn standard(p: &ParamView) -> String {
    if p.control == "checkbox" {
        return if p.default == "1" { "aktiv" } else { "nicht aktiv" }.into();
    }
    if p.default.is_empty() {
        return "leer".into();
    }
    match &p.suffix {
        Some(s) if p.control != "choice" => format!("{} {s}", p.default),
        _ => p.default.clone(),
    }
}

const GAP: f32 = 14.0;
const MARK: f32 = 4.0;
/// Abstand von Texten nach oben, damit sie mit den 30 px hohen Feldern auf einer Linie stehen.
const TEXT_TOP: f32 = 6.0;

struct Columns {
    label: f32,
    control: f32,
    unit: f32,
}

/// Zeigt die Parameter. Liefert eine gewuenschte Aenderung (Ansicht-Id, Wert in Katalogschreibweise).
pub fn show(ui: &mut Ui, state: &mut PaneState, pages: &[Page], only_changed: bool, editable: bool, prefs: &mut Prefs) -> Option<(String, String)> {
    let p = pal(ui);
    let shown: Vec<usize> = (0..pages.len())
        .filter(|&i| !only_changed || pages[i].changed_count > 0 || (pages[i].heading && has_changed_below(pages, i)))
        .collect();
    let selectable: Vec<usize> = shown.iter().copied().filter(|&i| !pages[i].heading).collect();
    let current = selectable
        .iter()
        .copied()
        .find(|&i| Some(&pages[i].key) == state.selected.as_ref())
        .or_else(|| selectable.get(state.initial_page.min(selectable.len().saturating_sub(1))).copied());

    // Breite der Seitenliste: gezogen oder nach dem laengsten Titel.
    let auto_width = shown
        .iter()
        .map(|&i| {
            let g = ui.painter().layout_no_wrap(pages[i].title.clone(), FontId::proportional(14.0), p.text);
            g.size().x + 14.0 + pages[i].depth as f32 * 14.0 + 50.0
        })
        .fold(140.0, f32::max)
        .min(380.0);
    let pages_width = prefs.pages_width.unwrap_or(auto_width);
    let full = ui.available_rect_before_wrap();
    let list_rect = Rect::from_min_size(full.min, vec2(pages_width, full.height()));
    let split_rect = Rect::from_min_size(pos2(list_rect.right(), full.top()), vec2(7.0, full.height()));
    let content_rect = Rect::from_min_max(pos2(split_rect.right(), full.top()), full.max);

    ui.scope_builder(UiBuilder::new().max_rect(list_rect), |ui| {
        egui::ScrollArea::vertical().id_salt("seitenliste").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = ui.available_width();
            for &i in &shown {
                let page = &pages[i];
                let indent = 14.0 + page.depth as f32 * 14.0;
                if page.heading {
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
                    ui.painter().text(
                        pos2(rect.left() + indent, rect.bottom() - 5.0),
                        egui::Align2::LEFT_BOTTOM,
                        &page.title,
                        FontId::proportional(12.0),
                        p.muted,
                    );
                    continue;
                }
                let active = current == Some(i);
                let (rect, r) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
                if active {
                    ui.painter().rect_filled(rect, 0.0, p.accent_soft);
                    ui.painter().vline(rect.left() + 1.5, rect.y_range(), Stroke::new(3.0, p.accent));
                } else if r.hovered() {
                    ui.painter().rect_filled(rect, 0.0, p.hover);
                }
                let mut right = rect.right() - 10.0;
                if page.changed_count > 0 {
                    let text = page.changed_count.to_string();
                    let g = ui.painter().layout_no_wrap(text, FontId::proportional(11.0), p.changed);
                    let w = (g.size().x + 12.0).max(20.0);
                    let pill = Rect::from_center_size(pos2(right - w / 2.0, rect.center().y), vec2(w, 17.0));
                    ui.painter().rect_filled(pill, CornerRadius::same(9), p.changed_soft);
                    ui.painter().galley(pill.center() - g.size() / 2.0, g, p.changed);
                    ui.interact(pill, Id::unique(("anzahl", &page.key)), Sense::hover()).on_hover_text("vom Standard abweichend");
                    right -= w + 8.0;
                }
                let color = if active { p.accent_text } else { p.text };
                let mut job = egui::text::LayoutJob::simple_singleline(
                    page.title.clone(),
                    if active { FontId::new(14.0, egui::FontFamily::Proportional) } else { FontId::proportional(14.0) },
                    color,
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width((right - rect.left() - indent).max(10.0));
                let g = ui.painter().layout_job(job);
                ui.painter().galley(pos2(rect.left() + indent, rect.center().y - g.size().y / 2.0), g, color);
                if r.clicked() {
                    state.selected = Some(page.key.clone());
                }
            }
            if shown.is_empty() {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    ui.label(RichText::new("Kein Parameter weicht vom Standard ab.").color(p.muted));
                });
            }
            ui.add_space(16.0);
        });
    });

    let r = splitter(ui, Id::unique("seitenliste-trenner"), split_rect, true, "Breite der Seitenliste");
    if r.dragged() {
        prefs.pages_width = Some((pages_width + r.drag_delta().x).clamp(140.0, 700.0).round());
    }
    if r.double_clicked() {
        prefs.pages_width = None;
    }

    let mut change = None;
    ui.scope_builder(UiBuilder::new().max_rect(content_rect), |ui| {
        egui::ScrollArea::both().id_salt("parameterseite").auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin { left: 18, right: 24, top: 16, bottom: 40 }).show(ui, |ui| {
                let Some(i) = current else {
                    ui.label(RichText::new("Keine Seite ausgewählt.").color(p.muted));
                    return;
                };
                let page = &pages[i];
                ui.label(RichText::new(&page.title).size(19.0).strong());
                ui.add_space(8.0);
                let cols = columns(ui, &page.items, prefs, ui.available_width());
                let width = ui.available_width().max(MARK + cols.label + cols.control + cols.unit + 4.0 * GAP + 160.0);
                header(ui, &cols, width, prefs);
                ui.spacing_mut().item_spacing.y = 0.0;
                rows(ui, &page.items, only_changed, editable, &cols, width, &mut change, true);
            });
        });
    });
    ui.allocate_rect(full, Sense::hover());
    change
}

/// Spaltenbreiten: gezogen oder nach dem laengsten Inhalt (in Grenzen).
/// Ohne gezogene Breiten bekommen Bezeichnung und Wert je hoechstens gut ein Drittel von `available`;
/// laengere Bezeichnungen brechen um.
fn columns(ui: &Ui, items: &[ViewNode], prefs: &Prefs, available: f32) -> Columns {
    fn walk<'a>(list: &'a [ViewNode], out: &mut Vec<&'a ParamView>) {
        for n in list {
            match n {
                ViewNode::Param(p) => out.push(p),
                ViewNode::Block { children, .. } | ViewNode::Channel { children, .. } => walk(children, out),
                ViewNode::Separator { .. } => {}
            }
        }
    }
    let mut params = Vec::new();
    walk(items, &mut params);
    let measure = |t: &str| ui.painter().layout_no_wrap(t.to_string(), FontId::proportional(14.0), Color32::WHITE).size().x;
    let mut label: f32 = 110.0;
    let mut control: f32 = 280.0;
    let mut unit: f32 = 28.0;
    for p in params.iter().filter(|p| p.control != "none") {
        label = label.max(measure(&p.label) + 20.0);
        let widest = p.options.iter().map(|o| measure(o)).fold(measure(&p.value), f32::max);
        control = control.max(if is_switch(p) { widest * 2.0 + 60.0 } else { widest + 48.0 });
        if p.control != "choice" && p.control != "checkbox"
            && let Some(s) = &p.suffix
        {
            unit = unit.max(measure(s));
        }
    }
    Columns {
        label: prefs.param_columns[0].unwrap_or(label.min(560.0).min((available * 0.36).max(180.0))),
        control: prefs.param_columns[1].unwrap_or(control.min(620.0).min((available * 0.34).max(220.0))),
        unit,
    }
}

fn header(ui: &mut Ui, cols: &Columns, width: f32, prefs: &mut Prefs) {
    let p = pal(ui);
    let top = ui.cursor().min;
    let rect = Rect::from_min_size(top, vec2(width, 28.0));
    ui.painter().rect_filled(rect, 0.0, p.band);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line_strong));
    let font = FontId::proportional(12.0);
    let x_label = top.x + MARK + 6.0 + GAP;
    let x_control = x_label + cols.label + GAP;
    let x_extra = x_control + cols.control + GAP + cols.unit + GAP;
    for (x, text) in [(x_label, "Parameter"), (x_control, "Wert"), (x_extra, "Standard")] {
        ui.painter().text(pos2(x + 4.0, rect.center().y), egui::Align2::LEFT_CENTER, text, font.clone(), p.muted);
    }
    for (i, (start, w)) in [(x_label, cols.label), (x_control, cols.control)].into_iter().enumerate() {
        let edge = start + w + GAP / 2.0;
        let grip = Rect::from_x_y_ranges(edge - 3.0..=edge + 3.0, rect.y_range());
        let r = ui
            .interact(grip, Id::unique(("parameterspalte", i)), Sense::click_and_drag())
            .on_hover_text("Ziehen, um die Spaltenbreite zu ändern. Doppelklick: selbsttätig.");
        let hot = r.hovered() || r.dragged();
        if hot {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        ui.painter().vline(edge, rect.top() + 6.0..=rect.bottom() - 6.0, Stroke::new(1.0, if hot { p.accent } else { p.line_strong }));
        if r.dragged() {
            prefs.param_columns[i] = Some((w + r.drag_delta().x).max(110.0).round());
        }
        if r.double_clicked() {
            prefs.param_columns[i] = None;
        }
    }
    ui.allocate_rect(rect, Sense::hover());
}

/// Ein Streifen ueber die ganze Breite: Ueberschrift, Hinweis oder Abstand.
fn full_row(ui: &mut Ui, width: f32, fill: Option<Color32>, line: bool, margin_top: f32, add: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    ui.add_space(margin_top);
    let top = ui.cursor().min;
    let background = ui.painter().add(Shape::Noop);
    let inner = Rect::from_min_size(top + vec2(10.0, 6.0), vec2(width - 20.0, 2000.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
    add(&mut child);
    let rect = Rect::from_min_size(top, vec2(width, child.min_rect().height() + 12.0));
    if let Some(fill) = fill {
        ui.painter().set(background, Shape::rect_filled(rect, 0.0, fill));
    }
    if line {
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line));
    }
    ui.allocate_rect(rect, Sense::hover());
}

#[allow(clippy::too_many_arguments)]
fn rows(ui: &mut Ui, list: &[ViewNode], only_changed: bool, editable: bool, cols: &Columns, width: f32, change: &mut Option<(String, String)>, first: bool) {
    let p = pal(ui);
    for (index, n) in visible(list, only_changed).into_iter().enumerate() {
        let first_item = first && index == 0;
        match n {
            ViewNode::Param(param) if param.control == "none" => {
                // Hinweistext des Katalogs ohne Wert; ohne Text bleibt nur der Abstand.
                if param.label.is_empty() {
                    ui.add_space(10.0);
                } else {
                    full_row(ui, width, None, true, 0.0, |ui| {
                        ui.add(egui::Label::new(RichText::new(&param.label).size(13.0).color(p.muted)).wrap());
                    });
                }
            }
            ViewNode::Param(param) => {
                if let Some(c) = param_row(ui, param, editable, cols, width) {
                    *change = Some(c);
                }
            }
            ViewNode::Separator { text, ui_hint } => {
                let t = text.trim();
                if t.is_empty() {
                    ui.add_space(10.0);
                } else if ui_hint.as_deref() == Some("Headline") || (ui_hint.is_none() && t.chars().count() <= 48) {
                    band(ui, width, t.strip_suffix(':').unwrap_or(t), first_item);
                } else {
                    full_row(ui, width, None, true, 0.0, |ui| {
                        ui.add(egui::Label::new(RichText::new(text.as_str()).size(13.0).color(p.muted)).wrap());
                    });
                }
            }
            ViewNode::Block { title, children, .. } => {
                if !title.trim().is_empty() {
                    band(ui, width, title.trim(), first_item);
                }
                rows(ui, children, only_changed, editable, cols, width, change, false);
            }
            ViewNode::Channel { children, .. } => rows(ui, children, only_changed, editable, cols, width, change, false),
        }
    }
}

fn band(ui: &mut Ui, width: f32, text: &str, first: bool) {
    let p = pal(ui);
    full_row(ui, width, Some(p.band), true, if first { 0.0 } else { 14.0 }, |ui| {
        ui.label(RichText::new(text).strong());
    });
}

/// Eine Zelle fester Breite in einer Parameterzeile.
fn cell<R>(ui: &mut Ui, w: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(w, 30.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(w);
        add(ui)
    })
    .inner
}

fn param_row(ui: &mut Ui, n: &ParamView, editable: bool, cols: &Columns, width: f32) -> Option<(String, String)> {
    let p = pal(ui);
    // Warum das Feld gesperrt ist; `None`, wenn es sich aendern laesst.
    let locked: Option<&str> = if !editable { Some("") } else { n.lock.as_deref() };
    let mut change = None;
    let mut set = |value: &str| {
        if value != n.raw {
            change = Some((n.id.clone(), value.to_string()));
        }
    };

    let top = ui.cursor().min;
    let background = ui.painter().add(Shape::Noop);
    let mark = ui.painter().add(Shape::Noop);
    let inner = Rect::from_min_size(top + vec2(0.0, 4.0), vec2(width, 2000.0));
    let mut row = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Min)));
    row.spacing_mut().item_spacing = vec2(GAP, 4.0);
    row.set_min_height(32.0);
    row.add_space(MARK + 6.0);
    cell(&mut row, cols.label, |ui| {
        ui.add_space(TEXT_TOP);
        let label = if n.label.is_empty() { "(ohne Bezeichnung)" } else { &n.label };
        ui.add(egui::Label::new(label).wrap()).on_hover_text(&n.id);
    });
    cell(&mut row, cols.control, |ui| {
        let on = n.value == "1";
        match locked {
            Some(why) => {
                // Nur Anzeige: Katalogprodukt oder gesperrter Wert.
                let r = if n.control == "checkbox" {
                    ui.horizontal(|ui| {
                        check_box(ui, on, false);
                        ui.label(RichText::new(if on { "aktiv" } else { "nicht aktiv" }).color(if on { p.text } else { p.muted }));
                    })
                    .response
                } else if is_switch(n) {
                    segmented(ui, n, false).1
                } else {
                    field(ui, &n.value, n.control == "choice", editable)
                };
                if !why.is_empty() {
                    r.on_hover_text(why);
                }
            }
            None if n.control == "checkbox" => {
                let on = n.raw == "1";
                ui.horizontal(|ui| {
                    if check_box(ui, on, true).clicked() {
                        set(if on { "0" } else { "1" });
                    }
                    ui.label(RichText::new(if on { "aktiv" } else { "nicht aktiv" }).color(if on { p.text } else { p.muted }));
                });
            }
            None if is_switch(n) => {
                if let (Some(i), _) = segmented(ui, n, true) {
                    set(&n.option_values[i]);
                }
            }
            None if n.control == "choice" => {
                let shown = n.selected.map(|i| n.options[i].as_str()).unwrap_or(n.value.as_str());
                let mut picked = None;
                egui::ComboBox::from_id_salt(("auswahl", &n.id)).selected_text(shown).width(ui.available_width()).show_ui(ui, |ui| {
                    for (i, option) in n.options.iter().enumerate() {
                        if ui.selectable_label(n.selected == Some(i), option).clicked() {
                            picked = Some(i);
                        }
                    }
                });
                if let Some(i) = picked {
                    set(&n.option_values[i]);
                }
            }
            None if n.control == "number" || n.control == "text" => {
                if let Some(value) = input(ui, n) {
                    set(&value);
                }
            }
            None => {
                field(ui, &n.value, false, true).on_hover_text("Für diese Art von Wert gibt es noch kein Eingabefeld.");
            }
        }
    });
    cell(&mut row, cols.unit, |ui| {
        ui.add_space(TEXT_TOP);
        if n.control != "choice" && n.control != "checkbox"
            && let Some(s) = &n.suffix
        {
            ui.label(RichText::new(s).color(p.muted));
        }
    });
    // Standardwert und Marken. Passen die Marken nicht mehr neben den Standardwert, stehen sie
    // darunter; ein Rahmen laesst sich nicht stueckweise umbrechen.
    let mut tags: Vec<(&str, &str)> = Vec::new();
    if editable && let Some(lock) = &n.lock {
        tags.push(("gesperrt", lock));
    }
    if n.project_only {
        tags.push((
            "nur im Projekt",
            "Dieser Wert steht nur im Projekt und nicht im Gerät. Bei eingelesenen Geräten ist er aus dem Speicherinhalt erschlossen.",
        ));
    }
    let painter = row.painter().clone();
    let measure = |t: &str| painter.layout_no_wrap(t.to_string(), FontId::proportional(12.5), p.muted).size().x;
    let first = if n.changed { measure(&format!("Standard: {}", standard(n))) + 40.0 } else { 0.0 };
    let tags_width: f32 = tags.iter().map(|(t, _)| measure(t) + 24.0).sum();
    let rest = row.available_width().max(120.0);
    let below = n.changed && !tags.is_empty() && first + tags_width > rest;
    row.allocate_ui_with_layout(vec2(rest, 30.0), Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 4.0);
        let tag_row = |ui: &mut Ui| {
            for (text, tip) in &tags {
                tag(ui, text).on_hover_text(*tip);
            }
        };
        ui.horizontal(|ui| {
            ui.set_min_height(30.0);
            if n.changed {
                // Ein langer Standardwert bricht um, damit der Knopf daneben sichtbar bleibt.
                let text = RichText::new(format!("Standard: {}", standard(n))).size(12.5).color(p.muted);
                let needed = measure(text.text()) + 2.0;
                if needed + 34.0 <= rest {
                    ui.label(text);
                } else {
                    ui.allocate_ui_with_layout(vec2((rest - 34.0).max(60.0), 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.add(egui::Label::new(text).wrap());
                    });
                }
                if locked.is_none() {
                    let r = ui
                        .add(egui::Button::new(crate::widgets::icon_image("reset", 15.0, p.muted)).frame_when_inactive(false))
                        .on_hover_text("Auf den Standardwert zurücksetzen");
                    if r.clicked() {
                        set(&n.default_raw);
                    }
                }
            }
            if !below {
                tag_row(ui);
            }
        });
        if below {
            ui.horizontal(tag_row);
        }
    });
    let height = row.min_rect().height().max(32.0) + 8.0;
    let rect = Rect::from_min_size(top, vec2(width, height));
    let response = ui.allocate_rect(rect, Sense::hover());
    if response.contains_pointer() {
        ui.painter().set(background, Shape::rect_filled(rect, 0.0, p.hover));
    }
    if n.changed {
        let m = Rect::from_min_size(top + vec2(0.0, 3.0), vec2(MARK, height - 6.0));
        ui.painter().set(mark, Shape::rect_filled(m, CornerRadius::same(2), p.changed));
    }
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line));
    change
}

/// Anzeigefeld (nur lesen).
fn field(ui: &mut Ui, text: &str, choice: bool, locked: bool) -> egui::Response {
    let p = pal(ui);
    egui::Frame::new()
        .fill(if locked { p.band } else { p.field })
        .stroke(Stroke::new(1.0, p.line_strong))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let color = if locked { p.muted } else { p.text };
                ui.add(egui::Label::new(RichText::new(if text.is_empty() { " " } else { text }).color(color)).wrap());
                if choice {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| crate::widgets::icon_colored(ui, "down", 14.0, p.muted));
                }
            });
        })
        .response
}

/// Kaestchen mit Haken.
fn check_box(ui: &mut Ui, on: bool, enabled: bool) -> egui::Response {
    let p = pal(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(18.0, 18.0), if enabled { Sense::click() } else { Sense::hover() });
    let (fill, stroke) = if on { (p.accent, p.accent) } else { (p.field, if r.hovered() && enabled { p.muted } else { p.line_strong }) };
    ui.painter().rect(rect, CornerRadius::same(3), fill, Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
    if on {
        crate::widgets::icon_image("check", 14.0, Color32::WHITE).paint_at(ui, rect.shrink(2.0));
    }
    if enabled {
        r.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        r
    }
}

/// Umschalter mit zwei Moeglichkeiten. Liefert die angeklickte.
fn segmented(ui: &mut Ui, n: &ParamView, enabled: bool) -> (Option<usize>, egui::Response) {
    let p = pal(ui);
    let mut picked = None;
    let response = egui::Frame::new()
        .fill(p.band)
        .stroke(Stroke::new(1.0, p.line_strong))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(1))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (i, option) in n.options.iter().enumerate() {
                    let on = n.selected == Some(i);
                    let text = RichText::new(option).color(if on { p.accent_text } else { p.muted });
                    let text = if on { text.strong() } else { text };
                    let mut b = egui::Button::new(text).min_size(vec2(64.0, 26.0)).frame_when_inactive(on);
                    if on {
                        b = b.fill(p.accent_soft).stroke(Stroke::new(1.0, p.accent));
                    }
                    let r = ui.add_enabled_ui(enabled, |ui| ui.add(b)).inner;
                    if r.clicked() {
                        picked = Some(i);
                    }
                }
            });
        })
        .response;
    (picked, response)
}

fn tag(ui: &mut Ui, text: &str) -> egui::Response {
    let p = pal(ui);
    egui::Frame::new()
        .stroke(Stroke::new(1.0, p.line_strong))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(6, 0))
        .show(ui, |ui| ui.add(egui::Label::new(RichText::new(text).size(12.5).color(p.muted)).extend()))
        .response
        .on_hover_cursor(CursorIcon::Help)
}

/// Eingabe in ein Zahlen- oder Textfeld. Uebernommen wird mit der Eingabetaste oder beim
/// Verlassen; Escape verwirft. Wird der Wert abgelehnt, zeigt das Feld wieder den geltenden Wert.
fn input(ui: &mut Ui, n: &ParamView) -> Option<String> {
    let id = Id::unique(("eingabe", &n.id));
    let focused = ui.memory(|m| m.has_focus(id));
    let mut text: String = if focused { ui.data(|d| d.get_temp(id)).unwrap_or_else(|| n.raw.clone()) } else { n.raw.clone() };
    let mut edit = TextEdit::singleline(&mut text).id(id).desired_width(ui.available_width()).margin(Margin::symmetric(10, 5));
    if n.control == "text"
        && let Some(max) = n.max_length
    {
        edit = edit.char_limit(max as usize);
    }
    let r = ui.add(edit);
    let tip = range(n);
    let r = if tip.is_empty() { r } else { r.on_hover_text(tip) };
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            return None;
        }
        let value = if n.control == "number" { text.trim().replace(',', ".") } else { text };
        return (value != n.raw).then_some(value);
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(id: &str, label: &str, control: &'static str, changed: bool) -> ViewNode {
        ViewNode::Param(ParamView {
            ref_idx: 0,
            id: id.into(),
            label: label.into(),
            control,
            value: String::new(),
            options: vec![],
            option_values: vec![],
            selected: None,
            raw: String::new(),
            default_raw: String::new(),
            min: None,
            max: None,
            max_length: None,
            lock: None,
            default: String::new(),
            suffix: None,
            read_only: false,
            changed,
            project_only: false,
        })
    }

    fn block(id: &str, title: &str, inline: bool, children: Vec<ViewNode>) -> ViewNode {
        ViewNode::Block { id: id.into(), title: title.into(), inline, children }
    }

    #[test]
    fn seiten_aus_dem_baum() {
        let nodes = vec![
            // Lose Parameter vor der ersten Seite landen auf "Allgemein" ganz vorn.
            param("p0", "Lose", "number", true),
            ViewNode::Channel {
                id: "ch".into(),
                title: "Kanal A".into(),
                children: vec![
                    block("b1", "Grundeinstellung", false, vec![param("p1", "Zeit", "number", true), param("h", "Hinweis", "none", false)]),
                    // Fuehrende Leerzeichen ruecken eine Unterseite ein.
                    block("b2", "    Erweitert", false, vec![block("g", "Gruppe", true, vec![param("p2", "Wert", "number", false)])]),
                    // Dieselbe Kennung ein zweites Mal bekommt eine laufende Nummer.
                    block("b1", "Grundeinstellung", false, vec![param("p3", "Zeit", "number", false)]),
                ],
            },
        ];
        let pages = build_pages(&nodes);
        let keys: Vec<(&str, &str, usize, bool)> = pages.iter().map(|p| (p.key.as_str(), p.title.as_str(), p.depth, p.heading)).collect();
        assert_eq!(
            keys,
            vec![
                ("allgemein", "Allgemein", 0, false),
                ("ch", "Kanal A", 0, true),
                ("b1", "Grundeinstellung", 1, false),
                ("b2", "Erweitert", 2, false),
                ("b1 #2", "Grundeinstellung", 1, false),
            ]
        );
        // Geaenderte Parameter je Seite; Hinweise ohne Wert zaehlen nicht als Parameter.
        assert_eq!(pages.iter().map(|p| p.changed_count).collect::<Vec<_>>(), vec![1, 0, 1, 0, 0]);
        assert_eq!(count_params(&nodes), (4, 2));
        // Die eingebettete Gruppe bleibt auf ihrer Seite.
        assert!(matches!(&pages[3].items[0], ViewNode::Block { inline: true, .. }));
    }

    #[test]
    fn umschalter_nur_fuer_zwei_kurze_moeglichkeiten() {
        let with = |options: &[&str]| {
            let ViewNode::Param(mut p) = param("p", "x", "choice", false) else { unreachable!() };
            p.options = options.iter().map(|o| o.to_string()).collect();
            p
        };
        assert!(is_switch(&with(&["aus", "ein"])));
        assert!(!is_switch(&with(&["aus", "ein", "auto"])));
        assert!(!is_switch(&with(&["", "ein"])));
        assert!(!is_switch(&with(&["nur bei steigender Flanke", "immer"])));
    }
}

//! Seitenleiste: Topologie, Gebaeude, Gruppenadressen und Katalog als uebereinander liegende
//! Bereiche, jeder mit eigenem Rollbalken, einklappbar und in der Hoehe ziehbar. Dazu die Suche.

use std::collections::HashMap;

use egui::text::{LayoutJob, TextWrapping};
use egui::{Align2, FontId, Id, Key, Rect, Sense, Stroke, TextEdit, Ui, UiBuilder, pos2, vec2};
use twistedgreen_api::CatalogView;
use twistedgreen_api::project::{DeviceItem, GroupItem, ProjectOverview, RangeView, SpaceView};
use twistedgreen_kern::library::CatalogProduct;

use crate::prefs::{Prefs, default_weights};
use crate::theme::pal;
use crate::widgets::{icon_image, splitter};

#[derive(Debug, Clone)]
pub enum Target {
    Device(DeviceItem),
    Group(GroupItem),
    Product { product: CatalogProduct, manufacturer: String },
}

impl Target {
    pub fn key(&self) -> String {
        match self {
            Target::Device(d) => format!("d:{}", d.id),
            Target::Group(g) => format!("g:{}", g.address),
            Target::Product { product, .. } => format!("p:{}", product.applications.first().map(String::as_str).unwrap_or("")),
        }
    }
}

/// Was sich an einem Knoten umbenennen laesst.
#[derive(Debug, Clone)]
pub enum Rename {
    Device(String),
    Group(u16),
    Range { start: u16, end: u16 },
    Area(u32),
    Line { area: u32, line: u32 },
}

pub struct TreeNode {
    key: String,
    label: String,
    icon: &'static str,
    /// Kleiner Zusatz rechts, z. B. Adresse oder Anzahl.
    hint: Option<String>,
    /// Abgeschwaecht dargestellt, z. B. Geraete ohne Katalog.
    faint: bool,
    /// Mit einem Punkt gekennzeichnet; der Text erklaert, warum.
    mark: Option<&'static str>,
    children: Option<Vec<TreeNode>>,
    target: Option<Target>,
    /// Umbenennbar: was geaendert wird und der Name ohne Zusaetze wie die Adresse.
    rename: Option<Rename>,
    name: String,
}

impl TreeNode {
    fn leaf(key: String, label: String, icon: &'static str) -> Self {
        TreeNode { key, label, icon, hint: None, faint: false, mark: None, children: None, target: None, rename: None, name: String::new() }
    }

    fn branch(key: String, label: String, icon: &'static str, children: Vec<TreeNode>) -> Self {
        TreeNode { children: Some(children), ..TreeNode::leaf(key, label, icon) }
    }
}

fn device_node(d: &DeviceItem) -> TreeNode {
    TreeNode {
        hint: Some(d.address.clone().unwrap_or_else(|| "–".into())),
        faint: !d.known,
        mark: (d.read_from_device && d.modified).then_some("Seit dem Einlesen geändert, noch nicht im Gerät"),
        target: Some(Target::Device(d.clone())),
        rename: Some(Rename::Device(d.id.clone())),
        name: d.name.clone(),
        ..TreeNode::leaf(format!("d:{}", d.id), if d.name.is_empty() { "(ohne Namen)".into() } else { d.name.clone() }, "device")
    }
}

fn topology(p: &ProjectOverview) -> TreeNode {
    let mut children: Vec<TreeNode> = p
        .areas
        .iter()
        .map(|a| TreeNode {
            rename: Some(Rename::Area(a.address)),
            name: a.name.clone(),
            ..TreeNode::branch(
                format!("top/{}", a.address),
                if a.name.is_empty() { format!("Bereich {}", a.address) } else { format!("{} {}", a.address, a.name) },
                "area",
                a.lines
                    .iter()
                    .map(|l| TreeNode {
                        rename: Some(Rename::Line { area: a.address, line: l.address }),
                        name: l.name.clone(),
                        hint: Some(l.devices.len().to_string()),
                        ..TreeNode::branch(
                            format!("top/{}/{}", a.address, l.address),
                            if l.name.is_empty() {
                                format!("Linie {}.{}", a.address, l.address)
                            } else {
                                format!("{}.{} {}", a.address, l.address, l.name)
                            },
                            "line",
                            l.devices.iter().map(device_node).collect(),
                        )
                    })
                    .collect(),
            )
        })
        .collect();
    if !p.unassigned.is_empty() {
        children.push(TreeNode {
            hint: Some(p.unassigned.len().to_string()),
            ..TreeNode::branch("top/ohne".into(), "Ohne Adresse".into(), "folder", p.unassigned.iter().map(device_node).collect())
        });
    }
    TreeNode { hint: Some(p.device_count.to_string()), ..TreeNode::branch("topologie".into(), "Topologie".into(), "topology", children) }
}

fn space_icon(kind: &str) -> &'static str {
    match kind {
        "Building" | "BuildingPart" => "home",
        "Floor" => "area",
        "DistributionBoard" => "list",
        _ => "folder",
    }
}

fn space_nodes(spaces: &[SpaceView], path: &str) -> Vec<TreeNode> {
    spaces
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let key = format!("{path}/{i}");
            let mut children = space_nodes(&s.spaces, &key);
            children.extend(s.devices.iter().map(|d| TreeNode { key: format!("{key}/d:{}", d.id), ..device_node(d) }));
            TreeNode::branch(key, if s.name.is_empty() { "(ohne Namen)".into() } else { s.name.clone() }, space_icon(&s.kind), children)
        })
        .collect()
}

fn group_node(g: &GroupItem) -> TreeNode {
    TreeNode {
        hint: Some(g.uses.to_string()),
        faint: g.uses == 0,
        target: Some(Target::Group(g.clone())),
        rename: Some(Rename::Group(g.address)),
        name: g.name.clone(),
        ..TreeNode::leaf(format!("g:{}", g.address), if g.name.is_empty() { g.text.clone() } else { format!("{}  {}", g.text, g.name) }, "group")
    }
}

fn range_nodes(ranges: &[RangeView], path: &str) -> Vec<TreeNode> {
    ranges
        .iter()
        .map(|r| {
            let key = format!("{path}/{}", r.start);
            let mut children = range_nodes(&r.ranges, &key);
            children.extend(r.addresses.iter().map(group_node));
            TreeNode {
                rename: Some(Rename::Range { start: r.start, end: r.end }),
                name: r.name.clone(),
                ..TreeNode::branch(key, if r.name.is_empty() { format!("{}–{}", r.start, r.end) } else { r.name.clone() }, "folder", children)
            }
        })
        .collect()
}

fn product_node(key: String, label: String, p: &CatalogProduct, manufacturer: &str) -> TreeNode {
    TreeNode {
        hint: Some(p.order_number.clone()),
        target: Some(Target::Product { product: p.clone(), manufacturer: manufacturer.to_string() }),
        ..TreeNode::leaf(key, label, "product")
    }
}

fn catalog_tree(catalog: Option<&CatalogView>, loading: bool) -> TreeNode {
    let Some(catalog) = catalog else {
        return TreeNode::branch(
            "katalog".into(),
            "Katalog".into(),
            "catalog",
            vec![TreeNode::leaf("katalog/leer".into(), if loading { "wird gelesen …" } else { "noch nicht geladen" }.into(), "info")],
        );
    };
    let mut total = 0;
    let mut makers = Vec::new();
    for m in &catalog.manufacturers {
        total += m.products.len();
        let mut maker = TreeNode {
            hint: Some(m.products.len().to_string()),
            ..TreeNode::branch(format!("kat/{}", m.id), m.name.clone(), "folder", Vec::new())
        };
        for p in &m.products {
            let mut node = &mut maker;
            for name in &p.sections {
                let children = node.children.as_mut().unwrap();
                let index = match children.iter().position(|c| c.children.is_some() && c.label == *name) {
                    Some(i) => i,
                    None => {
                        let key = format!("{}/{name}", node.key);
                        let children = node.children.as_mut().unwrap();
                        children.push(TreeNode::branch(key, name.clone(), "folder", Vec::new()));
                        children.len() - 1
                    }
                };
                node = &mut node.children.as_mut().unwrap()[index];
            }
            let key = format!("{}/p:{}:{}", node.key, p.applications.first().map(String::as_str).unwrap_or(""), p.order_number);
            let label = if p.name.is_empty() { p.order_number.clone() } else { p.name.clone() };
            node.children.as_mut().unwrap().push(product_node(key, label, p, &m.name));
        }
        makers.push(maker);
    }
    TreeNode { hint: Some(total.to_string()), ..TreeNode::branch("katalog".into(), "Katalog".into(), "catalog", makers) }
}

/// Die Bereiche der Seitenleiste. Ohne Projekt bleibt nur der Katalog.
fn build_tree(project: Option<&ProjectOverview>, catalog: Option<&CatalogView>, catalog_loading: bool) -> Vec<TreeNode> {
    let mut out = Vec::new();
    if let Some(p) = project {
        out.push(topology(p));
        if !p.spaces.is_empty() {
            out.push(TreeNode::branch("gebaeude".into(), "Gebäude".into(), "home", space_nodes(&p.spaces, "geb")));
        }
        out.push(TreeNode {
            hint: Some(p.group_address_count.to_string()),
            ..TreeNode::branch("gruppenadressen".into(), "Gruppenadressen".into(), "groups", range_nodes(&p.group_ranges, "ga"))
        });
    }
    out.push(catalog_tree(catalog, catalog_loading));
    out
}

/// Alle Geraete des Projekts.
pub fn all_devices(p: &ProjectOverview) -> impl Iterator<Item = &DeviceItem> {
    p.areas.iter().flat_map(|a| a.lines.iter().flat_map(|l| l.devices.iter())).chain(p.unassigned.iter())
}

/// Alle Gruppenadressen des Projekts.
pub fn all_groups(p: &ProjectOverview) -> Vec<&GroupItem> {
    fn walk<'a>(ranges: &'a [RangeView], out: &mut Vec<&'a GroupItem>) {
        for r in ranges {
            out.extend(r.addresses.iter());
            walk(&r.ranges, out);
        }
    }
    let mut out = Vec::new();
    walk(&p.group_ranges, &mut out);
    out
}

/// Treffer der Suche als flache Liste.
fn search(query: &str, project: Option<&ProjectOverview>, catalog: Option<&CatalogView>) -> Vec<TreeNode> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    if q.is_empty() {
        return out;
    }
    if let Some(p) = project {
        for d in all_devices(p) {
            if d.address.as_deref().unwrap_or("").starts_with(&q) || d.name.to_lowercase().contains(&q) {
                out.push(device_node(d));
            }
        }
        for g in all_groups(p) {
            if g.text.starts_with(&q) || g.name.to_lowercase().contains(&q) {
                out.push(group_node(g));
            }
        }
    }
    if let Some(catalog) = catalog
        && q.chars().count() >= 2
    {
        let mut n = 0;
        for m in &catalog.manufacturers {
            let by_maker = m.name.to_lowercase().contains(&q);
            for p in &m.products {
                if by_maker
                    || p.name.to_lowercase().contains(&q)
                    || p.order_number.to_lowercase().contains(&q)
                    || p.description.as_deref().unwrap_or("").to_lowercase().contains(&q)
                {
                    let key = format!("s/p:{}:{}:{n}", p.applications.first().map(String::as_str).unwrap_or(""), p.order_number);
                    let name = if p.name.is_empty() { &p.order_number } else { &p.name };
                    out.push(product_node(key, format!("{name} · {}", m.name), p, &m.name));
                    n += 1;
                    if n >= 200 {
                        return out;
                    }
                }
            }
        }
    }
    out
}

/// Was in der Seitenleiste geschehen ist.
pub enum TreeEvent {
    Select(Target),
    /// Der Katalog wird erst gelesen, wenn ihn jemand aufklappt oder danach sucht.
    Catalog,
    Rename(Rename, String),
}

const MIN_SECTION: f32 = 72.0;
const ROW: f32 = 22.0;
const HEAD: f32 = 26.0;
const SPLIT: f32 = 7.0;

#[derive(Default)]
pub struct Sidebar {
    pub query: String,
    open: HashMap<String, bool>,
    /// Umbenennen an Ort und Stelle: Schluessel des Knotens, Entwurf, gerade begonnen.
    editing: Option<(String, String, bool)>,
    sections: Vec<TreeNode>,
    hits: Vec<TreeNode>,
    hits_for: Option<String>,
    stale: bool,
}

impl Sidebar {
    /// Nach Aenderungen an Projekt oder Katalog neu aufbauen.
    pub fn invalidate(&mut self) {
        self.stale = true;
    }

    /// Bereiche und Linien sind von Anfang an aufgeklappt, alles andere zu.
    fn is_open(&self, key: &str) -> bool {
        self.open.get(key).copied().unwrap_or_else(|| key.starts_with("top/") || key.starts_with("geb/"))
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        prefs: &mut Prefs,
        project: Option<&ProjectOverview>,
        catalog: Option<&CatalogView>,
        catalog_loading: bool,
        selected: Option<&str>,
    ) -> Vec<TreeEvent> {
        let mut events = Vec::new();
        if self.stale || self.sections.is_empty() {
            self.sections = build_tree(project, catalog, catalog_loading);
            self.hits_for = None;
            self.stale = false;
        }
        let p = pal(ui);

        // Kopf: Name des Projekts
        let head = match project {
            Some(pr) => format!("{}{}", pr.name, if pr.dirty { " *" } else { "" }),
            None => "Kein Projekt".into(),
        };
        egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 12, top: 10, bottom: 6 }).show(ui, |ui| {
            let r = ui.add(egui::Label::new(egui::RichText::new(head).strong().size(15.0)).truncate());
            if let Some(path) = project.and_then(|pr| pr.path.as_deref()) {
                r.on_hover_text(path);
            }
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(p.field)
                .stroke(Stroke::new(1.0, p.line_strong))
                .corner_radius(5)
                .inner_margin(egui::Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(icon_image("search", 15.0, p.muted));
                        let r = ui.add(
                            TextEdit::singleline(&mut self.query)
                                .hint_text("Gerät, Adresse, Name oder Produkt suchen …")
                                .frame(egui::Frame::NONE)
                                .desired_width(f32::INFINITY),
                        );
                        if r.changed() && self.query.trim().chars().count() >= 2 {
                            events.push(TreeEvent::Catalog);
                        }
                    });
                });
        });
        ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, p.line));

        if !self.query.trim().is_empty() {
            if self.hits_for.as_deref() != Some(self.query.as_str()) {
                self.hits = search(&self.query, project, catalog);
                self.hits_for = Some(self.query.clone());
            }
            let hits = std::mem::take(&mut self.hits);
            let rows: Vec<(&TreeNode, usize)> = hits.iter().map(|h| (h, 0)).collect();
            egui::ScrollArea::vertical().id_salt("treffer").auto_shrink([false, false]).show(ui, |ui| {
                self.rows(ui, &rows, selected, &mut events);
                ui.add_space(6.0);
                let note = if hits.is_empty() {
                    Some(if catalog_loading { "Katalog wird gelesen …" } else { "Nichts gefunden." })
                } else if hits.len() >= 200 {
                    Some("Es werden die ersten Treffer gezeigt.")
                } else {
                    None
                };
                if let Some(note) = note {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(note).color(p.muted));
                    });
                }
            });
            self.hits = hits;
            return events;
        }

        // Bereiche untereinander: zugeklappte nur mit Kopf, aufgeklappte teilen sich den Platz
        // nach ihren Anteilen.
        let sections = std::mem::take(&mut self.sections);
        let closed_now = prefs.closed.clone();
        let is_closed = |key: &str| closed_now.get(key).copied().unwrap_or(false);
        let open_keys: Vec<&str> = sections.iter().filter(|s| !is_closed(&s.key)).map(|s| s.key.as_str()).collect();
        let total = ui.available_height();
        let splits = open_keys.len().saturating_sub(1) as f32 * SPLIT;
        let body_total = (total - sections.len() as f32 * HEAD - splits).max(0.0);
        let weight = |key: &str| prefs.weights.get(key).copied().unwrap_or(2.0).max(0.01);
        let weight_sum: f32 = open_keys.iter().map(|k| weight(k)).sum();
        let heights: HashMap<String, f32> = open_keys
            .iter()
            .map(|k| (k.to_string(), (body_total * weight(k) / weight_sum.max(0.01)).max(MIN_SECTION.min(body_total))))
            .collect();

        let width = ui.available_width();
        for (i, section) in sections.iter().enumerate() {
            let closed = is_closed(&section.key);
            // Kopf des Bereichs
            let (rect, r) = ui.allocate_exact_size(vec2(width, HEAD), Sense::click());
            ui.painter().rect_filled(rect, 0.0, if r.hovered() { p.hover } else { p.panel_2 });
            ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line));
            let mut x = rect.left() + 8.0;
            icon_image(if closed { "right" } else { "down" }, 13.0, p.muted).paint_at(ui, Rect::from_center_size(pos2(x + 6.5, rect.center().y), vec2(13.0, 13.0)));
            x += 18.0;
            icon_image(section.icon, 16.0, p.text).paint_at(ui, Rect::from_center_size(pos2(x + 8.0, rect.center().y), vec2(16.0, 16.0)));
            x += 22.0;
            ui.painter().text(pos2(x, rect.center().y), Align2::LEFT_CENTER, &section.label, FontId::proportional(13.5), p.text);
            if let Some(hint) = &section.hint {
                ui.painter().text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, hint, FontId::proportional(12.0), p.muted);
            }
            if r.clicked() {
                let now_closed = !closed;
                prefs.closed.insert(section.key.clone(), now_closed);
                if !now_closed && section.key == "katalog" {
                    events.push(TreeEvent::Catalog);
                }
            }
            if closed {
                continue;
            }
            // Inhalt des Bereichs mit eigenem Rollbalken
            let h = heights.get(&section.key).copied().unwrap_or(MIN_SECTION);
            let mut rows = Vec::new();
            flatten(section.children.as_deref().unwrap_or(&[]), 0, &|k| self.is_open(k), &mut rows);
            let body = Rect::from_min_size(ui.cursor().min, vec2(width, h));
            ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                ui.set_min_height(h);
                egui::ScrollArea::vertical().id_salt(("bereich", &section.key)).auto_shrink([false, false]).max_height(h).show_rows(
                    ui,
                    ROW,
                    rows.len(),
                    |ui, range| {
                        let shown: Vec<(&TreeNode, usize)> = rows[range].to_vec();
                        self.rows(ui, &shown, selected, &mut events);
                    },
                );
            });
            // Trenner zum naechsten aufgeklappten Bereich
            let lower = sections[i + 1..].iter().find(|s| !is_closed(&s.key)).map(|s| s.key.clone());
            if let Some(lower) = lower {
                let rect = Rect::from_min_size(ui.cursor().min, vec2(width, SPLIT));
                let r = splitter(ui, Id::unique(("bereichstrenner", &section.key)), rect, false, &format!("Höhe von {}", section.label));
                ui.allocate_rect(rect, Sense::hover());
                if r.drag_started() {
                    // Ab jetzt in Pixeln rechnen: die Hoehen, die gerade zu sehen sind.
                    for (k, v) in &heights {
                        prefs.weights.insert(k.clone(), *v);
                    }
                }
                if r.dragged() {
                    let upper_h = prefs.weights.get(&section.key).copied().unwrap_or(h);
                    let lower_h = prefs.weights.get(&lower).copied().unwrap_or(MIN_SECTION);
                    let both = upper_h + lower_h;
                    let a = (upper_h + r.drag_delta().y).clamp(MIN_SECTION, (both - MIN_SECTION).max(MIN_SECTION));
                    prefs.weights.insert(section.key.clone(), a);
                    prefs.weights.insert(lower, both - a);
                }
                if r.double_clicked() {
                    prefs.weights = default_weights();
                }
            }
        }
        self.sections = sections;
        events
    }

    /// Zeichnet Zeilen des Baums (gleich hoch, damit nur die sichtbaren gezeichnet werden).
    fn rows(&mut self, ui: &mut Ui, rows: &[(&TreeNode, usize)], selected: Option<&str>, events: &mut Vec<TreeEvent>) {
        let p = pal(ui);
        let width = ui.available_width();
        for (node, depth) in rows {
            let (rect, response) = ui.allocate_exact_size(vec2(width, ROW), Sense::click());
            let indent = 6.0 + *depth as f32 * 12.0;
            let mut x = rect.left() + indent;

            // Umbenennen an Ort und Stelle
            if let Some((key, draft, fresh)) = &mut self.editing
                && *key == node.key
            {
                x += 16.0;
                icon_image(node.icon, 16.0, p.text).paint_at(ui, Rect::from_center_size(pos2(x + 8.0, rect.center().y), vec2(16.0, 16.0)));
                x += 22.0;
                let field = Rect::from_min_max(pos2(x, rect.top() + 1.0), pos2(rect.right() - 6.0, rect.bottom() - 1.0));
                let edit_id = Id::unique(("umbenennen", &node.key));
                let r = ui.put(field, TextEdit::singleline(draft).id(edit_id).desired_width(field.width()).margin(egui::Margin::symmetric(4, 1)));
                if *fresh {
                    r.request_focus();
                    if let Some(mut state) = TextEdit::load_state(ui.ctx(), edit_id) {
                        let n = draft.chars().count();
                        state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
                        state.store(ui.ctx(), edit_id);
                    }
                    *fresh = false;
                }
                if r.lost_focus() {
                    let next = draft.trim().to_string();
                    let cancelled = ui.input(|i| i.key_pressed(Key::Escape));
                    if !cancelled && let Some(rename) = &node.rename
                        && next != node.name
                    {
                        events.push(TreeEvent::Rename(rename.clone(), next));
                    }
                    self.editing = None;
                }
                continue;
            }

            let active = node.target.as_ref().is_some_and(|t| selected == Some(t.key().as_str()));
            if active {
                ui.painter().rect_filled(rect, 0.0, p.accent_soft);
                ui.painter().vline(rect.left() + 1.0, rect.y_range(), Stroke::new(3.0, p.accent));
            } else if response.hovered() && (node.children.is_some() || node.target.is_some()) {
                ui.painter().rect_filled(rect, 0.0, p.hover);
            }
            if node.children.is_some() {
                let open = self.is_open(&node.key);
                icon_image(if open { "down" } else { "right" }, 13.0, p.muted).paint_at(ui, Rect::from_center_size(pos2(x + 6.5, rect.center().y), vec2(13.0, 13.0)));
            }
            x += 16.0;
            let color = if node.faint {
                p.faint
            } else if active {
                p.accent_text
            } else {
                p.text
            };
            icon_image(node.icon, 16.0, if node.faint { p.faint } else { p.muted }).paint_at(ui, Rect::from_center_size(pos2(x + 8.0, rect.center().y), vec2(16.0, 16.0)));
            x += 22.0;
            let mut right = rect.right() - 8.0;
            if let Some(hint) = &node.hint {
                let galley = ui.painter().layout_no_wrap(hint.clone(), FontId::proportional(12.0), p.muted);
                right -= galley.size().x;
                ui.painter().galley(pos2(right, rect.center().y - galley.size().y / 2.0), galley, p.muted);
                right -= 8.0;
            }
            if let Some(mark) = node.mark {
                let c = pos2(right - 4.0, rect.center().y);
                ui.painter().circle_filled(c, 4.0, p.changed);
                let dot = Rect::from_center_size(c, vec2(10.0, 10.0));
                ui.interact(dot, Id::unique(("markierung", &node.key)), Sense::hover()).on_hover_text(mark);
                right -= 14.0;
            }
            let mut job = LayoutJob::simple_singleline(node.label.clone(), FontId::proportional(13.5), color);
            job.wrap = TextWrapping::truncate_at_width((right - x).max(10.0));
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, color);

            let response = if node.rename.is_some() {
                response.on_hover_text(format!("{}\nDoppelklick oder F2: umbenennen", node.label))
            } else if node.children.is_none() {
                response.on_hover_text(&node.label)
            } else {
                response
            };
            if response.clicked() {
                if node.children.is_some() {
                    let open = self.is_open(&node.key);
                    self.open.insert(node.key.clone(), !open);
                } else if let Some(t) = &node.target {
                    events.push(TreeEvent::Select(t.clone()));
                }
                response.request_focus();
            }
            let f2 = response.has_focus() && ui.input(|i| i.key_pressed(Key::F2));
            if (response.double_clicked() || f2) && node.rename.is_some() {
                self.editing = Some((node.key.clone(), node.name.clone(), true));
            }
        }
    }
}

fn flatten<'a>(nodes: &'a [TreeNode], depth: usize, is_open: &dyn Fn(&str) -> bool, out: &mut Vec<(&'a TreeNode, usize)>) {
    for n in nodes {
        out.push((n, depth));
        if let Some(children) = &n.children
            && is_open(&n.key)
        {
            flatten(children, depth + 1, is_open, out);
        }
    }
}

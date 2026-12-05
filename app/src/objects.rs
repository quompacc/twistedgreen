//! Tabellen zu einem Geraet: Kommunikationsobjekte, Gruppenadressen, Abgleich mit dem Geraet; dazu
//! die Ansicht einer Gruppenadresse mit allen beteiligten Objekten.

use std::collections::{BTreeSet, HashMap};

use egui::{CornerRadius, Id, Margin, RichText, Stroke, TextEdit, Ui};
use twistedgreen_api::project::{CompareView, GroupAddressEntry};
use twistedgreen_api::{ObjectRow, RemovedLink};

use crate::prefs::Prefs;
use crate::theme::pal;
use crate::widgets::{Table, de_number, editable_text, icon, icon_colored, mono, notice_text, size_text};

/// Namen der Gruppenadressen laut Projekt (Adresse in Textform -> Name).
pub type Names = HashMap<String, String>;

// ---------------------------------------------------------------------------------------------
// Kommunikationsobjekte

#[derive(Default)]
pub struct ObjectFilter {
    pub query: String,
    pub only_linked: bool,
    pub only_changes: bool,
}

pub enum ObjectEvent {
    /// Sprung zur Uebersicht einer Gruppenadresse.
    Group(String),
    /// Verknuepfungen aendern (nur bei Geraeten im Projekt).
    Add(ObjectRow),
    Unlink(u32, String),
    Sending(u32, String),
    /// Alle Vorschlaege des Geraets zum Uebernehmen anbieten.
    Suggestions,
}

/// Vergleich mit dem eingelesenen Geraet: was neu dazukommt, wer neu sendet.
fn mark(o: &ObjectRow, g: &str, i: usize) -> Option<&'static str> {
    let dev = o.device_addresses.as_ref()?;
    if !dev.iter().any(|d| d == g) {
        return Some("neu");
    }
    if i == 0 && dev.first().map(String::as_str) != Some(g) {
        return Some("wird sendend");
    }
    None
}

fn mark_help(m: &str) -> &'static str {
    match m {
        "neu" => "Steht nur im Projekt; kommt erst beim Programmieren ins Gerät.",
        _ => "Im Gerät schon verknüpft, aber nicht sendend; wird beim Programmieren die sendende Adresse.",
    }
}

/// Heute im Geraet verknuepft, im Projekt nicht mehr.
fn gone(o: &ObjectRow) -> Vec<&String> {
    o.device_addresses.iter().flatten().filter(|g| !o.group_addresses.contains(g)).collect()
}

fn differs(o: &ObjectRow) -> bool {
    o.device_addresses.is_some() && (!gone(o).is_empty() || o.group_addresses.iter().enumerate().any(|(i, g)| mark(o, g, i).is_some()))
}

const FLAGS: [(&str, &str); 6] = [
    ("K", "Kommunikation: Objekt nimmt am Busverkehr teil"),
    ("L", "Lesen: Wert kann vom Bus abgefragt werden"),
    ("S", "Schreiben: Wert kann vom Bus gesetzt werden"),
    ("Ü", "Übertragen: Objekt sendet bei Änderung"),
    ("A", "Aktualisieren: Antworten auf Leseanfragen werden übernommen"),
    ("I", "Beim Start den Wert vom Bus lesen"),
];

fn flags(ui: &mut Ui, o: &twistedgreen_kern::view::ObjectView) {
    let p = pal(ui);
    let on = [o.communication, o.read, o.write, o.transmit, o.update, o.read_on_init];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for ((letter, help), on) in FLAGS.iter().zip(on) {
            let (fill, color) = if on { (p.accent_soft, p.accent_text) } else { (egui::Color32::TRANSPARENT, p.faint) };
            egui::Frame::new()
                .fill(fill)
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(4, 0))
                .show(ui, |ui| ui.label(mono(*letter).color(color).strong()))
                .response
                .on_hover_text(*help);
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Chip {
    Sending,
    Listening,
    Gone,
}

/// Eine verknuepfte Gruppenadresse als Marke, mit Name und Aktionen.
fn chip(ui: &mut Ui, kind: Chip, state: Option<&str>, g: &str, names: &Names, tip: &str, actions: impl FnOnce(&mut Ui)) -> bool {
    let p = pal(ui);
    let (fill, line) = match (kind, state.is_some()) {
        (Chip::Gone, _) => (p.panel_2, p.line_strong),
        (_, true) => (p.changed_soft, p.changed),
        (Chip::Sending, false) => (p.accent_soft, p.accent),
        (Chip::Listening, false) => (p.panel, p.line_strong),
    };
    // Rahmen umbrechen nicht von selbst: Passt die Marke nicht mehr in die Zeile, beginnt eine neue.
    let measure = |text: String, font: egui::FontId| ui.painter().layout_no_wrap(text, font, p.text).size().x;
    let mut width = measure(g.to_string(), egui::FontId::monospace(13.0)) + 60.0;
    if let Some(name) = names.get(g) {
        width += measure(format!("  {name}"), egui::FontId::proportional(12.5));
    }
    if let Some(s) = state {
        width += measure(s.to_string(), egui::FontId::proportional(11.5)) + 4.0;
    }
    let line_start = ui.cursor().left() <= ui.max_rect().left() + 1.0;
    if !line_start && width > ui.available_size_before_wrap().x {
        ui.end_row();
    }
    let mut clicked = false;
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, line))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if let Some(s) = state {
                    let color = if kind == Chip::Gone { p.muted } else { p.changed };
                    let r = ui.label(RichText::new(s).size(11.5).color(color).strong());
                    if kind != Chip::Gone {
                        r.on_hover_text(mark_help(s));
                    }
                }
                let mut text = mono(g);
                if kind == Chip::Gone {
                    text = text.strikethrough().color(p.muted);
                }
                let mut job = egui::text::LayoutJob::default();
                text.append_to(&mut job, ui.style(), egui::FontSelection::Default, egui::Align::Center);
                if let Some(name) = names.get(g) {
                    RichText::new(format!("  {name}")).size(12.5).color(p.muted).append_to(&mut job, ui.style(), egui::FontSelection::Default, egui::Align::Center);
                }
                let r = ui.add(egui::Button::new(job).frame_when_inactive(false).small()).on_hover_text(tip);
                clicked = r.clicked();
                actions(ui);
            });
        });
    clicked
}

fn act(ui: &mut Ui, symbol: &str, tip: &str) -> bool {
    let p = pal(ui);
    ui.add(egui::Button::new(crate::widgets::icon_image(symbol, 13.0, p.muted)).frame_when_inactive(false).small()).on_hover_text(tip).clicked()
}

/// Aktive Kommunikationsobjekte eines Geraets. `device`: Geraet im Projekt (mit Verknuepfungen),
/// sonst Katalogprodukt.
pub fn object_table(
    ui: &mut Ui,
    prefs: &mut Prefs,
    filter: &mut ObjectFilter,
    objects: &[ObjectRow],
    removed: &[RemovedLink],
    device: bool,
    names: &Names,
) -> Vec<ObjectEvent> {
    let p = pal(ui);
    let mut events = Vec::new();
    let comparable = objects.iter().any(|o| o.device_addresses.is_some());
    let changed_count = objects.iter().filter(|o| differs(o)).count() + removed.len();
    let suggestion_count: usize = objects.iter().map(|o| o.suggestions.len()).sum();
    let linked_count = objects.iter().filter(|o| !o.group_addresses.is_empty()).count();
    let q = filter.query.trim().to_lowercase();
    let shown: Vec<&ObjectRow> = objects
        .iter()
        .filter(|o| {
            if filter.only_linked && o.group_addresses.is_empty() {
                return false;
            }
            if filter.only_changes && !differs(o) {
                return false;
            }
            q.is_empty()
                || o.object.number.to_string() == q
                || o.object.name.to_lowercase().contains(&q)
                || o.object.function.to_lowercase().contains(&q)
                || o.group_addresses.iter().any(|g| g.starts_with(&q))
        })
        .collect();

    egui::Frame::new().inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut filter.query).hint_text("Objekte durchsuchen").desired_width(240.0));
            if device {
                ui.checkbox(&mut filter.only_linked, "nur verknüpfte");
                if comparable {
                    ui.checkbox(&mut filter.only_changes, format!("nur Änderungen ({changed_count})"))
                        .on_hover_text("Nur Objekte, deren Verknüpfungen sich gegenüber dem eingelesenen Gerät ändern");
                }
            }
            let mut text = format!("{} von {} aktiven Objekten", shown.len(), objects.len());
            if device {
                text.push_str(&format!(", {linked_count} verknüpft"));
            }
            ui.label(RichText::new(text).color(p.muted));
            if device && suggestion_count > 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(format!("Vorschläge übernehmen ({suggestion_count}) …"))
                        .on_hover_text("Adressen, deren Beschreibung eine heutige Adresse der Objekte nennt")
                        .clicked()
                    {
                        events.push(ObjectEvent::Suggestions);
                    }
                });
            }
        });
    });

    let (key, heads, widths): (&str, &[&str], &[f32]) = if device {
        ("objekte-geraet", &["Nr.", "Name", "Funktion", "Länge", "Datenpunkttyp", "Flags", "Gruppenadressen"], &[52.0, 150.0, 160.0, 64.0, 104.0, 124.0])
    } else {
        ("objekte-produkt", &["Nr.", "Name", "Funktion", "Länge", "Datenpunkttyp", "Flags"], &[52.0, 240.0, 240.0, 76.0, 120.0])
    };
    Table::new(key, heads, widths).show(ui, prefs, |body| {
        for o in &shown {
            let unlinked = device && o.group_addresses.is_empty() && !differs(o);
            let ob = &o.object;
            body.row(None, |row| {
                let faint = |ui: &Ui, t: RichText| if unlinked { t.color(pal(ui).muted) } else { t };
                row.cell(|ui| {
                    let t = faint(ui, mono(ob.number.to_string()));
                    ui.label(t);
                });
                row.cell(|ui| {
                    let t = faint(ui, RichText::new(&ob.name));
                    ui.add(egui::Label::new(t).wrap());
                });
                row.cell(|ui| {
                    let t = faint(ui, RichText::new(&ob.function));
                    ui.add(egui::Label::new(t).wrap());
                });
                row.cell(|ui| {
                    let t = faint(ui, RichText::new(size_text(ob.size_bits)));
                    ui.label(t);
                });
                row.cell(|ui| {
                    let t = faint(ui, mono(ob.datapoint_types.join(", ")));
                    ui.add(egui::Label::new(t).wrap());
                });
                row.cell(|ui| flags(ui, ob));
                if device {
                    row.cell(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                            for (i, g) in o.group_addresses.iter().enumerate() {
                                let m = mark(o, g, i);
                                let name = names.get(g).map(|n| format!("{n} – ")).unwrap_or_default();
                                let role = if i == 0 { "sendende Adresse des Objekts" } else { "nur hörend" };
                                let tip = format!("{name}{role}. Klick zeigt, wer sie noch benutzt.");
                                let kind = if i == 0 { Chip::Sending } else { Chip::Listening };
                                let clicked = chip(ui, kind, m, g, names, &tip, |ui| {
                                    if i > 0 && act(ui, "up", "Zur sendenden Adresse machen") {
                                        events.push(ObjectEvent::Sending(ob.number, g.clone()));
                                    }
                                    if act(ui, "close", "Verknüpfung lösen") {
                                        events.push(ObjectEvent::Unlink(ob.number, g.clone()));
                                    }
                                });
                                if clicked {
                                    events.push(ObjectEvent::Group(g.clone()));
                                }
                            }
                            for g in gone(o) {
                                let tip = "Heute im Gerät verknüpft, im Projekt nicht mehr: entfällt beim Programmieren.";
                                if chip(ui, Chip::Gone, Some("entfällt"), g, names, tip, |_| {}) {
                                    events.push(ObjectEvent::Group(g.clone()));
                                }
                            }
                            if ui.button("+").on_hover_text("Mit einer Gruppenadresse verknüpfen").clicked() {
                                events.push(ObjectEvent::Add((*o).clone()));
                            }
                        });
                    });
                }
            });
        }
        for r in removed {
            let fill = pal(body.ui()).panel_2;
            body.row(Some(fill), |row| {
                row.cell(|ui| {
                    ui.label(mono(r.number.to_string()));
                });
                row.cell(|ui| {
                    ui.add(egui::Label::new(&r.name).wrap());
                });
                row.span(4, |ui| {
                    ui.label(RichText::new("im Projekt nicht mehr aktiv").color(pal(ui).muted))
                        .on_hover_text("Im Gerät verknüpft, im Projekt aber nicht aktiv: Die Verknüpfungen entfallen beim Programmieren.");
                });
                row.cell(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        for g in &r.group_addresses {
                            let tip = "Heute im Gerät verknüpft, im Projekt nicht mehr: entfällt beim Programmieren.";
                            if chip(ui, Chip::Gone, Some("entfällt"), g, names, tip, |_| {}) {
                                events.push(ObjectEvent::Group(g.clone()));
                            }
                        }
                    });
                });
            });
        }
        if shown.is_empty() {
            let ui = body.ui();
            ui.add_space(12.0);
            ui.label(RichText::new("  Keine Objekte.").color(pal(ui).muted));
        }
    });
    events
}

// ---------------------------------------------------------------------------------------------
// Gruppenadressen eines Geraets mit den Objekten, die daran haengen.

fn role(ui: &mut Ui, sending: bool) {
    ui.horizontal(|ui| {
        icon(ui, if sending { "send" } else { "listen" }, 14.0);
        ui.label(if sending { "Hauptadresse" } else { "nur hörend" });
    })
    .response
    .on_hover_text(if sending {
        "Erste Adresse des Objekts: Darauf sendet es, falls es sendet, und es hört darauf."
    } else {
        "Weitere Adresse des Objekts: Es hört darauf, sendet aber nicht."
    });
}

fn group_link(ui: &mut Ui, text: &str, tip: &str) -> bool {
    let p = pal(ui);
    ui.add(egui::Button::new(mono(text).color(p.accent_text)).frame_when_inactive(false).small()).on_hover_text(tip).clicked()
}

/// Sortierschluessel fuer Gruppenadressen in Textform.
fn group_key(a: &str) -> Vec<u32> {
    a.split('/').map(|p| p.parse().unwrap_or(u32::MAX)).collect()
}

pub fn device_groups(ui: &mut Ui, prefs: &mut Prefs, objects: &[ObjectRow], names: &Names) -> Option<String> {
    let mut lines: Vec<(&String, &ObjectRow, bool)> = Vec::new();
    for o in objects {
        for (i, g) in o.group_addresses.iter().enumerate() {
            lines.push((g, o, i == 0));
        }
    }
    lines.sort_by(|a, b| group_key(a.0).cmp(&group_key(b.0)).then(a.1.object.number.cmp(&b.1.object.number)));
    let mut open = None;
    ui.add_space(6.0);
    Table::new(
        "geraet-gruppen",
        &["Gruppenadresse", "Name der Adresse", "Rolle", "Objekt", "Name", "Funktion", "Länge", "Datenpunkttyp"],
        &[120.0, 220.0, 130.0, 64.0, 200.0, 180.0, 76.0],
    )
    .show(ui, prefs, |body| {
        for (g, o, sending) in &lines {
            body.row(None, |row| {
                row.cell(|ui| {
                    if group_link(ui, g, "Anzeigen, wer diese Adresse noch benutzt") {
                        open = Some((*g).clone());
                    }
                });
                row.cell(|ui| {
                    ui.add(egui::Label::new(names.get(*g).map(String::as_str).unwrap_or("")).wrap());
                });
                row.cell(|ui| role(ui, *sending));
                row.cell(|ui| {
                    ui.label(mono(o.object.number.to_string()));
                });
                row.cell(|ui| {
                    ui.add(egui::Label::new(&o.object.name).wrap());
                });
                row.cell(|ui| {
                    ui.add(egui::Label::new(&o.object.function).wrap());
                });
                row.cell(|ui| {
                    ui.label(size_text(o.object.size_bits));
                });
                row.cell(|ui| {
                    ui.label(mono(o.object.datapoint_types.join(", ")));
                });
            });
        }
        if lines.is_empty() {
            let ui = body.ui();
            ui.add_space(12.0);
            ui.label(RichText::new("  Dieses Gerät ist mit keiner Gruppenadresse verknüpft.").color(pal(ui).muted));
        }
    });
    open
}

// ---------------------------------------------------------------------------------------------
// Eine Gruppenadresse: Welche Objekte welcher Geraete senden darauf, welche hoeren zu?

pub enum GroupEvent {
    Device(String),
    Name(String),
    Datapoint(String),
    /// Loescht die Adresse aus dem Projekt (nur angeboten, solange nichts mit ihr verknuepft ist).
    Delete,
}

pub fn group_view(ui: &mut Ui, prefs: &mut Prefs, group: &GroupAddressEntry) -> Vec<GroupEvent> {
    let p = pal(ui);
    let mut events = Vec::new();
    let senders = group.uses.iter().filter(|u| u.sending).count();
    let sizes: Vec<String> = group.uses.iter().map(|u| size_text(u.object.size_bits)).collect::<BTreeSet<_>>().into_iter().collect();

    egui::Frame::new().inner_margin(Margin { left: 24, right: 24, top: 14, bottom: 10 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            emblem(ui, "group");
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(mono(&group.text).size(22.0).strong());
                    ui.add_space(6.0);
                    if let Some(name) =
                        editable_text(ui, Id::unique(("ga-name", group.address)), &group.name, "Name der Gruppenadresse", "ohne Namen", false, 22.0)
                    {
                        events.push(GroupEvent::Name(name));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new("Datenpunkttyp").color(p.muted));
                    if let Some(dpt) = editable_text(
                        ui,
                        Id::unique(("ga-typ", group.address)),
                        group.datapoint.as_deref().unwrap_or(""),
                        "Datenpunkttyp",
                        "nicht festgelegt",
                        true,
                        13.0,
                    ) {
                        events.push(GroupEvent::Datapoint(dpt));
                    }
                    sep(ui);
                    ui.label(RichText::new(format!("{} {}", group.uses.len(), if group.uses.len() == 1 { "Objekt" } else { "Objekte" })).color(p.muted));
                    sep(ui);
                    ui.label(RichText::new(format!("{senders} als Hauptadresse, {} nur hörend", group.uses.len() - senders)).color(p.muted));
                    if !sizes.is_empty() {
                        sep(ui);
                        ui.label(RichText::new(format!("Länge {}", sizes.join(" / "))).color(p.muted));
                    }
                });
            });
            if group.uses.is_empty() && group.hidden_links == 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let b = egui::Button::new(RichText::new("Adresse löschen").color(p.changed)).stroke(Stroke::new(1.0, p.changed));
                    if ui.add(b).on_hover_text("Die Adresse ist mit nichts verknüpft und kann aus dem Projekt entfernt werden.").clicked() {
                        events.push(GroupEvent::Delete);
                    }
                });
            }
        });
        if !group.description.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(&group.description).color(p.muted));
        }
        if group.hidden_links > 0 {
            ui.add_space(6.0);
            let n = group.hidden_links;
            notice_text(
                ui,
                &format!(
                    "{n} weitere {} an Objekten, die bei den aktuellen Parametern nicht aktiv sind oder deren Gerät sich nicht auswerten lässt.",
                    if n == 1 { "Verknüpfung hängt" } else { "Verknüpfungen hängen" }
                ),
            );
        }
        if sizes.len() > 1 {
            ui.add_space(6.0);
            notice_text(ui, "Die verknüpften Objekte haben unterschiedliche Längen. Das deutet auf eine fehlerhafte Verknüpfung hin.");
        }
    });

    Table::new("gruppenadresse", &["Rolle", "Gerät", "Objekt", "Name", "Funktion", "Länge", "Datenpunkttyp"], &[130.0, 260.0, 64.0, 200.0, 180.0, 76.0])
        .show(ui, prefs, |body| {
            for u in &group.uses {
                body.row(None, |row| {
                    row.cell(|ui| role(ui, u.sending));
                    row.cell(|ui| {
                        let mut job = egui::text::LayoutJob::default();
                        let p = pal(ui);
                        mono(u.device_address.as_deref().unwrap_or("–")).color(p.accent_text).append_to(
                            &mut job,
                            ui.style(),
                            egui::FontSelection::Default,
                            egui::Align::Center,
                        );
                        RichText::new(format!("  {}", u.device_name)).color(p.accent_text).append_to(
                            &mut job,
                            ui.style(),
                            egui::FontSelection::Default,
                            egui::Align::Center,
                        );
                        if ui.add(egui::Button::new(job).frame_when_inactive(false).small()).on_hover_text("Gerät öffnen").clicked() {
                            events.push(GroupEvent::Device(u.device_id.clone()));
                        }
                    });
                    row.cell(|ui| {
                        ui.label(mono(u.object.number.to_string()));
                    });
                    row.cell(|ui| {
                        ui.add(egui::Label::new(&u.object.name).wrap());
                    });
                    row.cell(|ui| {
                        ui.add(egui::Label::new(&u.object.function).wrap());
                    });
                    row.cell(|ui| {
                        ui.label(size_text(u.object.size_bits));
                    });
                    row.cell(|ui| {
                        ui.label(mono(u.object.datapoint_types.join(", ")));
                    });
                });
            }
            if group.uses.is_empty() {
                let ui = body.ui();
                ui.add_space(12.0);
                ui.label(RichText::new("  Mit dieser Gruppenadresse ist kein Objekt verknüpft.").color(pal(ui).muted));
            }
        });
    events
}

pub fn sep(ui: &mut Ui) {
    let p = pal(ui);
    ui.label(RichText::new("|").color(p.line_strong));
}

/// Kasten mit grossem Symbol links neben einer Ueberschrift.
pub fn emblem(ui: &mut Ui, symbol: &str) {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.band)
        .stroke(Stroke::new(1.0, p.line_strong))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(13))
        .show(ui, |ui| icon_colored(ui, symbol, 28.0, p.text));
}

// ---------------------------------------------------------------------------------------------
// Abgleich eines Geraets: Was das Projekt verlangt, verglichen mit dem zuletzt eingelesenen
// Speicher des Geraets. Die Liste ist genau das, was eine Programmierung schreiben wuerde.

pub struct CompareState<'a> {
    pub compare: Option<&'a CompareView>,
    /// Warum sich kein Abgleich bilden laesst.
    pub error: Option<&'a str>,
    /// Adresse der Schnittstelle zum Bus; ohne sie laesst sich nichts einlesen.
    pub gateway: Option<&'a str>,
    pub reading: bool,
    /// Was das letzte Einlesen ergeben hat (oder warum es nicht ging).
    pub read_result: Option<&'a (bool, String)>,
    /// Programmieren ist in dieser Sitzung freigegeben.
    pub may_program: bool,
    pub programming: bool,
}

pub enum CompareEvent {
    Read,
    Program,
}

pub fn device_compare(ui: &mut Ui, prefs: &mut Prefs, s: &CompareState) -> Option<CompareEvent> {
    let p = pal(ui);
    let busy = s.reading || s.programming;
    let mut event = None;
    let bytes = |n: usize| format!("{} Byte", de_number(n));
    let areas = |n: usize| if n == 1 { "einem Bereich".to_string() } else { format!("{n} Bereichen") };

    egui::Frame::new().inner_margin(Margin::symmetric(24, 12)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let text = if s.reading { "Gerät wird gelesen …" } else { "Gerät jetzt einlesen" };
            if ui.add_enabled(s.gateway.is_some() && !busy, egui::Button::new(text)).clicked() {
                event = Some(CompareEvent::Read);
            }
            let text = if s.programming { "Gerät wird programmiert …" } else { "Programmieren …" };
            let tip = if s.may_program {
                "Zeigt zuerst, was geschrieben würde"
            } else {
                "Programmieren ist nicht freigeschaltet: Menü Projekt › Programmieren freischalten …"
            };
            let enabled = s.gateway.is_some() && !busy && s.may_program && s.compare.is_some();
            if ui.add_enabled(enabled, egui::Button::new(text)).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                event = Some(CompareEvent::Program);
            }
            ui.add_space(6.0);
            let (text, color) = if s.programming {
                (
                    "Das Gerät wird gelesen, geladen, neu gestartet und zur Kontrolle wieder gelesen. Bitte die Verbindung nicht unterbrechen.".to_string(),
                    p.muted,
                )
            } else if s.reading {
                (
                    format!(
                        "Der Speicher wird über {} gelesen. Das dauert je nach Gerät etwa eine halbe bis eine Minute.",
                        s.gateway.unwrap_or("")
                    ),
                    p.muted,
                )
            } else if let Some((ok, text)) = s.read_result {
                (text.clone(), if *ok { p.muted } else { p.changed })
            } else if let Some(gw) = s.gateway {
                let mut t = format!("Einlesen liest den Speicher des Geräts über {gw} und vergleicht ihn mit dem Projekt; am Gerät ändert das nichts.");
                if !s.may_program {
                    t.push_str(" Programmieren ist in dieser Sitzung nicht freigegeben.");
                }
                (t, p.muted)
            } else {
                ("Zum Einlesen fehlt die Adresse der Schnittstelle zum Bus (Datenquellen).".to_string(), p.muted)
            };
            ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
        });
    });

    if let Some(error) = s.error {
        egui::Frame::new().inner_margin(Margin::symmetric(24, 8)).show(ui, |ui| {
            ui.label(RichText::new("Kein Abgleich möglich").size(17.0).strong());
            ui.label(error);
        });
        return event;
    }
    let Some(c) = s.compare else {
        egui::Frame::new().inner_margin(Margin::symmetric(24, 8)).show(ui, |ui| {
            ui.label(RichText::new("Wird berechnet …").color(p.muted));
        });
        return event;
    };
    let total: usize = c.segments.iter().map(|s| s.size).sum();
    let (fill, line) = if c.source.is_some() && c.changes.is_empty() {
        (p.ok_soft, p.ok)
    } else if !c.changes.is_empty() {
        (p.changed_soft, p.changed)
    } else {
        (p.panel_2, p.line)
    };
    egui::Frame::new().outer_margin(Margin { left: 24, right: 24, top: 0, bottom: 10 }).show(ui, |ui| {
        egui::Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, line.gamma_multiply(0.5)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                match &c.source {
                    None => {
                        ui.label(RichText::new("Noch nicht eingelesen").size(16.0).strong());
                        ui.add(
                            egui::Label::new(format!(
                                "Von diesem Gerät liegt kein eingelesener Speicher vor, deshalb gibt es nichts zu vergleichen. Sein Speicherabbild laut Projekt umfasst {} in {}.",
                                bytes(total),
                                areas(c.segments.len())
                            ))
                            .wrap(),
                        );
                    }
                    Some(source) if c.changes.is_empty() => {
                        ui.horizontal(|ui| {
                            icon_colored(ui, "check", 18.0, p.ok);
                            ui.label(RichText::new("Projekt und Gerät stimmen überein").size(16.0).strong());
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("Verglichen: {} in {} mit dem eingelesenen Stand", bytes(total), areas(c.segments.len())));
                            ui.label(mono(source));
                            ui.label(".");
                        });
                    }
                    Some(source) => {
                        ui.label(
                            RichText::new(format!(
                                "{} in {} {} vom Gerät ab",
                                bytes(c.changed_bytes),
                                areas(c.changes.len()),
                                if c.changed_bytes == 1 { "weicht" } else { "weichen" }
                            ))
                            .size(16.0)
                            .strong(),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Das ist, was eine Programmierung schreiben würde. Verglichen mit dem eingelesenen Stand");
                            ui.label(mono(source));
                            ui.label(format!("({}).", bytes(total)));
                        });
                    }
                }
                for note in &c.notes {
                    ui.add(egui::Label::new(RichText::new(note).color(p.warn_text)).wrap());
                }
            });
    });

    if !c.changes.is_empty() {
        Table::new("abgleich", &["Adresse", "Im Gerät", "Laut Projekt", "Was dort liegt"], &[96.0, 260.0, 260.0]).show(ui, prefs, |body| {
            for ch in &c.changes {
                body.row(None, |row| {
                    row.cell(|ui| {
                        ui.label(mono(&ch.address));
                    });
                    row.cell(|ui| {
                        let p = pal(ui);
                        ui.add(egui::Label::new(mono(&ch.old).color(p.muted).strikethrough()).wrap());
                    });
                    row.cell(|ui| {
                        let p = pal(ui);
                        ui.add(egui::Label::new(mono(&ch.new).color(p.changed)).wrap());
                    });
                    row.cell(|ui| {
                        if ch.what.is_empty() {
                            ui.label(RichText::new("Inhalt ohne Zuordnung").color(pal(ui).muted));
                        }
                        for w in &ch.what {
                            ui.add(egui::Label::new(w).wrap());
                        }
                    });
                });
            }
        });
    }
    event
}

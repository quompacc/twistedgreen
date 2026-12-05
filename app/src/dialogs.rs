//! Dialoge: Datenquellen, Gruppenadresse verknuepfen, Vorschlaege uebernehmen, Programmieren,
//! Programmieren freischalten, Ueber.

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{Context, Id, Key, Margin, Modal, RichText, ScrollArea, Stroke, TextEdit, Ui};
use twistedgreen_api::program::ProgramPlan;
use twistedgreen_api::project::GroupItem;
use twistedgreen_api::{ObjectRow, Sources};
// Nennt ein Text eine Adresse als ganze Adresse (also nicht 1/0/2 in 1/0/20)? Dieselbe Regel wie
// fuer die Vorschlaege des Kerns.
use twistedgreen_kern::names::names_address;

use crate::produkt;
use crate::theme::pal;
use crate::widgets::{de_number, mono, primary_button, size_text};

fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(20.0).strong());
    ui.add_space(4.0);
}

fn section(ui: &mut Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).size(15.0).strong());
}

fn muted(ui: &mut Ui, text: &str) {
    let c = pal(ui).muted;
    ui.add(egui::Label::new(RichText::new(text).color(c)).wrap());
}

fn error(ui: &mut Ui, text: &str) {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.changed_soft)
        .stroke(Stroke::new(1.0, p.changed))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).color(p.changed)).wrap());
        });
}

/// Dateiauswahl des Betriebssystems.
pub fn pick_folder(title: &str) -> Option<String> {
    rfd::FileDialog::new().set_title(title).pick_folder().map(|p| p.display().to_string())
}

pub fn pick_file(title: &str, extensions: &[&str]) -> Option<String> {
    rfd::FileDialog::new().set_title(title).add_filter(title, extensions).pick_file().map(|p| p.display().to_string())
}

pub fn pick_save_file(title: &str, suggestion: &str) -> Option<String> {
    let suggestion = PathBuf::from(suggestion);
    let mut dialog = rfd::FileDialog::new().set_title(title).add_filter("Projekt", &["json"]);
    if let Some(name) = suggestion.file_name() {
        dialog = dialog.set_file_name(name.to_string_lossy());
    }
    if let Some(dir) = suggestion.parent().filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file().map(|p| p.display().to_string())
}

/// Rueckfrage mit Ja/Abbrechen.
pub fn confirm(question: &str, title: &str) -> bool {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(title)
        .set_description(question)
        .set_buttons(rfd::MessageButtons::OkCancelCustom("Ja".into(), "Abbrechen".into()))
        .show()
        == rfd::MessageDialogResult::Custom("Ja".into())
}

fn end_row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(14.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
}

// ---------------------------------------------------------------------------------------------
// Datenquellen: Katalogordner, Ordner mit Geraeteabbildern, Schalterdatei, Schnittstelle.

/// Der Dialog arbeitet auf einer Kopie; erst "Uebernehmen" gibt sie zurueck.
pub struct SourcesDialog {
    start: Sources,
    catalogs: Vec<String>,
    dumps: Option<String>,
    switches: Option<String>,
    gateway: String,
}

impl SourcesDialog {
    pub fn new(sources: &Sources) -> Self {
        SourcesDialog {
            start: sources.clone(),
            catalogs: sources.catalogs.iter().map(|p| p.display().to_string()).collect(),
            dumps: sources.dumps.as_ref().map(|p| p.display().to_string()),
            switches: sources.switches.as_ref().map(|p| p.display().to_string()),
            gateway: sources.gateway.clone().unwrap_or_default(),
        }
    }
}

pub enum SourcesAction {
    Apply(Sources),
    Close,
}

pub fn sources(ctx: &Context, d: &mut SourcesDialog, busy: bool) -> Option<SourcesAction> {
    let mut action = None;
    let r = Modal::new(Id::unique("datenquellen")).show(ctx, |ui| {
        ui.set_width(560.0);
        title(ui, "Datenquellen");
        section(ui, "Kataloge");
        muted(
            ui,
            "Ordner oder einzelne Dateien mit Produktdatenbanken der Hersteller (.knxprod) und ETS-Projekten (.knxproj). Ordner werden mit Unterordnern durchsucht.",
        );
        let mut remove = None;
        for (i, c) in d.catalogs.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("Entfernen").clicked() {
                    remove = Some(i);
                }
                ui.add(egui::Label::new(mono(c)).truncate()).on_hover_text(c);
            });
        }
        if let Some(i) = remove {
            d.catalogs.remove(i);
        }
        if d.catalogs.is_empty() {
            muted(ui, "Noch nichts gewählt.");
        }
        ui.horizontal(|ui| {
            if ui.button("Ordner hinzufügen").clicked()
                && let Some(folder) = pick_folder("Ordner mit Katalogen (.knxprod)")
                && !d.catalogs.contains(&folder)
            {
                d.catalogs.push(folder);
            }
            if ui.button("Datei hinzufügen").clicked()
                && let Some(file) = pick_file("Katalog oder Projekt", &["knxprod", "knxproj"])
                && !d.catalogs.contains(&file)
            {
                d.catalogs.push(file);
            }
        });

        section(ui, "Geräteabbilder");
        muted(ui, "Ordner mit ausgelesenen Speicherabbildern von Geräten (JSON). Optional.");
        ui.horizontal(|ui| {
            if ui.small_button("Wählen").clicked()
                && let Some(folder) = pick_folder("Ordner mit Geräteabbildern")
            {
                d.dumps = Some(folder);
            }
            if d.dumps.is_some() && ui.small_button("Entfernen").clicked() {
                d.dumps = None;
            }
            ui.add(egui::Label::new(mono(d.dumps.as_deref().unwrap_or("nicht gewählt"))).truncate());
        });
        ui.add_space(4.0);
        muted(ui, "Werte, die nur im Projekt stehen und nicht im Gerät, lassen sich als Datei beigeben. Ohne sie gelten die Vorgabewerte des Katalogs.");
        ui.horizontal(|ui| {
            if ui.small_button("Wählen").clicked()
                && let Some(file) = pick_file("Schalterstellungen", &["json"])
            {
                d.switches = Some(file);
            }
            if d.switches.is_some() && ui.small_button("Entfernen").clicked() {
                d.switches = None;
            }
            ui.add(egui::Label::new(mono(d.switches.as_deref().unwrap_or("nicht gewählt"))).truncate());
        });

        section(ui, "Schnittstelle zum Bus");
        muted(
            ui,
            "IP-Adresse des KNX-IP-Routers oder -Interfaces (KNXnet/IP-Tunneling), z. B. 192.168.0.10. Darüber liest das Werkzeug Geräte ein. Geschrieben wird über den Bus nichts.",
        );
        ui.add(TextEdit::singleline(&mut d.gateway).hint_text("nicht eingestellt").font(egui::TextStyle::Monospace).desired_width(260.0));

        end_row(ui, |ui| {
            if primary_button(ui, !busy, if busy { "Wird gelesen …" } else { "Übernehmen" }).clicked() {
                let gateway = d.gateway.trim();
                action = Some(SourcesAction::Apply(Sources {
                    catalogs: d.catalogs.iter().map(PathBuf::from).collect(),
                    dumps: d.dumps.as_ref().map(PathBuf::from),
                    switches: d.switches.as_ref().map(PathBuf::from),
                    gateway: (!gateway.is_empty()).then(|| gateway.to_string()),
                    ..d.start.clone()
                }));
            }
            if ui.button("Abbrechen").clicked() {
                action = Some(SourcesAction::Close);
            }
        });
    });
    // Nur ein Klick neben den Dialog schliesst ihn; Escape nicht (wie bisher).
    if action.is_none() && r.backdrop_response.clicked() {
        action = Some(SourcesAction::Close);
    }
    action
}

// ---------------------------------------------------------------------------------------------
// Ein Kommunikationsobjekt mit einer Gruppenadresse verknuepfen: vorhandene Adresse suchen oder
// eine neue anlegen (Adresse und, wenn gewuenscht, gleich der Name dahinter).
//
// Vorschlaege (vom Kern, je Objekt): Adressen, deren Beschreibung eine der Adressen nennt, mit
// denen das Objekt schon verknuepft ist (z. B. "bisher 0/0/2" bei einer Umstellung).

pub struct LinkDialog {
    pub object: ObjectRow,
    query: String,
    sending: bool,
    fresh: bool,
}

impl LinkDialog {
    pub fn new(object: ObjectRow) -> Self {
        LinkDialog { object, query: String::new(), sending: false, fresh: true }
    }
}

pub enum LinkAction {
    Link { address: u16, name: Option<String>, sending: bool },
    Close,
}

struct Typed {
    address: u16,
    text: String,
    name: String,
}

/// Eine Adresse am Anfang der Eingabe, dahinter ein Name: "1/2/3 Küche Licht".
fn typed(query: &str) -> Option<Typed> {
    let s = query.trim_start();
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    let (addr, rest) = s.split_at(end);
    let parts: Vec<&str> = addr.split('/').collect();
    let [a, b, c] = parts.as_slice() else { return None };
    let ok = |t: &str, max_len: usize| !t.is_empty() && t.len() <= max_len && t.bytes().all(|b| b.is_ascii_digit());
    if !ok(a, 2) || !ok(b, 1) || !ok(c, 3) {
        return None;
    }
    let (main, middle, sub): (u16, u16, u16) = (a.parse().ok()?, b.parse().ok()?, c.parse().ok()?);
    if main > 31 || middle > 7 || sub > 255 {
        return None;
    }
    let address = (main << 11) | (middle << 8) | sub;
    (address != 0).then(|| Typed { address, text: format!("{main}/{middle}/{sub}"), name: rest.trim().to_string() })
}

pub fn link(ctx: &Context, d: &mut LinkDialog, groups: &[&GroupItem], err: Option<&str>) -> Option<LinkAction> {
    let mut action = None;
    let o = &d.object;
    let mains: Vec<&str> = o.object.datapoint_types.iter().map(|t| t.split('.').next().unwrap_or("")).collect();
    // Passt der Typ der Adresse zum Objekt? `None`: Die Adresse hat keinen Typ.
    let fits = |g: &GroupItem| -> Option<bool> {
        let dp = g.datapoint.as_deref()?;
        if mains.is_empty() {
            return None;
        }
        Some(mains.contains(&dp.split('.').next().unwrap_or("")))
    };
    // Passende Typen zuerst, dann Adressen ohne Typ, dann andere; innerhalb nach Adresse.
    let rank = |g: &GroupItem| match fits(g) {
        Some(true) => 0,
        None => 1,
        Some(false) => 2,
    };
    let linked = |g: &GroupItem| o.group_addresses.contains(&g.text);
    let because: HashMap<&str, &Vec<String>> = o.suggestions.iter().map(|s| (s.address.as_str(), &s.because)).collect();
    let mut suggestions: Vec<&GroupItem> = groups.iter().copied().filter(|g| !linked(g) && because.contains_key(g.text.as_str())).collect();
    suggestions.sort_by_key(|g| (rank(g), g.address));

    let t = typed(&d.query);
    let q = t.as_ref().map(|t| t.text.clone()).unwrap_or_else(|| d.query.trim().to_string()).to_lowercase();
    let mut matches: Vec<&GroupItem> = groups
        .iter()
        .copied()
        // Ohne Eingabe stehen die Vorschlaege fuer sich oben; in der Liste darunter nicht noch einmal.
        .filter(|g| !q.is_empty() || !suggestions.iter().any(|s| s.address == g.address))
        // Eine eingetippte Adresse findet auch die Adressen, deren Beschreibung sie nennt.
        .filter(|g| {
            q.is_empty()
                || g.text.starts_with(&q)
                || match &t {
                    Some(t) => names_address(&g.description, &t.text),
                    None => g.name.to_lowercase().contains(&q) || g.description.to_lowercase().contains(&q),
                }
        })
        .collect();
    matches.sort_by_key(|g| (rank(g), g.address));
    matches.truncate(60);
    let creatable = t.as_ref().filter(|t| !groups.iter().any(|g| g.address == t.address));

    let query_empty = d.query.trim().is_empty();
    let submit = |sending: bool| -> Option<LinkAction> {
        let link = |address: u16, name: Option<String>| Some(LinkAction::Link { address, name, sending });
        if let Some(c) = creatable {
            return link(c.address, (!c.name.is_empty()).then(|| c.name.clone()));
        }
        if let Some(t) = &t {
            // Eine eingetippte Adresse meint genau diese, nie einen Treffer aus einer Beschreibung.
            return groups.iter().find(|g| g.address == t.address).filter(|g| !linked(g)).and_then(|g| link(g.address, None));
        }
        if query_empty
            && let Some(first) = suggestions.first()
        {
            return link(first.address, None);
        }
        matches.iter().find(|g| !linked(g)).and_then(|g| link(g.address, None))
    };

    let r = Modal::new(Id::unique("verknuepfen")).show(ctx, |ui| {
        let p = pal(ui);
        ui.set_width(600.0);
        title(ui, "Gruppenadresse verknüpfen");
        let head = format!("Objekt {}: ", o.object.number);
        let mut tail = String::new();
        if !o.object.function.is_empty() {
            tail.push_str(&format!(" – {}", o.object.function));
        }
        tail.push_str(&format!(" · {}", size_text(o.object.size_bits)));
        if !o.object.datapoint_types.is_empty() {
            tail.push_str(&format!(" · {}", o.object.datapoint_types.join(", ")));
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label(RichText::new(head).color(p.muted));
            ui.label(RichText::new(&o.object.name).strong());
            ui.label(RichText::new(tail).color(p.muted));
        });
        ui.add_space(8.0);
        let input = ui.add(
            TextEdit::singleline(&mut d.query)
                .hint_text("Adresse, Name oder Beschreibung. Neue Adresse: 1/2/3 Name")
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(10, 6)),
        );
        if d.fresh {
            input.request_focus();
            d.fresh = false;
        }
        if input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            action = submit(d.sending);
        }
        if let Some(e) = err {
            ui.add_space(6.0);
            error(ui, e);
        }
        ui.add_space(6.0);

        let entry = |ui: &mut Ui, address: &str, name: &str, extra: &[String], other: bool, enabled: bool, tip: &str, create: bool| -> bool {
            let p = pal(ui);
            let width = ui.available_width();
            let r = ui
                .add_enabled_ui(enabled, |ui| {
                    egui::Frame::new().inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| {
                        ui.set_width(width - 16.0);
                        ui.horizontal(|ui| {
                            ui.add_sized([80.0, 18.0], egui::Label::new(mono(address).color(if create { p.accent_text } else { p.text })));
                            let name_color = if create {
                                p.accent_text
                            } else if other {
                                p.muted
                            } else {
                                p.text
                            };
                            ui.add(egui::Label::new(RichText::new(name).color(name_color)).truncate());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                for e in extra.iter().rev() {
                                    ui.label(RichText::new(e).size(12.5).color(p.muted));
                                }
                            });
                        });
                    })
                })
                .inner
                .response
                .interact(egui::Sense::click());
            if r.hovered() && enabled {
                ui.painter().rect_filled(r.rect, 4, p.hover.gamma_multiply(0.6));
            }
            let r = if tip.is_empty() { r } else { r.on_hover_text(tip) };
            enabled && r.clicked()
        };

        egui::Frame::new().stroke(Stroke::new(1.0, p.line)).corner_radius(6).show(ui, |ui| {
            ScrollArea::vertical().max_height(340.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if d.query.trim().is_empty() && !suggestions.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new("  Vorschlag").size(12.0).strong().color(p.muted))
                        .on_hover_text("Adressen, deren Beschreibung eine der Adressen nennt, mit denen das Objekt schon verknüpft ist");
                    for g in &suggestions {
                        let mut extra = vec![format!("zu {}", because.get(g.text.as_str()).map(|b| b.join(", ")).unwrap_or_default())];
                        if fits(g) == Some(false) {
                            extra.push("anderer Typ".into());
                        }
                        if let Some(dp) = &g.datapoint {
                            extra.push(dp.clone());
                        }
                        let name = if g.name.is_empty() { "ohne Namen" } else { &g.name };
                        if entry(ui, &g.text, name, &extra, fits(g) == Some(false), true, &g.description, false) {
                            action = Some(LinkAction::Link { address: g.address, name: None, sending: d.sending });
                        }
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new("  Alle Gruppenadressen").size(12.0).strong().color(p.muted));
                }
                if let Some(c) = creatable {
                    let label = if c.name.is_empty() { "Neu anlegen".to_string() } else { format!("Neu anlegen: {}", c.name) };
                    if entry(ui, &c.text, &label, &[], false, true, "", true) {
                        action = Some(LinkAction::Link { address: c.address, name: (!c.name.is_empty()).then(|| c.name.clone()), sending: d.sending });
                    }
                }
                for g in &matches {
                    let mut extra = Vec::new();
                    if linked(g) {
                        extra.push("schon verknüpft".to_string());
                    } else if fits(g) == Some(false) {
                        extra.push("anderer Typ".into());
                    }
                    if let Some(dp) = &g.datapoint {
                        extra.push(dp.clone());
                    }
                    let name = if g.name.is_empty() { "ohne Namen" } else { &g.name };
                    if entry(ui, &g.text, name, &extra, fits(g) == Some(false), !linked(g), &g.description, false) {
                        action = Some(LinkAction::Link { address: g.address, name: None, sending: d.sending });
                    }
                }
                if matches.is_empty() && creatable.is_none() {
                    egui::Frame::new().inner_margin(Margin::same(10)).show(ui, |ui| {
                        muted(ui, "Keine Gruppenadresse gefunden. Eine neue entsteht, wenn du ihre Adresse eingibst, z. B. 1/2/3.");
                    });
                }
            });
        });

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if o.group_addresses.is_empty() {
                muted(ui, "Die erste Adresse eines Objekts ist seine sendende.");
            } else {
                ui.checkbox(&mut d.sending, "als sendende Adresse")
                    .on_hover_text("Die sendende Adresse ist die, auf die das Objekt sendet. Alle weiteren hört es nur.");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Abbrechen").clicked() {
                    action = Some(LinkAction::Close);
                }
            });
        });
    });
    if action.is_none() && r.should_close() {
        action = Some(LinkAction::Close);
    }
    action
}

// ---------------------------------------------------------------------------------------------
// Alle Vorschlaege eines Geraets auf einmal uebernehmen: je Objekt die Adressen, deren
// Beschreibung eine seiner heutigen Adressen nennt. Zum Abhaken; Vorschlaege mit anderem
// Datenpunkttyp sind anfangs nicht angehakt.

#[derive(Default)]
pub struct SuggestionsDialog {
    chosen: HashMap<String, bool>,
}

pub enum SuggestionsAction {
    Apply(Vec<(u32, String)>),
    Close,
}

/// Passt der Typ des Vorschlags zum Objekt? `None`: Einer von beiden hat keinen Typ.
fn fits_object(o: &ObjectRow, datapoint: Option<&str>) -> Option<bool> {
    let dp = datapoint?;
    if o.object.datapoint_types.is_empty() {
        return None;
    }
    let main = dp.split('.').next().unwrap_or("");
    Some(o.object.datapoint_types.iter().any(|d| d.split('.').next().unwrap_or("") == main))
}

pub fn suggestions(ctx: &Context, d: &mut SuggestionsDialog, objects: &[ObjectRow], err: Option<&str>, busy: bool) -> Option<SuggestionsAction> {
    let mut action = None;
    let rows: Vec<(String, &ObjectRow, &twistedgreen_api::LinkSuggestion, Option<bool>)> = objects
        .iter()
        .flat_map(|o| o.suggestions.iter().map(move |s| (format!("{}:{}", o.object.number, s.address), o, s, fits_object(o, s.datapoint.as_deref()))))
        .collect();
    // Anfangs angehakt: alles ausser anderem Typ.
    for (key, _, _, fits) in &rows {
        d.chosen.entry(key.clone()).or_insert(*fits != Some(false));
    }
    let r = Modal::new(Id::unique("vorschlaege")).show(ctx, |ui| {
        let p = pal(ui);
        ui.set_width(760.0);
        title(ui, "Vorschläge übernehmen");
        muted(
            ui,
            "Je Objekt die Gruppenadressen, deren Beschreibung eine seiner heutigen Adressen nennt. Sie kommen als hörende Adressen dazu; die bisherigen Verknüpfungen bleiben, wie sie sind. Geschrieben wird ins Projekt, nicht ins Gerät.",
        );
        ui.add_space(8.0);
        ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            egui::Grid::new("vorschlagsliste").striped(true).num_columns(6).spacing([12.0, 6.0]).show(ui, |ui| {
                for h in ["", "Nr.", "Objekt", "Heute", "Vorschlag", ""] {
                    ui.label(RichText::new(h).size(12.0).strong().color(p.muted));
                }
                ui.end_row();
                for (key, o, s, fits) in &rows {
                    let on = d.chosen.entry(key.clone()).or_insert(true);
                    ui.checkbox(on, "");
                    let dim = |t: RichText| if *on { t } else { t.color(p.faint) };
                    ui.label(dim(mono(o.object.number.to_string())));
                    ui.horizontal(|ui| {
                        let mut text = o.object.name.clone();
                        if !o.object.function.is_empty() {
                            text.push_str(&format!(" – {}", o.object.function));
                        }
                        ui.label(dim(RichText::new(text)));
                        ui.label(RichText::new(size_text(o.object.size_bits)).size(12.0).color(p.muted));
                    });
                    ui.label(dim(mono(s.because.join(", "))));
                    ui.horizontal(|ui| {
                        ui.label(dim(mono(&s.address).strong()));
                        ui.label(dim(RichText::new(&s.name)));
                    });
                    ui.horizontal(|ui| {
                        if *fits == Some(false) {
                            ui.label(RichText::new("anderer Typ").size(12.0).color(p.changed));
                        }
                        if let Some(dp) = &s.datapoint {
                            ui.label(mono(dp).size(12.0).color(p.muted));
                        }
                    });
                    ui.end_row();
                }
            });
        });
        if let Some(e) = err {
            ui.add_space(8.0);
            error(ui, e);
        }
        let selected: Vec<(u32, String)> =
            rows.iter().filter(|(key, ..)| d.chosen.get(key).copied().unwrap_or(false)).map(|(_, o, s, _)| (o.object.number, s.address.clone())).collect();
        end_row(ui, |ui| {
            let text = if selected.len() == 1 { "1 Verknüpfung übernehmen".to_string() } else { format!("{} Verknüpfungen übernehmen", selected.len()) };
            if primary_button(ui, !busy && !selected.is_empty(), &text).clicked() {
                action = Some(SuggestionsAction::Apply(selected.clone()));
            }
            if ui.button("Abbrechen").clicked() {
                action = Some(SuggestionsAction::Close);
            }
        });
    });
    if action.is_none() && r.should_close() {
        action = Some(SuggestionsAction::Close);
    }
    action
}

// ---------------------------------------------------------------------------------------------
// Programmieren bestaetigen: zeigt, was geschrieben wuerde, und schreibt erst nach dem Klick auf
// den Knopf, der die Adresse des Geraets nennt.

pub enum ProgramAction {
    /// Plan neu berechnen: nur Aenderungen oder alle Speicherbereiche vollstaendig.
    Full(bool),
    Confirm,
    Close,
}

pub fn program(ctx: &Context, plan: &ProgramPlan, busy: bool, name: &str) -> Option<ProgramAction> {
    let mut action = None;
    let nothing = !plan.full && plan.bytes == 0;
    let r = Modal::new(Id::unique("programmieren")).show(ctx, |ui| {
        ui.set_width(540.0);
        title(ui, &format!("Gerät {} programmieren", plan.address));
        muted(ui, name);
        ui.add_space(8.0);
        if nothing {
            ui.add(
                egui::Label::new(
                    "Laut dem zuletzt eingelesenen Stand stimmen Projekt und Gerät überein. Es gibt nichts zu schreiben, außer du lässt alle Speicherbereiche vollständig schreiben.",
                )
                .wrap(),
            );
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(format!("Geschrieben {} ", if plan.bytes == 1 { "wird" } else { "werden" }));
                ui.label(RichText::new(format!("{} Byte", de_number(plan.bytes))).strong());
                let scope = if plan.full {
                    " (alle Speicherbereiche vollständig)".to_string()
                } else if plan.changes == 1 {
                    " in einem geänderten Bereich".to_string()
                } else {
                    format!(" in {} geänderten Bereichen", plan.changes)
                };
                ui.label(format!(
                    "{scope}. Vorher wird das Gerät frisch gelesen, danach neu gestartet, wieder gelesen und mit dem Projekt verglichen. Während des Ladens arbeitet es für einige Sekunden nicht."
                ));
            });
        }
        ui.add_space(8.0);
        let mut full = plan.full;
        if ui.add_enabled(!busy, egui::Checkbox::new(&mut full, "Alle Speicherbereiche vollständig schreiben")).changed() {
            action = Some(ProgramAction::Full(full));
        }
        ui.add_space(4.0);
        egui::CollapsingHeader::new(format!("{} Schritte ansehen", plan.steps.len())).id_salt("schritte").show(ui, |ui| {
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for (i, step) in plan.steps.iter().enumerate() {
                    ui.label(mono(format!("{:>3}. {step}", i + 1)).size(12.0));
                }
            });
        });
        end_row(ui, |ui| {
            if primary_button(ui, !busy && !nothing, &format!("{} jetzt programmieren", plan.address)).clicked() {
                action = Some(ProgramAction::Confirm);
            }
            if ui.button("Abbrechen").clicked() {
                action = Some(ProgramAction::Close);
            }
        });
    });
    if action.is_none() && r.should_close() {
        action = Some(ProgramAction::Close);
    }
    action
}

// ---------------------------------------------------------------------------------------------

pub enum UnlockAction {
    Unlock,
    Close,
}

pub fn unlock(ctx: &Context, confirmed: &mut bool) -> Option<UnlockAction> {
    let mut action = None;
    let r = Modal::new(Id::unique("freischalten")).show(ctx, |ui| {
        ui.set_width(460.0);
        title(ui, "Programmieren freischalten");
        ui.add(
            egui::Label::new(
                "Programmieren schreibt in den Speicher echter Geräte. Ein Fehler kann ein Gerät außer Betrieb setzen, bis es neu programmiert ist.",
            )
            .wrap(),
        );
        ui.add_space(6.0);
        let p = pal(ui);
        for line in [
            "Bisher nur an einer Anlage mit Geräten von MDT getestet (Masken 0701 und 0705).".to_string(),
            format!("Vor jedem Schreiben zeigt {} den Probelauf; geschrieben wird erst mit dem Knopf „… jetzt programmieren“.", produkt::NAME),
            "Die Freischaltung gilt nur bis zum Schließen der Anwendung.".to_string(),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("•").size(12.5).color(p.muted));
                ui.add(egui::Label::new(RichText::new(line).size(12.5).color(p.muted)).wrap());
            });
        }
        ui.add_space(10.0);
        ui.checkbox(confirmed, "Ich habe das gelesen und programmiere auf eigenes Risiko.");
        end_row(ui, |ui| {
            if primary_button(ui, *confirmed, "Freischalten").clicked() {
                action = Some(UnlockAction::Unlock);
            }
            if ui.button("Abbrechen").clicked() {
                action = Some(UnlockAction::Close);
            }
        });
    });
    if action.is_none() && r.backdrop_response.clicked() {
        action = Some(UnlockAction::Close);
    }
    action
}

/// Liefert `true`, wenn der Dialog geschlossen werden soll.
pub fn about(ctx: &Context) -> bool {
    let mut close = false;
    let r = Modal::new(Id::unique("ueber")).show(ctx, |ui| {
        ui.set_width(460.0);
        title(ui, produkt::NAME);
        ui.label(produkt::UNTERTITEL);
        ui.add_space(6.0);
        let p = pal(ui);
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "Version {} · Vorabversion: Projekt bearbeiten, Geräte einlesen und abgleichen. Programmieren erst nach ausdrücklicher Freischaltung (Menü Projekt).",
                    produkt::VERSION
                ))
                .size(12.5)
                .color(p.muted),
            )
            .wrap(),
        );
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(produkt::HINWEIS).size(12.5).color(p.muted)).wrap());
        end_row(ui, |ui| {
            if primary_button(ui, true, "Schließen").clicked() {
                close = true;
            }
        });
    });
    close || r.backdrop_response.clicked()
}

#[cfg(test)]
mod tests {
    use super::typed;

    #[test]
    fn eingetippte_adresse_mit_name() {
        let t = typed("1/2/3 Küche Licht").unwrap();
        assert_eq!((t.address, t.text.as_str(), t.name.as_str()), ((1 << 11) | (2 << 8) | 3, "1/2/3", "Küche Licht"));
        // Fuehrende Leerzeichen und fuehrende Nullen; ohne Name.
        let t = typed("  31/7/255").unwrap();
        assert_eq!((t.address, t.text.as_str(), t.name.as_str()), (0xFFFF, "31/7/255", ""));
        assert_eq!(typed("01/0/09").unwrap().text, "1/0/9");
    }

    #[test]
    fn keine_adresse() {
        // Ausserhalb der Grenzen, 0/0/0, zu wenige Stufen, kein Zahlwert, Text davor.
        for text in ["32/0/0", "1/8/0", "1/0/256", "0/0/0", "1/2", "1/2/3/4", "a/b/c", "Licht 1/2/3", "", "123/0/0"] {
            assert!(typed(text).is_none(), "{text:?}");
        }
    }
}

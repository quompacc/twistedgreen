//! Zeichnen: Menue, Werkzeugleiste, Statusleiste, Hauptbereich und Dialoge. Was der Nutzer
//! ausloest, kommt als `Cmd` zurueck.

use super::*;

impl App {
    pub(super) fn menu(&self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
        let has_project = self.project.is_some();
        let p = pal(ui);
        let item = |ui: &mut Ui, cmds: &mut Vec<Cmd>, enabled: bool, label: &str, checked: Option<bool>, cmd: Cmd| {
            let tick = icon_image("check", 14.0, if checked == Some(true) { p.text } else { Color32::TRANSPARENT });
            if ui.add_enabled(enabled, egui::Button::new((tick, label))).clicked() {
                cmds.push(cmd);
            }
        };
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("Projekt", |ui| {
                item(ui, cmds, true, "ETS-Projekt importieren …", None, Cmd::ImportEts);
                item(ui, cmds, self.image_count > 0, "Neues Projekt aus eingelesenen Geräten", None, Cmd::NewFromImages);
                ui.separator();
                item(ui, cmds, true, "Öffnen …", None, Cmd::Open);
                item(ui, cmds, has_project, "Speichern", None, Cmd::Save(false));
                item(ui, cmds, has_project, "Speichern unter …", None, Cmd::Save(true));
                item(ui, cmds, has_project, "Schließen", None, Cmd::CloseProject);
                ui.separator();
                item(
                    ui,
                    cmds,
                    has_project && self.image_count > 0,
                    &format!("Gerätestände aus {} Abbildern übernehmen", self.image_count),
                    None,
                    Cmd::ApplyImages,
                );
                item(ui, cmds, has_project, "Gruppenadressen aus CSV übernehmen (anlegen und benennen) …", None, Cmd::ImportNames { groups: true });
                item(ui, cmds, has_project, "Namen und Räume der Geräte aus CSV übernehmen …", None, Cmd::ImportNames { groups: false });
                ui.separator();
                item(ui, cmds, has_project, "Projekt prüfen", None, Cmd::Check);
                ui.separator();
                item(ui, cmds, true, "Datenquellen …", None, Cmd::ShowSources);
                item(ui, cmds, true, "Kataloge neu einlesen", None, Cmd::Refresh);
                ui.separator();
                if self.status.as_ref().is_some_and(|s| s.programming) {
                    item(ui, cmds, true, "Programmieren sperren", None, Cmd::Lock);
                } else {
                    item(ui, cmds, true, "Programmieren freischalten …", None, Cmd::ShowUnlock);
                }
            });
            ui.menu_button("Ansicht", |ui| {
                item(ui, cmds, has_project, "Projektübersicht", None, Cmd::Overview);
                ui.separator();
                item(ui, cmds, true, "Nur geänderte Parameter", Some(self.only_changed), Cmd::ToggleChanged);
                ui.separator();
                let t = self.prefs.theme;
                item(ui, cmds, true, "Darstellung nach System", Some(t == Theme::System), Cmd::Theme(Theme::System));
                item(ui, cmds, true, "Helle Darstellung", Some(t == Theme::Light), Cmd::Theme(Theme::Light));
                item(ui, cmds, true, "Dunkle Darstellung", Some(t == Theme::Dark), Cmd::Theme(Theme::Dark));
            });
            ui.menu_button("Hilfe", |ui| {
                item(ui, cmds, true, &format!("Über {}", produkt::NAME), None, Cmd::About);
            });
        });
    }

    pub(super) fn toolbar(&self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
        let p = pal(ui);
        let divider = |ui: &mut Ui| {
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, 22.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, p.line_strong);
            ui.add_space(4.0);
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if tool_button(ui, true, "sources", "Öffnen", false).clicked() {
                cmds.push(Cmd::Open);
            }
            let dirty = self.project.as_ref().is_some_and(|p| p.dirty);
            let tip = self.project.as_ref().and_then(|p| p.path.clone()).unwrap_or_else(|| "Projekt speichern".into());
            if tool_button(ui, dirty, "save", "Speichern", false).on_hover_text(&tip).on_disabled_hover_text(&tip).clicked() {
                cmds.push(Cmd::Save(false));
            }
            divider(ui);
            if tool_button(ui, self.project.is_some() && !self.checking, "check", "Projekt prüfen", false).clicked() {
                cmds.push(Cmd::Check);
            }
            divider(ui);
            if tool_button(ui, true, "catalog", "Datenquellen", false).clicked() {
                cmds.push(Cmd::ShowSources);
            }
            divider(ui);
            if tool_button(ui, true, "filter", "Nur geänderte", self.only_changed)
                .on_hover_text("Nur Parameter zeigen, die vom Standard abweichen")
                .clicked()
            {
                cmds.push(Cmd::ToggleChanged);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (symbol, tip, next) = match self.prefs.theme {
                    Theme::System => ("system", "Darstellung: nach System", Theme::Light),
                    Theme::Light => ("sun", "Darstellung: hell", Theme::Dark),
                    Theme::Dark => ("moon", "Darstellung: dunkel", Theme::System),
                };
                let b = egui::Button::new(icon_image(symbol, 18.0, p.text)).stroke(Stroke::new(1.0, p.line_strong));
                if ui.add(b).on_hover_text(tip).clicked() {
                    cmds.push(Cmd::Theme(next));
                }
                if let Some(busy) = &self.busy {
                    ui.add_space(12.0);
                    ui.add(egui::Spinner::new().size(14.0));
                    ui.label(RichText::new(busy).color(p.muted));
                }
            });
        });
    }

    pub(super) fn statusbar(&self, ui: &mut Ui) {
        let p = pal(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            let small = |t: String| RichText::new(t).size(13.0).color(p.muted);
            if let (Some(Target::Group(_)), Some(g)) = (&self.selection, &self.group_view) {
                icon_colored(ui, "group", 15.0, p.muted);
                ui.label(small(format!("Gruppenadresse {} · {} Objekte", g.text, g.uses.len())));
            } else if let Some(view) = self.view.as_ref().filter(|v| v.unsupported.is_none()) {
                let (all, changed) = count_params(&view.parameters);
                let linked = view.objects.iter().filter(|o| !o.group_addresses.is_empty()).count();
                icon_colored(ui, "list", 15.0, p.muted);
                let tail = if self.selected_device().is_some() { format!(", {linked} verknüpft") } else { String::new() };
                ui.label(small(format!("{all} Parameter sichtbar · {changed} geändert · {} Objekte aktiv{tail}", view.objects.len())));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let mut right = String::new();
                if let Some(pr) = &self.project {
                    right.push_str(&format!("{} Geräte · {} Gruppenadressen · ", pr.device_count, pr.group_address_count));
                }
                if let Some(s) = &self.status {
                    right.push_str(&format!("{} Applikationen im Katalog", s.application_count));
                    if let Some(v) = s.master_version {
                        right.push_str(&format!(" · Stammdaten {v}"));
                    }
                }
                ui.label(small(right));
                if self.status.as_ref().is_some_and(|s| s.programming) {
                    ui.label(small("·".into()));
                    ui.label(RichText::new("Programmieren freigeschaltet").size(13.0).strong().color(p.warn_text))
                        .on_hover_text("Programmieren ist für diese Sitzung freigeschaltet (Menü Projekt › Programmieren sperren)");
                }
            });
        });
    }

    pub(super) fn welcome(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
        let top = ui.available_height() * 0.12;
        ui.add_space(top);
        ui.vertical_centered(|ui| {
            ui.set_max_width(600.0);
            add(ui);
        });
    }

    pub(super) fn main_area(&mut self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
        let p = pal(ui);
        if let Some(e) = &self.edit_error {
            egui::Frame::new().outer_margin(Margin { left: 24, right: 24, top: 10, bottom: 0 }).show(ui, |ui| {
                notice(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(e.as_str()).wrap());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Schließen").clicked() {
                                cmds.push(Cmd::DismissEditError);
                            }
                        });
                    });
                });
            });
        }
        let heading = |ui: &mut Ui, t: &str| {
            ui.label(RichText::new(t).size(20.0).strong());
            ui.add_space(8.0);
        };
        let para = |ui: &mut Ui, t: &str| {
            ui.add(egui::Label::new(RichText::new(t).color(p.muted)).wrap());
            ui.add_space(14.0);
        };

        let Some(status) = &self.status else {
            Self::welcome(ui, |ui| {
                ui.add(egui::Spinner::new().size(20.0));
                ui.add_space(8.0);
                para(ui, "Kataloge und Projekt werden gelesen …");
            });
            return;
        };
        if status.sources.catalogs.is_empty() {
            Self::welcome(ui, |ui| {
                heading(ui, "Noch keine Kataloge gewählt");
                para(
                    ui,
                    &format!("{} liest die Produktdatenbanken der Hersteller (.knxprod). Wähle einen Ordner, in dem sie liegen.", produkt::NAME),
                );
                if primary_button(ui, true, "Datenquellen wählen").clicked() {
                    cmds.push(Cmd::ShowSources);
                }
            });
            return;
        }
        if let Some(e) = &status.error {
            Self::welcome(ui, |ui| {
                heading(ui, "Die Kataloge lassen sich nicht lesen");
                para(ui, e);
                if primary_button(ui, true, "Datenquellen prüfen").clicked() {
                    cmds.push(Cmd::ShowSources);
                }
            });
            return;
        }
        let Some(selection) = self.selection.clone() else {
            match &self.project {
                None => Self::welcome(ui, |ui| {
                    heading(ui, "Kein Projekt geöffnet");
                    para(
                        ui,
                        "Ein Projekt hält fest, welche Geräte es gibt, wie sie eingestellt und verknüpft sind und wie Adressen und Räume heißen. Am einfachsten beginnst du mit deinem vorhandenen ETS-Projekt.",
                    );
                    ui.horizontal(|ui| {
                        let w = 230.0 + 150.0 + 230.0;
                        ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                        if primary_button(ui, true, "ETS-Projekt importieren …").clicked() {
                            cmds.push(Cmd::ImportEts);
                        }
                        if ui.button("Projekt öffnen …").clicked() {
                            cmds.push(Cmd::Open);
                        }
                        let tip = if self.image_count == 0 { "Dafür muss bei den Datenquellen ein Ordner mit Geräteabbildern gewählt sein." } else { "" };
                        let r = ui.add_enabled(self.image_count > 0, egui::Button::new(format!("Neu aus {} eingelesenen Geräten", self.image_count)));
                        if !tip.is_empty() {
                            r.clone().on_disabled_hover_text(tip);
                        }
                        if r.clicked() {
                            cmds.push(Cmd::NewFromImages);
                        }
                    });
                    if let Some(e) = &self.error {
                        ui.add_space(14.0);
                        ui.label(RichText::new(e).color(p.changed));
                    }
                }),
                Some(_) => self.overview(ui, cmds),
            }
            return;
        };

        if let Target::Group(_) = &selection {
            match &self.group_view {
                Some(g) => {
                    let g = g.clone();
                    for e in objects::group_view(ui, &mut self.prefs, &g) {
                        cmds.push(Cmd::Group(e));
                    }
                }
                None => Self::welcome(ui, |ui| para(ui, self.error.as_deref().unwrap_or("Wird gelesen …"))),
            }
            return;
        }
        self.device_area(ui, &selection, cmds);
    }

    pub(super) fn overview(&mut self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
        let p = pal(ui);
        let Some(project) = &self.project else { return };
        egui::ScrollArea::vertical().id_salt("uebersicht").auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin::symmetric(32, 28)).show(ui, |ui| {
                ui.set_max_width(980.0);
                if let Some(name) = editable_text(ui, Id::unique("projektname"), &project.name, "Name des Projekts", "", false, 24.0) {
                    cmds.push(Cmd::RenameProject(name));
                }
                ui.horizontal(|ui| {
                    match &project.path {
                        Some(path) => ui.label(mono(path).color(p.muted)),
                        None => ui.label(RichText::new("Noch nicht gespeichert").color(p.muted)),
                    };
                    if project.dirty {
                        badge(ui, BadgeKind::Changed, "ungespeicherte Änderungen", false);
                    }
                });
                ui.add_space(14.0);
                let devices: Vec<_> = all_devices(project).collect();
                let groups = all_groups(project);
                let numbers = [
                    (project.device_count, "Geräte"),
                    (devices.iter().filter(|d| d.read_from_device).count(), "davon aus dem Gerät gelesen"),
                    (project.group_address_count, "Gruppenadressen"),
                    (groups.iter().filter(|g| !g.name.is_empty()).count(), "davon mit Namen"),
                ];
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                    let w = ((ui.available_width() - 30.0) / 4.0).max(190.0);
                    for (n, text) in numbers {
                        egui::Frame::new()
                            .fill(p.panel_2)
                            .stroke(Stroke::new(1.0, p.line))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(14, 12))
                            .show(ui, |ui| {
                                ui.set_width(w - 28.0);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(n.to_string()).size(24.0).strong());
                                    ui.label(RichText::new(text).color(p.muted));
                                });
                            });
                    }
                });
                ui.add_space(14.0);
                let missing = devices.iter().filter(|d| d.has_application && !d.known).count();
                if missing > 0 {
                    notice_text(
                        ui,
                        &format!(
                            "Bei {missing} Geräten fehlt der Katalog des Herstellers. Sie stehen im Baum abgeschwächt. Füge die Kataloge bei den Datenquellen hinzu, dann lassen sich ihre Parameter zeigen."
                        ),
                    );
                    ui.add_space(10.0);
                }
                if let Some(e) = &self.error {
                    notice_text(ui, e);
                    ui.add_space(10.0);
                }
                if self.checking {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Projekt wird geprüft …").color(p.muted));
                } else if let Some(findings) = &self.findings {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Prüfung").size(15.0).strong());
                    ui.add_space(4.0);
                    if findings.is_empty() {
                        ui.horizontal(|ui| {
                            icon_colored(ui, "check", 16.0, p.ok);
                            ui.label(RichText::new("Keine Widersprüche gefunden.").color(p.ok));
                        });
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "{} {}. Ein Klick auf eine Zeile öffnet die betroffene Adresse oder das Gerät.",
                                findings.len(),
                                if findings.len() == 1 { "Befund" } else { "Befunde" }
                            ))
                            .color(p.muted),
                        );
                        let mut kinds: Vec<(&str, Vec<&Finding>)> = Vec::new();
                        for f in findings {
                            match kinds.iter_mut().find(|(k, _)| *k == f.kind) {
                                Some((_, list)) => list.push(f),
                                None => kinds.push((f.kind, vec![f])),
                            }
                        }
                        for (kind, list) in kinds {
                            ui.add_space(10.0);
                            ui.label(RichText::new(format!("{kind} ({})", list.len())).size(13.5).strong().color(p.muted));
                            ui.add_space(2.0);
                            egui::Frame::new().stroke(Stroke::new(1.0, p.line)).corner_radius(CornerRadius::same(8)).show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                let width = ui.available_width();
                                for (i, f) in list.iter().enumerate() {
                                    let enabled = f.group.is_some() || f.device_id.is_some();
                                    let r = egui::Frame::new().inner_margin(Margin { left: 14, right: 12, top: 7, bottom: 7 }).show(ui, |ui| {
                                        ui.set_width(width - 26.0);
                                        ui.add(egui::Label::new(&f.text).wrap());
                                    });
                                    let rect = r.response.rect;
                                    let r = ui.interact(rect, Id::unique(("befund", kind, i)), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
                                    if enabled && r.hovered() {
                                        ui.painter().rect_filled(rect, 0.0, p.hover.gamma_multiply(0.5));
                                    }
                                    let stripe = if f.severity == "fehler" { p.changed } else { p.line_strong };
                                    ui.painter().vline(rect.left() + 1.5, rect.y_range(), Stroke::new(3.0, stripe));
                                    if i > 0 {
                                        ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, p.line));
                                    }
                                    if r.clicked() {
                                        cmds.push(Cmd::OpenFinding((*f).clone()));
                                    }
                                }
                            });
                        }
                    }
                }
                if !project.notes.is_empty() {
                    ui.add_space(16.0);
                    ui.label(RichText::new("Hinweise").size(15.0).strong());
                    for note in &project.notes {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("•");
                            ui.add(egui::Label::new(note).wrap());
                        });
                    }
                }
                ui.add_space(20.0);
                ui.label(
                    RichText::new(format!(
                        "Links stehen die Geräte nach Linien{} und die Gruppenadressen. Ein Klick zeigt die Einzelheiten.",
                        if project.spaces.is_empty() { "" } else { ", die Gebäudestruktur" }
                    ))
                    .color(p.muted),
                );
            });
        });
    }

    pub(super) fn device_area(&mut self, ui: &mut Ui, selection: &Target, cmds: &mut Vec<Cmd>) {
        let p = pal(ui);
        let is_device = matches!(selection, Target::Device(_));
        // Kopf: Symbol, Name, Angaben, Abzeichen
        egui::Frame::new().inner_margin(Margin { left: 24, right: 24, top: 14, bottom: 12 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                objects::emblem(ui, if is_device { "device" } else { "product" });
                ui.add_space(8.0);
                let badges_width = 320.0;
                ui.allocate_ui_with_layout(egui::vec2((ui.available_width() - badges_width).max(200.0), 54.0), Layout::top_down(Align::Min), |ui| {
                    match selection {
                        Target::Device(d) => {
                            if let Some(name) = editable_text(ui, Id::unique(("geraetename", &d.id)), &d.name, "Name des Geräts", "ohne Namen", false, 22.0) {
                                cmds.push(Cmd::RenameDevice(d.id.clone(), name));
                            }
                        }
                        Target::Product { product, .. } => {
                            let name = if product.name.is_empty() { &product.order_number } else { &product.name };
                            ui.label(RichText::new(name).size(22.0).strong());
                        }
                    _ => {}
                    }
                    ui.horizontal_wrapped(|ui| {
                        let mut facts: Vec<(String, Option<String>)> = Vec::new();
                        let maker = self
                            .view
                            .as_ref()
                            .and_then(|v| v.application.manufacturer_name.clone())
                            .or_else(|| match selection {
                                Target::Product { manufacturer, .. } => Some(manufacturer.clone()),
                                _ => None,
                            })
                            .unwrap_or_default();
                        if !maker.is_empty() {
                            facts.push((maker, None));
                        }
                        match selection {
                            Target::Device(d) => facts.push((format!("Physikalische Adresse: {}", d.address.as_deref().unwrap_or("nicht vergeben")), None)),
                            Target::Product { product, .. } if !product.order_number.is_empty() => {
                                facts.push((format!("Bestellnummer: {}", product.order_number), None))
                            }
                            _ => {}
                        }
                        if let Some(v) = &self.view {
                            let a = &v.application;
                            facts.push((format!("Applikation: {}", a.name), Some(a.id.clone())));
                            let mm = a.management_model.as_ref().map(|m| format!(" ({m})")).unwrap_or_default();
                            facts.push((
                                format!("Maske {}{mm}", a.mask_name.as_deref().unwrap_or(&a.mask_version)),
                                Some("Maskenversion: das Systemprofil des Geräts. Es bestimmt, wie das Gerät geladen wird.".into()),
                            ));
                        }
                        for (i, (text, tip)) in facts.into_iter().enumerate() {
                            if i > 0 {
                                objects::sep(ui);
                            }
                            let r = ui.label(RichText::new(text).color(p.muted));
                            if let Some(tip) = tip {
                                r.on_hover_text(tip);
                            }
                        }
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let view = self.view.as_ref();
                    if view.is_some_and(|v| v.application.secure) {
                        badge(ui, BadgeKind::Accent, "KNX Secure", false);
                    }
                    if let Some(v) = view.filter(|v| !v.application.plugins.is_empty()) {
                        badge(ui, BadgeKind::Warn, "Hersteller-Plug-in", false).on_hover_text(format!(
                            "Dieses Gerät verlangt in der ETS eine Erweiterung des Herstellers ({}). Funktionen, die nur dort liegen, kann dieses Werkzeug nicht bieten.",
                            v.application.plugins.join(", ")
                        ));
                    }
                    if let Some(v) = view {
                        let changed = count_params(&v.parameters).1;
                        if changed > 0 {
                            badge(ui, BadgeKind::Changed, &format!("{changed} Änderungen"), false)
                                .on_hover_text("Parameter, die vom Standard des Katalogs abweichen");
                        }
                    }
                    match selection {
                        Target::Device(d) if d.read_from_device && view.map(|v| v.modified).unwrap_or(d.modified) => {
                            badge(ui, BadgeKind::Changed, "Seit dem Einlesen geändert", false)
                                .on_hover_text("Das Projekt weicht vom eingelesenen Stand ab. Die Änderungen stehen noch nicht im Gerät.");
                        }
                        Target::Device(d) if d.read_from_device => {
                            badge(ui, BadgeKind::Ok, "Aus Gerät gelesen", true)
                                .on_hover_text("Parameter und Verknüpfungen stammen aus dem Speicherabbild des Geräts.");
                        }
                        Target::Device(_) => {
                            badge(ui, BadgeKind::Plain, "Stand laut Projekt", false)
                                .on_hover_text("Der Stand stammt aus dem Projekt und ist nicht mit dem Gerät abgeglichen.");
                        }
                        _ => {
                            badge(ui, BadgeKind::Plain, "Auslieferungszustand", false).on_hover_text("Die Werte sind die Standardwerte des Katalogs.");
                        }
                    }
                });
            });
        });

        if let Some(view) = &self.view {
            egui::Frame::new().inner_margin(Margin { left: 24, right: 24, top: 0, bottom: 0 }).show(ui, |ui| {
                if let Some(d) = view.description.as_ref().filter(|d| !d.is_empty()) {
                    ui.add(egui::Label::new(RichText::new(d).color(p.muted)).wrap());
                    ui.add_space(10.0);
                }
                for note in &view.notes {
                    notice_text(ui, note);
                    ui.add_space(10.0);
                }
                let n = view.dormant_links;
                if n > 0 {
                    let one = n == 1;
                    let text = format!(
                        "{n} {}: Sie {} an {} bei den aktuellen Parametern nicht aktiv {}. Sie {} im Projekt und {} wieder, sobald {} zurückkommen.",
                        if one { "Verknüpfung ruht" } else { "Verknüpfungen ruhen" },
                        if one { "hängt" } else { "hängen" },
                        if one { "einem Objekt, das" } else { "Objekten, die" },
                        if one { "ist" } else { "sind" },
                        if one { "bleibt" } else { "bleiben" },
                        if one { "gilt" } else { "gelten" },
                        if one { "das Objekt" } else { "die Objekte" },
                    );
                    notice(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(egui::vec2(ui.available_width() - 100.0, 0.0), Layout::top_down(Align::Min), |ui| {
                                ui.add(egui::Label::new(text).wrap());
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Entfernen").clicked() {
                                    cmds.push(Cmd::RemoveDormant);
                                }
                            });
                        });
                    });
                    ui.add_space(10.0);
                }
            });
        }

        // Reiter
        if let Some(view) = self.view.as_ref().filter(|v| v.unsupported.is_none()) {
            let mut tabs = vec![(Tab::Parameter, "Parameter".to_string(), None), (Tab::Objekte, format!("Kommunikationsobjekte ({})", view.objects.len()), None)];
            if is_device {
                tabs.push((Tab::Gruppen, format!("Gruppenadressen ({})", view.group_address_count), None));
                let n = self.compare.as_ref().map(|c| c.changes.len()).unwrap_or(0);
                tabs.push((
                    Tab::Abgleich,
                    if n > 0 { format!("Abgleich ({n})") } else { "Abgleich".into() },
                    Some("Projekt gegen den eingelesenen Stand des Geräts"),
                ));
            }
            egui::Frame::new().inner_margin(Margin { left: 16, right: 16, top: 0, bottom: 0 }).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (tab, label, tip) in tabs {
                        let active = self.tab == tab;
                        let text = RichText::new(label).size(14.5).color(if active { p.accent_text } else { p.text });
                        let text = if active { text.strong() } else { text };
                        let b = egui::Button::new(text)
                            .frame_when_inactive(active)
                            .fill(if active { p.accent_soft } else { Color32::TRANSPARENT })
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 })
                            .min_size(egui::vec2(0.0, 34.0));
                        let r = ui.add(b);
                        if active {
                            ui.painter().hline(r.rect.x_range(), r.rect.bottom() - 1.5, Stroke::new(3.0, p.accent));
                        }
                        let r = if let Some(tip) = tip { r.on_hover_text(tip) } else { r };
                        if r.clicked() {
                            cmds.push(Cmd::Tab(tab));
                        }
                    }
                });
            });
            ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, p.line));
        }

        // Inhalt
        if self.loading {
            Self::welcome(ui, |ui| {
                ui.label(RichText::new("Wird gelesen …").color(p.muted));
            });
            return;
        }
        if let Some(e) = &self.error {
            let e = e.clone();
            Self::welcome(ui, |ui| {
                ui.label(RichText::new("Keine Parameter").size(20.0).strong());
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(e).color(p.muted)).wrap());
            });
            return;
        }
        let Some(view) = &self.view else { return };
        if let Some(why) = &view.unsupported {
            let a = &view.application;
            let counts = format!(
                "{} {}, {} Parameter, {} Kommunikationsobjekte im Katalog.",
                a.module_count,
                if a.module_count == 1 { "Modul" } else { "Module" },
                a.parameter_count,
                a.object_count
            );
            let why = why.clone();
            Self::welcome(ui, |ui| {
                ui.label(RichText::new("Noch nicht darstellbar").size(20.0).strong());
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(why).color(p.muted)).wrap());
                ui.add_space(14.0);
                ui.label(RichText::new(counts).color(p.muted));
            });
            return;
        }
        match self.tab {
            Tab::Parameter => {
                if let Some(change) = params::show(ui, &mut self.pane, &self.pages, self.only_changed, is_device, &mut self.prefs) {
                    cmds.push(Cmd::SetParam(change.0, change.1));
                }
            }
            Tab::Abgleich if is_device => {
                let state = CompareState {
                    compare: self.compare.as_ref(),
                    error: self.compare_error.as_deref(),
                    gateway: self.status.as_ref().and_then(|s| s.sources.gateway.as_deref()),
                    reading: self.reading,
                    read_result: self.read_result.as_ref(),
                    may_program: self.status.as_ref().is_some_and(|s| s.programming),
                    programming: self.programming,
                };
                if let Some(e) = objects::device_compare(ui, &mut self.prefs, &state) {
                    cmds.push(Cmd::Compare(e));
                }
            }
            Tab::Gruppen if is_device => {
                if let Some(g) = objects::device_groups(ui, &mut self.prefs, &view.objects, &self.names) {
                    cmds.push(Cmd::OpenGroup(g));
                }
            }
            _ => {
                let removed: &[twistedgreen_api::RemovedLink] = if is_device { &view.removed_links } else { &[] };
                for e in objects::object_table(ui, &mut self.prefs, &mut self.filter, &view.objects, removed, is_device, &self.names) {
                    cmds.push(Cmd::Object(e));
                }
            }
        }
    }

    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.sources_dialog {
            match dialogs::sources(ctx, d, self.applying) {
                Some(SourcesAction::Apply(sources)) => self.apply_sources(sources),
                Some(SourcesAction::Close) => self.sources_dialog = None,
                None => {}
            }
        }
        if self.suggestions.is_some() && self.selected_device().is_some() {
            let objects = self.view.as_ref().map(|v| v.objects.clone()).unwrap_or_default();
            let d = self.suggestions.as_mut().unwrap();
            match dialogs::suggestions(ctx, d, &objects, self.suggestions_error.as_deref(), self.applying_suggestions) {
                Some(SuggestionsAction::Apply(links)) => {
                    self.applying_suggestions = true;
                    self.change_device("project_link_many", Report::Suggestions, move |s, id| {
                        let links: Vec<(u32, u16)> = links.iter().map(|(o, a)| (*o, group_number(a))).collect();
                        s.project_link_many(id, &links)
                    });
                }
                Some(SuggestionsAction::Close) => self.suggestions = None,
                None => {}
            }
        }
        if let (Some(d), Some(project)) = (&mut self.linking, &self.project) {
            let groups = all_groups(project);
            match dialogs::link(ctx, d, &groups, self.link_error.as_deref()) {
                Some(LinkAction::Link { address, name, sending }) => {
                    let object = d.object.object.number;
                    self.change_device("project_link", Report::Link, move |s, id| s.project_link(id, object, address, name.as_deref(), sending));
                }
                Some(LinkAction::Close) => self.linking = None,
                None => {}
            }
        }
        if let (Some(plan), Some(Target::Device(d))) = (&self.program_plan, &self.selection) {
            let name = self.view.as_ref().and_then(|v| v.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| d.name.clone());
            match dialogs::program(ctx, plan, self.planning, &name) {
                Some(ProgramAction::Full(full)) => self.plan_program(full),
                Some(ProgramAction::Confirm) => self.program(),
                Some(ProgramAction::Close) => self.program_plan = None,
                None => {}
            }
        }
        if let Some(confirmed) = &mut self.unlock {
            match dialogs::unlock(ctx, confirmed) {
                Some(UnlockAction::Unlock) => self.set_programming(true),
                Some(UnlockAction::Close) => self.unlock = None,
                None => {}
            }
        }
        if self.show_about && dialogs::about(ctx) {
            self.show_about = false;
        }
    }
}

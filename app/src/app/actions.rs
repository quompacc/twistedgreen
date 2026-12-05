//! Ablaeufe der Oberflaeche: Auswahl, Aenderungen, Einlesen, Programmieren, Projekt oeffnen und
//! speichern. Jeder Ablauf gibt einen Auftrag an den Faden der Sitzung und wendet dessen Ergebnis an.

use super::*;

impl App {
    pub(super) fn select(&mut self, target: Target, keep_tab: bool) {
        self.request += 1;
        let mine = self.request;
        self.selection = Some(target.clone());
        self.error = None;
        self.view = None;
        self.pages.clear();
        self.pane = PaneState::default();
        self.filter = ObjectFilter::default();
        self.group_view = None;
        self.compare = None;
        self.compare_error = None;
        self.read_result = None;
        if !keep_tab {
            self.tab = Tab::Parameter;
        }
        self.loading = true;
        self.run(move |core| match target {
            Target::Group(g) => {
                let r = core.call("project_group", |s| s.project_group(g.address));
                Box::new(move |app: &mut App| {
                    if app.request != mine {
                        return;
                    }
                    app.loading = false;
                    match r {
                        Ok(entry) => app.group_view = Some(entry),
                        Err(e) => app.error = Some(e),
                    }
                })
            }
            Target::Device(d) => {
                let r = core.call("project_device", |s| s.project_device(&d.id));
                Box::new(move |app: &mut App| {
                    if app.request != mine {
                        return;
                    }
                    app.loading = false;
                    match r {
                        Ok(view) => {
                            let supported = view.unsupported.is_none();
                            app.set_view(view);
                            if supported {
                                app.load_compare(d.id.clone(), mine);
                            }
                        }
                        Err(e) => app.error = Some(e),
                    }
                })
            }
            Target::Product { product, .. } => {
                let id = product.applications.first().cloned().unwrap_or_default();
                let r = core.call("product", |s| s.product(&id));
                Box::new(move |app: &mut App| {
                    if app.request != mine {
                        return;
                    }
                    app.loading = false;
                    match r {
                        Ok(view) => app.set_view(view),
                        Err(e) => app.error = Some(e),
                    }
                })
            }
        });
    }

    /// Berechnet den Abgleich neu; ein Fehler steht im Reiter, nicht als Meldung ueber allem.
    pub(super) fn load_compare(&self, id: String, mine: u64) {
        self.run(move |core| {
            let r = core.call("project_compare", |s| s.project_compare(&id));
            Box::new(move |app: &mut App| {
                if app.request == mine {
                    app.set_compare(r);
                }
            })
        });
    }

    pub(super) fn set_compare(&mut self, r: Result<CompareView, String>) {
        match r {
            Ok(c) => (self.compare, self.compare_error) = (Some(c), None),
            Err(e) => (self.compare, self.compare_error) = (None, Some(e)),
        }
    }

    pub(super) fn clear_selection(&mut self) {
        self.request += 1;
        self.selection = None;
        self.view = None;
        self.pages.clear();
        self.group_view = None;
        self.error = None;
        self.loading = false;
    }

    pub(super) fn load_catalog(&mut self) {
        if self.catalog.is_some() || self.catalog_loading {
            return;
        }
        self.catalog_loading = true;
        self.catalog_tried = true;
        self.sidebar.invalidate();
        self.run(|core| {
            let r = core.call("catalog", |s| s.catalog());
            Box::new(move |app: &mut App| {
                app.catalog_loading = false;
                match r {
                    Ok(c) => app.catalog = Some(c),
                    Err(e) => app.error = Some(e),
                }
                app.sidebar.invalidate();
            })
        });
    }

    pub(super) fn check_project(&mut self) {
        self.clear_selection();
        self.checking = true;
        self.run(|core| {
            let r = core.call("project_check", |s| s.project_check());
            Box::new(move |app: &mut App| {
                app.checking = false;
                match r {
                    Ok(f) => app.findings = Some(f),
                    Err(e) => app.error = Some(e),
                }
            })
        });
    }

    pub(super) fn open_finding(&mut self, f: Finding) {
        let Some(project) = &self.project else { return };
        let target = if let Some(address) = f.group {
            all_groups(project).into_iter().find(|g| g.address == address).map(|g| Target::Group(g.clone()))
        } else if let Some(id) = &f.device_id {
            all_devices(project).find(|d| d.id == *id).map(|d| Target::Device(d.clone()))
        } else {
            None
        };
        if let Some(t) = target {
            self.select(t, false);
        }
    }

    pub(super) fn open_group(&mut self, text: &str) {
        let group = self.project.as_ref().and_then(|p| all_groups(p).into_iter().find(|g| g.text == text).cloned());
        if let Some(g) = group {
            self.select(Target::Group(g), false);
        }
    }

    pub(super) fn open_device(&mut self, id: &str) {
        let device = self.project.as_ref().and_then(|p| all_devices(p).find(|d| d.id == id).cloned());
        if let Some(d) = device {
            self.tab = Tab::Objekte;
            self.select(Target::Device(d), true);
        }
    }

    pub(super) fn set_programming(&self, on: bool) {
        self.run(move |core| {
            let r = core.call("set_programming", |s| {
                s.programming = on;
                Ok(s.status())
            });
            Box::new(move |app: &mut App| {
                if let Ok(status) = r {
                    app.status = Some(status);
                    if on {
                        app.unlock = None;
                    }
                }
            })
        });
    }

    /// Fuehrt eine Aenderung aus (Umbenennen, Typ setzen) und zeigt danach den neuen Stand.
    pub(super) fn change(&self, command: &'static str, action: impl FnOnce(&mut Session) -> Result<(), String> + Send + 'static) {
        let group = self.selected_group();
        self.run(move |core| {
            let r = core.call(command, action);
            let refreshed = r.is_ok().then(|| refresh_parts(core, group));
            Box::new(move |app: &mut App| match (r, refreshed) {
                (Ok(()), Some(refreshed)) => {
                    app.edit_error = None;
                    app.apply_refresh(refreshed);
                }
                (Err(e), _) => app.edit_error = Some(e),
                _ => {}
            })
        });
    }

    pub(super) fn report(&mut self, report: Report, text: Option<String>) {
        match report {
            Report::Edit => self.edit_error = text,
            Report::Link => self.link_error = text,
            Report::Suggestions => self.suggestions_error = text,
        }
    }

    /// Aendert das gewaehlte Geraet (Parameter, Verknuepfungen). Die Antwort des Kerns ist die neue
    /// Ansicht samt allen Folgen.
    pub(super) fn change_device(
        &self,
        command: &'static str,
        report: Report,
        action: impl FnOnce(&mut Session, &str) -> Result<DeviceView, String> + Send + 'static,
    ) {
        let Some(id) = self.selected_device().map(str::to_string) else { return };
        let mine = self.request;
        self.run(move |core| {
            let r = core.call(command, |s| action(s, &id));
            match r {
                Ok(view) => {
                    let refreshed = refresh_parts(core, None);
                    let compare = core.call("project_compare", |s| s.project_compare(&id));
                    Box::new(move |app: &mut App| {
                        app.report(report, None);
                        if app.selected_device() == Some(id.as_str()) {
                            app.set_view(view);
                        }
                        app.apply_refresh(refreshed);
                        if app.request == mine {
                            app.set_compare(compare);
                        }
                        match report {
                            Report::Link => app.linking = None,
                            Report::Suggestions => {
                                app.applying_suggestions = false;
                                app.suggestions = None;
                            }
                            Report::Edit => {}
                        }
                    })
                }
                Err(e) => Box::new(move |app: &mut App| {
                    app.report(report, Some(e));
                    app.applying_suggestions = false;
                }),
            }
        });
    }

    /// Liest das gewaehlte Geraet vom Bus und gleicht das Projekt mit dem neuen Stand ab.
    pub(super) fn read_from_bus(&mut self) {
        let Some(id) = self.selected_device().map(str::to_string) else { return };
        if self.reading {
            return;
        }
        self.reading = true;
        self.read_result = None;
        let mine = self.request;
        self.run(move |core| {
            let r = core.call("project_bus_read", |s| s.project_bus_read(&id));
            let after = r.is_ok().then(|| (refresh_parts(core, None), core.call("project_compare", |s| s.project_compare(&id))));
            Box::new(move |app: &mut App| {
                app.reading = false;
                let here = app.selected_device() == Some(id.as_str());
                match r {
                    Ok((read, view)) => {
                        if here {
                            app.set_view(view);
                            let notes = if read.notes.is_empty() { String::new() } else { format!(" Hinweise: {}", read.notes.join(" ")) };
                            app.read_result = Some((
                                true,
                                format!(
                                    "Eingelesen: {} Byte in {} s, abgelegt als {}.{notes}",
                                    de_number(read.bytes),
                                    read.seconds.round(),
                                    read.file
                                ),
                            ));
                        }
                        app.image_count += 1;
                        if let Some((refreshed, compare)) = after {
                            app.apply_refresh(refreshed);
                            if app.request == mine {
                                app.set_compare(compare);
                            }
                        }
                    }
                    Err(e) => {
                        if here {
                            app.read_result = Some((false, e));
                        }
                    }
                }
            })
        });
    }

    /// Holt den Plan der Programmierung (beruehrt den Bus nicht) und zeigt ihn zur Bestaetigung.
    pub(super) fn plan_program(&mut self, full: bool) {
        let Some(id) = self.selected_device().map(str::to_string) else { return };
        self.planning = true;
        self.run(move |core| {
            let r = core.call("project_program_plan", |s| s.project_program_plan(&id, full));
            Box::new(move |app: &mut App| {
                app.planning = false;
                match r {
                    Ok(plan) => {
                        app.program_plan = Some(plan);
                        app.read_result = None;
                    }
                    Err(e) => {
                        app.program_plan = None;
                        app.read_result = Some((false, e));
                    }
                }
            })
        });
    }

    /// Programmiert das gewaehlte Geraet. Aufgerufen nur aus dem Bestaetigungsdialog.
    pub(super) fn program(&mut self) {
        let Some(id) = self.selected_device().map(str::to_string) else { return };
        if self.programming {
            return;
        }
        let Some(plan) = self.program_plan.take() else { return };
        self.programming = true;
        self.read_result = None;
        let mine = self.request;
        self.run(move |core| {
            let r = core.call("project_program", |s| s.project_program(&id, &plan.address, plan.full));
            // Auch nach einem Abbruch zeigen, was jetzt gilt.
            let refreshed = refresh_parts(core, None);
            let compare = core.call("project_compare", |s| s.project_compare(&id));
            let images = core.call("devices", |s| s.devices()).map(|l| l.len()).ok();
            Box::new(move |app: &mut App| {
                app.programming = false;
                let here = app.selected_device() == Some(id.as_str());
                match r {
                    Ok((result, view)) => {
                        if here {
                            app.set_view(view);
                            let notes = if result.notes.is_empty() { String::new() } else { format!(" {}", result.notes.join(" ")) };
                            app.read_result = Some(if result.verified {
                                (
                                    true,
                                    format!("Programmiert und geprüft: {} Byte in {} s.{notes}", de_number(result.bytes), result.seconds.round()),
                                )
                            } else {
                                (false, format!("Programmiert, aber die Nachkontrolle ist nicht bestanden.{notes}"))
                            });
                        }
                    }
                    Err(e) => {
                        if here {
                            app.read_result = Some((false, e));
                        }
                    }
                }
                app.apply_refresh(refreshed);
                if app.request == mine {
                    app.set_compare(compare);
                }
                if let Some(n) = images {
                    app.image_count = n;
                }
            })
        });
    }

    pub(super) fn remove_dormant_links(&mut self) {
        let n = self.view.as_ref().map(|v| v.dormant_links).unwrap_or(0);
        let question = format!("{n} ruhende {} endgültig aus dem Projekt entfernen?", if n == 1 { "Verknüpfung" } else { "Verknüpfungen" });
        if dialogs::confirm(&question, "Verknüpfungen entfernen") {
            self.change_device("project_remove_dormant_links", Report::Edit, |s, id| s.project_remove_dormant_links(id));
        }
    }

    pub(super) fn delete_group(&mut self, address: u16) {
        self.run(move |core| {
            let r = core.call("project_delete_group", |s| s.project_delete_group(address));
            let refreshed = r.is_ok().then(|| refresh_parts(core, None));
            Box::new(move |app: &mut App| match (r, refreshed) {
                (Ok(()), Some(refreshed)) => {
                    app.edit_error = None;
                    app.selection = None;
                    app.group_view = None;
                    app.apply_refresh(refreshed);
                }
                (Err(e), _) => app.edit_error = Some(e),
                _ => {}
            })
        });
    }

    pub(super) fn rename(&mut self, what: Rename, name: String) {
        match what {
            Rename::Device(id) => self.change("project_update_device", move |s| s.project_update_device(&id, Some(&name), None)),
            Rename::Group(address) => self.change("project_update_group", move |s| s.project_update_group(address, Some(&name), None, None)),
            Rename::Range { start, end } => self.change("project_rename_range", move |s| s.project_rename_range(start, end, &name)),
            Rename::Area(area) => self.change("project_rename_topology", move |s| s.project_rename_topology(area, None, &name)),
            Rename::Line { area, line } => self.change("project_rename_topology", move |s| s.project_rename_topology(area, Some(line), &name)),
        }
    }

    /// Fuehrt eine Aktion am Projekt aus und liest danach den Stand neu.
    pub(super) fn project_action(&mut self, label: &str, keep_selection: bool, action: impl FnOnce(&mut Core) -> Result<(), String> + Send + 'static) {
        self.busy = Some(label.to_string());
        self.error = None;
        self.run(move |core| {
            let r = action(core);
            let project = r.is_ok().then(|| core.call("project_overview", |s| Ok(s.project_overview())).unwrap_or(None));
            Box::new(move |app: &mut App| {
                app.busy = None;
                match (r, project) {
                    (Ok(()), Some(project)) => {
                        if !keep_selection {
                            app.clear_selection();
                            app.findings = None;
                        }
                        app.set_project(project);
                    }
                    (Err(e), _) => app.error = Some(e),
                    _ => {}
                }
            })
        });
    }

    /// Vor dem Ersetzen eines Projekts mit ungespeicherten Aenderungen nachfragen.
    pub(super) fn may_replace(&self) -> bool {
        match &self.project {
            Some(p) if p.dirty => dialogs::confirm(
                &format!("Das Projekt „{}“ hat ungespeicherte Änderungen. Sie gehen verloren. Trotzdem fortfahren?", p.name),
                "Ungespeicherte Änderungen",
            ),
            _ => true,
        }
    }

    pub(super) fn import_names(&mut self, groups: bool) {
        let Some(path) = dialogs::pick_file(if groups { "Gruppenadressen (CSV)" } else { "Geräte (CSV)" }, &["csv", "txt"]) else { return };
        self.project_action("Namen werden übernommen …", false, move |core| {
            if groups {
                core.call("project_import_group_names", |s| s.project_import_group_names(path.as_ref())).map(|_| ())
            } else {
                core.call("project_import_device_names", |s| s.project_import_device_names(path.as_ref())).map(|_| ())
            }
        });
    }

    pub(super) fn import_ets(&mut self) {
        if !self.may_replace() {
            return;
        }
        if let Some(path) = dialogs::pick_file("ETS-Projekt", &["knxproj"]) {
            self.project_action("ETS-Projekt wird eingelesen …", false, move |core| {
                core.call("project_import_ets", |s| s.project_import_ets(path.as_ref()))
            });
        }
    }

    pub(super) fn new_from_images(&mut self) {
        if !self.may_replace() {
            return;
        }
        self.project_action("Geräte werden übernommen …", false, |core| {
            core.call("project_new", |s| {
                s.project_new("Neues Projekt");
                Ok(())
            })?;
            core.call("project_apply_images", |s| s.project_apply_images()).map(|_| ())
        });
    }

    pub(super) fn apply_images(&mut self) {
        let ok = dialogs::confirm(
            "Für jedes eingelesene Gerät werden Parameter und Verknüpfungen im Projekt durch den Stand des Geräts ersetzt. Fortfahren?",
            "Gerätestände übernehmen",
        );
        if ok {
            self.project_action("Gerätestände werden übernommen …", false, |core| {
                core.call("project_apply_images", |s| s.project_apply_images()).map(|_| ())
            });
        }
    }

    pub(super) fn open_project(&mut self) {
        if !self.may_replace() {
            return;
        }
        if let Some(path) = dialogs::pick_file("Projekt", &["json"]) {
            self.project_action("Projekt wird geöffnet …", false, move |core| core.call("project_open", |s| s.project_open(path.as_ref())));
        }
    }

    pub(super) fn save_project(&mut self, ask_for_path: bool) {
        let Some(project) = &self.project else { return };
        let mut path = None;
        if ask_for_path || project.path.is_none() {
            let suggestion = project.path.clone().unwrap_or_else(|| {
                let mut name = String::new();
                for c in project.name.chars() {
                    if c.is_alphanumeric() || c == '_' || c == '-' {
                        name.push(c);
                    } else if !name.ends_with('_') {
                        name.push('_');
                    }
                }
                format!("{name}.projekt.json")
            });
            let Some(chosen) = dialogs::pick_save_file("Projekt speichern", &suggestion) else { return };
            path = Some(chosen);
        }
        self.project_action("Projekt wird gespeichert …", true, move |core| {
            core.call("project_save", |s| s.project_save(path.as_deref().map(std::path::Path::new))).map(|_| ())
        });
    }

    pub(super) fn close_project(&mut self) {
        if !self.may_replace() {
            return;
        }
        self.project_action("Projekt wird geschlossen …", false, |core| {
            core.call("project_close", |s| {
                s.project_close();
                Ok(())
            })
        });
    }

    pub(super) fn refresh(&mut self) {
        self.clear_selection();
        let sources = self.status.as_ref().map(|s| s.sources.clone());
        self.run(move |core| {
            // Dieselben Quellen noch einmal setzen liest die Kataloge neu ein.
            let status = sources.map(|src| {
                core.call("set_sources", |s| {
                    s.set_sources(src);
                    Ok(s.status())
                })
            });
            let r = reload_parts(core);
            Box::new(move |app: &mut App| {
                if let Some(Err(e)) = status {
                    app.error = Some(e);
                }
                app.apply_reload(r);
            })
        });
    }

    pub(super) fn apply_sources(&mut self, sources: Sources) {
        self.applying = true;
        self.run(move |core| {
            let r = core.call("set_sources", |s| {
                s.set_sources(sources);
                Ok(())
            });
            let reloaded = reload_parts(core);
            Box::new(move |app: &mut App| {
                app.applying = false;
                if let Err(e) = r {
                    app.error = Some(e);
                }
                app.clear_selection();
                app.sources_dialog = None;
                app.apply_reload(reloaded);
            })
        });
    }
}

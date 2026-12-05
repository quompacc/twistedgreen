//! Fenster: Menue, Werkzeugleiste, Seitenleiste, Hauptbereich mit Reitern, Statusleiste, Dialoge.
//! Alle Daten kommen aus der Sitzung; Aenderungen gehen als Auftraege an ihren Faden (`worker`).

use std::collections::HashMap;
use std::sync::Arc;

use egui::{Align, Color32, CornerRadius, Id, Layout, Margin, RichText, Stroke, Ui, ViewportCommand};
use twistedgreen_api::program::ProgramPlan;
use twistedgreen_api::project::{CompareView, ProjectOverview};
use twistedgreen_api::{CatalogView, DeviceView, Finding, GroupAddressEntry, Session, Sources, Status};

use crate::dialogs::{self, LinkAction, LinkDialog, ProgramAction, SourcesAction, SourcesDialog, SuggestionsAction, SuggestionsDialog, UnlockAction};
use crate::objects::{self, CompareEvent, CompareState, GroupEvent, Names, ObjectEvent, ObjectFilter};
use crate::params::{self, Page, PaneState, build_pages, count_params};
use crate::prefs::{Prefs, SIDEBAR};
use crate::produkt;
use crate::theme::{self, Theme, pal};
use crate::tree::{Rename, Sidebar, Target, TreeEvent, all_devices, all_groups};
use crate::widgets::{BadgeKind, badge, de_number, editable_text, icon_colored, icon_image, mono, notice, notice_text, primary_button, splitter, tool_button};
use crate::worker::{Core, Done, Worker};



#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Parameter,
    Objekte,
    Gruppen,
    Abgleich,
}

/// Wohin die Fehlermeldung einer Aenderung am Geraet geht.
#[derive(Clone, Copy)]
enum Report {
    Edit,
    Link,
    Suggestions,
}

/// Was die Oberflaeche ausloesen kann.
enum Cmd {
    ImportEts,
    NewFromImages,
    Open,
    Save(bool),
    CloseProject,
    ApplyImages,
    ImportNames { groups: bool },
    Check,
    ShowSources,
    Refresh,
    Lock,
    ShowUnlock,
    Overview,
    ToggleChanged,
    Theme(Theme),
    About,
    RenameProject(String),
    RenameDevice(String, String),
    Tab(Tab),
    RemoveDormant,
    OpenGroup(String),
    OpenFinding(Finding),
    SetParam(String, String),
    Object(ObjectEvent),
    Group(GroupEvent),
    Compare(CompareEvent),
    Tree(TreeEvent),
    DismissEditError,
}

/// Stand nach dem Neuladen.
struct Reloaded {
    status: Status,
    project: Option<ProjectOverview>,
    images: usize,
}

fn reload_parts(core: &mut Core) -> Reloaded {
    let status = core.call("status", |s| Ok(s.status())).expect("status");
    let project = core.call("project_overview", |s| Ok(s.project_overview())).unwrap_or(None);
    let images = core.call("devices", |s| s.devices()).map(|l| l.len()).unwrap_or(0);
    Reloaded { status, project, images }
}

/// Projekt nach einer Aenderung, dazu die gewaehlte Gruppenadresse.
struct Refreshed {
    project: Option<ProjectOverview>,
    group: Option<GroupAddressEntry>,
}

fn refresh_parts(core: &mut Core, group: Option<u16>) -> Refreshed {
    let project = core.call("project_overview", |s| Ok(s.project_overview())).unwrap_or(None);
    let group = group
        .filter(|a| project.as_ref().is_some_and(|p| all_groups(p).iter().any(|g| g.address == *a)))
        .and_then(|a| core.call("project_group", |s| s.project_group(a)).ok());
    Refreshed { project, group }
}

/// Gruppenadresse in Textform ("1/2/3") als Zahl.
fn group_number(text: &str) -> u16 {
    let mut it = text.split('/').map(|p| p.parse::<u16>().unwrap_or(0));
    let (main, middle, sub) = (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0));
    (main << 11) | (middle << 8) | sub
}

pub struct App {
    worker: Worker,
    prefs: Prefs,
    sidebar: Sidebar,
    status: Option<Status>,
    project: Option<ProjectOverview>,
    /// Namen der Gruppenadressen laut Projekt, nach Adresse in Textform.
    names: Names,
    image_count: usize,
    catalog: Option<Arc<CatalogView>>,
    catalog_loading: bool,
    /// Der Katalog wurde seit dem letzten Neuladen schon einmal angefordert.
    catalog_tried: bool,
    selection: Option<Target>,
    view: Option<DeviceView>,
    pages: Vec<Page>,
    pane: PaneState,
    filter: ObjectFilter,
    group_view: Option<GroupAddressEntry>,
    // Abgleich des gewaehlten Geraets mit seinem eingelesenen Stand (oder warum es keinen gibt).
    compare: Option<CompareView>,
    compare_error: Option<String>,
    // Objekt, fuer das gerade eine Gruppenadresse gewaehlt wird, und warum die letzte Wahl nicht ging.
    linking: Option<LinkDialog>,
    link_error: Option<String>,
    // Sammeldialog: alle Vorschlaege des gewaehlten Geraets.
    suggestions: Option<SuggestionsDialog>,
    suggestions_error: Option<String>,
    applying_suggestions: bool,
    // Einlesen vom Bus: laeuft gerade, und was das letzte Mal herauskam.
    reading: bool,
    read_result: Option<(bool, String)>,
    // Programmieren: der Plan, der gerade zur Bestaetigung gezeigt wird, und ob gerade geschrieben wird.
    program_plan: Option<ProgramPlan>,
    planning: bool,
    programming: bool,
    // Ergebnis der Projektpruefung; `None`, solange nicht geprueft wurde.
    findings: Option<Vec<Finding>>,
    checking: bool,
    tab: Tab,
    loading: bool,
    busy: Option<String>,
    error: Option<String>,
    // Fehlgeschlagene Aenderung (z. B. ungueltiger Datenpunkttyp); bleibt stehen, bis die naechste gelingt.
    edit_error: Option<String>,
    sources_dialog: Option<SourcesDialog>,
    show_about: bool,
    // Freischalten des Programmierens: Dialog offen mit dem Haken "Risiko bestaetigt".
    unlock: Option<bool>,
    applying: bool,
    only_changed: bool,
    request: u64,
    title: String,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, worker: Worker, start_device: Option<String>) -> Self {
        let prefs = Prefs::load(cc.storage);
        theme::install(&cc.egui_ctx, prefs.theme);
        let app = App {
            worker,
            prefs,
            sidebar: Sidebar::default(),
            status: None,
            project: None,
            names: HashMap::new(),
            image_count: 0,
            catalog: None,
            catalog_loading: false,
            catalog_tried: false,
            selection: None,
            view: None,
            pages: Vec::new(),
            pane: PaneState::default(),
            filter: ObjectFilter::default(),
            group_view: None,
            compare: None,
            compare_error: None,
            linking: None,
            link_error: None,
            suggestions: None,
            suggestions_error: None,
            applying_suggestions: false,
            reading: false,
            read_result: None,
            program_plan: None,
            planning: false,
            programming: false,
            findings: None,
            checking: false,
            tab: Tab::Parameter,
            loading: false,
            busy: None,
            error: None,
            edit_error: None,
            sources_dialog: None,
            show_about: false,
            unlock: None,
            applying: false,
            only_changed: false,
            request: 0,
            title: String::new(),
        };
        app.worker.run(move |core| {
            let r = reload_parts(core);
            Box::new(move |app: &mut App| {
                app.apply_reload(r);
                // Geraet, das beim Start geoeffnet werden soll (Kommandozeile `--geraet`).
                let wanted = start_device.and_then(|w| {
                    app.project.as_ref().and_then(|p| all_devices(p).find(|d| d.id == w || d.address.as_deref() == Some(w.as_str())).cloned())
                });
                if let Some(device) = wanted {
                    app.select(Target::Device(device), true);
                }
            })
        });
        app
    }

    /// Ein Auftrag ist mit einem Abbruch geendet.
    pub fn internal_error(&mut self, text: String) {
        self.busy = None;
        self.loading = false;
        self.reading = false;
        self.programming = false;
        self.planning = false;
        self.checking = false;
        self.applying = false;
        self.applying_suggestions = false;
        self.catalog_loading = false;
        self.error = Some(format!("Interner Fehler: {text}"));
    }

    fn run(&self, job: impl FnOnce(&mut Core) -> Done + Send + 'static) {
        self.worker.run(job);
    }

    fn set_project(&mut self, project: Option<ProjectOverview>) {
        self.names = project.as_ref().map(|p| all_groups(p).into_iter().map(|g| (g.text.clone(), g.name.clone())).collect()).unwrap_or_default();
        self.project = project;
        self.sidebar.invalidate();
    }

    fn set_view(&mut self, view: DeviceView) {
        self.pages = build_pages(&view.parameters);
        self.view = Some(view);
    }

    fn apply_reload(&mut self, r: Reloaded) {
        self.status = Some(r.status);
        self.catalog = None;
        self.catalog_tried = false;
        self.set_project(r.project);
        self.image_count = r.images;
    }

    fn selected_device(&self) -> Option<&str> {
        match &self.selection {
            Some(Target::Device(d)) => Some(&d.id),
            _ => None,
        }
    }

    /// Gleicht nach einem neuen Projektstand die Auswahl ab.
    fn apply_refresh(&mut self, r: Refreshed) {
        self.set_project(r.project);
        let Some(project) = &self.project else { return };
        match &self.selection {
            Some(Target::Device(d)) => {
                if let Some(device) = all_devices(project).find(|x| x.id == d.id) {
                    self.selection = Some(Target::Device(device.clone()));
                }
            }
            Some(Target::Group(g)) => {
                if let Some(group) = all_groups(project).into_iter().find(|x| x.address == g.address) {
                    self.selection = Some(Target::Group(group.clone()));
                    if let Some(entry) = r.group {
                        self.group_view = Some(entry);
                    }
                }
            }
            _ => {}
        }
    }

    fn selected_group(&self) -> Option<u16> {
        match &self.selection {
            Some(Target::Group(g)) => Some(g.address),
            _ => None,
        }
    }

    fn select(&mut self, target: Target, keep_tab: bool) {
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
    fn load_compare(&self, id: String, mine: u64) {
        self.run(move |core| {
            let r = core.call("project_compare", |s| s.project_compare(&id));
            Box::new(move |app: &mut App| {
                if app.request == mine {
                    app.set_compare(r);
                }
            })
        });
    }

    fn set_compare(&mut self, r: Result<CompareView, String>) {
        match r {
            Ok(c) => (self.compare, self.compare_error) = (Some(c), None),
            Err(e) => (self.compare, self.compare_error) = (None, Some(e)),
        }
    }

    fn clear_selection(&mut self) {
        self.request += 1;
        self.selection = None;
        self.view = None;
        self.pages.clear();
        self.group_view = None;
        self.error = None;
        self.loading = false;
    }

    fn load_catalog(&mut self) {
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

    fn check_project(&mut self) {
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

    fn open_finding(&mut self, f: Finding) {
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

    fn open_group(&mut self, text: &str) {
        let group = self.project.as_ref().and_then(|p| all_groups(p).into_iter().find(|g| g.text == text).cloned());
        if let Some(g) = group {
            self.select(Target::Group(g), false);
        }
    }

    fn open_device(&mut self, id: &str) {
        let device = self.project.as_ref().and_then(|p| all_devices(p).find(|d| d.id == id).cloned());
        if let Some(d) = device {
            self.tab = Tab::Objekte;
            self.select(Target::Device(d), true);
        }
    }

    fn set_programming(&self, on: bool) {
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
    fn change(&self, command: &'static str, action: impl FnOnce(&mut Session) -> Result<(), String> + Send + 'static) {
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

    fn report(&mut self, report: Report, text: Option<String>) {
        match report {
            Report::Edit => self.edit_error = text,
            Report::Link => self.link_error = text,
            Report::Suggestions => self.suggestions_error = text,
        }
    }

    /// Aendert das gewaehlte Geraet (Parameter, Verknuepfungen). Die Antwort des Kerns ist die neue
    /// Ansicht samt allen Folgen.
    fn change_device(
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
    fn read_from_bus(&mut self) {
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
    fn plan_program(&mut self, full: bool) {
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
    fn program(&mut self) {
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

    fn remove_dormant_links(&mut self) {
        let n = self.view.as_ref().map(|v| v.dormant_links).unwrap_or(0);
        let question = format!("{n} ruhende {} endgültig aus dem Projekt entfernen?", if n == 1 { "Verknüpfung" } else { "Verknüpfungen" });
        if dialogs::confirm(&question, "Verknüpfungen entfernen") {
            self.change_device("project_remove_dormant_links", Report::Edit, |s, id| s.project_remove_dormant_links(id));
        }
    }

    fn delete_group(&mut self, address: u16) {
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

    fn rename(&mut self, what: Rename, name: String) {
        match what {
            Rename::Device(id) => self.change("project_update_device", move |s| s.project_update_device(&id, Some(&name), None)),
            Rename::Group(address) => self.change("project_update_group", move |s| s.project_update_group(address, Some(&name), None, None)),
            Rename::Range { start, end } => self.change("project_rename_range", move |s| s.project_rename_range(start, end, &name)),
            Rename::Area(area) => self.change("project_rename_topology", move |s| s.project_rename_topology(area, None, &name)),
            Rename::Line { area, line } => self.change("project_rename_topology", move |s| s.project_rename_topology(area, Some(line), &name)),
        }
    }

    /// Fuehrt eine Aktion am Projekt aus und liest danach den Stand neu.
    fn project_action(&mut self, label: &str, keep_selection: bool, action: impl FnOnce(&mut Core) -> Result<(), String> + Send + 'static) {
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
    fn may_replace(&self) -> bool {
        match &self.project {
            Some(p) if p.dirty => dialogs::confirm(
                &format!("Das Projekt „{}“ hat ungespeicherte Änderungen. Sie gehen verloren. Trotzdem fortfahren?", p.name),
                "Ungespeicherte Änderungen",
            ),
            _ => true,
        }
    }

    fn import_names(&mut self, groups: bool) {
        let Some(path) = dialogs::pick_file(if groups { "Gruppenadressen (CSV)" } else { "Geräte (CSV)" }, &["csv", "txt"]) else { return };
        self.project_action("Namen werden übernommen …", false, move |core| {
            if groups {
                core.call("project_import_group_names", |s| s.project_import_group_names(path.as_ref())).map(|_| ())
            } else {
                core.call("project_import_device_names", |s| s.project_import_device_names(path.as_ref())).map(|_| ())
            }
        });
    }

    fn import_ets(&mut self) {
        if !self.may_replace() {
            return;
        }
        if let Some(path) = dialogs::pick_file("ETS-Projekt", &["knxproj"]) {
            self.project_action("ETS-Projekt wird eingelesen …", false, move |core| {
                core.call("project_import_ets", |s| s.project_import_ets(path.as_ref()))
            });
        }
    }

    fn new_from_images(&mut self) {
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

    fn apply_images(&mut self) {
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

    fn open_project(&mut self) {
        if !self.may_replace() {
            return;
        }
        if let Some(path) = dialogs::pick_file("Projekt", &["json"]) {
            self.project_action("Projekt wird geöffnet …", false, move |core| core.call("project_open", |s| s.project_open(path.as_ref())));
        }
    }

    fn save_project(&mut self, ask_for_path: bool) {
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

    fn close_project(&mut self) {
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

    fn refresh(&mut self) {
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

    fn apply_sources(&mut self, sources: Sources) {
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

    fn set_theme(&mut self, ctx: &egui::Context, theme: Theme) {
        self.prefs.theme = theme;
        ctx.set_theme(theme.preference());
    }

    fn handle(&mut self, ctx: &egui::Context, cmd: Cmd) {
        match cmd {
            Cmd::ImportEts => self.import_ets(),
            Cmd::NewFromImages => self.new_from_images(),
            Cmd::Open => self.open_project(),
            Cmd::Save(ask) => self.save_project(ask),
            Cmd::CloseProject => self.close_project(),
            Cmd::ApplyImages => self.apply_images(),
            Cmd::ImportNames { groups } => self.import_names(groups),
            Cmd::Check => self.check_project(),
            Cmd::ShowSources => {
                if let Some(status) = &self.status {
                    self.sources_dialog = Some(SourcesDialog::new(&status.sources));
                }
            }
            Cmd::Refresh => self.refresh(),
            Cmd::Lock => self.set_programming(false),
            Cmd::ShowUnlock => self.unlock = Some(false),
            Cmd::Overview => self.clear_selection(),
            Cmd::ToggleChanged => self.only_changed = !self.only_changed,
            Cmd::Theme(t) => self.set_theme(ctx, t),
            Cmd::About => self.show_about = true,
            Cmd::RenameProject(name) => self.change("project_rename", move |s| s.project_rename(&name)),
            Cmd::RenameDevice(id, name) => self.change("project_update_device", move |s| s.project_update_device(&id, Some(&name), None)),
            Cmd::Tab(t) => self.tab = t,
            Cmd::RemoveDormant => self.remove_dormant_links(),
            Cmd::OpenGroup(text) => self.open_group(&text),
            Cmd::OpenFinding(f) => self.open_finding(f),
            Cmd::SetParam(ref_id, value) => {
                self.change_device("project_set_parameter", Report::Edit, move |s, id| s.project_set_parameter(id, &ref_id, &value))
            }
            Cmd::Object(e) => match e {
                ObjectEvent::Group(g) => self.open_group(&g),
                ObjectEvent::Add(o) => {
                    self.link_error = None;
                    self.linking = Some(LinkDialog::new(o));
                }
                ObjectEvent::Unlink(o, g) => {
                    let a = group_number(&g);
                    self.change_device("project_unlink", Report::Edit, move |s, id| s.project_unlink(id, o, a));
                }
                ObjectEvent::Sending(o, g) => {
                    let a = group_number(&g);
                    self.change_device("project_set_sending", Report::Edit, move |s, id| s.project_set_sending(id, o, a));
                }
                ObjectEvent::Suggestions => {
                    self.suggestions_error = None;
                    self.suggestions = Some(SuggestionsDialog::default());
                }
            },
            Cmd::Group(e) => {
                let Some(address) = self.group_view.as_ref().map(|g| g.address) else { return };
                match e {
                    GroupEvent::Device(id) => self.open_device(&id),
                    GroupEvent::Name(name) => self.change("project_update_group", move |s| s.project_update_group(address, Some(&name), None, None)),
                    GroupEvent::Datapoint(dpt) => {
                        self.change("project_update_group", move |s| s.project_update_group(address, None, Some(&dpt), None))
                    }
                    GroupEvent::Delete => self.delete_group(address),
                }
            }
            Cmd::Compare(CompareEvent::Read) => self.read_from_bus(),
            Cmd::Compare(CompareEvent::Program) => self.plan_program(false),
            Cmd::Tree(e) => match e {
                TreeEvent::Select(t) => self.select(t, false),
                TreeEvent::Catalog => self.load_catalog(),
                TreeEvent::Rename(what, name) => self.rename(what, name),
            },
            Cmd::DismissEditError => self.edit_error = None,
        }
    }

    // -----------------------------------------------------------------------------------------
    // Zeichnen

    fn menu(&self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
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

    fn toolbar(&self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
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

    fn statusbar(&self, ui: &mut Ui) {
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

    fn welcome(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
        let top = ui.available_height() * 0.12;
        ui.add_space(top);
        ui.vertical_centered(|ui| {
            ui.set_max_width(600.0);
            add(ui);
        });
    }

    fn main_area(&mut self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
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

    fn overview(&mut self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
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

    fn device_area(&mut self, ui: &mut Ui, selection: &Target, cmds: &mut Vec<Cmd>) {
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

    fn dialogs(&mut self, ctx: &egui::Context) {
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        for done in self.worker.finished() {
            done(self);
        }
        let ctx = ui.ctx().clone();
        // Ist der Katalog-Bereich aufgeklappt, wird der Katalog gleich gelesen.
        if self.status.is_some() && !self.prefs.closed.get("katalog").copied().unwrap_or(false) && self.catalog.is_none() && !self.catalog_tried {
            self.load_catalog();
        }
        let title = match &self.project {
            Some(p) => format!("{}{} – {}", p.name, if p.dirty { " *" } else { "" }, produkt::NAME),
            None => format!("{} – Inbetriebnahme für KNX", produkt::NAME),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        let p = pal(ui);
        let mut cmds = Vec::new();
        egui::Panel::top("menue").frame(egui::Frame::new().fill(p.panel_2).inner_margin(Margin::symmetric(8, 2))).show(ui, |ui| self.menu(ui, &mut cmds));
        egui::Panel::top("werkzeuge").frame(egui::Frame::new().fill(p.panel).inner_margin(Margin::symmetric(10, 5))).show(ui, |ui| self.toolbar(ui, &mut cmds));
        egui::Panel::bottom("statusleiste")
            .frame(egui::Frame::new().fill(p.panel_2).inner_margin(Margin::symmetric(14, 5)))
            .show(ui, |ui| self.statusbar(ui));

        // Seitenleiste mit ziehbarem Rand
        egui::Panel::left("seitenleiste")
            .exact_size(self.prefs.sidebar_width)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.panel))
            .show(ui, |ui| {
                let catalog = self.catalog.clone();
                let selected = self.selection.as_ref().map(Target::key);
                let events = self.sidebar.show(ui, &mut self.prefs, self.project.as_ref(), catalog.as_deref(), self.catalog_loading, selected.as_deref());
                cmds.extend(events.into_iter().map(Cmd::Tree));
            });
        egui::Panel::left("seitenleiste-trenner").exact_size(7.0).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(p.panel)).show(
            ui,
            |ui| {
                let rect = ui.max_rect();
                let r = splitter(ui, Id::unique("seitenleiste-trenner"), rect, true, "Breite der Seitenleiste");
                if r.dragged() {
                    self.prefs.sidebar_width = (self.prefs.sidebar_width + r.drag_delta().x).clamp(200.0, 800.0).round();
                }
                if r.double_clicked() {
                    self.prefs.sidebar_width = SIDEBAR;
                }
            },
        );
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.panel)).show(ui, |ui| self.main_area(ui, &mut cmds));

        self.dialogs(&ctx);
        for cmd in cmds {
            self.handle(&ctx, cmd);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.prefs.save(storage);
    }
}

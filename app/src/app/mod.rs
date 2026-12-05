//! Fenster: Menue, Werkzeugleiste, Seitenleiste, Hauptbereich mit Reitern, Statusleiste, Dialoge.
//! Alle Daten kommen aus der Sitzung; Aenderungen gehen als Auftraege an ihren Faden (`worker`).
//! Hier Zustand, Start und Hauptschleife; die Ablaeufe stehen in `actions`, das Zeichnen in `draw`.

mod actions;
mod draw;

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

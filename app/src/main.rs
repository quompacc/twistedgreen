//! TwistedGreen: native Oberflaeche (egui) um die Sitzungsschicht `twistedgreen-api`.
//!
//! Die Oberflaeche enthaelt selbst keine KNX-Logik; alle Daten kommen fertig aufbereitet aus
//! `twistedgreen_api::Session`. Die Sitzung laeuft in einem eigenen Faden (`worker`), damit
//! Einlesen und Programmieren die Oberflaeche nicht anhalten. Die Datenquellen und das zuletzt
//! geoeffnete Projekt merkt sich die Anwendung in ihrer Konfigurationsdatei. Beim Start lassen sie
//! sich auf der Kommandozeile vorgeben:
//! `twistedgreen-app --katalog <Pfad>... --abbilder <Ordner> --schalter <Datei> --projekt <Datei> --schnittstelle <IP> [--geraet <Adresse>] [--programmieren]`.
//! Mit der Umgebungsvariable `KNX_APP_PROTOKOLL` schreibt die Anwendung jeden Aufruf der
//! Sitzung auf die Fehlerausgabe.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use twistedgreen_api::{Session, Sources};

mod app;
mod dialogs;
mod objects;
mod params;
mod prefs;
mod theme;
mod tree;
mod widgets;
mod worker;

/// Name und Kurzbeschreibung des Werkzeugs an einer einzigen Stelle.
/// Name entschieden 2026-11-29: TwistedGreen (Twisted Pair + gruenes KNX-Kabel).
pub mod produkt {
    pub const NAME: &str = "TwistedGreen";
    pub const UNTERTITEL: &str = "Freies Inbetriebnahme-Werkzeug für KNX";
    /// Aus dem Paket, damit sie nie von der Paketversion abweicht.
    pub const VERSION: &str = env!("CARGO_PKG_VERSION");
    pub const HINWEIS: &str = "Kein Produkt der KNX Association. KNX ist eine eingetragene Marke der KNX Association cvba und wird hier nur genannt, um den Zweck zu beschreiben.";
    /// Kennung wie in frueheren Versionen, damit gemerkte Quellen erhalten bleiben.
    pub const KENNUNG: &str = "io.github.twistedgreen";
}

/// Wert einer einzelnen Angabe wie `--geraet 1.1.12`.
fn arg_value(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// Quellen von der Kommandozeile; `None`, wenn dort keine angegeben sind.
fn sources_from_args() -> Option<Sources> {
    let mut sources = Sources::default();
    let mut current: Option<String> = None;
    let mut any = false;
    for arg in std::env::args().skip(1) {
        if arg.starts_with("--") {
            current = Some(arg);
            continue;
        }
        match current.as_deref() {
            Some("--katalog") => sources.catalogs.push(PathBuf::from(arg)),
            Some("--abbilder") => sources.dumps = Some(PathBuf::from(arg)),
            Some("--schalter") => sources.switches = Some(PathBuf::from(arg)),
            Some("--projekt") => sources.project = Some(PathBuf::from(arg)),
            Some("--schnittstelle") => sources.gateway = Some(arg),
            _ => continue,
        }
        any = true;
    }
    any.then_some(sources)
}

fn main() -> eframe::Result {
    let config_file = dirs::config_dir().map(|d| d.join(produkt::KENNUNG).join("quellen.json"));
    let saved = config_file
        .as_ref()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<Sources>(&t).ok());
    let sources = sources_from_args().or(saved).unwrap_or_default();
    let start_device = arg_value("--geraet");

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../icons/icon.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("{} – Inbetriebnahme für KNX", produkt::NAME))
        .with_app_id(produkt::KENNUNG)
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([960.0, 600.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        produkt::NAME,
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            // Die Kataloge zu lesen dauert; das geschieht schon im Faden der Sitzung.
            let worker = worker::Worker::start(cc.egui_ctx.clone(), config_file, move || {
                let mut session = Session::new(sources);
                // Programmieren nur, wenn es beim Start ausdruecklich freigegeben wird.
                session.programming = std::env::args().any(|a| a == "--programmieren");
                session
            });
            Ok(Box::new(app::App::new(cc, worker, start_device)))
        }),
    )
}

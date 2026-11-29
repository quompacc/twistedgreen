//! Tauri-Anwendung: duenne Huelle um die Sitzungsschicht `twistedgreen-api`.
//!
//! Die Oberflaeche ruft einen einzigen Befehl `call` auf und nennt darin, was sie will; die
//! Zuordnung steht in `twistedgreen_api::dispatch`. Die Datenquellen und das zuletzt geoeffnete Projekt
//! merkt sich die Anwendung in ihrer Konfigurationsdatei. Beim Start lassen sie sich auf der
//! Kommandozeile vorgeben:
//! `twistedgreen-app --katalog <Pfad>... --abbilder <Ordner> --schalter <Datei> --projekt <Datei> --schnittstelle <IP> [--geraet <Adresse>]`.
//! Mit der Umgebungsvariable `KNX_APP_PROTOKOLL` schreibt die Anwendung jeden Aufruf der
//! Oberflaeche auf die Fehlerausgabe.

use std::path::PathBuf;
use std::sync::Mutex;

use twistedgreen_api::dispatch;
use twistedgreen_api::{Session, Sources};
use tauri::{Manager, State};

struct AppState {
    session: Mutex<Session>,
    config_file: Option<PathBuf>,
    /// Geraet, das beim Start geoeffnet werden soll (`--geraet`).
    start_device: Option<String>,
}

/// Merkt sich Quellen und zuletzt geoeffnetes Projekt fuer den naechsten Start.
fn persist(state: &State<AppState>, session: &Session) -> Result<(), String> {
    if let Some(file) = &state.config_file {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(session.sources()).map_err(|e| e.to_string())?;
        std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(())
}

#[tauri::command(async)]
fn call(state: State<AppState>, command: String, args: serde_json::Value) -> Result<serde_json::Value, String> {
    // Ein Abbruch in einem frueheren Aufruf soll die Anwendung nicht dauerhaft sperren.
    let mut session = state.session.lock().unwrap_or_else(|e| e.into_inner());
    let result = dispatch::call(&mut session, &command, &args);
    if std::env::var_os("KNX_APP_PROTOKOLL").is_some() {
        match &result {
            Ok(_) => eprintln!("[twistedgreen-app] {command}: ok"),
            Err(e) => eprintln!("[twistedgreen-app] {command}: FEHLER {e}"),
        }
    }
    if result.is_ok() && dispatch::changes_settings(&command) {
        persist(&state, &session)?;
    }
    result
}

#[tauri::command]
fn start_device(state: State<AppState>) -> Option<String> {
    state.start_device.clone()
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let config_file = app.path().app_config_dir().ok().map(|d| d.join("quellen.json"));
            let saved = config_file
                .as_ref()
                .and_then(|f| std::fs::read_to_string(f).ok())
                .and_then(|t| serde_json::from_str::<Sources>(&t).ok());
            let sources = sources_from_args().or(saved).unwrap_or_default();
            let mut session = Session::new(sources);
            // Programmieren nur, wenn es beim Start ausdruecklich freigegeben wird.
            session.programming = std::env::args().any(|a| a == "--programmieren");
            app.manage(AppState { session: Mutex::new(session), config_file, start_device: arg_value("--geraet") });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, start_device])
        .run(tauri::generate_context!())
        .expect("Die Anwendung konnte nicht gestartet werden");
}

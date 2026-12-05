//! Faden der Sitzung: Die Oberflaeche reicht Auftraege herein, der Faden fuehrt sie der Reihe nach
//! aus und schickt je Auftrag eine Fortsetzung zurueck, die die Oberflaeche auf ihren Zustand
//! anwendet. So bleibt die Oberflaeche bedienbar, waehrend ein Geraet gelesen oder programmiert
//! wird, und die Sitzung wird nie von zwei Stellen zugleich benutzt.

use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use twistedgreen_api::Session;

use crate::app::App;

/// Was nach einem Auftrag mit der Oberflaeche geschieht.
pub type Done = Box<dyn FnOnce(&mut App) + Send>;
type Job = Box<dyn FnOnce(&mut Core) -> Done + Send>;

/// Befehle, nach denen sich die gemerkten Einstellungen (Quellen, zuletzt geoeffnetes Projekt)
/// geaendert haben koennen.
fn changes_settings(command: &str) -> bool {
    matches!(command, "set_sources" | "project_open" | "project_save" | "project_close")
}

/// Die Sitzung samt dem, was der Faden ausser ihr braucht.
pub struct Core {
    session: Session,
    config_file: Option<PathBuf>,
}

impl Core {
    /// Ein Aufruf der Sitzung. `command` ist sein Name (wie die Methode der Sitzung): fuer das
    /// Protokoll (`KNX_APP_PROTOKOLL`) und um nach Aenderungen der Quellen oder des Projekts die
    /// Einstellungen zu speichern.
    pub fn call<T>(&mut self, command: &str, f: impl FnOnce(&mut Session) -> Result<T, String>) -> Result<T, String> {
        let result = f(&mut self.session);
        if std::env::var_os("KNX_APP_PROTOKOLL").is_some() {
            match &result {
                Ok(_) => eprintln!("[twistedgreen-app] {command}: ok"),
                Err(e) => eprintln!("[twistedgreen-app] {command}: FEHLER {e}"),
            }
        }
        if result.is_ok() && changes_settings(command) {
            self.persist()?;
        }
        result
    }

    /// Merkt sich Quellen und zuletzt geoeffnetes Projekt fuer den naechsten Start.
    fn persist(&self) -> Result<(), String> {
        if let Some(file) = &self.config_file {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            let text = serde_json::to_string_pretty(self.session.sources()).map_err(|e| e.to_string())?;
            std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        }
        Ok(())
    }
}

pub struct Worker {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

impl Worker {
    /// Startet den Faden. Die Sitzung entsteht erst dort, weil das Lesen der Kataloge dauert.
    pub fn start(ctx: egui::Context, config_file: Option<PathBuf>, make: impl FnOnce() -> Session + Send + 'static) -> Self {
        let (jobs, inbox) = channel::<Job>();
        let (outbox, done) = channel::<Done>();
        std::thread::Builder::new()
            .name("sitzung".into())
            .spawn(move || {
                let mut core = Core { session: make(), config_file };
                for job in inbox {
                    // Ein Abbruch in einem Auftrag soll die Anwendung nicht dauerhaft sperren.
                    let result = std::panic::catch_unwind(AssertUnwindSafe(|| job(&mut core)));
                    let next: Done = match result {
                        Ok(next) => next,
                        Err(panic) => {
                            let text = panic
                                .downcast_ref::<String>()
                                .cloned()
                                .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                                .unwrap_or_else(|| "unbekannte Ursache".into());
                            Box::new(move |app: &mut App| app.internal_error(text))
                        }
                    };
                    if outbox.send(next).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .expect("Der Faden der Sitzung liess sich nicht starten");
        Worker { jobs, done }
    }

    /// Gibt einen Auftrag an die Sitzung.
    pub fn run(&self, job: impl FnOnce(&mut Core) -> Done + Send + 'static) {
        let _ = self.jobs.send(Box::new(job));
    }

    /// Fortsetzungen erledigter Auftraege, ohne zu warten.
    pub fn finished(&self) -> Vec<Done> {
        self.done.try_iter().collect()
    }
}

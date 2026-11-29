//! Zugriff auf Katalog- und Projektarchive (`.knxprod`, `.knxproj`).
//!
//! Beide sind ZIP-Dateien mit demselben Aufbau: `knx_master.xml` und je Hersteller ein Ordner
//! `M-xxxx` mit `Catalog.xml`, `Hardware.xml` und den Applikationsprogrammen.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

use zip::ZipArchive;

use crate::app::read_application;
use crate::diag::{Cx, Kind};
use crate::hardware::{read_catalog, read_hardware};
use crate::master::read_master;
use crate::model::{AppProgram, DynItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Master,
    Application,
    Hardware,
    Catalog,
    Baggages,
    /// Beigepackte Datei eines Herstellers (Hilfe, Bilder ...).
    Baggage,
    Signature,
    Project,
    Other,
}

pub fn classify(name: &str) -> FileKind {
    let base = name.rsplit('/').next().unwrap_or(name);
    let in_manufacturer = name.starts_with("M-");
    if name == "knx_master.xml" {
        FileKind::Master
    } else if base.ends_with(".signature") {
        FileKind::Signature
    } else if name.starts_with("P-") {
        FileKind::Project
    } else if in_manufacturer && name.contains("/Baggages/") {
        FileKind::Baggage
    } else if in_manufacturer && base == "Hardware.xml" {
        FileKind::Hardware
    } else if in_manufacturer && base == "Catalog.xml" {
        FileKind::Catalog
    } else if in_manufacturer && base == "Baggages.xml" {
        FileKind::Baggages
    } else if in_manufacturer && base.starts_with("M-") && base.contains("_A-") && base.ends_with(".xml") {
        FileKind::Application
    } else {
        FileKind::Other
    }
}

pub struct Archive {
    pub path: PathBuf,
    zip: ZipArchive<File>,
    pub names: Vec<String>,
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let zip = ZipArchive::new(file).map_err(|e| format!("{}: kein lesbares ZIP ({e})", path.display()))?;
        let mut names = Vec::new();
        for n in zip.file_names() {
            match n {
                Ok(n) => names.push(n.into_owned()),
                Err(e) => return Err(format!("{}: Dateiname nicht lesbar ({e})", path.display())),
            }
        }
        Ok(Archive { path: path.to_path_buf(), zip, names })
    }

    pub fn read_bytes(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let mut f = self.zip.by_name(name).map_err(|e| e.to_string())?;
        let mut buf = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        Ok(buf)
    }

    /// Liest eine XML-Datei als Text (UTF-8 oder UTF-16, mit oder ohne BOM).
    pub fn read_text(&mut self, name: &str) -> Result<String, String> {
        decode(self.read_bytes(name)?)
    }
}

fn decode(bytes: Vec<u8>) -> Result<String, String> {
    let utf16 = |b: &[u8], le: bool| -> Result<String, String> {
        let units: Vec<u16> = b
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        String::from_utf16(&units).map_err(|e| format!("UTF-16 ungueltig ({e})"))
    };
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8(bytes[3..].to_vec()).map_err(|e| format!("UTF-8 ungueltig ({e})"))
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        utf16(&bytes[2..], true)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        utf16(&bytes[2..], false)
    } else {
        String::from_utf8(bytes).map_err(|e| format!("UTF-8 ungueltig ({e})"))
    }
}

/// Kennzahlen eines gelesenen Applikationsprogramms.
#[derive(Debug, Clone)]
pub struct AppSummary {
    pub id: String,
    pub name: String,
    pub mask_version: String,
    pub load_procedure_style: String,
    pub params: usize,
    pub refs: usize,
    pub com_objects: usize,
    pub dyn_nodes: usize,
    pub module_defs: usize,
    pub problems: u64,
    pub millis: u128,
}

fn count_dyn(items: &[DynItem]) -> usize {
    items
        .iter()
        .map(|i| {
            1 + match i {
                DynItem::Channel(c) => count_dyn(&c.items),
                DynItem::IndependentBlock(v) => count_dyn(v),
                DynItem::Block(b) => count_dyn(&b.items),
                DynItem::Choose(c) => c.whens.iter().map(|w| 1 + count_dyn(&w.items)).sum(),
                DynItem::Repeat(r) => count_dyn(&r.items),
                _ => 0,
            }
        })
        .sum()
}

impl AppSummary {
    fn of(app: &AppProgram, problems: u64, millis: u128) -> Self {
        let nodes = count_dyn(&app.dynamic) + app.module_defs.iter().map(|m| count_dyn(&m.dynamic)).sum::<usize>();
        let (params, refs, cos) = (app.params.len(), app.refs.len(), app.com_objects.len());
        AppSummary {
            id: app.id.clone(),
            name: app.name.clone(),
            mask_version: app.mask_version.clone(),
            load_procedure_style: app.load_procedure_style.clone(),
            params,
            refs,
            com_objects: cos,
            dyn_nodes: nodes,
            module_defs: app.module_defs.len(),
            problems,
            millis,
        }
    }
}

/// Ergebnis der Pruefung eines Archivs.
#[derive(Debug, Default)]
pub struct ArchiveCheck {
    pub path: PathBuf,
    pub master_version: Option<u32>,
    pub schema: Option<u32>,
    pub apps: Vec<AppSummary>,
    pub products: usize,
    pub catalog_items: usize,
    pub cx: Cx,
}

/// Liest alles, was der Kern an einem Archiv versteht, und sammelt die Befunde.
pub fn check_archive(path: &Path) -> ArchiveCheck {
    let label = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = ArchiveCheck { path: path.to_path_buf(), cx: Cx::new(label.clone()), ..Default::default() };
    let mut ar = match Archive::open(path) {
        Ok(a) => a,
        Err(e) => {
            out.cx.problem(Kind::Unreadable, "Archiv", &e, String::new);
            return out;
        }
    };
    for name in ar.names.clone() {
        if name.ends_with('/') {
            continue;
        }
        let kind = classify(&name);
        match kind {
            FileKind::Signature => out.cx.skip("Datei *.signature", "Signatur der ETS, fuer das Lesen unerheblich"),
            FileKind::Baggage => out.cx.skip("Datei in Baggages/", "beigepackte Dateien (noch nicht ausgewertet)"),
            FileKind::Baggages => out.cx.skip("Baggages.xml", "Verzeichnis der beigepackten Dateien (noch nicht ausgewertet)"),
            FileKind::Project => out.cx.skip("Projektdatei P-*/", "ETS-Projekt (Import folgt spaeter)"),
            FileKind::Other if !name.ends_with(".xml") => {
                out.cx.skip("sonstige Datei", "keine Katalogdatei (z. B. Liesmich-Text des Herstellers)")
            }
            FileKind::Other => out.cx.problem(Kind::UnknownElement, "Archiv", "Datei", || name.clone()),
            FileKind::Master | FileKind::Application | FileKind::Hardware | FileKind::Catalog => {
                let mut cx = Cx::new(format!("{label}!{name}"));
                let start = Instant::now();
                match ar.read_text(&name) {
                    Err(e) => cx.problem(Kind::Unreadable, "Datei", &e, || name.clone()),
                    Ok(text) => match kind {
                        FileKind::Master => {
                            if let Some(m) = read_master(&text, &mut cx) {
                                out.master_version = Some(m.version);
                                out.schema = Some(m.schema);
                            }
                        }
                        FileKind::Hardware => {
                            let h = read_hardware(&text, &mut cx);
                            out.products += h.hardware.iter().map(|h| h.products.len()).sum::<usize>();
                        }
                        FileKind::Catalog => {
                            fn items(s: &crate::hardware::CatalogSection) -> usize {
                                s.items.len() + s.sections.iter().map(items).sum::<usize>()
                            }
                            out.catalog_items += read_catalog(&text, &mut cx).sections.iter().map(items).sum::<usize>();
                        }
                        _ => {
                            for app in read_application(&text, &mut cx) {
                                out.apps.push(AppSummary::of(&app, cx.problem_count(), start.elapsed().as_millis()));
                            }
                        }
                    },
                }
                out.cx.merge(cx);
            }
        }
    }
    out
}

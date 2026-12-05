//! Das geoeffnete Projekt in der Sitzung: anlegen, importieren, speichern und fuer die
//! Oberflaeche aufbereiten. Die Themen stehen in eigenen Modulen; hier die Datenformen und das
//! Oeffnen, Speichern und Anlegen.

mod edit;
mod images;
mod names;
mod views;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use twistedgreen_kern::build::{build_image, compare, reset_leftovers};
use twistedgreen_kern::edit::{link, lock_reason, make_sending, set_parameter, unlink, validate};
use twistedgreen_kern::ets::import_ets;
use twistedgreen_kern::eval::{Values, evaluate};
use twistedgreen_kern::image::{DeviceMemory, check_image};
use twistedgreen_kern::names::{apply_device_names, apply_group_names, names_address, parse_datapoint, read_device_names, read_group_names};
use twistedgreen_kern::project::{Device, DeviceState, GroupRange, Project, Space, device_state, object_links, value_text};
use twistedgreen_kern::tables::group_address_text;
use twistedgreen_kern::view::{ObjectView, ViewNode, build_objects, build_view, datapoint_text};
use serde::Serialize;

use crate::{DeviceView, LinkSuggestion, ObjectRow, RemovedLink, Session, hex};

/// Das geoeffnete Projekt samt Speicherort und Zustand.
pub struct Open {
    pub project: Project,
    pub path: Option<PathBuf>,
    /// Es gibt Aenderungen, die noch nicht gespeichert sind.
    pub dirty: bool,
    /// Hinweise aus Import und Uebernahme, fuer den Benutzer.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceItem {
    pub id: String,
    /// Physikalische Adresse, soweit vergeben.
    pub address: Option<String>,
    pub name: String,
    /// Das Applikationsprogramm liegt in den Katalogen vor.
    pub known: bool,
    pub has_application: bool,
    pub read_from_device: bool,
    /// Seit dem Einlesen geaendert: Projekt und Geraet stimmen nicht mehr ueberein.
    pub modified: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineView {
    pub address: u32,
    pub name: String,
    pub devices: Vec<DeviceItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaView {
    pub address: u32,
    pub name: String,
    pub lines: Vec<LineView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceView {
    pub name: String,
    pub kind: String,
    pub spaces: Vec<SpaceView>,
    pub devices: Vec<DeviceItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupItem {
    pub address: u16,
    /// Dreistufige Schreibweise, z. B. `0/1/1`.
    pub text: String,
    pub name: String,
    /// Datenpunkttyp in ueblicher Schreibweise, z. B. `1.001`.
    pub datapoint: Option<String>,
    pub description: String,
    /// Anzahl der verknuepften Objekte.
    pub uses: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeView {
    pub name: String,
    pub start: u16,
    pub end: u16,
    pub ranges: Vec<RangeView>,
    pub addresses: Vec<GroupItem>,
}

/// Alles, was der Navigationsbaum vom Projekt zeigt.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOverview {
    pub name: String,
    pub path: Option<String>,
    pub dirty: bool,
    pub areas: Vec<AreaView>,
    pub unassigned: Vec<DeviceItem>,
    pub spaces: Vec<SpaceView>,
    pub group_ranges: Vec<RangeView>,
    pub device_count: usize,
    pub group_address_count: usize,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupAddressUse {
    pub device_id: String,
    pub device_address: Option<String>,
    pub device_name: String,
    #[serde(flatten)]
    pub object: ObjectView,
    /// Erste Verknuepfung des Objekts: Auf diese Adresse sendet es.
    pub sending: bool,
}

/// Eine Gruppenadresse und alle Objekte des Projekts, die sie benutzen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupAddressEntry {
    pub address: u16,
    pub text: String,
    pub name: String,
    pub datapoint: Option<String>,
    pub description: String,
    pub uses: Vec<GroupAddressUse>,
    /// Verknuepfungen, deren Objekt bei den aktuellen Parametern nicht aktiv ist oder deren
    /// Geraet sich nicht auswerten laesst.
    pub hidden_links: usize,
}

/// Ein Befund der Projektpruefung.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// `fehler`: sehr wahrscheinlich falsch. `hinweis`: pruefenswert.
    pub severity: &'static str,
    /// Kurze Bezeichnung der Befundart, zum Gruppieren.
    pub kind: &'static str,
    pub text: String,
    /// Betroffene Gruppenadresse und betroffenes Geraet, zum Hinspringen.
    pub group: Option<u16>,
    pub device_id: Option<String>,
}

/// Stand eines Geraeteabbilds, bereit zur Uebernahme ins Projekt.
struct ImageState {
    file: String,
    address: String,
    application: String,
    application_name: String,
    state: DeviceState,
    /// Vermuteter Datenpunkttyp je Gruppenadresse (vom ersten verknuepften Objekt).
    datapoints: HashMap<u16, String>,
}

/// Speicherinhalt aus einem Geraeteabbild (JSON mit `segments`: Adresse -> Bytes, beides hexadezimal).
pub(crate) fn memory_of(json: &serde_json::Value) -> Result<DeviceMemory, String> {
    let mut mem = DeviceMemory::default();
    for (addr, data) in json["segments"].as_object().ok_or("Das Abbild enthaelt keine Segmente.")? {
        let a = u32::from_str_radix(addr, 16).map_err(|_| format!("Segmentadresse {addr}"))?;
        mem.segments.insert(a, hex(data.as_str().unwrap_or(""))?);
    }
    Ok(mem)
}

/// Ergebnis der Uebernahme eines Sollstands fuer ein Geraet.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetResult {
    pub file: String,
    pub address: String,
    /// Projekt und Geraet weichen jetzt voneinander ab.
    pub modified: bool,
    /// Bytes, die eine Programmierung schreiben wuerde (sofern sich ein Abgleich bilden laesst).
    pub changed_bytes: Option<usize>,
    /// Werte, die nach der Uebernahme gesetzt wurden (aus der Werteliste).
    pub values_set: usize,
    pub notes: Vec<String>,
}

/// Ein Geraet des Projekts, fertig zum Abgleichen oder Programmieren.
pub(crate) struct Prepared {
    pub app: std::sync::Arc<twistedgreen_kern::model::AppProgram>,
    pub values: Values,
    /// Das Speicherabbild laut Projekt.
    pub built: twistedgreen_kern::build::Built,
    /// Dateiname und Inhalt des zuletzt eingelesenen Stands.
    pub base: Option<(String, DeviceMemory)>,
    pub address: String,
    pub individual: u16,
    pub notes: Vec<String>,
}

/// Abgleich eines Geraets im Projekt mit seinem zuletzt eingelesenen Speicher.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareView {
    /// Abbild, mit dem verglichen wurde. `None`: Das Geraet wurde noch nicht eingelesen.
    pub source: Option<String>,
    /// Dauerhafte Speicherbereiche der Applikation: Anfangsadresse und Groesse in Byte.
    pub segments: Vec<SegmentInfo>,
    /// Bereiche, in denen das Projekt vom Geraet abweicht.
    pub changes: Vec<ChangeRow>,
    pub changed_bytes: usize,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentInfo {
    pub address: String,
    pub size: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRow {
    /// Speicheradresse des ersten abweichenden Bytes.
    pub address: String,
    /// Inhalt im Geraet und laut Projekt, hexadezimal.
    pub old: String,
    pub new: String,
    /// Was dort liegt: Tabellen und Parameter (mit Seite).
    pub what: Vec<String>,
}

/// Je Ansicht-Id der Ort in der Oberflaeche: "Seite › Bezeichnung".
fn labels(nodes: &[ViewNode], path: &str, out: &mut HashMap<String, String>) {
    for n in nodes {
        match n {
            ViewNode::Param(p) => {
                let label = if p.label.is_empty() { "(ohne Bezeichnung)" } else { &p.label };
                out.entry(p.id.clone()).or_insert_with(|| if path.is_empty() { label.to_string() } else { format!("{path} › {label}") });
            }
            ViewNode::Channel { title, children, .. } | ViewNode::Block { title, children, .. } => {
                let title = title.trim();
                let inner = match (path.is_empty(), title.is_empty()) {
                    (_, true) => path.to_string(),
                    (true, false) => title.to_string(),
                    (false, false) => format!("{path} › {title}"),
                };
                labels(children, &inner, out);
            }
            ViewNode::Separator { .. } => {}
        }
    }
}

fn parse_address(a: &str) -> Option<(u32, u32, u32)> {
    let mut it = a.split('.').map(|p| p.parse::<u32>().ok());
    Some((it.next()??, it.next()??, it.next()??))
}

impl Session {
    fn open(&self) -> Result<&Open, String> {
        self.project.as_ref().ok_or_else(|| "Es ist kein Projekt geoeffnet.".to_string())
    }

    fn open_mut(&mut self) -> Result<&mut Open, String> {
        self.project.as_mut().ok_or_else(|| "Es ist kein Projekt geoeffnet.".to_string())
    }

    pub fn project_open(&mut self, path: &Path) -> Result<(), String> {
        let project = Project::load(path)?;
        let notes = project.check();
        self.project = Some(Open { project, path: Some(path.to_path_buf()), dirty: false, notes });
        self.sources.project = Some(path.to_path_buf());
        Ok(())
    }

    /// Speichert das Projekt, an seinem bisherigen Ort oder unter `path`.
    pub fn project_save(&mut self, path: Option<&Path>) -> Result<PathBuf, String> {
        let open = self.open_mut()?;
        let target = path.map(Path::to_path_buf).or_else(|| open.path.clone()).ok_or("Das Projekt hat noch keinen Speicherort.")?;
        open.project.save(&target)?;
        open.path = Some(target.clone());
        open.dirty = false;
        self.sources.project = Some(target.clone());
        Ok(target)
    }

    pub fn project_close(&mut self) {
        self.project = None;
        self.sources.project = None;
    }

    /// Legt ein leeres Projekt an.
    pub fn project_new(&mut self, name: &str) {
        self.project = Some(Open { project: Project::new(name), path: None, dirty: true, notes: Vec::new() });
    }

    /// Liest ein ETS-Projekt ein und macht es zum geoeffneten Projekt.
    pub fn project_import_ets(&mut self, path: &Path) -> Result<(), String> {
        let import = import_ets(path)?;
        let mut notes = import.notes;
        for ((kind, context, name), entry) in import.cx.problems.iter().take(12) {
            notes.push(format!("Nicht uebernommen: {} {context}/{name} ({}x)", kind.label(), entry.count));
        }
        self.project = Some(Open { project: import.project, path: None, dirty: true, notes });
        Ok(())
    }

    /// Merkt eine Aenderung am Projekt vor.
    fn touch(&mut self) -> Result<&mut Project, String> {
        let open = self.open_mut()?;
        open.dirty = true;
        Ok(&mut open.project)
    }

    pub fn project_rename(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Das Projekt braucht einen Namen.".into());
        }
        self.touch()?.name = name.to_string();
        Ok(())
    }
}

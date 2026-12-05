//! Das geoeffnete Projekt in der Sitzung: anlegen, importieren, speichern und fuer die
//! Oberflaeche aufbereiten.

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

    /// Aendert Name und/oder Beschreibung eines Geraets.
    pub fn project_update_device(&mut self, id: &str, name: Option<&str>, description: Option<&str>) -> Result<(), String> {
        let project = self.touch()?;
        let device = project.device_mut(id).ok_or_else(|| format!("Das Geraet {id} gibt es im Projekt nicht."))?;
        if let Some(n) = name {
            device.name = n.trim().to_string();
        }
        if let Some(d) = description {
            device.description = d.trim().to_string();
        }
        Ok(())
    }

    /// Aendert Name, Datenpunkttyp und/oder Beschreibung einer Gruppenadresse. Der Typ darf als
    /// `1.001` oder `DPST-1-1` angegeben werden; leer entfernt ihn.
    pub fn project_update_group(
        &mut self,
        address: u16,
        name: Option<&str>,
        datapoint: Option<&str>,
        description: Option<&str>,
    ) -> Result<(), String> {
        let datapoint = match datapoint.map(str::trim) {
            None => None,
            Some("") => Some(None),
            Some(text) => Some(Some(parse_datapoint(text).ok_or_else(|| {
                format!("{text:?} ist kein Datenpunkttyp. Erwartet wird eine Angabe wie 1.001 oder 9.001.")
            })?)),
        };
        let project = self.touch()?;
        let group = project
            .group_address_mut(address)
            .ok_or_else(|| format!("Die Gruppenadresse {} gibt es im Projekt nicht.", group_address_text(address)))?;
        if let Some(n) = name {
            group.name = n.trim().to_string();
        }
        if let Some(d) = datapoint {
            group.datapoint_type = d;
        }
        if let Some(d) = description {
            group.description = d.trim().to_string();
        }
        Ok(())
    }

    /// Benennt einen Bereich von Gruppenadressen um (Haupt- oder Mittelgruppe).
    pub fn project_rename_range(&mut self, start: u16, end: u16, name: &str) -> Result<(), String> {
        let range = self.touch()?.group_range_mut(start, end).ok_or("Diesen Bereich gibt es im Projekt nicht.")?;
        range.name = name.trim().to_string();
        Ok(())
    }

    /// Benennt einen Bereich (ohne `line`) oder eine Linie der Topologie um.
    pub fn project_rename_topology(&mut self, area: u32, line: Option<u32>, name: &str) -> Result<(), String> {
        let project = self.touch()?;
        let a = project.areas.iter_mut().find(|a| a.address == area).ok_or("Diesen Bereich gibt es im Projekt nicht.")?;
        match line {
            None => a.name = name.trim().to_string(),
            Some(l) => {
                a.lines.iter_mut().find(|x| x.address == l).ok_or("Diese Linie gibt es im Projekt nicht.")?.name = name.trim().to_string()
            }
        }
        Ok(())
    }

    /// Erzeugt das Speicherabbild eines Geraets aus dem Projekt. Ausgangspunkt ist der zuletzt
    /// eingelesene Speicher (soweit vorhanden und passend), damit Inhalte ohne Wirkung unberuehrt
    /// bleiben.
    pub(crate) fn image_for(&mut self, id: &str) -> Result<Prepared, String> {
        let (device, address) = {
            let open = self.open()?;
            let placed = open.project.device(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?;
            (placed.device.clone(), placed.address())
        };
        let app_id = device.application.as_ref().ok_or("Dieses Gerät hat kein Applikationsprogramm.")?;
        let app = self.app(app_id)?;
        if !app.module_defs.is_empty() {
            return Err("Diese Applikation ist aus Modulen aufgebaut; ihr Speicherabbild lässt sich noch nicht erzeugen.".into());
        }
        let address = address.ok_or("Das Gerät hat noch keine physikalische Adresse.")?;
        let individual =
            parse_address(&address).map(|(a, l, d)| ((a << 12) | (l << 8) | d) as u16).ok_or("Die physikalische Adresse ist nicht deutbar.")?;
        let (values, mut notes) = Values::from_project(&app, &device.parameters)?;
        let ev = evaluate(&app, &values)?;
        let (links, dormant) = object_links(&app, &ev, &device.links);
        if !dormant.is_empty() {
            notes.push(format!(
                "{} Verknüpfungen hängen an Objekten, die bei den aktuellen Parametern nicht aktiv sind. Sie kommen nicht ins Gerät.",
                dormant.len()
            ));
        }
        // Der zuletzt eingelesene Speicher, sofern das Abbild noch da ist und zur Applikation passt.
        let mut base = None;
        if let Some(file) = device.source.as_ref().filter(|_| device.read_from_device) {
            let read = self.dump_path(file).and_then(|path| {
                let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                if json["app"].as_str() != Some(app_id.as_str()) {
                    return Err(format!("{file} gehört zu einer anderen Applikation ({}).", json["app"].as_str().unwrap_or("?")));
                }
                memory_of(&json)
            });
            match read {
                Ok(mem) => base = Some((file.clone(), mem)),
                Err(e) => notes.push(format!("Der eingelesene Stand lässt sich nicht vergleichen: {e}")),
            }
        }
        let master = self.master.as_ref().ok_or("Die Stammdaten (knx_master.xml) fehlen.")?;
        let mut built = build_image(&app, master, &values, &ev, individual, &links, base.as_ref().map(|b| &b.1))
            .map_err(|e| format!("Für dieses Gerät lässt sich das Speicherabbild noch nicht erzeugen. Grund: {e}"))?;
        if device.reset_leftovers {
            let bits = reset_leftovers(&app, &mut built);
            notes.push(format!(
                "Reste früherer Einstellungen werden auf den Auslieferungszustand des Katalogs zurückgesetzt ({bits} Bit)."
            ));
        }
        Ok(Prepared { app, values, built, base, address, individual, notes })
    }

    /// Vergleicht das Speicherabbild eines Geraets laut Projekt mit dem zuletzt eingelesenen
    /// Speicher: Das ist, was eine Programmierung schreiben wuerde.
    pub fn project_compare(&mut self, id: &str) -> Result<CompareView, String> {
        let Prepared { app, values, built, base, notes, .. } = self.image_for(id)?;
        let segments = built.memory.segments.iter().map(|(a, d)| SegmentInfo { address: format!("{a:04X}"), size: d.len() }).collect();
        let mut rows = Vec::new();
        if let Some((_, mem)) = &base {
            let mut where_ = HashMap::new();
            labels(&build_view(&app, &values, &self.language)?, "", &mut where_);
            for c in compare(&built, mem)? {
                let mut what: Vec<String> = c.tables.iter().map(|t| t.to_string()).collect();
                for r in &c.refs {
                    let r = &app.refs[*r as usize];
                    let text = where_.get(&r.id).cloned().unwrap_or_else(|| format!("{} (nicht sichtbar)", app.params[r.param as usize].name));
                    if !what.contains(&text) {
                        what.push(text);
                    }
                }
                if what.is_empty() {
                    what.push("Rest früherer Einstellung → Auslieferungszustand".to_string());
                }
                rows.push(ChangeRow {
                    address: format!("{:04X}", c.segment as usize + c.offset),
                    old: c.old.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "),
                    new: c.new.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "),
                    what,
                });
            }
        }
        Ok(CompareView {
            source: base.map(|b| b.0),
            segments,
            changed_bytes: rows.iter().map(|r| r.new.split(' ').count()).sum(),
            changes: rows,
            notes,
        })
    }

    /// Setzt den Wert eines Parameters (Ansicht `ref_id`, Wert in Katalogschreibweise) und fuehrt
    /// die Folgen aus. Liefert die neue Ansicht des Geraets.
    pub fn project_set_parameter(&mut self, id: &str, ref_id: &str, value: &str) -> Result<DeviceView, String> {
        let device = {
            let open = self.open()?;
            open.project.device(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?.device.clone()
        };
        let app_id = device.application.as_ref().ok_or("Dieses Gerät hat kein Applikationsprogramm.")?;
        let app = self.app(app_id)?;
        if !app.module_defs.is_empty() {
            return Err("Diese Applikation ist aus Modulen aufgebaut und lässt sich noch nicht bearbeiten.".into());
        }
        let ref_idx = app.refs.iter().position(|r| r.id == ref_id).ok_or_else(|| format!("Die Ansicht {ref_id} gibt es nicht."))? as u32;
        if let Some(reason) = lock_reason(&app, ref_idx) {
            return Err(reason);
        }
        let (mut values, _) = Values::from_project(&app, &device.parameters)?;
        if !evaluate(&app, &values)?.visible[ref_idx as usize] {
            return Err("Dieser Parameter ist bei den aktuellen Einstellungen nicht sichtbar.".into());
        }
        let wanted = validate(&app, ref_idx, value)?;
        let (changed, _) = set_parameter(&app, &mut values, ref_idx, wanted)?;
        let defaults = Values::defaults(&app)?;
        let stored = self.touch()?.device_mut(id).unwrap();
        for i in changed {
            let key = app.refs[i as usize].id.clone();
            match value_text(values.get(i)) {
                Some(text) if values.get(i) != defaults.get(i) => {
                    stored.parameters.insert(key, text);
                }
                _ => {
                    stored.parameters.remove(&key);
                }
            }
        }
        self.changed(id)
    }

    /// Nach einer Aenderung an einem Geraet: Kennzeichen "seit dem Einlesen geaendert" neu
    /// bestimmen und die neue Ansicht liefern. Wo sich ein Abgleich bilden laesst, zaehlt er:
    /// Stellt man den alten Stand wieder her, faellt das Kennzeichen weg.
    pub(crate) fn changed(&mut self, id: &str) -> Result<DeviceView, String> {
        let differs = match self.project_compare(id) {
            Ok(c) if c.source.is_some() => !c.changes.is_empty(),
            _ => true,
        };
        self.touch()?.device_mut(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?.modified = differs;
        self.project_device(id)
    }

    /// Geraet samt Applikation und Auswertung, als Grundlage fuer Aenderungen an Verknuepfungen.
    fn evaluated(&mut self, id: &str) -> Result<(Device, std::sync::Arc<twistedgreen_kern::model::AppProgram>, Values, twistedgreen_kern::eval::Evaluation), String> {
        let device = self.open()?.project.device(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?.device.clone();
        let app_id = device.application.as_ref().ok_or("Dieses Gerät hat kein Applikationsprogramm.")?;
        let app = self.app(app_id)?;
        if !app.module_defs.is_empty() {
            return Err("Diese Applikation ist aus Modulen aufgebaut und lässt sich noch nicht bearbeiten.".into());
        }
        let (values, _) = Values::from_project(&app, &device.parameters)?;
        let ev = evaluate(&app, &values)?;
        Ok((device, app, values, ev))
    }

    /// Laenge eines Datenpunkttyps in Bit laut Stammdaten (`DPST-1-1` oder `DPT-1`).
    fn datapoint_bits(&self, id: &str) -> Option<u32> {
        let main: u32 = id.split('-').nth(1)?.parse().ok()?;
        self.master.as_ref()?.datapoint_types.iter().find(|d| d.number == main).map(|d| d.size_in_bit)
    }

    /// Verknuepft ein Objekt eines Geraets mit einer Gruppenadresse. Gibt es die Adresse noch
    /// nicht, wird sie angelegt (mit `name`, falls angegeben). Eine Adresse ohne Datenpunkttyp
    /// uebernimmt den des Objekts. Abgelehnt wird, was sich auf dem Bus nicht verstehen kann:
    /// unterschiedliche Laengen von Objekt, Adresse und den schon verknuepften Objekten.
    pub fn project_link(&mut self, id: &str, object: u32, address: u16, name: Option<&str>, sending: bool) -> Result<DeviceView, String> {
        let (device, app, values, ev) = self.evaluated(id)?;
        let text = group_address_text(address);
        let view = build_objects(&app, &values, &ev, &self.language)
            .into_iter()
            .find(|o| o.number == object)
            .ok_or_else(|| format!("Das Objekt {object} ist bei den aktuellen Einstellungen nicht aktiv."))?;
        let size_text = |bits: u32| if bits < 8 { format!("{bits} Bit") } else { format!("{} Byte", bits / 8) };
        let existing = self.open()?.project.group_address(address).cloned();
        if let Some(bits) = view.size_bits {
            if let Some(dpt) = existing.as_ref().and_then(|g| g.datapoint_type.as_deref()) {
                if let Some(expected) = self.datapoint_bits(dpt).filter(|e| *e != bits) {
                    return Err(format!(
                        "Das passt nicht zusammen: Das Objekt ist {} lang, die Gruppenadresse {text} hat den Typ {} ({}).",
                        size_text(bits),
                        datapoint_text(dpt),
                        size_text(expected)
                    ));
                }
            }
            if existing.is_some() {
                let other = self.project_group(address)?.uses.into_iter().find(|u| u.object.size_bits.is_some_and(|b| b != bits));
                if let Some(u) = other {
                    return Err(format!(
                        "Das passt nicht zusammen: Das Objekt ist {} lang, an {text} hängt aber schon ein Objekt mit {} ({} {}, Objekt {}).",
                        size_text(bits),
                        size_text(u.object.size_bits.unwrap()),
                        u.device_address.as_deref().unwrap_or(""),
                        u.device_name,
                        u.object.number
                    ));
                }
            }
        }
        let mut links = device.links.clone();
        link(&app, &ev, &mut links, object, address, sending)?;
        // Datenpunkttyp des Objekts (seiner geltenden Ansicht), fuer Adressen ohne eigenen Typ.
        let datapoint = ev.object_refs(&app).get(&object).and_then(|r| {
            let cr = &app.com_refs[*r as usize];
            cr.datapoint_types.as_ref().unwrap_or(&app.com_objects[cr.com_object as usize].datapoint_types).first().cloned()
        });
        let project = self.touch()?;
        if existing.is_none() {
            project.ensure_group_address(address, datapoint.as_deref())?;
            if let (Some(n), Some(g)) = (name.map(str::trim).filter(|n| !n.is_empty()), project.group_address_mut(address)) {
                g.name = n.to_string();
            }
        } else if let Some(g) = project.group_address_mut(address).filter(|g| g.datapoint_type.is_none()) {
            g.datapoint_type = datapoint;
        }
        project.device_mut(id).unwrap().links = links;
        self.changed(id)
    }

    /// Verknuepft mehrere Objekte eines Geraets mit vorhandenen Gruppenadressen, als hoerende
    /// Adressen. Alles oder nichts: Laesst sich eine Verknuepfung nicht anlegen, bleibt das
    /// Projekt, wie es war, und die Meldung nennt das Objekt.
    pub fn project_link_many(&mut self, id: &str, links: &[(u32, u16)]) -> Result<DeviceView, String> {
        if links.is_empty() {
            return Err("Es ist keine Verknüpfung ausgewählt.".into());
        }
        let (before, dirty) = {
            let open = self.open()?;
            (open.project.clone(), open.dirty)
        };
        for (object, address) in links {
            let text = group_address_text(*address);
            if self.open()?.project.group_address(*address).is_none() {
                self.restore(before, dirty);
                return Err(format!("Objekt {object}: Die Gruppenadresse {text} gibt es im Projekt nicht. Es wurde nichts übernommen."));
            }
            if let Err(e) = self.project_link(id, *object, *address, None, false) {
                self.restore(before, dirty);
                return Err(format!("Objekt {object} mit {text}: {e} Es wurde nichts übernommen."));
            }
        }
        self.project_device(id)
    }

    fn restore(&mut self, project: Project, dirty: bool) {
        if let Some(open) = self.project.as_mut() {
            open.project = project;
            open.dirty = dirty;
        }
    }

    /// Loest die Verknuepfung eines Objekts mit einer Gruppenadresse. Die Adresse selbst bleibt
    /// im Projekt.
    pub fn project_unlink(&mut self, id: &str, object: u32, address: u16) -> Result<DeviceView, String> {
        let (device, app, _, ev) = self.evaluated(id)?;
        let mut links = device.links.clone();
        unlink(&app, &ev, &mut links, object, address)?;
        self.touch()?.device_mut(id).unwrap().links = links;
        self.changed(id)
    }

    /// Macht eine verknuepfte Gruppenadresse zur sendenden des Objekts.
    pub fn project_set_sending(&mut self, id: &str, object: u32, address: u16) -> Result<DeviceView, String> {
        let (device, app, _, ev) = self.evaluated(id)?;
        let mut links = device.links.clone();
        make_sending(&app, &ev, &mut links, object, address)?;
        self.touch()?.device_mut(id).unwrap().links = links;
        self.changed(id)
    }

    /// Entfernt die ruhenden Verknuepfungen eines Geraets: solche an Objekten, die bei den
    /// aktuellen Parametern nicht aktiv sind.
    pub fn project_remove_dormant_links(&mut self, id: &str) -> Result<DeviceView, String> {
        let (device, app, _, ev) = self.evaluated(id)?;
        let (_, dormant) = object_links(&app, &ev, &device.links);
        let stored = self.touch()?.device_mut(id).unwrap();
        for key in dormant {
            stored.links.remove(&key);
        }
        self.changed(id)
    }

    /// Schaltet fuer ein Geraet ein, dass das naechste Laden Reste frueherer Einstellungen auf den
    /// Auslieferungszustand des Katalogs zuruecksetzt (`build::reset_leftovers`).
    pub fn project_set_reset_leftovers(&mut self, id: &str, on: bool) -> Result<DeviceView, String> {
        self.open()?.project.device(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?;
        self.touch()?.device_mut(id).unwrap().reset_leftovers = on;
        self.changed(id)
    }

    /// Loescht eine Gruppenadresse aus dem Projekt. Nur moeglich, solange nichts mit ihr verknuepft ist.
    pub fn project_delete_group(&mut self, address: u16) -> Result<(), String> {
        let text = group_address_text(address);
        let open = self.open()?;
        if open.project.group_address(address).is_none() {
            return Err(format!("Die Gruppenadresse {text} gibt es im Projekt nicht."));
        }
        let users: Vec<String> = open
            .project
            .devices()
            .into_iter()
            .filter(|p| p.device.links.values().flatten().any(|g| *g == address))
            .map(|p| p.address().unwrap_or_else(|| p.device.name.clone()))
            .collect();
        if !users.is_empty() {
            return Err(format!("{text} ist noch verknüpft (Geräte: {}). Erst die Verknüpfungen lösen.", users.join(", ")));
        }
        self.touch()?.remove_group_address(address);
        Ok(())
    }

    /// Liest Namen von Gruppenadressen aus einer CSV-Datei (Export der ETS oder einfache Liste).
    pub fn project_import_group_names(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let names = read_group_names(&text);
        if names.is_empty() {
            return Err(format!("{}: keine Zeile mit einer Gruppenadresse gefunden.", path.display()));
        }
        let report = apply_group_names(self.touch()?, &names);
        let mut notes = vec![format!(
            "Gruppenadressen aus der Liste: {} Einträge benannt, davon {} Adressen neu angelegt; {} Bereiche ohne Adressen neu angelegt.",
            report.named, report.created, report.created_ranges
        )];
        notes.extend(report.unmatched.iter().map(|u| format!("Nicht zugeordnet: {u}")));
        self.open_mut()?.notes = notes.clone();
        Ok(notes)
    }

    /// Liest Namen und Raeume von Geraeten aus einer CSV-Datei (Adresse, Name, Raum, Beschreibung).
    pub fn project_import_device_names(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let names = read_device_names(&text);
        if names.is_empty() {
            return Err(format!("{}: keine Zeile mit einer physikalischen Adresse gefunden.", path.display()));
        }
        let report = apply_device_names(self.touch()?, &names);
        let mut notes = vec![format!("Geraete: {} benannt.", report.named)];
        notes.extend(report.unmatched.iter().map(|u| format!("Nicht zugeordnet: {u}")));
        self.open_mut()?.notes = notes.clone();
        Ok(notes)
    }

    fn image_state(&mut self, file: &str) -> Result<ImageState, String> {
        let path = self.dump_path(file)?;
        let switches = self.sources.switches.clone();
        self.image_state_at(&path, switches.as_deref())
    }

    /// Stand eines Abbilds an beliebiger Stelle, mit den Werten ohne Speicher aus `switches`
    /// (sonst aus dem Projekt). Prueft dabei, dass die Auswertung die Objekttabelle des Abbilds
    /// ergibt; sonst stimmen die Werte ohne Speicher nicht.
    fn image_state_at(&mut self, path: &Path, switches: Option<&Path>) -> Result<ImageState, String> {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let address = json["pa"].as_str().ok_or("Im Abbild fehlt die Adresse.")?.to_string();
        let application = json["app"].as_str().ok_or("Im Abbild fehlt die Applikation.")?.to_string();
        let app = self.app(&application)?;
        let application_name = self.app_name(&app);
        if !app.module_defs.is_empty() {
            return Err(format!("{address}: Die Applikation ist aus Modulen aufgebaut und laesst sich noch nicht auswerten."));
        }
        let master = self.master.as_ref().ok_or("Die Stammdaten (knx_master.xml) fehlen.")?;
        let mem = memory_of(&json)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let values = Values::from_device(&app, &mem, &self.switches_from(switches, &name, Some(&address), &app)?)?;
        let ev = evaluate(&app, &values)?;
        let report = check_image(&app, master, &mem)?;
        let mut state = device_state(&app, &values, &ev, &report)?;
        // Vorab pruefen, damit ein Geraet nicht nur zur Haelfte uebernommen wird.
        if state.links.values().flatten().any(|ga| *ga == 0) {
            return Err(format!("{address}: Das Abbild verknüpft ein Objekt mit 0/0/0; das ist keine gültige Gruppenadresse."));
        }
        if report.unexplained_bits() > 0 {
            state.notes.push(format!("{} Bit im Speicher lassen sich nicht aus dem Katalog erklären.", report.unexplained_bits()));
        }
        state.notes.extend(report.inconsistencies.iter().cloned());
        let objects = twistedgreen_kern::image::check_objects(&app, master, &ev, &report)?;
        if !objects.is_ok() {
            state.notes.push(format!(
                "Die Objekttabelle im Abbild passt bei {} Objekten nicht zur Auswertung (Objekte {:?}); vermutlich stimmen Werte ohne Speicher nicht.",
                objects.active_wrong.len() + objects.inactive_wrong.len() + objects.linked_but_inactive.len(),
                objects
                    .active_wrong
                    .iter()
                    .chain(&objects.inactive_wrong)
                    .map(|w| w.0)
                    .chain(objects.linked_but_inactive.iter().copied())
                    .collect::<Vec<_>>()
            ));
        }
        let mut datapoints = HashMap::new();
        for (key, gas) in &state.links {
            let Some(cr) = app.com_refs.iter().find(|c| c.id == *key) else { continue };
            let co = &app.com_objects[cr.com_object as usize];
            if let Some(dpt) = cr.datapoint_types.as_ref().unwrap_or(&co.datapoint_types).first() {
                for ga in gas {
                    datapoints.entry(*ga).or_insert_with(|| dpt.clone());
                }
            }
        }
        Ok(ImageState { file: name, address, application, application_name, state, datapoints })
    }

    /// Uebernimmt Sollstaende aus Abbildern, die nicht vom Geraet stammen (z. B. aus einer Planung):
    /// Parameter und Verknuepfungen der Geraete gleicher Adresse und Applikation werden ersetzt.
    /// Der eingelesene Stand der Geraete bleibt Grundlage fuer den Abgleich; danach zeigt er, was
    /// eine Programmierung schreiben wuerde. Je Adresse zaehlt das letzte Abbild im Ordner.
    ///
    /// `values` (wahlweise): je Abbild Werte, die danach gesetzt werden wie von Hand (JSON:
    /// Dateiname -> Ansicht-Id oder Parametername -> Wert). Gesetzt werden nur sichtbare Ansichten,
    /// deren Wert abweicht, mit allen Regeln einer Parameteraenderung.
    pub fn project_apply_target_images(&mut self, dir: &Path, switches: Option<&Path>, values: Option<&Path>) -> Result<Vec<TargetResult>, String> {
        let wanted: serde_json::Value = match values {
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
            }
            None => serde_json::Value::Null,
        };
        self.open()?;
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json") && Some(p.as_path()) != switches && Some(p.as_path()) != values)
            .collect();
        files.sort();
        let mut out = Vec::new();
        let mut notes = Vec::new();
        for path in files {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let json: serde_json::Value = match std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()) {
                Some(j) => j,
                None => continue,
            };
            if !json["segments"].is_object() {
                continue;
            }
            let image = match self.image_state_at(&path, switches) {
                Ok(i) => i,
                Err(e) => {
                    notes.push(format!("{name}: nicht übernommen ({e})"));
                    continue;
                }
            };
            let Some((area, line, number)) = parse_address(&image.address) else {
                notes.push(format!("{name}: Adresse {:?} nicht deutbar", image.address));
                continue;
            };
            let project = &mut self.project.as_mut().unwrap().project;
            let Some(id) = project.device_at(area, line, number) else {
                notes.push(format!("{name}: Das Gerät {} gibt es im Projekt nicht.", image.address));
                continue;
            };
            let device = project.device_mut(&id).unwrap();
            if device.application.as_deref() != Some(image.application.as_str()) {
                notes.push(format!(
                    "{name}: Im Projekt hat {} die Applikation {}, das Abbild {}. Nicht übernommen.",
                    image.address,
                    device.application.as_deref().unwrap_or("keine"),
                    image.application
                ));
                continue;
            }
            device.parameters = image.state.parameters;
            device.links = image.state.links;
            let gas: Vec<u16> = device.links.values().flatten().copied().collect();
            for ga in gas {
                project.ensure_group_address(ga, image.datapoints.get(&ga).map(String::as_str))?;
            }
            for n in &image.state.notes {
                notes.push(format!("{}: {n}", image.address));
            }
            self.project.as_mut().unwrap().dirty = true;
            let mut device_notes = image.state.notes.clone();
            let mut set = 0;
            if let Some(map) = wanted.get(&name).and_then(|v| v.as_object()) {
                let (count, problems) = self.apply_named_values(&id, map)?;
                set = count;
                for p in &problems {
                    notes.push(format!("{}: {p}", image.address));
                }
                device_notes.extend(problems);
            }
            let view = self.changed(&id)?;
            let compare = self.project_compare(&id).ok();
            out.push(TargetResult {
                file: name,
                address: image.address.clone(),
                modified: view.modified,
                changed_bytes: compare.as_ref().map(|c| c.changed_bytes),
                values_set: set,
                notes: device_notes,
            });
        }
        let open = self.project.as_mut().unwrap();
        notes.extend(open.project.check());
        open.notes = notes;
        Ok(out)
    }

    /// Setzt Werte nach Ansicht-Id oder Parametername auf die sichtbaren Ansichten eines Geraets,
    /// wie von Hand. Weil eine Aenderung andere Ansichten sichtbar machen kann, wird wiederholt, bis
    /// nichts mehr zu tun ist. Liefert die Zahl der gesetzten Werte und, was sich nicht setzen liess.
    fn apply_named_values(&mut self, id: &str, wanted: &serde_json::Map<String, serde_json::Value>) -> Result<(usize, Vec<String>), String> {
        let mut set = 0;
        let mut problems = std::collections::BTreeMap::new();
        for _ in 0..5 {
            let view = self.project_device(id)?;
            let mut params = Vec::new();
            fn walk<'a>(nodes: &'a [ViewNode], out: &mut Vec<&'a twistedgreen_kern::view::ParamView>) {
                for n in nodes {
                    match n {
                        ViewNode::Param(p) => out.push(p),
                        ViewNode::Channel { children, .. } | ViewNode::Block { children, .. } => walk(children, out),
                        ViewNode::Separator { .. } => {}
                    }
                }
            }
            walk(&view.parameters, &mut params);
            let app = {
                let app_id = self.open()?.project.device(id).and_then(|p| p.device.application.clone()).ok_or("Gerät ohne Applikation")?;
                self.app(&app_id)?
            };
            let mut todo = Vec::new();
            for p in &params {
                let r = &app.refs[p.ref_idx as usize];
                let name = &app.params[r.param as usize].name;
                let Some(v) = wanted.get(&r.id).or_else(|| wanted.get(name)) else { continue };
                let text = match v {
                    serde_json::Value::String(t) => t.clone(),
                    other => other.to_string(),
                };
                if p.raw != text {
                    todo.push((r.id.clone(), name.clone(), text));
                }
            }
            if todo.is_empty() {
                break;
            }
            let mut progressed = false;
            for (ref_id, name, text) in todo {
                match self.project_set_parameter(id, &ref_id, &text) {
                    Ok(_) => {
                        set += 1;
                        progressed = true;
                        problems.remove(&ref_id);
                    }
                    Err(e) => {
                        problems.insert(ref_id, format!("{name} = {text} nicht gesetzt: {e}"));
                    }
                }
            }
            if !progressed {
                break;
            }
        }
        Ok((set, problems.into_values().collect()))
    }

    /// Uebernimmt den Stand der eingelesenen Geraete ins Projekt. Je Adresse zaehlt das juengste
    /// Abbild. Geraete, die es im Projekt noch nicht gibt, werden angelegt; fehlende
    /// Gruppenadressen ebenso.
    pub fn project_apply_images(&mut self) -> Result<usize, String> {
        self.open()?;
        let mut latest: BTreeMap<Vec<u32>, String> = BTreeMap::new();
        for d in self.devices()? {
            // devices() ist nach Adresse und Dateiname sortiert: Der letzte Eintrag gewinnt.
            latest.insert(crate::address_key(&d.address), d.file);
        }
        let mut notes = Vec::new();
        let mut applied = 0;
        for file in latest.into_values() {
            let image = match self.image_state(&file) {
                Ok(i) => i,
                Err(e) => {
                    notes.push(format!("{file}: nicht uebernommen ({e})"));
                    continue;
                }
            };
            let Some((area, line, number)) = parse_address(&image.address) else {
                notes.push(format!("{file}: Adresse {:?} nicht deutbar", image.address));
                continue;
            };
            let project = &mut self.project.as_mut().unwrap().project;
            let id = match project.device_at(area, line, number) {
                Some(id) => id,
                None => {
                    let id = project.next_device_id();
                    let l = project.line_mut(area, line);
                    l.devices.push(Device { id: id.clone(), address: Some(number), name: image.application_name.clone(), ..Default::default() });
                    l.devices.sort_by_key(|d| d.address);
                    id
                }
            };
            let device = project.device_mut(&id).unwrap();
            if let Some(old) = &device.application {
                if *old != image.application {
                    notes.push(format!(
                        "{}: Im Geraet laeuft {}, im Projekt stand {old}. Uebernommen wurde der Stand des Geraets.",
                        image.address, image.application
                    ));
                    device.modules.clear();
                }
            }
            device.application = Some(image.application.clone());
            device.parameters = image.state.parameters;
            device.links = image.state.links;
            device.source = Some(image.file.clone());
            device.read_from_device = true;
            device.modified = false;
            for n in image.state.notes {
                notes.push(format!("{}: {n}", image.address));
            }
            let gas: Vec<u16> = device.links.values().flatten().copied().collect();
            for ga in gas {
                project.ensure_group_address(ga, image.datapoints.get(&ga).map(String::as_str))?;
            }
            applied += 1;
        }
        let open = self.project.as_mut().unwrap();
        notes.extend(open.project.check());
        open.notes = notes;
        open.dirty = true;
        Ok(applied)
    }

    fn device_item(&self, placed: &twistedgreen_kern::project::Placed) -> DeviceItem {
        let d = placed.device;
        DeviceItem {
            id: d.id.clone(),
            address: placed.address(),
            name: d.name.clone(),
            known: d.application.as_ref().is_some_and(|a| self.library.as_ref().is_some_and(|l| l.has_app(a))),
            has_application: d.application.is_some(),
            read_from_device: d.read_from_device,
            modified: d.modified,
        }
    }

    pub fn project_overview(&self) -> Option<ProjectOverview> {
        let open = self.project.as_ref()?;
        let project = &open.project;
        let placed = project.devices();
        let items: HashMap<&str, DeviceItem> = placed.iter().map(|p| (p.device.id.as_str(), self.device_item(p))).collect();
        let mut uses: HashMap<u16, usize> = HashMap::new();
        for p in &placed {
            for ga in p.device.links.values().flatten() {
                *uses.entry(*ga).or_default() += 1;
            }
        }
        fn spaces(list: &[Space], items: &HashMap<&str, DeviceItem>) -> Vec<SpaceView> {
            list.iter()
                .map(|s| SpaceView {
                    name: s.name.clone(),
                    kind: s.kind.clone(),
                    spaces: spaces(&s.spaces, items),
                    devices: s.devices.iter().filter_map(|id| items.get(id.as_str()).cloned()).collect(),
                })
                .collect()
        }
        fn ranges(list: &[GroupRange], uses: &HashMap<u16, usize>) -> Vec<RangeView> {
            list.iter()
                .map(|r| RangeView {
                    name: r.name.clone(),
                    start: r.start,
                    end: r.end,
                    ranges: ranges(&r.ranges, uses),
                    addresses: r
                        .addresses
                        .iter()
                        .map(|g| GroupItem {
                            address: g.address,
                            text: group_address_text(g.address),
                            name: g.name.clone(),
                            datapoint: g.datapoint_type.as_deref().map(datapoint_text),
                            description: g.description.clone(),
                            uses: uses.get(&g.address).copied().unwrap_or(0),
                        })
                        .collect(),
                })
                .collect()
        }
        Some(ProjectOverview {
            name: project.name.clone(),
            path: open.path.as_ref().map(|p| p.display().to_string()),
            dirty: open.dirty,
            areas: project
                .areas
                .iter()
                .map(|a| AreaView {
                    address: a.address,
                    name: a.name.clone(),
                    lines: a
                        .lines
                        .iter()
                        .map(|l| LineView {
                            address: l.address,
                            name: l.name.clone(),
                            devices: l.devices.iter().filter_map(|d| items.get(d.id.as_str()).cloned()).collect(),
                        })
                        .collect(),
                })
                .collect(),
            unassigned: project.unassigned.iter().filter_map(|d| items.get(d.id.as_str()).cloned()).collect(),
            spaces: spaces(&project.spaces, &items),
            group_ranges: ranges(&project.group_ranges, &uses),
            device_count: placed.len(),
            group_address_count: project.group_addresses().len(),
            notes: open.notes.clone(),
        })
    }

    /// Parameterseiten und Objekte eines Geraets aus dem Projekt.
    /// Verknuepfungen je Objektnummer im zuletzt eingelesenen Stand des Geraets, in der
    /// Reihenfolge der Zuordnungstabelle (die erste ist die sendende). `None`, wenn das Geraet nicht
    /// eingelesen ist oder sich das Abbild nicht lesen laesst.
    fn device_links(&mut self, device: &Device, app: &twistedgreen_kern::model::AppProgram) -> Option<BTreeMap<u32, Vec<String>>> {
        if !device.read_from_device {
            return None;
        }
        let path = self.dump_path(device.source.as_ref()?).ok()?;
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        if json["app"].as_str() != Some(app.id.as_str()) {
            return None;
        }
        let mem = memory_of(&json).ok()?;
        let report = check_image(app, self.master.as_ref()?, &mem).ok()?;
        let groups = &report.address_table.as_ref()?.group_addresses;
        let mut out: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for (a, o) in &report.association_table.as_ref()?.entries {
            let ga = groups.get((*a as usize).checked_sub(1)?)?;
            let list = out.entry(*o as u32).or_default();
            let text = group_address_text(*ga);
            if !list.contains(&text) {
                list.push(text);
            }
        }
        Some(out)
    }

    pub fn project_device(&mut self, id: &str) -> Result<DeviceView, String> {
        let (device, address) = {
            let open = self.open()?;
            let placed = open.project.device(id).ok_or_else(|| format!("Das Geraet {id} gibt es im Projekt nicht."))?;
            (placed.device.clone(), placed.address())
        };
        let app_id = device
            .application
            .as_ref()
            .ok_or("Dieses Geraet hat kein Applikationsprogramm und deshalb keine Parameter (z. B. ein Netzteil).")?;
        let app = self.app(app_id).map_err(|e| {
            format!("{e}. Fuege den Katalog des Herstellers bei den Datenquellen hinzu, dann lassen sich die Parameter zeigen.")
        })?;
        let info = self.app_info(&app);
        let with_project = |mut v: DeviceView| {
            v.device_id = Some(device.id.clone());
            v.name = Some(device.name.clone());
            v.description = Some(device.description.clone());
            v.read_from_device = device.read_from_device;
            v.modified = device.modified;
            v
        };
        if !app.module_defs.is_empty() {
            return Ok(with_project(self.unsupported(info, address)));
        }
        let (values, notes) = Values::from_project(&app, &device.parameters)?;
        let ev = evaluate(&app, &values)?;
        let active = ev.object_refs(&app);
        let mut links: HashMap<u32, Vec<String>> = HashMap::new();
        let mut shown = 0;
        for (number, r) in &active {
            if let Some(gas) = device.links.get(&app.com_refs[*r as usize].id) {
                links.insert(*number, gas.iter().map(|g| group_address_text(*g)).collect());
                shown += 1;
            }
        }
        let dormant_links = device.links.values().filter(|l| !l.is_empty()).count().saturating_sub(shown);
        let mut distinct: Vec<u16> = device.links.values().flatten().copied().collect();
        distinct.sort();
        distinct.dedup();
        // Vorschlaege: Adressen, deren Beschreibung eine Adresse des Objekts nennt.
        let described: Vec<(String, String, Option<String>, String)> = self
            .open()?
            .project
            .group_addresses()
            .into_iter()
            .filter(|g| !g.description.is_empty())
            .map(|g| (group_address_text(g.address), g.name.clone(), g.datapoint_type.as_deref().map(datapoint_text), g.description.clone()))
            .collect();
        let in_device = self.device_links(&device, &app);
        let removed_links: Vec<RemovedLink> = in_device
            .iter()
            .flatten()
            .filter(|(n, _)| !active.contains_key(n))
            .map(|(n, list)| RemovedLink {
                number: *n,
                name: app.com_objects.iter().find(|o| o.number == *n).map(|o| o.text.clone()).unwrap_or_default(),
                group_addresses: list.clone(),
            })
            .collect();
        let objects = build_objects(&app, &values, &ev, &self.language)
            .into_iter()
            .map(|o| {
                let group_addresses = links.remove(&o.number).unwrap_or_default();
                let suggestions = described
                    .iter()
                    .filter(|(text, ..)| !group_addresses.contains(text))
                    .filter_map(|(text, name, datapoint, description)| {
                        let because: Vec<String> = group_addresses.iter().filter(|a| names_address(description, a)).cloned().collect();
                        (!because.is_empty()).then(|| LinkSuggestion { address: text.clone(), name: name.clone(), datapoint: datapoint.clone(), because })
                    })
                    .collect();
                let device_addresses = in_device.as_ref().map(|m| m.get(&o.number).cloned().unwrap_or_default());
                ObjectRow { group_addresses, object: o, suggestions, device_addresses }
            })
            .collect();
        Ok(with_project(DeviceView {
            device_id: None,
            name: None,
            description: None,
            read_from_device: false,
            modified: false,
            application: info,
            address,
            parameters: build_view(&app, &values, &self.language)?,
            objects,
            group_address_count: distinct.len(),
            dormant_links,
            removed_links,
            notes,
            unsupported: None,
        }))
    }

    /// Prueft das Projekt auf Widersprueche: Adressen, deren Typ nicht zu den verknuepften
    /// Objekten passt, Objekte unterschiedlicher Laenge an einer Adresse, Verknuepfungen an
    /// inaktiven Objekten, Geraete ohne Katalog.
    pub fn project_check(&mut self) -> Result<Vec<Finding>, String> {
        let (groups, devices, mut findings): (Vec<u16>, Vec<_>, Vec<Finding>) = {
            let open = self.open()?;
            let groups = open.project.group_addresses().iter().map(|g| g.address).collect();
            let devices = open.project.devices().iter().map(|p| (p.device.id.clone(), p.address(), p.device.name.clone(), p.device.application.clone())).collect();
            let findings = open
                .project
                .check()
                .into_iter()
                .map(|text| Finding { severity: "fehler", kind: "Aufbau des Projekts", text, group: None, device_id: None })
                .collect();
            (groups, devices, findings)
        };
        for (id, address, name, application) in devices {
            let label = address.unwrap_or_else(|| id.clone());
            match application {
                None => {}
                Some(app) if !self.library.as_ref().is_some_and(|l| l.has_app(&app)) => findings.push(Finding {
                    severity: "hinweis",
                    kind: "Katalog fehlt",
                    text: format!("{label} {name}: Die Applikation {app} liegt in keinem Katalog vor. Das Geraet laesst sich nicht auswerten."),
                    group: None,
                    device_id: Some(id),
                }),
                Some(_) => {}
            }
        }
        for address in groups {
            let g = self.project_group(address)?;
            let label = if g.name.is_empty() { g.text.clone() } else { format!("{} \"{}\"", g.text, g.name) };
            if g.hidden_links > 0 {
                findings.push(Finding {
                    severity: "hinweis",
                    kind: "Verknuepfung an inaktivem Objekt",
                    text: format!("{label}: {} Verknuepfungen haengen an Objekten, die bei den aktuellen Parametern nicht aktiv sind.", g.hidden_links),
                    group: Some(address),
                    device_id: None,
                });
            }
            let mut sizes: Vec<Option<u32>> = g.uses.iter().map(|u| u.object.size_bits).collect();
            sizes.sort();
            sizes.dedup();
            if sizes.len() > 1 {
                findings.push(Finding {
                    severity: "fehler",
                    kind: "Unterschiedliche Laengen",
                    text: format!("{label}: Die verknuepften Objekte haben unterschiedliche Laengen. Sie koennen sich nicht verstehen."),
                    group: Some(address),
                    device_id: None,
                });
            }
            // Passt der Datenpunkttyp der Adresse zu den Objekten? Verglichen wird der Haupttyp
            // (die Zahl vor dem Punkt); er legt Laenge und Grundbedeutung fest.
            if let Some(main) = g.datapoint.as_deref().and_then(|d| d.split('.').next()) {
                for u in &g.uses {
                    let mains: Vec<&str> = u.object.datapoint_types.iter().filter_map(|d| d.split('.').next()).collect();
                    if !mains.is_empty() && !mains.contains(&main) {
                        findings.push(Finding {
                            severity: "fehler",
                            kind: "Datenpunkttyp passt nicht",
                            text: format!(
                                "{label} hat den Typ {}, das verknuepfte Objekt {} \"{}\" ({}) von {} {} hat {}. Vermutlich stimmt der Name der Adresse nicht mehr.",
                                g.datapoint.as_deref().unwrap_or(""),
                                u.object.number,
                                u.object.name,
                                u.object.function,
                                u.device_address.as_deref().unwrap_or(""),
                                u.device_name,
                                u.object.datapoint_types.join(", ")
                            ),
                            group: Some(address),
                            device_id: Some(u.device_id.clone()),
                        });
                        break;
                    }
                }
            }
        }
        Ok(findings)
    }

    /// Eine Gruppenadresse mit allen Objekten des Projekts, die sie benutzen.
    pub fn project_group(&mut self, address: u16) -> Result<GroupAddressEntry, String> {
        let (group, users) = {
            let open = self.open()?;
            let group = open.project.group_address(address).cloned();
            let users: Vec<(Device, Option<String>)> = open
                .project
                .devices()
                .into_iter()
                .filter(|p| p.device.links.values().flatten().any(|g| *g == address))
                .map(|p| (p.device.clone(), p.address()))
                .collect();
            (group, users)
        };
        let mut entry = GroupAddressEntry {
            address,
            text: group_address_text(address),
            name: group.as_ref().map(|g| g.name.clone()).unwrap_or_default(),
            datapoint: group.as_ref().and_then(|g| g.datapoint_type.as_deref()).map(datapoint_text),
            description: group.map(|g| g.description).unwrap_or_default(),
            uses: Vec::new(),
            hidden_links: 0,
        };
        for (device, device_address) in users {
            let linked: Vec<(&String, bool)> =
                device.links.iter().filter(|(_, gas)| gas.contains(&address)).map(|(k, gas)| (k, gas[0] == address)).collect();
            let app = device.application.as_ref().and_then(|a| self.app(a).ok()).filter(|a| a.module_defs.is_empty());
            let evaluated = app.as_ref().and_then(|app| {
                let (values, _) = Values::from_project(app, &device.parameters).ok()?;
                let ev = evaluate(app, &values).ok()?;
                let objects = build_objects(app, &values, &ev, &self.language);
                Some((ev.object_refs(app), objects))
            });
            let Some((active, objects)) = evaluated else {
                entry.hidden_links += linked.len();
                continue;
            };
            let app = app.unwrap();
            for (key, sending) in linked {
                let number = active.iter().find(|(_, r)| app.com_refs[**r as usize].id == *key).map(|(n, _)| *n);
                match number.and_then(|n| objects.iter().find(|o| o.number == n)) {
                    Some(object) => entry.uses.push(GroupAddressUse {
                        device_id: device.id.clone(),
                        device_address: device_address.clone(),
                        device_name: device.name.clone(),
                        object: object.clone(),
                        sending,
                    }),
                    None => entry.hidden_links += 1,
                }
            }
        }
        entry.uses.sort_by(|a, b| {
            let key = |u: &GroupAddressUse| (!u.sending, u.device_address.as_deref().map(crate::address_key).unwrap_or_default(), u.object.number);
            key(a).cmp(&key(b))
        });
        Ok(entry)
    }
}

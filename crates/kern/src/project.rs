//! Das Projekt: die Wahrheit des Werkzeugs ueber eine Anlage.
//!
//! Ein Projekt haelt, was sich nicht aus Katalogen ergibt: welche Geraete es gibt und wo sie
//! sitzen, welche Werte ihre Parameter haben, welche Kommunikationsobjekte mit welchen
//! Gruppenadressen verknuepft sind und wie Adressen und Raeume heissen. Gespeichert wird es als
//! lesbares JSON, damit es sich vergleichen und versionieren laesst.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::eval::{Evaluation, Value, Values};
use crate::image::ImageReport;
use crate::model::AppProgram;
use crate::tables::group_address_text;

pub const FORMAT: &str = "knx-projekt";
pub const VERSION: u32 = 1;

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    /// Kennung des Dateiformats, immer `knx-projekt`.
    pub format: String,
    pub version: u32,
    pub name: String,
    /// `ThreeLevel`, `TwoLevel` oder `Free`.
    #[serde(default = "three_level")]
    pub group_address_style: String,
    #[serde(default)]
    pub areas: Vec<Area>,
    /// Geraete ohne Platz in der Topologie.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unassigned: Vec<Device>,
    #[serde(default)]
    pub group_ranges: Vec<GroupRange>,
    /// Gebaeudestruktur: Gebaeude, Geschosse, Raeume, Verteiler ...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spaces: Vec<Space>,
}

fn three_level() -> String {
    "ThreeLevel".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub address: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub address: u32,
    #[serde(default)]
    pub name: String,
    /// Medium laut Stammdaten, z. B. `MT-0` fuer Zweidraht.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub medium: Option<String>,
    #[serde(default)]
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// Kennung innerhalb des Projekts, bleibt bei Adressaenderungen gleich.
    pub id: String,
    /// Teilnehmernummer in der Linie; fehlt, solange keine Adresse vergeben ist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<u32>,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Applikationsprogramm aus dem Katalog, z. B. `M-0083_A-0030-20-FCCB`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application: Option<String>,
    /// Produkt und Hardware-Zuordnung aus dem Katalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware2program: Option<String>,
    /// Werte von Parameter-Ansichten in Katalogschreibweise (Ansicht-Id -> Wert). Was fehlt, hat
    /// den Vorgabewert des Katalogs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, String>,
    /// Verknuepfungen: Objekt-Ansicht -> Gruppenadressen. Die erste ist die Hauptadresse, auf
    /// die das Objekt sendet.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<String, Vec<u16>>,
    /// Instanzen von Modulen samt Argumenten (bei modular aufgebauten Applikationen).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<ModuleInstance>,
    /// Woher der Stand stammt, z. B. der Dateiname eines Geraeteabbilds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Der Stand wurde aus dem Geraet gelesen (und nicht nur geplant).
    #[serde(default, skip_serializing_if = "is_false")]
    pub read_from_device: bool,
    /// Parameter oder Verknuepfungen wurden seit dem Einlesen geaendert: Projekt und Geraet
    /// stimmen nicht mehr ueberein, bis das Geraet neu geladen wird.
    #[serde(default, skip_serializing_if = "is_false")]
    pub modified: bool,
    /// Beim naechsten Laden Reste frueherer Einstellungen auf den Auslieferungszustand des
    /// Katalogs zuruecksetzen (`build::reset_leftovers`). Sonst bleiben Bits ohne Wirkung so,
    /// wie sie im Geraet stehen.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reset_leftovers: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModuleInstance {
    pub id: String,
    pub module: String,
    /// Stelle der Instanz in einer Wiederholung, in der Schreibweise der ETS (z. B. `28x1`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_index: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arguments: Vec<(String, String)>,
}

/// Bereich von Gruppenadressen mit Namen, z. B. eine Haupt- oder Mittelgruppe.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GroupRange {
    pub name: String,
    pub start: u16,
    pub end: u16,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<GroupRange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addresses: Vec<GroupAddress>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GroupAddress {
    pub address: u16,
    #[serde(default)]
    pub name: String,
    /// Datenpunkttyp laut Stammdaten, z. B. `DPST-1-1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datapoint_type: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Space {
    pub name: String,
    /// Art laut ETS: `Building`, `BuildingPart`, `Floor`, `Room`, `DistributionBoard` ...
    pub kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spaces: Vec<Space>,
    /// Kennungen der Geraete, die hier sitzen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<String>,
}

/// Ein Geraet samt seiner Lage in der Topologie.
pub struct Placed<'a> {
    pub area: Option<u32>,
    pub line: Option<u32>,
    pub device: &'a Device,
}

impl Placed<'_> {
    /// Physikalische Adresse `Bereich.Linie.Teilnehmer`, soweit vergeben.
    pub fn address(&self) -> Option<String> {
        Some(format!("{}.{}.{}", self.area?, self.line?, self.device.address?))
    }
}

impl Project {
    pub fn new(name: impl Into<String>) -> Self {
        Project {
            format: FORMAT.to_string(),
            version: VERSION,
            name: name.into(),
            group_address_style: three_level(),
            areas: Vec::new(),
            unassigned: Vec::new(),
            group_ranges: Vec::new(),
            spaces: Vec::new(),
        }
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let project: Project = serde_json::from_str(&text).map_err(|e| format!("{}: kein lesbares Projekt ({e})", path.display()))?;
        if project.format != FORMAT {
            return Err(format!("{}: unbekanntes Format {:?}", path.display(), project.format));
        }
        if project.version > VERSION {
            return Err(format!(
                "{}: Das Projekt hat Formatversion {}, dieses Programm versteht nur bis Version {VERSION}.",
                path.display(),
                project.version
            ));
        }
        Ok(project)
    }

    /// Schreibt das Projekt. Erst in eine Nachbardatei, dann umbenennen: Ein Abbruch mittendrin
    /// laesst die bisherige Datei unversehrt.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let mut text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        text.push('\n');
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Alle Geraete mit ihrer Lage, in der Reihenfolge der Topologie.
    pub fn devices(&self) -> Vec<Placed<'_>> {
        let mut out = Vec::new();
        for a in &self.areas {
            for l in &a.lines {
                for d in &l.devices {
                    out.push(Placed { area: Some(a.address), line: Some(l.address), device: d });
                }
            }
        }
        out.extend(self.unassigned.iter().map(|d| Placed { area: None, line: None, device: d }));
        out
    }

    /// Werte der Ansichten ohne Speicher, die das Projekt fuer das Geraet mit dieser Adresse kennt.
    /// Diese Werte stehen in keinem Abbild; ohne sie gelten Vorgabewerte, und Seiten koennen fehlen.
    /// `None`, wenn das Projekt kein Geraet mit dieser Adresse und dieser Applikation hat.
    pub fn project_only_values(&self, address: &str, app: &AppProgram) -> Result<Option<Vec<(u32, Value)>>, String> {
        let Some(placed) = self.devices().into_iter().find(|p| p.address().as_deref() == Some(address)) else {
            return Ok(None);
        };
        if placed.device.application.as_deref() != Some(app.id.as_str()) {
            return Ok(None);
        }
        let mut out = Vec::new();
        for (ref_id, text) in &placed.device.parameters {
            let Some(idx) = app.refs.iter().position(|r| r.id == *ref_id) else { continue };
            let p = &app.params[app.refs[idx].param as usize];
            if crate::codec::memory_bits(app, p)?.is_some() {
                continue;
            }
            let v = crate::eval::parse_value(&app.types[p.type_idx as usize].kind, text)
                .map_err(|e| format!("Projekt, Geraet {address}, Ansicht {ref_id}: {e}"))?;
            out.push((idx as u32, v));
        }
        Ok(Some(out))
    }

    pub fn device(&self, id: &str) -> Option<Placed<'_>> {
        self.devices().into_iter().find(|p| p.device.id == id)
    }

    pub fn device_mut(&mut self, id: &str) -> Option<&mut Device> {
        self.areas
            .iter_mut()
            .flat_map(|a| a.lines.iter_mut())
            .flat_map(|l| l.devices.iter_mut())
            .chain(self.unassigned.iter_mut())
            .find(|d| d.id == id)
    }

    /// Kennung des Geraets mit dieser physikalischen Adresse.
    pub fn device_at(&self, area: u32, line: u32, device: u32) -> Option<String> {
        self.devices()
            .into_iter()
            .find(|p| p.area == Some(area) && p.line == Some(line) && p.device.address == Some(device))
            .map(|p| p.device.id.clone())
    }

    /// Eine noch nicht vergebene Geraetekennung.
    pub fn next_device_id(&self) -> String {
        let max = self
            .devices()
            .iter()
            .filter_map(|p| p.device.id.strip_prefix("D-").and_then(|n| n.parse::<u32>().ok()))
            .max()
            .unwrap_or(0);
        format!("D-{}", max + 1)
    }

    /// Die Linie `area.line`; wird angelegt, wenn es sie noch nicht gibt.
    pub fn line_mut(&mut self, area: u32, line: u32) -> &mut Line {
        if !self.areas.iter().any(|a| a.address == area) {
            self.areas.push(Area { address: area, name: String::new(), lines: Vec::new() });
            self.areas.sort_by_key(|a| a.address);
        }
        let a = self.areas.iter_mut().find(|a| a.address == area).unwrap();
        if !a.lines.iter().any(|l| l.address == line) {
            a.lines.push(Line { address: line, name: String::new(), medium: None, devices: Vec::new() });
            a.lines.sort_by_key(|l| l.address);
        }
        a.lines.iter_mut().find(|l| l.address == line).unwrap()
    }

    /// Alle Gruppenadressen des Projekts.
    pub fn group_addresses(&self) -> Vec<&GroupAddress> {
        fn walk<'a>(ranges: &'a [GroupRange], out: &mut Vec<&'a GroupAddress>) {
            for r in ranges {
                out.extend(r.addresses.iter());
                walk(&r.ranges, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.group_ranges, &mut out);
        out
    }

    pub fn group_address(&self, address: u16) -> Option<&GroupAddress> {
        self.group_addresses().into_iter().find(|g| g.address == address)
    }

    pub fn group_address_mut(&mut self, address: u16) -> Option<&mut GroupAddress> {
        fn find(ranges: &mut [GroupRange], address: u16) -> Option<&mut GroupAddress> {
            for r in ranges {
                if let Some(i) = r.addresses.iter().position(|g| g.address == address) {
                    return Some(&mut r.addresses[i]);
                }
                if let Some(g) = find(&mut r.ranges, address) {
                    return Some(g);
                }
            }
            None
        }
        find(&mut self.group_ranges, address)
    }

    /// Entfernt eine Gruppenadresse aus dem Verzeichnis. Verknuepfungen fasst das nicht an.
    pub fn remove_group_address(&mut self, address: u16) -> bool {
        fn remove(ranges: &mut [GroupRange], address: u16) -> bool {
            for r in ranges {
                if let Some(i) = r.addresses.iter().position(|g| g.address == address) {
                    r.addresses.remove(i);
                    return true;
                }
                if remove(&mut r.ranges, address) {
                    return true;
                }
            }
            false
        }
        remove(&mut self.group_ranges, address)
    }

    /// Der Bereich mit genau diesen Grenzen.
    pub fn group_range_mut(&mut self, start: u16, end: u16) -> Option<&mut GroupRange> {
        fn find(ranges: &mut [GroupRange], start: u16, end: u16) -> Option<&mut GroupRange> {
            for r in ranges {
                if r.start == start && r.end == end {
                    return Some(r);
                }
                if r.start <= start && end <= r.end {
                    if let Some(x) = find(&mut r.ranges, start, end) {
                        return Some(x);
                    }
                }
            }
            None
        }
        find(&mut self.group_ranges, start, end)
    }

    /// Stellt sicher, dass es die Gruppenadresse gibt. Fehlt sie, wird sie in der passenden
    /// Haupt- und Mittelgruppe angelegt (die bei Bedarf ebenfalls entstehen). 0/0/0 ist keine
    /// Gruppenadresse und wird abgelehnt.
    pub fn ensure_group_address(&mut self, address: u16, datapoint_type: Option<&str>) -> Result<(), String> {
        if address == 0 {
            return Err("0/0/0 ist keine gültige Gruppenadresse.".into());
        }
        if self.group_address(address).is_some() {
            return Ok(());
        }
        let (main, middle) = (address >> 11, (address >> 8) & 7);
        let main_start = main << 11;
        let main_end = main_start | 0x7FF;
        let pos = match self.group_ranges.iter().position(|r| r.start <= address && address <= r.end) {
            Some(p) => p,
            None => {
                self.group_ranges.push(GroupRange {
                    name: format!("Hauptgruppe {main}"),
                    start: main_start.max(1),
                    end: main_end,
                    ranges: Vec::new(),
                    addresses: Vec::new(),
                });
                self.group_ranges.sort_by_key(|r| r.start);
                self.group_ranges.iter().position(|r| r.start <= address && address <= r.end).unwrap()
            }
        };
        let range = &mut self.group_ranges[pos];
        let entry = GroupAddress {
            address,
            name: String::new(),
            datapoint_type: datapoint_type.map(str::to_string),
            description: String::new(),
        };
        // Zweistufige oder freie Bereiche haben keine Mittelgruppen: dann direkt einhaengen.
        let target = if range.ranges.is_empty() && !range.addresses.is_empty() {
            range
        } else {
            let mid_start = main_start | (middle << 8);
            let mid_end = mid_start | 0xFF;
            if !range.ranges.iter().any(|r| r.start <= address && address <= r.end) {
                range.ranges.push(GroupRange {
                    name: format!("Mittelgruppe {main}/{middle}"),
                    start: mid_start.max(1),
                    end: mid_end,
                    ranges: Vec::new(),
                    addresses: Vec::new(),
                });
                range.ranges.sort_by_key(|r| r.start);
            }
            range.ranges.iter_mut().find(|r| r.start <= address && address <= r.end).unwrap()
        };
        target.addresses.push(entry);
        target.addresses.sort_by_key(|g| g.address);
        Ok(())
    }

    /// Unstimmigkeiten im Projekt, die der Benutzer kennen sollte.
    pub fn check(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = BTreeMap::new();
        for p in self.devices() {
            if let Some(a) = p.address() {
                if let Some(other) = seen.insert(a.clone(), p.device.id.clone()) {
                    out.push(format!("Die Adresse {a} ist doppelt vergeben ({other} und {}).", p.device.id));
                }
            }
            for gas in p.device.links.values() {
                for ga in gas {
                    if self.group_address(*ga).is_none() {
                        out.push(format!(
                            "{}: verknuepft mit der Gruppenadresse {}, die es im Projekt nicht gibt.",
                            p.address().unwrap_or_else(|| p.device.id.clone()),
                            group_address_text(*ga)
                        ));
                    }
                }
            }
        }
        let mut addresses = BTreeMap::new();
        for g in self.group_addresses() {
            if addresses.insert(g.address, ()).is_some() {
                out.push(format!("Die Gruppenadresse {} kommt mehrfach vor.", group_address_text(g.address)));
            }
        }
        out
    }
}

/// Wert in Katalogschreibweise, wie er im Projekt steht. `None` fuer Werte, die das Projekt
/// noch nicht ausdruecken kann (Bytefolgen wie Farben oder IP-Adressen).
pub fn value_text(v: &Value) -> Option<String> {
    match v {
        Value::Int(i) => Some(i.to_string()),
        Value::Float(f) => Some(f.to_string()),
        Value::Text(t) => Some(t.clone()),
        Value::Bytes(_) | Value::None => None,
    }
}

/// Stand eines Geraets, wie er ins Projekt uebernommen wird.
#[derive(Debug, Default, Clone)]
pub struct DeviceState {
    pub parameters: BTreeMap<String, String>,
    pub links: BTreeMap<String, Vec<u16>>,
    pub notes: Vec<String>,
}

/// Leitet aus einem eingelesenen Geraet den Projektstand ab.
///
/// Parameter: Ins Projekt kommen die Werte, die vom Vorgabewert abweichen und gerade wirken,
/// also sichtbare Ansichten und solche, deren Wert eine geltende Fallunterscheidung abfragt
/// (oft unsichtbare Hilfswerte). Damit ergibt der Projektstand dieselbe Auswertung wie das
/// Geraet. Draussen bleibt, was nichts bewirkt: Reste frueherer Einstellungen in unbeteiligten
/// Parametern und geschaetzte Schalter ohne Speicher, die niemand abfragt.
///
/// Verknuepfungen: aus Zuordnungs- und Adresstabelle, je Objekt in Tabellenreihenfolge.
pub fn device_state(app: &AppProgram, values: &Values, ev: &Evaluation, image: &ImageReport) -> Result<DeviceState, String> {
    let defaults = Values::defaults(app)?;
    let mut state = DeviceState::default();
    let mut inexpressible = 0;
    for (i, r) in app.refs.iter().enumerate() {
        let (v, d) = (values.get(i as u32), defaults.get(i as u32));
        if v == d {
            continue;
        }
        if !(ev.visible[i] || ev.tested[i]) {
            continue;
        }
        match value_text(v) {
            Some(text) => {
                state.parameters.insert(r.id.clone(), text);
            }
            None => inexpressible += 1,
        }
    }
    if inexpressible > 0 {
        state.notes.push(format!(
            "{inexpressible} geaenderte Werte (Farben, IP-Adressen, Rohdaten) lassen sich im Projekt noch nicht ausdruecken."
        ));
    }

    let groups = image.address_table.as_ref().map(|t| t.group_addresses.as_slice()).unwrap_or(&[]);
    let active = ev.object_refs(app);
    if let Some(assoc) = &image.association_table {
        for (addr_idx, object) in &assoc.entries {
            let Some(ga) = groups.get((*addr_idx as usize).wrapping_sub(1)) else {
                state.notes.push(format!("Zuordnung verweist auf Adressindex {addr_idx}, den es nicht gibt."));
                continue;
            };
            // Ein verknuepftes Objekt ohne geltende Ansicht behaelt seine Verknuepfung unter der
            // Objektnummer, damit nichts verloren geht.
            let key = match active.get(&(*object as u32)) {
                Some(r) => app.com_refs[*r as usize].id.clone(),
                None => {
                    state.notes.push(format!("Objekt {object} ist verknuepft, aber laut Auswertung nicht aktiv."));
                    format!("#{object}")
                }
            };
            let list = state.links.entry(key).or_default();
            if !list.contains(ga) {
                list.push(*ga);
            }
        }
    }
    Ok(state)
}

/// Macht aus den Verknuepfungen eines Geraets im Projekt (je Objekt-Ansicht) die Verknuepfungen
/// je Objektnummer, wie sie in die Tabellen gehoeren. Es zaehlt die geltende Ansicht jedes aktiven
/// Objekts. Dazu die Schluessel der Verknuepfungen, die an keinem aktiven Objekt haengen: Sie
/// ruhen und kommen nicht ins Geraet.
pub fn object_links(app: &AppProgram, ev: &Evaluation, links: &BTreeMap<String, Vec<u16>>) -> (BTreeMap<u32, Vec<u16>>, Vec<String>) {
    let mut out = BTreeMap::new();
    let mut used = std::collections::BTreeSet::new();
    for (number, r) in ev.object_refs(app) {
        let id = &app.com_refs[r as usize].id;
        if let Some(list) = links.get(id).filter(|l| !l.is_empty()) {
            out.insert(number, list.clone());
            used.insert(id.as_str());
        }
    }
    let dormant = links.iter().filter(|(k, l)| !l.is_empty() && !used.contains(k.as_str())).map(|(k, _)| k.clone()).collect();
    (out, dormant)
}

//! Sitzungsschicht zwischen Kern und Oberflaeche.
//!
//! Eine `Session` kennt die Datenquellen (Katalogordner, Ordner mit Geraeteabbildern), haelt
//! geladene Applikationen vor und liefert fertig aufbereitete, serialisierbare Daten. Sie weiss
//! nichts von einem bestimmten Oberflaechen-Baukasten: Dieselben Funktionen bedienen die
//! Tauri-Anwendung und die Kommandozeile.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use twistedgreen_kern::eval::{Value, Values, evaluate};
use twistedgreen_kern::image::{DeviceMemory, check_image, check_objects};
use twistedgreen_kern::library::{CatalogProduct, Library};
use twistedgreen_kern::master::Master;
use twistedgreen_kern::model::AppProgram;
use twistedgreen_kern::tables::group_address_text;
use twistedgreen_kern::view::{ObjectView, ViewNode, build_objects, build_view};
use serde::{Deserialize, Serialize};

pub mod bus;
pub mod dispatch;
pub mod program;
pub mod project;
pub use project::{Finding, GroupAddressEntry, GroupAddressUse, ProjectOverview};

/// Woher die Sitzung ihre Daten nimmt.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Sources {
    /// Dateien oder Ordner mit `.knxprod`/`.knxproj`.
    pub catalogs: Vec<PathBuf>,
    /// Ordner mit Geraeteabbildern (JSON mit `pa`, `app`, `segments`).
    pub dumps: Option<PathBuf>,
    /// Werte von Ansichten ohne Speicher je Abbild (JSON: Dateiname -> Ansicht-Id -> Wert).
    pub switches: Option<PathBuf>,
    /// Zuletzt geoeffnetes Projekt; wird beim Start wieder geladen.
    pub project: Option<PathBuf>,
    /// KNXnet/IP-Schnittstelle zum Bus: IP-Adresse oder Name, wahlweise mit `:Port`.
    pub gateway: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub sources: Sources,
    pub application_count: usize,
    pub master_version: Option<u32>,
    pub language: String,
    /// Warum die Kataloge nicht geladen werden konnten.
    pub error: Option<String>,
    /// Programmieren ist in dieser Sitzung freigegeben.
    pub programming: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceEntry {
    pub file: String,
    pub address: String,
    pub time: Option<String>,
    pub application_id: String,
    pub application_name: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub id: String,
    pub name: String,
    pub manufacturer_id: String,
    pub manufacturer_name: Option<String>,
    pub mask_version: String,
    pub mask_name: Option<String>,
    pub management_model: Option<String>,
    pub load_procedure_style: String,
    /// Verlangte Hersteller-Erweiterungen der ETS (Art).
    pub plugins: Vec<String>,
    pub secure: bool,
    pub module_count: usize,
    pub parameter_count: usize,
    pub object_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectRow {
    #[serde(flatten)]
    pub object: ObjectView,
    pub group_addresses: Vec<String>,
    /// Gruppenadressen, deren Beschreibung eine der Adressen dieses Objekts nennt (z. B.
    /// "bisher 0/0/2") und die mit dem Objekt noch nicht verknuepft sind.
    pub suggestions: Vec<LinkSuggestion>,
    /// Verknuepfungen dieses Objekts im zuletzt eingelesenen Geraet (erste = sendende);
    /// `None`, wenn es keinen eingelesenen Stand gibt, mit dem sich vergleichen laesst.
    pub device_addresses: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedLink {
    pub number: u32,
    pub name: String,
    pub group_addresses: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkSuggestion {
    /// Die vorgeschlagene Adresse, dreistufig.
    pub address: String,
    pub name: String,
    pub datapoint: Option<String>,
    /// Welche Adressen des Objekts ihre Beschreibung nennt.
    pub because: Vec<String>,
}

/// Alles, was die Oberflaeche zu einem Geraet oder Katalogprodukt zeigt.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    /// Kennung des Geraets im Projekt (fehlt bei Katalogprodukten und einzelnen Abbildern).
    pub device_id: Option<String>,
    /// Name und Beschreibung laut Projekt.
    pub name: Option<String>,
    pub description: Option<String>,
    /// Der Stand stammt aus dem Geraet (und ist nicht nur geplant).
    pub read_from_device: bool,
    /// Seit dem Einlesen geaendert: Projekt und Geraet stimmen nicht mehr ueberein.
    pub modified: bool,
    pub application: AppInfo,
    /// Physikalische Adresse, wenn es ein eingelesenes Geraet ist.
    pub address: Option<String>,
    pub parameters: Vec<ViewNode>,
    pub objects: Vec<ObjectRow>,
    pub group_address_count: usize,
    /// Verknuepfungen an Objekten, die bei den aktuellen Parametern nicht aktiv sind. Sie ruhen:
    /// Sie stehen im Projekt, kommen aber nicht ins Geraet.
    pub dormant_links: usize,
    /// Objekte, die im eingelesenen Geraet verknuepft, im Projekt aber nicht aktiv sind: Ihre
    /// Verknuepfungen entfallen beim Programmieren.
    pub removed_links: Vec<RemovedLink>,
    /// Hinweise, z. B. Abweichungen zwischen Auswertung und Geraet.
    pub notes: Vec<String>,
    /// Gesetzt, wenn der Kern diese Applikation noch nicht auswerten kann.
    pub unsupported: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogManufacturer {
    pub id: String,
    pub name: String,
    pub products: Vec<CatalogProduct>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogView {
    pub manufacturers: Vec<CatalogManufacturer>,
    /// Kataloge, die sich nicht lesen liessen.
    pub unreadable: usize,
}

pub struct Session {
    pub(crate) sources: Sources,
    pub(crate) language: String,
    pub(crate) library: Option<Library>,
    pub(crate) master: Option<Master>,
    load_error: Option<String>,
    apps: HashMap<String, Arc<AppProgram>>,
    catalog: Option<Arc<CatalogView>>,
    pub(crate) project: Option<project::Open>,
    /// Programmieren freigegeben. Aus Vorsicht nie gespeichert: Wer schreiben will, sagt es beim Start.
    pub programming: bool,
    /// Pause nach jeder Anfrage an ein Geraet, damit der uebrige Busverkehr Platz findet.
    pub bus_gap: std::time::Duration,
}

/// Liest die Werte ohne Speicher fuer ein Abbild aus einer Schalterdatei
/// (JSON: Abbild-Dateiname -> Schluessel -> Wert).
///
/// Der Schluessel ist die Kennung einer Parameter-Ansicht oder der Name eines Parameters. Ein Name
/// gilt fuer alle Ansichten der Parameter dieses Namens, die nur im Projekt stehen (ohne Speicher).
/// Parameter mit Speicher bekommen ihren Wert aus dem Abbild; ein Name, der nur solche trifft, wird
/// deshalb uebergangen. Ein Schluessel, der zu nichts passt, ist ein Fehler. Treffen eine Kennung
/// und ein Name dieselbe Ansicht, gilt der Name (Kennungen zuerst, Namen danach).
pub(crate) fn read_switches(path: &Path, file: &str, app: &AppProgram) -> Result<Vec<(u32, Value)>, String> {
    use twistedgreen_kern::model::Location;
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let all: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    let Some(map) = all.get(file).and_then(|v| v.as_object()) else { return Ok(out) };
    let parse = |key: &str, v: &serde_json::Value| -> Result<Value, String> {
        Ok(match v {
            serde_json::Value::Number(n) if n.is_i64() => Value::Int(n.as_i64().unwrap()),
            serde_json::Value::Number(n) => Value::Float(n.as_f64().unwrap_or(0.0)),
            serde_json::Value::String(t) => Value::Text(t.clone()),
            other => return Err(format!("{}: Wert {other} für {key} nicht deutbar", path.display())),
        })
    };
    let mut by_ref: BTreeMap<u32, Value> = BTreeMap::new();
    let mut names = Vec::new();
    for (key, v) in map {
        match app.refs.iter().position(|r| r.id == *key) {
            Some(idx) => {
                by_ref.insert(idx as u32, parse(key, v)?);
            }
            None => names.push((key, v)),
        }
    }
    for (key, v) in names {
        let value = parse(key, v)?;
        let named: Vec<usize> = app.params.iter().enumerate().filter(|(_, p)| p.name == *key).map(|(i, _)| i).collect();
        if named.is_empty() {
            return Err(format!("{}: {key} ist weder eine Ansicht noch ein Parameter der Applikation {}.", path.display(), app.id));
        }
        for (i, r) in app.refs.iter().enumerate() {
            let p = &app.params[r.param as usize];
            if named.contains(&(r.param as usize)) && p.union.is_none() && matches!(p.location, Location::None) {
                by_ref.insert(i as u32, value.clone());
            }
        }
    }
    out.extend(by_ref);
    Ok(out)
}

pub(crate) fn hex(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("ungueltige Hex-Daten".into());
    }
    Ok((0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect())
}

/// Sortierschluessel fuer physikalische Adressen wie `1.1.12`.
pub(crate) fn address_key(a: &str) -> Vec<u32> {
    a.split('.').map(|p| p.parse().unwrap_or(u32::MAX)).collect()
}

impl Session {
    pub fn new(sources: Sources) -> Self {
        let mut s = Session {
            sources: Sources::default(),
            language: "de-DE".to_string(),
            library: None,
            master: None,
            load_error: None,
            apps: HashMap::new(),
            catalog: None,
            project: None,
            programming: false,
            bus_gap: std::time::Duration::from_millis(20),
        };
        s.set_sources(sources);
        // Das zuletzt benutzte Projekt wieder oeffnen; scheitert das, startet die Sitzung leer.
        if let Some(path) = s.sources.project.clone() {
            let _ = s.project_open(&path);
        }
        s
    }

    /// Setzt die Datenquellen und liest die Kataloge neu ein.
    pub fn set_sources(&mut self, mut sources: Sources) {
        if sources.project.is_none() {
            sources.project = self.sources.project.clone();
        }
        // Nur wenn sich die Kataloge aendern, muss neu gelesen werden; Abbildordner, Schalterdatei
        // und Schnittstelle lassen sich so umstellen.
        let same_catalogs = sources.catalogs == self.sources.catalogs && self.library.is_some();
        self.sources = sources;
        if same_catalogs {
            return;
        }
        self.apps.clear();
        self.catalog = None;
        self.library = None;
        self.master = None;
        self.load_error = None;
        if self.sources.catalogs.is_empty() {
            return;
        }
        match Library::scan(&self.sources.catalogs) {
            Ok(lib) => {
                match lib.load_master() {
                    Ok(m) => self.master = Some(m),
                    Err(e) => self.load_error = Some(e),
                }
                self.library = Some(lib);
            }
            Err(e) => self.load_error = Some(e),
        }
    }

    pub fn sources(&self) -> &Sources {
        &self.sources
    }

    pub fn status(&self) -> Status {
        Status {
            sources: self.sources.clone(),
            application_count: self.library.as_ref().map(|l| l.app_ids().count()).unwrap_or(0),
            master_version: self.master.as_ref().map(|m| m.version),
            language: self.language.clone(),
            error: self.load_error.clone(),
            programming: self.programming,
        }
    }

    pub(crate) fn library(&self) -> Result<&Library, String> {
        self.library.as_ref().ok_or_else(|| {
            self.load_error.clone().unwrap_or_else(|| "Es ist noch kein Katalogordner gewaehlt.".to_string())
        })
    }

    pub(crate) fn app(&mut self, id: &str) -> Result<Arc<AppProgram>, String> {
        if let Some(a) = self.apps.get(id) {
            return Ok(a.clone());
        }
        let app = Arc::new(self.library()?.load_app(id)?);
        self.apps.insert(id.to_string(), app.clone());
        Ok(app)
    }

    /// Name der Applikation in der Sprache der Sitzung.
    pub(crate) fn app_name(&self, app: &AppProgram) -> String {
        app.translations.get(&self.language, &app.id, "Name").unwrap_or(&app.name).to_string()
    }

    pub(crate) fn app_info(&self, app: &AppProgram) -> AppInfo {
        let master = self.master.as_ref();
        let mask = master.and_then(|m| m.mask(&app.mask_version));
        AppInfo {
            id: app.id.clone(),
            name: self.app_name(app),
            manufacturer_id: app.manufacturer.clone(),
            manufacturer_name: master
                .and_then(|m| m.manufacturers.iter().find(|x| x.id == app.manufacturer))
                .map(|m| m.name.clone()),
            mask_version: app.mask_version.clone(),
            mask_name: mask.map(|m| m.name.clone()),
            management_model: mask.map(|m| m.management_model.clone()),
            load_procedure_style: app.load_procedure_style.clone(),
            plugins: app.plugins.iter().map(|(kind, _)| kind.clone()).collect(),
            secure: app.other.iter().any(|(k, v)| k == "IsSecureEnabled" && v == "true"),
            module_count: app.module_defs.len(),
            parameter_count: app.params.len(),
            object_count: app.com_objects.len(),
        }
    }

    pub(crate) fn dump_path(&self, file: &str) -> Result<PathBuf, String> {
        let dir = self.sources.dumps.as_ref().ok_or("Es ist kein Ordner mit Geraeteabbildern gewaehlt.")?;
        // Nur der Dateiname zaehlt: Die Oberflaeche darf nicht aus dem Ordner herausgreifen.
        let name = Path::new(file).file_name().ok_or("ungueltiger Dateiname")?;
        Ok(dir.join(name))
    }

    /// Listet die Geraeteabbilder im gewaehlten Ordner, nach Adresse sortiert.
    pub fn devices(&mut self) -> Result<Vec<DeviceEntry>, String> {
        let Some(dir) = self.sources.dumps.clone() else { return Ok(Vec::new()) };
        let mut out = Vec::new();
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for path in entries.flatten().map(|e| e.path()) {
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
            if !json["segments"].is_object() {
                continue;
            }
            let (Some(address), Some(app_id)) = (json["pa"].as_str(), json["app"].as_str()) else { continue };
            let app = self.app(app_id);
            out.push(DeviceEntry {
                file: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                address: address.to_string(),
                time: json["time"].as_str().map(str::to_string),
                application_id: app_id.to_string(),
                application_name: app.as_ref().ok().map(|a| self.app_name(a)),
                error: app.err(),
            });
        }
        out.sort_by(|a, b| address_key(&a.address).cmp(&address_key(&b.address)).then(a.file.cmp(&b.file)));
        Ok(out)
    }

    /// Werte von Ansichten ohne Speicher fuer ein Abbild: aus der Schalterdatei der Quellen, sonst
    /// aus dem Projekt (dem Geraet unter derselben Adresse mit derselben Applikation). Aus dem
    /// Speicher allein sind sie nicht zu erkennen.
    pub(crate) fn switches_for(&self, file: &str, address: Option<&str>, app: &AppProgram) -> Result<Vec<(u32, Value)>, String> {
        self.switches_from(self.sources.switches.as_deref(), file, address, app)
    }

    /// Wie `switches_for`, mit einer bestimmten Schalterdatei.
    pub(crate) fn switches_from(&self, path: Option<&Path>, file: &str, address: Option<&str>, app: &AppProgram) -> Result<Vec<(u32, Value)>, String> {
        let from_file = match path {
            Some(path) => read_switches(path, file, app)?,
            None => Vec::new(),
        };
        if !from_file.is_empty() {
            return Ok(from_file);
        }
        let Some(open) = &self.project else { return Ok(Vec::new()) };
        let Some(placed) = open.project.devices().into_iter().find(|p| p.address().as_deref() == address && address.is_some()) else {
            return Ok(Vec::new());
        };
        if placed.device.application.as_deref() != Some(app.id.as_str()) {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for (ref_id, text) in &placed.device.parameters {
            let Some(idx) = app.refs.iter().position(|r| r.id == *ref_id) else { continue };
            let p = &app.params[app.refs[idx].param as usize];
            if twistedgreen_kern::codec::memory_bits(app, p)?.is_some() {
                continue;
            }
            if let Ok(v) = twistedgreen_kern::eval::parse_value(&app.types[p.type_idx as usize].kind, text) {
                out.push((idx as u32, v));
            }
        }
        Ok(out)
    }

    /// Parameterseiten und Objekte eines eingelesenen Geraets.
    pub fn device(&mut self, file: &str) -> Result<DeviceView, String> {
        let path = self.dump_path(file)?;
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let app = self.app(json["app"].as_str().ok_or("Im Abbild fehlt die Applikation.")?)?;
        let info = self.app_info(&app);
        let address = json["pa"].as_str().map(str::to_string);
        if !app.module_defs.is_empty() {
            return Ok(self.unsupported(info, address));
        }
        let master = self.master.as_ref().ok_or("Die Stammdaten (knx_master.xml) fehlen.")?;
        let mut mem = DeviceMemory::default();
        for (addr, data) in json["segments"].as_object().ok_or("Das Abbild enthaelt keine Segmente.")? {
            let a = u32::from_str_radix(addr, 16).map_err(|_| format!("Segmentadresse {addr}"))?;
            mem.segments.insert(a, hex(data.as_str().unwrap_or(""))?);
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let values = Values::from_device(&app, &mem, &self.switches_for(&name, address.as_deref(), &app)?)?;
        let ev = evaluate(&app, &values)?;
        let report = check_image(&app, master, &mem)?;
        let checks = check_objects(&app, master, &ev, &report)?;

        let mut notes = Vec::new();
        if report.unexplained_bits() > 0 {
            notes.push(format!("{} Bit im Speicher lassen sich nicht aus dem Katalog erklaeren.", report.unexplained_bits()));
        }
        notes.extend(report.inconsistencies.iter().cloned());
        let wrong = checks.active_wrong.len() + checks.inactive_wrong.len() + checks.linked_but_inactive.len();
        if wrong > 0 {
            notes.push(format!(
                "Bei {wrong} Kommunikationsobjekten passt die Auswertung nicht zum Geraet. Wahrscheinlich steht ein \
                 Parameter, der nur im Projekt gespeichert ist, anders als angenommen."
            ));
        }

        // Verknuepfungen: Objekt -> Gruppenadressen
        let mut links: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        let group_addresses = report.address_table.as_ref().map(|t| t.group_addresses.clone()).unwrap_or_default();
        if let Some(assoc) = &report.association_table {
            for (addr_idx, obj) in &assoc.entries {
                if let Some(ga) = group_addresses.get((*addr_idx as usize).wrapping_sub(1)) {
                    links.entry(*obj as u32).or_default().push(group_address_text(*ga));
                }
            }
        }
        let objects = build_objects(&app, &values, &ev, &self.language)
            .into_iter()
            .map(|o| ObjectRow { group_addresses: links.remove(&o.number).unwrap_or_default(), object: o, suggestions: Vec::new(), device_addresses: None })
            .collect();
        Ok(DeviceView {
            device_id: None,
            name: None,
            description: None,
            read_from_device: false,
            modified: false,
            application: info,
            address,
            parameters: build_view(&app, &values, &self.language)?,
            objects,
            group_address_count: group_addresses.len(),
            dormant_links: 0,
            removed_links: Vec::new(),
            notes,
            unsupported: None,
        })
    }

    pub(crate) fn unsupported(&self, info: AppInfo, address: Option<String>) -> DeviceView {
        DeviceView {
            device_id: None,
            name: None,
            description: None,
            read_from_device: false,
            modified: false,
            application: info,
            address,
            parameters: Vec::new(),
            objects: Vec::new(),
            group_address_count: 0,
            dormant_links: 0,
            removed_links: Vec::new(),
            notes: Vec::new(),
            unsupported: Some(
                "Diese Applikation ist aus Modulen aufgebaut. Module wertet der Kern noch nicht aus, deshalb gibt es \
                 hier noch keine Parameterseiten."
                    .to_string(),
            ),
        }
    }

    /// Parameterseiten und Objekte eines Katalogprodukts im Auslieferungszustand.
    pub fn product(&mut self, application_id: &str) -> Result<DeviceView, String> {
        let app = self.app(application_id)?;
        let info = self.app_info(&app);
        if !app.module_defs.is_empty() {
            return Ok(self.unsupported(info, None));
        }
        let values = Values::defaults(&app)?;
        let ev = evaluate(&app, &values)?;
        let objects = build_objects(&app, &values, &ev, &self.language)
            .into_iter()
            .map(|o| ObjectRow { object: o, group_addresses: Vec::new(), suggestions: Vec::new(), device_addresses: None })
            .collect();
        Ok(DeviceView {
            device_id: None,
            name: None,
            description: None,
            read_from_device: false,
            modified: false,
            application: info,
            address: None,
            parameters: build_view(&app, &values, &self.language)?,
            objects,
            group_address_count: 0,
            dormant_links: 0,
            removed_links: Vec::new(),
            notes: Vec::new(),
            unsupported: None,
        })
    }

    /// Alle Produkte der Kataloge, nach Hersteller gruppiert.
    pub fn catalog(&mut self) -> Result<Arc<CatalogView>, String> {
        if let Some(c) = &self.catalog {
            return Ok(c.clone());
        }
        let lib = self.library()?;
        let (products, unreadable) = lib.catalog_products(&self.language);
        let mut by_manufacturer: BTreeMap<String, Vec<CatalogProduct>> = BTreeMap::new();
        for p in products {
            // Nur Produkte, deren Applikation auch wirklich in den Archiven liegt.
            if p.applications.iter().any(|a| lib.has_app(a)) {
                by_manufacturer.entry(p.manufacturer.clone()).or_default().push(p);
            }
        }
        let name_of = |id: &str| {
            self.master
                .as_ref()
                .and_then(|m| m.manufacturers.iter().find(|x| x.id == id))
                .map(|m| m.name.clone())
                .unwrap_or_else(|| id.to_string())
        };
        let mut manufacturers: Vec<CatalogManufacturer> = by_manufacturer
            .into_iter()
            .map(|(id, mut products)| {
                products.sort_by(|a, b| (&a.sections, &a.name, &a.order_number).cmp(&(&b.sections, &b.name, &b.order_number)));
                products.dedup_by(|a, b| a.sections == b.sections && a.name == b.name && a.order_number == b.order_number && a.applications == b.applications);
                CatalogManufacturer { name: name_of(&id), id, products }
            })
            .collect();
        manufacturers.sort_by_key(|m| m.name.to_lowercase());
        let view = Arc::new(CatalogView { manufacturers, unreadable });
        self.catalog = Some(view.clone());
        Ok(view)
    }
}

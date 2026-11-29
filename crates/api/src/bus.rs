//! Geraete ueber den Bus lesen.
//!
//! Was gelesen wird, bestimmen die Stammdaten und der Katalog, nicht das Geraet oder sein
//! Hersteller: Die Maskenversion (aus dem Geraet) nennt ueber `knx_master.xml`, wo Hersteller,
//! Applikation und Seriennummer stehen; die Applikation (aus dem Katalog) nennt die
//! Speicherbereiche. Das Ergebnis ist ein Geraeteabbild im Abbildordner.
//!
//! Hier wird nur gelesen. Die Busanbindung (`twistedgreen-bus`) hat keine schreibenden Dienste.

use std::time::Instant;

use twistedgreen_bus::transport::Connection;
use twistedgreen_bus::tunnel::Tunnel;
use twistedgreen_kern::build::persistent_segments;
use twistedgreen_kern::image::{DeviceMemory, check_image};
use twistedgreen_kern::master::Resource;
use serde::Serialize;

use crate::{DeviceView, Session};

/// Ergebnis eines Lesevorgangs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BusRead {
    /// Dateiname des neuen Abbilds im Abbildordner.
    pub file: String,
    pub address: String,
    /// Maskenversion des Geraets, z. B. `MV-0705`.
    pub mask: String,
    pub application: String,
    pub application_name: String,
    pub bytes: usize,
    pub seconds: f64,
    /// Wiederholungen wegen ausgebliebener Antworten.
    pub repeats: u32,
    pub notes: Vec<String>,
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// Liest eine in den Stammdaten benannte Stelle des Geraets.
fn read_resource(c: &mut Connection, r: &Resource) -> Result<Vec<u8>, String> {
    let loc = r.location.as_ref().ok_or_else(|| format!("{}: Die Stammdaten nennen keine Lage.", r.name))?;
    match loc.address_space.as_str() {
        "SystemProperty" => {
            let object = loc.interface_object_ref.ok_or_else(|| format!("{}: Objekt fehlt in den Stammdaten.", r.name))?;
            let property = loc.property_id.ok_or_else(|| format!("{}: Property fehlt in den Stammdaten.", r.name))?;
            c.property(
                u8::try_from(object).map_err(|_| format!("{}: Objekt {object}", r.name))?,
                u8::try_from(property).map_err(|_| format!("{}: Property {property}", r.name))?,
                1,
                1,
            )
        }
        "StandardMemory" => {
            let start = loc.start_address.ok_or_else(|| format!("{}: Adresse fehlt in den Stammdaten.", r.name))?;
            c.memory(start, r.length as usize, |_| {})
        }
        other => Err(format!("{}: Lage {other} wird noch nicht unterstützt.", r.name)),
    }
}

impl Session {
    fn gateway(&self) -> Result<String, String> {
        self.sources
            .gateway
            .clone()
            .filter(|g| !g.trim().is_empty())
            .ok_or_else(|| "Es ist keine KNX-Schnittstelle eingestellt (Datenquellen: IP-Adresse des Routers oder Interfaces).".to_string())
    }

    /// Liest ein Geraet vom Bus und legt sein Abbild im Abbildordner ab. `progress` bekommt die
    /// Zahl der gelesenen und der insgesamt zu lesenden Speicherbytes.
    pub fn bus_read(&mut self, address: &str, progress: &mut dyn FnMut(usize, usize)) -> Result<BusRead, String> {
        let device = twistedgreen_bus::parse_address(address)?;
        let address = twistedgreen_bus::address_text(device);
        let dir = self.sources.dumps.clone().ok_or("Es ist kein Ordner für Geräteabbilder gewählt (Datenquellen).")?;
        let gateway = self.gateway()?;
        let started = Instant::now();
        let mut notes = Vec::new();

        let mut tunnel = Tunnel::connect(&gateway)?;
        let mut c = Connection::open(&mut tunnel, device)?;
        c.gap = self.bus_gap;

        // 1. Wer ist das? Die Maske sagt, wo alles Weitere steht.
        let descriptor = c.device_descriptor()?;
        let mask_id = format!("MV-{descriptor:04X}");
        let master = self.master.as_ref().ok_or("Die Stammdaten (knx_master.xml) fehlen.")?;
        let mask = master.mask(&mask_id).ok_or_else(|| format!("Das Gerät meldet die Maske {mask_id}; die Stammdaten kennen sie nicht."))?;
        let config = mask.configs.first().ok_or_else(|| format!("Maske {mask_id}: keine Konfiguration in den Stammdaten."))?;
        let mut identity = |name: &str, c: &mut Connection| -> Option<Vec<u8>> {
            let r = config.resource(name)?;
            match read_resource(c, r) {
                Ok(v) => Some(v),
                Err(e) => {
                    notes.push(format!("{name} nicht gelesen: {e}"));
                    None
                }
            }
        };
        let manufacturer = identity("DeviceManufacturerId", &mut c);
        let serial = identity("DeviceSerialNumber", &mut c);
        let hardware = identity("HardwareType", &mut c);
        let program = identity("ApplicationId", &mut c)
            .filter(|p| p.len() == 5)
            .ok_or_else(|| format!("Das Gerät {address} (Maske {mask_id}) nennt seine Applikation nicht; ohne sie ist unbekannt, was zu lesen ist."))?;

        // 2. Die Applikation im Katalog: Hersteller, Nummer und Version aus dem Geraet.
        let prefix = format!("M-{:02X}{:02X}_A-{:02X}{:02X}-{:02X}", program[0], program[1], program[2], program[3], program[4]);
        let mut candidates: Vec<String> = self
            .library()?
            .app_ids()
            .filter(|id| *id == prefix || id.strip_prefix(prefix.as_str()).is_some_and(|rest| rest.starts_with('-')))
            .map(str::to_string)
            .collect();
        candidates.sort();
        // Bei mehreren Fassungen derselben Version zaehlt die, die das Projekt fuer dieses Geraet nennt.
        let in_project = self.project.as_ref().and_then(|open| {
            open.project.devices().into_iter().find(|p| p.address().as_deref() == Some(address.as_str())).and_then(|p| p.device.application.clone())
        });
        let app_id = match in_project.filter(|a| candidates.contains(a)) {
            Some(a) => a,
            None => {
                if candidates.len() > 1 {
                    notes.push(format!("Der Katalog enthält {} Fassungen von {prefix}; benutzt wird {}.", candidates.len(), candidates[0]));
                }
                candidates.first().cloned().ok_or_else(|| {
                    format!("Im Gerät {address} läuft die Applikation {prefix}. Sie fehlt in den Katalogen; füge den Katalog des Herstellers hinzu.")
                })?
            }
        };
        let app = self.app(&app_id)?;
        if app.mask_version != mask_id {
            notes.push(format!("Die Applikation ist für die Maske {} gedacht, das Gerät meldet {mask_id}.", app.mask_version));
        }

        // 3. Die dauerhaften Speicherbereiche.
        let segments = persistent_segments(&app)?;
        let total: usize = segments.iter().map(|s| s.1 as usize).sum();
        let mut memory = DeviceMemory::default();
        let mut done = 0;
        for (start, size) in &segments {
            let data = c.memory(*start, *size as usize, |n| progress(done + n, total))?;
            done += data.len();
            memory.segments.insert(*start, data);
        }
        // Was die Ladeprozedur spaeter am Geraet prueft (z. B. den Hardware-Typ), gleich mitlesen.
        let mut compared = serde_json::Map::new();
        for (object, property) in twistedgreen_kern::download::compared_properties(&app) {
            if let Ok(value) = c.property(object, property, 1, 1) {
                compared.insert(format!("{object}/{property}"), serde_json::Value::String(hex(&value)));
            }
        }
        let repeats = c.repeats;
        c.close();
        drop(tunnel);

        // 4. Als Abbild ablegen, im selben Format wie die vorhandenen.
        let now = chrono::Local::now();
        let mut json = serde_json::json!({
            "pa": address,
            "time": now.format("%Y-%m-%dT%H:%M:%S%.6f").to_string(),
            "mask": format!("{descriptor:04X}"),
            "programm_version": hex(&program),
            "app": app_id,
            "segments": memory.segments.iter().map(|(a, d)| (format!("{a:04X}"), serde_json::Value::String(hex(d)))).collect::<serde_json::Map<_, _>>(),
        });
        if !compared.is_empty() {
            json["properties"] = serde_json::Value::Object(compared);
        }
        for (key, value) in [("hersteller", &manufacturer), ("seriennummer", &serial), ("hardware_typ", &hardware)] {
            if let Some(v) = value {
                json[key] = serde_json::Value::String(hex(v));
            }
        }
        // Die Tabellen zusaetzlich einzeln, wie in den bisherigen Abbildern.
        let master = self.master.as_ref().ok_or("Die Stammdaten (knx_master.xml) fehlen.")?;
        match check_image(&app, master, &memory) {
            Ok(report) => {
                let slice = |t: &Option<twistedgreen_kern::model::TableRef>, len: usize| -> Option<String> {
                    let t = t.as_ref()?;
                    let twistedgreen_kern::model::SegmentKind::Absolute { address, .. } = app.segments[t.segment? as usize].kind else { return None };
                    memory.segments.get(&address)?.get(t.offset as usize..t.offset as usize + len).map(hex)
                };
                if let Some(t) = report.address_table.as_ref().and_then(|t| slice(&app.address_table, t.len)) {
                    json["address_table"] = serde_json::Value::String(t);
                }
                if let Some(t) = report.association_table.as_ref().and_then(|t| slice(&app.association_table, t.len)) {
                    json["association_table"] = serde_json::Value::String(t);
                }
                if report.unexplained_bits() > 0 {
                    notes.push(format!("{} Bit im Speicher lassen sich nicht aus dem Katalog erklären.", report.unexplained_bits()));
                }
                notes.extend(report.inconsistencies);
            }
            Err(e) => notes.push(format!("Der gelesene Speicher lässt sich nicht deuten: {e}")),
        }
        let file = format!("{address}_{}.json", now.format("%Y%m%d_%H%M%S"));
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = dir.join(&file);
        let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;

        Ok(BusRead {
            file,
            address,
            mask: mask_id,
            application_name: self.app_name(&app),
            application: app_id,
            bytes: total,
            seconds: started.elapsed().as_secs_f64(),
            repeats,
            notes,
        })
    }

    /// Liest ein Geraet des Projekts vom Bus und macht das neue Abbild zu seinem eingelesenen
    /// Stand. Das Projekt selbst (Parameter, Verknuepfungen) bleibt, wie es ist: Der Abgleich
    /// zeigt danach, worin es vom Geraet abweicht.
    pub fn project_bus_read(&mut self, id: &str) -> Result<(BusRead, DeviceView), String> {
        let (address, application) = {
            let open = self.project.as_ref().ok_or("Es ist kein Projekt geöffnet.")?;
            let placed = open.project.device(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?;
            (placed.address().ok_or("Das Gerät hat noch keine physikalische Adresse.")?, placed.device.application.clone())
        };
        let read = self.bus_read(&address, &mut |_, _| {})?;
        if let Some(expected) = application.filter(|a| *a != read.application) {
            return Err(format!(
                "Im Gerät {address} läuft {} ({}), im Projekt steht {expected}. Das Abbild {} ist abgelegt; \
                 übernimm den Stand des Geräts ins Projekt, wenn das Gerät recht hat.",
                read.application_name, read.application, read.file
            ));
        }
        let open = self.project.as_mut().unwrap();
        open.dirty = true;
        let device = open.project.device_mut(id).unwrap();
        device.application = Some(read.application.clone());
        device.source = Some(read.file.clone());
        device.read_from_device = true;
        let view = self.changed(id)?;
        Ok((read, view))
    }
}

impl Session {
    /// Nachgebildete Geraete aus den Abbildern im Abbildordner (je Adresse das juengste), fuer
    /// die nachgebildete Schnittstelle (`twistedgreen_bus::sim`). Wo Hersteller, Applikation und
    /// Seriennummer zu finden sind, sagen wie beim echten Lesen die Stammdaten zur Maske.
    pub fn sim_devices(&mut self) -> Result<Vec<twistedgreen_bus::sim::SimDevice>, String> {
        let dir = self.sources.dumps.clone().ok_or("Es ist kein Ordner für Geräteabbilder gewählt.")?;
        let mut latest = std::collections::BTreeMap::new();
        for d in self.devices()? {
            latest.insert(d.address.clone(), d.file);
        }
        let master = self.master.as_ref().ok_or("Die Stammdaten (knx_master.xml) fehlen.")?;
        let mut out = Vec::new();
        for (address, file) in latest {
            let path = dir.join(&file);
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            let descriptor = u16::from_str_radix(json["mask"].as_str().unwrap_or(""), 16).map_err(|_| format!("{file}: Maske fehlt"))?;
            let mut device = twistedgreen_bus::sim::SimDevice {
                address: twistedgreen_bus::parse_address(&address)?,
                descriptor,
                memory: crate::project::memory_of(&json)?.segments,
                ..Default::default()
            };
            // Die Kennungen stehen im Abbild unter festen Namen. Wo sie im Geraet liegen, sagen die
            // Stammdaten zur Maske; fehlt dort eine Angabe, gilt die Stelle, von der die Abbilder
            // urspruenglich gelesen wurden (Objekt, Property).
            let config = master.mask(&format!("MV-{descriptor:04X}")).and_then(|m| m.configs.first());
            for (resource, key, fallback) in [
                ("DeviceManufacturerId", "hersteller", (0u8, 12u8)),
                ("DeviceSerialNumber", "seriennummer", (0, 11)),
                ("HardwareType", "hardware_typ", (0, 78)),
                ("ApplicationId", "programm_version", (3, 13)),
            ] {
                let Some(value) = json[key].as_str().and_then(|h| crate::hex(h).ok()) else { continue };
                let place = config
                    .and_then(|c| c.resource(resource))
                    .and_then(|r| r.location.as_ref())
                    .and_then(|l| Some((u8::try_from(l.interface_object_ref?).ok()?, u8::try_from(l.property_id?).ok()?)))
                    .unwrap_or(fallback);
                device.properties.insert(place, value);
            }
            // Properties, die beim Einlesen eigens festgehalten wurden ("Objekt/Property").
            for (key, value) in json["properties"].as_object().into_iter().flatten() {
                let place = key.split_once('/').and_then(|(o, p)| Some((o.parse::<u8>().ok()?, p.parse::<u8>().ok()?)));
                if let (Some(place), Some(value)) = (place, value.as_str().and_then(|h| crate::hex(h).ok())) {
                    device.properties.insert(place, value);
                }
            }
            out.push(device);
        }
        Ok(out)
    }
}

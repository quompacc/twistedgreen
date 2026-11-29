//! Geraete programmieren.
//!
//! Ablauf, immer in dieser Reihenfolge:
//! 1. **Bestaetigung** fuer genau dieses Geraet (seine Adresse), sonst geschieht nichts.
//! 2. **Vorab-Check:** Das Geraet wird frisch gelesen. Es muss dieselbe Applikation tragen wie im
//!    Projekt, und seine Ladezustandsmaschinen muessen "geladen" melden.
//! 3. **Plan** aus Ladeprozedur und Speicherabbild (`twistedgreen_kern::download`). Was nicht unterstuetzt
//!    ist, scheitert hier, also vor dem ersten Schreibzugriff.
//! 4. **Ausfuehren** Schritt fuer Schritt; jeder Schritt steht im Protokoll.
//! 5. **Nachkontrolle:** Neustart abwarten, Geraet wieder lesen und mit dem Projekt vergleichen.
//!
//! Programmieren muss fuer die Sitzung freigegeben sein (`Session::programming`).

use std::io::Write;
use std::time::{Duration, Instant};

use twistedgreen_bus::transport::Connection;
use twistedgreen_bus::tunnel::Tunnel;
use twistedgreen_bus::write::{WritePermit, Writer};
use twistedgreen_kern::build::compare;
use twistedgreen_kern::download::{LOADED, Mode, Op, PID_LOAD_STATE_CONTROL, Plan, plan};
use serde::Serialize;

use crate::{DeviceView, Session};

/// Der Plan einer Programmierung zum Ansehen (Probelauf).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgramPlan {
    pub address: String,
    /// Abbild, auf dem der Plan beruht (der zuletzt eingelesene Stand).
    pub source: Option<String>,
    /// Nur Aenderungen (`false`) oder alle Speicherbereiche vollstaendig (`true`).
    pub full: bool,
    pub steps: Vec<String>,
    /// Bytes, die in den Speicher geschrieben wuerden.
    pub bytes: usize,
    /// Bereiche, in denen das Projekt vom eingelesenen Stand abweicht.
    pub changes: usize,
}

/// Ergebnis einer Programmierung.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgramResult {
    pub address: String,
    /// Geschriebene Speicherbytes.
    pub bytes: usize,
    pub seconds: f64,
    /// Die Nachkontrolle hat ergeben: Geraet und Projekt stimmen ueberein, alles ist geladen.
    pub verified: bool,
    /// Dateiname des Protokolls im Abbildordner.
    pub log: Option<String>,
    pub notes: Vec<String>,
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// Ein Schritt in Worten.
fn describe(op: &Op) -> String {
    match op {
        Op::Connect => "Verbindung zum Gerät aufbauen".into(),
        Op::Authorize { .. } => "Zugriff anmelden (Standardschlüssel)".into(),
        Op::CompareProperty { object, property, expected, .. } => {
            format!("Prüfen, ob es das erwartete Gerät ist (Objekt {object}, Property {property} = {})", hex(expected))
        }
        Op::LoadControl { lsm, data, text, .. } => format!("Ladesteuerung {lsm}: {text} [{}]", hex(data)),
        Op::WriteMemory { address, data } => {
            format!("Speicher schreiben 0x{address:04X} bis 0x{:04X} ({} Byte)", *address as usize + data.len() - 1, data.len())
        }
        Op::Restart => "Gerät neu starten".into(),
        Op::Disconnect => "Verbindung beenden".into(),
    }
}

/// Ladezustandsmaschinen, die ein Plan anspricht.
fn load_machines(plan: &Plan) -> Vec<u8> {
    let mut out: Vec<u8> = plan.ops.iter().filter_map(|op| if let Op::LoadControl { lsm, .. } = op { Some(*lsm) } else { None }).collect();
    out.sort_unstable();
    out.dedup();
    out
}

impl Session {
    /// Plant die Programmierung eines Geraets auf Grundlage seines zuletzt eingelesenen Stands,
    /// ohne den Bus zu beruehren.
    pub fn project_program_plan(&mut self, id: &str, full: bool) -> Result<ProgramPlan, String> {
        let prepared = self.image_for(id)?;
        let base = prepared.base.as_ref().map(|b| &b.1);
        let changes = match base {
            Some(mem) => compare(&prepared.built, mem)?.len(),
            None => 0,
        };
        let master = self.master.as_ref().ok_or("Die Stammdaten (knx_master.xml) fehlen.")?;
        let p = plan(&prepared.app, master, &prepared.built, base, if full { Mode::Full } else { Mode::Changes })?;
        Ok(ProgramPlan {
            address: prepared.address,
            source: prepared.base.map(|b| b.0),
            full,
            steps: p.ops.iter().map(describe).collect(),
            bytes: p.bytes,
            changes,
        })
    }

    /// Programmiert ein Geraet. `confirm` muss seine physikalische Adresse sein.
    pub fn project_program(&mut self, id: &str, confirm: &str, full: bool) -> Result<(ProgramResult, DeviceView), String> {
        if !self.programming {
            return Err("Programmieren ist in dieser Sitzung nicht freigegeben.".into());
        }
        let started = Instant::now();
        let first = self.image_for(id)?;
        // Ohne Bestaetigung fuer genau dieses Geraet geht kein Telegramm hinaus.
        let permit = WritePermit::new(first.individual, confirm)?;
        let address = first.address.clone();
        let gateway = self.sources.gateway.clone().filter(|g| !g.trim().is_empty()).ok_or("Es ist keine KNX-Schnittstelle eingestellt.")?;
        drop(first);

        // Vorab-Check, Teil 1: Das Geraet frisch lesen. Das prueft auch, dass die Applikation passt.
        self.project_bus_read(id).map_err(|e| format!("Vorab-Check: {e}"))?;
        let prepared = self.image_for(id)?;
        let (source, device) = prepared.base.as_ref().ok_or("Vorab-Check: Der gelesene Stand lässt sich nicht verwenden.")?;
        let differing = compare(&prepared.built, device)?;
        let mut notes = prepared.notes.clone();
        if differing.is_empty() && !full {
            notes.push("Gerät und Projekt stimmen schon überein; es wurde nichts geschrieben.".into());
            let view = self.changed(id)?;
            return Ok((ProgramResult { address, bytes: 0, seconds: started.elapsed().as_secs_f64(), verified: true, log: None, notes }, view));
        }
        let master = self.master.as_ref().ok_or("Die Stammdaten (knx_master.xml) fehlen.")?;
        let p = plan(&prepared.app, master, &prepared.built, Some(device), if full { Mode::Full } else { Mode::Changes })?;
        let machines = load_machines(&p);

        // Protokoll im Abbildordner.
        let dir = self.sources.dumps.clone().ok_or("Es ist kein Ordner für Geräteabbilder gewählt.")?;
        let log_name = format!("{address}_programmierung_{}.log", chrono::Local::now().format("%Y%m%d_%H%M%S"));
        let mut log = std::fs::File::create(dir.join(&log_name)).map_err(|e| format!("Protokoll {log_name}: {e}"))?;
        let mut note = |text: &str| {
            let _ = writeln!(log, "{}  {text}", chrono::Local::now().format("%H:%M:%S%.3f"));
        };
        note(&format!(
            "Programmieren von {address} ({}), Grundlage {source}, {} Schritte, {} Byte, {}",
            prepared.app.id,
            p.ops.len(),
            p.bytes,
            if full { "vollständig" } else { "nur Änderungen" }
        ));

        let outcome = execute(&gateway, prepared.individual, &permit, &p, &machines, full, self.bus_gap, &mut note);
        if let Err((e, touched)) = &outcome {
            note(&format!("ABBRUCH: {e}"));
            return Err(if *touched {
                format!(
                    "{e} Das Gerät {address} ist jetzt möglicherweise nicht betriebsbereit. Programmiere es erneut, am besten vollständig. Protokoll: {log_name}"
                )
            } else {
                format!("{e} Es wurde nichts geschrieben; das Gerät {address} ist unverändert. Protokoll: {log_name}")
            });
        }

        // Nachkontrolle: auf den Neustart warten, Ladezustaende pruefen, alles zuruecklesen.
        let states = wait_and_check(&gateway, prepared.individual, &machines, &mut note);
        if let Err(e) = &states {
            notes.push(format!("Nachkontrolle: {e}"));
        }
        let reread = self.project_bus_read(id);
        let mut verified = states.is_ok();
        match reread {
            Ok(_) => match self.project_compare(id) {
                Ok(c) if c.changes.is_empty() => note("Nachkontrolle: Gerät und Projekt stimmen überein."),
                Ok(c) => {
                    verified = false;
                    note(&format!("Nachkontrolle: {} Bereiche weichen ab.", c.changes.len()));
                    notes.push(format!("Nachkontrolle: {} Bereiche des Geräts weichen noch vom Projekt ab (siehe Abgleich).", c.changes.len()));
                }
                Err(e) => {
                    verified = false;
                    notes.push(format!("Nachkontrolle: {e}"));
                }
            },
            Err(e) => {
                verified = false;
                note(&format!("Nachkontrolle: Zurücklesen gescheitert: {e}"));
                notes.push(format!("Nachkontrolle: Das Gerät ließ sich nicht zurücklesen: {e}"));
            }
        }
        note(if verified { "ERGEBNIS: erfolgreich" } else { "ERGEBNIS: nicht bestätigt" });
        if verified {
            // Die Reste sind zurueckgesetzt; der Auftrag gilt nur fuer dieses eine Laden.
            if let Some(d) = self.project.as_mut().and_then(|o| o.project.device_mut(id)) {
                if d.reset_leftovers {
                    d.reset_leftovers = false;
                    self.project.as_mut().unwrap().dirty = true;
                }
            }
        }
        let view = self.changed(id)?;
        Ok((ProgramResult { address, bytes: p.bytes, seconds: started.elapsed().as_secs_f64(), verified, log: Some(log_name), notes }, view))
    }
}

/// Fuehrt einen Plan aus. Vorab-Check, Teil 2: Vor dem ersten Schreibzugriff muessen (wenn nur
/// Aenderungen geschrieben werden) alle beteiligten Ladezustandsmaschinen "geladen" melden; sonst
/// ist der Inhalt des Geraets nicht verlaesslich.
///
/// Im Fehlerfall dazu die Angabe, ob das Geraet schon veraendert wurde (Ladesteuerung oder
/// Speicher geschrieben). Davor ist ein Abbruch folgenlos.
#[allow(clippy::too_many_arguments)]
fn execute(
    gateway: &str,
    device: u16,
    permit: &WritePermit,
    plan: &Plan,
    machines: &[u8],
    full: bool,
    gap: Duration,
    note: &mut dyn FnMut(&str),
) -> Result<(), (String, bool)> {
    let untouched = |e: String| (e, false);
    let mut tunnel = Tunnel::connect(gateway).map_err(untouched)?;
    let mut connection = Connection::open(&mut tunnel, device).map_err(untouched)?;
    connection.gap = gap;
    if !full {
        for lsm in machines {
            let state = connection.property(*lsm, PID_LOAD_STATE_CONTROL, 1, 1).map_err(untouched)?;
            if state.first() != Some(&LOADED) {
                return Err(untouched(format!(
                    "Vorab-Check: Die Ladezustandsmaschine {lsm} meldet nicht „geladen“ (Zustand {:?}). Nur Änderungen zu schreiben wäre unsicher.",
                    state.first()
                )));
            }
        }
        note("Vorab-Check: alle Ladezustandsmaschinen geladen");
    }
    let mut writer = Some(Writer::new(&mut connection, permit).map_err(untouched)?);
    let mut touched = false;
    for (i, op) in plan.ops.iter().enumerate() {
        let was_touched = touched;
        let step = |e: String| (format!("Schritt {} von {} ({}): {e}", i + 1, plan.ops.len(), describe(op)), was_touched);
        note(&describe(op));
        // Aufbau und Abbau der Verbindung brauchen hier nichts: Sie steht schon, und nach dem
        // Neustart ist sie ohnehin beendet.
        if matches!(op, Op::Connect | Op::Disconnect) {
            continue;
        }
        let w = writer.as_mut().ok_or_else(|| step("Die Verbindung ist schon beendet.".into()))?;
        match op {
            Op::Connect | Op::Disconnect => {}
            Op::Authorize { key } => {
                let level = w.authorize(*key).map_err(step)?;
                note(&format!("   -> Zugriffsstufe {level}"));
            }
            Op::CompareProperty { object, property, expected, mask, invert } => {
                let got = w.connection().property(*object, *property, 1, 1).map_err(step)?;
                // Verglichen wird, soweit das Geraet Daten liefert; mit Maske nur deren gesetzte Bits.
                let n = got.len().min(expected.len());
                let same = n > 0 && (0..n).all(|k| {
                    let m = mask.as_ref().and_then(|m| m.get(k)).copied().unwrap_or(0xFF);
                    got[k] & m == expected[k] & m
                });
                note(&format!("   -> gelesen {}", hex(&got)));
                if same == *invert {
                    return Err(step(format!("Das ist nicht das erwartete Gerät (gelesen {}).", hex(&got))));
                }
            }
            Op::LoadControl { lsm, data, expect, .. } => {
                // Ab hier gilt das Geraet als veraendert, auch wenn der Schritt selbst scheitert.
                touched = true;
                let failed = |e: String| (format!("Schritt {} von {} ({}): {e}", i + 1, plan.ops.len(), describe(op)), true);
                let answer = w.property_write(*lsm, PID_LOAD_STATE_CONTROL, data).map_err(failed)?;
                let state = answer.first().copied();
                let shown = state.map_or("keiner".to_string(), |s| s.to_string());
                note(&format!("   -> Zustand {shown}"));
                if !state.is_some_and(|s| expect.contains(&s)) {
                    return Err(failed(format!("Das Gerät meldet den Zustand {shown}, erwartet war {expect:?}.")));
                }
            }
            Op::WriteMemory { address, data } => {
                touched = true;
                w.memory_write(*address, data, |_| {}).map_err(|e| (format!("Schritt {} von {} ({}): {e}", i + 1, plan.ops.len(), describe(op)), true))?
            }
            Op::Restart => {
                // Zu diesem Zeitpunkt ist alles geladen. Meldet die Schnittstelle den Neustart als
                // nicht zugestellt, entscheidet die Nachkontrolle, nicht dieser Schritt.
                if let Err(e) = writer.take().unwrap().restart() {
                    note(&format!("   -> Neustart nicht bestätigt: {e}"));
                }
            }
        }
    }
    drop(writer);
    connection.close();
    Ok(())
}

/// Wartet, bis das Geraet nach dem Neustart wieder antwortet, und prueft seine Ladezustaende.
fn wait_and_check(gateway: &str, device: u16, machines: &[u8], note: &mut dyn FnMut(&str)) -> Result<(), String> {
    std::thread::sleep(Duration::from_millis(500));
    let mut tunnel = Tunnel::connect(gateway)?;
    let mut last = String::new();
    for attempt in 0..20 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
        let mut connection = match Connection::open(&mut tunnel, device) {
            Ok(c) => c,
            Err(e) => {
                last = e;
                continue;
            }
        };
        match connection.device_descriptor() {
            Ok(_) => {
                note(&format!("Nachkontrolle: Gerät antwortet wieder (Versuch {})", attempt + 1));
                for lsm in machines {
                    let state = connection.property(*lsm, PID_LOAD_STATE_CONTROL, 1, 1)?;
                    note(&format!("Nachkontrolle: Ladezustandsmaschine {lsm} im Zustand {}", state.first().map_or("keiner".to_string(), |s| s.to_string())));
                    if state.first() != Some(&LOADED) {
                        return Err(format!("Die Ladezustandsmaschine {lsm} meldet nach dem Laden nicht „geladen“ (Zustand {:?}).", state.first()));
                    }
                }
                return Ok(());
            }
            Err(e) => last = e,
        }
    }
    Err(format!("Das Gerät antwortet nach dem Neustart nicht wieder: {last}"))
}

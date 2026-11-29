//! Programmieren planen: aus Ladeprozedur und Speicherabbild die Folge der Schritte, die ein
//! Geraet laden.
//!
//! Das ist reine Rechnung ohne Bus. Der Plan laesst sich ansehen (Probelauf), pruefen und erst
//! dann ausfuehren. Was hier nicht ausdruecklich unterstuetzt ist, ergibt einen Fehler beim
//! Planen, also bevor irgendetwas geschrieben wird.
//!
//! Belegt ist der Ablauf an einem echten Geraet (Maske 0701, Verwaltungsmodell BimM112): Die
//! Ladesteuerung laeuft ueber die Property 5 (`PID_LOAD_STATE_CONTROL`) des Objekts mit dem Index
//! der Ladezustandsmaschine, mit Datensaetzen von 10 Byte.

use serde::Serialize;

use crate::build::Built;
use crate::image::DeviceMemory;
use crate::load::{Step, Target};
use crate::master::Master;
use crate::model::{AppProgram, LdItem};

/// Zustaende einer Ladezustandsmaschine.
pub const UNLOADED: u8 = 0;
pub const LOADED: u8 = 1;
pub const LOADING: u8 = 2;
pub const LOAD_COMPLETING: u8 = 5;

/// Property der Ladesteuerung in den Objekten der Ladezustandsmaschinen.
pub const PID_LOAD_STATE_CONTROL: u8 = 5;

/// Ein Schritt der Programmierung.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Op {
    Connect,
    /// Zugriff anmelden (Standardschluessel).
    Authorize { key: u32 },
    /// Property lesen und vergleichen; passt sie nicht, ist das Geraet nicht das erwartete.
    CompareProperty { object: u8, property: u8, expected: Vec<u8>, mask: Option<Vec<u8>>, invert: bool },
    /// Ereignis an eine Ladezustandsmaschine. `expect`: Zustaende, die danach in Ordnung sind.
    LoadControl { lsm: u8, data: Vec<u8>, expect: Vec<u8>, text: String },
    WriteMemory { address: u32, data: Vec<u8> },
    Restart,
    Disconnect,
}

/// Was in die Speicherbereiche geschrieben wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Nur die Bytes, die vom bekannten Inhalt des Geraets abweichen.
    Changes,
    /// Jeder dauerhafte Bereich vollstaendig.
    Full,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub ops: Vec<Op>,
    /// Bytes, die in den Speicher geschrieben werden.
    pub bytes: usize,
}

fn lsm_index(target: &Target, what: &str) -> Result<u8, String> {
    match target {
        Target { lsm_idx: Some(i), obj_idx: None, obj_type: None, occurrence: None, base_occurrence_arg: None } => {
            u8::try_from(*i).map_err(|_| format!("{what}: Ladezustandsmaschine {i} gibt es nicht."))
        }
        _ => Err(format!("{what}: Ladezustandsmaschinen, die über Objekttyp und Vorkommen benannt sind, werden noch nicht unterstützt.")),
    }
}

fn event(code: u8) -> Vec<u8> {
    let mut data = vec![0u8; 10];
    data[0] = code;
    data
}

/// Abweichende Bereiche zweier gleich langer Bytefolgen. Liegen zwei Abweichungen nah beisammen,
/// werden sie zu einem Bereich: Das spart Telegramme, und gleiche Bytes neu zu schreiben schadet nicht.
fn differing_ranges(new: &[u8], old: &[u8]) -> Vec<(usize, usize)> {
    const JOIN: usize = 6;
    let mut out: Vec<(usize, usize)> = Vec::new();
    for i in (0..new.len()).filter(|i| new[*i] != old[*i]) {
        match out.last_mut() {
            Some((_, end)) if i - *end <= JOIN => *end = i + 1,
            _ => out.push((i, i + 1)),
        }
    }
    out
}

/// Plant die Programmierung eines Geraets.
///
/// `built`: das Abbild laut Projekt. `device`: der zuletzt gelesene Inhalt des Geraets (noetig
/// fuer `Mode::Changes`).
pub fn plan(app: &AppProgram, master: &Master, built: &Built, device: Option<&DeviceMemory>, mode: Mode) -> Result<Plan, String> {
    let procedure = match app.load_procedures.as_slice() {
        [p] if p.merge_id.is_none() && p.module.is_none() => p,
        [] => return Err("Die Applikation hat keine eigene Ladeprozedur (z. B. Geräte, die nur ein Hersteller-Plug-in laden kann).".into()),
        _ => return Err("Ladeprozeduren, die mit der des Masters zusammengeführt werden, werden noch nicht unterstützt.".into()),
    };
    // Die Ladesteuerung ist nur in dem Format eingebaut, das an einem echten Geraet belegt ist.
    let mask = master.mask(&app.mask_version).ok_or_else(|| format!("Maske {} steht nicht in den Stammdaten.", app.mask_version))?;
    let config = mask.configs.first().ok_or_else(|| format!("Maske {} hat keine Konfiguration.", mask.id))?;
    let format = config.resource("ApplicationLoadControl").and_then(|r| r.flavour.as_deref());
    if format != Some("LoadControl_M112") {
        return Err(format!(
            "Die Ladesteuerung der Maske {} ({}) ist noch nicht an einem Gerät nachgeprüft.",
            mask.id,
            format.unwrap_or("ohne Angabe")
        ));
    }
    if mode == Mode::Changes && device.is_none() {
        return Err("Um nur die Änderungen zu schreiben, muss der Stand des Geräts bekannt sein. Lies es zuerst ein.".into());
    }
    let manufacturer = u16::from_str_radix(app.manufacturer.trim_start_matches("M-"), 16)
        .map_err(|_| format!("Herstellerkennung {:?} nicht deutbar.", app.manufacturer))?;

    let mut steps: Vec<&Step> = Vec::new();
    collect(&procedure.items, &mut steps)?;

    let mut plan = Plan { ops: Vec::new(), bytes: 0 };
    let mut written: Vec<u32> = Vec::new();
    for step in steps {
        match step {
            Step::Connect => {
                plan.ops.push(Op::Connect);
                if config.features.iter().any(|(name, _)| name == "AuthorizeLevels") {
                    plan.ops.push(Op::Authorize { key: 0xFFFF_FFFF });
                }
            }
            Step::Disconnect => plan.ops.push(Op::Disconnect),
            Step::Restart => plan.ops.push(Op::Restart),
            Step::CompareProp { target, prop_id, start_element: None, count: None, inline_data, mask, invert } => {
                let object = match target {
                    Target { lsm_idx: None, obj_idx: Some(i), obj_type: None, occurrence: None, base_occurrence_arg: None } => *i,
                    _ => return Err("Vergleich einer Property: Diese Art, das Objekt zu benennen, wird noch nicht unterstützt.".into()),
                };
                plan.ops.push(Op::CompareProperty {
                    object: u8::try_from(object).map_err(|_| format!("Objekt {object}"))?,
                    property: u8::try_from(*prop_id).map_err(|_| format!("Property {prop_id}"))?,
                    expected: inline_data.clone(),
                    mask: mask.clone(),
                    invert: *invert,
                });
            }
            Step::Unload { target } => {
                let lsm = lsm_index(target, "Entladen")?;
                plan.ops.push(Op::LoadControl { lsm, data: event(4), expect: vec![UNLOADED], text: "entladen".into() });
            }
            Step::Load { target } => {
                let lsm = lsm_index(target, "Laden")?;
                plan.ops.push(Op::LoadControl { lsm, data: event(1), expect: vec![LOADING], text: "Laden beginnen".into() });
            }
            Step::LoadCompleted { target } => {
                let lsm = lsm_index(target, "Laden abschließen")?;
                plan.ops.push(Op::LoadControl { lsm, data: event(2), expect: vec![LOADED, LOAD_COMPLETING], text: "Laden abschließen".into() });
            }
            Step::AbsSegment { lsm_idx, seg_type, address, size, access, mem_type, seg_flags } => {
                let byte = |v: u32, what: &str| u8::try_from(v).map_err(|_| format!("Speicherbereich 0x{address:04X}: {what} {v} passt nicht in ein Byte."));
                let (addr, len) = (
                    u16::try_from(*address).map_err(|_| format!("Speicherbereich 0x{address:X} liegt außerhalb des Adressraums."))?,
                    u16::try_from(*size).map_err(|_| format!("Speicherbereich 0x{address:04X}: Größe {size}."))?,
                );
                let mut data = vec![3, byte(*seg_type, "Art")?];
                data.extend(addr.to_be_bytes());
                data.extend(len.to_be_bytes());
                data.extend([byte(*access, "Zugriff")?, byte(*mem_type, "Speicherart")?, byte(*seg_flags, "Merkmale")?, 0]);
                plan.ops.push(Op::LoadControl {
                    lsm: byte(*lsm_idx, "Ladezustandsmaschine")?,
                    data,
                    expect: vec![LOADING],
                    text: format!("Speicherbereich 0x{address:04X} ({size} Byte) anmelden"),
                });
                // Inhalt: nur fuer dauerhafte Bereiche; fluechtige (Arbeitsspeicher) werden nie beschrieben.
                let Some(content) = built.memory.segments.get(address) else { continue };
                if content.len() != *size as usize {
                    return Err(format!("Speicherbereich 0x{address:04X}: Die Ladeprozedur nennt {size} Byte, das Abbild hat {}.", content.len()));
                }
                written.push(*address);
                let ranges = match mode {
                    Mode::Full => vec![(0, content.len())],
                    Mode::Changes => {
                        let old = device
                            .and_then(|d| d.segments.get(address))
                            .filter(|old| old.len() == content.len())
                            .ok_or_else(|| format!("Speicherbereich 0x{address:04X}: Der Inhalt des Geräts ist nicht bekannt."))?;
                        differing_ranges(content, old)
                    }
                };
                for (from, to) in ranges {
                    plan.bytes += to - from;
                    plan.ops.push(Op::WriteMemory { address: address + from as u32, data: content[from..to].to_vec() });
                }
            }
            Step::TaskSegment { lsm_idx, address } => {
                let addr = u16::try_from(*address).map_err(|_| format!("Einsprungadresse 0x{address:X} liegt außerhalb des Adressraums."))?;
                let mut data = vec![3, 2];
                data.extend(addr.to_be_bytes());
                data.push(u8::try_from(app.pei_type).map_err(|_| format!("PEI-Typ {}", app.pei_type))?);
                data.extend(manufacturer.to_be_bytes());
                data.extend(u16::try_from(app.app_number).map_err(|_| format!("Applikationsnummer {}", app.app_number))?.to_be_bytes());
                data.push(u8::try_from(app.app_version).map_err(|_| format!("Applikationsversion {}", app.app_version))?);
                plan.ops.push(Op::LoadControl {
                    lsm: u8::try_from(*lsm_idx).map_err(|_| format!("Ladezustandsmaschine {lsm_idx}"))?,
                    data,
                    expect: vec![LOADING],
                    text: format!("Programm anmelden (Einsprung 0x{address:04X})"),
                });
            }
            Step::ProgressText { .. } => {}
            other => {
                let name = format!("{other:?}");
                let name = name.split([' ', '{', '(']).next().unwrap_or("?");
                return Err(format!("Der Ladeschritt {name} wird noch nicht unterstützt."));
            }
        }
    }
    // Jeder dauerhafte Bereich des Abbilds muss in der Ladeprozedur vorgekommen sein.
    if let Some(missing) = built.memory.segments.keys().find(|a| !written.contains(a)) {
        return Err(format!("Der Speicherbereich 0x{missing:04X} kommt in der Ladeprozedur nicht vor."));
    }
    Ok(plan)
}

/// Properties, die die Ladeprozedur einer Applikation vor dem Laden vergleicht (Objekt, Property):
/// daran erkennt sie, ob das Geraet das erwartete ist. Wer ein Geraet einliest, liest sie mit.
pub fn compared_properties(app: &AppProgram) -> Vec<(u8, u8)> {
    let mut steps = Vec::new();
    let mut out = Vec::new();
    for p in &app.load_procedures {
        if collect(&p.items, &mut steps).is_err() {
            continue;
        }
    }
    for step in steps {
        if let Step::CompareProp { target: Target { obj_idx: Some(object), .. }, prop_id, .. } = step {
            if let (Ok(o), Ok(p)) = (u8::try_from(*object), u8::try_from(*prop_id)) {
                if !out.contains(&(o, p)) {
                    out.push((o, p));
                }
            }
        }
    }
    out
}

/// Die geltenden Schritte einer Ladeprozedur in Reihenfolge.
fn collect<'a>(items: &'a [LdItem], out: &mut Vec<&'a Step>) -> Result<(), String> {
    for item in items {
        match item {
            LdItem::Step(s) => {
                // Schritte nur fuer andere Download-Arten (z. B. nur Parameter) gehoeren nicht zum vollen Ablauf.
                let applies = s.applies_to.as_deref().is_none_or(|a| a.split(',').any(|x| matches!(x.trim(), "full" | "auto")));
                if applies {
                    out.push(&s.step);
                }
            }
            LdItem::Choose { .. } => return Err("Ladeprozeduren mit Fallunterscheidungen werden noch nicht unterstützt.".into()),
        }
    }
    Ok(())
}

/// Wendet die Speicherschritte eines Plans auf einen Speicherinhalt an (zum Pruefen ohne Geraet).
pub fn apply(plan: &Plan, memory: &mut DeviceMemory) -> Result<(), String> {
    for op in &plan.ops {
        let Op::WriteMemory { address, data } = op else { continue };
        let (start, segment) = memory
            .segments
            .iter_mut()
            .find(|(start, d)| **start <= *address && (*address - **start) as usize + data.len() <= d.len())
            .ok_or_else(|| format!("0x{address:04X}: außerhalb der bekannten Speicherbereiche"))?;
        let at = (*address - *start) as usize;
        segment[at..at + data.len()].copy_from_slice(data);
    }
    Ok(())
}

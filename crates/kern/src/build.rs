//! Speicherabbild erzeugen: aus Parameterwerten und Verknuepfungen die Bytes, die im Geraet
//! stehen sollen.
//!
//! Das ist die Umkehrung von `image.rs` und `eval::decode_parameter`. Massstab sind die
//! eingelesenen Geraete: Aus ihrem Projektstand muss wieder ihr Speicher entstehen.

use std::collections::BTreeMap;

use crate::codec::{memory_bits, type_bits, write_bits};
use crate::eval::{Evaluation, Value, Values};
use crate::image::{DeviceMemory, flavour};
use crate::load::Step;
use crate::master::Master;
use crate::model::{AppProgram, Flags, Idx, LdItem, SegmentKind, TableRef, TypeKind};
use crate::tables::{
    OBJECT_COMMUNICATION_BIT, decode_object_table, encode_address_table, encode_association_table, encode_object_table,
    group_address_text, object_config, object_type_code,
};

/// Kodiert eine Zahl als KNX-Gleitkommawert mit 16 Bit (DPT 9): Vorzeichen, 4 Bit Exponent,
/// 11 Bit Mantisse in Hundertsteln. Gewaehlt wird der kleinste Exponent, in den der Wert passt.
fn knx_float16(value: f64) -> Result<u64, String> {
    let mut mantissa = (value * 100.0).round() as i64;
    let mut exponent = 0u64;
    while !(-2048..=2047).contains(&mantissa) {
        // Runden statt abschneiden, damit der Fehler hoechstens eine halbe Stufe betraegt.
        mantissa = (mantissa as f64 / 2.0).round() as i64;
        exponent += 1;
        if exponent > 15 {
            return Err(format!("{value} passt nicht in einen 16-Bit-Gleitkommawert"));
        }
    }
    Ok((if mantissa < 0 { 0x8000 } else { 0 }) | (exponent << 11) | (mantissa & 0x7FF) as u64)
}

/// Schreibt den Wert eines Parameters an seine Stelle. `start` und `width` in Bit.
pub fn write_value(buf: &mut [u8], start: u64, width: u32, kind: &TypeKind, value: &Value) -> Result<(), String> {
    let outside = || "liegt außerhalb des Segments".to_string();
    let bytes = |buf: &mut [u8], data: &[u8]| -> Result<(), String> {
        if start % 8 != 0 || width % 8 != 0 {
            return Err("liegt nicht auf einer Bytegrenze".into());
        }
        let at = (start / 8) as usize;
        buf.get_mut(at..at + data.len()).ok_or_else(outside)?.copy_from_slice(data);
        Ok(())
    };
    match (kind, value) {
        (TypeKind::None | TypeKind::Picture { .. }, _) => Ok(()),
        (TypeKind::Number { signed, .. }, Value::Int(i)) => {
            let fits = if *signed {
                width >= 64 || (-(1i64 << (width - 1))..(1i64 << (width - 1))).contains(i)
            } else {
                *i >= 0 && (width >= 63 || *i < (1i64 << width))
            };
            if !fits {
                return Err(format!("{i} passt nicht in {width} Bit"));
            }
            let raw = if width >= 64 { *i as u64 } else { (*i as u64) & ((1u64 << width) - 1) };
            write_bits(buf, start, width, raw).then_some(()).ok_or_else(outside)
        }
        (TypeKind::Restriction { .. } | TypeKind::Time { .. }, Value::Int(i)) => {
            if *i < 0 || (width < 63 && *i >= (1i64 << width)) {
                return Err(format!("{i} passt nicht in {width} Bit"));
            }
            write_bits(buf, start, width, *i as u64).then_some(()).ok_or_else(outside)
        }
        (TypeKind::Float { .. }, Value::Float(f)) => {
            let raw = match width {
                16 => knx_float16(*f)?,
                32 => (*f as f32).to_bits() as u64,
                _ => f.to_bits(),
            };
            write_bits(buf, start, width, raw).then_some(()).ok_or_else(outside)
        }
        (TypeKind::Float { .. }, Value::Int(i)) => write_value(buf, start, width, kind, &Value::Float(*i as f64)),
        (TypeKind::Text { .. }, Value::Text(t)) => {
            // ISO-8859-1, mit Nullbytes aufgefuellt.
            let mut data = vec![0u8; (width / 8) as usize];
            if t.chars().count() > data.len() {
                return Err(format!("Text {t:?} ist länger als {} Zeichen", data.len()));
            }
            for (slot, c) in data.iter_mut().zip(t.chars()) {
                *slot = u8::try_from(c as u32).map_err(|_| format!("Text {t:?} enthält Zeichen außerhalb von Latin-1"))?;
            }
            bytes(buf, &data)
        }
        (TypeKind::IpAddress { .. } | TypeKind::Color { .. } | TypeKind::Date { .. } | TypeKind::RawData { .. }, Value::Bytes(b)) => {
            if b.len() != (width / 8) as usize {
                return Err(format!("{} Byte statt {}", b.len(), width / 8));
            }
            bytes(buf, b)
        }
        (TypeKind::IpAddress { .. } | TypeKind::Color { .. } | TypeKind::Date { .. } | TypeKind::RawData { .. }, Value::Text(_)) => {
            Err("Werte dieser Art (Farbe, IP-Adresse, Datum, Rohdaten) lassen sich noch nicht in Speicherinhalt umsetzen".into())
        }
        (_, v) => Err(format!("Wert {v:?} passt nicht zum Typ")),
    }
}

/// Die drei Tabellen eines Geraets als Bytefolgen.
#[derive(Debug, Clone, PartialEq)]
pub struct Tables {
    pub address: Vec<u8>,
    pub association: Vec<u8>,
    pub objects: Vec<u8>,
}

/// Geltende Flags einer Objekt-Ansicht: ihre eigenen, sonst die des Objekts.
pub fn effective_flags(app: &AppProgram, com_ref: Idx) -> Flags {
    let cr = &app.com_refs[com_ref as usize];
    let co = &app.com_objects[cr.com_object as usize];
    Flags {
        communication: cr.flags.communication.or(co.flags.communication),
        read: cr.flags.read.or(co.flags.read),
        write: cr.flags.write.or(co.flags.write),
        transmit: cr.flags.transmit.or(co.flags.transmit),
        update: cr.flags.update.or(co.flags.update),
        read_on_init: cr.flags.read_on_init.or(co.flags.read_on_init),
    }
}

/// Prueft, ob die Verknuepfungen in die Tabellen des Geraets passen. Die Grenzen nennt die
/// Applikation (`MaxEntries`).
pub fn check_limits(app: &AppProgram, links: &BTreeMap<u32, Vec<u16>>) -> Result<(), String> {
    let mut groups: Vec<u16> = links.values().flatten().copied().collect();
    let associations = groups.len();
    groups.sort_unstable();
    groups.dedup();
    let limit = |t: &Option<TableRef>, n: usize, what: &str| match t.as_ref().and_then(|t| t.max_entries) {
        Some(max) if n > max as usize => Err(format!("Das Gerät fasst höchstens {max} {what}, verlangt sind {n}.")),
        _ => Ok(()),
    };
    limit(&app.address_table, groups.len(), "Gruppenadressen")?;
    limit(&app.association_table, associations, "Verknüpfungen")
}

/// Erzeugt Adress-, Zuordnungs- und Objekttabelle.
///
/// `links`: je Objektnummer die Gruppenadressen, die erste ist die sendende.
///
/// Regeln (an den eingelesenen Geraeten bytegenau nachgeprueft):
/// - Adresstabelle: Gruppenadressen aufsteigend, jede einmal.
/// - Zuordnungen: zuerst je Objekt die sendende Adresse (nach Objektnummer), danach die nur
///   hoerenden (nach Objektnummer, dann nach Stelle in der Adresstabelle).
/// - Objekttabelle: Ausgangspunkt ist die Tabelle des Katalogs (Anzahl, Zeiger). Ein aktives
///   Objekt bekommt Flags, Prioritaet und Groesse seiner geltenden Ansicht, das Kommunikationsbit
///   nur, wenn es verknuepft ist. Ein inaktives behaelt den Eintrag des Katalogs ohne
///   Kommunikationsbit.
pub fn build_tables(
    app: &AppProgram,
    master: &Master,
    ev: &Evaluation,
    individual_address: u16,
    links: &BTreeMap<u32, Vec<u16>>,
) -> Result<Tables, String> {
    check_limits(app, links)?;
    let active = ev.object_refs(app);
    let mut groups: Vec<u16> = links.values().flatten().copied().collect();
    groups.sort_unstable();
    groups.dedup();
    let index = |ga: u16| groups.binary_search(&ga).unwrap() as u16 + 1;

    let mut sending = Vec::new();
    let mut listening = Vec::new();
    for (object, list) in links {
        if list.is_empty() {
            continue;
        }
        if !active.contains_key(object) {
            return Err(format!("Objekt {object} ist verknüpft, aber bei diesen Einstellungen nicht aktiv."));
        }
        let object = u16::try_from(*object).map_err(|_| format!("Objektnummer {object} ist zu groß"))?;
        sending.push((index(list[0]), object));
        let mut rest: Vec<u16> = Vec::new();
        for ga in &list[1..] {
            if *ga == list[0] || rest.contains(&index(*ga)) {
                return Err(format!("Objekt {object}: Gruppenadresse {} ist doppelt verknüpft.", group_address_text(*ga)));
            }
            rest.push(index(*ga));
        }
        rest.sort_unstable();
        listening.extend(rest.into_iter().map(|a| (a, object)));
    }
    sending.extend(listening);

    let address = encode_address_table(flavour(master, app, "GroupAddressTable")?, individual_address, &groups)?;
    let association = encode_association_table(flavour(master, app, "GroupAssociationTable")?, &sending)?;

    let format = flavour(master, app, "GroupObjectTable")?;
    let table_ref = app.com_object_table.as_ref().ok_or("Die Applikation nennt keine Objekttabelle.")?;
    let segment = &app.segments[table_ref.segment.ok_or("Die Objekttabelle hat keine Lage im Speicher.")? as usize];
    let mut table = decode_object_table(format, segment.data.get(table_ref.offset as usize..).unwrap_or(&[]))
        .map_err(|e| format!("Objekttabelle des Katalogs: {e}"))?;
    if let Some(number) = active.keys().find(|n| **n as usize >= table.entries.len()) {
        return Err(format!("Objekt {number} ist aktiv, die Objekttabelle hat aber nur {} Einträge.", table.entries.len()));
    }
    for (i, entry) in table.entries.iter_mut().enumerate() {
        let number = i as u32;
        match active.get(&number) {
            Some(r) => {
                let cr = &app.com_refs[*r as usize];
                let co = &app.com_objects[cr.com_object as usize];
                let priority = cr.priority.as_deref().or(co.priority.as_deref()).unwrap_or("Low");
                entry.config = object_config(format, priority, &effective_flags(app, *r))?;
                if links.get(&number).is_none_or(|l| l.is_empty()) {
                    entry.config &= !OBJECT_COMMUNICATION_BIT;
                }
                entry.type_code = object_type_code(cr.object_size.unwrap_or(co.object_size))?;
            }
            None => entry.config &= !OBJECT_COMMUNICATION_BIT,
        }
    }
    let objects = encode_object_table(format, &table)?;
    Ok(Tables { address, association, objects })
}

/// Erzeugtes Speicherabbild: die dauerhaften Segmente der Applikation.
#[derive(Debug, Clone)]
pub struct Built {
    pub memory: DeviceMemory,
    /// Je Segment eine Bitmaske: 1 = dieses Bit bestimmt das Projekt (wirksamer Parameter oder
    /// Tabelle). 0 = Bit ohne Wirkung bei den aktuellen Einstellungen (Parameter, den gerade
    /// nichts zeigt oder abfragt; Bytes hinter dem Ende einer Tabelle) oder unveraenderlicher
    /// Inhalt aus dem Katalog.
    pub determined: BTreeMap<u32, Vec<u8>>,
    /// Wo die Tabellen liegen: (Segment, Anfang in Byte, Laenge in Byte, Bezeichnung).
    pub tables: Vec<(u32, usize, usize, &'static str)>,
    /// Wo die wirksamen Parameter liegen: (Segment, Anfang in Bit, Breite in Bit, Ansicht).
    pub parameters: Vec<(u32, u64, u32, Idx)>,
}

/// Ein zusammenhaengender Bereich, in dem das erzeugte Abbild vom Geraet abweicht.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// Anfangsadresse des Segments und Lage darin.
    pub segment: u32,
    pub offset: usize,
    /// Inhalt im Geraet und im erzeugten Abbild, gleich lang.
    pub old: Vec<u8>,
    pub new: Vec<u8>,
    /// Was in diesem Bereich liegt: Tabellen ...
    pub tables: Vec<&'static str>,
    /// ... und Parameter-Ansichten.
    pub refs: Vec<Idx>,
}

/// Vergleicht ein erzeugtes Abbild mit dem Speicher eines Geraets: Was muesste geschrieben werden?
/// Liefert die abweichenden Bereiche in aufsteigender Reihenfolge, je mit dem, was dort liegt.
/// Setzt alle Bits, die bei den aktuellen Einstellungen weder ein wirksamer Parameter noch eine
/// Tabelle bestimmt, auf die Segmentdaten des Katalogs, also auf den Auslieferungszustand.
/// Betroffen sind Reste frueherer Einstellungen (Werte von Parametern, die nichts mehr zeigt
/// oder abfragt) und Bytes hinter dem Ende von Tabellen. Fuer die Auswertung des Katalogs sind
/// sie ohne Wirkung; manche Geraete lesen sie trotzdem (z. B. Symbole einer abgeschalteten Taste).
/// Gibt die Zahl der geaenderten Bits zurueck.
pub fn reset_leftovers(app: &AppProgram, built: &mut Built) -> usize {
    let mut changed = 0;
    for s in &app.segments {
        let SegmentKind::Absolute { address, .. } = s.kind else { continue };
        let (Some(data), Some(mask)) = (built.memory.segments.get_mut(&address), built.determined.get(&address)) else { continue };
        let mut factory = s.data.clone();
        factory.resize(data.len(), 0);
        for ((byte, fixed), new) in data.iter_mut().zip(mask).zip(&factory) {
            let merged = (*byte & fixed) | (new & !fixed);
            changed += (merged ^ *byte).count_ones() as usize;
            *byte = merged;
        }
    }
    changed
}

pub fn compare(built: &Built, device: &DeviceMemory) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for (address, data) in &built.memory.segments {
        let dev = device.segments.get(address).ok_or_else(|| format!("Segment {address:04X} wurde aus dem Gerät nicht gelesen."))?;
        if dev.len() != data.len() {
            return Err(format!("Segment {address:04X}: {} Byte gelesen, {} erwartet.", dev.len(), data.len()));
        }
        let mut i = 0;
        while i < data.len() {
            if data[i] == dev[i] {
                i += 1;
                continue;
            }
            let start = i;
            while i < data.len() && data[i] != dev[i] {
                i += 1;
            }
            let (from, to) = (start as u64 * 8, i as u64 * 8);
            out.push(Change {
                segment: *address,
                offset: start,
                old: dev[start..i].to_vec(),
                new: data[start..i].to_vec(),
                tables: built.tables.iter().filter(|t| t.0 == *address && t.1 < i && t.1 + t.2 > start).map(|t| t.3).collect(),
                refs: built
                    .parameters
                    .iter()
                    .filter(|p| p.0 == *address && p.1 < to && p.1 + p.2 as u64 > from)
                    .map(|p| p.3)
                    .collect(),
            });
        }
    }
    Ok(out)
}

/// Alle Ladeschritte einer Applikation, auch die in Fallunterscheidungen.
fn each_step<'a>(items: &'a [LdItem], f: &mut impl FnMut(&'a Step)) {
    for item in items {
        match item {
            LdItem::Step(s) => f(&s.step),
            LdItem::Choose { whens, .. } => whens.iter().for_each(|w| each_step(&w.items, f)),
        }
    }
}

/// Anfangsadressen der fluechtigen Speicherbereiche (Arbeitsspeicher) laut Ladeprozedur. Ihr
/// Inhalt ist Laufzeitzustand und gehoert weder ins Abbild noch in einen Vergleich.
fn volatile_segments(app: &AppProgram) -> std::collections::BTreeSet<u32> {
    let mut out = std::collections::BTreeSet::new();
    for lp in &app.load_procedures {
        each_step(&lp.items, &mut |s| {
            if let Step::AbsSegment { address, mem_type: 2, .. } = s {
                out.insert(*address);
            }
        });
    }
    out
}

/// Die dauerhaften Speicherbereiche einer Applikation: (Anfangsadresse, Groesse in Byte). Das ist,
/// was aus einem Geraet gelesen werden muss, um seinen Stand zu kennen.
pub fn persistent_segments(app: &AppProgram) -> Result<Vec<(u32, u32)>, String> {
    let volatile = volatile_segments(app);
    let mut out = Vec::new();
    for s in &app.segments {
        let SegmentKind::Absolute { address, .. } = s.kind else {
            return Err(format!("{}: Segmente relativ zu einem Ladeobjekt werden noch nicht unterstützt", app.id));
        };
        if !volatile.contains(&address) {
            out.push((address, s.size));
        }
    }
    Ok(out)
}

/// Welche Ansicht den Wert eines Parameters bestimmt: die erste sichtbare, sonst die erste,
/// deren Wert eine geltende Fallunterscheidung abfragt. `None`: Der Parameter wirkt gerade nicht.
pub fn effective_refs(app: &AppProgram, values: &Values, ev: &Evaluation) -> Result<Vec<Option<Idx>>, String> {
    let mut out: Vec<Option<Idx>> = vec![None; app.params.len()];
    let mut visible = vec![false; app.params.len()];
    for (i, r) in app.refs.iter().enumerate() {
        let p = r.param as usize;
        if ev.visible[i] {
            match out[p] {
                Some(other) if visible[p] => {
                    if values.get(other) != values.get(i as Idx) {
                        return Err(format!(
                            "Die sichtbaren Ansichten {} und {} desselben Parameters haben verschiedene Werte.",
                            app.refs[other as usize].id, r.id
                        ));
                    }
                }
                _ => {
                    out[p] = Some(i as Idx);
                    visible[p] = true;
                }
            }
        } else if ev.tested[i] && out[p].is_none() {
            out[p] = Some(i as Idx);
        }
    }
    Ok(out)
}

/// Erzeugt das Speicherabbild eines Geraets.
///
/// Ausgangspunkt ist `base` (der zuletzt gelesene Speicher des Geraets), sonst der
/// Auslieferungszustand des Katalogs. Hinein kommen die Werte aller wirksamen Parameter und die
/// Tabellen. Parameter, die gerade nichts zeigt oder abfragt, behalten den Inhalt des
/// Ausgangspunkts.
pub fn build_image(
    app: &AppProgram,
    master: &Master,
    values: &Values,
    ev: &Evaluation,
    individual_address: u16,
    links: &BTreeMap<u32, Vec<u16>>,
    base: Option<&DeviceMemory>,
) -> Result<Built, String> {
    if !app.module_defs.is_empty() {
        return Err(format!("{}: Applikationen mit Modulen werden noch nicht unterstützt", app.id));
    }
    let volatile = volatile_segments(app);
    let mut built = Built { memory: DeviceMemory::default(), determined: BTreeMap::new(), tables: Vec::new(), parameters: Vec::new() };
    let mut address_of: BTreeMap<Idx, u32> = BTreeMap::new();
    for (i, s) in app.segments.iter().enumerate() {
        let SegmentKind::Absolute { address, .. } = s.kind else {
            return Err(format!("{}: Segmente relativ zu einem Ladeobjekt werden noch nicht unterstützt", app.id));
        };
        if volatile.contains(&address) {
            continue;
        }
        let mut data = match base.and_then(|b| b.segments.get(&address)) {
            Some(d) => d.clone(),
            None => s.data.clone(),
        };
        data.resize(s.size as usize, 0);
        built.determined.insert(address, vec![0; data.len()]);
        built.memory.segments.insert(address, data);
        address_of.insert(i as Idx, address);
    }

    let effective = effective_refs(app, values, ev)?;
    for (p, r) in app.params.iter().zip(&effective) {
        let Some(r) = r else { continue };
        let Some((seg, start, width)) = memory_bits(app, p)? else { continue };
        let Some(address) = address_of.get(&seg) else { continue };
        let kind = &app.types[p.type_idx as usize].kind;
        debug_assert_eq!(type_bits(kind).ok(), Some(width));
        write_value(built.memory.segments.get_mut(address).unwrap(), start, width, kind, values.get(*r))
            .map_err(|e| format!("{}: {e}", app.refs[*r as usize].id))?;
        built.parameters.push((*address, start, width, *r));
        let mask = built.determined.get_mut(address).unwrap();
        for pos in start..start + width as u64 {
            if let Some(b) = mask.get_mut((pos / 8) as usize) {
                *b |= 1 << (7 - pos % 8);
            }
        }
    }

    let tables = build_tables(app, master, ev, individual_address, links)?;
    for (table, data, what) in [
        (&app.address_table, &tables.address, "Adresstabelle"),
        (&app.association_table, &tables.association, "Zuordnungstabelle"),
        (&app.com_object_table, &tables.objects, "Objekttabelle"),
    ] {
        let t = table.as_ref().ok_or_else(|| format!("Die Applikation nennt keine {what}."))?;
        let seg = t.segment.ok_or_else(|| format!("Die {what} hat keine Lage im Speicher."))?;
        let address = address_of.get(&seg).ok_or_else(|| format!("Die {what} liegt nicht in einem dauerhaften Segment."))?;
        let at = t.offset as usize;
        built.memory.segments.get_mut(address).unwrap().get_mut(at..at + data.len())
            .ok_or_else(|| format!("{what}: {} Byte passen nicht in ihr Segment.", data.len()))?
            .copy_from_slice(data);
        built.determined.get_mut(address).unwrap()[at..at + data.len()].fill(0xFF);
        built.tables.push((*address, at, data.len(), what));
    }
    Ok(built)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::read_bits;

    fn number(signed: bool) -> TypeKind {
        TypeKind::Number { size_in_bit: 12, signed, min: -2048, max: 4095, increment: None, ui_hint: None }
    }

    #[test]
    fn zahlen_mit_und_ohne_vorzeichen() {
        let mut buf = [0u8; 4];
        write_value(&mut buf, 4, 12, &number(false), &Value::Int(0xABC)).unwrap();
        assert_eq!(buf, [0x0A, 0xBC, 0, 0]);
        write_value(&mut buf, 16, 12, &number(true), &Value::Int(-2)).unwrap();
        assert_eq!(read_bits(&buf, 16, 12), Some(0xFFE));
        // Nachbarbits bleiben unberuehrt, zu grosse Werte werden abgelehnt.
        assert_eq!(buf[3] & 0x0F, 0);
        assert!(write_value(&mut buf, 4, 12, &number(false), &Value::Int(4096)).is_err());
        assert!(write_value(&mut buf, 4, 12, &number(false), &Value::Int(-1)).is_err());
        assert!(write_value(&mut buf, 4, 12, &number(true), &Value::Int(2048)).is_err());
    }

    #[test]
    fn text_wird_mit_nullen_aufgefuellt() {
        let kind = TypeKind::Text { size_in_bit: 48, pattern: None };
        let mut buf = [0xEEu8; 8];
        write_value(&mut buf, 8, 48, &kind, &Value::Text("Büro".into())).unwrap();
        assert_eq!(buf, [0xEE, b'B', 0xFC, b'r', b'o', 0, 0, 0xEE]);
        assert!(write_value(&mut buf, 8, 48, &kind, &Value::Text("zu langer Text".into())).is_err());
        assert!(write_value(&mut buf, 8, 48, &kind, &Value::Text("€".into())).is_err());
    }

    #[test]
    fn gleitkomma_16_bit() {
        // Bekannte Kodierungen aus der DPT-9-Beschreibung.
        assert_eq!(knx_float16(0.0).unwrap(), 0x0000);
        assert_eq!(knx_float16(21.5).unwrap(), 0x0C33);
        assert_eq!(knx_float16(-30.0).unwrap(), 0x8A24);
        assert_eq!(knx_float16(0.01).unwrap(), 0x0001);
        assert!(knx_float16(1e9).is_err());
    }
}

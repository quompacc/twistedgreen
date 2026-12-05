//! Speicherabbild eines Geraets gegen Katalog und Stammdaten pruefen.
//!
//! Ziel ist der Nachweis, dass der Kern den Speicher eines echten Geraets restlos versteht:
//! Jedes Bit gehoert entweder zu einem Parameter, zu einer Tabelle, oder es steht noch auf dem
//! Auslieferungswert aus dem Katalog. Alles andere ist "unerklaert".

use std::collections::BTreeMap;

use crate::codec::memory_bits;
use crate::eval::Evaluation;
use crate::load::Step;
use crate::master::Master;
use crate::model::{AppProgram, LdItem, SegmentKind, TableRef};
use crate::tables::{
    AddressTable, AssociationTable, OBJECT_COMMUNICATION_BIT, ObjectTable, decode_address_table,
    decode_association_table, decode_object_table, object_config, object_type_code,
};

/// Speicherinhalt eines Geraets: Anfangsadresse -> Bytes.
#[derive(Debug, Default, Clone)]
pub struct DeviceMemory {
    pub segments: BTreeMap<u32, Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Role {
    /// Fluechtiger Arbeitsspeicher: Inhalt ist Laufzeitzustand und wird nicht bewertet.
    Ram,
    /// Dauerhafter Speicher mit Parametern und/oder Tabellen.
    Persistent,
}

#[derive(Debug, Clone)]
pub struct SegmentReport {
    pub address: u32,
    pub size: usize,
    pub role: Role,
    /// Bits, die zu Parametern gehoeren.
    pub parameter_bits: usize,
    /// Bytes, die zu Tabellen gehoeren.
    pub table_bytes: usize,
    /// Bits ausserhalb von Parametern und Tabellen, die vom Auslieferungswert abweichen.
    pub unexplained_bits: usize,
    /// Davon hinter dem Ende einer Tabelle im selben Segment: Reste frueherer, laengerer
    /// Tabellen. Sie sind harmlos, weil die Tabelle ihre Laenge selbst angibt.
    pub stale_table_bits: usize,
    pub first_unexplained: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ImageReport {
    pub segments: Vec<SegmentReport>,
    pub address_table: Option<AddressTable>,
    pub association_table: Option<AssociationTable>,
    pub object_table: Option<ObjectTable>,
    /// Unstimmigkeiten zwischen den Tabellen.
    pub inconsistencies: Vec<String>,
}

impl ImageReport {
    pub fn unexplained_bits(&self) -> usize {
        self.segments.iter().map(|s| s.unexplained_bits - s.stale_table_bits).sum()
    }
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

pub(crate) fn flavour<'a>(master: &'a Master, app: &AppProgram, resource: &str) -> Result<&'a str, String> {
    let mask = master
        .mask(&app.mask_version)
        .ok_or_else(|| format!("Maske {} steht nicht in den Stammdaten", app.mask_version))?;
    let cfg = mask.configs.first().ok_or_else(|| format!("Maske {} hat keine Konfiguration", mask.id))?;
    cfg.resource(resource)
        .and_then(|r| r.flavour.as_deref())
        .ok_or_else(|| format!("Maske {}: Ressource {resource} hat kein Format", mask.id))
}

/// Speicher ab der Lage einer Tabelle. Ein Abbild, dessen Segment vor der Tabelle endet (z. B. ein
/// abgeschnittenes oder von Hand erstelltes), ist ein Fehler und kein Absturz.
fn table_slice<'a>(data: &'a [u8], offset: usize, table: &str) -> Result<&'a [u8], String> {
    data.get(offset..)
        .ok_or_else(|| format!("{table} liegt bei Versatz {offset}, das Segment im Abbild ist aber nur {} Byte lang.", data.len()))
}

pub fn check_image(app: &AppProgram, master: &Master, mem: &DeviceMemory) -> Result<ImageReport, String> {
    if !app.module_defs.is_empty() {
        return Err(format!("{}: Applikationen mit Modulen werden noch nicht ausgewertet", app.id));
    }
    // Welche Adressbereiche sind laut Ladeprozedur fluechtig?
    let mut mem_type: BTreeMap<u32, u32> = BTreeMap::new();
    for lp in &app.load_procedures {
        each_step(&lp.items, &mut |s| {
            if let Step::AbsSegment { address, mem_type: t, .. } = s {
                mem_type.insert(*address, *t);
            }
        });
    }

    struct Seg<'a> {
        address: u32,
        data: &'a [u8],
        default: &'a [u8],
        /// 1 = Bit gehoert zu einem Parameter
        param: Vec<u8>,
        /// Bytebereiche von Tabellen (Anfang, Ende)
        tables: Vec<(usize, usize)>,
    }
    let mut segs: BTreeMap<u32, Seg> = BTreeMap::new();
    for (i, s) in app.segments.iter().enumerate() {
        if let SegmentKind::Absolute { address, .. } = s.kind {
            if let Some(data) = mem.segments.get(&address) {
                segs.insert(i as u32, Seg { address, data, default: &s.data, param: vec![0; data.len()], tables: vec![] });
            }
        }
    }

    for p in app.params.iter() {
        let Some((seg, start, width)) = memory_bits(app, p)? else { continue };
        let Some(s) = segs.get_mut(&seg) else { continue };
        for pos in start..start + width as u64 {
            if let Some(b) = s.param.get_mut((pos / 8) as usize) {
                *b |= 1 << (7 - pos % 8);
            }
        }
    }

    let mut report = ImageReport {
        segments: vec![],
        address_table: None,
        association_table: None,
        object_table: None,
        inconsistencies: vec![],
    };

    // Tabellen: Die Lage nennt die Applikation, das Format die Maske.
    let table = |t: &Option<TableRef>, segs: &mut BTreeMap<u32, Seg>| -> Option<(u32, usize)> {
        let t = t.as_ref()?;
        let seg = t.segment?;
        segs.contains_key(&seg).then_some((seg, t.offset as usize))
    };
    if let Some((seg, off)) = table(&app.address_table, &mut segs) {
        let s = segs.get_mut(&seg).unwrap();
        let t = decode_address_table(flavour(master, app, "GroupAddressTable")?, table_slice(s.data, off, "GroupAddressTable")?)?;
        s.tables.push((off, off + t.len));
        report.address_table = Some(t);
    }
    if let Some((seg, off)) = table(&app.association_table, &mut segs) {
        let s = segs.get_mut(&seg).unwrap();
        let t = decode_association_table(flavour(master, app, "GroupAssociationTable")?, table_slice(s.data, off, "GroupAssociationTable")?)?;
        s.tables.push((off, off + t.len));
        report.association_table = Some(t);
    }
    if let Some((seg, off)) = table(&app.com_object_table, &mut segs) {
        let s = segs.get_mut(&seg).unwrap();
        let t = decode_object_table(flavour(master, app, "GroupObjectTable")?, table_slice(s.data, off, "GroupObjectTable")?)?;
        s.tables.push((off, off + t.len));
        report.object_table = Some(t);
    }

    // Tabellen muessen zueinander passen.
    if let (Some(at), Some(assoc)) = (&report.address_table, &report.association_table) {
        for (addr, obj) in &assoc.entries {
            if *addr == 0 || *addr as usize > at.group_addresses.len() {
                report.inconsistencies.push(format!("Zuordnung verweist auf Adressindex {addr}, es gibt {}", at.group_addresses.len()));
            }
            if let Some(ot) = &report.object_table {
                if *obj as usize >= ot.entries.len() {
                    report.inconsistencies.push(format!("Zuordnung verweist auf Objekt {obj}, es gibt {}", ot.entries.len()));
                }
            }
        }
    }

    for s in segs.values() {
        let ram = mem_type.get(&s.address).copied() == Some(2);
        let mut r = SegmentReport {
            address: s.address,
            size: s.data.len(),
            role: if ram { Role::Ram } else { Role::Persistent },
            parameter_bits: s.param.iter().map(|b| b.count_ones() as usize).sum(),
            table_bytes: s.tables.iter().map(|(a, b)| b - a).sum(),
            unexplained_bits: 0,
            stale_table_bits: 0,
            first_unexplained: None,
        };
        if !ram {
            // Reste hinter einer Tabelle gelten nur, wenn im Segment sonst nichts liegt.
            let table_only = r.parameter_bits == 0 && !s.tables.is_empty();
            let table_end = s.tables.iter().map(|(_, b)| *b).max().unwrap_or(0);
            for (i, byte) in s.data.iter().enumerate() {
                if s.tables.iter().any(|(a, b)| i >= *a && i < *b) {
                    continue;
                }
                let default = s.default.get(i).copied().unwrap_or(0);
                let diff = ((byte ^ default) & !s.param[i]).count_ones() as usize;
                if diff > 0 {
                    r.unexplained_bits += diff;
                    if table_only && i >= table_end {
                        r.stale_table_bits += diff;
                    } else if r.first_unexplained.is_none() {
                        r.first_unexplained = Some(i);
                    }
                }
            }
        }
        report.segments.push(r);
    }
    Ok(report)
}

/// Was laut Auswertung in der Objekttabelle stehen muss, verglichen mit dem Geraet.
#[derive(Debug, Clone, Default)]
pub struct ObjectCheck {
    /// Aktive Objekte, deren Eintrag stimmt.
    pub active_ok: usize,
    /// Aktive Objekte mit abweichendem Eintrag: (Nummer, ist, soll) als (Konfiguration, Typ).
    pub active_wrong: Vec<(u32, (u8, u8), (u8, u8))>,
    /// Inaktive Objekte, deren Konfiguration dem Auslieferungswert ohne Kommunikationsbit entspricht.
    pub inactive_ok: usize,
    pub inactive_wrong: Vec<(u32, (u8, u8), (u8, u8))>,
    /// Verknuepfte Objekte, die laut Auswertung gar nicht aktiv sind.
    pub linked_but_inactive: Vec<u32>,
}

impl ObjectCheck {
    pub fn is_ok(&self) -> bool {
        self.active_wrong.is_empty() && self.inactive_wrong.is_empty() && self.linked_but_inactive.is_empty()
    }
}

/// Vergleicht die Objekttabelle eines Geraets mit dem, was die Auswertung erwarten laesst.
///
/// Regel (an den Geraeten nachgeprueft): Ein aktives Objekt bekommt Flags, Prioritaet und Groesse
/// seiner geltenden Ansicht; das Kommunikationsbit nur, wenn es mit einer Gruppenadresse
/// verknuepft ist. Ein inaktives Objekt behaelt die Konfiguration aus dem Auslieferungszustand,
/// ohne Kommunikationsbit.
pub fn check_objects(app: &AppProgram, master: &Master, ev: &Evaluation, report: &ImageReport) -> Result<ObjectCheck, String> {
    let mut out = ObjectCheck::default();
    let Some(table) = &report.object_table else { return Ok(out) };
    let format = flavour(master, app, "GroupObjectTable")?;
    let linked: std::collections::BTreeSet<u32> =
        report.association_table.iter().flat_map(|t| t.entries.iter().map(|(_, o)| *o as u32)).collect();
    // Auslieferungszustand der Tabelle aus dem Katalog.
    let default = app.com_object_table.as_ref().and_then(|t| {
        let seg = &app.segments[t.segment? as usize];
        decode_object_table(format, seg.data.get(t.offset as usize..)?).ok()
    });
    let active = ev.object_refs(app);
    for (i, entry) in table.entries.iter().enumerate() {
        let number = i as u32;
        let got = (entry.config, entry.type_code);
        match active.get(&number) {
            Some(r) => {
                let cr = &app.com_refs[*r as usize];
                let co = &app.com_objects[cr.com_object as usize];
                let flags = crate::model::Flags {
                    communication: cr.flags.communication.or(co.flags.communication),
                    read: cr.flags.read.or(co.flags.read),
                    write: cr.flags.write.or(co.flags.write),
                    transmit: cr.flags.transmit.or(co.flags.transmit),
                    update: cr.flags.update.or(co.flags.update),
                    read_on_init: cr.flags.read_on_init.or(co.flags.read_on_init),
                };
                let priority = cr.priority.as_deref().or(co.priority.as_deref()).unwrap_or("Low");
                let mut cfg = object_config(format, priority, &flags)?;
                if !linked.contains(&number) {
                    cfg &= !OBJECT_COMMUNICATION_BIT;
                }
                let want = (cfg, object_type_code(cr.object_size.unwrap_or(co.object_size))?);
                if got == want { out.active_ok += 1 } else { out.active_wrong.push((number, got, want)) }
            }
            None => {
                if linked.contains(&number) {
                    out.linked_but_inactive.push(number);
                }
                // Der Typ eines inaktiven Objekts ist ohne Bedeutung und wird nicht bewertet.
                let want_cfg = default.as_ref().and_then(|d| d.entries.get(i)).map(|d| d.config & !OBJECT_COMMUNICATION_BIT);
                match want_cfg {
                    Some(w) if w == got.0 => out.inactive_ok += 1,
                    Some(w) => out.inactive_wrong.push((number, got, (w, got.1))),
                    None => out.inactive_ok += 1,
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::table_slice;

    #[test]
    fn tabelle_hinter_dem_segment_ist_ein_fehler() {
        let data = [1u8, 2, 3, 4];
        assert_eq!(table_slice(&data, 1, "GroupAddressTable").unwrap(), &[2, 3, 4]);
        assert!(table_slice(&data, 4, "GroupAddressTable").unwrap().is_empty());
        // Frueher ein Absturz (Index ausserhalb), jetzt eine Meldung.
        let e = table_slice(&data, 9, "GroupAddressTable").unwrap_err();
        assert!(e.contains("GroupAddressTable") && e.contains("4 Byte"), "{e}");
    }
}

//! Tabellen im Geraet: Gruppenadressen, Zuordnungen und Kommunikationsobjekte.
//!
//! Das Format legt nicht der Hersteller fest, sondern die Maskenversion: `knx_master.xml` nennt
//! es je Ressource als `Flavour`. Hier steht nur, was an echten Geraeten nachgeprueft ist.
//! Ein Format ohne Nachweis ist ein Fehler, keine Vermutung.

use crate::model::{Flags, ObjectSize};

/// Gruppenadresstabelle.
#[derive(Debug, Clone, PartialEq)]
pub struct AddressTable {
    pub individual_address: u16,
    pub group_addresses: Vec<u16>,
    /// Belegte Laenge in Byte.
    pub len: usize,
}

/// Zuordnung: Index in der Adresstabelle (1 = erste Gruppenadresse) -> Kommunikationsobjekt.
#[derive(Debug, Clone, PartialEq)]
pub struct AssociationTable {
    pub entries: Vec<(u16, u16)>,
    pub len: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectEntry {
    pub data_ptr: u16,
    /// Konfigurationsbyte: Prioritaet (Bits 0-1) und Flags.
    pub config: u8,
    /// Typcode der Objektgroesse.
    pub type_code: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectTable {
    pub ram_flags_ptr: u16,
    pub entries: Vec<ObjectEntry>,
    pub len: usize,
}

fn need(data: &[u8], len: usize, what: &str) -> Result<(), String> {
    if data.len() < len {
        return Err(format!("{what}: {len} Byte erwartet, nur {} vorhanden", data.len()));
    }
    Ok(())
}

pub fn decode_address_table(flavour: &str, data: &[u8]) -> Result<AddressTable, String> {
    match flavour {
        // [Anzahl inkl. eigener Adresse][eigene Adresse][Gruppenadressen ...], je 2 Byte
        "AddressTable_Bcu1" => {
            need(data, 1, "Adresstabelle")?;
            let n = data[0] as usize;
            if n == 0 {
                return Err("Adresstabelle: Anzahl 0, die eigene Adresse fehlt".into());
            }
            let len = 1 + 2 * n;
            need(data, len, "Adresstabelle")?;
            let word = |i: usize| u16::from_be_bytes([data[1 + 2 * i], data[2 + 2 * i]]);
            Ok(AddressTable { individual_address: word(0), group_addresses: (1..n).map(word).collect(), len })
        }
        other => Err(format!("Adresstabellen-Format {other} ist noch nicht an einem Geraet nachgeprueft")),
    }
}

pub fn encode_address_table(flavour: &str, individual_address: u16, group_addresses: &[u16]) -> Result<Vec<u8>, String> {
    match flavour {
        "AddressTable_Bcu1" => {
            if group_addresses.len() > 254 {
                return Err(format!("Adresstabelle: {} Gruppenadressen passen nicht (hoechstens 254)", group_addresses.len()));
            }
            let mut out = vec![group_addresses.len() as u8 + 1];
            out.extend(individual_address.to_be_bytes());
            for g in group_addresses {
                out.extend(g.to_be_bytes());
            }
            Ok(out)
        }
        other => Err(format!("Adresstabellen-Format {other} ist noch nicht an einem Geraet nachgeprueft")),
    }
}

pub fn decode_association_table(flavour: &str, data: &[u8]) -> Result<AssociationTable, String> {
    match flavour {
        // [Anzahl][Adressindex, Objektnummer] ...
        "AssociationTable_M112" => {
            need(data, 1, "Zuordnungstabelle")?;
            let n = data[0] as usize;
            let len = 1 + 2 * n;
            need(data, len, "Zuordnungstabelle")?;
            Ok(AssociationTable { entries: (0..n).map(|i| (data[1 + 2 * i] as u16, data[2 + 2 * i] as u16)).collect(), len })
        }
        other => Err(format!("Zuordnungstabellen-Format {other} ist noch nicht an einem Geraet nachgeprueft")),
    }
}

pub fn encode_association_table(flavour: &str, entries: &[(u16, u16)]) -> Result<Vec<u8>, String> {
    match flavour {
        "AssociationTable_M112" => {
            if entries.len() > 255 || entries.iter().any(|(a, o)| *a > 255 || *o > 255) {
                return Err("Zuordnungstabelle: Eintraege passen nicht in das Format (je 1 Byte)".into());
            }
            let mut out = vec![entries.len() as u8];
            for (a, o) in entries {
                out.extend([*a as u8, *o as u8]);
            }
            Ok(out)
        }
        other => Err(format!("Zuordnungstabellen-Format {other} ist noch nicht an einem Geraet nachgeprueft")),
    }
}

pub fn decode_object_table(flavour: &str, data: &[u8]) -> Result<ObjectTable, String> {
    match flavour {
        // [Anzahl][Zeiger auf RAM-Flags, 2 Byte] dann je Objekt [Datenzeiger 2][Konfiguration][Typ]
        "GroupObjectTable_M112" => {
            need(data, 3, "Objekttabelle")?;
            let n = data[0] as usize;
            let len = 3 + 4 * n;
            need(data, len, "Objekttabelle")?;
            let entries = (0..n)
                .map(|i| {
                    let e = &data[3 + 4 * i..7 + 4 * i];
                    ObjectEntry { data_ptr: u16::from_be_bytes([e[0], e[1]]), config: e[2], type_code: e[3] }
                })
                .collect();
            Ok(ObjectTable { ram_flags_ptr: u16::from_be_bytes([data[1], data[2]]), entries, len })
        }
        other => Err(format!("Objekttabellen-Format {other} ist noch nicht an einem Geraet nachgeprueft")),
    }
}

pub fn encode_object_table(flavour: &str, table: &ObjectTable) -> Result<Vec<u8>, String> {
    match flavour {
        "GroupObjectTable_M112" => {
            if table.entries.len() > 255 {
                return Err(format!("Objekttabelle: {} Objekte passen nicht (hoechstens 255)", table.entries.len()));
            }
            let mut out = vec![table.entries.len() as u8];
            out.extend(table.ram_flags_ptr.to_be_bytes());
            for e in &table.entries {
                out.extend(e.data_ptr.to_be_bytes());
                out.extend([e.config, e.type_code]);
            }
            Ok(out)
        }
        other => Err(format!("Objekttabellen-Format {other} ist noch nicht an einem Geraet nachgeprueft")),
    }
}

/// Konfigurationsbyte eines Objekts im Format `GroupObjectTable_M112`:
/// Bits 0-1 Prioritaet, Bit 2 Kommunikation, Bit 3 Lesen, Bit 4 Schreiben, Bit 6 Uebertragen,
/// Bit 7 Aktualisieren.
pub fn object_config(flavour: &str, priority: &str, flags: &Flags) -> Result<u8, String> {
    if flavour != "GroupObjectTable_M112" {
        return Err(format!("Objekttabellen-Format {flavour} ist noch nicht an einem Geraet nachgeprueft"));
    }
    let mut cfg = match priority {
        "System" => 0,
        "High" => 1,
        "Alert" => 2,
        "Low" => 3,
        other => return Err(format!("Prioritaet {other:?} ist unbekannt")),
    };
    let on = |f: Option<bool>| f.unwrap_or(false);
    for (set, bit) in [(on(flags.communication), 2), (on(flags.read), 3), (on(flags.write), 4), (on(flags.transmit), 6), (on(flags.update), 7)] {
        if set {
            cfg |= 1 << bit;
        }
    }
    Ok(cfg)
}

/// Bit im Konfigurationsbyte, das die Teilnahme am Busverkehr freigibt.
pub const OBJECT_COMMUNICATION_BIT: u8 = 0x04;

/// Typcode der Objektgroesse, wie er in der Objekttabelle steht.
pub fn object_type_code(size: ObjectSize) -> Result<u8, String> {
    let ObjectSize::Bits(bits) = size else {
        return Err("Objekte veraenderlicher Laenge (LegacyVarData) werden noch nicht unterstuetzt".into());
    };
    Ok(match bits {
        1..=7 => bits as u8 - 1,
        8 => 7,
        16 => 8,
        24 => 9,
        32 => 10,
        48 => 11,
        64 => 12,
        80 => 13,
        112 => 14,
        other => return Err(format!("Objektgroesse {other} Bit hat keinen bekannten Typcode")),
    })
}

/// Gruppenadresse in der ueblichen dreistufigen Schreibweise.
pub fn group_address_text(ga: u16) -> String {
    format!("{}/{}/{}", ga >> 11, (ga >> 8) & 7, ga & 0xFF)
}

/// Physikalische Adresse `Bereich.Linie.Teilnehmer`.
pub fn individual_address_text(ia: u16) -> String {
    format!("{}.{}.{}", ia >> 12, (ia >> 8) & 0xF, ia & 0xFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_table_roundtrip() {
        let bytes = encode_address_table("AddressTable_Bcu1", 0x1109, &[0x2800, 0x2801]).unwrap();
        assert_eq!(bytes, [3, 0x11, 0x09, 0x28, 0x00, 0x28, 0x01]);
        let t = decode_address_table("AddressTable_Bcu1", &bytes).unwrap();
        assert_eq!(individual_address_text(t.individual_address), "1.1.9");
        assert_eq!(group_address_text(t.group_addresses[1]), "5/0/1");
        assert!(decode_address_table("AddressTable_SystemB", &bytes).is_err());
    }
}

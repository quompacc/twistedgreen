//! Parameterwerte im Geraetespeicher: Breiten und Bitzugriff.
//!
//! KNX-Konvention: Bit 0 ist das hoechstwertige Bit eines Bytes, Mehrbyte-Werte stehen mit dem
//! hoechstwertigen Byte zuerst.

use crate::model::{AppProgram, Idx, Location, Parameter, TypeKind};

/// Breite eines Parametertyps im Speicher in Bit.
pub fn type_bits(kind: &TypeKind) -> Result<u32, String> {
    Ok(match kind {
        TypeKind::Number { size_in_bit, .. }
        | TypeKind::Restriction { size_in_bit, .. }
        | TypeKind::Text { size_in_bit, .. }
        | TypeKind::Time { size_in_bit, .. } => *size_in_bit,
        TypeKind::None | TypeKind::Picture { .. } => 0,
        TypeKind::Float { encoding, .. } => match encoding.as_str() {
            "DPT 9" => 16,
            "IEEE-754 Single" => 32,
            "IEEE-754 Double" => 64,
            other => return Err(format!("Gleitkomma-Kodierung {other:?} wird noch nicht unterstuetzt")),
        },
        TypeKind::IpAddress { version, .. } => match version.as_deref() {
            None | Some("IPv4") => 32,
            Some("IPv6") => 128,
            Some(other) => return Err(format!("IP-Version {other:?} wird noch nicht unterstuetzt")),
        },
        TypeKind::Color { space } => match space.as_str() {
            "RGB" | "HSV" => 24,
            "RGBW" => 32,
            other => return Err(format!("Farbraum {other:?} wird noch nicht unterstuetzt")),
        },
        TypeKind::Date { encoding } => match encoding.as_str() {
            "DPT 11" => 24,
            other => return Err(format!("Datums-Kodierung {other:?} wird noch nicht unterstuetzt")),
        },
        TypeKind::RawData { max_size } => max_size * 8,
    })
}

/// Lage eines Parameters im Speicher: (Segment, Bitposition ab Segmentanfang, Breite in Bit).
/// `None`, wenn der Parameter keinen Speicher belegt oder in einer Property liegt.
pub fn memory_bits(app: &AppProgram, p: &Parameter) -> Result<Option<(Idx, u64, u32)>, String> {
    let width = type_bits(&app.types[p.type_idx as usize].kind)?;
    let (loc, extra_offset, extra_bit) = match p.union {
        Some(u) => (&app.unions[u as usize].location, p.union_offset, p.union_bit_offset),
        None => (&p.location, 0, 0),
    };
    match loc {
        Location::Memory { segment, offset, bit_offset, base_offset_arg } => {
            if base_offset_arg.is_some() {
                return Err(format!("{}: Lage haengt von einem Modul-Argument ab", p.id));
            }
            if width == 0 {
                return Ok(None);
            }
            let start = (*offset as u64 + extra_offset as u64) * 8 + *bit_offset as u64 + extra_bit as u64;
            Ok(Some((*segment, start, width)))
        }
        Location::None | Location::Property { .. } => Ok(None),
    }
}

/// Liest bis zu 64 Bit ab einer Bitposition.
pub fn read_bits(buf: &[u8], start: u64, width: u32) -> Option<u64> {
    if width == 0 || width > 64 || (start + width as u64).div_ceil(8) > buf.len() as u64 {
        return None;
    }
    let mut v: u64 = 0;
    for i in 0..width as u64 {
        let pos = start + i;
        let bit = (buf[(pos / 8) as usize] >> (7 - pos % 8)) & 1;
        v = (v << 1) | bit as u64;
    }
    Some(v)
}

/// Schreibt bis zu 64 Bit ab einer Bitposition.
pub fn write_bits(buf: &mut [u8], start: u64, width: u32, value: u64) -> bool {
    if width == 0 || width > 64 || (start + width as u64).div_ceil(8) > buf.len() as u64 {
        return false;
    }
    for i in 0..width as u64 {
        let pos = start + i;
        let bit = ((value >> (width as u64 - 1 - i)) & 1) as u8;
        let byte = &mut buf[(pos / 8) as usize];
        let mask = 1u8 << (7 - pos % 8);
        *byte = (*byte & !mask) | (bit * mask);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_roundtrip() {
        let mut buf = [0u8; 4];
        assert!(write_bits(&mut buf, 3, 10, 0b10_1100_1101));
        assert_eq!(buf, [0b0001_0110, 0b0110_1000, 0, 0]);
        assert_eq!(read_bits(&buf, 3, 10), Some(0b10_1100_1101));
        assert!(write_bits(&mut buf, 16, 16, 0xBEEF));
        assert_eq!(read_bits(&buf, 16, 16), Some(0xBEEF));
        assert_eq!(read_bits(&buf, 24, 16), None);
    }
}

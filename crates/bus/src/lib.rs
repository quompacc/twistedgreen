//! Busanbindung ueber KNXnet/IP-Tunneling.
//!
//! Aufbau in Schichten, jede fuer sich pruefbar:
//! - `knxip`: Rahmen von KNXnet/IP (Verbindung zur Schnittstelle).
//! - `cemi`: Telegramme, wie sie durch den Tunnel laufen.
//! - `tunnel`: die Verbindung zur Schnittstelle mit Quittungen, Reihenfolge und Lebenszeichen.
//! - `transport`: verbindungsorientierter Transport zu einem Geraet und die Lesedienste.
//! - `write`: die einzige Stelle, die schreibt (Programmieren).
//! - `sim`: nachgebildete Schnittstelle mit Geraeten, fuer Tests und zum Entwickeln ohne Bus.
//!
//! **Lesen und Schreiben sind getrennt.** `transport` kennt nur die drei Lesedienste
//! (Geraetebeschreibung, Property, Speicher). Alles, was ein Geraet veraendert, steht in `write`
//! und verlangt dort eine Erlaubnis fuer genau dieses eine Geraet.

pub mod cemi;
pub mod knxip;
pub mod sim;
pub mod transport;
pub mod tunnel;
pub mod write;

/// Physikalische Adresse in der ueblichen Schreibweise.
pub fn address_text(ia: u16) -> String {
    format!("{}.{}.{}", ia >> 12, (ia >> 8) & 0xF, ia & 0xFF)
}

/// Liest eine physikalische Adresse wie `1.1.9`.
pub fn parse_address(text: &str) -> Result<u16, String> {
    let parts: Vec<u16> = text.trim().split('.').map(|p| p.parse::<u16>().map_err(|_| ())).collect::<Result<_, _>>().unwrap_or_default();
    match parts[..] {
        [area, line, device] if area <= 15 && line <= 15 && device <= 255 => Ok((area << 12) | (line << 8) | device),
        _ => Err(format!("{text:?} ist keine physikalische Adresse (erwartet wird z. B. 1.1.9).")),
    }
}

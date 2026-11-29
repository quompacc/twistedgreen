//! Rahmen von KNXnet/IP: Kopf, Endpunkte und die Dienste fuer eine Tunnelverbindung.

use std::net::{Ipv4Addr, SocketAddrV4};

pub const PORT: u16 = 3671;

pub const CONNECT_REQUEST: u16 = 0x0205;
pub const CONNECT_RESPONSE: u16 = 0x0206;
pub const CONNECTIONSTATE_REQUEST: u16 = 0x0207;
pub const CONNECTIONSTATE_RESPONSE: u16 = 0x0208;
pub const DISCONNECT_REQUEST: u16 = 0x0209;
pub const DISCONNECT_RESPONSE: u16 = 0x020A;
pub const TUNNELING_REQUEST: u16 = 0x0420;
pub const TUNNELING_ACK: u16 = 0x0421;

/// Setzt einen Rahmen aus Dienstkennung und Inhalt zusammen.
pub fn frame(service: u16, body: &[u8]) -> Vec<u8> {
    let total = 6 + body.len();
    let mut out = vec![0x06, 0x10];
    out.extend(service.to_be_bytes());
    out.extend((total as u16).to_be_bytes());
    out.extend(body);
    out
}

/// Zerlegt einen Rahmen in Dienstkennung und Inhalt.
pub fn parse(data: &[u8]) -> Result<(u16, &[u8]), String> {
    if data.len() < 6 || data[0] != 0x06 || data[1] != 0x10 {
        return Err("kein KNXnet/IP-Rahmen".into());
    }
    let total = u16::from_be_bytes([data[4], data[5]]) as usize;
    if total != data.len() {
        return Err(format!("KNXnet/IP-Rahmen nennt {total} Byte, empfangen wurden {}", data.len()));
    }
    Ok((u16::from_be_bytes([data[2], data[3]]), &data[6..]))
}

/// Endpunkt (HPAI) fuer IPv4 ueber UDP.
pub fn hpai(addr: SocketAddrV4) -> [u8; 8] {
    let ip = addr.ip().octets();
    let port = addr.port().to_be_bytes();
    [0x08, 0x01, ip[0], ip[1], ip[2], ip[3], port[0], port[1]]
}

pub fn parse_hpai(data: &[u8]) -> Option<SocketAddrV4> {
    if data.len() < 8 || data[0] != 0x08 || data[1] != 0x01 {
        return None;
    }
    Some(SocketAddrV4::new(Ipv4Addr::new(data[2], data[3], data[4], data[5]), u16::from_be_bytes([data[6], data[7]])))
}

/// Klartext zu den Fehlercodes der Schnittstelle.
pub fn status_text(status: u8) -> String {
    match status {
        0x00 => "in Ordnung".into(),
        0x21 => "Die Schnittstelle kennt diese Verbindung nicht (mehr).".into(),
        0x22 => "Die Schnittstelle unterstützt diese Art von Verbindung nicht.".into(),
        0x23 => "Die Schnittstelle unterstützt eine verlangte Option nicht.".into(),
        0x24 => "Alle Tunnelverbindungen der Schnittstelle sind belegt.".into(),
        0x26 => "Die Schnittstelle meldet einen Fehler auf der Datenverbindung.".into(),
        0x27 => "Die Schnittstelle hat keine Verbindung zum Bus.".into(),
        0x29 => "Die Schnittstelle unterstützt diese Tunnelschicht nicht.".into(),
        other => format!("Die Schnittstelle meldet den Fehler 0x{other:02X}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rahmen_hin_und_zurueck() {
        let f = frame(TUNNELING_ACK, &[0x04, 0x07, 0x2A, 0x00]);
        assert_eq!(f, [0x06, 0x10, 0x04, 0x21, 0x00, 0x0A, 0x04, 0x07, 0x2A, 0x00]);
        assert_eq!(parse(&f).unwrap(), (TUNNELING_ACK, &[0x04u8, 0x07, 0x2A, 0x00][..]));
        assert!(parse(&f[..9]).is_err());
        assert!(parse(&[0x06, 0x11, 0, 0, 0, 6]).is_err());
    }

    #[test]
    fn endpunkt() {
        let a = SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 7), 3671);
        assert_eq!(hpai(a), [0x08, 0x01, 192, 168, 1, 7, 0x0E, 0x57]);
        assert_eq!(parse_hpai(&hpai(a)), Some(a));
    }
}

//! Telegramme im Tunnel (cEMI, `L_Data`).

/// Anforderung an die Schnittstelle, ein Telegramm zu senden.
pub const L_DATA_REQ: u8 = 0x11;
/// Bestaetigung der Schnittstelle zu einer Anforderung (mit Erfolg oder Fehler auf dem Bus).
pub const L_DATA_CON: u8 = 0x2E;
/// Telegramm, das die Schnittstelle auf dem Bus empfangen hat.
pub const L_DATA_IND: u8 = 0x29;

/// Erstes Steuerbyte fuer Telegramme der Geraeteverwaltung: Standardrahmen, Prioritaet System.
pub const CTRL1_MANAGEMENT: u8 = 0xB0;
/// Zweites Steuerbyte: physikalische Zieladresse, Routingzaehler 6.
pub const CTRL2_INDIVIDUAL: u8 = 0x60;
/// Im ersten Steuerbyte einer Bestaetigung: Das Telegramm wurde auf dem Bus nicht quittiert.
pub const CTRL1_ERROR: u8 = 0x01;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LData {
    pub code: u8,
    pub ctrl1: u8,
    pub ctrl2: u8,
    pub src: u16,
    pub dst: u16,
    /// Ab dem Transportbyte: Transport- und Anwendungsschicht.
    pub tpdu: Vec<u8>,
}

impl LData {
    /// Telegramm an ein Geraet (physikalisch adressiert). Die Absenderadresse setzt die Schnittstelle.
    pub fn to_device(dst: u16, tpdu: Vec<u8>) -> Self {
        LData { code: L_DATA_REQ, ctrl1: CTRL1_MANAGEMENT, ctrl2: CTRL2_INDIVIDUAL, src: 0, dst, tpdu }
    }

    /// Ist das Ziel eine physikalische Adresse (und keine Gruppenadresse)?
    pub fn individual(&self) -> bool {
        self.ctrl2 & 0x80 == 0
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![self.code, 0x00, self.ctrl1, self.ctrl2];
        out.extend(self.src.to_be_bytes());
        out.extend(self.dst.to_be_bytes());
        out.push(self.tpdu.len().saturating_sub(1) as u8);
        out.extend(&self.tpdu);
        out
    }

    /// `None`, wenn es kein `L_Data` ist oder der Rahmen nicht stimmt.
    pub fn decode(data: &[u8]) -> Option<Self> {
        let code = *data.first()?;
        if !matches!(code, L_DATA_REQ | L_DATA_CON | L_DATA_IND) {
            return None;
        }
        // Zusatzinformationen ueberspringen.
        let rest = data.get(2 + *data.get(1)? as usize..)?;
        if rest.len() < 8 {
            return None;
        }
        let len = rest[6] as usize + 1;
        let tpdu = rest.get(7..7 + len)?.to_vec();
        Some(LData {
            code,
            ctrl1: rest[0],
            ctrl2: rest[1],
            src: u16::from_be_bytes([rest[2], rest[3]]),
            dst: u16::from_be_bytes([rest[4], rest[5]]),
            tpdu,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speicher_lesen_als_telegramm() {
        // Verbindungsorientiert, Folgenummer 1, Speicher lesen: 12 Byte ab 0x4000, an 1.1.9.
        let f = LData::to_device(0x1109, vec![0x46, 0x0C, 0x40, 0x00]);
        let bytes = f.encode();
        assert_eq!(bytes, [0x11, 0x00, 0xB0, 0x60, 0x00, 0x00, 0x11, 0x09, 0x03, 0x46, 0x0C, 0x40, 0x00]);
        assert_eq!(LData::decode(&bytes), Some(f));
    }

    #[test]
    fn zusatzinformationen_und_kurze_rahmen() {
        // Mit zwei Byte Zusatzinformation; Verbindungsaufbau (nur das Transportbyte).
        let bytes = [0x29, 0x02, 0xAA, 0xBB, 0xB0, 0x60, 0x11, 0x09, 0x11, 0xFA, 0x00, 0x80];
        let f = LData::decode(&bytes).unwrap();
        assert_eq!((f.src, f.dst, f.tpdu.as_slice()), (0x1109, 0x11FA, &[0x80u8][..]));
        assert!(f.individual());
        assert_eq!(LData::decode(&bytes[..10]), None);
        assert_eq!(LData::decode(&[0xFC, 0x00]), None);
    }
}

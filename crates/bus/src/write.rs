//! Die einzige Stelle, an der auf den Bus geschrieben wird.
//!
//! Wer schreiben will, braucht eine Erlaubnis (`WritePermit`) fuer genau ein Geraet. Sie entsteht
//! nur aus der Adresse, die der Benutzer ausdruecklich bestaetigt hat, und gilt nur fuer eine
//! Verbindung zu eben diesem Geraet. Ohne sie gibt es keinen Weg zu den schreibenden Diensten.

use crate::address_text;
use crate::transport::{Connection, MEMORY_CHUNK};

/// Erlaubnis, auf ein bestimmtes Geraet zu schreiben.
pub struct WritePermit {
    device: u16,
}

impl WritePermit {
    /// `confirmed`: die Adresse, wie sie der Benutzer zur Bestaetigung genannt hat. Sie muss die
    /// des Geraets sein, sonst gibt es keine Erlaubnis.
    pub fn new(device: u16, confirmed: &str) -> Result<Self, String> {
        let wanted = address_text(device);
        if confirmed.trim() != wanted {
            return Err(format!("Schreiben auf {wanted} ist nicht bestätigt (bestätigt wurde {:?}).", confirmed.trim()));
        }
        Ok(WritePermit { device })
    }
}

/// Schreibende Dienste auf einer Verbindung, fuer die eine Erlaubnis vorliegt.
pub struct Writer<'c, 't> {
    connection: &'c mut Connection<'t>,
}

impl<'c, 't> Writer<'c, 't> {
    pub fn new(connection: &'c mut Connection<'t>, permit: &WritePermit) -> Result<Self, String> {
        if connection.device() != permit.device {
            return Err(format!(
                "Die Erlaubnis gilt für {}, die Verbindung besteht aber zu {}.",
                address_text(permit.device),
                address_text(connection.device())
            ));
        }
        Ok(Writer { connection })
    }

    /// Die Verbindung, fuer Lesezugriffe zwischendurch.
    pub fn connection(&mut self) -> &mut Connection<'t> {
        self.connection
    }

    /// Meldet den Zugriff mit einem Schluessel an; liefert die Zugriffsstufe, die das Geraet gewaehrt.
    pub fn authorize(&mut self, key: u32) -> Result<u8, String> {
        let k = key.to_be_bytes();
        let a = self.connection.request(&[0x03, 0xD1, 0x00, k[0], k[1], k[2], k[3]], |a| a.len() == 3 && a[0] == 0x03 && a[1] == 0xD2)?;
        Ok(a[2])
    }

    /// Schreibt das erste Element einer Property und liefert, was das Geraet danach als Wert nennt.
    pub fn property_write(&mut self, object: u8, property: u8, data: &[u8]) -> Result<Vec<u8>, String> {
        if data.is_empty() || data.len() > 10 {
            return Err(format!("Property {property}: {} Byte passen nicht in ein Telegramm.", data.len()));
        }
        let mut apdu = vec![0x03, 0xD7, object, property, 0x10, 0x01];
        apdu.extend(data);
        let a = self.connection.request(&apdu, |a| a.len() >= 6 && a[0] == 0x03 && a[1] == 0xD6 && a[2] == object && a[3] == property)?;
        if a[4] >> 4 == 0 {
            return Err(format!("Das Gerät lehnt das Schreiben der Property {property} im Objekt {object} ab."));
        }
        Ok(a[6..].to_vec())
    }

    /// Schreibt Speicher. Das Geraet quittiert jedes Stueck, meldet aber keinen Inhalt zurueck:
    /// Ob alles stimmt, zeigt erst das Zuruecklesen. `progress` bekommt die Zahl der geschriebenen Bytes.
    pub fn memory_write(&mut self, address: u32, data: &[u8], mut progress: impl FnMut(usize)) -> Result<(), String> {
        if address as usize + data.len() > 0x1_0000 {
            return Err(format!("Speicher 0x{address:04X}+{}: Der Bereich liegt außerhalb des 16-Bit-Adressraums.", data.len()));
        }
        let mut done = 0;
        for chunk in data.chunks(MEMORY_CHUNK) {
            let at = address as usize + done;
            let mut apdu = vec![0x02, 0x80 | chunk.len() as u8, (at >> 8) as u8, at as u8];
            apdu.extend(chunk);
            self.connection.send_data(&apdu)?;
            done += chunk.len();
            progress(done);
        }
        Ok(())
    }

    /// Startet das Geraet neu. Es antwortet darauf nicht; die Verbindung ist danach beendet.
    pub fn restart(self) -> Result<(), String> {
        self.connection.send_last(&[0x03, 0x80])
    }
}

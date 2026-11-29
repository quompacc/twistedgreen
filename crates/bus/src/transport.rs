//! Verbindung zu einem Geraet (verbindungsorientierter Transport) und die Lesedienste.
//!
//! Ablauf je Anfrage: Wir senden mit Folgenummer, das Geraet quittiert und antwortet mit seiner
//! eigenen Folgenummer, die wir quittieren. Bleibt etwas aus, wird nach einer Wartezeit
//! wiederholt (bis zu drei Mal).
//!
//! Es gibt hier nur lesende Dienste. Schreiben geht ausschliesslich ueber `write.rs`.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::address_text;
use crate::cemi::{CTRL1_ERROR, L_DATA_CON, L_DATA_IND, LData};
use crate::tunnel::Tunnel;

const T_CONNECT: u8 = 0x80;
const T_DISCONNECT: u8 = 0x81;
const T_ACK: u8 = 0xC2;
const T_NAK: u8 = 0xC3;
/// Groesste Nutzlast eines Speicherlesens im Standardrahmen.
pub const MEMORY_CHUNK: usize = 12;

pub struct Connection<'t> {
    tunnel: &'t mut Tunnel,
    device: u16,
    tx: u8,
    rx: u8,
    open: bool,
    inbox: VecDeque<LData>,
    /// Wartezeit auf Quittung und Antwort des Geraets, danach wird wiederholt.
    pub timeout: Duration,
    /// Pause nach jeder Anfrage, damit der uebrige Busverkehr dazwischen Platz findet.
    pub gap: Duration,
    /// Zahl der Wiederholungen wegen ausgebliebener Antworten (zur Beurteilung der Strecke).
    pub repeats: u32,
}

impl<'t> Connection<'t> {
    /// Baut die Verbindung zum Geraet auf. Scheitert, wenn auf dem Bus niemand unter der Adresse quittiert.
    pub fn open(tunnel: &'t mut Tunnel, device: u16) -> Result<Self, String> {
        let mut c = Connection {
            tunnel,
            device,
            tx: 0,
            rx: 0,
            open: false,
            inbox: VecDeque::new(),
            timeout: Duration::from_secs(3),
            gap: Duration::from_millis(20),
            repeats: 0,
        };
        c.send(vec![T_CONNECT])?;
        c.open = true;
        Ok(c)
    }

    /// Sendet ein Telegramm an das Geraet und wartet auf die Bestaetigung der Schnittstelle, dass
    /// es auf dem Bus quittiert wurde. Was inzwischen vom Geraet kommt, wird aufgehoben.
    fn send(&mut self, tpdu: Vec<u8>) -> Result<(), String> {
        let frame = LData::to_device(self.device, tpdu);
        self.tunnel.send(&frame.encode())?;
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Some(raw) = (if left.is_zero() { None } else { self.tunnel.receive(left)? }) else {
                return Err("Die Schnittstelle bestätigt das Senden nicht.".into());
            };
            let Some(f) = LData::decode(&raw) else { continue };
            if f.code == L_DATA_CON && f.dst == self.device && f.tpdu == frame.tpdu {
                if f.ctrl1 & CTRL1_ERROR != 0 {
                    return Err(format!(
                        "Das Gerät {} antwortet nicht: Auf dem Bus hat niemand das Telegramm quittiert.",
                        address_text(self.device)
                    ));
                }
                return Ok(());
            }
            self.keep(f);
        }
    }

    /// Hebt Telegramme auf, die das Geraet an uns gerichtet hat; alles andere (Gruppenverkehr,
    /// fremde Verbindungen) geht uns nichts an.
    fn keep(&mut self, f: LData) {
        if f.code == L_DATA_IND && f.individual() && f.src == self.device && f.dst == self.tunnel.address && !f.tpdu.is_empty() {
            self.inbox.push_back(f);
        }
    }

    fn next(&mut self, deadline: Instant) -> Result<Option<LData>, String> {
        loop {
            if let Some(f) = self.inbox.pop_front() {
                return Ok(Some(f));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            let Some(raw) = self.tunnel.receive(left)? else { return Ok(None) };
            if let Some(f) = LData::decode(&raw) {
                self.keep(f);
            }
        }
    }

    /// Stellt eine Anfrage und liefert die Antwort, die `expect` erkennt (Anwendungsdaten, das
    /// erste Byte ohne die Bits des Transports).
    pub(crate) fn request(&mut self, apdu: &[u8], expect: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>, String> {
        if !self.open {
            return Err("Die Verbindung zum Gerät ist beendet.".into());
        }
        let mut tpdu = apdu.to_vec();
        tpdu[0] = (tpdu[0] & 0x03) | 0x40 | (self.tx << 2);
        for attempt in 0..4 {
            if attempt > 0 {
                self.repeats += 1;
            }
            self.send(tpdu.clone())?;
            let deadline = Instant::now() + self.timeout;
            while let Some(f) = self.next(deadline)? {
                let t = f.tpdu[0];
                let seq = (t >> 2) & 0x0F;
                if t == T_DISCONNECT {
                    self.open = false;
                    return Err(format!("Das Gerät {} hat die Verbindung beendet.", address_text(self.device)));
                } else if t & 0xC3 == T_NAK && seq == self.tx {
                    // Das Geraet weist die Folgenummer zurueck: gleich noch einmal senden.
                    break;
                } else if t & 0xC0 == 0x40 {
                    // Daten vom Geraet: quittieren; eine Wiederholung nur quittieren, nicht noch einmal werten.
                    if seq == self.rx {
                        self.send(vec![T_ACK | (seq << 2)])?;
                        self.rx = (self.rx + 1) & 0x0F;
                        let mut answer = f.tpdu;
                        answer[0] &= 0x03;
                        if expect(&answer) {
                            self.tx = (self.tx + 1) & 0x0F;
                            if !self.gap.is_zero() {
                                std::thread::sleep(self.gap);
                            }
                            return Ok(answer);
                        }
                    } else if seq == self.rx.wrapping_sub(1) & 0x0F {
                        self.send(vec![T_ACK | (seq << 2)])?;
                    }
                }
                // Die Quittung des Geraets (T_ACK) braucht keine eigene Behandlung: Die Antwort belegt sie.
            }
        }
        Err(format!("Das Gerät {} antwortet nicht auf die Anfrage.", address_text(self.device)))
    }

    /// Sendet Daten, auf die das Geraet nur mit seiner Quittung antwortet (kein Antworttelegramm).
    pub(crate) fn send_data(&mut self, apdu: &[u8]) -> Result<(), String> {
        if !self.open {
            return Err("Die Verbindung zum Gerät ist beendet.".into());
        }
        let mut tpdu = apdu.to_vec();
        tpdu[0] = (tpdu[0] & 0x03) | 0x40 | (self.tx << 2);
        for attempt in 0..4 {
            if attempt > 0 {
                self.repeats += 1;
            }
            self.send(tpdu.clone())?;
            let deadline = Instant::now() + self.timeout;
            while let Some(f) = self.next(deadline)? {
                let t = f.tpdu[0];
                let seq = (t >> 2) & 0x0F;
                if t == T_DISCONNECT {
                    self.open = false;
                    return Err(format!("Das Gerät {} hat die Verbindung beendet.", address_text(self.device)));
                } else if t & 0xC3 == T_ACK && seq == self.tx {
                    self.tx = (self.tx + 1) & 0x0F;
                    if !self.gap.is_zero() {
                        std::thread::sleep(self.gap);
                    }
                    return Ok(());
                } else if t & 0xC3 == T_NAK && seq == self.tx {
                    break;
                } else if t & 0xC0 == 0x40 {
                    // Unerwartete Daten vom Geraet (z. B. eine Rueckmeldung zum Schreiben): quittieren und uebergehen.
                    if seq == self.rx {
                        self.send(vec![T_ACK | (seq << 2)])?;
                        self.rx = (self.rx + 1) & 0x0F;
                    } else if seq == self.rx.wrapping_sub(1) & 0x0F {
                        self.send(vec![T_ACK | (seq << 2)])?;
                    }
                }
            }
        }
        Err(format!("Das Gerät {} quittiert nicht.", address_text(self.device)))
    }

    /// Sendet Daten, ohne auf irgendeine Reaktion des Geraets zu warten (Neustart). Danach ist
    /// die Verbindung beendet.
    pub(crate) fn send_last(&mut self, apdu: &[u8]) -> Result<(), String> {
        let mut tpdu = apdu.to_vec();
        tpdu[0] = (tpdu[0] & 0x03) | 0x40 | (self.tx << 2);
        self.open = false;
        self.send(tpdu)
    }

    /// Adresse des Geraets, zu dem die Verbindung besteht.
    pub fn device(&self) -> u16 {
        self.device
    }

    /// Maskenversion des Geraets (Geraetebeschreibung Typ 0), z. B. 0x0705.
    pub fn device_descriptor(&mut self) -> Result<u16, String> {
        let a = self.request(&[0x03, 0x00], |a| a.len() == 4 && a[0] == 0x03 && a[1] == 0x40)?;
        Ok(u16::from_be_bytes([a[2], a[3]]))
    }

    /// Liest `count` Elemente einer Property ab `start` (1 = erstes Element).
    pub fn property(&mut self, object: u8, property: u8, count: u8, start: u16) -> Result<Vec<u8>, String> {
        if count == 0 || count > 15 || start > 0x0FFF {
            return Err("Property: Anzahl oder Startindex außerhalb des Erlaubten.".into());
        }
        let apdu = [0x03, 0xD5, object, property, (count << 4) | (start >> 8) as u8, start as u8];
        let a = self.request(&apdu, |a| a.len() >= 6 && a[0] == 0x03 && a[1] == 0xD6 && a[2] == object && a[3] == property)?;
        if a[4] >> 4 == 0 {
            return Err(format!("Die Property {property} im Objekt {object} gibt es nicht, oder sie lässt sich nicht lesen."));
        }
        Ok(a[6..].to_vec())
    }

    /// Liest Speicher. `progress` bekommt nach jedem Stueck die Zahl der gelesenen Bytes.
    pub fn memory(&mut self, address: u32, length: usize, mut progress: impl FnMut(usize)) -> Result<Vec<u8>, String> {
        if address as usize + length > 0x1_0000 {
            return Err(format!("Speicher 0x{address:04X}+{length}: Der Bereich liegt außerhalb des 16-Bit-Adressraums."));
        }
        let mut out = Vec::with_capacity(length);
        while out.len() < length {
            let at = address as usize + out.len();
            let n = MEMORY_CHUNK.min(length - out.len());
            let apdu = [0x02, n as u8, (at >> 8) as u8, at as u8];
            let a = self.request(&apdu, |a| a.len() >= 4 && a[0] == 0x02 && a[1] & 0xC0 == 0x40 && a[2] == apdu[2] && a[3] == apdu[3])?;
            let got = (a[1] & 0x3F) as usize;
            if got == 0 {
                return Err(format!("Speicher 0x{at:04X}: Das Gerät verweigert den Lesezugriff."));
            }
            if got != n || a.len() != 4 + n {
                return Err(format!("Speicher 0x{at:04X}: {n} Byte verlangt, {got} erhalten."));
            }
            out.extend(&a[4..]);
            progress(out.len());
        }
        Ok(out)
    }

    /// Beendet die Verbindung zum Geraet.
    pub fn close(mut self) {
        self.disconnect();
    }

    fn disconnect(&mut self) {
        if self.open {
            self.open = false;
            let _ = self.send(vec![T_DISCONNECT]);
        }
    }
}

impl Drop for Connection<'_> {
    fn drop(&mut self) {
        self.disconnect();
    }
}

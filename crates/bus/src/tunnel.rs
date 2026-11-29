//! Tunnelverbindung zu einer KNXnet/IP-Schnittstelle (Router oder Interface).
//!
//! Die Schnittstelle quittiert jeden Rahmen, und beide Seiten zaehlen ihre Rahmen mit. Ein
//! Lebenszeichen haelt die Verbindung offen. Alles laeuft in einem Faden mit Zeitgrenzen; es
//! gibt keinen Hintergrunddienst.

use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

use crate::knxip::{self, frame, hpai, parse, parse_hpai, status_text};

/// Wartezeit auf die Quittung eines Rahmens, danach eine Wiederholung.
const ACK_TIMEOUT: Duration = Duration::from_secs(1);
/// Die Schnittstelle trennt nach 120 s ohne Lebenszeichen; vorgesehen ist eines je Minute.
const HEARTBEAT: Duration = Duration::from_secs(50);

pub struct Tunnel {
    socket: UdpSocket,
    control: SocketAddr,
    data: SocketAddr,
    local: [u8; 8],
    channel: u8,
    tx_seq: u8,
    rx_seq: u8,
    /// Physikalische Adresse, unter der die Schnittstelle fuer uns auf dem Bus sendet.
    pub address: u16,
    heartbeat: Instant,
    queue: VecDeque<Vec<u8>>,
    acked: Option<(u8, u8)>,
    closed: Option<String>,
}

impl Tunnel {
    /// Baut eine Tunnelverbindung auf. `gateway`: IP-Adresse oder Name, wahlweise mit `:Port`.
    pub fn connect(gateway: &str) -> Result<Tunnel, String> {
        let target = if gateway.contains(':') { gateway.to_string() } else { format!("{gateway}:{}", knxip::PORT) };
        let control = target
            .to_socket_addrs()
            .map_err(|e| format!("Die Adresse der Schnittstelle {gateway:?} lässt sich nicht auflösen: {e}"))?
            .find(SocketAddr::is_ipv4)
            .ok_or_else(|| format!("Die Schnittstelle {gateway:?} hat keine IPv4-Adresse."))?;
        // Die eigene Adresse in Richtung der Schnittstelle: Dorthin schickt sie ihre Rahmen.
        let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| format!("Netzwerk: {e}"))?;
        probe.connect(control).map_err(|e| format!("Die Schnittstelle {control} ist nicht erreichbar: {e}"))?;
        let local_ip = match probe.local_addr().map_err(|e| format!("Netzwerk: {e}"))? {
            SocketAddr::V4(a) => *a.ip(),
            SocketAddr::V6(_) => return Err("Die Verbindung zur Schnittstelle braucht IPv4.".into()),
        };
        drop(probe);
        let socket = UdpSocket::bind((local_ip, 0)).map_err(|e| format!("Netzwerk: {e}"))?;
        let local = match socket.local_addr().map_err(|e| format!("Netzwerk: {e}"))? {
            SocketAddr::V4(a) => hpai(a),
            SocketAddr::V6(_) => unreachable!(),
        };

        // Verbindungswunsch: Steuer- und Datenendpunkt (beide dieser Socket), Tunnel auf der Sicherungsschicht.
        let mut body = Vec::new();
        body.extend(local);
        body.extend(local);
        body.extend([0x04, 0x04, 0x02, 0x00]);
        socket.send_to(&frame(knxip::CONNECT_REQUEST, &body), control).map_err(|e| format!("Netzwerk: {e}"))?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut buf = [0u8; 512];
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!("Die Schnittstelle {control} antwortet nicht. Stimmt die Adresse, und ist sie eingeschaltet?"));
            }
            socket.set_read_timeout(Some(left)).map_err(|e| format!("Netzwerk: {e}"))?;
            let Ok((n, from)) = socket.recv_from(&mut buf) else { continue };
            if from.ip() != control.ip() {
                continue;
            }
            let Ok((service, body)) = parse(&buf[..n]) else { continue };
            if service != knxip::CONNECT_RESPONSE || body.len() < 2 {
                continue;
            }
            if body[1] != 0 {
                return Err(format!("Die Schnittstelle {control} lehnt die Verbindung ab: {}", status_text(body[1])));
            }
            if body.len() < 14 {
                return Err("Die Antwort der Schnittstelle auf den Verbindungswunsch ist unvollständig.".into());
            }
            // Datenendpunkt der Schnittstelle; 0.0.0.0 heisst: derselbe wie der Absender.
            let data = match parse_hpai(&body[2..10]) {
                Some(a) if !a.ip().is_unspecified() && a.port() != 0 => SocketAddr::V4(a),
                _ => from,
            };
            return Ok(Tunnel {
                socket,
                control,
                data,
                local,
                channel: body[0],
                tx_seq: 0,
                rx_seq: 0,
                address: u16::from_be_bytes([body[12], body[13]]),
                heartbeat: Instant::now(),
                queue: VecDeque::new(),
                acked: None,
                closed: None,
            });
        }
    }

    fn check(&self) -> Result<(), String> {
        match &self.closed {
            Some(reason) => Err(reason.clone()),
            None => Ok(()),
        }
    }

    fn send_raw(&self, service: u16, body: &[u8], to: SocketAddr) -> Result<(), String> {
        self.socket.send_to(&frame(service, body), to).map(|_| ()).map_err(|e| format!("Netzwerk: {e}"))
    }

    /// Verarbeitet hoechstens einen eingehenden Rahmen; wartet dafuer bis `deadline`.
    /// Liefert `false`, wenn bis dahin nichts kam.
    fn pump(&mut self, deadline: Instant) -> Result<bool, String> {
        self.check()?;
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(false);
        }
        self.socket.set_read_timeout(Some(left)).map_err(|e| format!("Netzwerk: {e}"))?;
        let mut buf = [0u8; 1024];
        let (n, from) = match self.socket.recv_from(&mut buf) {
            Ok(r) => r,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(false),
            Err(e) => return Err(format!("Netzwerk: {e}")),
        };
        if from.ip() != self.control.ip() {
            return Ok(true);
        }
        let Ok((service, body)) = parse(&buf[..n]) else { return Ok(true) };
        match service {
            knxip::TUNNELING_REQUEST if body.len() > 4 && body[1] == self.channel => {
                let seq = body[2];
                if seq == self.rx_seq {
                    self.send_raw(knxip::TUNNELING_ACK, &[0x04, self.channel, seq, 0x00], self.data)?;
                    self.rx_seq = self.rx_seq.wrapping_add(1);
                    self.queue.push_back(body[4..].to_vec());
                } else if seq == self.rx_seq.wrapping_sub(1) {
                    // Wiederholung: Unsere Quittung ging verloren. Noch einmal quittieren, nicht doppelt verarbeiten.
                    self.send_raw(knxip::TUNNELING_ACK, &[0x04, self.channel, seq, 0x00], self.data)?;
                }
            }
            knxip::TUNNELING_ACK if body.len() >= 4 && body[1] == self.channel => self.acked = Some((body[2], body[3])),
            knxip::CONNECTIONSTATE_RESPONSE if body.len() >= 2 && body[0] == self.channel && body[1] != 0 => {
                self.closed = Some(format!("Die Verbindung zur Schnittstelle ist abgerissen: {}", status_text(body[1])));
            }
            knxip::DISCONNECT_REQUEST if !body.is_empty() && body[0] == self.channel => {
                let _ = self.send_raw(knxip::DISCONNECT_RESPONSE, &[self.channel, 0x00], self.control);
                self.closed = Some("Die Schnittstelle hat die Verbindung beendet.".into());
            }
            _ => {}
        }
        self.check()?;
        Ok(true)
    }

    fn keep_alive(&mut self) -> Result<(), String> {
        if self.heartbeat.elapsed() >= HEARTBEAT {
            self.heartbeat = Instant::now();
            let mut body = vec![self.channel, 0x00];
            body.extend(self.local);
            self.send_raw(knxip::CONNECTIONSTATE_REQUEST, &body, self.control)?;
        }
        Ok(())
    }

    /// Schickt ein Telegramm durch den Tunnel und wartet auf die Quittung der Schnittstelle.
    pub fn send(&mut self, cemi: &[u8]) -> Result<(), String> {
        self.check()?;
        self.keep_alive()?;
        let seq = self.tx_seq;
        let mut body = vec![0x04, self.channel, seq, 0x00];
        body.extend(cemi);
        for _ in 0..2 {
            self.acked = None;
            self.send_raw(knxip::TUNNELING_REQUEST, &body, self.data)?;
            let deadline = Instant::now() + ACK_TIMEOUT;
            while Instant::now() < deadline {
                self.pump(deadline)?;
                if let Some((s, status)) = self.acked.take() {
                    if s != seq {
                        continue;
                    }
                    if status != 0 {
                        return Err(format!("Die Schnittstelle nimmt das Telegramm nicht an: {}", status_text(status)));
                    }
                    self.tx_seq = self.tx_seq.wrapping_add(1);
                    return Ok(());
                }
            }
        }
        self.closed = Some("Die Schnittstelle quittiert nicht mehr; die Verbindung gilt als abgerissen.".into());
        self.check()
    }

    /// Das naechste Telegramm aus dem Tunnel; `None`, wenn bis zum Ablauf von `timeout` keines kam.
    pub fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(f) = self.queue.pop_front() {
                return Ok(Some(f));
            }
            self.keep_alive()?;
            if !self.pump(deadline)? {
                return Ok(self.queue.pop_front());
            }
        }
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        if self.closed.is_some() {
            return;
        }
        let mut body = vec![self.channel, 0x00];
        body.extend(self.local);
        if self.send_raw(knxip::DISCONNECT_REQUEST, &body, self.control).is_ok() {
            // Kurz auf die Antwort warten, damit die Schnittstelle den Platz sicher freigibt.
            let _ = self.socket.set_read_timeout(Some(Duration::from_millis(300)));
            let mut buf = [0u8; 64];
            for _ in 0..8 {
                match self.socket.recv_from(&mut buf) {
                    Ok((n, _)) if parse(&buf[..n]).is_ok_and(|(s, _)| s == knxip::DISCONNECT_RESPONSE) => break,
                    Ok(_) => continue,
                    Err(_) => break,
                }
            }
        }
    }
}

/// Fuer Tests: eine Schnittstelle auf diesem Rechner.
pub fn local(port: u16) -> String {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).to_string()
}

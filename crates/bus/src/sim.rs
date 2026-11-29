//! Nachgebildete KNXnet/IP-Schnittstelle mit Geraeten dahinter.
//!
//! Zum Testen der Busanbindung ohne Bus und zum Entwickeln der Oberflaeche: Die Nachbildung
//! spricht dasselbe Protokoll wie ein IP-Router. Ihre Geraete beantworten die Lesedienste aus
//! vorgegebenen Daten und lassen sich laden wie ein echtes Geraet: Anmelden, Ladesteuerung ueber
//! die Property 5, Speicher schreiben, Neustart. Dabei sind sie streng: Speicher nimmt nur ein
//! Bereich an, der gerade zum Laden angemeldet ist. Jeder schreibende Zugriff wird gezaehlt und
//! protokolliert, damit Tests belegen koennen, was geschrieben wurde - und dass beim Lesen nichts
//! geschrieben wird.

use std::collections::{BTreeMap, HashMap};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::cemi::{CTRL1_ERROR, L_DATA_CON, L_DATA_IND, L_DATA_REQ, LData};
use crate::knxip::{self, frame, hpai, parse};

/// Ein nachgebildetes Geraet.
#[derive(Debug, Clone, Default)]
pub struct SimDevice {
    pub address: u16,
    /// Maskenversion, z. B. 0x0705.
    pub descriptor: u16,
    /// (Objektindex, Property) -> Wert des ersten Elements.
    pub properties: HashMap<(u8, u8), Vec<u8>>,
    /// Speicherbereiche: Anfangsadresse -> Inhalt.
    pub memory: BTreeMap<u32, Vec<u8>>,
    /// Zustand der Ladezustandsmaschinen je Objektindex (fehlt einer, gilt er als geladen).
    pub load_states: HashMap<u8, u8>,
    /// Zum Laden angemeldete Speicherbereiche (Objektindex, Anfang, Groesse).
    pub announced: Vec<(u8, u32, u32)>,
}

impl SimDevice {
    fn read(&self, address: u32, n: usize) -> Option<Vec<u8>> {
        self.memory.iter().find_map(|(start, data)| {
            let offset = address.checked_sub(*start)? as usize;
            data.get(offset..offset + n).map(<[u8]>::to_vec)
        })
    }

    fn load_state(&self, object: u8) -> u8 {
        self.load_states.get(&object).copied().unwrap_or(1)
    }

    /// Ereignis an eine Ladezustandsmaschine; liefert den neuen Zustand
    /// (0 entladen, 1 geladen, 2 wird geladen, 3 Fehler).
    fn load_control(&mut self, object: u8, data: &[u8]) -> u8 {
        let state = self.load_state(object);
        let next = match (data[0], state) {
            (4, _) => {
                self.announced.retain(|a| a.0 != object);
                0
            }
            (1, 0 | 1) => 2,
            (3, 2) => {
                if data[1] < 2 {
                    let start = u32::from(u16::from_be_bytes([data[2], data[3]]));
                    let size = u32::from(u16::from_be_bytes([data[4], data[5]]));
                    self.announced.push((object, start, size));
                }
                2
            }
            (2, 2) => {
                self.announced.retain(|a| a.0 != object);
                1
            }
            _ => 3,
        };
        self.load_states.insert(object, next);
        next
    }

    /// Schreibt Speicher, sofern der Bereich gerade zum Laden angemeldet ist.
    fn write(&mut self, address: u32, data: &[u8]) -> bool {
        let end = address + data.len() as u32;
        if !self.announced.iter().any(|(_, start, size)| *start <= address && end <= start + size) {
            return false;
        }
        for (start, content) in self.memory.iter_mut() {
            let Some(offset) = address.checked_sub(*start) else { continue };
            if let Some(target) = content.get_mut(offset as usize..offset as usize + data.len()) {
                target.copy_from_slice(data);
                return true;
            }
        }
        false
    }
}

/// Stoerungen, mit denen sich das Wiederholen pruefen laesst.
#[derive(Debug, Clone, Copy, Default)]
pub struct Faults {
    /// Jede n-te Antwort eines Geraets geht verloren (0 = keine).
    pub drop_every: usize,
    /// Die n-te Anweisung an eine Ladezustandsmaschine endet im Fehlerzustand (0 = keine).
    pub load_error_at: usize,
    /// Speicher schreiben wird quittiert, aber nicht ausgefuehrt (defektes Geraet).
    pub lose_writes: bool,
}

/// Was die Nachbildung erlebt hat.
#[derive(Debug, Default)]
pub struct Stats {
    /// Anfragen der Anwendungsschicht, die ein Geraet erreicht haben.
    pub requests: AtomicUsize,
    /// Schreibende Dienste (Property schreiben, Speicher schreiben, Neustart). Beim reinen Lesen
    /// muss das null bleiben.
    pub writes: AtomicUsize,
    /// Schreibzugriffe auf Speicher, der nicht zum Laden angemeldet war (abgewiesen).
    pub refused: AtomicUsize,
    pub restarts: AtomicUsize,
    pub connects: AtomicUsize,
    pub disconnects: AtomicUsize,
}

pub struct Simulator {
    pub port: u16,
    pub stats: Arc<Stats>,
    /// Die Geraete mit ihrem aktuellen Inhalt.
    pub devices: Arc<Mutex<Vec<SimDevice>>>,
    /// Protokoll der schreibenden Zugriffe, in der Reihenfolge ihres Eintreffens.
    pub log: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// Adresse, die die Nachbildung dem Tunnel gibt (1.1.250).
pub const TUNNEL_ADDRESS: u16 = 0x11FA;

struct Link {
    connected: bool,
    tx: u8,
    rx: u8,
    last: Option<Vec<u8>>,
}

impl Simulator {
    /// Startet die Nachbildung auf einem freien Port dieses Rechners (`port` 0) oder einem festen.
    pub fn start(port: u16, devices: Vec<SimDevice>, faults: Faults) -> Result<Simulator, String> {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| format!("Port {port}: {e}"))?;
        socket.set_read_timeout(Some(Duration::from_millis(50))).map_err(|e| e.to_string())?;
        let port = socket.local_addr().map_err(|e| e.to_string())?.port();
        let stats = Arc::new(Stats::default());
        let stop = Arc::new(AtomicBool::new(false));
        let devices = Arc::new(Mutex::new(devices));
        let log = Arc::new(Mutex::new(Vec::new()));
        let shared = Shared { devices: devices.clone(), stats: stats.clone(), log: log.clone(), faults, load_controls: AtomicUsize::new(0) };
        let st = stop.clone();
        let thread = std::thread::spawn(move || run(socket, shared, st));
        Ok(Simulator { port, stats, devices, log, stop, thread: Some(thread) })
    }

    /// Aktueller Speicherinhalt eines Geraets.
    pub fn memory(&self, address: u16) -> Option<BTreeMap<u32, Vec<u8>>> {
        self.devices.lock().unwrap().iter().find(|d| d.address == address).map(|d| d.memory.clone())
    }

    /// Adresse fuer `Tunnel::connect`.
    pub fn gateway(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    /// Laeuft, bis der Prozess endet (fuer die Kommandozeile).
    pub fn wait(mut self) {
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Simulator {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Shared {
    devices: Arc<Mutex<Vec<SimDevice>>>,
    stats: Arc<Stats>,
    log: Arc<Mutex<Vec<String>>>,
    faults: Faults,
    load_controls: AtomicUsize,
}

fn run(socket: UdpSocket, shared: Shared, stop: Arc<AtomicBool>) {
    let local = match socket.local_addr() {
        Ok(SocketAddr::V4(a)) => hpai(a),
        _ => return,
    };
    let channel = 0x51u8;
    let mut client: Option<SocketAddr> = None;
    let mut out_seq = 0u8;
    let mut in_seq = 0u8;
    let mut links: HashMap<u16, Link> = HashMap::new();
    let mut answers = 0usize;
    let mut buf = [0u8; 1024];
    while !stop.load(Ordering::Relaxed) {
        let Ok((n, from)) = socket.recv_from(&mut buf) else { continue };
        let Ok((service, body)) = parse(&buf[..n]) else { continue };
        let send = |service: u16, body: &[u8]| {
            let _ = socket.send_to(&frame(service, body), from);
        };
        match service {
            knxip::CONNECT_REQUEST => {
                client = Some(from);
                out_seq = 0;
                in_seq = 0;
                links.clear();
                let mut b = vec![channel, 0x00];
                b.extend(local);
                b.extend([0x04, 0x04, (TUNNEL_ADDRESS >> 8) as u8, TUNNEL_ADDRESS as u8]);
                send(knxip::CONNECT_RESPONSE, &b);
            }
            knxip::CONNECTIONSTATE_REQUEST => send(knxip::CONNECTIONSTATE_RESPONSE, &[channel, if client.is_some() { 0x00 } else { 0x21 }]),
            knxip::DISCONNECT_REQUEST => {
                client = None;
                send(knxip::DISCONNECT_RESPONSE, &[channel, 0x00]);
            }
            knxip::TUNNELING_REQUEST if client == Some(from) && body.len() > 4 && body[1] == channel => {
                let seq = body[2];
                send(knxip::TUNNELING_ACK, &[0x04, channel, seq, 0x00]);
                if seq != in_seq {
                    continue;
                }
                in_seq = in_seq.wrapping_add(1);
                let Some(req) = LData::decode(&body[4..]).filter(|f| f.code == L_DATA_REQ) else { continue };
                let mut tunnel = |cemi: Vec<u8>| {
                    let mut b = vec![0x04, channel, out_seq, 0x00];
                    b.extend(cemi);
                    out_seq = out_seq.wrapping_add(1);
                    let _ = socket.send_to(&frame(knxip::TUNNELING_REQUEST, &b), from);
                };
                let mut devices = shared.devices.lock().unwrap();
                let device = devices.iter_mut().find(|d| d.address == req.dst).filter(|_| req.individual());
                // Bestaetigung: mit Fehler, wenn unter der Adresse niemand quittiert.
                let mut con = req.clone();
                con.code = L_DATA_CON;
                con.src = TUNNEL_ADDRESS;
                if device.is_none() {
                    con.ctrl1 |= CTRL1_ERROR;
                }
                tunnel(con.encode());
                let Some(device) = device else { continue };
                let address = device.address;
                let from_device = |tpdu: Vec<u8>| LData { code: L_DATA_IND, ctrl1: 0xB0, ctrl2: 0x60, src: address, dst: TUNNEL_ADDRESS, tpdu }.encode();
                let link = links.entry(address).or_insert(Link { connected: false, tx: 0, rx: 0, last: None });
                let t = req.tpdu[0];
                if t == 0x80 {
                    *link = Link { connected: true, tx: 0, rx: 0, last: None };
                    shared.stats.connects.fetch_add(1, Ordering::Relaxed);
                } else if t == 0x81 {
                    link.connected = false;
                    shared.stats.disconnects.fetch_add(1, Ordering::Relaxed);
                } else if t & 0xC0 == 0x40 && link.connected {
                    let seq = (t >> 2) & 0x0F;
                    let mut apdu = req.tpdu.clone();
                    apdu[0] &= 0x03;
                    if apdu == [0x03, 0x80] {
                        // Neustart: Das Geraet antwortet nicht mehr, die Verbindung ist weg.
                        link.connected = false;
                        shared.stats.writes.fetch_add(1, Ordering::Relaxed);
                        shared.stats.restarts.fetch_add(1, Ordering::Relaxed);
                        shared.log.lock().unwrap().push("Restart".into());
                    } else if seq == link.rx {
                        tunnel(from_device(vec![0xC2 | (seq << 2)]));
                        link.rx = (link.rx + 1) & 0x0F;
                        shared.stats.requests.fetch_add(1, Ordering::Relaxed);
                        link.last = None;
                        if let Some(mut answer) = respond(device, &apdu, &shared) {
                            answer[0] |= 0x40 | (link.tx << 2);
                            link.tx = (link.tx + 1) & 0x0F;
                            link.last = Some(answer.clone());
                            answers += 1;
                            if shared.faults.drop_every == 0 || answers % shared.faults.drop_every != 0 {
                                tunnel(from_device(answer));
                            }
                        }
                    } else if seq == link.rx.wrapping_sub(1) & 0x0F {
                        // Wiederholte Anfrage: Die Antwort kam beim Gegenueber nicht an. Ein echtes
                        // Geraet wiederholt sie von sich aus; hier loest die Wiederholung das aus.
                        tunnel(from_device(vec![0xC2 | (seq << 2)]));
                        if let Some(last) = link.last.clone() {
                            tunnel(from_device(last));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// Reaktion eines Geraets auf eine Anfrage der Anwendungsschicht (erstes Byte ohne Transportbits).
/// `None`: Der Dienst hat keine Antwort (Speicher schreiben) oder ist unbekannt.
fn respond(device: &mut SimDevice, apdu: &[u8], shared: &Shared) -> Option<Vec<u8>> {
    let stats = &shared.stats;
    match apdu {
        // Geraetebeschreibung Typ 0
        [0x03, 0x00] => Some(vec![0x03, 0x40, (device.descriptor >> 8) as u8, device.descriptor as u8]),
        // Property lesen
        [0x03, 0xD5, object, property, count_start, start_low] => {
            let mut out = vec![0x03, 0xD6, *object, *property];
            let first = count_start & 0x0F == 0 && *start_low == 1 && count_start >> 4 == 1;
            let value = if *property == 5 && (1..=4).contains(object) {
                Some(vec![device.load_state(*object)])
            } else {
                device.properties.get(&(*object, *property)).cloned()
            };
            match value.filter(|_| first) {
                Some(value) => {
                    out.extend([*count_start, *start_low]);
                    out.extend(value);
                }
                None => out.extend([count_start & 0x0F, *start_low]),
            }
            Some(out)
        }
        // Speicher lesen
        [0x02, n, high, low] if n & 0xC0 == 0 => {
            let address = u32::from(u16::from_be_bytes([*high, *low]));
            let mut out = vec![0x02, 0x40, *high, *low];
            if let Some(data) = device.read(address, *n as usize) {
                out[1] |= *n;
                out.extend(data);
            }
            Some(out)
        }
        // Zugriff anmelden: Der Standardschluessel bekommt die hoechste Stufe (0), jeder andere die niedrigste.
        [0x03, 0xD1, 0x00, key @ ..] if key.len() == 4 => {
            shared.log.lock().unwrap().push("Authorize".into());
            Some(vec![0x03, 0xD2, if key == [0xFF; 4] { 0 } else { 15 }])
        }
        // Property schreiben: nur die Ladesteuerung der Ladezustandsmaschinen.
        [0x03, 0xD7, object, property, 0x10, 0x01, data @ ..] => {
            stats.writes.fetch_add(1, Ordering::Relaxed);
            shared.log.lock().unwrap().push(format!("LSM obj{object} <- {}", hex(data)));
            if *property != 5 || data.len() != 10 || !(1..=4).contains(object) {
                return Some(vec![0x03, 0xD6, *object, *property, 0x00, 0x01]);
            }
            let n = shared.load_controls.fetch_add(1, Ordering::Relaxed) + 1;
            let state = if shared.faults.load_error_at == n {
                device.load_states.insert(*object, 3);
                3
            } else {
                device.load_control(*object, data)
            };
            Some(vec![0x03, 0xD6, *object, *property, 0x10, 0x01, state])
        }
        // Speicher schreiben: quittiert, ohne Antworttelegramm.
        [0x02, n, high, low, data @ ..] if n & 0xC0 == 0x80 && data.len() == (n & 0x3F) as usize => {
            let address = u32::from(u16::from_be_bytes([*high, *low]));
            stats.writes.fetch_add(1, Ordering::Relaxed);
            shared.log.lock().unwrap().push(format!("MemoryWrite 0x{address:04X} ({} B)", data.len()));
            if !shared.faults.lose_writes && !device.write(address, data) {
                stats.refused.fetch_add(1, Ordering::Relaxed);
            }
            None
        }
        _ => {
            // Unbekannter Dienst: nicht ausfuehren, aber als Schreibversuch zaehlen.
            stats.writes.fetch_add(1, Ordering::Relaxed);
            shared.log.lock().unwrap().push(format!("unbekannt: {}", hex(apdu)));
            None
        }
    }
}

//! Die Busanbindung gegen eine nachgebildete Schnittstelle: Verbindungsaufbau, die drei
//! Lesedienste, Wiederholungen bei Verlust und klare Fehler.

use std::sync::atomic::Ordering;
use std::time::Duration;

use twistedgreen_bus::sim::{Faults, SimDevice, Simulator, TUNNEL_ADDRESS};
use twistedgreen_bus::transport::Connection;
use twistedgreen_bus::tunnel::Tunnel;

fn device() -> SimDevice {
    let mut d = SimDevice { address: 0x1109, descriptor: 0x0705, ..Default::default() };
    d.properties.insert((0, 12), vec![0x00, 0x83]);
    d.properties.insert((3, 13), vec![0x00, 0x83, 0x00, 0x30, 0x20]);
    d.memory.insert(0x4000, (0..513u32).map(|i| (i * 7 + 3) as u8).collect());
    d
}

#[test]
fn geraet_lesen() {
    let sim = Simulator::start(0, vec![device()], Faults::default()).unwrap();
    let mut tunnel = Tunnel::connect(&sim.gateway()).unwrap();
    assert_eq!(tunnel.address, TUNNEL_ADDRESS);
    let mut c = Connection::open(&mut tunnel, 0x1109).unwrap();
    c.gap = Duration::ZERO;
    assert_eq!(c.device_descriptor().unwrap(), 0x0705);
    assert_eq!(c.property(0, 12, 1, 1).unwrap(), [0x00, 0x83]);
    assert_eq!(c.property(3, 13, 1, 1).unwrap(), [0x00, 0x83, 0x00, 0x30, 0x20]);
    assert!(c.property(0, 99, 1, 1).unwrap_err().contains("gibt es nicht"));

    // Speicher ueber viele Stuecke und ueber den Ueberlauf der Folgenummern (16) hinweg.
    let mut steps = Vec::new();
    let data = c.memory(0x4000, 513, |n| steps.push(n)).unwrap();
    assert_eq!(data, device().memory[&0x4000]);
    assert_eq!(steps.len(), 43);
    assert_eq!(steps.last(), Some(&513));
    assert_eq!(c.repeats, 0);
    // Ein Bereich, den es nicht gibt.
    assert!(c.memory(0x9000, 4, |_| {}).unwrap_err().contains("verweigert"));
    c.close();
    drop(tunnel);
    assert_eq!(sim.stats.writes.load(Ordering::Relaxed), 0);
    assert_eq!(sim.stats.connects.load(Ordering::Relaxed), 1);
    assert_eq!(sim.stats.disconnects.load(Ordering::Relaxed), 1);
    assert_eq!(sim.stats.requests.load(Ordering::Relaxed), 4 + 43 + 1);
}

#[test]
fn verlorene_antworten_werden_wiederholt() {
    let sim = Simulator::start(0, vec![device()], Faults { drop_every: 5, ..Default::default() }).unwrap();
    let mut tunnel = Tunnel::connect(&sim.gateway()).unwrap();
    let mut c = Connection::open(&mut tunnel, 0x1109).unwrap();
    c.gap = Duration::ZERO;
    c.timeout = Duration::from_millis(150);
    let data = c.memory(0x4000, 240, |_| {}).unwrap();
    assert_eq!(data, device().memory[&0x4000][..240]);
    assert_eq!(c.repeats, 4, "jede fuenfte von 20 Antworten ging verloren");
    // Das Geraet hat jede Anfrage nur einmal ausgefuehrt.
    assert_eq!(sim.stats.requests.load(Ordering::Relaxed), 20);
}

#[test]
fn geraet_das_es_nicht_gibt() {
    let sim = Simulator::start(0, vec![device()], Faults::default()).unwrap();
    let mut tunnel = Tunnel::connect(&sim.gateway()).unwrap();
    let error = Connection::open(&mut tunnel, 0x1163).err().unwrap();
    assert!(error.contains("1.1.99") && error.contains("antwortet nicht"), "{error}");
    // Der Tunnel bleibt benutzbar.
    let mut c = Connection::open(&mut tunnel, 0x1109).unwrap();
    assert_eq!(c.device_descriptor().unwrap(), 0x0705);
}

#[test]
fn schnittstelle_die_es_nicht_gibt() {
    // Ein Port dieses Rechners, auf dem niemand hoert.
    let free = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let started = std::time::Instant::now();
    let error = Tunnel::connect(&format!("127.0.0.1:{free}")).err().unwrap();
    assert!(error.contains("antwortet nicht"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(7));
    assert!(Tunnel::connect("keine adresse").is_err());
}

#[test]
fn adressen() {
    assert_eq!(twistedgreen_bus::parse_address("1.1.9").unwrap(), 0x1109);
    assert_eq!(twistedgreen_bus::address_text(0x11FA), "1.1.250");
    for bad in ["1.1", "16.1.1", "1.1.256", "a.b.c", ""] {
        assert!(twistedgreen_bus::parse_address(bad).is_err(), "{bad}");
    }
}

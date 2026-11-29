//! Schreibende Dienste gegen ein nachgebildetes Geraet: nur mit Erlaubnis fuer genau dieses
//! Geraet, und in der Reihenfolge, die ein Geraet verlangt.

use std::sync::atomic::Ordering;
use std::time::Duration;

use twistedgreen_bus::sim::{Faults, SimDevice, Simulator};
use twistedgreen_bus::transport::Connection;
use twistedgreen_bus::tunnel::Tunnel;
use twistedgreen_bus::write::{WritePermit, Writer};

fn device() -> SimDevice {
    let mut d = SimDevice { address: 0x110A, descriptor: 0x0701, ..Default::default() };
    d.memory.insert(0x4000, vec![0xEE; 64]);
    d
}

#[test]
fn erlaubnis_gilt_nur_fuer_das_bestaetigte_geraet() {
    assert!(WritePermit::new(0x110A, "1.1.10").is_ok());
    assert!(WritePermit::new(0x110A, " 1.1.10 ").is_ok());
    for wrong in ["1.1.9", "", "1.1.1", "ja", "1.1.100"] {
        assert!(WritePermit::new(0x110A, wrong).is_err(), "{wrong:?}");
    }
    // Eine Erlaubnis fuer ein anderes Geraet oeffnet diese Verbindung nicht.
    let sim = Simulator::start(0, vec![device()], Faults::default()).unwrap();
    let mut tunnel = Tunnel::connect(&sim.gateway()).unwrap();
    let mut c = Connection::open(&mut tunnel, 0x110A).unwrap();
    let other = WritePermit::new(0x1109, "1.1.9").unwrap();
    assert!(Writer::new(&mut c, &other).err().unwrap().contains("1.1.9"));
    drop(c);
    drop(tunnel);
    assert_eq!(sim.stats.writes.load(Ordering::Relaxed), 0);
}

#[test]
fn laden_in_der_richtigen_reihenfolge() {
    let sim = Simulator::start(0, vec![device()], Faults::default()).unwrap();
    let mut tunnel = Tunnel::connect(&sim.gateway()).unwrap();
    let mut c = Connection::open(&mut tunnel, 0x110A).unwrap();
    c.gap = Duration::ZERO;
    let permit = WritePermit::new(0x110A, "1.1.10").unwrap();
    let mut w = Writer::new(&mut c, &permit).unwrap();
    assert_eq!(w.authorize(0xFFFF_FFFF).unwrap(), 0);
    assert_eq!(w.connection().property(1, 5, 1, 1).unwrap(), [1], "anfangs geladen");

    // Schreiben, bevor der Bereich angemeldet ist: Das Geraet nimmt es nicht an.
    w.memory_write(0x4000, &[1, 2, 3], |_| {}).unwrap();
    // Speicher schreiben ist unbestaetigt: Das Geraet verarbeitet es nebenher (unter Windows spuerbar spaeter).
    let until = std::time::Instant::now() + Duration::from_secs(2);
    while sim.stats.refused.load(Ordering::Relaxed) == 0 && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(sim.stats.refused.load(Ordering::Relaxed), 1);
    assert_eq!(sim.memory(0x110A).unwrap()[&0x4000][..3], [0xEE; 3]);

    let event = |code: u8| {
        let mut d = [0u8; 10];
        d[0] = code;
        d
    };
    assert_eq!(w.property_write(1, 5, &event(4)).unwrap(), [0], "entladen");
    assert_eq!(w.property_write(1, 5, &event(1)).unwrap(), [2], "wird geladen");
    assert_eq!(w.property_write(1, 5, &[3, 0, 0x40, 0x00, 0x00, 0x40, 0xFF, 3, 0x80, 0]).unwrap(), [2]);
    let data: Vec<u8> = (0..30).collect();
    let mut steps = Vec::new();
    w.memory_write(0x4002, &data, |n| steps.push(n)).unwrap();
    assert_eq!(steps, [12, 24, 30]);
    assert_eq!(w.property_write(1, 5, &event(2)).unwrap(), [1], "geladen");
    // Eine Anweisung, die im Zustand "geladen" nicht geht, endet im Fehlerzustand.
    assert_eq!(w.property_write(2, 5, &event(2)).unwrap(), [3]);
    assert!(w.property_write(1, 5, &[0u8; 11]).is_err());
    w.restart().unwrap();
    // Nach dem Neustart ist die Verbindung beendet.
    assert!(c.device_descriptor().is_err());
    drop(c);
    drop(tunnel);

    let memory = sim.memory(0x110A).unwrap();
    assert_eq!(memory[&0x4000][..2], [0xEE, 0xEE]);
    assert_eq!(memory[&0x4000][2..32], data[..]);
    assert_eq!(memory[&0x4000][32..], [0xEE; 32]);
    assert_eq!(sim.stats.refused.load(Ordering::Relaxed), 1);
    assert_eq!(sim.stats.restarts.load(Ordering::Relaxed), 1);
    let log = sim.log.lock().unwrap().clone();
    assert_eq!(log[0], "Authorize");
    assert_eq!(log[2], "LSM obj1 <- 04 00 00 00 00 00 00 00 00 00");
    assert_eq!(log.last().map(String::as_str), Some("Restart"));
}

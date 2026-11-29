//! Hoert den Bus mit und zeigt Gruppentelegramme an. Sendet selbst nichts (nur die Verbindung zur
//! Schnittstelle mit ihren Quittungen).
//!
//! `cargo run --release -p twistedgreen-bus --example mithoeren -- <Schnittstelle> <Sekunden> [Gruppenadresse …]`
//! Ohne Gruppenadressen werden alle Gruppentelegramme gezeigt.

use std::time::{Duration, Instant};

use twistedgreen_bus::cemi::{LData, L_DATA_IND};
use twistedgreen_bus::tunnel::Tunnel;

fn ga_text(ga: u16) -> String {
    format!("{}/{}/{}", ga >> 11, (ga >> 8) & 7, ga & 0xFF)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let gateway = args.first().ok_or("Schnittstelle fehlt")?;
    let seconds: u64 = args.get(1).and_then(|s| s.parse().ok()).ok_or("Dauer in Sekunden fehlt")?;
    let filter: Vec<String> = args[2..].to_vec();
    let mut tunnel = Tunnel::connect(gateway)?;
    eprintln!("Hoere {seconds} s mit ...");
    let start = Instant::now();
    let end = start + Duration::from_secs(seconds);
    while Instant::now() < end {
        let Some(frame) = tunnel.receive(Duration::from_millis(500))? else { continue };
        let Some(t) = LData::decode(&frame) else { continue };
        if t.code != L_DATA_IND || t.individual() || t.tpdu.len() < 2 {
            continue;
        }
        let ga = ga_text(t.dst);
        if !filter.is_empty() && !filter.contains(&ga) {
            continue;
        }
        let apci = ((t.tpdu[0] as u16 & 0x03) << 8) | t.tpdu[1] as u16;
        let (kind, data): (&str, Vec<u8>) = match apci & 0x3C0 {
            0x000 => ("lesen", vec![]),
            0x040 => ("antwort", if t.tpdu.len() > 2 { t.tpdu[2..].to_vec() } else { vec![t.tpdu[1] & 0x3F] }),
            0x080 => ("schreiben", if t.tpdu.len() > 2 { t.tpdu[2..].to_vec() } else { vec![t.tpdu[1] & 0x3F] }),
            _ => ("anderes", t.tpdu.clone()),
        };
        let hex: Vec<String> = data.iter().map(|b| format!("{b:02X}")).collect();
        let pct = if data.len() == 1 && t.tpdu.len() > 2 { format!(" ({:.0} %)", data[0] as f64 * 100.0 / 255.0) } else { String::new() };
        println!(
            "{:7.1} s  {:>8} -> {:<9} {:<9} {}{}",
            start.elapsed().as_secs_f64(),
            twistedgreen_bus::address_text(t.src),
            ga,
            kind,
            hex.join(" "),
            pct
        );
    }
    Ok(())
}

//! Programmieren ueber die Sitzung mit dem selbst geschriebenen Testkatalog
//! (`crates/kern/tests/daten/testkatalog`) gegen ein nachgebildetes Geraet: Freigabe und
//! Bestaetigung, Probelauf, Ausfuehren, Nachkontrolle. Laeuft ohne private Daten, auch in der CI.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use twistedgreen_api::{Session, Sources};
use twistedgreen_bus::sim::{Faults, Simulator};
use twistedgreen_kern::build::build_image;
use twistedgreen_kern::eval::{Values, evaluate};
use twistedgreen_kern::library::Library;

const APP: &str = "M-7FFE_A-0001-10-0000";

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// Ordner mit dem Testkatalog als `.knxprod` und einem Abbild des Testgeraets 1.1.12 im
/// Auslieferungszustand (Vorgabewerte, keine Verknuepfungen).
fn setup(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("twistedgreen-testgeraet-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let dumps = dir.join("abbilder");
    std::fs::create_dir_all(&dumps).unwrap();

    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kern/tests/daten/testkatalog");
    let catalog = dir.join("testkatalog.knxprod");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&catalog).unwrap());
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for file in ["knx_master.xml".to_string(), format!("M-7FFE/{APP}.xml")] {
        zip.start_file(file.as_str(), options).unwrap();
        zip.write_all(&std::fs::read(src.join(&file)).unwrap()).unwrap();
    }
    zip.finish().unwrap();

    let lib = Library::scan(std::slice::from_ref(&catalog)).unwrap();
    let (app, master) = (lib.load_app(APP).unwrap(), lib.load_master().unwrap());
    let values = Values::defaults(&app).unwrap();
    let ev = evaluate(&app, &values).unwrap();
    let built = build_image(&app, &master, &values, &ev, 0x110C, &BTreeMap::new(), None).unwrap();
    let segments: serde_json::Map<String, serde_json::Value> =
        built.memory.segments.iter().map(|(a, d)| (format!("{a:04x}"), serde_json::Value::String(hex(d)))).collect();
    let dump = serde_json::json!({
        "pa": "1.1.12",
        "time": "2026-12-05T10:00:00",
        "mask": "0705",
        "hersteller": "7ffe",
        "seriennummer": "7ffe00000001",
        "hardware_typ": "000000000001",
        "programm_version": "7ffe000110",
        "app": APP,
        "segments": segments,
    });
    std::fs::write(dumps.join("1.1.12_20261205_100000.json"), serde_json::to_string_pretty(&dump).unwrap()).unwrap();
    (dir, catalog)
}

fn session(dir: &Path, catalog: &Path) -> Session {
    let mut s = Session::new(Sources { catalogs: vec![catalog.to_path_buf()], dumps: Some(dir.join("abbilder")), ..Default::default() });
    s.bus_gap = Duration::ZERO;
    s.project_new("Probe");
    assert_eq!(s.project_apply_images().unwrap(), 1);
    s
}

fn device_id(s: &Session) -> String {
    let overview = s.project_overview().unwrap();
    overview.areas.iter().flat_map(|a| &a.lines).flat_map(|l| &l.devices).find(|d| d.address.as_deref() == Some("1.1.12")).unwrap().id.clone()
}

fn ref_id(s: &mut Session, id: &str, label: &str) -> String {
    fn find(node: &serde_json::Value, label: &str) -> Option<String> {
        if node["kind"] == "param" && node["label"] == label {
            return node["id"].as_str().map(str::to_string);
        }
        node["children"].as_array()?.iter().find_map(|c| find(c, label))
    }
    let view = s.project_device(id).unwrap();
    view.parameters.iter().filter_map(|n| serde_json::to_value(n).ok()).find_map(|v| find(&v, label)).unwrap_or_else(|| panic!("{label} fehlt"))
}

#[test]
fn testgeraet_programmieren() {
    let (dir, catalog) = setup("programmieren");
    let mut s = session(&dir, &catalog);
    let sim = Simulator::start(0, s.sim_devices().unwrap(), Faults::default()).unwrap();
    let mut sources = s.sources().clone();
    sources.gateway = Some(sim.gateway());
    s.set_sources(sources);
    let id = device_id(&s);
    assert!(s.project_compare(&id).unwrap().changes.is_empty(), "Projekt und Abbild sollten anfangs gleich sein");

    // Aenderung im Projekt: Verzoegerung Kanal A 30 -> 60.
    let r = ref_id(&mut s, &id, "Verzögerung Kanal A");
    s.project_set_parameter(&id, &r, "60").unwrap();
    assert_eq!(s.project_compare(&id).unwrap().changed_bytes, 1);

    // Nicht freigegeben, falsche Bestaetigung: Es geht nicht einmal eine Leseanfrage hinaus.
    assert!(s.project_program(&id, "1.1.12", false).unwrap_err().contains("nicht freigegeben"));
    s.programming = true;
    for wrong in ["", "1.1.13", "ja"] {
        assert!(s.project_program(&id, wrong, false).unwrap_err().contains("nicht bestätigt"), "{wrong:?}");
    }
    assert_eq!(sim.stats.requests.load(Ordering::Relaxed), 0);

    // Probelauf: ein Byte, ohne den Bus zu beruehren.
    let plan = s.project_program_plan(&id, false).unwrap();
    assert_eq!((plan.bytes, plan.changes), (1, 1));
    assert_eq!(s.project_program_plan(&id, true).unwrap().bytes, 96);
    assert_eq!(sim.stats.requests.load(Ordering::Relaxed), 0);

    // Programmieren: genau das Byte, Nachkontrolle bestanden, nichts ausserhalb angemeldeter Bereiche.
    let (result, view) = s.project_program(&id, "1.1.12", false).unwrap();
    assert!(result.verified, "{:?}", result.notes);
    assert_eq!(result.bytes, 1);
    assert!(!view.modified);
    assert!(s.project_compare(&id).unwrap().changes.is_empty());
    assert_eq!(sim.memory(0x110C).unwrap()[&0x4400][17], 60);
    assert_eq!(sim.stats.refused.load(Ordering::Relaxed), 0);
    assert_eq!(sim.stats.restarts.load(Ordering::Relaxed), 1);

    // Noch einmal: nichts zu tun, kein Schreibzugriff.
    let writes = sim.stats.writes.load(Ordering::Relaxed);
    let (again, _) = s.project_program(&id, "1.1.12", false).unwrap();
    assert!(again.verified && again.bytes == 0);
    assert_eq!(sim.stats.writes.load(Ordering::Relaxed), writes);

    drop(sim);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn falsches_geraet_wird_nicht_programmiert() {
    let (dir, catalog) = setup("falsch");
    let mut s = session(&dir, &catalog);
    // Am Bus antwortet unter 1.1.12 ein Geraet mit anderem Hardware-Typ, als die Ladeprozedur erwartet.
    let mut devices = s.sim_devices().unwrap();
    for d in &mut devices {
        d.properties.insert((0, 78), vec![0, 0, 0, 0, 0, 2]);
    }
    let sim = Simulator::start(0, devices, Faults::default()).unwrap();
    let mut sources = s.sources().clone();
    sources.gateway = Some(sim.gateway());
    s.set_sources(sources);
    let id = device_id(&s);
    let r = ref_id(&mut s, &id, "Verzögerung Kanal A");
    s.project_set_parameter(&id, &r, "60").unwrap();
    s.programming = true;

    let before = sim.memory(0x110C).unwrap();
    let e = s.project_program(&id, "1.1.12", false).unwrap_err();
    assert!(e.contains("nicht das erwartete Gerät") && e.contains("nichts geschrieben"), "{e}");
    assert_eq!(sim.memory(0x110C).unwrap(), before, "der Speicher eines falschen Geraets bleibt unberuehrt");
    drop(sim);
    std::fs::remove_dir_all(&dir).unwrap();
}

//! Geraete ueber den Bus einlesen, gegen eine nachgebildete Schnittstelle: Das neue Abbild muss
//! dem Geraet entsprechen, der Abgleich darauf aufbauen, und nichts darf geschrieben werden.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use twistedgreen_api::{Session, Sources};
use twistedgreen_bus::sim::{Faults, Simulator};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Die Abbilder der Testgrundlage: die in der Schalterdatei verzeichneten. Was der Benutzer
/// spaeter dazuliest, gehoert nicht dazu und darf die Tests nicht veraendern.
fn baseline() -> Vec<String> {
    let text = std::fs::read_to_string(root().join("crates/kern/tests/daten/ets_schalter.json")).unwrap();
    serde_json::from_str::<serde_json::Value>(&text).unwrap().as_object().unwrap().keys().cloned().collect()
}

/// Sitzung mit einer Kopie einiger Abbilder in einem eigenen Ordner: Das Einlesen legt dort neue
/// Dateien ab, der echte Abbildordner bleibt unberuehrt.
fn session(name: &str, devices: &[&str]) -> (Session, PathBuf) {
    let r = root();
    if !r.join("backups").exists() {
        panic!("private Testdaten fehlen (backups/); sie liegen nicht im Repo, siehe README › Tests");
    }
    let dir = std::env::temp_dir().join(format!("twistedgreen-bus-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let known = baseline();
    for entry in std::fs::read_dir(r.join("backups")).unwrap().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if known.contains(&file) && devices.iter().any(|d| file.starts_with(&format!("{d}_"))) {
            std::fs::copy(entry.path(), dir.join(&file)).unwrap();
        }
    }
    let mut catalogs: Vec<PathBuf> =
        std::fs::read_dir(r.join("produktkatalog")).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    catalogs.push(r.join("Smarthome_V2.knxproj"));
    let s = Session::new(Sources {
        catalogs,
        dumps: Some(dir.clone()),
        switches: Some(r.join("crates/kern/tests/daten/ets_schalter.json")),
        project: None,
        gateway: None,
    });
    (s, dir)
}

fn device_id(s: &mut Session, address: &str) -> String {
    let overview = s.project_overview().unwrap();
    overview.areas.iter().flat_map(|a| &a.lines).flat_map(|l| &l.devices).find(|d| d.address.as_deref() == Some(address)).unwrap().id.clone()
}

fn segments(path: &Path) -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(path).unwrap()).unwrap()["segments"].clone()
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn geraet_einlesen_und_abgleichen() {
    let (mut s, dir) = session("abgleich", &["1.1.7", "1.1.10"]);
    s.project_new("Probe");
    assert_eq!(s.project_apply_images().unwrap(), 2);
    let id = device_id(&mut s, "1.1.7");
    let before = s.project_device(&id).unwrap();
    let original = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("1.1.7_")).unwrap();

    // Ohne eingestellte Schnittstelle geht nichts.
    assert!(s.project_bus_read(&id).unwrap_err().contains("keine KNX-Schnittstelle"));

    let sim = Simulator::start(0, s.sim_devices().unwrap(), Faults::default()).unwrap();
    let mut sources = s.sources().clone();
    sources.gateway = Some(sim.gateway());
    s.set_sources(sources);

    // Im Projekt etwas aendern, dann das Geraet einlesen: Das Projekt bleibt, der Abgleich zeigt die Abweichung.
    let manual = before
        .parameters
        .iter()
        .flat_map(|n| serde_json::to_value(n).ok())
        .find_map(|v| find_param(&v, "Handbedienung Gerät"))
        .expect("Parameter fehlt");
    s.project_set_parameter(&id, manual["id"].as_str().unwrap(), "2").unwrap();
    let diff_before = s.project_compare(&id).unwrap();
    assert!(!diff_before.changes.is_empty());

    let (read, view) = s.project_bus_read(&id).unwrap();
    assert_eq!(read.address, "1.1.7");
    assert_eq!(read.mask, "MV-0705");
    assert_eq!(read.repeats, 0);
    assert!(read.notes.is_empty(), "{:?}", read.notes);
    assert!(view.modified && view.read_from_device);
    assert_ne!(Some(read.file.as_str()), original.file_name().and_then(|n| n.to_str()));
    let fresh = dir.join(&read.file);
    // Das neue Abbild enthaelt genau die dauerhaften Bereiche, bytegleich mit dem Geraet.
    let (new, old) = (segments(&fresh), segments(&original));
    let new = new.as_object().unwrap();
    assert!(new.len() >= 3);
    assert_eq!(read.bytes, new.values().map(|v| v.as_str().unwrap().len() / 2).sum::<usize>());
    for (address, data) in new {
        assert_eq!(data, &old[address], "Segment {address}");
    }
    // Der Abgleich bezieht sich jetzt auf das neue Abbild und zeigt dieselbe Abweichung.
    let diff_after = s.project_compare(&id).unwrap();
    assert_eq!(diff_after.source.as_deref(), Some(read.file.as_str()));
    assert_eq!(serde_json::to_value(&diff_after.changes).unwrap(), serde_json::to_value(&diff_before.changes).unwrap());

    // Stand des Geraets ins Projekt uebernehmen: Es zaehlt das neue Abbild. Die Werte ohne Speicher
    // kennt die Schalterdatei dafuer nicht; sie kommen aus dem Projekt. Ergebnis: die Ansicht von vorher.
    s.project_apply_images().unwrap();
    let after = s.project_device(&id).unwrap();
    assert!(!after.modified);
    assert_eq!(serde_json::to_value(&after.parameters).unwrap(), serde_json::to_value(&before.parameters).unwrap());
    assert_eq!(serde_json::to_value(&after.objects).unwrap(), serde_json::to_value(&before.objects).unwrap());
    assert!(s.project_compare(&id).unwrap().changes.is_empty());

    // Ein Geraet, das nicht am Bus haengt.
    let error = s.bus_read("1.1.99", &mut |_, _| {}).unwrap_err();
    assert!(error.contains("antwortet nicht"), "{error}");

    assert_eq!(sim.stats.writes.load(Ordering::Relaxed), 0, "es darf nichts geschrieben werden");
    drop(sim);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Sucht in der Ansicht (als JSON) den Parameter mit dieser Bezeichnung.
fn find_param(node: &serde_json::Value, label: &str) -> Option<serde_json::Value> {
    if node["kind"] == "param" && node["label"] == label {
        return Some(node.clone());
    }
    node["children"].as_array()?.iter().find_map(|c| find_param(c, label))
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn nachgebildete_geraete_entsprechen_den_abbildern() {
    let (mut s, dir) = session("attrappe", &["1.1.9", "1.1.10", "1.1.12"]);
    let devices = s.sim_devices().unwrap();
    // Zwei Abbilder von 1.1.9: Es zaehlt das juengste.
    assert_eq!(devices.len(), 3);
    for d in &devices {
        assert!(d.descriptor == 0x0701 || d.descriptor == 0x0705);
        assert!(d.memory.len() >= 3);
        // Die Applikation steht dort, wo die Stammdaten sie fuer diese Maske nennen.
        assert!(d.properties.values().any(|v| v.len() == 5 && v[..2] == [0x00, 0x83]), "{:04X}: {:?}", d.address, d.properties);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

//! Projektmodell: Speichern und Laden, Import aus ETS-Projekten.

use std::path::{Path, PathBuf};

use twistedgreen_kern::ets::import_ets;
use twistedgreen_kern::project::{Device, Project};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn speichern_und_laden_ergibt_dasselbe_projekt() {
    let mut p = Project::new("Probe");
    let line = p.line_mut(1, 1);
    let mut d = Device { id: "D-1".into(), address: Some(7), name: "Aktor".into(), ..Default::default() };
    d.parameters.insert("M-0001_A-0001-01-0000_P-1_R-1".into(), "5".into());
    d.links.insert("M-0001_A-0001-01-0000_O-0_R-1".into(), vec![0x0901, 0x0A02]);
    line.devices.push(d);
    p.ensure_group_address(0x0901, Some("DPST-1-1")).unwrap();
    p.ensure_group_address(0x0A02, None).unwrap();
    assert!(p.check().is_empty(), "{:?}", p.check());
    assert_eq!(p.device_at(1, 1, 7).as_deref(), Some("D-1"));
    assert_eq!(p.next_device_id(), "D-2");
    assert_eq!(p.group_ranges[0].name, "Hauptgruppe 1");
    assert_eq!(p.group_ranges[0].ranges.len(), 2, "zwei Mittelgruppen");

    let file = std::env::temp_dir().join(format!("knx-projekt-test-{}.json", std::process::id()));
    p.save(&file).unwrap();
    let loaded = Project::load(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(p, loaded);
}

#[test]
fn unstimmigkeiten_werden_gemeldet() {
    let mut p = Project::new("Probe");
    for id in ["D-1", "D-2"] {
        let mut d = Device { id: id.into(), address: Some(3), ..Default::default() };
        d.links.insert("x".into(), vec![0x0801]);
        p.line_mut(1, 1).devices.push(d);
    }
    let notes = p.check();
    assert!(notes.iter().any(|n| n.contains("doppelt vergeben")), "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("1/0/1")), "{notes:?}");
}

#[test]
fn neueres_format_wird_abgelehnt() {
    let file = std::env::temp_dir().join(format!("knx-projekt-neu-{}.json", std::process::id()));
    std::fs::write(&file, r#"{"format":"knx-projekt","version":99,"name":"x"}"#).unwrap();
    let err = Project::load(&file).unwrap_err();
    std::fs::remove_file(&file).unwrap();
    assert!(err.contains("Formatversion 99"), "{err}");
}

/// Das ETS-Projekt im Repo muss sich vollstaendig einlesen lassen: nichts Unbekanntes, jede
/// Verknuepfung auf eine vorhandene Gruppenadresse, jedes Geraet mit Applikation.
#[test]
#[ignore = "braucht private Testdaten (Smarthome_V2.knxproj)"]
fn ets_projekt_wird_vollstaendig_uebernommen() {
    let file = root().join("Smarthome_V2.knxproj");
    assert!(file.exists(), "Smarthome_V2.knxproj fehlt (privat, siehe README › Tests)");
    let import = import_ets(&file).unwrap();
    let problems: Vec<_> = import.cx.problems.keys().collect();
    assert!(problems.is_empty(), "{problems:?}");
    let p = &import.project;
    assert_eq!(p.name, "Smarthome_V2");
    assert_eq!(p.devices().len(), 38);
    assert!(p.devices().iter().all(|d| d.device.application.is_some()));
    assert_eq!(p.group_addresses().len(), 217);
    assert!(p.group_addresses().iter().all(|g| !g.name.is_empty()));
    assert!(p.check().is_empty(), "{:?}", p.check());
    assert!(!p.spaces.is_empty());
    // Verknuepfungen und Parameterwerte sind angekommen und tragen volle Kennungen.
    let linked: usize = p.devices().iter().map(|d| d.device.links.len()).sum();
    let params: usize = p.devices().iter().map(|d| d.device.parameters.len()).sum();
    assert!(linked > 200 && params > 300, "{linked} Verknuepfungen, {params} Parameterwerte");
    assert!(p.devices().iter().flat_map(|d| d.device.parameters.keys()).all(|k| k.starts_with("M-")));
}

/// Auch fremde Beispielprojekte muessen sich lesen lassen.
#[test]
#[ignore = "braucht private Testdaten (ETS-Projekte in produktkatalog/)"]
fn fremde_ets_projekte_lassen_sich_lesen() {
    let mut files = vec![root().join("produktkatalog/BES_KNX_GW612110.knxproj")];
    for dir in ["Arcus-EDS", "Esylux"] {
        if let Ok(entries) = std::fs::read_dir(root().join("produktkatalog/hersteller").join(dir)) {
            files.extend(entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "knxproj")));
        }
    }
    files.retain(|f| f.exists());
    assert!(!files.is_empty(), "keine fremden ETS-Projekte in produktkatalog/ (privat, siehe README › Tests)");
    for f in &files {
        let import = import_ets(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let problems: Vec<_> = import.cx.problems.keys().collect();
        assert!(problems.is_empty(), "{}: {problems:?}", f.display());
        assert!(!import.project.devices().is_empty(), "{}: keine Geraete", f.display());
    }
}

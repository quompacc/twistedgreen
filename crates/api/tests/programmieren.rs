//! Programmieren gegen nachgebildete Geraete: Bestaetigung, Vorab-Check, Ausfuehren,
//! Nachkontrolle - und was bei Stoerungen geschieht.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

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

/// Sitzung mit einer Kopie ausgewaehlter Abbilder in einem eigenen Ordner.
fn session(name: &str, wanted: impl Fn(&str) -> bool) -> (Session, PathBuf) {
    let r = root();
    if !r.join("backups").exists() {
        panic!("private Testdaten fehlen (backups/); sie liegen nicht im Repo, siehe README › Tests");
    }
    let dir = std::env::temp_dir().join(format!("knx-prog-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let known = baseline();
    for entry in std::fs::read_dir(r.join("backups")).unwrap().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if known.contains(&file) && wanted(&file) {
            std::fs::copy(entry.path(), dir.join(&file)).unwrap();
        }
    }
    let mut catalogs: Vec<PathBuf> =
        std::fs::read_dir(r.join("produktkatalog")).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    catalogs.push(r.join("Smarthome_V2.knxproj"));
    let mut s = Session::new(Sources {
        catalogs,
        dumps: Some(dir.clone()),
        switches: Some(r.join("crates/kern/tests/daten/ets_schalter.json")),
        project: None,
        gateway: None,
    });
    s.bus_gap = Duration::ZERO;
    (s, dir)
}

fn use_gateway(s: &mut Session, sim: &Simulator) {
    let mut sources = s.sources().clone();
    sources.gateway = Some(sim.gateway());
    s.set_sources(sources);
}

fn device_id(s: &mut Session, address: &str) -> String {
    let overview = s.project_overview().unwrap();
    overview.areas.iter().flat_map(|a| &a.lines).flat_map(|l| &l.devices).find(|d| d.address.as_deref() == Some(address)).unwrap().id.clone()
}

fn find_param(node: &serde_json::Value, label: &str) -> Option<serde_json::Value> {
    if node["kind"] == "param" && node["label"] == label {
        return Some(node.clone());
    }
    node["children"].as_array()?.iter().find_map(|c| find_param(c, label))
}

/// Setzt einen Auswahlparameter ueber seine Bezeichnung auf die Moeglichkeit mit diesem Text.
fn choose(s: &mut Session, id: &str, label: &str, option: &str) {
    let view = s.project_device(id).unwrap();
    let p = view.parameters.iter().flat_map(|n| serde_json::to_value(n).ok()).find_map(|v| find_param(&v, label)).unwrap_or_else(|| panic!("{label} fehlt"));
    let at = p["options"].as_array().unwrap().iter().position(|o| o == option).unwrap_or_else(|| panic!("{option} fehlt"));
    s.project_set_parameter(id, p["id"].as_str().unwrap(), p["optionValues"][at].as_str().unwrap()).unwrap();
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn aenderungen_programmieren_und_nachkontrolle() {
    let (mut s, dir) = session("aenderung", |f| f.starts_with("1.1.9_20261127") || f.starts_with("1.1.10_"));
    s.project_new("Probe");
    s.project_apply_images().unwrap();
    let sim = Simulator::start(0, s.sim_devices().unwrap(), Faults::default()).unwrap();
    use_gateway(&mut s, &sim);
    let id = device_id(&mut s, "1.1.9");
    let writes = || sim.stats.writes.load(Ordering::Relaxed);

    // Aenderungen im Projekt: ein Parameter, und ein Eingang wird abgeschaltet (Tabellen aendern sich).
    choose(&mut s, &id, "Entprellzeit [ms]", "60 ms");
    choose(&mut s, &id, "Funktion Eingang A / B", "ausgeschaltet");
    let changes = s.project_compare(&id).unwrap().changes.len();
    assert!(changes >= 3);

    // Nicht freigegeben, falsche oder fehlende Bestaetigung: Es geht kein Schreibzugriff hinaus.
    assert!(s.project_program(&id, "1.1.9", false).unwrap_err().contains("nicht freigegeben"));
    s.programming = true;
    for wrong in ["", "1.1.10", "ja"] {
        assert!(s.project_program(&id, wrong, false).unwrap_err().contains("nicht bestätigt"), "{wrong:?}");
    }
    assert_eq!(sim.stats.requests.load(Ordering::Relaxed), 0, "ohne Bestaetigung darf nicht einmal gelesen werden");

    // Probelauf: der Plan, ohne den Bus zu beruehren.
    let plan = s.project_program_plan(&id, false).unwrap();
    assert_eq!(plan.changes, changes);
    assert!(plan.bytes > 0 && plan.bytes < 200, "{} Byte", plan.bytes);
    assert_eq!(plan.steps.first().map(String::as_str), Some("Verbindung zum Gerät aufbauen"));
    assert!(plan.steps.iter().any(|t| t.starts_with("Speicher schreiben 0x4")));
    assert_eq!(s.project_program_plan(&id, true).unwrap().bytes, 2310);
    assert_eq!(sim.stats.requests.load(Ordering::Relaxed), 0);

    // Programmieren.
    let (result, view) = s.project_program(&id, "1.1.9", false).unwrap();
    assert!(result.verified, "{:?}", result.notes);
    assert_eq!(result.bytes, plan.bytes);
    assert!(!view.modified);
    assert!(s.project_compare(&id).unwrap().changes.is_empty());
    assert_eq!(sim.stats.refused.load(Ordering::Relaxed), 0, "kein Schreiben ausserhalb angemeldeter Bereiche");
    assert_eq!(sim.stats.restarts.load(Ordering::Relaxed), 1);
    // Das Geraet hat genau die Folge von Ladeschritten bekommen, die auch die echte Programmierung
    // von 1.1.9 am 27.11. benutzt hat (sie haengt nur von der Applikation ab).
    let got: Vec<String> = sim.log.lock().unwrap().iter().filter(|l| l.starts_with("LSM")).cloned().collect();
    assert_eq!(got.len(), 17);
    if let Ok(real) = std::fs::read_to_string(root().join("plaene/1.1.9_download_20261127_051044.log")) {
        let real: Vec<String> = real.lines().filter_map(|l| l.split_once("  LSM").map(|(_, r)| format!("LSM{r}"))).collect();
        assert_eq!(got, real);
    }
    // Das Protokoll liegt im Abbildordner und endet mit dem Ergebnis.
    let log = std::fs::read_to_string(dir.join(result.log.as_ref().unwrap())).unwrap();
    assert!(log.contains("Vorab-Check: alle Ladezustandsmaschinen geladen"));
    assert!(log.trim_end().ends_with("ERGEBNIS: erfolgreich"), "{log}");
    // Das 1.1.10 daneben wurde nicht angefasst.
    let other = hex(serde_json::from_str::<serde_json::Value>(
        &std::fs::read_to_string(std::fs::read_dir(root().join("backups")).unwrap().flatten().map(|e| e.path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("1.1.10_")).unwrap()).unwrap(),
    )
    .unwrap()["segments"]["4400"]
        .as_str()
        .unwrap());
    assert_eq!(sim.memory(0x110A).unwrap()[&0x4400], other);

    // Noch einmal: nichts zu tun, kein weiterer Schreibzugriff.
    let before = writes();
    let (again, _) = s.project_program(&id, "1.1.9", false).unwrap();
    assert!(again.verified && again.bytes == 0);
    assert!(again.notes.iter().any(|n| n.contains("stimmen schon überein")));
    assert_eq!(writes(), before);

    // Vollstaendig: alle dauerhaften Bereiche, gleiches Ergebnis.
    let (full, _) = s.project_program(&id, "1.1.9", true).unwrap();
    assert!(full.verified);
    assert_eq!(full.bytes, 2310);
    assert_eq!(sim.stats.refused.load(Ordering::Relaxed), 0);
    drop(sim);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Die echte Programmierung vom 27.11. nachgespielt: Das nachgebildete Geraet traegt den Stand
/// davor, das Projekt den Stand danach. Nach dem Programmieren muss das Geraet bytegenau so
/// aussehen wie das echte danach.
#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn echte_programmierung_von_1_1_9_nachgespielt() {
    let (mut before, before_dir) = session("davor", |f| f.starts_with("1.1.9_20261126"));
    let (mut s, dir) = session("danach", |f| f.starts_with("1.1.9_20261127"));
    let devices = before.sim_devices().unwrap();
    assert_eq!(devices.len(), 1);
    s.project_new("Probe");
    s.project_apply_images().unwrap();
    let after: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(std::fs::read_dir(&dir).unwrap().flatten().next().unwrap().path()).unwrap(),
    )
    .unwrap();
    let sim = Simulator::start(0, devices, Faults::default()).unwrap();
    use_gateway(&mut s, &sim);
    s.programming = true;
    let id = device_id(&mut s, "1.1.9");

    let (result, _) = s.project_program(&id, "1.1.9", false).unwrap();
    assert!(result.verified, "{:?}", result.notes);
    assert!(result.bytes > 100 && result.bytes < 400, "{} Byte", result.bytes);
    let memory = sim.memory(0x1109).unwrap();
    for address in ["4000", "4201", "4400"] {
        assert_eq!(memory[&u32::from_str_radix(address, 16).unwrap()], hex(after["segments"][address].as_str().unwrap()), "Segment {address}");
    }
    assert_eq!(sim.stats.refused.load(Ordering::Relaxed), 0);
    drop(sim);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&before_dir).unwrap();
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn stoerungen_beim_programmieren() {
    // 1. Das Geraet meldet mitten im Laden einen Fehler: Abbruch mit klarer Ansage.
    let (mut s, dir) = session("stoerung", |f| f.starts_with("1.1.10_"));
    s.project_new("Probe");
    s.project_apply_images().unwrap();
    // Das Geraet, wie es die urspruenglichen Abbilder beschreiben (mit Hardware-Kennung, die die
    // Ladeprozedur prueft); jede Nachbildung unten beginnt mit diesem Stand.
    let devices = s.sim_devices().unwrap();
    let sim = Simulator::start(0, devices.clone(), Faults { load_error_at: 6, ..Default::default() }).unwrap();
    use_gateway(&mut s, &sim);
    s.programming = true;
    let id = device_id(&mut s, "1.1.10");
    choose(&mut s, &id, "Entprellzeit [ms]", "60 ms");
    let error = s.project_program(&id, "1.1.10", false).unwrap_err();
    assert!(error.contains("Schritt") && error.contains("möglicherweise nicht betriebsbereit"), "{error}");
    assert!(error.contains("_programmierung_"), "{error}");
    // Jetzt ist das Geraet nicht mehr "geladen": Nur Aenderungen zu schreiben wird verweigert ...
    let error = s.project_program(&id, "1.1.10", false).unwrap_err();
    assert!(error.contains("nicht „geladen“"), "{error}");
    // ... vollstaendig programmieren bringt es wieder in Ordnung.
    let (result, view) = s.project_program(&id, "1.1.10", true).unwrap();
    assert!(result.verified, "{:?}", result.notes);
    assert!(!view.modified);
    drop(sim);

    // 2. Das Geraet quittiert das Schreiben, uebernimmt es aber nicht: Die Nachkontrolle merkt es.
    choose(&mut s, &id, "Entprellzeit [ms]", "120 ms");
    let sim = Simulator::start(0, devices, Faults { lose_writes: true, ..Default::default() }).unwrap();
    use_gateway(&mut s, &sim);
    let (result, view) = s.project_program(&id, "1.1.10", false).unwrap();
    assert!(!result.verified);
    assert!(result.notes.iter().any(|n| n.contains("weichen noch vom Projekt ab")), "{:?}", result.notes);
    assert!(view.modified);
    drop(sim);

    // 3. Das Geraet haengt nicht am Bus: Schon der Vorab-Check scheitert, geschrieben wird nichts.
    let sim = Simulator::start(0, Vec::new(), Faults::default()).unwrap();
    use_gateway(&mut s, &sim);
    let error = s.project_program(&id, "1.1.10", false).unwrap_err();
    assert!(error.starts_with("Vorab-Check:") && error.contains("antwortet nicht"), "{error}");
    assert_eq!(sim.stats.writes.load(Ordering::Relaxed), 0);
    drop(sim);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Reste frueherer Einstellungen (hier: hinter dem Ende der Tabellen von 1.1.9) lassen sich auf
/// den Auslieferungszustand zuruecksetzen. Der Auftrag gilt fuer genau ein Laden.
#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn reste_auf_auslieferungszustand_zuruecksetzen() {
    let (mut s, dir) = session("reste", |f| f.starts_with("1.1.9_20261127"));
    s.project_new("Probe");
    s.project_apply_images().unwrap();
    let sim = Simulator::start(0, s.sim_devices().unwrap(), Faults::default()).unwrap();
    use_gateway(&mut s, &sim);
    let id = device_id(&mut s, "1.1.9");
    assert!(s.project_compare(&id).unwrap().changes.is_empty());

    let view = s.project_set_reset_leftovers(&id, true).unwrap();
    assert!(view.modified, "Reste weichen vom Auslieferungszustand ab");
    let compare = s.project_compare(&id).unwrap();
    assert!(!compare.changes.is_empty());
    assert!(compare.changes.iter().all(|c| c.what == ["Rest früherer Einstellung → Auslieferungszustand"]), "{:?}", compare.changes);
    assert!(compare.notes.iter().any(|n| n.contains("Auslieferungszustand")));

    s.programming = true;
    let (result, view) = s.project_program(&id, "1.1.9", false).unwrap();
    assert!(result.verified, "{:?}", result.notes);
    assert_eq!(result.bytes, compare.changed_bytes);
    assert!(!view.modified);
    // Der Auftrag ist erledigt: Er steht nicht mehr im Projekt, und es gibt nichts mehr zu tun.
    let compare = s.project_compare(&id).unwrap();
    assert!(compare.changes.is_empty() && !compare.notes.iter().any(|n| n.contains("Auslieferungszustand")));
    drop(sim);
    std::fs::remove_dir_all(&dir).unwrap();
}

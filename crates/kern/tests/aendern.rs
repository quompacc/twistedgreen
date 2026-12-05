//! Parameter aendern: Die Schritte, mit denen der Binaereingang 1.1.9 am 2026-11-27 programmiert
//! wurde, muessen aus dem Stand davor genau den Stand ergeben, der danach im Geraet stand.
//!
//! Das ist ein Massstab aus der Wirklichkeit: Der damalige Plan wurde ins Geraet geladen und das
//! Geraet danach ausgelesen. Stimmen die Regeln fuer Sichtbarkeit, Vorgabewerte und Zuweisungen
//! nicht, weicht der errechnete Stand vom ausgelesenen ab.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use twistedgreen_kern::edit::{lock_reason, set_parameter, validate};
use twistedgreen_kern::eval::{Value, Values, evaluate};
use twistedgreen_kern::image::{DeviceMemory, check_image};
use twistedgreen_kern::library::Library;
use twistedgreen_kern::master::Master;
use twistedgreen_kern::model::{AppProgram, Location};
use twistedgreen_kern::project::{DeviceState, device_state};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn library() -> (Library, Master) {
    if !root().join("backups").exists() {
        panic!("private Testdaten fehlen (backups/); sie liegen nicht im Repo, siehe README › Tests");
    }
    let mut catalogs: Vec<PathBuf> =
        std::fs::read_dir(root().join("produktkatalog")).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    catalogs.push(root().join("Smarthome_V2.knxproj"));
    let lib = Library::scan(&catalogs).unwrap();
    let master = lib.load_master().unwrap();
    (lib, master)
}

/// Projektstand eines Abbilds.
fn state_of(app: &AppProgram, master: &Master, file: &str) -> DeviceState {
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root().join("backups").join(file)).unwrap()).unwrap();
    let schalter: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/ets_schalter.json")).unwrap()).unwrap();
    let mut mem = DeviceMemory::default();
    for (a, d) in json["segments"].as_object().unwrap() {
        mem.segments.insert(u32::from_str_radix(a, 16).unwrap(), hex(d.as_str().unwrap()));
    }
    let mut only = Vec::new();
    for (id, v) in schalter[file].as_object().unwrap() {
        only.push((app.refs.iter().position(|r| r.id == *id).unwrap() as u32, Value::Int(v.as_i64().unwrap())));
    }
    let values = Values::from_device(app, &mem, &only).unwrap();
    let ev = evaluate(app, &values).unwrap();
    let report = check_image(app, master, &mem).unwrap();
    device_state(app, &values, &ev, &report).unwrap()
}

/// Setzt einen Parameter ueber seinen Namen, wie es der damalige Plan tat: Es zaehlt die
/// Variante, die gerade sichtbar ist. Schalter ohne Speicher gelten fuer alle ihre Ansichten.
fn set_by_name(app: &AppProgram, values: &mut Values, name: &str, text: &str) {
    let ev = evaluate(app, values).unwrap();
    let param = (0..app.params.len())
        .find(|p| app.params[*p].name == name && app.refs.iter().enumerate().any(|(i, r)| r.param as usize == *p && ev.visible[i]))
        .unwrap_or_else(|| panic!("{name} ist nicht sichtbar"));
    let p = &app.params[param];
    let refs: Vec<u32> = (0..app.refs.len() as u32).filter(|i| app.refs[*i as usize].param as usize == param).collect();
    if matches!(p.location, Location::None) && p.union.is_none() {
        for r in refs {
            let v = validate(app, r, text).unwrap_or_else(|e| panic!("{name} = {text}: {e}"));
            set_parameter(app, values, r, v).unwrap();
        }
    } else {
        let r = *refs.iter().find(|r| ev.visible[**r as usize]).unwrap();
        assert_eq!(lock_reason(app, r), None, "{name}");
        let v = validate(app, r, text).unwrap_or_else(|e| panic!("{name} = {text}: {e}"));
        set_parameter(app, values, r, v).unwrap();
    }
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn plan_fuer_1_1_9_ergibt_den_programmierten_stand() {
    let (lib, master) = library();
    let app = lib.load_app("M-0083_A-0030-20-FCCB").unwrap();
    let before = state_of(&app, &master, "1.1.9_20261126_194546.json");
    let after = state_of(&app, &master, "1.1.9_20261127_051326.json");
    assert!(before.links.is_empty() && !after.links.is_empty());

    let plan: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root().join("plaene/1.1.9_plan.json")).unwrap()).unwrap();
    let (mut values, notes) = Values::from_project(&app, &before.parameters).unwrap();
    assert!(notes.is_empty());
    let mut links: BTreeMap<u32, Vec<u16>> = BTreeMap::new();
    let mut sets = 0;
    for step in plan["schritte"].as_array().unwrap() {
        let step = step.as_str().unwrap();
        if let Some(rest) = step.strip_prefix("set ") {
            let (name, value) = rest.split_once(" = ").unwrap();
            set_by_name(&app, &mut values, name, value);
            sets += 1;
        } else if let Some(rest) = step.strip_prefix("link KO") {
            let (ko, ga) = rest.split_once(" -> ").unwrap();
            let parts: Vec<u16> = ga.split('/').map(|p| p.parse().unwrap()).collect();
            links.entry(ko.parse().unwrap()).or_default().push((parts[0] << 11) | (parts[1] << 8) | parts[2]);
        } else {
            panic!("unbekannter Planschritt {step:?}");
        }
    }
    assert!(sets > 50, "nur {sets} Aenderungen im Plan");

    // Verglichen werden die wirksamen Werte: sichtbare Ansichten und solche, die eine geltende
    // Fallunterscheidung abfragt. Schalter ohne Speicher, die gerade niemand abfragt, sind im
    // ausgelesenen Stand nur geschaetzt und sagen nichts aus.
    let effective = |values: &Values| -> BTreeMap<String, String> {
        let ev = evaluate(&app, values).unwrap();
        let defaults = Values::defaults(&app).unwrap();
        app.refs
            .iter()
            .enumerate()
            .filter(|(i, _)| (ev.visible[*i] || ev.tested[*i]) && values.get(*i as u32) != defaults.get(*i as u32))
            .map(|(i, r)| (r.id.clone(), twistedgreen_kern::project::value_text(values.get(i as u32)).unwrap()))
            .collect()
    };
    let computed = effective(&values);
    let (device_values, _) = Values::from_project(&app, &after.parameters).unwrap();
    let expected = effective(&device_values);
    assert!(expected.len() > 30, "nur {} wirksame Werte im Geraet", expected.len());
    let diff: Vec<String> = computed
        .keys()
        .chain(expected.keys())
        .filter(|k| computed.get(*k) != expected.get(*k))
        .map(|k| format!("{k}: errechnet {:?}, im Geraet {:?}", computed.get(k), expected.get(k)))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert!(diff.is_empty(), "{} Abweichungen:\n{}", diff.len(), diff.join("\n"));
    let ev = evaluate(&app, &values).unwrap();
    assert_eq!(ev.active_com_refs, evaluate(&app, &device_values).unwrap().active_com_refs, "aktive Objekte");

    // Die verknuepften Objekte sind nach den Aenderungen aktiv und tragen dieselben Adressen.
    let active = ev.object_refs(&app);
    let computed_links: BTreeMap<String, Vec<u16>> =
        links.iter().map(|(ko, gas)| (app.com_refs[active[ko] as usize].id.clone(), gas.clone())).collect();
    assert_eq!(computed_links, after.links);
}

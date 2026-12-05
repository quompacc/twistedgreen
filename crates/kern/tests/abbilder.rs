//! Speicherabbilder echter Geraete (`backups/*.json`) muessen restlos erklaert sein:
//! kein Bit ausserhalb von Parametern und Tabellen weicht vom Auslieferungswert ab.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use twistedgreen_kern::build::{Built, build_image, build_tables, compare, reset_leftovers};
use twistedgreen_kern::eval::{Value, Values, evaluate};
use twistedgreen_kern::image::{DeviceMemory, check_image, check_objects};
use twistedgreen_kern::library::Library;
use twistedgreen_kern::project::{device_state, object_links};
use twistedgreen_kern::view::{ViewNode, build_view};

/// Zaehlt sichtbare Parameter und solche mit ungueltigem Auswahlwert.
fn count(nodes: &[ViewNode], visible: &mut usize, invalid: &mut Vec<String>) {
    for n in nodes {
        match n {
            ViewNode::Channel { children, .. } | ViewNode::Block { children, .. } => count(children, visible, invalid),
            ViewNode::Param(p) => {
                *visible += 1;
                if p.value.starts_with("<ungueltig") {
                    invalid.push(format!("{} = {}", p.id, p.value));
                }
            }
            ViewNode::Separator { .. } => {}
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// Ein eingelesenes Geraet: Speicher, Applikation und die Stellungen der Schalter ohne Speicher.
struct Dump {
    name: String,
    json: serde_json::Value,
    app_id: String,
    mem: DeviceMemory,
    project_only: Vec<(u32, Value)>,
}

struct Data {
    master: twistedgreen_kern::master::Master,
    apps: HashMap<String, twistedgreen_kern::model::AppProgram>,
    dumps: Vec<Dump>,
}

/// Laedt die privaten Testdaten (Geraeteabbilder in `backups/`, Kataloge in `produktkatalog/`,
/// Schalterdatei). Sie liegen nicht im Repo; die Tests, die sie brauchen, sind deshalb `#[ignore]`.
fn load() -> Data {
    let schalter_datei = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/ets_schalter.json");
    if !root().join("backups").exists() || !root().join("produktkatalog").exists() || !schalter_datei.exists() {
        panic!("private Testdaten fehlen (backups/, produktkatalog/ oder tests/daten/ets_schalter.json); sie liegen nicht im Repo, siehe README › Tests");
    }
    // Nur die Kataloge aus dem Repo, nicht die nachgeladenen anderer Hersteller.
    let mut catalogs: Vec<PathBuf> = std::fs::read_dir(root().join("produktkatalog"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    catalogs.push(root().join("Smarthome_V2.knxproj"));
    let lib = Library::scan(&catalogs).unwrap();
    let master = lib.load_master().unwrap();
    let schalter: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/ets_schalter.json")).unwrap(),
    )
    .unwrap();
    let mut apps = HashMap::new();
    let mut dumps = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(root().join("backups")).unwrap().flatten().map(|e| e.path()).collect();
    files.sort();
    for f in files {
        if f.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        // Die Testgrundlage sind die Abbilder, die in der Schalterdatei verzeichnet sind. Was der
        // Benutzer spaeter dazuliest, gehoert nicht dazu.
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let Some(switches) = schalter[&name].as_object() else { continue };
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        let Some(segments) = json["segments"].as_object() else { continue };
        let app_id = json["app"].as_str().unwrap().to_string();
        if !apps.contains_key(&app_id) {
            apps.insert(app_id.clone(), lib.load_app(&app_id).unwrap());
        }
        let app = &apps[&app_id];
        let mut mem = DeviceMemory::default();
        for (addr, data) in segments {
            mem.segments.insert(u32::from_str_radix(addr, 16).unwrap(), hex(data.as_str().unwrap()));
        }
        let mut project_only = Vec::new();
        for (ref_id, v) in switches {
            let idx = app.refs.iter().position(|r| r.id == *ref_id).expect("Ansicht unbekannt");
            project_only.push((idx as u32, Value::Int(v.as_i64().unwrap())));
        }
        dumps.push(Dump { name, json, app_id, mem, project_only });
    }
    assert!(dumps.len() >= 30, "nur {} Abbilder gefunden", dumps.len());
    Data { master, apps, dumps }
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn abbilder_restlos_erklaert_und_objekte_nachgerechnet() {
    let Data { master, apps, dumps } = load();
    let mut checked = 0;
    let mut sizes: Vec<(usize, usize)> = Vec::new();
    for d in &dumps {
        let (app, mem, json, f) = (&apps[&d.app_id], &d.mem, &d.json, Path::new(&d.name));
        let r = check_image(app, &master, mem).unwrap();
        assert_eq!(r.unexplained_bits(), 0, "{}: unerklaerte Bits", f.display());
        assert!(r.inconsistencies.is_empty(), "{}: {:?}", f.display(), r.inconsistencies);

        // Die Tabellen, die beim Auslesen getrennt gesichert wurden, muessen dieselben sein.
        let at = r.address_table.clone().expect("Adresstabelle");
        let expected = hex(json["address_table"].as_str().unwrap());
        assert_eq!(expected.len(), at.len, "{}: Laenge der Adresstabelle", f.display());
        let assoc = r.association_table.clone().expect("Zuordnungstabelle");
        let assoc_entries = assoc.entries.len();
        assert_eq!(hex(json["association_table"].as_str().unwrap()).len(), assoc.len, "{}", f.display());

        // Auswertung: Aus den Werten im Geraet (und den Stellungen der Schalter ohne Speicher)
        // muss sich genau die Objekttabelle ergeben, die im Geraet steht.
        let values = Values::from_device(app, mem, &d.project_only).unwrap();
        let ev = evaluate(app, &values).unwrap();
        let r = check_image(app, &master, mem).unwrap();
        let oc = check_objects(app, &master, &ev, &r).unwrap();
        assert!(
            oc.is_ok(),
            "{}: aktiv abweichend {:?}, inaktiv abweichend {:?}, verknuepft aber inaktiv {:?}",
            f.display(),
            oc.active_wrong,
            oc.inactive_wrong,
            oc.linked_but_inactive
        );

        // Parameteransicht: Jeder sichtbare Auswahlparameter muss einen gueltigen Wert zeigen.
        // Ein ungueltiger Wert hiesse, dass die Auswertung einen falschen Zweig fuer sichtbar haelt.
        let view = build_view(app, &values, "de-DE").unwrap();
        let (mut visible, mut invalid) = (0, Vec::new());
        count(&view, &mut visible, &mut invalid);
        assert!(visible > 10, "{}: nur {visible} sichtbare Parameter", f.display());
        assert!(invalid.is_empty(), "{}: {:?}", f.display(), invalid);

        // Projekt: Der aus dem Geraet abgeleitete Projektstand muss, fuer sich ausgewertet, genau
        // dieselbe Ansicht und dieselben aktiven Objekte ergeben wie das Geraet selbst.
        let state = device_state(app, &values, &ev, &r).unwrap();
        let (from_project, notes) = Values::from_project(app, &state.parameters).unwrap();
        assert!(notes.is_empty(), "{}: {:?}", f.display(), notes);
        let ev2 = evaluate(app, &from_project).unwrap();
        assert_eq!(ev.active_com_refs, ev2.active_com_refs, "{}: aktive Objekte", f.display());
        let view2 = build_view(app, &from_project, "de-DE").unwrap();
        assert_eq!(
            serde_json::to_value(&view).unwrap(),
            serde_json::to_value(&view2).unwrap(),
            "{}: Ansicht aus dem Projektstand weicht ab",
            f.display()
        );
        // Jede Verknuepfung der Zuordnungstabelle steht im Projektstand an einer aktiven Ansicht.
        let linked: usize = state.links.values().map(Vec::len).sum();
        assert_eq!(linked, assoc_entries, "{}: Verknuepfungen", f.display());
        assert!(state.links.keys().all(|k| !k.starts_with('#')), "{}: Verknuepfung ohne aktive Ansicht", f.display());
        sizes.push((state.parameters.len(), linked));
        checked += 1;
    }
    assert!(checked >= 30, "nur {checked} Abbilder gefunden");
    eprintln!(
        "Projektstand: {} Parameterwerte und {} Verknuepfungen in {checked} Geraeten",
        sizes.iter().map(|s| s.0).sum::<usize>(),
        sizes.iter().map(|s| s.1).sum::<usize>()
    );
}

/// Je Objektnummer die Gruppenadressen in der Reihenfolge der Zuordnungstabelle (erste = sendend).
fn links_of(report: &twistedgreen_kern::image::ImageReport) -> BTreeMap<u32, Vec<u16>> {
    let groups = &report.address_table.as_ref().unwrap().group_addresses;
    let mut links: BTreeMap<u32, Vec<u16>> = BTreeMap::new();
    for (a, o) in &report.association_table.as_ref().unwrap().entries {
        links.entry(*o as u32).or_default().push(groups[*a as usize - 1]);
    }
    links
}

/// Abweichende Bits zwischen erzeugtem Abbild und Geraet: (vom Projekt bestimmt, ohne Wirkung).
fn differing_bits(built: &Built, mem: &DeviceMemory) -> (usize, usize) {
    let (mut determined, mut free) = (0, 0);
    for (address, data) in &built.memory.segments {
        let device = &mem.segments[address];
        assert_eq!(data.len(), device.len(), "Segment {address:04X}: Laenge");
        for ((x, y), mask) in data.iter().zip(device).zip(&built.determined[address]) {
            determined += ((x ^ y) & mask).count_ones() as usize;
            free += ((x ^ y) & !mask).count_ones() as usize;
        }
    }
    (determined, free)
}

/// Umkehrung: Aus dem Stand eines Geraets muss wieder sein Speicher entstehen.
#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn abbild_erzeugen_ergibt_den_speicher_des_geraets() {
    let Data { master, apps, dumps } = load();
    let (mut in_params, mut behind_tables, mut before, mut exact) = (0, 0, 0, 0);
    for d in &dumps {
        let (app, mem) = (&apps[&d.app_id], &d.mem);
        let values = Values::from_device(app, mem, &d.project_only).unwrap();
        let ev = evaluate(app, &values).unwrap();
        let report = check_image(app, &master, mem).unwrap();
        let address = report.address_table.as_ref().unwrap().individual_address;

        // Tabellen fuer sich: bytegenau wie im Geraet.
        let tables = build_tables(app, &master, &ev, address, &links_of(&report)).unwrap();
        assert_eq!(tables.address, hex(d.json["address_table"].as_str().unwrap()), "{}: Adresstabelle", d.name);
        assert_eq!(tables.association, hex(d.json["association_table"].as_str().unwrap()), "{}: Zuordnungstabelle", d.name);

        // Ohne Ausgangspunkt (Auslieferungszustand des Katalogs): Jedes Bit, das das Projekt
        // bestimmt, stimmt. Abweichen duerfen nur Bits ohne Wirkung (Reste frueherer Einstellungen).
        let fresh = build_image(app, &master, &values, &ev, address, &links_of(&report), None).unwrap();
        let (determined, free) = differing_bits(&fresh, mem);
        assert_eq!(determined, 0, "{}: vom Projekt bestimmte Bits weichen ab", d.name);
        // Mit dem Geraet als Ausgangspunkt: genau der Speicher des Geraets.
        let based = build_image(app, &master, &values, &ev, address, &links_of(&report), Some(mem)).unwrap();
        assert_eq!(differing_bits(&based, mem), (0, 0), "{}: mit dem Geraet als Ausgangspunkt", d.name);
        // Reste zuruecksetzen: aus dem Geraet als Ausgangspunkt wird genau der Auslieferungszustand,
        // und die Zahl der geaenderten Bits ist die der Abweichungen ohne Wirkung.
        let mut reset = build_image(app, &master, &values, &ev, address, &links_of(&report), Some(mem)).unwrap();
        assert_eq!(reset_leftovers(app, &mut reset), free, "{}: zurueckgesetzte Bits", d.name);
        assert_eq!(reset.memory.segments, fresh.memory.segments, "{}: Reste zuruecksetzen", d.name);

        // Dasselbe ueber den Projektstand (nur wirksame, abweichende Werte; Verknuepfungen je Ansicht).
        let state = device_state(app, &values, &ev, &report).unwrap();
        let (from_project, _) = Values::from_project(app, &state.parameters).unwrap();
        let ev2 = evaluate(app, &from_project).unwrap();
        let (links, dormant) = object_links(app, &ev2, &state.links);
        assert!(dormant.is_empty(), "{}: {:?}", d.name, dormant);
        let via_project = build_image(app, &master, &from_project, &ev2, address, &links, None).unwrap();
        assert_eq!(via_project.memory.segments, fresh.memory.segments, "{}: ueber den Projektstand", d.name);
        assert_eq!(via_project.determined, fresh.determined, "{}", d.name);

        // Wo die Abweichungen ohne Wirkung liegen: in Parametern, die gerade nichts zeigt oder
        // abfragt, oder hinter dem Ende einer Tabelle. Anderswo darf es keine geben.
        let mut param_bits: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        for p in &app.params {
            let Some((seg, start, width)) = twistedgreen_kern::codec::memory_bits(app, p).unwrap() else { continue };
            let twistedgreen_kern::model::SegmentKind::Absolute { address: a, .. } = app.segments[seg as usize].kind else { continue };
            let Some(len) = fresh.memory.segments.get(&a).map(Vec::len) else { continue };
            let mask = param_bits.entry(a).or_insert_with(|| vec![0; len]);
            for pos in start..start + width as u64 {
                mask[(pos / 8) as usize] |= 1 << (7 - pos % 8);
            }
        }
        for (a, data) in &fresh.memory.segments {
            let table_end = fresh.tables.iter().filter(|t| t.0 == *a).map(|t| t.1 + t.2).max();
            for (i, (x, y)) in data.iter().zip(&mem.segments[a]).enumerate() {
                let in_param = (x ^ y) & param_bits.get(a).map_or(0, |m| m[i]);
                let rest = ((x ^ y) & !in_param).count_ones() as usize;
                in_params += in_param.count_ones() as usize;
                if rest > 0 {
                    assert!(table_end.is_some_and(|e| i >= e), "{}: Segment {a:04X}+{i} weicht ausserhalb von Parametern und Tabellen ab", d.name);
                    behind_tables += rest;
                }
            }
        }
        assert_eq!(free, in_params + behind_tables - before, "{}", d.name);
        before = in_params + behind_tables;
        exact += (free == 0) as usize;
    }
    eprintln!(
        "{} Abbilder erzeugt: alle bestimmten Bits stimmen; {exact} bytegleich mit dem Geraet. Abweichungen ohne Wirkung: {in_params} Bits in unbeteiligten Parametern, {behind_tables} Bits hinter dem Ende von Tabellen",
        dumps.len()
    );
}

/// Die haerteste Probe: 1.1.9 wurde zwischen zwei Abbildern wirklich programmiert. Aus dem Speicher
/// davor und dem Stand danach muss genau der Speicher danach entstehen.
#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn programmierung_von_1_1_9_nachvollzogen() {
    let Data { master, apps, dumps } = load();
    let mut pair: Vec<&Dump> = dumps.iter().filter(|d| d.name.starts_with("1.1.9_")).collect();
    pair.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(pair.len(), 2, "erwartet: ein Abbild vor und eines nach der Programmierung");
    let (before, after) = (pair[0], pair[1]);
    let app = &apps[&after.app_id];
    assert_ne!(before.mem.segments, after.mem.segments, "die Programmierung hat nichts geaendert?");

    let values = Values::from_device(app, &after.mem, &after.project_only).unwrap();
    let ev = evaluate(app, &values).unwrap();
    let report = check_image(app, &master, &after.mem).unwrap();
    let state = device_state(app, &values, &ev, &report).unwrap();
    let (from_project, _) = Values::from_project(app, &state.parameters).unwrap();
    let ev2 = evaluate(app, &from_project).unwrap();
    let (links, _) = object_links(app, &ev2, &state.links);
    let address = report.address_table.as_ref().unwrap().individual_address;
    let built = build_image(app, &master, &from_project, &ev2, address, &links, Some(&before.mem)).unwrap();
    for (addr, data) in &built.memory.segments {
        assert_eq!(data, &after.mem.segments[addr], "Segment {addr:04X}");
    }
    let changes = compare(&built, &before.mem).unwrap();
    let bytes: usize = changes.iter().map(|c| c.new.len()).sum();
    assert!(bytes > 0);
    eprintln!("1.1.9: {} Bereiche, {bytes} Byte zu schreiben", changes.len());
}

/// Der Plan der Programmierung gegen das Protokoll der echten: 1.1.9 wurde am 27.11. mit der
/// Python-Fassung programmiert, jedes Telegramm steht im Protokoll. Der Planer muss dieselbe
/// Folge von Ladeschritten erzeugen, und seine Speicherschritte muessen aus dem Stand davor den
/// Stand danach machen.
#[test]
#[ignore = "braucht private Testdaten (Protokoll in plaene/, backups/, produktkatalog/)"]
fn plan_entspricht_der_echten_programmierung_von_1_1_9() {
    use twistedgreen_kern::download::{Mode, Op, apply, plan};
    let log = root().join("plaene/1.1.9_download_20261127_051044.log");
    let log = std::fs::read_to_string(&log).unwrap_or_else(|e| panic!("Protokoll der Programmierung {}: {e} ({})", log.display(), "privat, siehe README › Tests"));
    // Was das Geraet bekam: Datensaetze der Ladesteuerung je Objekt, und der Vergleich der Hardware.
    let mut real_lsm: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut real_compare = None;
    for line in log.lines() {
        if let Some(rest) = line.split("LSM obj").nth(1) {
            let (object, data) = rest.split_once(" <- ").unwrap();
            real_lsm.push((object.parse().unwrap(), hex(&data.replace(' ', ""))));
        } else if let Some(rest) = line.split("CompareProp obj").nth(1) {
            let (object, rest) = rest.split_once(" pid").unwrap();
            let (property, data) = rest.split_once(" == ").unwrap();
            real_compare = Some((object.parse::<u8>().unwrap(), property.parse::<u8>().unwrap(), hex(data.trim())));
        }
    }
    assert_eq!(real_lsm.len(), 17, "Protokoll anders als erwartet");

    let Data { master, apps, dumps } = load();
    let mut pair: Vec<&Dump> = dumps.iter().filter(|d| d.name.starts_with("1.1.9_")).collect();
    pair.sort_by(|a, b| a.name.cmp(&b.name));
    let (before, after) = (pair[0], pair[1]);
    let app = &apps[&after.app_id];
    let values = Values::from_device(app, &after.mem, &after.project_only).unwrap();
    let ev = evaluate(app, &values).unwrap();
    let report = check_image(app, &master, &after.mem).unwrap();
    let address = report.address_table.as_ref().unwrap().individual_address;
    let built = build_image(app, &master, &values, &ev, address, &links_of(&report), Some(&before.mem)).unwrap();

    for mode in [Mode::Full, Mode::Changes] {
        let p = plan(app, &master, &built, Some(&before.mem), mode).unwrap();
        assert_eq!(p.ops.first(), Some(&Op::Connect));
        assert_eq!(p.ops.get(1), Some(&Op::Authorize { key: 0xFFFF_FFFF }));
        assert_eq!(&p.ops[p.ops.len() - 2..], [Op::Restart, Op::Disconnect]);
        let lsm: Vec<(u8, Vec<u8>)> =
            p.ops.iter().filter_map(|op| if let Op::LoadControl { lsm, data, .. } = op { Some((*lsm, data.clone())) } else { None }).collect();
        assert_eq!(lsm, real_lsm, "{mode:?}: Ladesteuerung weicht vom Protokoll ab");
        let compare = p.ops.iter().find_map(|op| {
            if let Op::CompareProperty { object, property, expected, .. } = op { Some((*object, *property, expected.clone())) } else { None }
        });
        assert_eq!(compare, real_compare, "{mode:?}");
        // Kein Schreibzugriff ausserhalb der dauerhaften Bereiche, keiner vor dem Anmelden seines Bereichs.
        let mut announced: Vec<(u32, u32)> = Vec::new();
        for op in &p.ops {
            match op {
                Op::LoadControl { data, .. } if data[0] == 3 && data[1] < 2 => {
                    announced.push((u32::from(u16::from_be_bytes([data[2], data[3]])), u32::from(u16::from_be_bytes([data[4], data[5]]))));
                }
                Op::WriteMemory { address, data } => {
                    let (start, size) = *announced.last().expect("Schreiben vor dem Anmelden");
                    assert!(*address >= start && address + data.len() as u32 <= start + size, "0x{address:04X} liegt nicht im angemeldeten Bereich");
                    assert!(built.memory.segments.contains_key(&start), "0x{start:04X} ist kein dauerhafter Bereich");
                }
                _ => {}
            }
        }
        // Angewendet auf den Stand davor ergibt sich der Stand danach.
        let mut memory = before.mem.clone();
        apply(&p, &mut memory).unwrap();
        for (a, data) in &built.memory.segments {
            assert_eq!(&memory.segments[a], data, "{mode:?}: Segment {a:04X}");
            assert_eq!(&memory.segments[a], &after.mem.segments[a], "{mode:?}: Segment {a:04X} gegen das Geraet danach");
        }
        eprintln!("1.1.9 {mode:?}: {} Schritte, {} Byte zu schreiben", p.ops.len(), p.bytes);
    }
}

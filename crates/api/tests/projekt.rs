//! Sitzung mit Projekt: Was aus den Geraeten ins Projekt uebernommen wird, muss beim Ansehen
//! dasselbe zeigen wie das Geraet selbst.

use std::path::{Path, PathBuf};

use twistedgreen_api::{Session, Sources};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}


/// Die Abbilder der Testgrundlage: die in der Schalterdatei verzeichneten. Was der Benutzer
/// spaeter dazuliest, gehoert nicht dazu und darf die Tests nicht veraendern.
fn baseline() -> Vec<String> {
    let text = std::fs::read_to_string(root().join("crates/kern/tests/daten/ets_schalter.json")).unwrap();
    serde_json::from_str::<serde_json::Value>(&text).unwrap().as_object().unwrap().keys().cloned().collect()
}

/// Kopie der Testgrundlage in einem eigenen Ordner, einmal je Testlauf angelegt.
fn dumps() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("knx-projekt-abbilder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for file in baseline() {
            std::fs::copy(root().join("backups").join(&file), dir.join(&file)).unwrap();
        }
        dir
    })
    .clone()
}

fn session() -> Session {
    let r = root();
    if !r.join("backups").exists() {
        panic!("private Testdaten fehlen (backups/); sie liegen nicht im Repo, siehe README › Tests");
    }
    let mut catalogs: Vec<PathBuf> =
        std::fs::read_dir(r.join("produktkatalog")).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    catalogs.push(r.join("Smarthome_V2.knxproj"));
    Session::new(Sources {
        catalogs,
        dumps: Some(dumps()),
        switches: Some(r.join("crates/kern/tests/daten/ets_schalter.json")),
        project: None,
        gateway: None,
    })
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn projekt_aus_abbildern_zeigt_dasselbe_wie_die_geraete() {
    let mut s = session();
    s.project_new("Probe");
    let applied = s.project_apply_images().unwrap();
    assert!(applied >= 30, "nur {applied} Geraete uebernommen");
    let overview = s.project_overview().unwrap();
    assert!(overview.notes.is_empty(), "{:?}", overview.notes);
    assert_eq!(overview.device_count, applied);

    // Je Adresse das juengste Abbild, wie bei der Uebernahme.
    let mut latest = std::collections::BTreeMap::new();
    for d in s.devices().unwrap() {
        latest.insert(d.address.clone(), d.file);
    }
    let items: Vec<_> = overview.areas.iter().flat_map(|a| &a.lines).flat_map(|l| &l.devices).cloned().collect();
    for item in items {
        let address = item.address.clone().unwrap();
        let from_image = s.device(&latest[&address]).unwrap();
        let from_project = s.project_device(&item.id).unwrap();
        assert!(from_project.read_from_device);
        assert_eq!(
            serde_json::to_value(&from_image.parameters).unwrap(),
            serde_json::to_value(&from_project.parameters).unwrap(),
            "{address}: Parameter"
        );
        // Direkt nach der Uebernahme stimmt jede Verknuepfung mit dem Geraet ueberein.
        for o in &from_project.objects {
            assert_eq!(o.device_addresses.as_ref(), Some(&o.group_addresses), "{address}: Objekt {}", o.object.number);
        }
        assert!(from_project.removed_links.is_empty(), "{address}: {:?}", from_project.removed_links);
        let without_compare = |v: &twistedgreen_api::DeviceView| {
            let mut j = serde_json::to_value(&v.objects).unwrap();
            j.as_array_mut().unwrap().iter_mut().for_each(|o| o["deviceAddresses"] = serde_json::Value::Null);
            j
        };
        assert_eq!(
            without_compare(&from_image),
            without_compare(&from_project),
            "{address}: Objekte und Verknuepfungen"
        );
        assert_eq!(from_image.group_address_count, from_project.group_address_count, "{address}");
        assert!(from_project.notes.is_empty(), "{address}: {:?}", from_project.notes);
    }

    // Ein Projekt, das nur aus den Geraeten stammt, ist in sich stimmig.
    let findings = s.project_check().unwrap();
    assert!(findings.is_empty(), "{:?}", findings.iter().map(|f| &f.text).collect::<Vec<_>>());

    // Jede Gruppenadresse kennt ihre Benutzer; die Summe entspricht allen Verknuepfungen.
    let mut uses = 0;
    let mut addresses = Vec::new();
    fn collect(r: &[twistedgreen_api::project::RangeView], out: &mut Vec<(u16, usize)>) {
        for x in r {
            out.extend(x.addresses.iter().map(|g| (g.address, g.uses)));
            collect(&x.ranges, out);
        }
    }
    collect(&overview.group_ranges, &mut addresses);
    for (address, expected) in &addresses {
        let g = s.project_group(*address).unwrap();
        assert_eq!(g.uses.len() + g.hidden_links, *expected, "Gruppenadresse {}", g.text);
        assert_eq!(g.hidden_links, 0, "Gruppenadresse {}", g.text);
        uses += g.uses.len();
    }
    assert!(uses >= 390, "nur {uses} Verknuepfungen");
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn ets_projekt_mit_geraetestaenden_speichern_und_wieder_oeffnen() {
    let mut s = session();
    s.project_import_ets(&root().join("Smarthome_V2.knxproj")).unwrap();
    let before = s.project_overview().unwrap();
    assert_eq!(before.device_count, 38);
    assert!(!before.spaces.is_empty());
    s.project_apply_images().unwrap();
    let merged = s.project_overview().unwrap();
    assert_eq!(merged.device_count, 38, "Geraete werden ueber die Adresse zugeordnet, nicht verdoppelt");
    assert!(merged.group_address_count > before.group_address_count);
    assert!(merged.dirty);
    // Das ETS-Projekt ist aelter als die Geraete: Die Pruefung muss Adressen finden, deren Typ
    // nicht mehr zu den verknuepften Objekten passt.
    let findings = s.project_check().unwrap();
    let mismatched = findings.iter().filter(|f| f.kind == "Datenpunkttyp passt nicht").count();
    assert!(mismatched > 0, "keine Widersprueche gefunden");
    eprintln!("Pruefung ETS + Geraete: {} Befunde, davon {mismatched} mit unpassendem Datenpunkttyp", findings.len());

    let file = std::env::temp_dir().join(format!("knx-sitzung-{}.projekt.json", std::process::id()));
    s.project_save(Some(&file)).unwrap();
    assert!(!s.project_overview().unwrap().dirty);
    let reopened = {
        let mut other = session();
        other.project_open(&file).unwrap();
        other.project_overview().unwrap()
    };
    std::fs::remove_file(&file).unwrap();
    assert_eq!(reopened.device_count, merged.device_count);
    assert_eq!(reopened.group_address_count, merged.group_address_count);
    assert_eq!(
        serde_json::to_value(&reopened.areas).unwrap(),
        serde_json::to_value(&merged.areas).unwrap()
    );
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn umbenennen_und_namenslisten() {
    let mut s = session();
    s.project_new("Probe");
    s.project_apply_images().unwrap();
    let overview = s.project_overview().unwrap();
    let device = overview.areas[0].lines[0].devices[0].clone();

    // Einzelne Aenderungen
    s.project_rename("Mein Haus").unwrap();
    assert!(s.project_rename("  ").is_err(), "leerer Projektname muss abgelehnt werden");
    s.project_update_device(&device.id, Some("Aktor Flur"), Some("im Schaltschrank")).unwrap();
    s.project_update_group(0x0101, Some("Windfang Status"), Some("1.001"), None).unwrap();
    let err = s.project_update_group(0x0101, None, Some("Licht"), None).unwrap_err();
    assert!(err.contains("kein Datenpunkttyp"), "{err}");
    s.project_rename_topology(1, Some(1), "Hauptlinie").unwrap();
    assert!(s.project_update_device("D-9999", Some("x"), None).is_err());

    let o = s.project_overview().unwrap();
    assert_eq!(o.name, "Mein Haus");
    assert!(o.dirty);
    assert_eq!(o.areas[0].lines[0].name, "Hauptlinie");
    assert_eq!(o.areas[0].lines[0].devices[0].name, "Aktor Flur");
    let g = s.project_group(0x0101).unwrap();
    assert_eq!((g.name.as_str(), g.datapoint.as_deref()), ("Windfang Status", Some("1.001")));
    assert_eq!(s.project_device(&device.id).unwrap().description.as_deref(), Some("im Schaltschrank"));
    // Typ entfernen
    s.project_update_group(0x0101, None, Some(""), None).unwrap();
    assert_eq!(s.project_group(0x0101).unwrap().datapoint, None);

    // Namenslisten des Hauses: Danach hat jede Adresse einen Namen, jedes Geraet einen Raum,
    // und die Typen aus dem Plan passen zu den verknuepften Objekten.
    let lists = root().join("namen");
    if !lists.join("gruppenadressen.csv").exists() {
        eprintln!("namen/ fehlt - Rest uebersprungen");
        return;
    }
    s.project_import_group_names(&lists.join("gruppenadressen.csv")).unwrap();
    let notes = s.project_import_device_names(&lists.join("geraete.csv")).unwrap();
    assert!(notes.iter().all(|n| !n.starts_with("Nicht zugeordnet")), "{notes:?}");
    let o = s.project_overview().unwrap();
    fn unnamed(r: &[twistedgreen_api::project::RangeView]) -> usize {
        r.iter().map(|x| x.addresses.iter().filter(|g| g.name.is_empty()).count() + unnamed(&x.ranges)).sum()
    }
    assert_eq!(unnamed(&o.group_ranges), 0, "Gruppenadressen ohne Namen");
    fn placed(s: &[twistedgreen_api::project::SpaceView]) -> usize {
        s.iter().map(|x| x.devices.len() + placed(&x.spaces)).sum()
    }
    assert_eq!(placed(&o.spaces), o.device_count, "jedes Geraet sitzt in einem Raum");
    let findings = s.project_check().unwrap();
    assert!(findings.is_empty(), "{:?}", findings.iter().map(|f| &f.text).collect::<Vec<_>>());
}

/// Alle Parameter einer Ansicht, flach.
fn params(nodes: &[twistedgreen_kern::view::ViewNode]) -> Vec<&twistedgreen_kern::view::ParamView> {
    use twistedgreen_kern::view::ViewNode;
    let mut out = Vec::new();
    for n in nodes {
        match n {
            ViewNode::Param(p) => out.push(p),
            ViewNode::Channel { children, .. } | ViewNode::Block { children, .. } => out.extend(params(children)),
            ViewNode::Separator { .. } => {}
        }
    }
    out
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn parameter_aendern_speichern_und_wieder_oeffnen() {
    let mut s = session();
    s.project_new("Probe");
    s.project_apply_images().unwrap();
    let overview = s.project_overview().unwrap();
    let id = overview
        .areas
        .iter()
        .flat_map(|a| &a.lines)
        .flat_map(|l| &l.devices)
        .find(|d| d.address.as_deref() == Some("1.1.7"))
        .expect("1.1.7 fehlt")
        .id
        .clone();
    s.project_save(Some(&std::env::temp_dir().join(format!("knx-aendern-{}-a.projekt.json", std::process::id())))).unwrap();
    let before = s.project_device(&id).unwrap();
    assert!(!before.modified);
    let find = |v: &twistedgreen_api::DeviceView, label: &str| params(&v.parameters).into_iter().find(|p| p.label == label).unwrap().clone();

    // Abgelehnte Eingaben aendern nichts.
    let time = find(&before, "Verfahrzeit Fahrtrichtung Auf");
    assert!(s.project_set_parameter(&id, &time.id, "0").unwrap_err().contains("zwischen 1 und 1000"));
    assert!(s.project_set_parameter(&id, &time.id, "viel").is_err());
    let locked = params(&before.parameters).into_iter().find(|p| p.lock.is_some()).expect("kein gesperrter Parameter").clone();
    assert_eq!(s.project_set_parameter(&id, &locked.id, &locked.raw).unwrap_err(), locked.lock.clone().unwrap());
    assert!(s.project_set_parameter(&id, "gibt-es-nicht", "1").is_err());
    let untouched = s.project_device(&id).unwrap();
    assert!(!untouched.modified);
    assert!(!s.project_overview().unwrap().dirty, "abgelehnte Eingaben duerfen das Projekt nicht als geaendert kennzeichnen");
    assert_eq!(serde_json::to_value(&untouched.parameters).unwrap(), serde_json::to_value(&before.parameters).unwrap());

    // Eine Auswahl mit Folgen: Das Sperrobjekt der Handbedienung kommt hinzu.
    let manual = find(&before, "Handbedienung Gerät");
    let wanted = manual.options.iter().position(|o| o == "sperrbar über Objekt").unwrap();
    let after = s.project_set_parameter(&id, &manual.id, &manual.option_values[wanted]).unwrap();
    assert!(after.modified);
    assert_eq!(after.objects.len(), before.objects.len() + 1);
    // Der Abgleich nennt, was zu schreiben waere: den Parameter und die Objekttabelle (neues Objekt).
    let diff = s.project_compare(&id).unwrap();
    assert!(diff.source.is_some());
    assert!(diff.changes.iter().any(|c| c.what.iter().any(|w| w.ends_with("› Handbedienung Gerät"))), "{:?}", diff.changes);
    assert!(diff.changes.iter().any(|c| c.what.iter().any(|w| w == "Objekttabelle")), "{:?}", diff.changes);
    assert!(diff.changed_bytes > 0 && diff.changed_bytes < 8, "{} Byte", diff.changed_bytes);
    assert!(find(&after, "Handbedienung Gerät").changed);
    let after = s.project_set_parameter(&id, &time.id, "52").unwrap();
    assert_eq!(find(&after, "Verfahrzeit Fahrtrichtung Auf").raw, "52");
    assert!(s.project_overview().unwrap().dirty);

    // Speichern und in einer neuen Sitzung oeffnen: derselbe Stand, weiter als geaendert gekennzeichnet.
    let file = std::env::temp_dir().join(format!("knx-aendern-{}-b.projekt.json", std::process::id()));
    s.project_save(Some(&file)).unwrap();
    let reopened = {
        let mut other = session();
        other.project_open(&file).unwrap();
        other.project_device(&id).unwrap()
    };
    std::fs::remove_file(&file).unwrap();
    let _ = std::fs::remove_file(std::env::temp_dir().join(format!("knx-aendern-{}-a.projekt.json", std::process::id())));
    assert!(reopened.modified);
    assert_eq!(serde_json::to_value(&reopened.parameters).unwrap(), serde_json::to_value(&after.parameters).unwrap());
    assert_eq!(serde_json::to_value(&reopened.objects).unwrap(), serde_json::to_value(&after.objects).unwrap());

    // Beides zurueck auf den alten Wert: wieder die Ansicht von vorher.
    s.project_set_parameter(&id, &manual.id, &manual.raw).unwrap();
    let back = s.project_set_parameter(&id, &time.id, &time.raw).unwrap();
    assert_eq!(serde_json::to_value(&back.parameters).unwrap(), serde_json::to_value(&before.parameters).unwrap());
    assert_eq!(serde_json::to_value(&back.objects).unwrap(), serde_json::to_value(&before.objects).unwrap());
    // Damit stimmt das Projekt wieder mit dem Geraet ueberein, und das Kennzeichen faellt weg.
    assert!(!back.modified);
    assert!(s.project_compare(&id).unwrap().changes.is_empty());
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn projekt_aus_abbildern_stimmt_bytegenau_mit_den_geraeten_ueberein() {
    let mut s = session();
    s.project_new("Probe");
    let applied = s.project_apply_images().unwrap();
    let overview = s.project_overview().unwrap();
    let items: Vec<_> = overview.areas.iter().flat_map(|a| &a.lines).flat_map(|l| &l.devices).cloned().collect();
    assert_eq!(items.len(), applied);
    let mut bytes = 0;
    for item in items {
        let diff = s.project_compare(&item.id).unwrap_or_else(|e| panic!("{:?}: {e}", item.address));
        assert!(diff.source.is_some(), "{:?}: kein eingelesener Stand", item.address);
        assert!(diff.notes.is_empty(), "{:?}: {:?}", item.address, diff.notes);
        assert!(diff.changes.is_empty(), "{:?}: {:?}", item.address, diff.changes);
        bytes += diff.segments.iter().map(|g| g.size).sum::<usize>();
    }
    eprintln!("{applied} Geraete: Projekt und Geraet stimmen ueberein ({bytes} Byte verglichen)");
}

fn ga(text: &str) -> u16 {
    let p: Vec<u16> = text.split('/').map(|x| x.parse().unwrap()).collect();
    (p[0] << 11) | (p[1] << 8) | p[2]
}

fn device_id(s: &mut Session, address: &str) -> String {
    let overview = s.project_overview().unwrap();
    overview
        .areas
        .iter()
        .flat_map(|a| &a.lines)
        .flat_map(|l| &l.devices)
        .find(|d| d.address.as_deref() == Some(address))
        .unwrap_or_else(|| panic!("{address} fehlt"))
        .id
        .clone()
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn verknuepfungen_aendern() {
    let mut s = session();
    s.project_new("Probe");
    s.project_apply_images().unwrap();
    let id = device_id(&mut s, "1.1.7");
    let before = s.project_device(&id).unwrap();
    let groups_before = s.project_overview().unwrap().group_address_count;

    // Ein verknuepftes Objekt, ein freies gleicher Laenge und eines anderer Laenge.
    let linked = before.objects.iter().find(|o| !o.group_addresses.is_empty()).expect("kein verknuepftes Objekt").clone();
    let known = ga(&linked.group_addresses[0]);
    let free = before
        .objects
        .iter()
        .find(|o| o.group_addresses.is_empty() && o.object.size_bits == linked.object.size_bits)
        .expect("kein freies Objekt gleicher Laenge")
        .object
        .number;
    let other_size = before
        .objects
        .iter()
        .find(|o| o.object.size_bits.is_some() && o.object.size_bits != linked.object.size_bits)
        .expect("kein Objekt anderer Laenge")
        .object
        .number;
    let links_of = |v: &twistedgreen_api::DeviceView, n: u32| v.objects.iter().find(|o| o.object.number == n).unwrap().group_addresses.clone();
    let tables = |s: &mut Session| -> Vec<String> {
        let mut t: Vec<String> = s.project_compare(&id).unwrap().changes.into_iter().flat_map(|c| c.what).filter(|w| w.ends_with("tabelle")).collect();
        t.sort();
        t.dedup();
        t
    };

    // Mit einer vorhandenen Adresse verknuepfen: Zuordnung und Kommunikationsbit, keine neue Adresse.
    let v = s.project_link(&id, free, known, None, false).unwrap();
    assert_eq!(links_of(&v, free), vec![linked.group_addresses[0].clone()]);
    assert!(v.modified);
    assert_eq!(v.group_address_count, before.group_address_count);
    assert_eq!(tables(&mut s), ["Objekttabelle", "Zuordnungstabelle"]);

    // Mit einer neuen Adresse: Sie wird angelegt, mit Namen und dem Datenpunkttyp des Objekts.
    let new = ga("31/7/200");
    let v = s.project_link(&id, free, new, Some("Probeadresse"), false).unwrap();
    assert_eq!(links_of(&v, free), vec![linked.group_addresses[0].clone(), "31/7/200".to_string()]);
    assert_eq!(s.project_overview().unwrap().group_address_count, groups_before + 1);
    let created = s.project_group(new).unwrap();
    assert_eq!(created.name, "Probeadresse");
    assert_eq!(created.uses.len(), 1);
    let object_type = &before.objects.iter().find(|o| o.object.number == free).unwrap().object.datapoint_types;
    assert_eq!(created.datapoint.is_some(), !object_type.is_empty());
    assert_eq!(tables(&mut s), ["Adresstabelle", "Objekttabelle", "Zuordnungstabelle"]);

    // Sendende Adresse wechseln.
    let v = s.project_set_sending(&id, free, new).unwrap();
    assert_eq!(links_of(&v, free), vec!["31/7/200".to_string(), linked.group_addresses[0].clone()]);
    assert!(s.project_group(new).unwrap().uses[0].sending);

    // Was nicht geht, aendert nichts.
    assert!(s.project_link(&id, free, known, None, false).unwrap_err().contains("schon"));
    assert!(s.project_link(&id, other_size, known, None, false).unwrap_err().contains("passt nicht zusammen"));
    assert!(s.project_link(&id, 9999, known, None, false).unwrap_err().contains("nicht aktiv"));
    assert!(s.project_link(&id, free, 0, None, false).is_err());
    assert!(s.project_unlink(&id, other_size, known).unwrap_err().contains("nicht mit"));
    assert!(s.project_delete_group(new).unwrap_err().contains("noch verknüpft"));
    assert_eq!(links_of(&s.project_device(&id).unwrap(), free).len(), 2);

    // Alles wieder loesen: Projekt und Geraet stimmen ueberein, die neue Adresse laesst sich loeschen.
    s.project_unlink(&id, free, new).unwrap();
    let v = s.project_unlink(&id, free, known).unwrap();
    assert!(links_of(&v, free).is_empty());
    assert!(!v.modified);
    assert!(s.project_compare(&id).unwrap().changes.is_empty());
    s.project_delete_group(new).unwrap();
    assert_eq!(s.project_overview().unwrap().group_address_count, groups_before);
    assert!(s.project_delete_group(new).is_err());
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn ruhende_verknuepfungen() {
    let mut s = session();
    s.project_new("Probe");
    s.project_apply_images().unwrap();
    let id = device_id(&mut s, "1.1.9");
    let before = s.project_device(&id).unwrap();
    assert_eq!(before.dormant_links, 0);
    let linked_before = before.objects.iter().filter(|o| !o.group_addresses.is_empty()).count();

    // Eingaenge A und B ausschalten: Ihre Objekte verschwinden, die Verknuepfungen ruhen.
    let pair = params(&before.parameters).into_iter().find(|p| p.label == "Funktion Eingang A / B").unwrap().clone();
    let off = pair.options.iter().position(|o| o == "ausgeschaltet").unwrap();
    let v = s.project_set_parameter(&id, &pair.id, &pair.option_values[off]).unwrap();
    assert_eq!(v.dormant_links, 2);
    assert_eq!(v.objects.iter().filter(|o| !o.group_addresses.is_empty()).count(), linked_before - 2);
    let diff = s.project_compare(&id).unwrap();
    assert!(diff.notes.iter().any(|n| n.contains("2 Verknüpfungen")), "{:?}", diff.notes);

    // Wieder einschalten: Die Verknuepfungen gelten wieder, nichts ist verloren.
    let v = s.project_set_parameter(&id, &pair.id, &pair.raw).unwrap();
    assert_eq!(v.dormant_links, 0);
    assert!(!v.modified);

    // Ausschalten und aufraeumen: Die ruhenden Verknuepfungen sind weg, auch nach dem Wiedereinschalten.
    s.project_set_parameter(&id, &pair.id, &pair.option_values[off]).unwrap();
    assert_eq!(s.project_remove_dormant_links(&id).unwrap().dormant_links, 0);
    let v = s.project_set_parameter(&id, &pair.id, &pair.raw).unwrap();
    assert_eq!(v.objects.iter().filter(|o| !o.group_addresses.is_empty()).count(), linked_before - 2);
    assert!(v.modified);
}

#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn vorschlaege_und_mehrere_verknuepfungen_auf_einmal() {
    let mut s = session();
    s.project_new("Probe");
    s.project_apply_images().unwrap();
    let id = device_id(&mut s, "1.1.7");
    let before = s.project_device(&id).unwrap();
    assert!(before.objects.iter().all(|o| o.suggestions.is_empty()), "ohne Beschreibungen keine Vorschlaege");

    // Zwei verknuepfte 1-Bit-Objekte und ihre heutigen Adressen.
    let bits: Vec<_> = before.objects.iter().filter(|o| o.object.size_bits == Some(1) && !o.group_addresses.is_empty()).take(2).cloned().collect();
    let (a, b) = (&bits[0], &bits[1]);
    let byte_object = before.objects.iter().find(|o| o.object.size_bits == Some(8) && !o.group_addresses.is_empty()).unwrap().clone();
    // Geplante Adressen mit Verweis auf die heutigen; dazu eine Falle und eine mit falscher Laenge.
    let list = format!(
        "29/1/0;Ziel A;1.001;bisher {}\n29/1/1;Ziel B;;bisher {}\n29/1/2;Falle;;bisher {}0\n29/1/3;Ziel Byte;5.001;bisher {}\n",
        a.group_addresses[0], b.group_addresses[0], a.group_addresses[0], byte_object.group_addresses[0]
    );
    let file = std::env::temp_dir().join(format!("knx-vorschlaege-{}.csv", std::process::id()));
    std::fs::write(&file, list).unwrap();
    s.project_import_group_names(&file).unwrap();
    std::fs::remove_file(&file).unwrap();

    let view = s.project_device(&id).unwrap();
    let row = |v: &twistedgreen_api::DeviceView, n: u32| v.objects.iter().find(|o| o.object.number == n).unwrap().clone();
    let sa = row(&view, a.object.number).suggestions;
    assert_eq!(sa.len(), 1, "{sa:?}");
    assert_eq!((sa[0].address.as_str(), sa[0].name.as_str(), sa[0].datapoint.as_deref()), ("29/1/0", "Ziel A", Some("1.001")));
    assert_eq!(sa[0].because, vec![a.group_addresses[0].clone()]);
    assert_eq!(row(&view, b.object.number).suggestions[0].address, "29/1/1");
    assert_eq!(row(&view, byte_object.object.number).suggestions[0].address, "29/1/3");
    let total: usize = view.objects.iter().map(|o| o.suggestions.len()).sum();
    assert!(total >= 3);

    // Alles oder nichts: Eine Verknuepfung mit falscher Laenge laesst alle scheitern.
    let ga = |t: &str| {
        let p: Vec<u16> = t.split('/').map(|x| x.parse().unwrap()).collect();
        (p[0] << 11) | (p[1] << 8) | p[2]
    };
    let dirty = s.project_overview().unwrap().dirty;
    let error = s.project_link_many(&id, &[(a.object.number, ga("29/1/0")), (b.object.number, ga("29/1/3"))]).unwrap_err();
    assert!(error.contains(&format!("Objekt {}", b.object.number)) && error.contains("nichts übernommen"), "{error}");
    let unchanged = s.project_device(&id).unwrap();
    assert_eq!(serde_json::to_value(&unchanged.objects).unwrap(), serde_json::to_value(&view.objects).unwrap());
    assert_eq!(s.project_overview().unwrap().dirty, dirty);
    assert!(!unchanged.modified);
    // Eine Adresse, die es nicht gibt, ebenso.
    assert!(s.project_link_many(&id, &[(a.object.number, ga("29/1/9"))]).unwrap_err().contains("gibt es im Projekt nicht"));
    assert!(s.project_link_many(&id, &[]).is_err());

    // Alle passenden Vorschlaege auf einmal: hoerend dazu, die bisherige Adresse bleibt sendend.
    let after = s
        .project_link_many(&id, &[(a.object.number, ga("29/1/0")), (b.object.number, ga("29/1/1")), (byte_object.object.number, ga("29/1/3"))])
        .unwrap();
    for (o, target) in [(a, "29/1/0"), (b, "29/1/1"), (&byte_object, "29/1/3")] {
        let r = row(&after, o.object.number);
        assert_eq!(r.group_addresses.len(), o.group_addresses.len() + 1);
        assert_eq!(r.group_addresses[0], o.group_addresses[0], "sendende Adresse bleibt");
        assert!(r.group_addresses.contains(&target.to_string()));
        assert!(r.suggestions.iter().all(|x| x.address != target), "uebernommene Vorschlaege verschwinden");
    }
    assert!(after.modified);
    assert!(s.project_overview().unwrap().dirty);
    let tables: Vec<String> = s.project_compare(&id).unwrap().changes.into_iter().flat_map(|c| c.what).filter(|w| w.ends_with("tabelle")).collect();
    assert!(tables.iter().any(|t| t == "Adresstabelle") && tables.iter().any(|t| t == "Zuordnungstabelle"), "{tables:?}");
}

/// Sollstand aus Abbildern: Das Projekt bekommt den Stand eines Abbilds, das nicht vom Geraet
/// stammt; der eingelesene Stand bleibt Grundlage des Abgleichs. Massstab ist 1.1.9: Der Stand
/// nach der echten Programmierung, als Sollstand uebernommen, ergibt genau die Bytes, die damals
/// geschrieben werden mussten.
#[test]
#[ignore = "braucht private Testdaten (backups/, produktkatalog/, Smarthome_V2.knxproj)"]
fn sollstand_aus_abbildern() {
    session();
    let root = root();
    let base = std::env::temp_dir().join(format!("knx-soll-basis-{}", std::process::id()));
    let target = std::env::temp_dir().join(format!("knx-soll-ziel-{}", std::process::id()));
    for d in [&base, &target] {
        let _ = std::fs::remove_dir_all(d);
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::copy(root.join("backups/1.1.9_20261126_194546.json"), base.join("1.1.9_20261126_194546.json")).unwrap();
    std::fs::copy(root.join("backups/1.1.9_20261127_051326.json"), target.join("1.1.9_soll.json")).unwrap();
    // Werte ohne Speicher fuer den Sollstand: die der Testgrundlage, umgeschluesselt auf den neuen
    // Dateinamen; eine davon nach Parametername statt nach Ansicht-Kennung.
    let fixture: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("crates/kern/tests/daten/ets_schalter.json")).unwrap()).unwrap();
    let mut switches = fixture["1.1.9_20261127_051326.json"].as_object().unwrap().clone();
    let lib = twistedgreen_kern::library::Library::scan(&[root.join("produktkatalog")]).unwrap();
    let app = lib.load_app("M-0083_A-0030-20-FCCB").unwrap();
    if let Some((ref_id, value)) = switches.iter().next().map(|(k, v)| (k.clone(), v.clone())) {
        let r = app.refs.iter().find(|r| r.id == ref_id).unwrap();
        switches.remove(&ref_id);
        switches.insert(app.params[r.param as usize].name.clone(), value);
    }
    let switch_file = target.join("schalter.json");
    std::fs::write(&switch_file, serde_json::json!({ "1.1.9_soll.json": switches }).to_string()).unwrap();

    let mut catalogs: Vec<PathBuf> =
        std::fs::read_dir(root.join("produktkatalog")).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    catalogs.push(root.join("Smarthome_V2.knxproj"));
    let mut fixture_base = serde_json::Map::new();
    fixture_base.insert("1.1.9_20261126_194546.json".into(), fixture["1.1.9_20261126_194546.json"].clone());
    let base_switches = base.join("schalter.json");
    std::fs::write(&base_switches, serde_json::Value::Object(fixture_base).to_string()).unwrap();
    let mut s = Session::new(Sources { catalogs, dumps: Some(base.clone()), switches: Some(base_switches), project: None, gateway: None });
    s.project_new("Probe");
    s.project_apply_images().unwrap();
    let id = device_id(&mut s, "1.1.9");
    let before = s.project_device(&id).unwrap();
    assert!(!before.modified);

    let results = s.project_apply_target_images(&target, Some(&switch_file), None).unwrap();
    assert_eq!(results.len(), 1, "die Schalterdatei selbst ist kein Abbild");
    let r = &results[0];
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    assert!(r.modified);
    let compare = s.project_compare(&id).unwrap();
    assert_eq!(compare.source.as_deref(), Some("1.1.9_20261126_194546.json"), "Grundlage bleibt der eingelesene Stand");
    assert_eq!((compare.changes.len(), compare.changed_bytes), (86, 114), "dieselben Bytes wie bei der echten Programmierung");
    assert_eq!(r.changed_bytes, Some(114));
    assert!(s.project_overview().unwrap().dirty);

    // Werteliste: danach gesetzt wie von Hand, nur sichtbare Ansichten, abweichende Werte.
    let view = s.project_device(&id).unwrap();
    let p = params(&view.parameters).into_iter().find(|p| p.label == "Entprellzeit [ms]").unwrap().clone();
    let other = p.option_values.iter().find(|v| **v != p.raw).unwrap().clone();
    let values = target.join("werte.json");
    std::fs::write(&values, serde_json::json!({ "1.1.9_soll.json": { p.id.clone(): other.clone(), "gibt-es-nicht": 1 } }).to_string()).unwrap();
    let results = s.project_apply_target_images(&target, Some(&switch_file), Some(&values)).unwrap();
    assert_eq!(results.len(), 1, "auch die Werteliste ist kein Abbild");
    assert_eq!(results[0].values_set, 1);
    let after = s.project_device(&id).unwrap();
    assert_eq!(params(&after.parameters).into_iter().find(|x| x.id == p.id).unwrap().raw, other);
    assert_eq!(s.project_compare(&id).unwrap().changes.len(), 87);

    // Ein Abbild mit anderer Applikation wird nicht uebernommen.
    std::fs::copy(root.join("backups/1.1.12_20261126_195050.json"), target.join("1.1.9_falsch.json")).unwrap();
    let mut wrong: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(target.join("1.1.9_falsch.json")).unwrap()).unwrap();
    wrong["pa"] = "1.1.9".into();
    std::fs::write(target.join("1.1.9_falsch.json"), wrong.to_string()).unwrap();
    let results = s.project_apply_target_images(&target, Some(&switch_file), None).unwrap();
    assert_eq!(results.len(), 1);
    assert!(s.project_overview().unwrap().notes.iter().any(|n| n.contains("1.1.9_falsch.json") && n.contains("Nicht übernommen")));
    std::fs::remove_dir_all(&base).unwrap();
    std::fs::remove_dir_all(&target).unwrap();
}

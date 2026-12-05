//! Die sicherheitskritische Kette mit einem selbst geschriebenen Testkatalog (`tests/daten/testkatalog`):
//! Katalog lesen, Speicherabbild und Tabellen bauen, Plan der Programmierung, Ergebnis des Plans.
//!
//! Anders als die Tests mit echten Geraeten laufen diese ueberall, auch in der CI. Der Katalog ist
//! erfunden (Hersteller M-7FFE); er belegt nicht, dass echte Geraete richtig programmiert werden,
//! faengt aber jede Aenderung ab, die Abbild oder Plan unbemerkt veraendert.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use twistedgreen_kern::build::{Built, build_image};
use twistedgreen_kern::download::{Mode, Op, apply, plan};
use twistedgreen_kern::eval::{Value, Values, evaluate};
use twistedgreen_kern::image::{DeviceMemory, check_image};
use twistedgreen_kern::library::Library;
use twistedgreen_kern::master::Master;
use twistedgreen_kern::model::AppProgram;

const APP: &str = "M-7FFE_A-0001-10-0000";
/// Physikalische Adresse 1.1.12.
const PA: u16 = 0x110C;
const PARAMS: u32 = 0x4400;

/// Packt den Testkatalog in ein Archiv, wie es die Hersteller liefern, und liest es ein.
fn load() -> (AppProgram, Master) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/daten/testkatalog");
    // Je Aufruf eine eigene Datei: Die Tests laufen parallel im selben Prozess.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let file = std::env::temp_dir().join(format!("twistedgreen-testkatalog-{}-{n}.knxprod", std::process::id()));
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for name in ["knx_master.xml".to_string(), format!("M-7FFE/{APP}.xml")] {
        zip.start_file(name.as_str(), options).unwrap();
        zip.write_all(&std::fs::read(src.join(&name)).unwrap()).unwrap();
    }
    zip.finish().unwrap();
    let lib = Library::scan(&[PathBuf::from(&file)]).unwrap();
    let master = lib.load_master().unwrap();
    let app = lib.load_app(APP).unwrap();
    let _ = std::fs::remove_file(&file);
    (app, master)
}

/// Stelle der Ansicht, deren Kennung so endet (z. B. `_P-2_R-1`).
fn r(app: &AppProgram, suffix: &str) -> u32 {
    app.refs.iter().position(|r| r.id.ends_with(suffix)).unwrap_or_else(|| panic!("Ansicht {suffix}")) as u32
}

fn build(app: &AppProgram, master: &Master, values: &Values, links: &BTreeMap<u32, Vec<u16>>) -> Result<Built, String> {
    let ev = evaluate(app, values)?;
    build_image(app, master, values, &ev, PA, links, None)
}

/// Kanal A schaltet auf 1/0/1 und meldet seinen Zustand auf 1/0/2; der Status hoert zusaetzlich auf 1/0/1.
fn links() -> BTreeMap<u32, Vec<u16>> {
    BTreeMap::from([(0, vec![0x0801]), (1, vec![0x0802, 0x0801])])
}

#[test]
fn katalog_wird_gelesen() {
    let (app, master) = load();
    assert_eq!(app.mask_version, "MV-0705");
    assert_eq!((app.params.len(), app.refs.len(), app.com_objects.len()), (3, 3, 3));
    assert!(master.mask("MV-0705").is_some());
}

#[test]
fn abbild_mit_tabellen_und_parametern() {
    let (app, master) = load();
    let values = Values::defaults(&app).unwrap();
    let built = build(&app, &master, &values, &links()).unwrap();
    let mem = &built.memory.segments;
    assert_eq!(mem.keys().copied().collect::<Vec<_>>(), vec![0x4000, 0x4100, 0x4400]);

    // Adresstabelle (AddressTable_Bcu1): Anzahl einschliesslich der eigenen Adresse, dann die
    // Gruppenadressen aufsteigend.
    assert_eq!(mem[&0x4000][..7], [3, 0x11, 0x0C, 0x08, 0x01, 0x08, 0x02]);
    // Zuordnungstabelle (AssociationTable_M112): erst je Objekt die sendende Adresse, dann die hoerenden.
    assert_eq!(mem[&0x4100][..7], [3, 1, 0, 2, 1, 1, 1]);
    // Vorgabewerte der Parameter: Kanal B aus, Verzoegerungen 30 und 10.
    assert_eq!(mem[&PARAMS][16..19], [0, 30, 10]);

    // Rueckweg: Das Abbild ergibt dieselben Tabellen und Werte.
    let device = DeviceMemory { segments: built.memory.segments.clone() };
    let report = check_image(&app, &master, &device).unwrap();
    let at = report.address_table.unwrap();
    assert_eq!((at.individual_address, at.group_addresses), (PA, vec![0x0801, 0x0802]));
    assert_eq!(report.association_table.unwrap().entries, vec![(1, 0), (2, 1), (1, 1)]);
    let objects = report.object_table.unwrap().entries;
    // Objekt 2 (Kanal B) ist abgeschaltet: ohne Kommunikation; die beiden aktiven mit.
    assert!(objects[0].config & 0x04 != 0 && objects[1].config & 0x04 != 0);
    assert_eq!(objects[2].config & 0x04, 0);
    let read = Values::from_device(&app, &device, &[]).unwrap();
    assert_eq!(read.get(r(&app, "_P-2_R-1")), values.get(r(&app, "_P-2_R-1")));
}

#[test]
fn abgeschaltetes_objekt_laesst_sich_nicht_verknuepfen() {
    let (app, master) = load();
    let mut values = Values::defaults(&app).unwrap();
    let mut links = links();
    links.insert(2, vec![0x0803]);
    let e = build(&app, &master, &values, &links).unwrap_err();
    assert!(e.contains("nicht aktiv"), "{e}");

    // Kanal B eingeschaltet: Objekt 2 ist aktiv und kommt mit seiner Adresse in die Tabellen.
    values.set(r(&app, "_P-1_R-1"), Value::Int(1));
    let built = build(&app, &master, &values, &links).unwrap();
    assert_eq!(built.memory.segments[&PARAMS][16], 1);
    assert_eq!(built.memory.segments[&0x4000][0], 4);
}

#[test]
fn plan_vollstaendig_ergibt_das_abbild() {
    let (app, master) = load();
    let values = Values::defaults(&app).unwrap();
    let built = build(&app, &master, &values, &links()).unwrap();
    let p = plan(&app, &master, &built, None, Mode::Full).unwrap();
    assert_eq!(p.bytes, 3 * 32);

    // Ablauf laut Ladeprozedur: verbinden, freischalten, Geraet pruefen, entladen, je Bereich laden,
    // neu starten, trennen.
    assert!(matches!(p.ops[0], Op::Connect));
    assert!(matches!(p.ops[1], Op::Authorize { .. }));
    assert!(matches!(&p.ops[2], Op::CompareProperty { object: 0, property: 78, expected, .. } if expected == &[0, 0, 0, 0, 0, 1]));
    assert!(matches!(p.ops[p.ops.len() - 2], Op::Restart));
    assert!(matches!(p.ops[p.ops.len() - 1], Op::Disconnect));
    let writes: Vec<u32> = p.ops.iter().filter_map(|o| if let Op::WriteMemory { address, .. } = o { Some(*address) } else { None }).collect();
    assert_eq!(writes, vec![0x4000, 0x4100, 0x4400]);
    // Erst entladen, dann schreiben: Kein Speicher wird beschrieben, solange die Applikation laeuft.
    let first_write = p.ops.iter().position(|o| matches!(o, Op::WriteMemory { .. })).unwrap();
    let unloads = p.ops[..first_write].iter().filter(|o| matches!(o, Op::LoadControl { text, .. } if text == "entladen")).count();
    assert_eq!(unloads, 3);

    // Ein leeres Geraet hat nach dem Plan genau das Abbild im Speicher.
    let mut device = DeviceMemory { segments: built.memory.segments.iter().map(|(a, d)| (*a, vec![0xFF; d.len()])).collect() };
    apply(&p, &mut device).unwrap();
    assert_eq!(device.segments, built.memory.segments);
}

#[test]
fn plan_nur_aenderungen_schreibt_nur_den_geaenderten_wert() {
    let (app, master) = load();
    let mut values = Values::defaults(&app).unwrap();
    let before = build(&app, &master, &values, &links()).unwrap();
    let mut device = DeviceMemory { segments: before.memory.segments.clone() };

    // Ohne bekannten Stand des Geraets gibt es keinen Plan "nur Aenderungen".
    assert!(plan(&app, &master, &before, None, Mode::Changes).is_err());
    // Stimmt alles ueberein, wird nichts geschrieben.
    assert_eq!(plan(&app, &master, &before, Some(&device), Mode::Changes).unwrap().bytes, 0);

    values.set(r(&app, "_P-2_R-1"), Value::Int(60));
    let after = build(&app, &master, &values, &links()).unwrap();
    let p = plan(&app, &master, &after, Some(&device), Mode::Changes).unwrap();
    let writes: Vec<(u32, Vec<u8>)> =
        p.ops.iter().filter_map(|o| if let Op::WriteMemory { address, data } = o { Some((*address, data.clone())) } else { None }).collect();
    assert_eq!(writes, vec![(PARAMS + 17, vec![60])]);
    apply(&p, &mut device).unwrap();
    assert_eq!(device.segments, after.memory.segments);
}

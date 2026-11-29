//! Diagnose: Objekttabelle eines Abbilds neben Auslieferungszustand und Auswertung.
//! Aufruf: cargo run --release --example objekte -- <abbild.json> <schalter.json> <kataloge...>
use std::path::PathBuf;

use twistedgreen_kern::eval::{Value, Values, evaluate};
use twistedgreen_kern::image::{DeviceMemory, check_image};
use twistedgreen_kern::library::Library;
use twistedgreen_kern::tables::decode_object_table;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dump = PathBuf::from(&args[1]);
    let schalter: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let lib = Library::scan(&args[3..].iter().map(PathBuf::from).collect::<Vec<_>>()).unwrap();
    let master = lib.load_master().unwrap();
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&dump).unwrap()).unwrap();
    let app = lib.load_app(json["app"].as_str().unwrap()).unwrap();
    let mut mem = DeviceMemory::default();
    for (a, d) in json["segments"].as_object().unwrap() {
        mem.segments.insert(u32::from_str_radix(a, 16).unwrap(), hex(d.as_str().unwrap()));
    }
    let name = dump.file_name().unwrap().to_string_lossy().into_owned();
    let mut only = Vec::new();
    if let Some(map) = schalter.get(&name).and_then(|v| v.as_object()) {
        for (id, v) in map {
            let idx = app.refs.iter().position(|r| r.id == *id).unwrap();
            only.push((idx as u32, Value::Int(v.as_i64().unwrap())));
            let p = &app.params[app.refs[idx].param as usize];
            println!("Schalter {} ({}) = {}", p.name, id.rsplit('_').next().unwrap(), v);
        }
    }
    let values = Values::from_device(&app, &mem, &only).unwrap();
    let ev = evaluate(&app, &values).unwrap();
    let report = check_image(&app, &master, &mem).unwrap();
    let table = report.object_table.unwrap();
    let t = app.com_object_table.as_ref().unwrap();
    let default = decode_object_table("GroupObjectTable_M112", &app.segments[t.segment.unwrap() as usize].data[t.offset as usize..]).unwrap();
    let linked: Vec<u16> = report.association_table.unwrap().entries.iter().map(|e| e.1).collect();
    let (lo, hi): (usize, usize) = (args.get(0).map(|_| 0).unwrap(), table.entries.len());
    for i in lo..hi {
        let active: Vec<String> = ev
            .active_com_refs
            .iter()
            .filter(|r| app.com_objects[app.com_refs[**r as usize].com_object as usize].number == i as u32)
            .map(|r| {
                let cr = &app.com_refs[*r as usize];
                let co = &app.com_objects[cr.com_object as usize];
                format!(
                    "{} \"{}\" R{:?} W{:?} T{:?} U{:?}",
                    cr.id.rsplit('_').next().unwrap(),
                    cr.function_text.as_deref().unwrap_or(&co.function_text),
                    cr.flags.read.or(co.flags.read),
                    cr.flags.write.or(co.flags.write),
                    cr.flags.transmit.or(co.flags.transmit),
                    cr.flags.update.or(co.flags.update)
                )
            })
            .collect();
        println!(
            "KO {i:3} Geraet {:02x}/{:02x}  Auslieferung {:02x}/{:02x}  {} aktiv: {:?}",
            table.entries[i].config,
            table.entries[i].type_code,
            default.entries[i].config,
            default.entries[i].type_code,
            if linked.contains(&(i as u16)) { "verknuepft" } else { "          " },
            active
        );
    }
}

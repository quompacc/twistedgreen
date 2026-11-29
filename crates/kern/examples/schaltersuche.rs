//! Diagnose: Welche einzelne Aenderung an einer Ansicht ohne Speicher bringt die Objekttabelle
//! eines Abbilds zur Deckung?
//! Aufruf: cargo run --release --example schaltersuche -- <abbild.json> <schalter.json> <kataloge...>
use std::path::PathBuf;

use twistedgreen_kern::eval::{Value, Values, evaluate};
use twistedgreen_kern::image::{DeviceMemory, check_image, check_objects};
use twistedgreen_kern::library::Library;
use twistedgreen_kern::model::{DynItem, Location, TypeKind};

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn choose_refs(items: &[DynItem], out: &mut Vec<u32>) {
    for i in items {
        match i {
            DynItem::Choose(c) => {
                out.push(c.param_ref);
                c.whens.iter().for_each(|w| choose_refs(&w.items, out));
            }
            DynItem::Block(b) => choose_refs(&b.items, out),
            DynItem::Channel(c) => choose_refs(&c.items, out),
            DynItem::IndependentBlock(v) => choose_refs(v, out),
            _ => {}
        }
    }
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
            only.push((app.refs.iter().position(|r| r.id == *id).unwrap() as u32, Value::Int(v.as_i64().unwrap())));
        }
    }
    let base = Values::from_device(&app, &mem, &only).unwrap();
    let report = check_image(&app, &master, &mem).unwrap();
    let errors = |values: &Values| {
        let oc = check_objects(&app, &master, &evaluate(&app, values).unwrap(), &report).unwrap();
        oc.active_wrong.len() + oc.inactive_wrong.len() + oc.linked_but_inactive.len()
    };
    let start = errors(&base);
    println!("Ausgangslage: {start} abweichende Objekte");
    let mut refs = Vec::new();
    choose_refs(&app.dynamic, &mut refs);
    refs.sort();
    refs.dedup();
    // Ansichten desselben Parameters gehoeren zusammen: Sie stehen im Projekt fuer denselben Schalter.
    let mut params: Vec<u32> = refs.iter().map(|r| app.refs[*r as usize].param).collect();
    params.sort();
    params.dedup();
    for pidx in params {
        let p = &app.params[pidx as usize];
        if !matches!(p.location, Location::None) || p.union.is_some() {
            continue;
        }
        let TypeKind::Restriction { enums, .. } = &app.types[p.type_idx as usize].kind else { continue };
        let own: Vec<u32> = (0..app.refs.len() as u32).filter(|r| app.refs[*r as usize].param == pidx).collect();
        for e in enums {
            let mut v = base.clone();
            for r in &own {
                v.set(*r, Value::Int(e.value));
            }
            let n = errors(&v);
            if n < start {
                println!("  {} = {} ({:?}; bisher {:?}) -> {n} Abweichungen", p.name, e.value, e.text, base.get(own[0]));
            }
        }
    }
}

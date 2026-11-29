//! Diagnose: Laesst sich jede Applikation der Kataloge mit ihren Vorgabewerten auswerten?
//! Aufruf: cargo run --release --example auswertung_alle -- <kataloge...>
use std::collections::BTreeMap;
use std::path::PathBuf;

use twistedgreen_kern::eval::{Values, evaluate};
use twistedgreen_kern::library::Library;
use twistedgreen_kern::view::build_view;

fn main() {
    let lib = Library::scan(&std::env::args().skip(1).map(PathBuf::from).collect::<Vec<_>>()).unwrap();
    let ids: Vec<String> = lib.app_ids().map(str::to_string).collect();
    let (mut ok, mut visible, mut objects) = (0usize, 0usize, 0usize);
    let mut errors: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for id in &ids {
        let result = lib.load_app(id).and_then(|app| {
            let values = Values::defaults(&app)?;
            let ev = evaluate(&app, &values)?;
            build_view(&app, &values, &app.default_language)?;
            Ok((ev.visible.iter().filter(|v| **v).count(), ev.active_com_refs.len()))
        });
        match result {
            Ok((v, o)) => {
                ok += 1;
                visible += v;
                objects += o;
            }
            Err(e) => {
                // Ids und Zahlen aus der Meldung nehmen, damit gleichartige Fehler zusammenfallen.
                let key: String = e.split(": ").last().unwrap_or(&e).chars().filter(|c| !c.is_ascii_digit()).take(70).collect();
                let entry = errors.entry(key).or_insert((0, e.clone()));
                entry.0 += 1;
            }
        }
    }
    println!("{} Applikationen, auswertbar: {ok} ({visible} sichtbare Parameter, {objects} aktive Objekte)", ids.len());
    for (_, (n, example)) in errors {
        println!("  {n:4}x  {}", example.chars().take(170).collect::<String>());
    }
}

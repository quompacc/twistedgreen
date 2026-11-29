//! Jeder Katalog im Bestand muss vollstaendig verstanden werden: kein unbekanntes Element,
//! kein unbekanntes Attribut, kein Verweis ins Leere.

use std::path::{Path, PathBuf};

use twistedgreen_kern::archive::check_archive;

fn collect(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if recursive {
                collect(&p, recursive, out);
            }
        } else if p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("knxprod") || e.eq_ignore_ascii_case("knxproj")) {
            out.push(p);
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn assert_clean(files: Vec<PathBuf>) {
    let mut failures = Vec::new();
    for f in &files {
        let check = check_archive(f);
        for ((kind, context, name), entry) in &check.cx.problems {
            failures.push(format!("{}: {} {context}/{name} ({}x), z. B. {}", f.display(), kind.label(), entry.count, entry.example));
        }
    }
    assert!(failures.is_empty(), "{} Befunde:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn eigene_kataloge_ohne_befund() {
    // Herstellerkataloge duerfen nicht weiterverteilt werden und liegen deshalb nicht im
    // oeffentlichen Repo. Fehlen sie, prueft der Test nichts.
    if !root().join("produktkatalog").exists() {
        eprintln!("produktkatalog/ fehlt - uebersprungen");
        return;
    }
    let mut files = Vec::new();
    collect(&root().join("produktkatalog"), false, &mut files);
    files.push(root().join("Smarthome_V2.knxproj"));
    assert!(files.len() > 10, "Kataloge nicht gefunden");
    assert_clean(files);
}

/// Die Kataloge anderer Hersteller liegen nicht im Repo. Fehlen sie, prueft der Test nichts.
#[test]
fn fremdkataloge_ohne_befund() {
    let mut files = Vec::new();
    collect(&root().join("produktkatalog/hersteller"), true, &mut files);
    if files.is_empty() {
        eprintln!("produktkatalog/hersteller ist leer - uebersprungen");
        return;
    }
    assert_clean(files);
}

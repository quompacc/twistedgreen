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
#[ignore = "braucht private Testdaten (produktkatalog/)"]
fn eigene_kataloge_ohne_befund() {
    // Herstellerkataloge duerfen nicht weiterverteilt werden und liegen deshalb nicht im
    // oeffentlichen Repo.
    assert!(root().join("produktkatalog").exists(), "produktkatalog/ fehlt (privat, siehe README › Tests)");
    let mut files = Vec::new();
    collect(&root().join("produktkatalog"), false, &mut files);
    files.push(root().join("Smarthome_V2.knxproj"));
    assert!(files.len() > 10, "Kataloge nicht gefunden");
    assert_clean(files);
}

/// Die Kataloge anderer Hersteller liegen nicht im Repo.
#[test]
#[ignore = "braucht private Testdaten (produktkatalog/hersteller/)"]
fn fremdkataloge_ohne_befund() {
    let mut files = Vec::new();
    collect(&root().join("produktkatalog/hersteller"), true, &mut files);
    assert!(!files.is_empty(), "produktkatalog/hersteller/ ist leer (privat, siehe README › Tests)");
    assert_clean(files);
}

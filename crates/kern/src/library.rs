//! Katalog-Bibliothek: findet Applikationsprogramme und die Stammdaten in einer Menge von
//! Archiven und laedt sie bei Bedarf.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::app::read_application;
use crate::archive::{Archive, FileKind, classify};
use crate::diag::Cx;
use crate::hardware::{CatalogSection, read_catalog, read_hardware};
use crate::master::{Master, read_master};
use crate::model::AppProgram;

#[derive(Debug, Default)]
pub struct Library {
    /// Applikations-Id -> (Archiv, Dateiname im Archiv)
    apps: BTreeMap<String, (PathBuf, String)>,
    /// (Version der Stammdaten, Archiv)
    masters: Vec<(u32, PathBuf)>,
    /// (Archiv, Herstellerordner) mit Katalog- und Hardwaredatei
    catalogs: Vec<(PathBuf, String)>,
}

/// Ein Produkt aus dem Katalog eines Herstellers.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogProduct {
    /// Hersteller-Id, z. B. `M-0083`.
    pub manufacturer: String,
    /// Rubriken des Katalogs von oben nach unten.
    pub sections: Vec<String>,
    pub name: String,
    pub order_number: String,
    pub description: Option<String>,
    /// Applikationsprogramme, die zu diesem Produkt gehoeren.
    pub applications: Vec<String>,
    /// Dateiname des Archivs, aus dem der Eintrag stammt.
    pub archive: String,
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect();
        entries.sort();
        for e in entries {
            collect(&e, out);
        }
    } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("knxprod") || e.eq_ignore_ascii_case("knxproj")) {
        out.push(path.to_path_buf());
    }
}

/// Liest `Version="..."` aus dem Kopf von `knx_master.xml`, ohne die Datei ganz zu lesen.
fn master_version(text: &str) -> Option<u32> {
    let head = &text[..text.len().min(4000)];
    let at = head.find("<MasterData")?;
    let rest = &head[at..];
    let v = rest.find("Version=\"")? + 9;
    rest[v..].split('"').next()?.parse().ok()
}

impl Library {
    /// Durchsucht Dateien und Ordner (rekursiv) nach Katalog- und Projektarchiven.
    pub fn scan(paths: &[PathBuf]) -> Result<Self, String> {
        let mut files = Vec::new();
        for p in paths {
            collect(p, &mut files);
        }
        if files.is_empty() {
            return Err("Keine .knxprod- oder .knxproj-Dateien gefunden.".into());
        }
        let mut lib = Library::default();
        for f in files {
            let mut ar = Archive::open(&f)?;
            for name in ar.names.clone() {
                match classify(&name) {
                    FileKind::Application => {
                        let base = name.rsplit('/').next().unwrap_or(&name);
                        let id = base.trim_end_matches(".xml").to_string();
                        lib.apps.entry(id).or_insert_with(|| (f.clone(), name.clone()));
                    }
                    FileKind::Catalog => {
                        let folder = name.split('/').next().unwrap_or("").to_string();
                        lib.catalogs.push((f.clone(), folder));
                    }
                    FileKind::Master => {
                        if let Some(v) = ar.read_text(&name).ok().as_deref().and_then(master_version) {
                            lib.masters.push((v, f.clone()));
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(lib)
    }

    /// Alle Produkte aus den Katalogen in der gewuenschten Sprache. Eintraege, die sich nicht
    /// lesen lassen, werden gezaehlt und ausgelassen: Der Katalog-Browser soll trotzdem nutzbar
    /// sein, die strenge Pruefung ist Sache von `check_archive`.
    pub fn catalog_products(&self, lang: &str) -> (Vec<CatalogProduct>, usize) {
        let mut out = Vec::new();
        let mut unreadable = 0;
        for (path, folder) in &self.catalogs {
            let Ok(mut ar) = Archive::open(path) else {
                unreadable += 1;
                continue;
            };
            let (Ok(cat_text), Ok(hw_text)) = (ar.read_text(&format!("{folder}/Catalog.xml")), ar.read_text(&format!("{folder}/Hardware.xml")))
            else {
                unreadable += 1;
                continue;
            };
            let mut cx = Cx::new(path.display().to_string());
            let cat = read_catalog(&cat_text, &mut cx);
            let hw = read_hardware(&hw_text, &mut cx);
            // Produkt-Id -> (Text, Bestellnummer); Hardware2Program-Id -> Applikationen
            let mut products = std::collections::HashMap::new();
            let mut programs = std::collections::HashMap::new();
            for h in &hw.hardware {
                for p in &h.products {
                    let text = hw.translations.get(lang, &p.id, "Text").unwrap_or(&p.text).to_string();
                    products.insert(p.id.as_str(), (text, p.order_number.clone()));
                }
                for h2p in &h.programs {
                    programs.insert(h2p.id.as_str(), h2p.application_programs.clone());
                }
            }
            let archive = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            fn walk(
                sec: &CatalogSection,
                path: &mut Vec<String>,
                cat: &crate::hardware::CatalogFile,
                lang: &str,
                products: &std::collections::HashMap<&str, (String, String)>,
                programs: &std::collections::HashMap<&str, Vec<String>>,
                archive: &str,
                out: &mut Vec<CatalogProduct>,
            ) {
                path.push(cat.translations.get(lang, &sec.id, "Name").unwrap_or(&sec.name).to_string());
                for item in &sec.items {
                    let (text, order_number) = products.get(item.product_ref.as_str()).cloned().unwrap_or_default();
                    let name = cat.translations.get(lang, &item.id, "Name").unwrap_or(&item.name).to_string();
                    out.push(CatalogProduct {
                        manufacturer: cat.manufacturer.clone(),
                        sections: path.clone(),
                        name: if name.is_empty() { text } else { name },
                        order_number,
                        description: cat
                            .translations
                            .get(lang, &item.id, "VisibleDescription")
                            .map(str::to_string)
                            .or_else(|| item.visible_description.clone()),
                        applications: programs.get(item.hardware2program_ref.as_str()).cloned().unwrap_or_default(),
                        archive: archive.to_string(),
                    });
                }
                for sub in &sec.sections {
                    walk(sub, path, cat, lang, products, programs, archive, out);
                }
                path.pop();
            }
            for sec in &cat.sections {
                walk(sec, &mut Vec::new(), &cat, lang, &products, &programs, &archive, &mut out);
            }
        }
        (out, unreadable)
    }

    /// Ist die Applikation in einem der Archive enthalten?
    pub fn has_app(&self, id: &str) -> bool {
        self.apps.contains_key(id)
    }

    pub fn app_ids(&self) -> impl Iterator<Item = &str> {
        self.apps.keys().map(String::as_str)
    }

    /// Laedt ein Applikationsprogramm. Enthaelt es etwas, das der Kern nicht versteht, ist das
    /// ein Fehler: Mit einem nur halb verstandenen Katalog wird nicht weitergearbeitet.
    pub fn load_app(&self, id: &str) -> Result<AppProgram, String> {
        let (path, name) = self.apps.get(id).ok_or_else(|| format!("Applikation {id} ist in keinem Katalog enthalten"))?;
        let text = Archive::open(path)?.read_text(name)?;
        let mut cx = Cx::new(format!("{}!{name}", path.display()));
        let app = read_application(&text, &mut cx).into_iter().find(|a| a.id == id);
        if !cx.is_clean() {
            let list: Vec<String> = cx
                .problems
                .iter()
                .take(8)
                .map(|((kind, ctx, name), e)| format!("{} {ctx}/{name} ({}x)", kind.label(), e.count))
                .collect();
            return Err(format!("Applikation {id} wird nicht vollstaendig verstanden: {}", list.join("; ")));
        }
        app.ok_or_else(|| format!("Applikation {id} steht nicht in {name}"))
    }

    /// Laedt die neuesten Stammdaten, die in den Archiven vorkommen.
    pub fn load_master(&self) -> Result<Master, String> {
        let (version, path) =
            self.masters.iter().max_by_key(|(v, _)| *v).ok_or("In den Archiven fehlt knx_master.xml")?;
        let text = Archive::open(path)?.read_text("knx_master.xml")?;
        let mut cx = Cx::new(format!("{}!knx_master.xml", path.display()));
        let master = read_master(&text, &mut cx);
        if !cx.is_clean() {
            return Err(format!("knx_master.xml (Version {version}) wird nicht vollstaendig verstanden"));
        }
        master.ok_or_else(|| "knx_master.xml nicht lesbar".to_string())
    }
}

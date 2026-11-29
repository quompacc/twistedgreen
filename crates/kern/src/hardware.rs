//! `Hardware.xml` und `Catalog.xml`: Welche Produkte ein Hersteller anbietet und welches
//! Applikationsprogramm zu welcher Hardware gehoert. Das ist die Grundlage der Produktauswahl.

use roxmltree::Document;
use serde::Serialize;

use crate::app::read_languages;
use crate::diag::{Cx, Kind};
use crate::model::Translations;
use crate::xml::El;

#[derive(Debug, Default, Serialize)]
pub struct HardwareFile {
    pub manufacturer: String,
    pub hardware: Vec<Hardware>,
    pub translations: Translations,
}

#[derive(Debug, Serialize)]
pub struct Hardware {
    pub id: String,
    pub name: String,
    pub serial_number: String,
    pub version_number: u32,
    pub bus_current: Option<f64>,
    pub has_individual_address: bool,
    pub has_application_program: bool,
    pub is_coupler: bool,
    pub is_ip_enabled: bool,
    pub is_power_supply: bool,
    /// Der Hersteller erklaert: Dieses Geraet laesst sich nur mit seinem ETS-Plug-in laden.
    pub no_download_without_plugin: bool,
    pub original_manufacturer: Option<String>,
    /// Besondere Geraetearten, z. B. `IsChoke`, `IsCable`, `IsAccessory`.
    pub traits: Vec<String>,
    pub products: Vec<Product>,
    pub programs: Vec<Hardware2Program>,
}

#[derive(Debug, Serialize)]
pub struct Product {
    pub id: String,
    pub text: String,
    pub order_number: String,
    pub is_rail_mounted: bool,
    pub width_in_millimeter: Option<f64>,
    pub default_language: Option<String>,
    pub visible_description: Option<String>,
    /// Freie Zusatzangaben des Herstellers (Name, Wert).
    pub attributes: Vec<(String, String)>,
}

/// Verbindet eine Hardware mit einem Applikationsprogramm.
#[derive(Debug, Serialize)]
pub struct Hardware2Program {
    pub id: String,
    pub medium_types: Vec<String>,
    pub application_programs: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct CatalogFile {
    pub manufacturer: String,
    pub sections: Vec<CatalogSection>,
    pub translations: Translations,
}

#[derive(Debug, Serialize)]
pub struct CatalogSection {
    pub id: String,
    pub name: String,
    pub number: String,
    pub visible_description: Option<String>,
    pub sections: Vec<CatalogSection>,
    pub items: Vec<CatalogItem>,
}

#[derive(Debug, Serialize)]
pub struct CatalogItem {
    pub id: String,
    pub name: String,
    pub number: String,
    pub product_ref: String,
    pub hardware2program_ref: String,
    pub visible_description: Option<String>,
}

/// Oeffnet die uebliche Huelle `KNX/ManufacturerData/Manufacturer` und ruft `f` je Abschnitt.
fn each_section(xml: &str, cx: &mut Cx, mut f: impl FnMut(&str, &El, &mut Cx)) {
    let doc = match Document::parse(xml) {
        Ok(d) => d,
        Err(err) => {
            cx.problem(Kind::Unreadable, "XML", &err.to_string(), String::new);
            return;
        }
    };
    let root = El::new(doc.root_element());
    if root.name() != "KNX" {
        root.unknown(cx);
        return;
    }
    root.ignore(cx, &["CreatedBy", "ToolVersion"], "Herkunft der Datei");
    root.done(cx);
    for md in root.kids() {
        if md.name() != "ManufacturerData" {
            md.unknown(cx);
            continue;
        }
        md.done(cx);
        for man in md.kids() {
            if man.name() != "Manufacturer" {
                man.unknown(cx);
                continue;
            }
            let id = man.req("RefId", cx);
            man.done(cx);
            for sec in man.kids() {
                f(id, &sec, cx);
            }
        }
    }
}

pub fn read_hardware(xml: &str, cx: &mut Cx) -> HardwareFile {
    let mut out = HardwareFile::default();
    each_section(xml, cx, |man, sec, cx| {
        out.manufacturer = man.to_string();
        match sec.name() {
            "Hardware" => {
                sec.done(cx);
                for h in sec.kids() {
                    if h.name() == "Hardware" { out.hardware.push(read_hw(&h, cx)) } else { h.unknown(cx) }
                }
            }
            "Languages" => out.translations = read_languages(sec, cx),
            _ => sec.unknown(cx),
        }
    });
    out
}

fn registration(r: &El, cx: &mut Cx) {
    r.ignore(
        cx,
        &["RegistrationDate", "RegistrationNumber", "RegistrationSignature", "RegistrationStatus", "OriginalRegistrationNumber"],
        "Zertifizierungsangaben der KNX Association",
    );
    r.leaf(cx);
}

fn read_hw(h: &El, cx: &mut Cx) -> Hardware {
    let mut hw = Hardware {
        id: h.req_string("Id", cx),
        name: h.req_string("Name", cx),
        serial_number: h.req_string("SerialNumber", cx),
        version_number: h.req_num("VersionNumber", cx),
        bus_current: h.num("BusCurrent", cx),
        has_individual_address: h.flag("HasIndividualAddress", cx).unwrap_or(false),
        has_application_program: h.flag("HasApplicationProgram", cx).unwrap_or(false),
        is_coupler: h.flag("IsCoupler", cx).unwrap_or(false),
        is_ip_enabled: h.flag("IsIPEnabled", cx).unwrap_or(false),
        is_power_supply: h.flag("IsPowerSupply", cx).unwrap_or(false),
        no_download_without_plugin: h.flag("NoDownloadWithoutPlugin", cx).unwrap_or(false),
        original_manufacturer: h.opt_string("OriginalManufacturer"),
        traits: vec![],
        products: vec![],
        programs: vec![],
    };
    for key in [
        "HasApplicationProgram2",
        "IsAccessory",
        "IsCable",
        "IsChoke",
        "IsPowerLineRepeater",
        "IsPowerLineSignalFilter",
        "IsRFRetransmitter",
    ] {
        if h.flag(key, cx) == Some(true) {
            hw.traits.push(key.to_string());
        }
    }
    h.ignore(cx, &["NonRegRelevantDataVersion"], "Versionszaehler der ETS");
    h.ignore(cx, &["RFRxCapabilities", "RFTxCapabilities", "Tp256"], "Funk- und Segmenteigenschaften (noch nicht ausgewertet)");
    h.done(cx);
    for sec in h.kids() {
        match sec.name() {
            "Products" => {
                sec.done(cx);
                for p in sec.kids() {
                    if p.name() != "Product" {
                        p.unknown(cx);
                        continue;
                    }
                    let mut product = Product {
                        id: p.req_string("Id", cx),
                        text: p.req_string("Text", cx),
                        order_number: p.req_string("OrderNumber", cx),
                        is_rail_mounted: p.flag("IsRailMounted", cx).unwrap_or(false),
                        width_in_millimeter: p.num("WidthInMillimeter", cx),
                        default_language: p.opt_string("DefaultLanguage"),
                        visible_description: p.opt_string("VisibleDescription"),
                        attributes: vec![],
                    };
                    p.ignore(cx, &["Hash"], "Pruefsumme der ETS");
                    p.ignore(cx, &["NonRegRelevantDataVersion"], "Versionszaehler der ETS");
                    p.done(cx);
                    for r in p.kids() {
                        match r.name() {
                            "RegistrationInfo" => registration(&r, cx),
                            "Attributes" => {
                                r.done(cx);
                                for a in r.kids() {
                                    if a.name() != "Attribute" {
                                        a.unknown(cx);
                                        continue;
                                    }
                                    a.ignore(cx, &["Id"], "Id wird nicht referenziert");
                                    product.attributes.push((a.req_string("Name", cx), a.req_string("Value", cx)));
                                    a.leaf(cx);
                                }
                            }
                            _ => r.unknown(cx),
                        }
                    }
                    hw.products.push(product);
                }
            }
            "Hardware2Programs" => {
                sec.done(cx);
                for p in sec.kids() {
                    if p.name() != "Hardware2Program" {
                        p.unknown(cx);
                        continue;
                    }
                    let mut h2p = Hardware2Program {
                        id: p.req_string("Id", cx),
                        medium_types: p.req("MediumTypes", cx).split_whitespace().map(str::to_string).collect(),
                        application_programs: vec![],
                    };
                    p.ignore(cx, &["Hash", "CheckSums", "LoadedImage"], "Pruefsummen der ETS");
                    p.ignore(
                        cx,
                        &["RFRxCapabilities", "RFTxCapabilities", "CouplerCapabilities", "SleepCycleTimeSeconds"],
                        "Funk- und Kopplereigenschaften (noch nicht ausgewertet)",
                    );
                    p.done(cx);
                    for r in p.kids() {
                        match r.name() {
                            "ApplicationProgramRef" => {
                                h2p.application_programs.push(r.req_string("RefId", cx));
                                r.leaf(cx);
                            }
                            "RegistrationInfo" => registration(&r, cx),
                            _ => r.unknown(cx),
                        }
                    }
                    hw.programs.push(h2p);
                }
            }
            _ => sec.unknown(cx),
        }
    }
    hw
}

pub fn read_catalog(xml: &str, cx: &mut Cx) -> CatalogFile {
    let mut out = CatalogFile::default();
    each_section(xml, cx, |man, sec, cx| {
        out.manufacturer = man.to_string();
        match sec.name() {
            "Catalog" => {
                sec.done(cx);
                for s in sec.kids() {
                    if s.name() == "CatalogSection" { out.sections.push(read_section(&s, cx)) } else { s.unknown(cx) }
                }
            }
            "Languages" => out.translations = read_languages(sec, cx),
            _ => sec.unknown(cx),
        }
    });
    out
}

fn read_section(s: &El, cx: &mut Cx) -> CatalogSection {
    let mut out = CatalogSection {
        id: s.req_string("Id", cx),
        name: s.req_string("Name", cx),
        number: s.req_string("Number", cx),
        visible_description: s.opt_string("VisibleDescription"),
        sections: vec![],
        items: vec![],
    };
    s.ignore(cx, &["DefaultLanguage"], "Sprache steht an den Produkten");
    s.ignore(cx, &["NonRegRelevantDataVersion"], "Versionszaehler der ETS");
    s.done(cx);
    for k in s.kids() {
        match k.name() {
            "CatalogSection" => out.sections.push(read_section(&k, cx)),
            "CatalogItem" => {
                out.items.push(CatalogItem {
                    id: k.req_string("Id", cx),
                    name: k.req_string("Name", cx),
                    number: k.req_string("Number", cx),
                    product_ref: k.req_string("ProductRefId", cx),
                    hardware2program_ref: k.req_string("Hardware2ProgramRefId", cx),
                    visible_description: k.opt_string("VisibleDescription"),
                });
                k.ignore(cx, &["DefaultLanguage"], "Sprache steht an den Produkten");
                k.ignore(cx, &["NonRegRelevantDataVersion"], "Versionszaehler der ETS");
                k.leaf(cx);
            }
            _ => k.unknown(cx),
        }
    }
    out
}

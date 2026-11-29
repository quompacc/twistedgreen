//! `knx_master.xml`: die herstelleruebergreifenden Stammdaten der KNX Association.
//!
//! Hier steht der gemeinsame Nenner aller Geraete: Je Maskenversion (dem Systemprofil, das ein
//! Geraet auf dem Bus meldet) beschreibt der Master, wo Adress-, Zuordnungs- und Objekttabelle
//! liegen, in welchem Format sie stehen und mit welchen Schritten geladen wird. Dazu kommen
//! Datenpunkttypen, Medien und die Herstellerliste.

use roxmltree::Document;
use serde::Serialize;

use crate::diag::{Cx, Kind};
use crate::load::{LdStep, read_step};
use crate::xml::El;

#[derive(Debug, Default, Serialize)]
pub struct Master {
    pub version: u32,
    /// Schema-Version aus dem Namensraum, z. B. 20 fuer `http://knx.org/xml/project/20`.
    pub schema: u32,
    pub masks: Vec<Mask>,
    pub datapoint_types: Vec<DatapointType>,
    pub manufacturers: Vec<Manufacturer>,
    pub medium_types: Vec<MediumType>,
    pub interface_object_types: Vec<Numbered>,
    pub interface_object_properties: Vec<InterfaceObjectProperty>,
    pub property_data_types: Vec<PropertyDataType>,
}

impl Master {
    pub fn mask(&self, id: &str) -> Option<&Mask> {
        self.masks.iter().find(|m| m.id == id)
    }
}

#[derive(Debug, Serialize)]
pub struct Mask {
    pub id: String,
    pub name: String,
    pub mask_version: u32,
    /// Verwaltungsmodell: Bcu1, Bcu2, BimM112, SystemB, PropertyBased oder None.
    pub management_model: String,
    pub medium: String,
    pub other_medium: Option<String>,
    pub mgmt_descriptor01: Option<String>,
    pub downward_compatible: Vec<String>,
    pub mask_entries: Vec<MaskEntry>,
    /// Meist eine Konfiguration; mehrere, wenn sich aeltere Geraetestaende anders verhalten.
    pub configs: Vec<MaskConfig>,
}

#[derive(Debug, Serialize)]
pub struct MaskEntry {
    pub id: String,
    pub name: String,
    pub address: u32,
}

#[derive(Debug, Default, Serialize)]
pub struct MaskConfig {
    pub ets3_system_plugin: Option<String>,
    pub legacy_version: Option<u32>,
    pub features: Vec<(String, String)>,
    pub resources: Vec<Resource>,
    pub procedures: Vec<Procedure>,
    pub memory_segments: Vec<MemorySegment>,
    pub interface_objects: Vec<InterfaceObject>,
}

impl MaskConfig {
    pub fn resource(&self, name: &str) -> Option<&Resource> {
        self.resources.iter().find(|r| r.name == name)
    }
}

/// Benannte Stelle im Geraet, z. B. `GroupAddressTable` oder `DeviceSerialNumber`.
#[derive(Debug, Serialize)]
pub struct Resource {
    pub name: String,
    pub access: String,
    pub mgmt_style: Option<String>,
    pub optional: bool,
    pub location: Option<ResLocation>,
    pub img_location: Option<ResLocation>,
    pub length: u32,
    /// Format, z. B. `AddressTable_Bcu1` oder `AssociationTable_SystemB`.
    pub flavour: Option<String>,
    pub read: Option<String>,
    pub write: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ResLocation {
    /// `StandardMemory`, `SystemProperty`, `Pointer`, `Constant`, `RelativeMemory`, `None` ...
    pub address_space: String,
    pub start_address: Option<u32>,
    pub interface_object_ref: Option<u32>,
    pub property_id: Option<u32>,
    pub occurrence: Option<u32>,
    pub ptr_resource: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Procedure {
    pub procedure_type: String,
    pub sub_type: String,
    pub access: String,
    pub steps: Vec<LdStep>,
}

#[derive(Debug, Serialize)]
pub struct MemorySegment {
    pub memory_type: String,
    pub length: u32,
    pub optional: bool,
    pub location: Option<ResLocation>,
    pub read: Option<String>,
    pub write: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct InterfaceObject {
    pub object_type: u32,
    pub index: Option<u32>,
    pub properties: Vec<(u32, String)>,
}

#[derive(Debug, Serialize)]
pub struct DatapointType {
    pub id: String,
    pub number: u32,
    pub name: String,
    pub text: String,
    pub size_in_bit: u32,
    pub default: bool,
    pub pdt: Option<String>,
    pub subtypes: Vec<DatapointSubtype>,
}

#[derive(Debug, Serialize)]
pub struct DatapointSubtype {
    pub id: String,
    pub number: u32,
    pub name: String,
    pub text: String,
    pub default: bool,
    pub pdt: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Manufacturer {
    pub id: String,
    pub knx_id: u32,
    pub name: String,
    pub default_language: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MediumType {
    pub id: String,
    pub number: u32,
    pub name: String,
    pub text: String,
    pub domain_address_length: u32,
}

#[derive(Debug, Serialize)]
pub struct Numbered {
    pub id: String,
    pub number: u32,
    pub name: String,
    pub text: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct InterfaceObjectProperty {
    pub id: String,
    pub number: u32,
    pub name: String,
    pub text: Option<String>,
    pub object_type: Option<String>,
    pub pdt: Option<String>,
    pub dpt: Option<String>,
    pub array: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct PropertyDataType {
    pub id: String,
    pub number: u32,
    pub name: String,
    pub size: Option<u32>,
    pub read_size: Option<u32>,
}

pub fn read_master(xml: &str, cx: &mut Cx) -> Option<Master> {
    let doc = match Document::parse(xml) {
        Ok(d) => d,
        Err(err) => {
            cx.problem(Kind::Unreadable, "XML", &err.to_string(), String::new);
            return None;
        }
    };
    let root = El::new(doc.root_element());
    if root.name() != "KNX" {
        root.unknown(cx);
        return None;
    }
    root.ignore(cx, &["CreatedBy", "ToolVersion"], "Herkunft der Datei");
    root.done(cx);
    let mut m = Master {
        schema: doc
            .root_element()
            .tag_name()
            .namespace()
            .and_then(|ns| ns.rsplit('/').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        ..Default::default()
    };
    for md in root.kids() {
        if md.name() != "MasterData" {
            md.unknown(cx);
            continue;
        }
        m.version = md.req_num("Version", cx);
        md.ignore(cx, &["Signature", "Id"], "Signatur der KNX Association");
        md.done(cx);
        for sec in md.kids() {
            match sec.name() {
                "MaskVersions" => {
                    sec.done(cx);
                    for k in sec.kids() {
                        if k.name() == "MaskVersion" { m.masks.push(read_mask(&k, cx)) } else { k.unknown(cx) }
                    }
                }
                "DatapointTypes" => {
                    sec.done(cx);
                    for k in sec.kids() {
                        if k.name() == "DatapointType" { m.datapoint_types.push(read_dpt(&k, cx)) } else { k.unknown(cx) }
                    }
                }
                "Manufacturers" => {
                    sec.done(cx);
                    for k in sec.kids() {
                        if k.name() != "Manufacturer" {
                            k.unknown(cx);
                            continue;
                        }
                        m.manufacturers.push(Manufacturer {
                            id: k.req_string("Id", cx),
                            knx_id: k.req_num("KnxManufacturerId", cx),
                            name: k.req_string("Name", cx),
                            default_language: k.opt_string("DefaultLanguage"),
                        });
                        k.ignore(
                            cx,
                            &["CompatibilityGroup", "ImportGroup", "ImportRestriction", "MemberStatus", "OrderNumberWildcardCharacter"],
                            "Vertriebs- und Importregeln der ETS",
                        );
                        k.done(cx);
                        for c in k.kids() {
                            match c.name() {
                                "PublicKeys" => c.skip(cx, "Schluessel zur Signaturpruefung der ETS"),
                                "OrderNumberFormattingScript" => c.skip(cx, "Anzeigeformat der Bestellnummer"),
                                _ => c.unknown(cx),
                            }
                        }
                    }
                }
                "MediumTypes" => {
                    sec.done(cx);
                    for k in sec.kids() {
                        if k.name() != "MediumType" {
                            k.unknown(cx);
                            continue;
                        }
                        m.medium_types.push(MediumType {
                            id: k.req_string("Id", cx),
                            number: k.req_num("Number", cx),
                            name: k.req_string("Name", cx),
                            text: k.req_string("Text", cx),
                            domain_address_length: k.req_num("DomainAddressLength", cx),
                        });
                        k.leaf(cx);
                    }
                }
                "InterfaceObjectTypes" => {
                    sec.done(cx);
                    for k in sec.kids() {
                        if k.name() != "InterfaceObjectType" {
                            k.unknown(cx);
                            continue;
                        }
                        m.interface_object_types.push(Numbered {
                            id: k.req_string("Id", cx),
                            number: k.req_num("Number", cx),
                            name: k.req_string("Name", cx),
                            text: k.opt_string("Text"),
                        });
                        k.leaf(cx);
                    }
                }
                "InterfaceObjectProperties" => {
                    sec.done(cx);
                    for k in sec.kids() {
                        if k.name() != "InterfaceObjectProperty" {
                            k.unknown(cx);
                            continue;
                        }
                        m.interface_object_properties.push(InterfaceObjectProperty {
                            id: k.req_string("Id", cx),
                            number: k.req_num("Number", cx),
                            name: k.req_string("Name", cx),
                            text: k.opt_string("Text"),
                            object_type: k.opt_string("ObjectType"),
                            pdt: k.opt_string("PDT"),
                            dpt: k.opt_string("DPT"),
                            array: k.flag("Array", cx),
                        });
                        k.ignore(cx, &["AccessPolicy"], "Zugriffsregeln fuer KNX Secure (noch nicht ausgewertet)");
                        k.leaf(cx);
                    }
                }
                "PropertyDataTypes" => {
                    sec.done(cx);
                    for k in sec.kids() {
                        if k.name() != "PropertyDataType" {
                            k.unknown(cx);
                            continue;
                        }
                        m.property_data_types.push(PropertyDataType {
                            id: k.req_string("Id", cx),
                            number: k.req_num("Number", cx),
                            name: k.req_string("Name", cx),
                            size: k.num("Size", cx),
                            read_size: k.num("ReadSize", cx),
                        });
                        k.leaf(cx);
                    }
                }
                "Languages" => sec.skip(cx, "Uebersetzungen der Stammdaten (noch nicht ausgewertet)"),
                "ProductLanguages" => sec.skip(cx, "Liste der Katalogsprachen"),
                "DatapointRoles" | "FunctionTypes" | "FunctionalBlocks" | "SpaceUsages" => {
                    sec.skip(cx, "Funktions- und Gebaeudemodell der ETS (noch nicht ausgewertet)")
                }
                _ => sec.unknown(cx),
            }
        }
    }
    Some(m)
}

fn read_location(l: &El, cx: &mut Cx) -> ResLocation {
    let out = ResLocation {
        address_space: l.req_string("AddressSpace", cx),
        start_address: l.num("StartAddress", cx),
        interface_object_ref: l.num("InterfaceObjectRef", cx),
        property_id: l.num("PropertyID", cx),
        occurrence: l.num("Occurrence", cx),
        ptr_resource: l.opt_string("PtrResource"),
    };
    l.leaf(cx);
    out
}

fn read_mask(k: &El, cx: &mut Cx) -> Mask {
    let mut mask = Mask {
        id: k.req_string("Id", cx),
        name: k.req_string("Name", cx),
        mask_version: k.req_num("MaskVersion", cx),
        management_model: k.req_string("ManagementModel", cx),
        medium: k.req_string("MediumTypeRefId", cx),
        other_medium: k.opt_string("OtherMediumTypeRefId"),
        mgmt_descriptor01: k.opt_string("MgmtDescriptor01"),
        downward_compatible: vec![],
        mask_entries: vec![],
        configs: vec![],
    };
    k.done(cx);
    for c in k.kids() {
        match c.name() {
            "DownwardCompatibleMasks" => {
                c.done(cx);
                for d in c.kids() {
                    if d.name() == "DownwardCompatibleMask" {
                        mask.downward_compatible.push(d.req_string("RefId", cx));
                        d.leaf(cx);
                    } else {
                        d.unknown(cx);
                    }
                }
            }
            "MaskEntries" => {
                c.done(cx);
                for d in c.kids() {
                    if d.name() == "MaskEntry" {
                        mask.mask_entries.push(MaskEntry {
                            id: d.req_string("Id", cx),
                            name: d.req_string("Name", cx),
                            address: d.req_num("Address", cx),
                        });
                        d.leaf(cx);
                    } else {
                        d.unknown(cx);
                    }
                }
            }
            "HawkConfigurationData" => mask.configs.push(read_config(&c, cx)),
            _ => c.unknown(cx),
        }
    }
    mask
}

fn read_config(c: &El, cx: &mut Cx) -> MaskConfig {
    let mut cfg = MaskConfig {
        ets3_system_plugin: c.opt_string("Ets3SystemPlugin"),
        legacy_version: c.num("LegacyVersion", cx),
        ..Default::default()
    };
    c.done(cx);
    for sec in c.kids() {
        match sec.name() {
            "Features" => {
                sec.done(cx);
                for f in sec.kids() {
                    if f.name() == "Feature" {
                        cfg.features.push((f.req_string("Name", cx), f.req_string("Value", cx)));
                        f.leaf(cx);
                    } else {
                        f.unknown(cx);
                    }
                }
            }
            "Resources" => {
                sec.done(cx);
                for r in sec.kids() {
                    if r.name() != "Resource" {
                        r.unknown(cx);
                        continue;
                    }
                    let mut res = Resource {
                        name: r.req_string("Name", cx),
                        access: r.req_string("Access", cx),
                        mgmt_style: r.opt_string("MgmtStyle"),
                        optional: r.flag("Optional", cx).unwrap_or(false),
                        location: None,
                        img_location: None,
                        length: 0,
                        flavour: None,
                        read: None,
                        write: None,
                    };
                    r.done(cx);
                    for x in r.kids() {
                        match x.name() {
                            "Location" => res.location = Some(read_location(&x, cx)),
                            "ImgLocation" => res.img_location = Some(read_location(&x, cx)),
                            "ResourceType" => {
                                res.length = x.req_num("Length", cx);
                                res.flavour = x.opt_string("Flavour");
                                if let Some(f) = &res.flavour {
                                    cx.note("Ressourcenformat", f);
                                }
                                x.leaf(cx);
                            }
                            "AccessRights" => {
                                res.read = x.opt_string("Read");
                                res.write = x.opt_string("Write");
                                x.leaf(cx);
                            }
                            _ => x.unknown(cx),
                        }
                    }
                    cfg.resources.push(res);
                }
            }
            "Procedures" => {
                sec.done(cx);
                for p in sec.kids() {
                    if p.name() != "Procedure" {
                        p.unknown(cx);
                        continue;
                    }
                    let mut proc = Procedure {
                        procedure_type: p.req_string("ProcedureType", cx),
                        sub_type: p.req_string("ProcedureSubType", cx),
                        access: p.req_string("Access", cx),
                        steps: vec![],
                    };
                    p.done(cx);
                    for st in p.kids() {
                        match read_step(&st, cx) {
                            Some(s) => proc.steps.push(s),
                            None => st.unknown(cx),
                        }
                    }
                    cfg.procedures.push(proc);
                }
            }
            "MemorySegments" => {
                sec.done(cx);
                for s in sec.kids() {
                    if s.name() != "MemorySegment" {
                        s.unknown(cx);
                        continue;
                    }
                    let mut seg = MemorySegment {
                        memory_type: s.req_string("MemoryType", cx),
                        length: s.req_num("Length", cx),
                        optional: s.flag("Optional", cx).unwrap_or(false),
                        location: None,
                        read: None,
                        write: None,
                    };
                    s.done(cx);
                    for x in s.kids() {
                        match x.name() {
                            "Location" => seg.location = Some(read_location(&x, cx)),
                            "AccessRights" => {
                                seg.read = x.opt_string("Read");
                                seg.write = x.opt_string("Write");
                                x.leaf(cx);
                            }
                            _ => x.unknown(cx),
                        }
                    }
                    cfg.memory_segments.push(seg);
                }
            }
            "InterfaceObjects" => {
                sec.done(cx);
                for o in sec.kids() {
                    if o.name() != "InterfaceObject" {
                        o.unknown(cx);
                        continue;
                    }
                    let mut obj =
                        InterfaceObject { object_type: o.req_num("ObjectType", cx), index: o.num("Index", cx), properties: vec![] };
                    o.done(cx);
                    for p in o.kids() {
                        if p.name() == "Property" {
                            obj.properties.push((p.req_num("PropertyID", cx), p.req_string("PropertyDataType", cx)));
                            p.leaf(cx);
                        } else {
                            p.unknown(cx);
                        }
                    }
                    cfg.interface_objects.push(obj);
                }
            }
            _ => sec.unknown(cx),
        }
    }
    cfg
}

fn read_dpt(k: &El, cx: &mut Cx) -> DatapointType {
    let mut dpt = DatapointType {
        id: k.req_string("Id", cx),
        number: k.req_num("Number", cx),
        name: k.req_string("Name", cx),
        text: k.opt("Text").unwrap_or("").to_string(),
        size_in_bit: k.req_num("SizeInBit", cx),
        default: k.flag("Default", cx).unwrap_or(false),
        pdt: k.opt_string("PDT"),
        subtypes: vec![],
    };
    k.ignore(cx, &["VariableLength"], "Datenpunkte variabler Laenge (noch nicht ausgewertet)");
    k.done(cx);
    for subs in k.kids() {
        if subs.name() != "DatapointSubtypes" {
            subs.unknown(cx);
            continue;
        }
        subs.done(cx);
        for s in subs.kids() {
            if s.name() != "DatapointSubtype" {
                s.unknown(cx);
                continue;
            }
            dpt.subtypes.push(DatapointSubtype {
                id: s.req_string("Id", cx),
                number: s.req_num("Number", cx),
                name: s.req_string("Name", cx),
                text: s.req_string("Text", cx),
                default: s.flag("Default", cx).unwrap_or(false),
                pdt: s.opt_string("PDT"),
            });
            s.done(cx);
            for f in s.kids() {
                if f.name() == "Format" {
                    f.skip(cx, "Bitaufbau der Datenpunkttypen (fuer den Busmonitor, noch nicht ausgewertet)");
                } else {
                    f.unknown(cx);
                }
            }
        }
    }
    dpt
}

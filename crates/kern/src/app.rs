//! Liest ein Applikationsprogramm (`M-xxxx_A-....xml`) streng in das Modell.

use std::collections::HashMap;

use base64::Engine;
use roxmltree::{Document, Node};

use crate::diag::{Cx, Kind};
use crate::load::read_step;
use crate::model::*;
use crate::xml::El;

/// Verweis-Tabellen der Applikation: Id -> Index in der jeweiligen Liste des Modells.
#[derive(Default)]
struct Global<'a> {
    segments: HashMap<&'a str, Idx>,
    types: HashMap<&'a str, Idx>,
    /// Modul-Definition -> (Index, Argument-Id -> Index)
    module_defs: HashMap<&'a str, (Idx, HashMap<&'a str, Idx>)>,
    allocators: HashMap<&'a str, Idx>,
    // Ids sind applikationsweit eindeutig, auch die der Module.
    params: HashMap<&'a str, Idx>,
    refs: HashMap<&'a str, Idx>,
    com_objects: HashMap<&'a str, Idx>,
    com_refs: HashMap<&'a str, Idx>,
}

const DANGLING: Idx = Idx::MAX;

fn lookup(map: &HashMap<&str, Idx>, e: &El, attr: &str, cx: &mut Cx) -> Idx {
    let key = e.req(attr, cx);
    match map.get(key) {
        Some(i) => *i,
        None => {
            cx.problem(Kind::DanglingRef, e.name(), attr, || format!("{} -> {:?}", e.at(), key));
            DANGLING
        }
    }
}

fn opt_lookup(map: &HashMap<&str, Idx>, e: &El, attr: &str, cx: &mut Cx) -> Option<Idx> {
    e.opt(attr)?;
    Some(lookup(map, e, attr, cx))
}

fn insert<'a>(map: &mut HashMap<&'a str, Idx>, id: &'a str, idx: usize, e: &El, cx: &mut Cx) {
    if map.insert(id, idx as Idx).is_some() {
        cx.problem(Kind::Duplicate, e.name(), "Id", || e.at());
    }
}

fn access(e: &El, cx: &mut Cx) -> Option<Access> {
    let v = e.opt("Access")?;
    match v {
        "None" => Some(Access::None),
        "Read" => Some(Access::Read),
        "ReadWrite" => Some(Access::ReadWrite),
        _ => {
            e.bad(cx, "Access", v);
            None
        }
    }
}

fn base64_text(e: &El, cx: &mut Cx) -> Vec<u8> {
    let compact: String = e.text().chars().filter(|c| !c.is_whitespace()).collect();
    match base64::engine::general_purpose::STANDARD.decode(compact.as_bytes()) {
        Ok(v) => v,
        Err(_) => {
            e.bad(cx, "Base64-Inhalt", &compact.chars().take(24).collect::<String>());
            Vec::new()
        }
    }
}

/// Liest alle Applikationsprogramme einer Applikationsdatei.
pub fn read_application(xml: &str, cx: &mut Cx) -> Vec<AppProgram> {
    let doc = match Document::parse(xml) {
        Ok(d) => d,
        Err(err) => {
            cx.problem(Kind::Unreadable, "XML", &err.to_string(), String::new);
            return Vec::new();
        }
    };
    let root = El::new(doc.root_element());
    if root.name() != "KNX" {
        root.unknown(cx);
        return Vec::new();
    }
    root.ignore(cx, &["CreatedBy", "ToolVersion"], "Herkunft der Datei");
    root.done(cx);

    let mut apps = Vec::new();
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
            let man_id = man.req_string("RefId", cx);
            man.done(cx);
            let mut translations = Translations::default();
            let mut local = Vec::new();
            for sec in man.kids() {
                match sec.name() {
                    "ApplicationPrograms" => {
                        sec.done(cx);
                        for a in sec.kids() {
                            if a.name() == "ApplicationProgram" {
                                local.push(read_program(&a, &man_id, cx));
                            } else {
                                a.unknown(cx);
                            }
                        }
                    }
                    "Languages" => translations = read_languages(&sec, cx),
                    _ => sec.unknown(cx),
                }
            }
            let n = local.len();
            for (i, mut a) in local.into_iter().enumerate() {
                a.translations = if i + 1 == n { std::mem::take(&mut translations) } else { translations.clone() };
                apps.push(a);
            }
        }
    }
    apps
}

pub(crate) fn read_languages(sec: &El, cx: &mut Cx) -> Translations {
    let mut out = Translations::default();
    sec.done(cx);
    for lang in sec.kids() {
        if lang.name() != "Language" {
            lang.unknown(cx);
            continue;
        }
        let mut l = Language { identifier: lang.req_string("Identifier", cx), texts: HashMap::new() };
        lang.done(cx);
        for unit in lang.kids() {
            if unit.name() != "TranslationUnit" {
                unit.unknown(cx);
                continue;
            }
            unit.ignore(cx, &["RefId", "Version"], "Zuordnung ergibt sich aus den Element-Ids");
            unit.done(cx);
            for te in unit.kids() {
                if te.name() != "TranslationElement" {
                    te.unknown(cx);
                    continue;
                }
                let id = te.req_string("RefId", cx);
                te.done(cx);
                let entry = l.texts.entry(id).or_default();
                for t in te.kids() {
                    if t.name() != "Translation" {
                        t.unknown(cx);
                        continue;
                    }
                    entry.push((t.req_string("AttributeName", cx), t.req_string("Text", cx)));
                    t.leaf(cx);
                }
            }
        }
        out.languages.push(l);
    }
    out
}

fn read_program(a: &El, man_id: &str, cx: &mut Cx) -> AppProgram {
    let mut app = AppProgram {
        id: a.req_string("Id", cx),
        manufacturer: man_id.to_string(),
        name: a.req_string("Name", cx),
        visible_description: a.opt_string("VisibleDescription"),
        app_number: a.req_num("ApplicationNumber", cx),
        app_version: a.req_num("ApplicationVersion", cx),
        program_type: a.req_string("ProgramType", cx),
        mask_version: a.req_string("MaskVersion", cx),
        load_procedure_style: a.req_string("LoadProcedureStyle", cx),
        pei_type: a.req_num("PeiType", cx),
        default_language: a.req_string("DefaultLanguage", cx),
        dynamic_table_management: a.flag("DynamicTableManagement", cx).unwrap_or(false),
        linkable: a.flag("Linkable", cx).unwrap_or(false),
        min_ets_version: a.opt_string("MinEtsVersion"),
        original_manufacturer: a.opt_string("OriginalManufacturer"),
        replaces_versions: Vec::new(),
        ip_config: a.opt_string("IPConfig"),
        pre_ets4_style: a.flag("PreEts4Style", cx).unwrap_or(false),
        converted_from_pre_ets4: a.flag("ConvertedFromPreEts4Data", cx).unwrap_or(false),
        other: Vec::new(),
        segments: Vec::new(),
        types: Vec::new(),
        address_table: None,
        association_table: None,
        com_object_table: None,
        load_procedures: Vec::new(),
        options: Vec::new(),
        allocators: Vec::new(),
        script: None,
        baggage_refs: Vec::new(),
        plugins: Vec::new(),
        binary_data: Vec::new(),
        bus_interfaces: Vec::new(),
        fixups: Vec::new(),
        messages: Vec::new(),
        security_roles: Vec::new(),
        params: Vec::new(),
        unions: Vec::new(),
        refs: Vec::new(),
        com_objects: Vec::new(),
        com_refs: Vec::new(),
        calculations: Vec::new(),
        validations: Vec::new(),
        dynamic: Vec::new(),
        module_defs: Vec::new(),
        translations: Translations::default(),
    };
    if let Some(v) = a.opt("ReplacesVersions") {
        for tok in v.split_whitespace() {
            match tok.parse() {
                Ok(n) => app.replaces_versions.push(n),
                Err(_) => a.bad(cx, "ReplacesVersions", v),
            }
        }
    }
    for key in [
        "HelpFile",
        "HelpTopic",
        "ContextHelpFile",
        "IconFile",
        "HardwareType",
        "CreatedFromLegacySchemaVersion",
        "NonRegRelevantDataVersion",
        "Broken",
        "DownloadInfoIncomplete",
        "AdditionalAddressesCount",
        "IsSecureEnabled",
        "MaxSecurityIndividualAddressEntries",
        "MaxSecurityGroupKeyTableEntries",
        "MaxSecurityP2PKeyTableEntries",
        "MaxSecurityProxyGroupKeyTableEntries",
        "MaxSecurityProxyIndividualAddressTableEntries",
        "MaxUserEntries",
        "MaxTunnelingUserEntries",
        "CloudConnect",
    ] {
        if let Some(v) = a.opt(key) {
            app.other.push((key.to_string(), v.to_string()));
        }
    }
    a.ignore(cx, &["Hash"], "Pruefsumme der ETS");
    a.ignore(cx, &["Semantics"], "semantische Kennzeichnung (noch nicht ausgewertet)");
    a.done(cx);
    if a.n.attribute("IsSecureEnabled") == Some("true") {
        cx.note("Merkmal", "KNX Secure");
    }
    cx.note("LoadProcedureStyle", &app.load_procedure_style);
    cx.note("MaskVersion", &app.mask_version);

    let (mut stat, mut dynamic, mut module_defs) = (None, None, None);
    for k in a.kids() {
        match k.name() {
            "Static" => stat = Some(k.n),
            "Dynamic" => dynamic = Some(k.n),
            "ModuleDefs" => module_defs = Some(k.n),
            "Profile" => {
                cx.note("Merkmal", "KNX IoT");
                k.skip(cx, "KNX IoT (noch nicht ausgewertet)");
            }
            _ => k.unknown(cx),
        }
    }

    let mut g = Global::default();
    // Modul-Definitionen vorab erfassen: Sie koennen ueberall in Dynamic instanziiert werden.
    let mut defs: Vec<Node> = Vec::new();
    if let Some(n) = module_defs {
        let e = El::new(n);
        e.done(cx);
        let mut next = 0;
        for d in e.kids() {
            if d.name() != "ModuleDef" {
                d.unknown(cx);
                continue;
            }
            prescan_module_def(d.n, &mut g, &mut next);
            defs.push(d.n);
        }
    }

    if let Some(n) = stat {
        read_static(&El::new(n), &mut app, None, &mut g, cx);
    }
    for d in defs {
        read_module_def(&El::new(d), None, &mut app, &mut g, cx);
    }
    if let Some(n) = dynamic {
        let e = El::new(n);
        e.done(cx);
        app.dynamic = read_dyn(&e, &g, cx);
    }
    app
}

/// Vergibt die Indizes der Modul-Definitionen in der Reihenfolge, in der sie spaeter gelesen
/// werden (erst die Definition, dann ihre Untermodule), und merkt sich ihre Argumente.
fn prescan_module_def<'a>(d: Node<'a, '_>, g: &mut Global<'a>, next: &mut Idx) {
    let mut args = HashMap::new();
    let mut subs = Vec::new();
    for sec in d.children().filter(|c| c.is_element()) {
        match sec.tag_name().name() {
            "Arguments" => {
                for (i, arg) in sec.children().filter(|c| c.is_element()).enumerate() {
                    if let Some(id) = arg.attribute("Id") {
                        args.insert(id, i as Idx);
                    }
                }
            }
            "SubModuleDefs" => subs.extend(sec.children().filter(|c| c.is_element() && c.tag_name().name() == "ModuleDef")),
            _ => {}
        }
    }
    if let Some(id) = d.attribute("Id") {
        g.module_defs.insert(id, (*next, args));
    }
    *next += 1;
    for sub in subs {
        prescan_module_def(sub, g, next);
    }
}

fn read_module_def<'a>(d: &El<'a, '_>, parent: Option<Idx>, app: &mut AppProgram, g: &mut Global<'a>, cx: &mut Cx) {
    let mut md = ModuleDef {
        id: d.req_string("Id", cx),
        name: d.req_string("Name", cx),
        parent,
        arguments: Vec::new(),
        dynamic: Vec::new(),
    };
    d.done(cx);
    cx.note("Merkmal", if parent.is_some() { "SubModuleDef" } else { "ModuleDef" });
    let (mut stat, mut dynamic) = (None, None);
    let mut subs = Vec::new();
    for k in d.kids() {
        match k.name() {
            "Arguments" => {
                k.done(cx);
                for arg in k.kids() {
                    if arg.name() != "Argument" {
                        arg.unknown(cx);
                        continue;
                    }
                    md.arguments.push(Argument {
                        id: arg.req_string("Id", cx),
                        name: arg.req_string("Name", cx),
                        kind: arg.opt_string("Type"),
                        allocates: arg.num("Allocates", cx),
                    });
                    arg.leaf(cx);
                }
            }
            "Static" => stat = Some(k.n),
            "Dynamic" => dynamic = Some(k.n),
            "SubModuleDefs" => {
                k.done(cx);
                for sub in k.kids() {
                    if sub.name() == "ModuleDef" { subs.push(sub.n) } else { sub.unknown(cx) }
                }
            }
            _ => k.unknown(cx),
        }
    }
    // Der Index steht fest: Bis zum Eintragen kommt keine andere Definition dazwischen.
    let own_idx = app.module_defs.len() as Idx;
    if let Some(n) = stat {
        read_static(&El::new(n), app, Some(own_idx), g, cx);
    }
    if let Some(n) = dynamic {
        let e = El::new(n);
        e.done(cx);
        md.dynamic = read_dyn(&e, g, cx);
    }
    app.module_defs.push(md);
    for sub in subs {
        read_module_def(&El::new(sub), Some(own_idx), app, g, cx);
    }
}

/// Liest `Static` der Applikation (`module` = None) oder einer Modul-Definition.
fn read_static<'a>(s: &El<'a, '_>, app: &mut AppProgram, module: Option<Idx>, g: &mut Global<'a>, cx: &mut Cx) {
    s.done(cx);
    let mut sec: HashMap<&str, Node<'a, '_>> = HashMap::new();
    const KNOWN: [&str; 21] = [
        "Code", "ParameterTypes", "Parameters", "ParameterRefs", "ComObjectTable", "ComObjects", "ComObjectRefs",
        "AddressTable", "AssociationTable", "LoadProcedures", "Extension", "Options", "Allocators",
        "ParameterCalculations", "Script", "ParameterValidations", "Messages", "BinaryData", "BusInterfaces",
        "FixupList", "SecurityRoles",
    ];
    for k in s.kids() {
        if KNOWN.contains(&k.name()) {
            if sec.insert(k.name(), k.n).is_some() {
                cx.problem(Kind::Duplicate, "Static", k.name(), || k.at());
            }
        } else {
            k.unknown(cx);
        }
    }
    let get = |name: &str| sec.get(name).map(|n| El::new(*n));

    if let Some(code) = get("Code") {
        code.done(cx);
        for seg in code.kids() {
            let kind = match seg.name() {
                "AbsoluteSegment" => SegmentKind::Absolute {
                    address: seg.req_num("Address", cx),
                    memory_type: seg.opt_string("MemoryType"),
                    user_memory: seg.flag("UserMemory", cx).unwrap_or(false),
                },
                "RelativeSegment" => SegmentKind::Relative {
                    load_state_machine: seg.req_num("LoadStateMachine", cx),
                    offset: seg.req_num("Offset", cx),
                },
                _ => {
                    seg.unknown(cx);
                    continue;
                }
            };
            cx.note("Segmentart", seg.name());
            let id = seg.req("Id", cx);
            let mut out =
                Segment { id: id.to_string(), name: seg.opt_string("Name"), kind, size: seg.req_num("Size", cx), data: vec![], mask: vec![] };
            seg.done(cx);
            for c in seg.kids() {
                match c.name() {
                    "Data" => {
                        c.done(cx);
                        out.data = base64_text(&c, cx)
                    }
                    "Mask" => {
                        c.done(cx);
                        out.mask = base64_text(&c, cx)
                    }
                    _ => c.unknown(cx),
                }
            }
            insert(&mut g.segments, id, app.segments.len(), &seg, cx);
            app.segments.push(out);
        }
    }

    if let Some(types) = get("ParameterTypes") {
        types.done(cx);
        for t in types.kids() {
            if t.name() != "ParameterType" {
                t.unknown(cx);
                continue;
            }
            let id = t.req("Id", cx);
            let name = t.req_string("Name", cx);
            let plugin = t.opt_string("Plugin");
            if plugin.is_some() {
                cx.note("Merkmal", "ParameterType mit Plugin");
            }
            let validation_error_ref = t.opt_string("ValidationErrorRef");
            t.done(cx);
            let mut kind = None;
            for c in t.kids() {
                if let Some(k) = read_type_kind(&c, cx) {
                    if kind.replace(k).is_some() {
                        cx.problem(Kind::Duplicate, "ParameterType", "Typangabe", || t.at());
                    }
                }
            }
            let Some(kind) = kind else {
                cx.problem(Kind::MissingAttribute, "ParameterType", "Typangabe", || t.at());
                continue;
            };
            insert(&mut g.types, id, app.types.len(), &t, cx);
            app.types.push(ParamType { id: id.to_string(), name, kind, plugin, validation_error_ref });
        }
    }

    if let Some(params) = get("Parameters") {
        params.done(cx);
        for p in params.kids() {
            match p.name() {
                "Parameter" => {
                    let par = read_parameter(&p, None, module, g, app, cx);
                    app.params.push(par);
                }
                "Union" => {
                    let union_idx = app.unions.len() as Idx;
                    let mut u = Union { module, size_in_bit: p.req_num("SizeInBit", cx), location: Location::None, members: vec![] };
                    p.done(cx);
                    for c in p.kids() {
                        match c.name() {
                            "Memory" | "Property" => u.location = read_location(&c, g, cx),
                            "Parameter" => {
                                u.members.push(app.params.len() as Idx);
                                let par = read_parameter(&c, Some(union_idx), module, g, app, cx);
                                app.params.push(par);
                            }
                            _ => c.unknown(cx),
                        }
                    }
                    app.unions.push(u);
                }
                _ => p.unknown(cx),
            }
        }
    }

    if let Some(refs) = get("ParameterRefs") {
        refs.done(cx);
        let mut pending: Vec<(usize, Node)> = Vec::new();
        for r in refs.kids() {
            if r.name() != "ParameterRef" {
                r.unknown(cx);
                continue;
            }
            let id = r.req("Id", cx);
            let pr = ParamRef {
                id: id.to_string(),
                module,
                param: lookup(&g.params, &r, "RefId", cx),
                name: r.opt_string("Name"),
                text: r.opt_string("Text"),
                value: r.opt_string("Value"),
                access: access(&r, cx),
                suffix_text: r.opt_string("SuffixText"),
                display_order: r.num("DisplayOrder", cx),
                tag: r.opt_string("Tag"),
                initial_value: r.opt_string("InitialValue"),
                customer_adjustable: r.flag("CustomerAdjustable", cx),
                text_param_ref: None,
            };
            if r.opt("TextParameterRefId").is_some() {
                pending.push((app.refs.len(), r.n));
            }
            r.ignore(cx, &["ForbidGrantingUseByCustomer"], "Rechteverwaltung der ETS");
            r.leaf(cx);
            insert(&mut g.refs, id, app.refs.len(), &r, cx);
            app.refs.push(pr);
        }
        // Verweise auf andere Ansichten erst aufloesen, wenn alle bekannt sind.
        for (i, n) in pending {
            app.refs[i].text_param_ref = opt_lookup(&g.refs, &El::new(n), "TextParameterRefId", cx);
        }
    }

    for name in ["ComObjectTable", "ComObjects"] {
        let Some(t) = get(name) else { continue };
        if name == "ComObjectTable" {
            if t.opt("CodeSegment").is_some() || t.opt("Offset").is_some() {
                app.com_object_table = Some(TableRef {
                    segment: opt_lookup(&g.segments, &t, "CodeSegment", cx),
                    offset: t.num("Offset", cx).unwrap_or(0),
                    max_entries: None,
                });
            }
        }
        t.done(cx);
        for c in t.kids() {
            if c.name() != "ComObject" {
                c.unknown(cx);
                continue;
            }
            let id = c.req("Id", cx);
            let co = ComObject {
                id: id.to_string(),
                module,
                name: c.req_string("Name", cx),
                text: c.req_string("Text", cx),
                number: c.req_num("Number", cx),
                function_text: c.req_string("FunctionText", cx),
                object_size: object_size(&c, cx).unwrap_or(ObjectSize::Bits(0)),
                datapoint_types: c.opt("DatapointType").map(dpts).unwrap_or_default(),
                priority: c.opt_string("Priority"),
                flags: read_flags(&c, cx),
                locked: read_locked(&c, cx),
                security_required: c.opt_string("SecurityRequired"),
                visible_description: c.opt_string("VisibleDescription"),
                base_number_arg: c.opt_string("BaseNumber"),
            };
            if c.opt("ObjectSize").is_none() {
                cx.problem(Kind::MissingAttribute, "ComObject", "ObjectSize", || c.at());
            }
            c.ignore(cx, &["MayRead"], "Bedeutung noch nicht geklaert");
            c.ignore(cx, &["Semantics"], "semantische Kennzeichnung (noch nicht ausgewertet)");
            c.ignore(cx, &["IoTPointReference"], "KNX IoT (noch nicht ausgewertet)");
            c.leaf(cx);
            insert(&mut g.com_objects, id, app.com_objects.len(), &c, cx);
            app.com_objects.push(co);
        }
    }

    if let Some(refs) = get("ComObjectRefs") {
        refs.done(cx);
        for r in refs.kids() {
            if r.name() != "ComObjectRef" {
                r.unknown(cx);
                continue;
            }
            let id = r.req("Id", cx);
            let cr = ComObjectRef {
                id: id.to_string(),
                module,
                com_object: lookup(&g.com_objects, &r, "RefId", cx),
                name: r.opt_string("Name"),
                text: r.opt_string("Text"),
                function_text: r.opt_string("FunctionText"),
                object_size: object_size(&r, cx),
                datapoint_types: r.opt("DatapointType").map(dpts),
                priority: r.opt_string("Priority"),
                flags: read_flags(&r, cx),
                locked: read_locked(&r, cx),
                security_required: r.opt_string("SecurityRequired"),
                roles: r.opt_string("Roles"),
                tag: r.opt_string("Tag"),
                text_param_ref: opt_lookup(&g.refs, &r, "TextParameterRefId", cx),
                visible_description: r.opt_string("VisibleDescription"),
            };
            r.ignore(cx, &["Semantics"], "semantische Kennzeichnung (noch nicht ausgewertet)");
            r.ignore(cx, &["IoTPointReference"], "KNX IoT (noch nicht ausgewertet)");
            r.leaf(cx);
            insert(&mut g.com_refs, id, app.com_refs.len(), &r, cx);
            app.com_refs.push(cr);
        }
    }

    for (name, slot) in [("AddressTable", 0), ("AssociationTable", 1)] {
        let Some(t) = get(name) else { continue };
        let table = TableRef {
            segment: opt_lookup(&g.segments, &t, "CodeSegment", cx),
            offset: t.num("Offset", cx).unwrap_or(0),
            max_entries: t.num("MaxEntries", cx),
        };
        t.leaf(cx);
        if slot == 0 {
            app.address_table = Some(table)
        } else {
            app.association_table = Some(table)
        }
    }

    if let Some(lps) = get("LoadProcedures") {
        lps.done(cx);
        for lp in lps.kids() {
            if lp.name() != "LoadProcedure" {
                lp.unknown(cx);
                continue;
            }
            let merge_id = lp.num("MergeId", cx);
            lp.done(cx);
            app.load_procedures.push(LoadProcedure { module, merge_id, items: read_ld_items(&lp, g, cx) });
        }
    }

    if let Some(ext) = get("Extension") {
        for key in ["EtsUiPlugin", "EtsDownloadPlugin", "EtsDataHandler", "RequiresExternalSoftware"] {
            if let Some(v) = ext.opt(key) {
                if key != "RequiresExternalSoftware" || v == "true" {
                    cx.note("Merkmal", &format!("Hersteller-Plug-in: {key}"));
                    app.plugins.push((key.to_string(), v.to_string()));
                }
            }
        }
        ext.done(cx);
        for b in ext.kids() {
            if b.name() == "Baggage" {
                app.baggage_refs.push(b.req_string("RefId", cx));
                b.leaf(cx);
            } else {
                b.unknown(cx);
            }
        }
    }

    if let Some(o) = get("Options") {
        for a in o.n.attributes() {
            let _ = o.opt(a.name());
            cx.note("Option", &format!("{}={}", a.name(), a.value()));
            app.options.push((a.name().to_string(), a.value().to_string()));
        }
        o.leaf(cx);
    }

    if let Some(al) = get("Allocators") {
        al.done(cx);
        cx.note("Merkmal", "Allocators");
        for a in al.kids() {
            if a.name() != "Allocator" {
                a.unknown(cx);
                continue;
            }
            let id = a.req("Id", cx);
            insert(&mut g.allocators, id, app.allocators.len(), &a, cx);
            app.allocators.push(Allocator {
                id: id.to_string(),
                name: a.req_string("Name", cx),
                start: a.req_num("Start", cx),
                max_inclusive: a.req_num("maxInclusive", cx),
                error_message_ref: a.opt_string("ErrorMessageRef"),
            });
            a.leaf(cx);
        }
    }

    if let Some(calcs) = get("ParameterCalculations") {
        calcs.done(cx);
        for c in calcs.kids() {
            if c.name() != "ParameterCalculation" {
                c.unknown(cx);
                continue;
            }
            cx.note("Merkmal", "ParameterCalculation");
            let mut calc = Calculation {
                id: c.req_string("Id", cx),
                module,
                name: c.req_string("Name", cx),
                language: c.req_string("Language", cx),
                lr_transformation: String::new(),
                rl_transformation: String::new(),
                lr_func: c.opt_string("LRTransformationFunc"),
                lr_func_parameters: c.opt_string("LRTransformationParameters"),
                rl_func: c.opt_string("RLTransformationFunc"),
                rl_func_parameters: c.opt_string("RLTransformationParameters"),
                l_params: vec![],
                r_params: vec![],
            };
            c.done(cx);
            for k in c.kids() {
                match k.name() {
                    "LRTransformation" => {
                        k.done(cx);
                        calc.lr_transformation = k.text().to_string()
                    }
                    "RLTransformation" => {
                        k.done(cx);
                        calc.rl_transformation = k.text().to_string()
                    }
                    "LParameters" => calc.l_params = read_aliased_refs(&k, g, cx),
                    "RParameters" => calc.r_params = read_aliased_refs(&k, g, cx),
                    _ => k.unknown(cx),
                }
            }
            app.calculations.push(calc);
        }
    }

    if let Some(vals) = get("ParameterValidations") {
        vals.done(cx);
        for v in vals.kids() {
            if v.name() != "ParameterValidation" {
                v.unknown(cx);
                continue;
            }
            cx.note("Merkmal", "ParameterValidation");
            let mut val = Validation {
                id: v.req_string("Id", cx),
                module,
                name: v.req_string("Name", cx),
                func: v.req_string("ValidationFunc", cx),
                func_parameters: v.opt_string("ValidationParameters"),
                params: vec![],
            };
            v.done(cx);
            for k in v.kids() {
                if k.name() == "Parameters" { val.params = read_aliased_refs(&k, g, cx) } else { k.unknown(cx) }
            }
            app.validations.push(val);
        }
    }

    if let Some(msgs) = get("Messages") {
        msgs.done(cx);
        for m in msgs.kids() {
            if m.name() != "Message" {
                m.unknown(cx);
                continue;
            }
            app.messages.push(Message { id: m.req_string("Id", cx), name: m.req_string("Name", cx), text: m.req_string("Text", cx) });
            m.leaf(cx);
        }
    }

    if let Some(bd) = get("BinaryData") {
        bd.done(cx);
        for b in bd.kids() {
            if b.name() != "BinaryData" {
                b.unknown(cx);
                continue;
            }
            let mut item = BinaryData { id: b.opt_string("Id"), name: b.opt_string("Name"), data: vec![] };
            b.done(cx);
            for d in b.kids() {
                if d.name() == "Data" {
                    d.done(cx);
                    item.data = base64_text(&d, cx);
                } else {
                    d.unknown(cx);
                }
            }
            app.binary_data.push(item);
        }
    }

    if let Some(bis) = get("BusInterfaces") {
        bis.done(cx);
        cx.note("Merkmal", "BusInterfaces");
        for b in bis.kids() {
            if b.name() != "BusInterface" {
                b.unknown(cx);
                continue;
            }
            app.bus_interfaces.push(BusInterface {
                id: b.req_string("Id", cx),
                address_index: b.req_num("AddressIndex", cx),
                access_type: b.req_string("AccessType", cx),
                text: b.opt_string("Text"),
            });
            b.leaf(cx);
        }
    }

    if let Some(fl) = get("FixupList") {
        fl.done(cx);
        cx.note("Merkmal", "FixupList");
        for f in fl.kids() {
            if f.name() != "Fixup" {
                f.unknown(cx);
                continue;
            }
            let mut fix = Fixup {
                segment: lookup(&g.segments, &f, "CodeSegment", cx),
                function_ref: f.req_string("FunctionRef", cx),
                offsets: vec![],
            };
            f.done(cx);
            for o in f.kids() {
                if o.name() != "Offset" {
                    o.unknown(cx);
                    continue;
                }
                o.done(cx);
                match o.text().trim().parse() {
                    Ok(n) => fix.offsets.push(n),
                    Err(_) => o.bad(cx, "Offset", o.text()),
                }
            }
            app.fixups.push(fix);
        }
    }

    if let Some(roles) = get("SecurityRoles") {
        roles.done(cx);
        cx.note("Merkmal", "SecurityRoles");
        for r in roles.kids() {
            if r.name() != "SecurityRole" {
                r.unknown(cx);
                continue;
            }
            app.security_roles.push(SecurityRole {
                id: r.req_string("Id", cx),
                mask: r.req_string("Mask", cx),
                text: r.req_string("Text", cx),
            });
            r.leaf(cx);
        }
    }

    if let Some(sc) = get("Script") {
        cx.note("Merkmal", "Script");
        sc.leaf(cx);
        app.script = Some(sc.text().to_string());
    }
}

fn read_type_kind(c: &El, cx: &mut Cx) -> Option<TypeKind> {
    let kind = match c.name() {
        "TypeNumber" => {
            let signed = match c.req("Type", cx) {
                "unsignedInt" => false,
                "signedInt" => true,
                other => {
                    c.bad(cx, "Type", other);
                    false
                }
            };
            TypeKind::Number {
                size_in_bit: c.req_num("SizeInBit", cx),
                signed,
                min: c.req_num("minInclusive", cx),
                max: c.req_num("maxInclusive", cx),
                increment: c.num("Increment", cx),
                ui_hint: c.opt_string("UIHint"),
            }
        }
        "TypeFloat" => TypeKind::Float {
            encoding: c.req_string("Encoding", cx),
            min: c.req_num("minInclusive", cx),
            max: c.req_num("maxInclusive", cx),
            increment: c.num("Increment", cx),
            display_format: c.opt_string("DisplayFormat"),
            display_factor: c.num("DisplayFactor", cx),
            display_offset: c.num("DisplayOffset", cx),
            ui_hint: c.opt_string("UIHint"),
        },
        "TypeRestriction" => {
            let mut enums = Vec::new();
            let base = c.req_string("Base", cx);
            let size_in_bit = c.req_num("SizeInBit", cx);
            let ui_hint = c.opt_string("UIHint");
            c.done(cx);
            for e in c.kids() {
                if e.name() != "Enumeration" {
                    e.unknown(cx);
                    continue;
                }
                let binary_value = e.opt_string("BinaryValue");
                enums.push(EnumValue {
                    id: e.req_string("Id", cx),
                    value: if binary_value.is_some() { e.num("Value", cx).unwrap_or(0) } else { e.req_num("Value", cx) },
                    binary_value,
                    text: e.opt("Text").unwrap_or("").to_string(),
                    display_order: e.num("DisplayOrder", cx),
                });
                e.ignore(cx, &["Icon", "PictureAlignment"], "Symbole (Darstellung, noch nicht ausgewertet)");
                e.leaf(cx);
            }
            cx.note("Parametertyp", c.name());
            return Some(TypeKind::Restriction { size_in_bit, base, ui_hint, enums });
        }
        "TypeText" => TypeKind::Text { size_in_bit: c.req_num("SizeInBit", cx), pattern: c.opt_string("Pattern") },
        "TypeTime" => TypeKind::Time {
            size_in_bit: c.req_num("SizeInBit", cx),
            unit: c.req_string("Unit", cx),
            min: c.req_num("minInclusive", cx),
            max: c.req_num("maxInclusive", cx),
            ui_hint: c.opt_string("UIHint"),
        },
        "TypeIPAddress" => {
            TypeKind::IpAddress { address_type: c.req_string("AddressType", cx), version: c.opt_string("Version") }
        }
        "TypeColor" => TypeKind::Color { space: c.req_string("Space", cx) },
        "TypePicture" => TypeKind::Picture {
            baggage_ref: c.req_string("RefId", cx),
            horizontal_alignment: c.opt_string("HorizontalAlignment"),
        },
        "TypeDate" => TypeKind::Date { encoding: c.req_string("Encoding", cx) },
        "TypeRawData" => TypeKind::RawData { max_size: c.req_num("MaxSize", cx) },
        "TypeNone" => TypeKind::None,
        _ => {
            c.unknown(cx);
            return None;
        }
    };
    cx.note("Parametertyp", c.name());
    c.leaf(cx);
    Some(kind)
}

fn read_location(m: &El, g: &Global, cx: &mut Cx) -> Location {
    let loc = match m.name() {
        "Memory" => Location::Memory {
            segment: lookup(&g.segments, m, "CodeSegment", cx),
            offset: m.req_num("Offset", cx),
            bit_offset: m.req_num("BitOffset", cx),
            base_offset_arg: m.opt_string("BaseOffset"),
        },
        _ => {
            cx.note("Merkmal", "Parameter in Property");
            Location::Property {
                obj_index: m.num("ObjectIndex", cx),
                obj_type: m.num("ObjectType", cx),
                occurrence: m.num("Occurrence", cx),
                base_occurrence_arg: m.opt_string("BaseOccurrence"),
                prop_id: m.req_num("PropertyId", cx),
                offset: m.req_num("Offset", cx),
                bit_offset: m.req_num("BitOffset", cx),
            }
        }
    };
    m.leaf(cx);
    loc
}

fn read_parameter<'a>(
    p: &El<'a, '_>,
    union: Option<Idx>,
    module: Option<Idx>,
    g: &mut Global<'a>,
    app: &AppProgram,
    cx: &mut Cx,
) -> Parameter {
    let id = p.req("Id", cx);
    let mut par = Parameter {
        id: id.to_string(),
        module,
        name: p.req_string("Name", cx),
        text: p.req_string("Text", cx),
        type_idx: lookup(&g.types, p, "ParameterType", cx),
        value: p.req_string("Value", cx),
        access: access(p, cx).unwrap_or(Access::ReadWrite),
        suffix_text: p.opt_string("SuffixText"),
        location: Location::None,
        union,
        union_offset: 0,
        union_bit_offset: 0,
        default_union_parameter: p.flag("DefaultUnionParameter", cx).unwrap_or(false),
        legacy_patch_always: p.flag("LegacyPatchAlways", cx).unwrap_or(false),
        initial_value: p.opt_string("InitialValue"),
        customer_adjustable: p.flag("CustomerAdjustable", cx),
        base_value_arg: p.opt_string("BaseValue"),
    };
    if union.is_some() {
        par.union_offset = p.req_num("Offset", cx);
        par.union_bit_offset = p.req_num("BitOffset", cx);
    }
    p.done(cx);
    for c in p.kids() {
        match c.name() {
            "Memory" | "Property" if union.is_none() => par.location = read_location(&c, g, cx),
            "IoTPoint" => c.skip(cx, "KNX IoT (noch nicht ausgewertet)"),
            _ => c.unknown(cx),
        }
    }
    insert(&mut g.params, id, app.params.len(), p, cx);
    par
}

fn object_size(e: &El, cx: &mut Cx) -> Option<ObjectSize> {
    let v = e.opt("ObjectSize")?;
    if v == "LegacyVarData" {
        cx.note("Merkmal", "Objekt mit LegacyVarData");
        return Some(ObjectSize::LegacyVarData);
    }
    let mut it = v.split_whitespace();
    let n: Option<u32> = it.next().and_then(|x| x.parse().ok());
    let bits = match (n, it.next(), it.next()) {
        (Some(n), Some("Bit"), None) => Some(n),
        (Some(n), Some("Byte" | "Bytes"), None) => Some(n * 8),
        _ => None,
    };
    if bits.is_none() {
        e.bad(cx, "ObjectSize", v);
    }
    bits.map(ObjectSize::Bits)
}

fn dpts(v: &str) -> Vec<String> {
    v.split_whitespace().map(str::to_string).collect()
}

fn read_flags(e: &El, cx: &mut Cx) -> Flags {
    Flags {
        communication: e.enabled("CommunicationFlag", cx),
        read: e.enabled("ReadFlag", cx),
        write: e.enabled("WriteFlag", cx),
        transmit: e.enabled("TransmitFlag", cx),
        update: e.enabled("UpdateFlag", cx),
        read_on_init: e.enabled("ReadOnInitFlag", cx),
    }
}

fn read_locked(e: &El, cx: &mut Cx) -> Flags {
    Flags {
        communication: e.flag("CommunicationFlagLocked", cx),
        read: e.flag("ReadFlagLocked", cx),
        write: e.flag("WriteFlagLocked", cx),
        transmit: e.flag("TransmitFlagLocked", cx),
        update: e.flag("UpdateFlagLocked", cx),
        read_on_init: e.flag("ReadOnInitFlagLocked", cx),
    }
}

/// Liste von Ansichten mit optionalem Namen fuer das Skript (`AliasName`).
fn read_aliased_refs(k: &El, g: &Global, cx: &mut Cx) -> Vec<(Idx, Option<String>)> {
    k.done(cx);
    let mut out = Vec::new();
    for p in k.kids() {
        if p.name() != "ParameterRefRef" {
            p.unknown(cx);
            continue;
        }
        out.push((lookup(&g.refs, &p, "RefId", cx), p.opt_string("AliasName")));
        p.leaf(cx);
    }
    out
}

/// Kopf eines `when`: Standardzweig und Bedingungen.
fn read_when_head(w: &El, cx: &mut Cx) -> (bool, Vec<TestTok>) {
    let default = w.flag("default", cx).unwrap_or(false);
    let test = w.opt("test").map(read_test).unwrap_or_default();
    if !default && test.is_empty() {
        cx.problem(Kind::MissingAttribute, "when", "test", || w.at());
    }
    w.done(cx);
    (default, test)
}

fn read_ld_items(parent: &El, g: &Global, cx: &mut Cx) -> Vec<LdItem> {
    let mut out = Vec::new();
    for st in parent.kids() {
        if st.name() == "choose" {
            cx.note("Merkmal", "Ladeprozedur mit Fallunterscheidung");
            let param_ref = lookup(&g.refs, &st, "ParamRefId", cx);
            st.done(cx);
            let mut whens = Vec::new();
            for w in st.kids() {
                if w.name() != "when" {
                    w.unknown(cx);
                    continue;
                }
                let (default, test) = read_when_head(&w, cx);
                whens.push(LdWhen { default, test, items: read_ld_items(&w, g, cx) });
            }
            out.push(LdItem::Choose { param_ref, whens });
        } else {
            match read_step(&st, cx) {
                Some(s) => out.push(LdItem::Step(s)),
                None => st.unknown(cx),
            }
        }
    }
    out
}

/// Zeilen bzw. Spalten eines Blocks mit Tabellenlayout.
fn read_grid(k: &El, child: &str, refs: &Global, cx: &mut Cx) -> Vec<GridLine> {
    k.done(cx);
    let mut out = Vec::new();
    for g in k.kids() {
        if g.name() != child {
            g.unknown(cx);
            continue;
        }
        out.push(GridLine {
            id: g.req_string("Id", cx),
            name: g.opt_string("Name"),
            text: g.opt_string("Text"),
            text_param_ref: opt_lookup(&refs.refs, &g, "TextParameterRefId", cx),
            width: g.opt_string("Width"),
            collapse_if_empty: g.flag("CollapseIfEmpty", cx),
        });
        g.leaf(cx);
    }
    out
}

const LOOK: &str = "Hilfe und Symbole (Darstellung, noch nicht ausgewertet)";

/// Zerlegt die Bedingung eines `when`. Mehrere Angaben sind durch Leerzeichen getrennt und
/// gelten als "eine davon".
fn read_test(test: &str) -> Vec<TestTok> {
    test.split_whitespace()
        .map(|tok| {
            let (op, rest) = if let Some(r) = tok.strip_prefix("<=") {
                (Op::Le, r)
            } else if let Some(r) = tok.strip_prefix(">=") {
                (Op::Ge, r)
            } else if let Some(r) = tok.strip_prefix("!=") {
                (Op::Ne, r)
            } else if let Some(r) = tok.strip_prefix('<') {
                (Op::Lt, r)
            } else if let Some(r) = tok.strip_prefix('>') {
                (Op::Gt, r)
            } else if let Some(r) = tok.strip_prefix('=') {
                (Op::Eq, r)
            } else {
                (Op::Eq, tok)
            };
            match rest.parse::<f64>() {
                Ok(n) if n.is_finite() => TestTok::Num(op, n),
                _ => TestTok::Text(tok.to_string()),
            }
        })
        .collect()
}

fn read_dyn(parent: &El, g: &Global, cx: &mut Cx) -> Vec<DynItem> {
    let mut out = Vec::new();
    for k in parent.kids() {
        match k.name() {
            "ParameterRefRef" => {
                out.push(DynItem::Param {
                    ref_idx: lookup(&g.refs, &k, "RefId", cx),
                    cell: k.opt_string("Cell"),
                    indent_level: k.num("IndentLevel", cx),
                });
                k.ignore(cx, &["HelpContext", "Icon"], LOOK);
                k.leaf(cx);
            }
            "choose" => {
                let mut ch = Choose { param_ref: lookup(&g.refs, &k, "ParamRefId", cx), whens: Vec::new() };
                k.done(cx);
                for w in k.kids() {
                    if w.name() != "when" {
                        w.unknown(cx);
                        continue;
                    }
                    let (default, test) = read_when_head(&w, cx);
                    ch.whens.push(When { default, test, items: read_dyn(&w, g, cx) });
                }
                out.push(DynItem::Choose(ch));
            }
            "ComObjectRefRef" => {
                out.push(DynItem::ComObject { ref_idx: lookup(&g.com_refs, &k, "RefId", cx) });
                k.leaf(cx);
            }
            "Assign" => {
                let item = DynItem::Assign {
                    target: lookup(&g.refs, &k, "TargetParamRefRef", cx),
                    source: opt_lookup(&g.refs, &k, "SourceParamRefRef", cx),
                    value: k.opt_string("Value"),
                };
                k.leaf(cx);
                out.push(item);
            }
            "ParameterSeparator" => {
                out.push(DynItem::Separator(Box::new(Separator {
                    id: k.req_string("Id", cx),
                    name: k.opt_string("Name"),
                    text: k.req_string("Text", cx),
                    ui_hint: k.opt_string("UIHint"),
                    access: access(&k, cx),
                    cell: k.opt_string("Cell"),
                    text_param_ref: opt_lookup(&g.refs, &k, "TextParameterRefId", cx),
                    text_alignment: k.opt_string("TextAlignment"),
                    horizontal_ruler: k.flag("HorizontalRuler", cx),
                })));
                k.ignore(cx, &["Icon"], LOOK);
                k.leaf(cx);
            }
            "ParameterBlock" => {
                let mut b = Block {
                    id: k.req_string("Id", cx),
                    name: k.opt_string("Name"),
                    text: k.opt_string("Text"),
                    inline: k.flag("Inline", cx).unwrap_or(false),
                    layout: k.opt_string("Layout"),
                    cell: k.opt_string("Cell"),
                    show_in_com_object_tree: k.flag("ShowInComObjectTree", cx),
                    rows: Vec::new(),
                    columns: Vec::new(),
                    access: access(&k, cx),
                    param_ref: opt_lookup(&g.refs, &k, "ParamRefId", cx),
                    text_param_ref: opt_lookup(&g.refs, &k, "TextParameterRefId", cx),
                    items: Vec::new(),
                };
                k.ignore(cx, &["HelpContext", "HelpTopic", "Icon"], LOOK);
                k.done(cx);
                // Zeilen und Spalten sind Eigenschaften des Blocks, alles andere ist Inhalt.
                for row_or_col in k.kids() {
                    match row_or_col.name() {
                        "Rows" => b.rows = read_grid(&row_or_col, "Row", g, cx),
                        "Columns" => b.columns = read_grid(&row_or_col, "Column", g, cx),
                        _ => {}
                    }
                }
                b.items = read_dyn(&k, g, cx);
                out.push(DynItem::Block(Box::new(b)));
            }
            "Rows" | "Columns" if parent.name() == "ParameterBlock" => {}
            "Channel" => {
                let mut c = Channel {
                    id: k.req_string("Id", cx),
                    name: k.req_string("Name", cx),
                    number: k.req_string("Number", cx),
                    text: k.opt("Text").unwrap_or("").to_string(),
                    text_param_ref: opt_lookup(&g.refs, &k, "TextParameterRefId", cx),
                    items: Vec::new(),
                };
                k.ignore(cx, &["HelpContext", "Icon"], LOOK);
                k.ignore(cx, &["Semantics"], "semantische Kennzeichnung (noch nicht ausgewertet)");
                k.done(cx);
                c.items = read_dyn(&k, g, cx);
                out.push(DynItem::Channel(Box::new(c)));
            }
            "Repeat" => {
                cx.note("Merkmal", "Repeat");
                let mut r = Repeat {
                    id: k.req_string("Id", cx),
                    name: k.req_string("Name", cx),
                    count: k.num("Count", cx),
                    param_ref: opt_lookup(&g.refs, &k, "ParameterRefId", cx),
                    items: Vec::new(),
                };
                k.done(cx);
                r.items = read_dyn(&k, g, cx);
                out.push(DynItem::Repeat(Box::new(r)));
            }
            "Button" => {
                cx.note("Merkmal", "Button");
                out.push(DynItem::Button(Box::new(Button {
                    id: k.req_string("Id", cx),
                    name: k.opt_string("Name"),
                    text: k.req_string("Text", cx),
                    cell: k.opt_string("Cell"),
                    access: access(&k, cx),
                    event_handler: k.req_string("EventHandler", cx),
                    event_handler_online: k.opt_string("EventHandlerOnline"),
                    event_handler_parameters: k.opt_string("EventHandlerParameters"),
                })));
                k.ignore(cx, &["Icon"], LOOK);
                k.leaf(cx);
            }
            "ChannelIndependentBlock" => {
                k.done(cx);
                out.push(DynItem::IndependentBlock(read_dyn(&k, g, cx)));
            }
            "Module" => {
                let ref_id = k.req("RefId", cx);
                let mut m = ModuleInst { id: k.req_string("Id", cx), name: k.opt_string("Name"), def: DANGLING, args: vec![] };
                k.done(cx);
                let def = g.module_defs.get(ref_id);
                match def {
                    Some((idx, _)) => m.def = *idx,
                    None => cx.problem(Kind::DanglingRef, "Module", "RefId", || format!("{} -> {:?}", k.at(), ref_id)),
                }
                for a in k.kids() {
                    let text = match a.name() {
                        "NumericArg" => false,
                        "TextArg" => {
                            a.ignore(cx, &["Id"], "Id des Arguments wird nicht referenziert");
                            true
                        }
                        _ => {
                            a.unknown(cx);
                            continue;
                        }
                    };
                    let arg_id = a.req("RefId", cx);
                    let argument = match def.and_then(|(_, args)| args.get(arg_id)) {
                        Some(i) => *i,
                        None => {
                            cx.problem(Kind::DanglingRef, a.name(), "RefId", || format!("{} -> {:?}", a.at(), arg_id));
                            DANGLING
                        }
                    };
                    let arg = ModuleArg {
                        argument,
                        value: a.opt_string("Value"),
                        text,
                        allocator: opt_lookup(&g.allocators, &a, "AllocatorRefId", cx),
                        base_value_arg: a.opt_string("BaseValue"),
                    };
                    if arg.value.is_none() && arg.allocator.is_none() {
                        cx.problem(Kind::MissingAttribute, a.name(), "Value oder AllocatorRefId", || a.at());
                    }
                    m.args.push(arg);
                    a.leaf(cx);
                }
                out.push(DynItem::Module(Box::new(m)));
            }
            "Rename" | "ParameterBlockRename" => {
                out.push(DynItem::Rename {
                    id: k.req_string("Id", cx),
                    name: k.opt_string("Name"),
                    target_id: k.req_string("RefId", cx),
                    text: k.req_string("Text", cx),
                });
                k.leaf(cx);
            }
            _ => k.unknown(cx),
        }
    }
    out
}

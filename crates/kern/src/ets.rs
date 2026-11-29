//! Import eines ETS-Projekts (`.knxproj`) in das eigene Projektmodell.
//!
//! Uebernommen werden Topologie, Geraete mit Applikation, Parameterwerten und Verknuepfungen,
//! die Gruppenadressen mit Namen und Datenpunkttyp sowie die Gebaeudestruktur. Wie beim Lesen
//! der Kataloge gilt: Was der Import nicht versteht, wird gemeldet und nicht verschwiegen.

use std::collections::HashMap;
use std::path::Path;

use roxmltree::Document;

use crate::archive::{Archive, FileKind, classify};
use crate::diag::{Cx, Kind};
use crate::hardware::read_hardware;
use crate::project::{Area, Device, GroupAddress, GroupRange, Line, ModuleInstance, Project, Space};
use crate::xml::El;

pub struct EtsImport {
    pub project: Project,
    /// Was der Import nicht verstanden oder bewusst ausgelassen hat.
    pub cx: Cx,
    /// Hinweise fuer den Benutzer.
    pub notes: Vec<String>,
}

/// Verknuepfungen eines Objekts, wie sie in der Datei stehen (Kennungen von Gruppenadressen).
struct RawLinks {
    device: String,
    com_ref: String,
    group_ids: Vec<String>,
}

struct Reader<'a> {
    cx: Cx,
    notes: Vec<String>,
    /// Hardware2Program-Id -> Applikationsprogramme
    programs: &'a HashMap<String, Vec<String>>,
    /// Produkt-Id -> Text
    products: &'a HashMap<String, String>,
    devices: u32,
    /// Kennung der ETS -> eigene Geraetekennung
    device_ids: HashMap<String, String>,
    links: Vec<RawLinks>,
    /// Kennung der Gruppenadresse (voll und Kurzform nach dem letzten `_`) -> Adresse
    group_ids: HashMap<String, u16>,
}

const BOOKKEEPING: &str = "Verwaltungsangabe der ETS ohne Bedeutung fuer die Anlage";
const DOWNLOAD_STATE: &str = "Ladezustand laut ETS (das Geraet selbst ist massgeblich)";

pub fn import_ets(path: &Path) -> Result<EtsImport, String> {
    let mut ar = Archive::open(path)?;
    let label = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let names = ar.names.clone();
    let installation = names.iter().find(|n| n.starts_with("P-") && n.ends_with("/0.xml"));
    let Some(installation) = installation else {
        if names.iter().any(|n| n.starts_with("P-") && n.ends_with(".zip")) {
            return Err(format!(
                "{label}: Das Projekt ist mit einem Passwort geschuetzt. Solche Projekte kann das Werkzeug noch nicht lesen."
            ));
        }
        return Err(format!("{label}: Die Datei enthaelt kein ETS-Projekt."));
    };
    let folder = installation.split('/').next().unwrap_or("").to_string();

    // Hardware-Angaben aus dem Projekt selbst: Welche Applikation gehoert zu welchem Geraet?
    let mut programs = HashMap::new();
    let mut products = HashMap::new();
    for name in names.iter().filter(|n| classify(n) == FileKind::Hardware) {
        let Ok(text) = ar.read_text(name) else { continue };
        let mut scratch = Cx::new(name.clone());
        let hw = read_hardware(&text, &mut scratch);
        for h in hw.hardware {
            for p in h.products {
                products.insert(p.id, p.text);
            }
            for h2p in h.programs {
                programs.insert(h2p.id, h2p.application_programs);
            }
        }
    }

    let mut r = Reader {
        cx: Cx::new(format!("{label}!{installation}")),
        notes: Vec::new(),
        programs: &programs,
        products: &products,
        devices: 0,
        device_ids: HashMap::new(),
        links: Vec::new(),
        group_ids: HashMap::new(),
    };
    let mut project = Project::new(label.trim_end_matches(".knxproj"));

    // Kopfdaten: Name und Schreibweise der Gruppenadressen
    let head = names.iter().find(|n| n.starts_with(&format!("{folder}/")) && n.to_lowercase().ends_with("/project.xml"));
    if let Some(head) = head {
        let text = ar.read_text(head)?;
        let doc = Document::parse(&text).map_err(|e| format!("{label}!{head}: {e}"))?;
        if let Some(info) = doc.descendants().find(|n| n.is_element() && n.tag_name().name() == "ProjectInformation") {
            if let Some(name) = info.attribute("Name") {
                project.name = name.to_string();
            }
            if let Some(style) = info.attribute("GroupAddressStyle") {
                project.group_address_style = style.to_string();
            }
        }
    }

    let text = ar.read_text(installation)?;
    let doc = Document::parse(&text).map_err(|e| format!("{label}!{installation}: {e}"))?;
    let root = El::new(doc.root_element());
    root.ignore(&mut r.cx, &["CreatedBy", "ToolVersion"], "Herkunft der Datei");
    root.done(&mut r.cx);
    let mut installations = 0;
    for p in root.kids() {
        if p.name() != "Project" {
            p.unknown(&mut r.cx);
            continue;
        }
        p.ignore(&mut r.cx, &["Id"], BOOKKEEPING);
        p.done(&mut r.cx);
        for list in p.kids() {
            if list.name() != "Installations" {
                list.unknown(&mut r.cx);
                continue;
            }
            list.done(&mut r.cx);
            for inst in list.kids() {
                if inst.name() != "Installation" {
                    inst.unknown(&mut r.cx);
                    continue;
                }
                installations += 1;
                if installations > 1 {
                    r.notes.push("Das Projekt enthaelt mehrere Installationen. Uebernommen wurde nur die erste.".to_string());
                    continue;
                }
                r.installation(&inst, &mut project);
            }
        }
    }

    // Verknuepfungen aufloesen, jetzt wo alle Gruppenadressen bekannt sind.
    let mut dangling = 0;
    for raw in std::mem::take(&mut r.links) {
        let mut addresses = Vec::new();
        for id in &raw.group_ids {
            match r.group_ids.get(id) {
                Some(a) if !addresses.contains(a) => addresses.push(*a),
                Some(_) => {}
                None => dangling += 1,
            }
        }
        if addresses.is_empty() {
            continue;
        }
        if let Some(d) = project.device_mut(&raw.device) {
            d.links.insert(raw.com_ref, addresses);
        }
    }
    if dangling > 0 {
        r.notes.push(format!("{dangling} Verknuepfungen zeigen auf Gruppenadressen, die es im Projekt nicht gibt. Sie wurden ausgelassen."));
    }
    let without_app = project.devices().iter().filter(|p| p.device.application.is_none()).count();
    if without_app > 0 {
        r.notes.push(format!("{without_app} Geraete haben kein Applikationsprogramm (z. B. Netzteile) oder es liess sich nicht zuordnen."));
    }
    if !r.cx.is_clean() {
        r.notes.push(format!(
            "{} Angaben in der Projektdatei kennt der Import noch nicht. Sie wurden nicht uebernommen.",
            r.cx.problem_count()
        ));
    }
    r.notes.extend(project.check());
    Ok(EtsImport { project, cx: r.cx, notes: r.notes })
}

impl Reader<'_> {
    fn installation(&mut self, inst: &El, project: &mut Project) {
        inst.ignore(&mut self.cx, &["Name", "InstallationId", "CompletionStatus", "DefaultLine", "SplitType"], BOOKKEEPING);
        inst.ignore(&mut self.cx, &["BCUKey", "IPRoutingMulticastAddress", "IPRoutingLatencyTolerance", "MulticastTTL"], "Bus- und Netzwerkeinstellungen der Installation (noch nicht uebernommen)");
        inst.done(&mut self.cx);
        for sec in inst.kids() {
            match sec.name() {
                "Topology" => {
                    sec.done(&mut self.cx);
                    for a in sec.kids() {
                        match a.name() {
                            "Area" => {
                                let area = self.area(&a);
                                project.areas.push(area);
                            }
                            "UnassignedDevices" => {
                                a.done(&mut self.cx);
                                for d in a.kids() {
                                    if d.name() == "DeviceInstance" {
                                        let device = self.device(&d);
                                        project.unassigned.push(device);
                                    } else {
                                        d.unknown(&mut self.cx);
                                    }
                                }
                            }
                            _ => a.unknown(&mut self.cx),
                        }
                    }
                    project.areas.sort_by_key(|a| a.address);
                }
                "GroupAddresses" => {
                    sec.done(&mut self.cx);
                    for g in sec.kids() {
                        if g.name() != "GroupRanges" {
                            g.unknown(&mut self.cx);
                            continue;
                        }
                        g.done(&mut self.cx);
                        project.group_ranges = self.ranges(&g);
                    }
                }
                "Locations" | "Buildings" => {
                    sec.done(&mut self.cx);
                    project.spaces.extend(self.spaces(&sec));
                }
                _ => sec.unknown(&mut self.cx),
            }
        }
    }

    fn area(&mut self, a: &El) -> Area {
        let mut area = Area { address: a.req_num("Address", &mut self.cx), name: a.opt("Name").unwrap_or("").to_string(), lines: vec![] };
        a.ignore(&mut self.cx, &["Id", "Puid", "CompletionStatus", "Description", "Comment"], BOOKKEEPING);
        a.done(&mut self.cx);
        for l in a.kids() {
            if l.name() != "Line" {
                l.unknown(&mut self.cx);
                continue;
            }
            let mut line = Line {
                address: l.req_num("Address", &mut self.cx),
                name: l.opt("Name").unwrap_or("").to_string(),
                medium: l.opt_string("MediumTypeRefId"),
                devices: vec![],
            };
            l.ignore(&mut self.cx, &["Id", "Puid", "CompletionStatus", "Description", "Comment", "DomainAddressIsChecked"], BOOKKEEPING);
            l.ignore(&mut self.cx, &["IPRoutingMulticastAddress", "MulticastTTL"], "Netzwerkeinstellungen der Linie (noch nicht uebernommen)");
            l.done(&mut self.cx);
            self.line_content(&l, &mut line);
            line.devices.sort_by_key(|d| d.address);
            area.lines.push(line);
        }
        area.lines.sort_by_key(|l| l.address);
        area
    }

    /// Geraete einer Linie. Neuere Projekte gliedern die Linie zusaetzlich in Segmente.
    fn line_content(&mut self, parent: &El, line: &mut Line) {
        for d in parent.kids() {
            match d.name() {
                "DeviceInstance" => {
                    let device = self.device(&d);
                    line.devices.push(device);
                }
                "Segment" => {
                    if line.medium.is_none() {
                        line.medium = d.opt_string("MediumTypeRefId");
                    }
                    d.ignore(&mut self.cx, &["Id", "Name", "Number", "MediumTypeRefId", "DomainAddress", "Puid"], "Segmente einer Linie (als eine Linie uebernommen)");
                    d.done(&mut self.cx);
                    self.line_content(&d, line);
                }
                _ => d.unknown(&mut self.cx),
            }
        }
    }

    fn device(&mut self, d: &El) -> Device {
        self.devices += 1;
        let id = format!("D-{}", self.devices);
        if let Some(ets_id) = d.opt("Id") {
            self.device_ids.insert(ets_id.to_string(), id.clone());
        }
        let hardware2program = d.opt_string("Hardware2ProgramRefId");
        let product = d.opt_string("ProductRefId");
        let application = hardware2program.as_ref().and_then(|h| self.programs.get(h)).and_then(|apps| apps.first()).cloned();
        let mut name = d.opt("Name").unwrap_or("").to_string();
        if name.is_empty() {
            name = product.as_ref().and_then(|p| self.products.get(p)).cloned().unwrap_or_default();
        }
        let mut description = d.opt("Description").unwrap_or("").to_string();
        if let Some(c) = d.opt("Comment").filter(|c| !c.is_empty()) {
            if !description.is_empty() {
                description.push('\n');
            }
            description.push_str(c);
        }
        let mut device = Device {
            id: id.clone(),
            address: d.num("Address", &mut self.cx),
            name,
            description,
            application: application.clone(),
            product,
            hardware2program,
            ..Default::default()
        };
        d.ignore(&mut self.cx, &["Puid", "CompletionStatus", "LastModified", "InstallationHints", "IsActivityCalculated", "IsCommunicationObjectVisibilityCalculated", "Broken"], BOOKKEEPING);
        d.ignore(
            &mut self.cx,
            &["ApplicationProgramLoaded", "CommunicationPartLoaded", "IndividualAddressLoaded", "MediumConfigLoaded", "ParametersLoaded", "LastDownload", "LastUsedAPDULength", "ReadMaxAPDULength", "LoadedImage", "CheckSums", "SerialNumber"],
            DOWNLOAD_STATE,
        );
        d.done(&mut self.cx);

        // Kennungen stehen in neueren Projekten verkuerzt, ohne die Applikation davor.
        let full = |raw: &str| match (&application, raw.starts_with("M-")) {
            (Some(app), false) => format!("{app}_{raw}"),
            _ => raw.to_string(),
        };
        for sec in d.kids() {
            match sec.name() {
                "ParameterInstanceRefs" => {
                    sec.done(&mut self.cx);
                    for p in sec.kids() {
                        if p.name() != "ParameterInstanceRef" {
                            p.unknown(&mut self.cx);
                            continue;
                        }
                        let key = full(p.req("RefId", &mut self.cx));
                        if let Some(v) = p.opt("Value") {
                            device.parameters.insert(key, v.to_string());
                        }
                        p.ignore(&mut self.cx, &["Id"], BOOKKEEPING);
                        p.leaf(&mut self.cx);
                    }
                }
                "ComObjectInstanceRefs" => {
                    sec.done(&mut self.cx);
                    for c in sec.kids() {
                        if c.name() != "ComObjectInstanceRef" {
                            c.unknown(&mut self.cx);
                            continue;
                        }
                        let com_ref = full(c.req("RefId", &mut self.cx));
                        let mut group_ids: Vec<String> =
                            c.opt("Links").map(|l| l.split_whitespace().map(str::to_string).collect()).unwrap_or_default();
                        c.ignore(&mut self.cx, &["IsActive", "ChannelId"], "Zustand der Anzeige in der ETS");
                        c.ignore(&mut self.cx, &["Text", "FunctionText", "Description"], "eigene Beschriftung des Objekts (noch nicht uebernommen)");
                        c.done(&mut self.cx);
                        for con in c.kids() {
                            if con.name() != "Connectors" {
                                con.unknown(&mut self.cx);
                                continue;
                            }
                            con.done(&mut self.cx);
                            // Aeltere Schreibweise: Senden steht vor Empfangen.
                            for dir in ["Send", "Receive"] {
                                for k in con.kids().filter(|k| k.name() == dir) {
                                    group_ids.push(k.req_string("GroupAddressRefId", &mut self.cx));
                                    k.ignore(&mut self.cx, &["Acknowledge"], BOOKKEEPING);
                                    k.leaf(&mut self.cx);
                                }
                            }
                            for k in con.kids().filter(|k| k.name() != "Send" && k.name() != "Receive") {
                                k.unknown(&mut self.cx);
                            }
                        }
                        if !group_ids.is_empty() {
                            self.links.push(RawLinks { device: id.clone(), com_ref, group_ids });
                        }
                    }
                }
                "ModuleInstances" => {
                    sec.done(&mut self.cx);
                    for m in sec.kids() {
                        if m.name() != "ModuleInstance" {
                            m.unknown(&mut self.cx);
                            continue;
                        }
                        let mut module = ModuleInstance {
                            id: m.req_string("Id", &mut self.cx),
                            module: full(m.req("RefId", &mut self.cx)),
                            repeat_index: m.opt_string("RepeatIndex"),
                            arguments: vec![],
                        };
                        m.done(&mut self.cx);
                        for args in m.kids() {
                            if args.name() != "Arguments" {
                                args.unknown(&mut self.cx);
                                continue;
                            }
                            args.done(&mut self.cx);
                            for a in args.kids() {
                                if a.name() == "Argument" {
                                    module.arguments.push((full(a.req("RefId", &mut self.cx)), a.req_string("Value", &mut self.cx)));
                                    a.leaf(&mut self.cx);
                                } else {
                                    a.unknown(&mut self.cx);
                                }
                            }
                        }
                        device.modules.push(module);
                    }
                }
                "Security" => sec.skip(&mut self.cx, "Zaehlerstaende fuer KNX Secure"),
                "GroupObjectTree" => sec.skip(&mut self.cx, "Anzeigebaum der Objekte in der ETS"),
                _ => sec.unknown(&mut self.cx),
            }
        }
        device
    }

    fn ranges(&mut self, parent: &El) -> Vec<GroupRange> {
        let mut out = Vec::new();
        for g in parent.kids() {
            if g.name() != "GroupRange" {
                // Innerhalb eines Bereichs meldet die Schleife weiter unten Unbekanntes.
                if parent.name() == "GroupRanges" {
                    g.unknown(&mut self.cx);
                }
                continue;
            }
            let mut range = GroupRange {
                name: g.opt("Name").unwrap_or("").to_string(),
                start: g.req_num("RangeStart", &mut self.cx),
                end: g.req_num("RangeEnd", &mut self.cx),
                ranges: vec![],
                addresses: vec![],
            };
            g.ignore(&mut self.cx, &["Id", "Puid", "Description", "Comment", "Unfiltered", "Security"], BOOKKEEPING);
            g.done(&mut self.cx);
            for k in g.kids() {
                match k.name() {
                    "GroupRange" => {}
                    "GroupAddress" => {
                        let address: u16 = k.req_num("Address", &mut self.cx);
                        if let Some(id) = k.opt("Id") {
                            self.group_ids.insert(id.to_string(), address);
                            if let Some(short) = id.rsplit('_').next() {
                                self.group_ids.insert(short.to_string(), address);
                            }
                        }
                        range.addresses.push(GroupAddress {
                            address,
                            name: k.opt("Name").unwrap_or("").to_string(),
                            datapoint_type: k.opt_string("DatapointType"),
                            description: k.opt("Description").unwrap_or("").to_string(),
                        });
                        k.ignore(&mut self.cx, &["Puid", "Comment", "Central", "Unfiltered"], BOOKKEEPING);
                        k.leaf(&mut self.cx);
                    }
                    _ => k.unknown(&mut self.cx),
                }
            }
            range.ranges = self.ranges(&g);
            range.addresses.sort_by_key(|a| a.address);
            out.push(range);
        }
        out.sort_by_key(|r| r.start);
        out
    }

    fn spaces(&mut self, parent: &El) -> Vec<Space> {
        let mut out = Vec::new();
        for s in parent.kids() {
            match s.name() {
                // Aeltere Projekte nennen die Gebaeudeteile BuildingPart.
                "Space" | "BuildingPart" => {
                    let mut space = Space {
                        name: s.opt("Name").unwrap_or("").to_string(),
                        kind: s.opt("Type").unwrap_or("").to_string(),
                        spaces: vec![],
                        devices: vec![],
                    };
                    s.ignore(&mut self.cx, &["Id", "Puid", "Description", "Comment", "CompletionStatus", "Number", "DefaultLine", "Usage"], BOOKKEEPING);
                    s.done(&mut self.cx);
                    for k in s.kids() {
                        match k.name() {
                            "Space" | "BuildingPart" => {}
                            "DeviceInstanceRef" => {
                                if let Some(id) = self.device_ids.get(k.req("RefId", &mut self.cx)) {
                                    space.devices.push(id.clone());
                                }
                                k.leaf(&mut self.cx);
                            }
                            _ => k.unknown(&mut self.cx),
                        }
                    }
                    space.spaces = self.spaces(&s);
                    out.push(space);
                }
                "DeviceInstanceRef" => {}
                _ => {
                    // Unbekanntes wird beim Elternelement gemeldet; hier nur die oberste Ebene.
                    if matches!(parent.name(), "Locations" | "Buildings") {
                        self.cx.problem(Kind::UnknownElement, parent.name(), s.name(), || s.at());
                    }
                }
            }
        }
        out
    }
}

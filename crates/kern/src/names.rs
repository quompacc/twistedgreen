//! Namenslisten einlesen: Gruppenadressen (im CSV-Format, das die ETS exportiert) und Geraete
//! mit Raum. Damit lassen sich Namen aus anderen Quellen ins Projekt bringen, ohne sie einzeln
//! zu tippen.

use crate::project::{Project, Space};

/// Zerlegt CSV-Text in Zeilen und Felder. Trennzeichen ist das, was in der ersten Zeile am
/// haeufigsten vorkommt (Semikolon, Tabulator oder Komma); Felder duerfen in Anfuehrungszeichen
/// stehen, ein doppeltes Anfuehrungszeichen darin steht fuer eines.
pub fn read_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let delimiter = [';', '\t', ',']
        .into_iter()
        .max_by_key(|d| first.matches(*d).count())
        .unwrap_or(';');
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == delimiter && !quoted => row.push(std::mem::take(&mut field)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|f| !f.trim().is_empty()) {
                    rows.push(std::mem::take(&mut row));
                }
                row.clear();
            }
            c => field.push(c),
        }
    }
    row.push(field);
    if row.iter().any(|f| !f.trim().is_empty()) {
        rows.push(row);
    }
    rows.into_iter().map(|r| r.into_iter().map(|f| f.trim().to_string()).collect()).collect()
}

/// Worauf sich eine Zeile einer Gruppenadress-Liste bezieht.
#[derive(Debug, Clone, PartialEq)]
pub enum GroupLevel {
    /// Hauptgruppe, z. B. `1/-/-`.
    Main(u16),
    /// Mittelgruppe, z. B. `1/2/-`.
    Middle(u16, u16),
    Address(u16),
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupName {
    pub level: GroupLevel,
    pub name: String,
    /// Datenpunkttyp in der Schreibweise der Stammdaten, z. B. `DPST-1-1`.
    pub datapoint_type: Option<String>,
    pub description: String,
}

fn parse_level(cell: &str) -> Option<GroupLevel> {
    let parts: Vec<&str> = cell.split('/').collect();
    let [main, middle, sub] = parts[..] else { return None };
    let main: u16 = main.parse().ok().filter(|m| *m <= 31)?;
    if middle == "-" && sub == "-" {
        return Some(GroupLevel::Main(main));
    }
    let middle: u16 = middle.parse().ok().filter(|m| *m <= 7)?;
    if sub == "-" {
        return Some(GroupLevel::Middle(main, middle));
    }
    let sub: u16 = sub.parse().ok().filter(|s| *s <= 255)?;
    Some(GroupLevel::Address((main << 11) | (middle << 8) | sub))
}

/// Deutet einen Datenpunkttyp in beiden ueblichen Schreibweisen: `DPST-1-1`, `DPT-5`, `1.001`.
pub fn parse_datapoint(cell: &str) -> Option<String> {
    let cell = cell.trim();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(rest) = cell.strip_prefix("DPST-") {
        let (main, sub) = rest.split_once('-')?;
        return (digits(main) && digits(sub)).then(|| cell.to_string());
    }
    if let Some(rest) = cell.strip_prefix("DPT-") {
        return digits(rest).then(|| cell.to_string());
    }
    let (main, sub) = cell.split_once('.')?;
    if !digits(main) {
        return None;
    }
    if sub == "*" {
        return Some(format!("DPT-{}", main.parse::<u32>().ok()?));
    }
    (digits(sub) && sub.len() == 3).then(|| format!("DPST-{}-{}", main.parse::<u32>().unwrap_or(0), sub.parse::<u32>().unwrap_or(0)))
}

/// Liest eine Gruppenadress-Liste. Je Zeile zaehlt die Zelle mit der Adresse (`1/2/3`, `1/2/-`,
/// `1/-/-`); der Name ist die letzte gefuellte Zelle davor. Das passt auf den CSV-Export der ETS
/// in allen Spaltenanordnungen und auf einfache Listen `Adresse;Name`.
pub fn read_group_names(text: &str) -> Vec<GroupName> {
    let mut out = Vec::new();
    for row in read_csv(text) {
        let Some((at, level)) = row.iter().enumerate().find_map(|(i, c)| parse_level(c).map(|l| (i, l))) else { continue };
        let before = row[..at].iter().rev().find(|c| !c.is_empty());
        // Einfache Listen stellen die Adresse voran: dann steht der Name dahinter.
        let name = before.or_else(|| row.get(at + 1).filter(|c| !c.is_empty() && parse_datapoint(c).is_none()));
        let Some(name) = name else { continue };
        let after = &row[at + 1..];
        let datapoint_type = after.iter().find_map(|c| parse_datapoint(c));
        // Die Beschreibung steht in beiden Formen an dritter Stelle nach der Adresse: im Export der ETS
        // nach Central und Unfiltered, in einfachen Listen nach Name und Datenpunkttyp.
        let description = after.get(2).cloned().unwrap_or_default();
        let description = if parse_datapoint(&description).is_some() { String::new() } else { description };
        out.push(GroupName { level, name: name.clone(), datapoint_type, description });
    }
    out
}

/// Nennt der Text diese Gruppenadresse (dreistufige Schreibweise, z. B. `0/0/2`) als ganze
/// Adresse? `1/0/2` steckt zwar in `1/0/20` und `11/0/2`, ist dort aber nicht gemeint.
///
/// Damit lassen sich Adressen finden, deren Beschreibung auf eine andere verweist, etwa bei einer
/// Umstellung auf eine neue Adressstruktur ("bisher 0/0/2").
pub fn names_address(text: &str, address: &str) -> bool {
    if address.is_empty() {
        return false;
    }
    let part = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit() || c == '/');
    text.match_indices(address).any(|(at, _)| !part(text[..at].chars().next_back()) && !part(text[at + address.len()..].chars().next()))
}

/// Was beim Einlesen einer Namensliste geschehen ist.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct NameReport {
    /// Eintraege, die einen Namen bekommen haben.
    pub named: usize,
    /// Eintraege, die es im Projekt noch nicht gab und die angelegt wurden.
    pub created: usize,
    /// Haupt- und Mittelgruppen, die angelegt wurden (ohne die, die mit einer Adresse entstanden).
    pub created_ranges: usize,
    /// Zeilen, die zu nichts im Projekt passen (z. B. unbekannte Geraeteadressen).
    pub unmatched: Vec<String>,
}

/// Uebernimmt Namen von Gruppenadressen und ihren Bereichen. Adressen und Bereiche, die es im
/// Projekt noch nicht gibt, werden angelegt - so laesst sich eine geplante Struktur einlesen, bevor
/// irgendetwas verknuepft ist.
pub fn apply_group_names(project: &mut Project, names: &[GroupName]) -> NameReport {
    let mut report = NameReport::default();
    // Erst die Adressen: Dabei entstehen fehlende Haupt- und Mittelgruppen.
    for n in names {
        let GroupLevel::Address(address) = n.level else { continue };
        if project.group_address(address).is_none() {
            if let Err(e) = project.ensure_group_address(address, n.datapoint_type.as_deref()) {
                report.unmatched.push(format!("{} ({e})", n.name));
                continue;
            }
            report.created += 1;
        }
        fn find(ranges: &mut [crate::project::GroupRange], address: u16) -> Option<&mut crate::project::GroupAddress> {
            for r in ranges {
                if let Some(i) = r.addresses.iter().position(|g| g.address == address) {
                    return Some(&mut r.addresses[i]);
                }
                if let Some(g) = find(&mut r.ranges, address) {
                    return Some(g);
                }
            }
            None
        }
        if let Some(g) = find(&mut project.group_ranges, address) {
            g.name = n.name.clone();
            if n.datapoint_type.is_some() {
                g.datapoint_type = n.datapoint_type.clone();
            }
            if !n.description.is_empty() {
                g.description = n.description.clone();
            }
            report.named += 1;
        }
    }
    for n in names {
        let (start, end) = match n.level {
            GroupLevel::Main(m) => ((m << 11).max(1), (m << 11) | 0x7FF),
            GroupLevel::Middle(m, mid) => (((m << 11) | (mid << 8)).max(1), (m << 11) | (mid << 8) | 0xFF),
            GroupLevel::Address(_) => continue,
        };
        fn rename(ranges: &mut [crate::project::GroupRange], start: u16, end: u16, name: &str) -> bool {
            for r in ranges {
                if r.start == start && r.end == end {
                    r.name = name.to_string();
                    return true;
                }
                if r.start <= start && end <= r.end && rename(&mut r.ranges, start, end, name) {
                    return true;
                }
            }
            false
        }
        if rename(&mut project.group_ranges, start, end, &n.name) {
            report.named += 1;
            continue;
        }
        // Den Bereich gibt es noch nicht: anlegen.
        let fresh = |name: String, start: u16, end: u16| crate::project::GroupRange { name, start, end, ranges: Vec::new(), addresses: Vec::new() };
        let main = start >> 11;
        let (main_start, main_end) = ((main << 11).max(1), (main << 11) | 0x7FF);
        let Some(pos) = project.group_ranges.iter().position(|r| r.start <= start && end <= r.end).or_else(|| {
            // Eine Mittelgruppe ohne ihre Hauptgruppe: die Hauptgruppe gleich mit anlegen.
            match n.level {
                GroupLevel::Main(_) => None,
                _ => {
                    project.group_ranges.push(fresh(format!("Hauptgruppe {main}"), main_start, main_end));
                    report.created_ranges += 1;
                    project.group_ranges.sort_by_key(|r| r.start);
                    project.group_ranges.iter().position(|r| r.start == main_start)
                }
            }
        }) else {
            project.group_ranges.push(fresh(n.name.clone(), start, end));
            project.group_ranges.sort_by_key(|r| r.start);
            report.created_ranges += 1;
            continue;
        };
        let parent = &mut project.group_ranges[pos];
        if !parent.addresses.is_empty() && parent.ranges.is_empty() {
            // Zweistufig aufgebaute Hauptgruppe: Mittelgruppen gibt es darin nicht.
            report.unmatched.push(format!("Mittelgruppe {} (die Hauptgruppe ist zweistufig aufgebaut)", n.name));
            continue;
        }
        parent.ranges.push(fresh(n.name.clone(), start, end));
        parent.ranges.sort_by_key(|r| r.start);
        report.created_ranges += 1;
    }
    report
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceName {
    pub address: (u32, u32, u32),
    pub name: String,
    /// Ort im Gebaeude von aussen nach innen, z. B. `["EG", "Wohnzimmer"]`.
    pub room: Vec<String>,
    pub description: String,
}

fn parse_device_address(cell: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = cell.split('.').collect();
    let [a, l, d] = parts[..] else { return None };
    Some((a.parse().ok().filter(|x| *x <= 15)?, l.parse().ok().filter(|x| *x <= 15)?, d.parse().ok().filter(|x| *x <= 255)?))
}

/// Liest eine Geraeteliste mit den Spalten Adresse, Name, Raum, Beschreibung. Der Raum darf ein
/// Pfad mit `/` sein (`EG/Wohnzimmer`). Zeilen ohne physikalische Adresse (z. B. die Kopfzeile)
/// werden uebergangen.
pub fn read_device_names(text: &str) -> Vec<DeviceName> {
    read_csv(text)
        .into_iter()
        .filter_map(|row| {
            let at = row.iter().position(|c| parse_device_address(c).is_some())?;
            let cell = |i: usize| row.get(at + i).cloned().unwrap_or_default();
            Some(DeviceName {
                address: parse_device_address(&row[at])?,
                name: cell(1),
                room: cell(2).split('/').map(str::trim).filter(|p| !p.is_empty()).map(str::to_string).collect(),
                description: cell(3),
            })
        })
        .collect()
}

/// Der Ort unter `path`; fehlende Ebenen werden angelegt. Die oberste Ebene ist ein Gebaeude mit
/// dem Namen des Projekts. Darunter gilt: eine Ebene ist ein Raum, zwei sind Geschoss und Raum,
/// die dritte ist ein Verteiler im Raum.
fn room_mut<'a>(project: &'a mut Project, path: &[String]) -> &'a mut Space {
    let building_name = project.name.clone();
    if !project.spaces.iter().any(|s| s.kind == "Building") {
        project.spaces.insert(0, Space { name: building_name, kind: "Building".to_string(), spaces: vec![], devices: vec![] });
    }
    let mut node = project.spaces.iter_mut().find(|s| s.kind == "Building").unwrap();
    for (i, name) in path.iter().enumerate() {
        let kind = match (i, path.len()) {
            (0, 1) => "Room",
            (0, _) => "Floor",
            (1, _) => "Room",
            _ => "DistributionBoard",
        };
        if !node.spaces.iter().any(|s| s.name == *name) {
            node.spaces.push(Space { name: name.clone(), kind: kind.to_string(), spaces: vec![], devices: vec![] });
        }
        node = node.spaces.iter_mut().find(|s| s.name == *name).unwrap();
    }
    node
}

fn remove_from_spaces(spaces: &mut [Space], id: &str) {
    for s in spaces {
        s.devices.retain(|d| d != id);
        remove_from_spaces(&mut s.spaces, id);
    }
}

/// Setzt ein Geraet in einen Raum (und nimmt es aus seinem bisherigen).
pub fn place_device(project: &mut Project, id: &str, room: &[String]) {
    remove_from_spaces(&mut project.spaces, id);
    if !room.is_empty() {
        room_mut(project, room).devices.push(id.to_string());
    }
}

/// Uebernimmt Namen, Beschreibungen und Raeume von Geraeten, zugeordnet ueber die Adresse.
pub fn apply_device_names(project: &mut Project, names: &[DeviceName]) -> NameReport {
    let mut report = NameReport::default();
    for n in names {
        let (a, l, d) = n.address;
        let Some(id) = project.device_at(a, l, d) else {
            report.unmatched.push(format!("{a}.{l}.{d} {} (kein Geraet mit dieser Adresse)", n.name));
            continue;
        };
        let device = project.device_mut(&id).unwrap();
        if !n.name.is_empty() {
            device.name = n.name.clone();
        }
        if !n.description.is_empty() {
            device.description = n.description.clone();
        }
        if !n.room.is_empty() {
            place_device(project, &id, &n.room);
        }
        report.named += 1;
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Device;

    #[test]
    fn ets_export_und_einfache_liste() {
        let ets = "\"Main\";\"Middle\";\"Sub\";\"Address\";\"Central\";\"Unfiltered\";\"Description\";\"DatapointType\";\"Security\"\n\
                   \"Licht\";;;\"1/-/-\";;;;;\"Auto\"\n\
                   ;\"Erdgeschoss\";;\"1/0/-\";;;;;\"Auto\"\n\
                   ;;\"Kueche \"\"Decke\"\"\";\"1/0/7\";;;\"schaltet die Decke\";\"DPST-1-1\";\"Auto\"\n";
        let names = read_group_names(ets);
        assert_eq!(names.len(), 3);
        assert_eq!(names[0], GroupName { level: GroupLevel::Main(1), name: "Licht".into(), datapoint_type: None, description: String::new() });
        assert_eq!(names[1].level, GroupLevel::Middle(1, 0));
        assert_eq!(names[2].name, "Kueche \"Decke\"");
        assert_eq!(names[2].level, GroupLevel::Address(0x0807));
        assert_eq!(names[2].datapoint_type.as_deref(), Some("DPST-1-1"));
        assert_eq!(names[2].description, "schaltet die Decke");

        let simple = read_group_names("Adresse,Name,Typ\n0/1/1,Windfang Licht Status,1.001\n3/2/0,Temperatur,9.001\n");
        assert_eq!(simple.len(), 2);
        assert_eq!(simple[0].name, "Windfang Licht Status");
        assert_eq!(simple[1].datapoint_type.as_deref(), Some("DPST-9-1"));
    }

    #[test]
    fn adresse_im_text() {
        assert!(names_address("bisher 0/0/2", "0/0/2"));
        assert!(names_address("0/0/2", "0/0/2"));
        assert!(names_address("ersetzt 1/0/2 und 1/0/3.", "1/0/3"));
        assert!(names_address("(1/0/2)", "1/0/2"));
        assert!(!names_address("bisher 1/0/20", "1/0/2"));
        assert!(!names_address("bisher 11/0/2", "1/0/2"));
        assert!(!names_address("bisher 1/0/2/4", "1/0/2"));
        assert!(!names_address("", "1/0/2"));
        assert!(!names_address("Küche 1/0/2", ""));
        // Umlaute vor der Adresse stoeren die Zeichengrenzen nicht.
        assert!(names_address("Küche 1/0/2", "1/0/2"));
    }

    #[test]
    fn datenpunkttypen() {
        assert_eq!(parse_datapoint("1.001").as_deref(), Some("DPST-1-1"));
        assert_eq!(parse_datapoint("5.*").as_deref(), Some("DPT-5"));
        assert_eq!(parse_datapoint("DPST-9-1").as_deref(), Some("DPST-9-1"));
        assert_eq!(parse_datapoint("Kueche"), None);
        assert_eq!(parse_datapoint("1.5"), None);
    }

    #[test]
    fn null_ist_keine_gruppenadresse() {
        let mut p = Project::new("Haus");
        assert!(p.ensure_group_address(0, None).is_err());
        assert!(p.group_ranges.is_empty());
        // Eine Namensliste mit 0/0/0 brachte das Werkzeug frueher zum Absturz; jetzt wird die Zeile
        // gemeldet und der Rest uebernommen.
        let r = apply_group_names(&mut p, &read_group_names("0/0/0;Ungueltig\n0/0/1;Licht"));
        assert_eq!(r.created, 1);
        assert_eq!(r.unmatched.len(), 1);
        assert!(r.unmatched[0].contains("0/0/0"), "{:?}", r.unmatched);
        assert!(p.group_address(0).is_none());
        assert_eq!(p.group_address(1).unwrap().name, "Licht");
    }

    #[test]
    fn namen_und_raeume_uebernehmen() {
        let mut p = Project::new("Haus");
        p.line_mut(1, 1).devices.push(Device { id: "D-1".into(), address: Some(12), name: "alt".into(), ..Default::default() });
        p.ensure_group_address(0x0101, None).unwrap();
        let r = apply_group_names(
            &mut p,
            &read_group_names("0/1/1;Windfang Licht Status;1.001\n0/1/-;Status\n0/-/-;Licht\n0/2/9;Neu\n7/-/-;Leer\n9/3/-;Reserve"),
        );
        assert_eq!((r.named, r.created), (4, 1));
        // Bereiche ohne Adressen werden angelegt; eine Mittelgruppe bringt ihre Hauptgruppe mit.
        assert_eq!(r.created_ranges, 3);
        assert!(r.unmatched.is_empty(), "{:?}", r.unmatched);
        let leer = p.group_ranges.iter().find(|g| g.start == 7 << 11).unwrap();
        assert_eq!((leer.name.as_str(), leer.end), ("Leer", (7 << 11) | 0x7FF));
        let neun = p.group_ranges.iter().find(|g| g.start == 9 << 11).unwrap();
        assert_eq!((neun.name.as_str(), neun.ranges[0].name.as_str(), neun.ranges[0].start), ("Hauptgruppe 9", "Reserve", (9 << 11) | (3 << 8)));
        // Eine spaeter angelegte Adresse findet ihre Mittelgruppe.
        p.ensure_group_address((9 << 11) | (3 << 8) | 4, None).unwrap();
        assert_eq!(p.group_ranges.iter().find(|g| g.start == 9 << 11).unwrap().ranges.len(), 1);
        assert_eq!(p.group_address(0x0101).unwrap().name, "Windfang Licht Status");
        assert_eq!(p.group_ranges[0].name, "Licht");
        assert_eq!(p.group_ranges[0].ranges[0].name, "Status");

        let d = apply_device_names(&mut p, &read_device_names("Adresse;Name;Raum\n1.1.12;Glastaster Flur;EG/Flur\n1.1.99;gibt es nicht;EG/Flur"));
        assert_eq!(d.named, 1);
        assert_eq!(d.unmatched.len(), 1);
        assert_eq!(p.device("D-1").unwrap().device.name, "Glastaster Flur");
        let room = &p.spaces[0].spaces[0].spaces[0];
        assert_eq!((room.name.as_str(), room.kind.as_str(), room.devices.len()), ("Flur", "Room", 1));
        place_device(&mut p, "D-1", &["EG".into(), "HWR".into(), "Schaltschrank".into()]);
        let hwr = p.spaces[0].spaces[0].spaces.iter().find(|s| s.name == "HWR").unwrap();
        assert_eq!((hwr.kind.as_str(), hwr.spaces[0].kind.as_str()), ("Room", "DistributionBoard"));
        // Umzug in einen anderen Raum nimmt das Geraet aus dem alten.
        place_device(&mut p, "D-1", &["OG".into(), "Bad".into()]);
        assert!(p.spaces[0].spaces[0].spaces[0].devices.is_empty());
    }
}

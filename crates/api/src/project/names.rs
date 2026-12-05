//! Namen im Projekt: Geraete, Gruppenadressen, Bereiche und Linien umbenennen, Namenslisten
//! uebernehmen, unbenutzte Gruppenadressen loeschen.

use super::*;

impl Session {
    /// Aendert Name und/oder Beschreibung eines Geraets.
    pub fn project_update_device(&mut self, id: &str, name: Option<&str>, description: Option<&str>) -> Result<(), String> {
        let project = self.touch()?;
        let device = project.device_mut(id).ok_or_else(|| format!("Das Geraet {id} gibt es im Projekt nicht."))?;
        if let Some(n) = name {
            device.name = n.trim().to_string();
        }
        if let Some(d) = description {
            device.description = d.trim().to_string();
        }
        Ok(())
    }

    /// Aendert Name, Datenpunkttyp und/oder Beschreibung einer Gruppenadresse. Der Typ darf als
    /// `1.001` oder `DPST-1-1` angegeben werden; leer entfernt ihn.
    pub fn project_update_group(
        &mut self,
        address: u16,
        name: Option<&str>,
        datapoint: Option<&str>,
        description: Option<&str>,
    ) -> Result<(), String> {
        let datapoint = match datapoint.map(str::trim) {
            None => None,
            Some("") => Some(None),
            Some(text) => Some(Some(parse_datapoint(text).ok_or_else(|| {
                format!("{text:?} ist kein Datenpunkttyp. Erwartet wird eine Angabe wie 1.001 oder 9.001.")
            })?)),
        };
        let project = self.touch()?;
        let group = project
            .group_address_mut(address)
            .ok_or_else(|| format!("Die Gruppenadresse {} gibt es im Projekt nicht.", group_address_text(address)))?;
        if let Some(n) = name {
            group.name = n.trim().to_string();
        }
        if let Some(d) = datapoint {
            group.datapoint_type = d;
        }
        if let Some(d) = description {
            group.description = d.trim().to_string();
        }
        Ok(())
    }

    /// Benennt einen Bereich von Gruppenadressen um (Haupt- oder Mittelgruppe).
    pub fn project_rename_range(&mut self, start: u16, end: u16, name: &str) -> Result<(), String> {
        let range = self.touch()?.group_range_mut(start, end).ok_or("Diesen Bereich gibt es im Projekt nicht.")?;
        range.name = name.trim().to_string();
        Ok(())
    }

    /// Benennt einen Bereich (ohne `line`) oder eine Linie der Topologie um.
    pub fn project_rename_topology(&mut self, area: u32, line: Option<u32>, name: &str) -> Result<(), String> {
        let project = self.touch()?;
        let a = project.areas.iter_mut().find(|a| a.address == area).ok_or("Diesen Bereich gibt es im Projekt nicht.")?;
        match line {
            None => a.name = name.trim().to_string(),
            Some(l) => {
                a.lines.iter_mut().find(|x| x.address == l).ok_or("Diese Linie gibt es im Projekt nicht.")?.name = name.trim().to_string()
            }
        }
        Ok(())
    }

    /// Loescht eine Gruppenadresse aus dem Projekt. Nur moeglich, solange nichts mit ihr verknuepft ist.
    pub fn project_delete_group(&mut self, address: u16) -> Result<(), String> {
        let text = group_address_text(address);
        let open = self.open()?;
        if open.project.group_address(address).is_none() {
            return Err(format!("Die Gruppenadresse {text} gibt es im Projekt nicht."));
        }
        let users: Vec<String> = open
            .project
            .devices()
            .into_iter()
            .filter(|p| p.device.links.values().flatten().any(|g| *g == address))
            .map(|p| p.address().unwrap_or_else(|| p.device.name.clone()))
            .collect();
        if !users.is_empty() {
            return Err(format!("{text} ist noch verknüpft (Geräte: {}). Erst die Verknüpfungen lösen.", users.join(", ")));
        }
        self.touch()?.remove_group_address(address);
        Ok(())
    }

    /// Liest Namen von Gruppenadressen aus einer CSV-Datei (Export der ETS oder einfache Liste).
    pub fn project_import_group_names(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let names = read_group_names(&text);
        if names.is_empty() {
            return Err(format!("{}: keine Zeile mit einer Gruppenadresse gefunden.", path.display()));
        }
        let report = apply_group_names(self.touch()?, &names);
        let mut notes = vec![format!(
            "Gruppenadressen aus der Liste: {} Einträge benannt, davon {} Adressen neu angelegt; {} Bereiche ohne Adressen neu angelegt.",
            report.named, report.created, report.created_ranges
        )];
        notes.extend(report.unmatched.iter().map(|u| format!("Nicht zugeordnet: {u}")));
        self.open_mut()?.notes = notes.clone();
        Ok(notes)
    }

    /// Liest Namen und Raeume von Geraeten aus einer CSV-Datei (Adresse, Name, Raum, Beschreibung).
    pub fn project_import_device_names(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let names = read_device_names(&text);
        if names.is_empty() {
            return Err(format!("{}: keine Zeile mit einer physikalischen Adresse gefunden.", path.display()));
        }
        let report = apply_device_names(self.touch()?, &names);
        let mut notes = vec![format!("Geraete: {} benannt.", report.named)];
        notes.extend(report.unmatched.iter().map(|u| format!("Nicht zugeordnet: {u}")));
        self.open_mut()?.notes = notes.clone();
        Ok(notes)
    }
}

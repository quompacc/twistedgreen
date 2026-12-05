//! Geraeteabbilder ins Projekt uebernehmen: den eingelesenen Stand der Geraete und Sollstaende
//! (z. B. aus einer Planung).

use super::*;

impl Session {
    pub(super) fn image_state(&mut self, file: &str) -> Result<ImageState, String> {
        let path = self.dump_path(file)?;
        let switches = self.sources.switches.clone();
        self.image_state_at(&path, switches.as_deref())
    }

    /// Stand eines Abbilds an beliebiger Stelle, mit den Werten ohne Speicher aus `switches`
    /// (sonst aus dem Projekt). Prueft dabei, dass die Auswertung die Objekttabelle des Abbilds
    /// ergibt; sonst stimmen die Werte ohne Speicher nicht.
    pub(super) fn image_state_at(&mut self, path: &Path, switches: Option<&Path>) -> Result<ImageState, String> {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let address = json["pa"].as_str().ok_or("Im Abbild fehlt die Adresse.")?.to_string();
        let application = json["app"].as_str().ok_or("Im Abbild fehlt die Applikation.")?.to_string();
        let app = self.app(&application)?;
        let application_name = self.app_name(&app);
        if !app.module_defs.is_empty() {
            return Err(format!("{address}: Die Applikation ist aus Modulen aufgebaut und laesst sich noch nicht auswerten."));
        }
        let master = self.master.as_ref().ok_or("Die Stammdaten (knx_master.xml) fehlen.")?;
        let mem = memory_of(&json)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let values = Values::from_device(&app, &mem, &self.switches_from(switches, &name, Some(&address), &app)?)?;
        let ev = evaluate(&app, &values)?;
        let report = check_image(&app, master, &mem)?;
        let mut state = device_state(&app, &values, &ev, &report)?;
        // Vorab pruefen, damit ein Geraet nicht nur zur Haelfte uebernommen wird.
        if state.links.values().flatten().any(|ga| *ga == 0) {
            return Err(format!("{address}: Das Abbild verknüpft ein Objekt mit 0/0/0; das ist keine gültige Gruppenadresse."));
        }
        if report.unexplained_bits() > 0 {
            state.notes.push(format!("{} Bit im Speicher lassen sich nicht aus dem Katalog erklären.", report.unexplained_bits()));
        }
        state.notes.extend(report.inconsistencies.iter().cloned());
        let objects = twistedgreen_kern::image::check_objects(&app, master, &ev, &report)?;
        if !objects.is_ok() {
            state.notes.push(format!(
                "Die Objekttabelle im Abbild passt bei {} Objekten nicht zur Auswertung (Objekte {:?}); vermutlich stimmen Werte ohne Speicher nicht.",
                objects.active_wrong.len() + objects.inactive_wrong.len() + objects.linked_but_inactive.len(),
                objects
                    .active_wrong
                    .iter()
                    .chain(&objects.inactive_wrong)
                    .map(|w| w.0)
                    .chain(objects.linked_but_inactive.iter().copied())
                    .collect::<Vec<_>>()
            ));
        }
        let mut datapoints = HashMap::new();
        for (key, gas) in &state.links {
            let Some(cr) = app.com_refs.iter().find(|c| c.id == *key) else { continue };
            let co = &app.com_objects[cr.com_object as usize];
            if let Some(dpt) = cr.datapoint_types.as_ref().unwrap_or(&co.datapoint_types).first() {
                for ga in gas {
                    datapoints.entry(*ga).or_insert_with(|| dpt.clone());
                }
            }
        }
        Ok(ImageState { file: name, address, application, application_name, state, datapoints })
    }

    /// Uebernimmt Sollstaende aus Abbildern, die nicht vom Geraet stammen (z. B. aus einer Planung):
    /// Parameter und Verknuepfungen der Geraete gleicher Adresse und Applikation werden ersetzt.
    /// Der eingelesene Stand der Geraete bleibt Grundlage fuer den Abgleich; danach zeigt er, was
    /// eine Programmierung schreiben wuerde. Je Adresse zaehlt das letzte Abbild im Ordner.
    ///
    /// `values` (wahlweise): je Abbild Werte, die danach gesetzt werden wie von Hand (JSON:
    /// Dateiname -> Ansicht-Id oder Parametername -> Wert). Gesetzt werden nur sichtbare Ansichten,
    /// deren Wert abweicht, mit allen Regeln einer Parameteraenderung.
    pub fn project_apply_target_images(&mut self, dir: &Path, switches: Option<&Path>, values: Option<&Path>) -> Result<Vec<TargetResult>, String> {
        let wanted: serde_json::Value = match values {
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
            }
            None => serde_json::Value::Null,
        };
        self.open()?;
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json") && Some(p.as_path()) != switches && Some(p.as_path()) != values)
            .collect();
        files.sort();
        let mut out = Vec::new();
        let mut notes = Vec::new();
        for path in files {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let json: serde_json::Value = match std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()) {
                Some(j) => j,
                None => continue,
            };
            if !json["segments"].is_object() {
                continue;
            }
            let image = match self.image_state_at(&path, switches) {
                Ok(i) => i,
                Err(e) => {
                    notes.push(format!("{name}: nicht übernommen ({e})"));
                    continue;
                }
            };
            let Some((area, line, number)) = parse_address(&image.address) else {
                notes.push(format!("{name}: Adresse {:?} nicht deutbar", image.address));
                continue;
            };
            let project = &mut self.project.as_mut().unwrap().project;
            let Some(id) = project.device_at(area, line, number) else {
                notes.push(format!("{name}: Das Gerät {} gibt es im Projekt nicht.", image.address));
                continue;
            };
            let device = project.device_mut(&id).unwrap();
            if device.application.as_deref() != Some(image.application.as_str()) {
                notes.push(format!(
                    "{name}: Im Projekt hat {} die Applikation {}, das Abbild {}. Nicht übernommen.",
                    image.address,
                    device.application.as_deref().unwrap_or("keine"),
                    image.application
                ));
                continue;
            }
            device.parameters = image.state.parameters;
            device.links = image.state.links;
            let gas: Vec<u16> = device.links.values().flatten().copied().collect();
            for ga in gas {
                project.ensure_group_address(ga, image.datapoints.get(&ga).map(String::as_str))?;
            }
            for n in &image.state.notes {
                notes.push(format!("{}: {n}", image.address));
            }
            self.project.as_mut().unwrap().dirty = true;
            let mut device_notes = image.state.notes.clone();
            let mut set = 0;
            if let Some(map) = wanted.get(&name).and_then(|v| v.as_object()) {
                let (count, problems) = self.apply_named_values(&id, map)?;
                set = count;
                for p in &problems {
                    notes.push(format!("{}: {p}", image.address));
                }
                device_notes.extend(problems);
            }
            let view = self.changed(&id)?;
            let compare = self.project_compare(&id).ok();
            out.push(TargetResult {
                file: name,
                address: image.address.clone(),
                modified: view.modified,
                changed_bytes: compare.as_ref().map(|c| c.changed_bytes),
                values_set: set,
                notes: device_notes,
            });
        }
        let open = self.project.as_mut().unwrap();
        notes.extend(open.project.check());
        open.notes = notes;
        Ok(out)
    }

    /// Setzt Werte nach Ansicht-Id oder Parametername auf die sichtbaren Ansichten eines Geraets,
    /// wie von Hand. Weil eine Aenderung andere Ansichten sichtbar machen kann, wird wiederholt, bis
    /// nichts mehr zu tun ist. Liefert die Zahl der gesetzten Werte und, was sich nicht setzen liess.
    pub(super) fn apply_named_values(&mut self, id: &str, wanted: &serde_json::Map<String, serde_json::Value>) -> Result<(usize, Vec<String>), String> {
        let mut set = 0;
        let mut problems = std::collections::BTreeMap::new();
        for _ in 0..5 {
            let view = self.project_device(id)?;
            let mut params = Vec::new();
            fn walk<'a>(nodes: &'a [ViewNode], out: &mut Vec<&'a twistedgreen_kern::view::ParamView>) {
                for n in nodes {
                    match n {
                        ViewNode::Param(p) => out.push(p),
                        ViewNode::Channel { children, .. } | ViewNode::Block { children, .. } => walk(children, out),
                        ViewNode::Separator { .. } => {}
                    }
                }
            }
            walk(&view.parameters, &mut params);
            let app = {
                let app_id = self.open()?.project.device(id).and_then(|p| p.device.application.clone()).ok_or("Gerät ohne Applikation")?;
                self.app(&app_id)?
            };
            let mut todo = Vec::new();
            for p in &params {
                let r = &app.refs[p.ref_idx as usize];
                let name = &app.params[r.param as usize].name;
                let Some(v) = wanted.get(&r.id).or_else(|| wanted.get(name)) else { continue };
                let text = match v {
                    serde_json::Value::String(t) => t.clone(),
                    other => other.to_string(),
                };
                if p.raw != text {
                    todo.push((r.id.clone(), name.clone(), text));
                }
            }
            if todo.is_empty() {
                break;
            }
            let mut progressed = false;
            for (ref_id, name, text) in todo {
                match self.project_set_parameter(id, &ref_id, &text) {
                    Ok(_) => {
                        set += 1;
                        progressed = true;
                        problems.remove(&ref_id);
                    }
                    Err(e) => {
                        problems.insert(ref_id, format!("{name} = {text} nicht gesetzt: {e}"));
                    }
                }
            }
            if !progressed {
                break;
            }
        }
        Ok((set, problems.into_values().collect()))
    }

    /// Uebernimmt den Stand der eingelesenen Geraete ins Projekt. Je Adresse zaehlt das juengste
    /// Abbild. Geraete, die es im Projekt noch nicht gibt, werden angelegt; fehlende
    /// Gruppenadressen ebenso.
    pub fn project_apply_images(&mut self) -> Result<usize, String> {
        self.open()?;
        let mut latest: BTreeMap<Vec<u32>, String> = BTreeMap::new();
        for d in self.devices()? {
            // devices() ist nach Adresse und Dateiname sortiert: Der letzte Eintrag gewinnt.
            latest.insert(crate::address_key(&d.address), d.file);
        }
        let mut notes = Vec::new();
        let mut applied = 0;
        for file in latest.into_values() {
            let image = match self.image_state(&file) {
                Ok(i) => i,
                Err(e) => {
                    notes.push(format!("{file}: nicht uebernommen ({e})"));
                    continue;
                }
            };
            let Some((area, line, number)) = parse_address(&image.address) else {
                notes.push(format!("{file}: Adresse {:?} nicht deutbar", image.address));
                continue;
            };
            let project = &mut self.project.as_mut().unwrap().project;
            let id = match project.device_at(area, line, number) {
                Some(id) => id,
                None => {
                    let id = project.next_device_id();
                    let l = project.line_mut(area, line);
                    l.devices.push(Device { id: id.clone(), address: Some(number), name: image.application_name.clone(), ..Default::default() });
                    l.devices.sort_by_key(|d| d.address);
                    id
                }
            };
            let device = project.device_mut(&id).unwrap();
            if let Some(old) = &device.application {
                if *old != image.application {
                    notes.push(format!(
                        "{}: Im Geraet laeuft {}, im Projekt stand {old}. Uebernommen wurde der Stand des Geraets.",
                        image.address, image.application
                    ));
                    device.modules.clear();
                }
            }
            device.application = Some(image.application.clone());
            device.parameters = image.state.parameters;
            device.links = image.state.links;
            device.source = Some(image.file.clone());
            device.read_from_device = true;
            device.modified = false;
            for n in image.state.notes {
                notes.push(format!("{}: {n}", image.address));
            }
            let gas: Vec<u16> = device.links.values().flatten().copied().collect();
            for ga in gas {
                project.ensure_group_address(ga, image.datapoints.get(&ga).map(String::as_str))?;
            }
            applied += 1;
        }
        let open = self.project.as_mut().unwrap();
        notes.extend(open.project.check());
        open.notes = notes;
        open.dirty = true;
        Ok(applied)
    }
}

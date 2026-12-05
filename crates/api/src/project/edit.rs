//! Ein Geraet im Projekt aendern: Parameter und Verknuepfungen, und der Abgleich mit seinem
//! zuletzt eingelesenen Stand.

use super::*;

impl Session {
    /// Erzeugt das Speicherabbild eines Geraets aus dem Projekt. Ausgangspunkt ist der zuletzt
    /// eingelesene Speicher (soweit vorhanden und passend), damit Inhalte ohne Wirkung unberuehrt
    /// bleiben.
    pub(crate) fn image_for(&mut self, id: &str) -> Result<Prepared, String> {
        let (device, address) = {
            let open = self.open()?;
            let placed = open.project.device(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?;
            (placed.device.clone(), placed.address())
        };
        let app_id = device.application.as_ref().ok_or("Dieses Gerät hat kein Applikationsprogramm.")?;
        let app = self.app(app_id)?;
        if !app.module_defs.is_empty() {
            return Err("Diese Applikation ist aus Modulen aufgebaut; ihr Speicherabbild lässt sich noch nicht erzeugen.".into());
        }
        let address = address.ok_or("Das Gerät hat noch keine physikalische Adresse.")?;
        let individual =
            parse_address(&address).map(|(a, l, d)| ((a << 12) | (l << 8) | d) as u16).ok_or("Die physikalische Adresse ist nicht deutbar.")?;
        let (values, mut notes) = Values::from_project(&app, &device.parameters)?;
        let ev = evaluate(&app, &values)?;
        let (links, dormant) = object_links(&app, &ev, &device.links);
        if !dormant.is_empty() {
            notes.push(format!(
                "{} Verknüpfungen hängen an Objekten, die bei den aktuellen Parametern nicht aktiv sind. Sie kommen nicht ins Gerät.",
                dormant.len()
            ));
        }
        // Der zuletzt eingelesene Speicher, sofern das Abbild noch da ist und zur Applikation passt.
        let mut base = None;
        if let Some(file) = device.source.as_ref().filter(|_| device.read_from_device) {
            let read = self.dump_path(file).and_then(|path| {
                let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
                if json["app"].as_str() != Some(app_id.as_str()) {
                    return Err(format!("{file} gehört zu einer anderen Applikation ({}).", json["app"].as_str().unwrap_or("?")));
                }
                memory_of(&json)
            });
            match read {
                Ok(mem) => base = Some((file.clone(), mem)),
                Err(e) => notes.push(format!("Der eingelesene Stand lässt sich nicht vergleichen: {e}")),
            }
        }
        let master = self.master.as_ref().ok_or("Die Stammdaten (knx_master.xml) fehlen.")?;
        let mut built = build_image(&app, master, &values, &ev, individual, &links, base.as_ref().map(|b| &b.1))
            .map_err(|e| format!("Für dieses Gerät lässt sich das Speicherabbild noch nicht erzeugen. Grund: {e}"))?;
        if device.reset_leftovers {
            let bits = reset_leftovers(&app, &mut built);
            notes.push(format!(
                "Reste früherer Einstellungen werden auf den Auslieferungszustand des Katalogs zurückgesetzt ({bits} Bit)."
            ));
        }
        Ok(Prepared { app, values, built, base, address, individual, notes })
    }

    /// Vergleicht das Speicherabbild eines Geraets laut Projekt mit dem zuletzt eingelesenen
    /// Speicher: Das ist, was eine Programmierung schreiben wuerde.
    pub fn project_compare(&mut self, id: &str) -> Result<CompareView, String> {
        let Prepared { app, values, built, base, notes, .. } = self.image_for(id)?;
        let segments = built.memory.segments.iter().map(|(a, d)| SegmentInfo { address: format!("{a:04X}"), size: d.len() }).collect();
        let mut rows = Vec::new();
        if let Some((_, mem)) = &base {
            let mut where_ = HashMap::new();
            labels(&build_view(&app, &values, &self.language)?, "", &mut where_);
            for c in compare(&built, mem)? {
                let mut what: Vec<String> = c.tables.iter().map(|t| t.to_string()).collect();
                for r in &c.refs {
                    let r = &app.refs[*r as usize];
                    let text = where_.get(&r.id).cloned().unwrap_or_else(|| format!("{} (nicht sichtbar)", app.params[r.param as usize].name));
                    if !what.contains(&text) {
                        what.push(text);
                    }
                }
                if what.is_empty() {
                    what.push("Rest früherer Einstellung → Auslieferungszustand".to_string());
                }
                rows.push(ChangeRow {
                    address: format!("{:04X}", c.segment as usize + c.offset),
                    old: c.old.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "),
                    new: c.new.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "),
                    what,
                });
            }
        }
        Ok(CompareView {
            source: base.map(|b| b.0),
            segments,
            changed_bytes: rows.iter().map(|r| r.new.split(' ').count()).sum(),
            changes: rows,
            notes,
        })
    }

    /// Setzt den Wert eines Parameters (Ansicht `ref_id`, Wert in Katalogschreibweise) und fuehrt
    /// die Folgen aus. Liefert die neue Ansicht des Geraets.
    pub fn project_set_parameter(&mut self, id: &str, ref_id: &str, value: &str) -> Result<DeviceView, String> {
        let device = {
            let open = self.open()?;
            open.project.device(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?.device.clone()
        };
        let app_id = device.application.as_ref().ok_or("Dieses Gerät hat kein Applikationsprogramm.")?;
        let app = self.app(app_id)?;
        if !app.module_defs.is_empty() {
            return Err("Diese Applikation ist aus Modulen aufgebaut und lässt sich noch nicht bearbeiten.".into());
        }
        let ref_idx = app.refs.iter().position(|r| r.id == ref_id).ok_or_else(|| format!("Die Ansicht {ref_id} gibt es nicht."))? as u32;
        if let Some(reason) = lock_reason(&app, ref_idx) {
            return Err(reason);
        }
        let (mut values, _) = Values::from_project(&app, &device.parameters)?;
        if !evaluate(&app, &values)?.visible[ref_idx as usize] {
            return Err("Dieser Parameter ist bei den aktuellen Einstellungen nicht sichtbar.".into());
        }
        let wanted = validate(&app, ref_idx, value)?;
        let (changed, _) = set_parameter(&app, &mut values, ref_idx, wanted)?;
        let defaults = Values::defaults(&app)?;
        let stored = self.touch()?.device_mut(id).unwrap();
        for i in changed {
            let key = app.refs[i as usize].id.clone();
            match value_text(values.get(i)) {
                Some(text) if values.get(i) != defaults.get(i) => {
                    stored.parameters.insert(key, text);
                }
                _ => {
                    stored.parameters.remove(&key);
                }
            }
        }
        self.changed(id)
    }

    /// Nach einer Aenderung an einem Geraet: Kennzeichen "seit dem Einlesen geaendert" neu
    /// bestimmen und die neue Ansicht liefern. Wo sich ein Abgleich bilden laesst, zaehlt er:
    /// Stellt man den alten Stand wieder her, faellt das Kennzeichen weg.
    pub(crate) fn changed(&mut self, id: &str) -> Result<DeviceView, String> {
        let differs = match self.project_compare(id) {
            Ok(c) if c.source.is_some() => !c.changes.is_empty(),
            _ => true,
        };
        self.touch()?.device_mut(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?.modified = differs;
        self.project_device(id)
    }

    /// Geraet samt Applikation und Auswertung, als Grundlage fuer Aenderungen an Verknuepfungen.
    pub(super) fn evaluated(&mut self, id: &str) -> Result<(Device, std::sync::Arc<twistedgreen_kern::model::AppProgram>, Values, twistedgreen_kern::eval::Evaluation), String> {
        let device = self.open()?.project.device(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?.device.clone();
        let app_id = device.application.as_ref().ok_or("Dieses Gerät hat kein Applikationsprogramm.")?;
        let app = self.app(app_id)?;
        if !app.module_defs.is_empty() {
            return Err("Diese Applikation ist aus Modulen aufgebaut und lässt sich noch nicht bearbeiten.".into());
        }
        let (values, _) = Values::from_project(&app, &device.parameters)?;
        let ev = evaluate(&app, &values)?;
        Ok((device, app, values, ev))
    }

    /// Laenge eines Datenpunkttyps in Bit laut Stammdaten (`DPST-1-1` oder `DPT-1`).
    pub(super) fn datapoint_bits(&self, id: &str) -> Option<u32> {
        let main: u32 = id.split('-').nth(1)?.parse().ok()?;
        self.master.as_ref()?.datapoint_types.iter().find(|d| d.number == main).map(|d| d.size_in_bit)
    }

    /// Verknuepft ein Objekt eines Geraets mit einer Gruppenadresse. Gibt es die Adresse noch
    /// nicht, wird sie angelegt (mit `name`, falls angegeben). Eine Adresse ohne Datenpunkttyp
    /// uebernimmt den des Objekts. Abgelehnt wird, was sich auf dem Bus nicht verstehen kann:
    /// unterschiedliche Laengen von Objekt, Adresse und den schon verknuepften Objekten.
    pub fn project_link(&mut self, id: &str, object: u32, address: u16, name: Option<&str>, sending: bool) -> Result<DeviceView, String> {
        let (device, app, values, ev) = self.evaluated(id)?;
        let text = group_address_text(address);
        let view = build_objects(&app, &values, &ev, &self.language)
            .into_iter()
            .find(|o| o.number == object)
            .ok_or_else(|| format!("Das Objekt {object} ist bei den aktuellen Einstellungen nicht aktiv."))?;
        let size_text = |bits: u32| if bits < 8 { format!("{bits} Bit") } else { format!("{} Byte", bits / 8) };
        let existing = self.open()?.project.group_address(address).cloned();
        if let Some(bits) = view.size_bits {
            if let Some(dpt) = existing.as_ref().and_then(|g| g.datapoint_type.as_deref()) {
                if let Some(expected) = self.datapoint_bits(dpt).filter(|e| *e != bits) {
                    return Err(format!(
                        "Das passt nicht zusammen: Das Objekt ist {} lang, die Gruppenadresse {text} hat den Typ {} ({}).",
                        size_text(bits),
                        datapoint_text(dpt),
                        size_text(expected)
                    ));
                }
            }
            if existing.is_some() {
                let other = self.project_group(address)?.uses.into_iter().find(|u| u.object.size_bits.is_some_and(|b| b != bits));
                if let Some(u) = other {
                    return Err(format!(
                        "Das passt nicht zusammen: Das Objekt ist {} lang, an {text} hängt aber schon ein Objekt mit {} ({} {}, Objekt {}).",
                        size_text(bits),
                        size_text(u.object.size_bits.unwrap()),
                        u.device_address.as_deref().unwrap_or(""),
                        u.device_name,
                        u.object.number
                    ));
                }
            }
        }
        let mut links = device.links.clone();
        link(&app, &ev, &mut links, object, address, sending)?;
        // Datenpunkttyp des Objekts (seiner geltenden Ansicht), fuer Adressen ohne eigenen Typ.
        let datapoint = ev.object_refs(&app).get(&object).and_then(|r| {
            let cr = &app.com_refs[*r as usize];
            cr.datapoint_types.as_ref().unwrap_or(&app.com_objects[cr.com_object as usize].datapoint_types).first().cloned()
        });
        let project = self.touch()?;
        if existing.is_none() {
            project.ensure_group_address(address, datapoint.as_deref())?;
            if let (Some(n), Some(g)) = (name.map(str::trim).filter(|n| !n.is_empty()), project.group_address_mut(address)) {
                g.name = n.to_string();
            }
        } else if let Some(g) = project.group_address_mut(address).filter(|g| g.datapoint_type.is_none()) {
            g.datapoint_type = datapoint;
        }
        project.device_mut(id).unwrap().links = links;
        self.changed(id)
    }

    /// Verknuepft mehrere Objekte eines Geraets mit vorhandenen Gruppenadressen, als hoerende
    /// Adressen. Alles oder nichts: Laesst sich eine Verknuepfung nicht anlegen, bleibt das
    /// Projekt, wie es war, und die Meldung nennt das Objekt.
    pub fn project_link_many(&mut self, id: &str, links: &[(u32, u16)]) -> Result<DeviceView, String> {
        if links.is_empty() {
            return Err("Es ist keine Verknüpfung ausgewählt.".into());
        }
        let (before, dirty) = {
            let open = self.open()?;
            (open.project.clone(), open.dirty)
        };
        for (object, address) in links {
            let text = group_address_text(*address);
            if self.open()?.project.group_address(*address).is_none() {
                self.restore(before, dirty);
                return Err(format!("Objekt {object}: Die Gruppenadresse {text} gibt es im Projekt nicht. Es wurde nichts übernommen."));
            }
            if let Err(e) = self.project_link(id, *object, *address, None, false) {
                self.restore(before, dirty);
                return Err(format!("Objekt {object} mit {text}: {e} Es wurde nichts übernommen."));
            }
        }
        self.project_device(id)
    }

    pub(super) fn restore(&mut self, project: Project, dirty: bool) {
        if let Some(open) = self.project.as_mut() {
            open.project = project;
            open.dirty = dirty;
        }
    }

    /// Loest die Verknuepfung eines Objekts mit einer Gruppenadresse. Die Adresse selbst bleibt
    /// im Projekt.
    pub fn project_unlink(&mut self, id: &str, object: u32, address: u16) -> Result<DeviceView, String> {
        let (device, app, _, ev) = self.evaluated(id)?;
        let mut links = device.links.clone();
        unlink(&app, &ev, &mut links, object, address)?;
        self.touch()?.device_mut(id).unwrap().links = links;
        self.changed(id)
    }

    /// Macht eine verknuepfte Gruppenadresse zur sendenden des Objekts.
    pub fn project_set_sending(&mut self, id: &str, object: u32, address: u16) -> Result<DeviceView, String> {
        let (device, app, _, ev) = self.evaluated(id)?;
        let mut links = device.links.clone();
        make_sending(&app, &ev, &mut links, object, address)?;
        self.touch()?.device_mut(id).unwrap().links = links;
        self.changed(id)
    }

    /// Entfernt die ruhenden Verknuepfungen eines Geraets: solche an Objekten, die bei den
    /// aktuellen Parametern nicht aktiv sind.
    pub fn project_remove_dormant_links(&mut self, id: &str) -> Result<DeviceView, String> {
        let (device, app, _, ev) = self.evaluated(id)?;
        let (_, dormant) = object_links(&app, &ev, &device.links);
        let stored = self.touch()?.device_mut(id).unwrap();
        for key in dormant {
            stored.links.remove(&key);
        }
        self.changed(id)
    }

    /// Schaltet fuer ein Geraet ein, dass das naechste Laden Reste frueherer Einstellungen auf den
    /// Auslieferungszustand des Katalogs zuruecksetzt (`build::reset_leftovers`).
    pub fn project_set_reset_leftovers(&mut self, id: &str, on: bool) -> Result<DeviceView, String> {
        self.open()?.project.device(id).ok_or_else(|| format!("Das Gerät {id} gibt es im Projekt nicht."))?;
        self.touch()?.device_mut(id).unwrap().reset_leftovers = on;
        self.changed(id)
    }
}

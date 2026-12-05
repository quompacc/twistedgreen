//! Was die Oberflaeche vom Projekt zeigt: Uebersicht fuer den Baum, ein Geraet, eine
//! Gruppenadresse, die Pruefung.

use super::*;

impl Session {
    pub(super) fn device_item(&self, placed: &twistedgreen_kern::project::Placed) -> DeviceItem {
        let d = placed.device;
        DeviceItem {
            id: d.id.clone(),
            address: placed.address(),
            name: d.name.clone(),
            known: d.application.as_ref().is_some_and(|a| self.library.as_ref().is_some_and(|l| l.has_app(a))),
            has_application: d.application.is_some(),
            read_from_device: d.read_from_device,
            modified: d.modified,
        }
    }

    pub fn project_overview(&self) -> Option<ProjectOverview> {
        let open = self.project.as_ref()?;
        let project = &open.project;
        let placed = project.devices();
        let items: HashMap<&str, DeviceItem> = placed.iter().map(|p| (p.device.id.as_str(), self.device_item(p))).collect();
        let mut uses: HashMap<u16, usize> = HashMap::new();
        for p in &placed {
            for ga in p.device.links.values().flatten() {
                *uses.entry(*ga).or_default() += 1;
            }
        }
        fn spaces(list: &[Space], items: &HashMap<&str, DeviceItem>) -> Vec<SpaceView> {
            list.iter()
                .map(|s| SpaceView {
                    name: s.name.clone(),
                    kind: s.kind.clone(),
                    spaces: spaces(&s.spaces, items),
                    devices: s.devices.iter().filter_map(|id| items.get(id.as_str()).cloned()).collect(),
                })
                .collect()
        }
        fn ranges(list: &[GroupRange], uses: &HashMap<u16, usize>) -> Vec<RangeView> {
            list.iter()
                .map(|r| RangeView {
                    name: r.name.clone(),
                    start: r.start,
                    end: r.end,
                    ranges: ranges(&r.ranges, uses),
                    addresses: r
                        .addresses
                        .iter()
                        .map(|g| GroupItem {
                            address: g.address,
                            text: group_address_text(g.address),
                            name: g.name.clone(),
                            datapoint: g.datapoint_type.as_deref().map(datapoint_text),
                            description: g.description.clone(),
                            uses: uses.get(&g.address).copied().unwrap_or(0),
                        })
                        .collect(),
                })
                .collect()
        }
        Some(ProjectOverview {
            name: project.name.clone(),
            path: open.path.as_ref().map(|p| p.display().to_string()),
            dirty: open.dirty,
            areas: project
                .areas
                .iter()
                .map(|a| AreaView {
                    address: a.address,
                    name: a.name.clone(),
                    lines: a
                        .lines
                        .iter()
                        .map(|l| LineView {
                            address: l.address,
                            name: l.name.clone(),
                            devices: l.devices.iter().filter_map(|d| items.get(d.id.as_str()).cloned()).collect(),
                        })
                        .collect(),
                })
                .collect(),
            unassigned: project.unassigned.iter().filter_map(|d| items.get(d.id.as_str()).cloned()).collect(),
            spaces: spaces(&project.spaces, &items),
            group_ranges: ranges(&project.group_ranges, &uses),
            device_count: placed.len(),
            group_address_count: project.group_addresses().len(),
            notes: open.notes.clone(),
        })
    }

    /// Parameterseiten und Objekte eines Geraets aus dem Projekt.
    /// Verknuepfungen je Objektnummer im zuletzt eingelesenen Stand des Geraets, in der
    /// Reihenfolge der Zuordnungstabelle (die erste ist die sendende). `None`, wenn das Geraet nicht
    /// eingelesen ist oder sich das Abbild nicht lesen laesst.
    pub(super) fn device_links(&mut self, device: &Device, app: &twistedgreen_kern::model::AppProgram) -> Option<BTreeMap<u32, Vec<String>>> {
        if !device.read_from_device {
            return None;
        }
        let path = self.dump_path(device.source.as_ref()?).ok()?;
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        if json["app"].as_str() != Some(app.id.as_str()) {
            return None;
        }
        let mem = memory_of(&json).ok()?;
        let report = check_image(app, self.master.as_ref()?, &mem).ok()?;
        let groups = &report.address_table.as_ref()?.group_addresses;
        let mut out: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for (a, o) in &report.association_table.as_ref()?.entries {
            let ga = groups.get((*a as usize).checked_sub(1)?)?;
            let list = out.entry(*o as u32).or_default();
            let text = group_address_text(*ga);
            if !list.contains(&text) {
                list.push(text);
            }
        }
        Some(out)
    }

    pub fn project_device(&mut self, id: &str) -> Result<DeviceView, String> {
        let (device, address) = {
            let open = self.open()?;
            let placed = open.project.device(id).ok_or_else(|| format!("Das Geraet {id} gibt es im Projekt nicht."))?;
            (placed.device.clone(), placed.address())
        };
        let app_id = device
            .application
            .as_ref()
            .ok_or("Dieses Geraet hat kein Applikationsprogramm und deshalb keine Parameter (z. B. ein Netzteil).")?;
        let app = self.app(app_id).map_err(|e| {
            format!("{e}. Fuege den Katalog des Herstellers bei den Datenquellen hinzu, dann lassen sich die Parameter zeigen.")
        })?;
        let info = self.app_info(&app);
        let with_project = |mut v: DeviceView| {
            v.device_id = Some(device.id.clone());
            v.name = Some(device.name.clone());
            v.description = Some(device.description.clone());
            v.read_from_device = device.read_from_device;
            v.modified = device.modified;
            v
        };
        if !app.module_defs.is_empty() {
            return Ok(with_project(self.unsupported(info, address)));
        }
        let (values, notes) = Values::from_project(&app, &device.parameters)?;
        let ev = evaluate(&app, &values)?;
        let active = ev.object_refs(&app);
        let mut links: HashMap<u32, Vec<String>> = HashMap::new();
        let mut shown = 0;
        for (number, r) in &active {
            if let Some(gas) = device.links.get(&app.com_refs[*r as usize].id) {
                links.insert(*number, gas.iter().map(|g| group_address_text(*g)).collect());
                shown += 1;
            }
        }
        let dormant_links = device.links.values().filter(|l| !l.is_empty()).count().saturating_sub(shown);
        let mut distinct: Vec<u16> = device.links.values().flatten().copied().collect();
        distinct.sort();
        distinct.dedup();
        // Vorschlaege: Adressen, deren Beschreibung eine Adresse des Objekts nennt.
        let described: Vec<(String, String, Option<String>, String)> = self
            .open()?
            .project
            .group_addresses()
            .into_iter()
            .filter(|g| !g.description.is_empty())
            .map(|g| (group_address_text(g.address), g.name.clone(), g.datapoint_type.as_deref().map(datapoint_text), g.description.clone()))
            .collect();
        let in_device = self.device_links(&device, &app);
        let removed_links: Vec<RemovedLink> = in_device
            .iter()
            .flatten()
            .filter(|(n, _)| !active.contains_key(n))
            .map(|(n, list)| RemovedLink {
                number: *n,
                name: app.com_objects.iter().find(|o| o.number == *n).map(|o| o.text.clone()).unwrap_or_default(),
                group_addresses: list.clone(),
            })
            .collect();
        let objects = build_objects(&app, &values, &ev, &self.language)
            .into_iter()
            .map(|o| {
                let group_addresses = links.remove(&o.number).unwrap_or_default();
                let suggestions = described
                    .iter()
                    .filter(|(text, ..)| !group_addresses.contains(text))
                    .filter_map(|(text, name, datapoint, description)| {
                        let because: Vec<String> = group_addresses.iter().filter(|a| names_address(description, a)).cloned().collect();
                        (!because.is_empty()).then(|| LinkSuggestion { address: text.clone(), name: name.clone(), datapoint: datapoint.clone(), because })
                    })
                    .collect();
                let device_addresses = in_device.as_ref().map(|m| m.get(&o.number).cloned().unwrap_or_default());
                ObjectRow { group_addresses, object: o, suggestions, device_addresses }
            })
            .collect();
        Ok(with_project(DeviceView {
            device_id: None,
            name: None,
            description: None,
            read_from_device: false,
            modified: false,
            application: info,
            address,
            parameters: build_view(&app, &values, &self.language)?,
            objects,
            group_address_count: distinct.len(),
            dormant_links,
            removed_links,
            notes,
            unsupported: None,
        }))
    }

    /// Prueft das Projekt auf Widersprueche: Adressen, deren Typ nicht zu den verknuepften
    /// Objekten passt, Objekte unterschiedlicher Laenge an einer Adresse, Verknuepfungen an
    /// inaktiven Objekten, Geraete ohne Katalog.
    pub fn project_check(&mut self) -> Result<Vec<Finding>, String> {
        let (groups, devices, mut findings): (Vec<u16>, Vec<_>, Vec<Finding>) = {
            let open = self.open()?;
            let groups = open.project.group_addresses().iter().map(|g| g.address).collect();
            let devices = open.project.devices().iter().map(|p| (p.device.id.clone(), p.address(), p.device.name.clone(), p.device.application.clone())).collect();
            let findings = open
                .project
                .check()
                .into_iter()
                .map(|text| Finding { severity: "fehler", kind: "Aufbau des Projekts", text, group: None, device_id: None })
                .collect();
            (groups, devices, findings)
        };
        for (id, address, name, application) in devices {
            let label = address.unwrap_or_else(|| id.clone());
            match application {
                None => {}
                Some(app) if !self.library.as_ref().is_some_and(|l| l.has_app(&app)) => findings.push(Finding {
                    severity: "hinweis",
                    kind: "Katalog fehlt",
                    text: format!("{label} {name}: Die Applikation {app} liegt in keinem Katalog vor. Das Geraet laesst sich nicht auswerten."),
                    group: None,
                    device_id: Some(id),
                }),
                Some(_) => {}
            }
        }
        for address in groups {
            let g = self.project_group(address)?;
            let label = if g.name.is_empty() { g.text.clone() } else { format!("{} \"{}\"", g.text, g.name) };
            if g.hidden_links > 0 {
                findings.push(Finding {
                    severity: "hinweis",
                    kind: "Verknuepfung an inaktivem Objekt",
                    text: format!("{label}: {} Verknuepfungen haengen an Objekten, die bei den aktuellen Parametern nicht aktiv sind.", g.hidden_links),
                    group: Some(address),
                    device_id: None,
                });
            }
            let mut sizes: Vec<Option<u32>> = g.uses.iter().map(|u| u.object.size_bits).collect();
            sizes.sort();
            sizes.dedup();
            if sizes.len() > 1 {
                findings.push(Finding {
                    severity: "fehler",
                    kind: "Unterschiedliche Laengen",
                    text: format!("{label}: Die verknuepften Objekte haben unterschiedliche Laengen. Sie koennen sich nicht verstehen."),
                    group: Some(address),
                    device_id: None,
                });
            }
            // Passt der Datenpunkttyp der Adresse zu den Objekten? Verglichen wird der Haupttyp
            // (die Zahl vor dem Punkt); er legt Laenge und Grundbedeutung fest.
            if let Some(main) = g.datapoint.as_deref().and_then(|d| d.split('.').next()) {
                for u in &g.uses {
                    let mains: Vec<&str> = u.object.datapoint_types.iter().filter_map(|d| d.split('.').next()).collect();
                    if !mains.is_empty() && !mains.contains(&main) {
                        findings.push(Finding {
                            severity: "fehler",
                            kind: "Datenpunkttyp passt nicht",
                            text: format!(
                                "{label} hat den Typ {}, das verknuepfte Objekt {} \"{}\" ({}) von {} {} hat {}. Vermutlich stimmt der Name der Adresse nicht mehr.",
                                g.datapoint.as_deref().unwrap_or(""),
                                u.object.number,
                                u.object.name,
                                u.object.function,
                                u.device_address.as_deref().unwrap_or(""),
                                u.device_name,
                                u.object.datapoint_types.join(", ")
                            ),
                            group: Some(address),
                            device_id: Some(u.device_id.clone()),
                        });
                        break;
                    }
                }
            }
        }
        Ok(findings)
    }

    /// Eine Gruppenadresse mit allen Objekten des Projekts, die sie benutzen.
    pub fn project_group(&mut self, address: u16) -> Result<GroupAddressEntry, String> {
        let (group, users) = {
            let open = self.open()?;
            let group = open.project.group_address(address).cloned();
            let users: Vec<(Device, Option<String>)> = open
                .project
                .devices()
                .into_iter()
                .filter(|p| p.device.links.values().flatten().any(|g| *g == address))
                .map(|p| (p.device.clone(), p.address()))
                .collect();
            (group, users)
        };
        let mut entry = GroupAddressEntry {
            address,
            text: group_address_text(address),
            name: group.as_ref().map(|g| g.name.clone()).unwrap_or_default(),
            datapoint: group.as_ref().and_then(|g| g.datapoint_type.as_deref()).map(datapoint_text),
            description: group.map(|g| g.description).unwrap_or_default(),
            uses: Vec::new(),
            hidden_links: 0,
        };
        for (device, device_address) in users {
            let linked: Vec<(&String, bool)> =
                device.links.iter().filter(|(_, gas)| gas.contains(&address)).map(|(k, gas)| (k, gas[0] == address)).collect();
            let app = device.application.as_ref().and_then(|a| self.app(a).ok()).filter(|a| a.module_defs.is_empty());
            let evaluated = app.as_ref().and_then(|app| {
                let (values, _) = Values::from_project(app, &device.parameters).ok()?;
                let ev = evaluate(app, &values).ok()?;
                let objects = build_objects(app, &values, &ev, &self.language);
                Some((ev.object_refs(app), objects))
            });
            let Some((active, objects)) = evaluated else {
                entry.hidden_links += linked.len();
                continue;
            };
            let app = app.unwrap();
            for (key, sending) in linked {
                let number = active.iter().find(|(_, r)| app.com_refs[**r as usize].id == *key).map(|(n, _)| *n);
                match number.and_then(|n| objects.iter().find(|o| o.number == n)) {
                    Some(object) => entry.uses.push(GroupAddressUse {
                        device_id: device.id.clone(),
                        device_address: device_address.clone(),
                        device_name: device.name.clone(),
                        object: object.clone(),
                        sending,
                    }),
                    None => entry.hidden_links += 1,
                }
            }
        }
        entry.uses.sort_by(|a, b| {
            let key = |u: &GroupAddressUse| (!u.sending, u.device_address.as_deref().map(crate::address_key).unwrap_or_default(), u.object.number);
            key(a).cmp(&key(b))
        });
        Ok(entry)
    }
}

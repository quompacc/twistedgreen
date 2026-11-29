//! Parameter und Verknuepfungen aendern.
//!
//! Eine Aenderung ist mehr als das Setzen eines Werts: Sie kann Zweige der Oberflaeche ein- oder
//! ausschalten, und in neu geltenden Zweigen koennen Zuweisungen (`Assign`) weitere Werte
//! setzen. Die Regeln folgen dem Verhalten der ETS:
//!
//! 1. Jede Parameter-Ansicht hat ihren eigenen Wert. Wird eine andere Ansicht desselben
//!    Parameters sichtbar, gilt deren Wert bzw. Vorgabe, nicht der der bisherigen.
//! 2. Wird eine Ansicht unsichtbar, behaelt sie ihren Wert; er gilt wieder, wenn sie erneut
//!    sichtbar wird.
//! 3. Eine Zuweisung wird ausgefuehrt, wenn ihr Zweig durch die Aenderung zu gelten beginnt oder
//!    sich der Wert ihrer Quelle aendert.

use std::collections::{BTreeMap, HashMap};

use crate::eval::{Evaluation, Value, Values, evaluate, parse_value};
use crate::model::{Access, AppProgram, Idx, Location, TypeKind};

/// Warum sich eine Ansicht nicht aendern laesst; `None`, wenn sie aenderbar ist.
pub fn lock_reason(app: &AppProgram, ref_idx: Idx) -> Option<String> {
    let r = &app.refs[ref_idx as usize];
    let p = &app.params[r.param as usize];
    match r.access.unwrap_or(p.access) {
        Access::ReadWrite => {}
        _ => return Some("Dieser Wert ist vom Hersteller als nicht änderbar festgelegt.".to_string()),
    }
    match &app.types[p.type_idx as usize].kind {
        TypeKind::Number { .. } | TypeKind::Restriction { .. } | TypeKind::Float { .. } | TypeKind::Time { .. } | TypeKind::Text { .. } => {}
        TypeKind::None => return Some("Dieser Eintrag ist ein Hinweis ohne Wert.".to_string()),
        TypeKind::Picture { .. } => return Some("Dieser Eintrag ist ein Bild ohne Wert.".to_string()),
        _ => return Some("Diese Art von Wert (Farbe, IP-Adresse, Datum, Rohdaten) lässt sich hier noch nicht ändern.".to_string()),
    }
    // Rechenregeln (JavaScript) kann der Kern noch nicht ausfuehren: Ein beteiligter Wert
    // wuerde andere Werte nicht mitziehen.
    let in_calculation = app
        .calculations
        .iter()
        .any(|c| c.l_params.iter().chain(c.r_params.iter()).any(|(i, _)| *i == ref_idx));
    if in_calculation {
        return Some(
            "Dieser Wert hängt über eine Rechenregel des Herstellers mit anderen zusammen. Solche Regeln kann das Werkzeug noch nicht ausführen."
                .to_string(),
        );
    }
    None
}

/// Prueft einen Wert in Katalogschreibweise gegen den Typ der Ansicht.
pub fn validate(app: &AppProgram, ref_idx: Idx, text: &str) -> Result<Value, String> {
    let p = &app.params[app.refs[ref_idx as usize].param as usize];
    let kind = &app.types[p.type_idx as usize].kind;
    let value = parse_value(kind, text).map_err(|_| match kind {
        TypeKind::Text { .. } => format!("{text:?} ist kein gültiger Text."),
        _ => format!("{text:?} ist keine gültige Zahl."),
    })?;
    match (kind, &value) {
        (TypeKind::Restriction { enums, .. }, Value::Int(i)) => {
            if !enums.iter().any(|e| e.value == *i) {
                return Err(format!("{i} ist keine der vorgesehenen Auswahlmöglichkeiten."));
            }
        }
        (TypeKind::Number { min, max, .. }, Value::Int(i)) | (TypeKind::Time { min, max, .. }, Value::Int(i)) => {
            if i < min || i > max {
                return Err(format!("Der Wert muss zwischen {min} und {max} liegen."));
            }
        }
        (TypeKind::Float { min, max, .. }, Value::Float(f)) => {
            if f < min || f > max {
                return Err(format!("Der Wert muss zwischen {min} und {max} liegen."));
            }
        }
        (TypeKind::Text { size_in_bit, .. }, Value::Text(t)) => {
            let max = (*size_in_bit / 8) as usize;
            if t.chars().any(|c| c as u32 > 255) {
                return Err("Der Text enthält Zeichen, die das Gerät nicht speichern kann (nur Latin-1).".to_string());
            }
            if t.chars().count() > max {
                return Err(format!("Der Text darf höchstens {max} Zeichen lang sein."));
            }
        }
        _ => {}
    }
    Ok(value)
}

/// Setzt den Wert einer Ansicht und fuehrt die Folgen aus. Liefert alle Ansichten, deren Wert
/// sich geaendert hat (die gesetzte zuerst), und die Auswertung des neuen Stands.
pub fn set_parameter(app: &AppProgram, values: &mut Values, ref_idx: Idx, value: Value) -> Result<(Vec<Idx>, Evaluation), String> {
    let before = evaluate(app, values)?;
    // Je geltender Zuweisung der Wert ihrer Quelle VOR der Aenderung: Daran zeigt sich spaeter,
    // ob die Quelle sich geaendert hat. Zuweisungen, die hier fehlen, gelten nachher als neu.
    let mut seen: HashMap<usize, Option<Value>> =
        before.assigns.iter().map(|a| (a.id, a.source.map(|s| values.get(s).clone()))).collect();

    let mut changed = vec![ref_idx];
    values.set(ref_idx, value.clone());
    // Stehen gerade mehrere Ansichten desselben Parameters auf dem Schirm, zeigen sie dieselbe
    // Speicherstelle und bekommen denselben Wert.
    let param = app.refs[ref_idx as usize].param;
    let has_memory = !matches!(app.params[param as usize].location, Location::None) || app.params[param as usize].union.is_some();
    if has_memory {
        for (i, r) in app.refs.iter().enumerate() {
            if r.param == param && i as Idx != ref_idx && before.visible[i] && *values.get(i as Idx) != value {
                values.set(i as Idx, value.clone());
                changed.push(i as Idx);
            }
        }
    }

    let mut ev = evaluate(app, values)?;
    for _ in 0..40 {
        let mut any = false;
        for a in ev.assigns.clone() {
            let now = a.source.map(|s| values.get(s).clone());
            let run = match seen.get(&a.id) {
                // Der Zweig gilt neu.
                None => true,
                // Der Zweig galt schon: nur wenn sich die Quelle geaendert hat.
                Some(prev) => a.source.is_some() && *prev != now,
            };
            seen.insert(a.id, now.clone());
            if !run {
                continue;
            }
            let target_param = &app.params[app.refs[a.target as usize].param as usize];
            let want = match (now, &a.value) {
                (Some(v), _) => v,
                (None, Some(text)) => match parse_value(&app.types[target_param.type_idx as usize].kind, text) {
                    Ok(v) => v,
                    Err(_) => continue,
                },
                (None, None) => continue,
            };
            if *values.get(a.target) != want {
                values.set(a.target, want);
                if !changed.contains(&a.target) {
                    changed.push(a.target);
                }
                any = true;
            }
        }
        // Zuweisungen, deren Zweig nicht mehr gilt, vergessen: Gilt er spaeter wieder, laufen sie neu.
        let active: std::collections::HashSet<usize> = ev.assigns.iter().map(|a| a.id).collect();
        seen.retain(|id, _| active.contains(id));
        if !any {
            return Ok((changed, ev));
        }
        ev = evaluate(app, values)?;
    }
    Err("Die Zuweisungen der Applikation kommen nicht zur Ruhe (sie ändern sich gegenseitig immer wieder).".to_string())
}

// ---------------------------------------------------------------------------------------------
// Verknuepfungen
//
// Im Projekt haengen Verknuepfungen an der Objekt-Ansicht (ihre Id ist der Schluessel), die
// Oberflaeche spricht ein Objekt ueber seine Nummer an. Die erste Adresse eines Objekts ist die
// sendende.

fn link_key(app: &AppProgram, ev: &Evaluation, object: u32) -> Result<String, String> {
    ev.object_refs(app)
        .get(&object)
        .map(|r| app.com_refs[*r as usize].id.clone())
        .ok_or_else(|| format!("Das Objekt {object} ist bei den aktuellen Einstellungen nicht aktiv."))
}

/// Verknuepft ein aktives Objekt mit einer Gruppenadresse. Die erste Verknuepfung eines Objekts
/// ist die sendende; mit `sending` tritt die neue an diese Stelle.
pub fn link(
    app: &AppProgram,
    ev: &Evaluation,
    links: &mut BTreeMap<String, Vec<u16>>,
    object: u32,
    address: u16,
    sending: bool,
) -> Result<(), String> {
    if address == 0 {
        return Err("0/0/0 ist keine gültige Gruppenadresse.".into());
    }
    let key = link_key(app, ev, object)?;
    let mut changed = links.clone();
    let list = changed.entry(key).or_default();
    if list.contains(&address) {
        return Err(format!("Das Objekt {object} ist schon mit {} verknüpft.", crate::tables::group_address_text(address)));
    }
    if sending {
        list.insert(0, address);
    } else {
        list.push(address);
    }
    let (by_object, _) = crate::project::object_links(app, ev, &changed);
    crate::build::check_limits(app, &by_object)?;
    *links = changed;
    Ok(())
}

/// Loest die Verknuepfung eines Objekts mit einer Gruppenadresse. War es die sendende, sendet das
/// Objekt danach auf die naechste, soweit es eine gibt.
pub fn unlink(app: &AppProgram, ev: &Evaluation, links: &mut BTreeMap<String, Vec<u16>>, object: u32, address: u16) -> Result<(), String> {
    let key = link_key(app, ev, object)?;
    let missing = || format!("Das Objekt {object} ist nicht mit {} verknüpft.", crate::tables::group_address_text(address));
    let list = links.get_mut(&key).ok_or_else(missing)?;
    let at = list.iter().position(|g| *g == address).ok_or_else(missing)?;
    list.remove(at);
    if list.is_empty() {
        links.remove(&key);
    }
    Ok(())
}

/// Macht eine schon verknuepfte Gruppenadresse zur sendenden des Objekts.
pub fn make_sending(app: &AppProgram, ev: &Evaluation, links: &mut BTreeMap<String, Vec<u16>>, object: u32, address: u16) -> Result<(), String> {
    let key = link_key(app, ev, object)?;
    let missing = || format!("Das Objekt {object} ist nicht mit {} verknüpft.", crate::tables::group_address_text(address));
    let list = links.get_mut(&key).ok_or_else(missing)?;
    let at = list.iter().position(|g| *g == address).ok_or_else(missing)?;
    let ga = list.remove(at);
    list.insert(0, ga);
    Ok(())
}

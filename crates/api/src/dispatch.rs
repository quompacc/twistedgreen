//! Befehlsschnittstelle der Sitzung: Befehl als Name plus JSON-Argumente.
//!
//! Der Entwicklungsdienst (`twistedgreen dienst`) reicht Befehle so herein. Die Anwendung ruft die
//! `Session` direkt auf, benutzt aber dieselben Befehlsnamen fuer ihr Protokoll und
//! `changes_settings`, um nach Aenderungen der Quellen die Einstellungen zu speichern.

use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::{Session, Sources};

fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key).and_then(Value::as_str).ok_or_else(|| format!("Angabe {key:?} fehlt."))
}

fn opt_text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

fn number(args: &Value, key: &str) -> Result<u64, String> {
    args.get(key).and_then(Value::as_u64).ok_or_else(|| format!("Angabe {key:?} fehlt oder ist keine Zahl."))
}

fn group(args: &Value, key: &str) -> Result<u16, String> {
    u16::try_from(number(args, key)?).map_err(|_| format!("{key:?} ist keine Gruppenadresse."))
}

fn flag(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Nummer eines Kommunikationsobjekts.
fn object(args: &Value) -> Result<u32, String> {
    u32::try_from(number(args, "object")?).map_err(|_| "\"object\" ist keine Objektnummer.".to_string())
}

fn json<T: Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

/// Befehle, nach denen sich die gemerkten Einstellungen (Quellen, zuletzt geoeffnetes Projekt)
/// geaendert haben koennen.
pub fn changes_settings(command: &str) -> bool {
    matches!(command, "set_sources" | "project_open" | "project_save" | "project_close")
}

pub fn call(s: &mut Session, command: &str, args: &Value) -> Result<Value, String> {
    match command {
        "status" => json(s.status()),
        // Programmieren fuer diese Sitzung freischalten oder sperren. Wird nie gespeichert: Nach einem
        // Neustart ist es wieder gesperrt (ausser mit --programmieren).
        "set_programming" => {
            s.programming = flag(args, "on");
            json(s.status())
        }
        "set_sources" => {
            let sources: Sources = serde_json::from_value(args.get("sources").cloned().unwrap_or(Value::Null))
                .map_err(|e| format!("Quellen nicht lesbar: {e}"))?;
            s.set_sources(sources);
            json(s.status())
        }
        "devices" => json(s.devices()?),
        "product" => json(s.product(text(args, "applicationId")?)?),
        "catalog" => json(&*s.catalog()?),

        "project_overview" => json(s.project_overview()),
        "project_new" => {
            s.project_new(text(args, "name")?);
            Ok(Value::Null)
        }
        "project_import_ets" => json(s.project_import_ets(Path::new(text(args, "path")?))?),
        "project_apply_images" => json(s.project_apply_images()?),
        "project_open" => json(s.project_open(Path::new(text(args, "path")?))?),
        "project_save" => json(s.project_save(opt_text(args, "path").map(Path::new))?.display().to_string()),
        "project_close" => {
            s.project_close();
            Ok(Value::Null)
        }
        "project_device" => json(s.project_device(text(args, "id")?)?),
        "project_group" => json(s.project_group(group(args, "address")?)?),
        "project_compare" => json(s.project_compare(text(args, "id")?)?),
        "project_check" => json(s.project_check()?),
        "project_rename" => json(s.project_rename(text(args, "name")?)?),
        "project_update_device" => {
            json(s.project_update_device(text(args, "id")?, opt_text(args, "name"), opt_text(args, "description"))?)
        }
        "project_update_group" => json(s.project_update_group(
            group(args, "address")?,
            opt_text(args, "name"),
            opt_text(args, "datapoint"),
            opt_text(args, "description"),
        )?),
        "project_rename_range" => json(s.project_rename_range(group(args, "start")?, group(args, "end")?, text(args, "name")?)?),
        "project_rename_topology" => {
            let line = args.get("line").and_then(Value::as_u64).map(|l| l as u32);
            json(s.project_rename_topology(number(args, "area")? as u32, line, text(args, "name")?)?)
        }
        "project_import_group_names" => json(s.project_import_group_names(Path::new(text(args, "path")?))?),
        "project_import_device_names" => json(s.project_import_device_names(Path::new(text(args, "path")?))?),
        "project_link" => json(s.project_link(
            text(args, "id")?,
            object(args)?,
            group(args, "address")?,
            opt_text(args, "name"),
            args.get("sending").and_then(Value::as_bool).unwrap_or(false),
        )?),
        "project_link_many" => {
            let list = args.get("links").and_then(Value::as_array).ok_or("Angabe \"links\" fehlt.")?;
            let mut links = Vec::new();
            for l in list {
                links.push((object(l)?, group(l, "address")?));
            }
            json(s.project_link_many(text(args, "id")?, &links)?)
        }
        "project_apply_target_images" => json(s.project_apply_target_images(
            Path::new(text(args, "path")?),
            opt_text(args, "switches").map(Path::new),
            opt_text(args, "values").map(Path::new),
        )?),
        "project_unlink" => json(s.project_unlink(text(args, "id")?, object(args)?, group(args, "address")?)?),
        "project_set_sending" => json(s.project_set_sending(text(args, "id")?, object(args)?, group(args, "address")?)?),
        "project_set_reset_leftovers" => json(s.project_set_reset_leftovers(text(args, "id")?, flag(args, "on"))?),
        "project_remove_dormant_links" => json(s.project_remove_dormant_links(text(args, "id")?)?),
        "project_delete_group" => json(s.project_delete_group(group(args, "address")?)?),
        "project_bus_read" => {
            let (read, view) = s.project_bus_read(text(args, "id")?)?;
            json(serde_json::json!({ "read": read, "view": view }))
        }
        "project_program_plan" => json(s.project_program_plan(text(args, "id")?, flag(args, "full"))?),
        "project_program" => {
            let (result, view) = s.project_program(text(args, "id")?, text(args, "confirm")?, flag(args, "full"))?;
            json(serde_json::json!({ "result": result, "view": view }))
        }
        "project_set_parameter" => json(s.project_set_parameter(text(args, "id")?, text(args, "refId")?, text(args, "value")?)?),
        other => Err(format!("Den Befehl {other:?} gibt es nicht.")),
    }
}

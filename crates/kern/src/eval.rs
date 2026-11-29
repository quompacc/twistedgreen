//! Auswertung der Parameter-Oberflaeche.
//!
//! Aus den Werten der Parameter-Ansichten ergibt sich, welche Zweige von `Dynamic` gelten und
//! damit, welche Parameter sichtbar und welche Kommunikationsobjekte aktiv sind. Die Auswertung
//! ist eine reine Funktion der Werte: Sie aendert nichts. Was beim Bearbeiten geschieht
//! (Vorgabewerte neu sichtbarer Ansichten, `Assign`), gehoert in eine eigene Schicht.

use crate::codec::{memory_bits, read_bits, type_bits};
use crate::image::DeviceMemory;
use crate::model::{AppProgram, DynItem, Idx, Op, SegmentKind, TestTok, TypeKind, When};

/// Wert einer Parameter-Ansicht.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
    Text(String),
    /// Bytefolge ohne Zahlenbedeutung (Farbe, IP-Adresse, Rohdaten ...).
    Bytes(Vec<u8>),
    /// Der Typ traegt keinen Wert.
    None,
}

impl Value {
    fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(i) => Some(*i as f64),
            Value::Float(f) => Some(*f),
            Value::Text(t) => t.trim().parse().ok(),
            Value::Bytes(_) | Value::None => None,
        }
    }

    /// Darstellung fuer Vergleiche mit Text-Bedingungen.
    fn as_text(&self) -> Option<String> {
        match self {
            Value::Int(i) => Some(i.to_string()),
            Value::Float(f) => Some(f.to_string()),
            Value::Text(t) => Some(t.clone()),
            Value::Bytes(_) | Value::None => None,
        }
    }
}

/// Deutet einen Wert in Katalogschreibweise (Vorgabewert, Projektwert) nach seinem Typ.
pub fn parse_value(kind: &TypeKind, text: &str) -> Result<Value, String> {
    let bad = || format!("Wert {text:?} passt nicht zum Typ");
    Ok(match kind {
        TypeKind::Number { .. } | TypeKind::Restriction { .. } | TypeKind::Time { .. } => {
            // Manche Kataloge schreiben ganze Zahlen als "5.0".
            match text.trim().parse::<i64>() {
                Ok(i) => Value::Int(i),
                Err(_) => {
                    let f: f64 = text.trim().parse().map_err(|_| bad())?;
                    if f.fract() != 0.0 {
                        return Err(bad());
                    }
                    Value::Int(f as i64)
                }
            }
        }
        TypeKind::Float { .. } => Value::Float(text.trim().parse().map_err(|_| bad())?),
        TypeKind::Text { .. } => Value::Text(text.to_string()),
        TypeKind::None => Value::None,
        TypeKind::Picture { .. } => Value::None,
        // Schreibweisen dieser Typen werden erst beim Erzeugen des Speicherabbilds gebraucht.
        TypeKind::IpAddress { .. } | TypeKind::Color { .. } | TypeKind::Date { .. } | TypeKind::RawData { .. } => {
            Value::Text(text.to_string())
        }
    })
}

fn knx_float16(raw: u64) -> f64 {
    let mut mantissa = (raw & 0x7FF) as i64;
    if raw & 0x8000 != 0 {
        mantissa -= 0x800;
    }
    // Erst ganzzahlig rechnen, dann einmal teilen: So ergibt sich genau die Zahl, die auch beim
    // Lesen der Dezimalschreibweise aus dem Katalog entsteht (21.5 statt 21.500000000000004).
    (mantissa * (1i64 << ((raw >> 11) & 0xF))) as f64 / 100.0
}

/// Liest den Wert eines Parameters aus dem Speicher eines Geraets.
/// `None`, wenn der Parameter nicht im vorhandenen Speicher liegt.
pub fn decode_parameter(app: &AppProgram, param: Idx, mem: &DeviceMemory) -> Result<Option<Value>, String> {
    let p = &app.params[param as usize];
    let Some((seg, start, width)) = memory_bits(app, p)? else { return Ok(None) };
    let SegmentKind::Absolute { address, .. } = app.segments[seg as usize].kind else { return Ok(None) };
    let Some(buf) = mem.segments.get(&address) else { return Ok(None) };
    let kind = &app.types[p.type_idx as usize].kind;
    let bytes = |start: u64, width: u32| -> Option<&[u8]> {
        if start % 8 != 0 || width % 8 != 0 {
            return None;
        }
        buf.get((start / 8) as usize..(start / 8) as usize + (width / 8) as usize)
    };
    let out_of_range = || format!("{}: liegt ausserhalb des gelesenen Speichers", p.id);
    Ok(Some(match kind {
        TypeKind::Number { signed, .. } => {
            let raw = read_bits(buf, start, width).ok_or_else(out_of_range)?;
            let sign_bit = width < 64 && raw & (1 << (width - 1)) != 0;
            Value::Int(if *signed && sign_bit { raw as i64 - (1i64 << width) } else { raw as i64 })
        }
        TypeKind::Restriction { .. } | TypeKind::Time { .. } => {
            Value::Int(read_bits(buf, start, width).ok_or_else(out_of_range)? as i64)
        }
        TypeKind::Float { .. } => {
            let raw = read_bits(buf, start, width).ok_or_else(out_of_range)?;
            match type_bits(kind)? {
                16 => Value::Float(knx_float16(raw)),
                32 => Value::Float(f32::from_bits(raw as u32) as f64),
                _ => Value::Float(f64::from_bits(raw)),
            }
        }
        TypeKind::Text { .. } => {
            let raw = bytes(start, width).ok_or_else(out_of_range)?;
            let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
            // ISO-8859-1: jedes Byte ist das gleichnamige Unicode-Zeichen.
            Value::Text(raw[..end].iter().map(|b| *b as char).collect())
        }
        TypeKind::IpAddress { .. } | TypeKind::Color { .. } | TypeKind::Date { .. } | TypeKind::RawData { .. } => {
            Value::Bytes(bytes(start, width).ok_or_else(out_of_range)?.to_vec())
        }
        TypeKind::None | TypeKind::Picture { .. } => Value::None,
    }))
}

/// Werte aller Parameter-Ansichten einer Applikation.
#[derive(Debug, Clone)]
pub struct Values {
    values: Vec<Value>,
}

impl Values {
    /// Vorgabewerte laut Katalog: der Wert der Ansicht, sonst der des Parameters.
    pub fn defaults(app: &AppProgram) -> Result<Self, String> {
        let mut values = Vec::with_capacity(app.refs.len());
        for r in &app.refs {
            let p = &app.params[r.param as usize];
            let text = r.value.as_deref().unwrap_or(&p.value);
            let kind = &app.types[p.type_idx as usize].kind;
            values.push(parse_value(kind, text).map_err(|e| format!("{}: {e}", r.id))?);
        }
        Ok(Values { values })
    }

    /// Werte, wie sie in einem Geraet stehen: Was im Speicher liegt, kommt von dort (alle
    /// Ansichten eines Parameters teilen sich die Speicherstelle). Ansichten ohne Speicher
    /// behalten ihren Vorgabewert, sofern `project_only` nichts anderes vorgibt.
    pub fn from_device(app: &AppProgram, mem: &DeviceMemory, project_only: &[(Idx, Value)]) -> Result<Self, String> {
        let mut out = Self::defaults(app)?;
        let mut cache: Vec<Option<Option<Value>>> = vec![None; app.params.len()];
        for (i, r) in app.refs.iter().enumerate() {
            let slot = &mut cache[r.param as usize];
            if slot.is_none() {
                *slot = Some(decode_parameter(app, r.param, mem)?);
            }
            if let Some(Some(v)) = slot {
                out.values[i] = v.clone();
            }
        }
        for (idx, v) in project_only {
            out.values[*idx as usize] = v.clone();
        }
        Ok(out)
    }

    /// Werte laut Projekt: Vorgabewerte, ueberschrieben durch die im Projekt gespeicherten.
    /// Liefert dazu Hinweise auf Eintraege, die nicht zur Applikation passen.
    pub fn from_project(app: &AppProgram, stored: &std::collections::BTreeMap<String, String>) -> Result<(Self, Vec<String>), String> {
        let mut out = Self::defaults(app)?;
        let mut notes = Vec::new();
        if stored.is_empty() {
            return Ok((out, notes));
        }
        let index: std::collections::HashMap<&str, usize> = app.refs.iter().enumerate().map(|(i, r)| (r.id.as_str(), i)).collect();
        let (mut unknown, mut bad) = (0, 0);
        for (id, text) in stored {
            let Some(i) = index.get(id.as_str()) else {
                unknown += 1;
                continue;
            };
            let p = &app.params[app.refs[*i].param as usize];
            match parse_value(&app.types[p.type_idx as usize].kind, text) {
                Ok(v) => out.values[*i] = v,
                Err(_) => bad += 1,
            }
        }
        if unknown > 0 {
            notes.push(format!("{unknown} gespeicherte Parameterwerte gehoeren zu Ansichten, die es in dieser Applikation nicht gibt."));
        }
        if bad > 0 {
            notes.push(format!("{bad} gespeicherte Parameterwerte passen nicht zum Typ ihres Parameters."));
        }
        Ok((out, notes))
    }

    pub fn get(&self, r: Idx) -> &Value {
        &self.values[r as usize]
    }

    pub fn set(&mut self, r: Idx, v: Value) {
        self.values[r as usize] = v;
    }
}

fn token_matches(tok: &TestTok, v: &Value) -> bool {
    match tok {
        TestTok::Num(op, n) => match v.as_f64() {
            Some(x) => match op {
                Op::Eq => x == *n,
                Op::Ne => x != *n,
                Op::Lt => x < *n,
                Op::Le => x <= *n,
                Op::Gt => x > *n,
                Op::Ge => x >= *n,
            },
            None => false,
        },
        TestTok::Text(t) => v.as_text().is_some_and(|s| s == *t),
    }
}

/// Welche Zweige einer Fallunterscheidung gelten: jeder, dessen Bedingung zutrifft; der
/// Standardzweig nur, wenn sonst keiner zutrifft.
pub fn active_whens<'a>(whens: &'a [When], v: &Value) -> Vec<&'a When> {
    let matching: Vec<&When> = whens.iter().filter(|w| !w.default && w.test.iter().any(|t| token_matches(t, v))).collect();
    if matching.is_empty() { whens.iter().filter(|w| w.default).collect() } else { matching }
}

/// Ergebnis der Auswertung.
#[derive(Debug, Clone)]
pub struct Evaluation {
    /// Je Parameter-Ansicht: steht sie in einem geltenden Zweig?
    pub visible: Vec<bool>,
    /// Je Parameter-Ansicht: Hat eine Fallunterscheidung in einem geltenden Zweig ihren Wert
    /// abgefragt? Von diesen Werten haengt das Ergebnis der Auswertung ab.
    pub tested: Vec<bool>,
    /// Aktive Objekt-Ansichten in der Reihenfolge der Oberflaeche, ohne Wiederholungen.
    pub active_com_refs: Vec<Idx>,
    /// Zuweisungen in geltenden Zweigen.
    pub assigns: Vec<ActiveAssign>,
}

/// Eine Zuweisung in einem geltenden Zweig.
#[derive(Debug, Clone)]
pub struct ActiveAssign {
    /// Kennung der Zuweisung, gleichbleibend ueber mehrere Auswertungen derselben Applikation.
    pub id: usize,
    pub target: Idx,
    /// Quell-Ansicht, deren Wert uebernommen wird ...
    pub source: Option<Idx>,
    /// ... oder ein fester Wert.
    pub value: Option<String>,
}

impl Evaluation {
    /// Je Objektnummer die geltende Objekt-Ansicht (die erste in der Oberflaeche).
    pub fn object_refs(&self, app: &AppProgram) -> std::collections::BTreeMap<u32, Idx> {
        let mut out = std::collections::BTreeMap::new();
        for r in &self.active_com_refs {
            let number = app.com_objects[app.com_refs[*r as usize].com_object as usize].number;
            out.entry(number).or_insert(*r);
        }
        out
    }
}

pub fn evaluate(app: &AppProgram, values: &Values) -> Result<Evaluation, String> {
    let mut ev = Evaluation {
        visible: vec![false; app.refs.len()],
        tested: vec![false; app.refs.len()],
        active_com_refs: Vec::new(),
        assigns: Vec::new(),
    };
    let mut seen = vec![false; app.com_refs.len()];
    walk(app, &app.dynamic, values, &mut ev, &mut seen)?;
    Ok(ev)
}

fn walk(app: &AppProgram, items: &[DynItem], values: &Values, ev: &mut Evaluation, seen: &mut [bool]) -> Result<(), String> {
    for item in items {
        match item {
            DynItem::Param { ref_idx, .. } => ev.visible[*ref_idx as usize] = true,
            DynItem::ComObject { ref_idx } => {
                if !seen[*ref_idx as usize] {
                    seen[*ref_idx as usize] = true;
                    ev.active_com_refs.push(*ref_idx);
                }
            }
            DynItem::Choose(c) => {
                ev.tested[c.param_ref as usize] = true;
                for w in active_whens(&c.whens, values.get(c.param_ref)) {
                    walk(app, &w.items, values, ev, seen)?;
                }
            }
            DynItem::Block(b) => {
                if let Some(r) = b.param_ref {
                    ev.visible[r as usize] = true;
                }
                walk(app, &b.items, values, ev, seen)?;
            }
            DynItem::Channel(c) => walk(app, &c.items, values, ev, seen)?,
            DynItem::IndependentBlock(items) => walk(app, items, values, ev, seen)?,
            DynItem::Assign { target, source, value } => ev.assigns.push(ActiveAssign {
                // Die Lage im Modell kennzeichnet die Zuweisung eindeutig, solange die Applikation lebt.
                id: item as *const DynItem as usize,
                target: *target,
                source: *source,
                value: value.clone(),
            }),
            DynItem::Separator(_) | DynItem::Button(_) | DynItem::Rename { .. } => {}
            DynItem::Module(_) | DynItem::Repeat(_) => {
                return Err(format!("{}: Module und Wiederholungen werden noch nicht ausgewertet", app.id));
            }
        }
    }
    Ok(())
}

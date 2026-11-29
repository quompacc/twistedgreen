//! Parameteransicht: die Seiten einer Applikation mit den gerade geltenden Parametern.
//!
//! Das ist die Datenstruktur, die eine Oberflaeche darstellt. Sie entsteht aus `Dynamic`, den
//! Werten und der gewaehlten Sprache; Zweige, deren Bedingung nicht gilt, kommen nicht vor.

use serde::Serialize;

use crate::eval::{Evaluation, Value, Values, active_whens};
use crate::model::{Access, AppProgram, DynItem, Idx, ObjectSize, TypeKind};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ViewNode {
    /// `id`: Kennung im Katalog. Sie bleibt gleich, auch wenn sich der Titel aendert (Titel
    /// koennen den Wert eines Parameters enthalten).
    Channel { id: String, title: String, children: Vec<ViewNode> },
    /// Seite bzw. (bei `inline`) Gruppe innerhalb einer Seite.
    Block { id: String, title: String, inline: bool, children: Vec<ViewNode> },
    Param(ParamView),
    Separator { text: String, ui_hint: Option<String> },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamView {
    pub ref_idx: Idx,
    /// Id der Ansicht im Katalog.
    pub id: String,
    pub label: String,
    /// Art des Eingabefelds: `choice`, `checkbox`, `number`, `text`, `none` (reiner Hinweistext
    /// ohne Wert, `TypeNone`) oder `other`.
    pub control: &'static str,
    /// Wert in Anzeigeform, z. B. der Text einer Auswahl.
    pub value: String,
    /// Bei Auswahlfeldern: alle Moeglichkeiten in Anzeigereihenfolge.
    pub options: Vec<String>,
    /// Zu jeder Moeglichkeit der Wert in Katalogschreibweise, wie er zu setzen ist.
    pub option_values: Vec<String>,
    /// Bei Auswahlfeldern: Stelle des aktuellen Werts in `options`.
    pub selected: Option<usize>,
    /// Aktueller Wert und Vorgabewert in Katalogschreibweise (fuer Eingabefelder und Zuruecksetzen).
    pub raw: String,
    pub default_raw: String,
    /// Grenzen bei Zahlen; groesste Laenge bei Texten.
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub max_length: Option<u32>,
    /// Warum sich der Wert nicht aendern laesst; `None`, wenn er aenderbar ist.
    pub lock: Option<String>,
    /// Vorgabewert in Anzeigeform.
    pub default: String,
    pub suffix: Option<String>,
    pub read_only: bool,
    pub changed: bool,
    /// Der Wert liegt nur im Projekt, nicht im Geraet.
    pub project_only: bool,
}

struct Cx<'a> {
    app: &'a AppProgram,
    values: &'a Values,
    defaults: &'a Values,
    lang: &'a str,
}

impl Cx<'_> {
    fn tr(&self, id: &str, fallback: &str) -> String {
        self.app.translations.get(self.lang, id, "Text").unwrap_or(fallback).to_string()
    }

    fn display(&self, r: Idx, v: &Value) -> String {
        let p = &self.app.params[self.app.refs[r as usize].param as usize];
        match (&self.app.types[p.type_idx as usize].kind, v) {
            (TypeKind::Restriction { enums, .. }, Value::Int(i)) => match enums.iter().find(|e| e.value == *i) {
                Some(e) => self.tr(&e.id, &e.text),
                None => format!("<ungueltig: {i}>"),
            },
            (_, Value::Int(i)) => i.to_string(),
            (_, Value::Float(f)) => format!("{f}"),
            (_, Value::Text(t)) => t.clone(),
            (_, Value::Bytes(b)) => b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" "),
            (_, Value::None) => String::new(),
        }
    }

    /// Setzt den Wert einer Text-Ansicht in Platzhalter `{{0}}` bzw. `{{0:Ersatztext}}` ein.
    fn fill(&self, text: String, text_ref: Option<Idx>) -> String {
        let Some(start) = text.find("{{") else { return text };
        let Some(end) = text[start..].find("}}").map(|e| e + start) else { return text };
        let inner = &text[start + 2..end];
        let fallback = inner.split_once(':').map(|(_, d)| d.trim()).unwrap_or("");
        let value = text_ref.map(|r| self.display(r, self.values.get(r))).unwrap_or_default();
        let insert = if value.trim().is_empty() { fallback } else { value.trim() };
        format!("{}{}{}", &text[..start], insert, &text[end + 2..])
    }

    /// Beschriftung einer Ansicht: ihr eigener Text, sonst der des Parameters.
    fn label(&self, ref_idx: Idx) -> String {
        let r = &self.app.refs[ref_idx as usize];
        let p = &self.app.params[r.param as usize];
        let own = self.app.translations.get(self.lang, &r.id, "Text").map(str::to_string);
        own.or_else(|| r.text.clone()).unwrap_or_else(|| self.tr(&p.id, &p.text))
    }

    fn walk(&self, items: &[DynItem], out: &mut Vec<ViewNode>) -> Result<(), String> {
        for item in items {
            match item {
                DynItem::Param { ref_idx, .. } => {
                    let r = &self.app.refs[*ref_idx as usize];
                    let p = &self.app.params[r.param as usize];
                    let access = r.access.unwrap_or(p.access);
                    if access == Access::None {
                        continue;
                    }
                    // Dieselbe Ansicht steht oft in mehreren gleichzeitig geltenden Zweigen einer
                    // Seite. Sie wird dann nur einmal gezeigt.
                    // ANNAHME, noch nicht gegen die ETS geprueft.
                    if out.iter().any(|n| matches!(n, ViewNode::Param(v) if v.ref_idx == *ref_idx)) {
                        continue;
                    }
                    let label = self.label(*ref_idx);
                    let (v, d) = (self.values.get(*ref_idx), self.defaults.get(*ref_idx));
                    let (mut options, mut option_values, mut selected) = (Vec::new(), Vec::new(), None);
                    let (mut min, mut max, mut max_length) = (None, None, None);
                    match &self.app.types[p.type_idx as usize].kind {
                        TypeKind::Restriction { enums, .. } => {
                            let mut order: Vec<&crate::model::EnumValue> = enums.iter().collect();
                            // Stabile Sortierung: ohne DisplayOrder bleibt die Reihenfolge des Katalogs.
                            order.sort_by_key(|e| e.display_order.unwrap_or(0));
                            selected = order.iter().position(|e| Value::Int(e.value) == *v);
                            options = order.iter().map(|e| self.tr(&e.id, &e.text)).collect();
                            option_values = order.iter().map(|e| e.value.to_string()).collect();
                        }
                        TypeKind::Number { min: a, max: b, .. } | TypeKind::Time { min: a, max: b, .. } => {
                            (min, max) = (Some(*a as f64), Some(*b as f64));
                        }
                        TypeKind::Float { min: a, max: b, .. } => (min, max) = (Some(*a), Some(*b)),
                        TypeKind::Text { size_in_bit, .. } => max_length = Some(size_in_bit / 8),
                        _ => {}
                    }
                    let raw = |x: &Value| crate::project::value_text(x).unwrap_or_default();
                    let suffix = self
                        .app
                        .translations
                        .get(self.lang, &r.id, "SuffixText")
                        .or_else(|| self.app.translations.get(self.lang, &p.id, "SuffixText"))
                        .map(str::to_string)
                        .or_else(|| r.suffix_text.clone())
                        .or_else(|| p.suffix_text.clone())
                        .filter(|s| !s.is_empty());
                    out.push(ViewNode::Param(ParamView {
                        ref_idx: *ref_idx,
                        id: r.id.clone(),
                        label: label.trim().to_string(),
                        control: match &self.app.types[p.type_idx as usize].kind {
                            TypeKind::Restriction { .. } => "choice",
                            TypeKind::Number { ui_hint: Some(h), min: 0, max: 1, .. } if h == "CheckBox" => "checkbox",
                            TypeKind::Number { .. } | TypeKind::Float { .. } | TypeKind::Time { .. } => "number",
                            TypeKind::Text { .. } => "text",
                            TypeKind::None => "none",
                            _ => "other",
                        },
                        value: self.display(*ref_idx, v),
                        options,
                        option_values,
                        selected,
                        raw: raw(v),
                        default_raw: raw(d),
                        min,
                        max,
                        max_length,
                        lock: crate::edit::lock_reason(self.app, *ref_idx),
                        default: self.display(*ref_idx, d),
                        suffix,
                        read_only: access == Access::Read,
                        changed: v != d,
                        project_only: matches!(p.location, crate::model::Location::None) && p.union.is_none(),
                    }));
                }
                DynItem::Choose(c) => {
                    for w in active_whens(&c.whens, self.values.get(c.param_ref)) {
                        self.walk(&w.items, out)?;
                    }
                }
                DynItem::Block(b) => {
                    if b.access == Some(Access::None) {
                        continue;
                    }
                    // Titel: Text des Blocks; fehlt er, der Text der Ansicht, die den Block vertritt
                    // (so bei aelteren Applikationen); zuletzt der interne Name.
                    let own = self.app.translations.get(self.lang, &b.id, "Text").map(str::to_string).or_else(|| b.text.clone());
                    let title = own
                        .filter(|t| !t.is_empty())
                        .or_else(|| b.param_ref.map(|r| self.label(r)).filter(|t| !t.is_empty()))
                        .or_else(|| b.name.clone())
                        .unwrap_or_default();
                    let title = self.fill(title, b.text_param_ref);
                    let mut children = Vec::new();
                    self.walk(&b.items, &mut children)?;
                    out.push(ViewNode::Block { id: b.id.clone(), title, inline: b.inline, children });
                }
                DynItem::Channel(c) => {
                    let title = self.fill(self.tr(&c.id, if c.text.is_empty() { &c.name } else { &c.text }), c.text_param_ref);
                    let mut children = Vec::new();
                    self.walk(&c.items, &mut children)?;
                    out.push(ViewNode::Channel { id: c.id.clone(), title, children });
                }
                DynItem::IndependentBlock(items) => self.walk(items, out)?,
                DynItem::Separator(s) => {
                    if s.access != Some(Access::None) {
                        let text = self.fill(self.tr(&s.id, &s.text), s.text_param_ref);
                        out.push(ViewNode::Separator { text, ui_hint: s.ui_hint.clone() });
                    }
                }
                DynItem::ComObject { .. } | DynItem::Assign { .. } | DynItem::Rename { .. } | DynItem::Button(_) => {}
                DynItem::Module(_) | DynItem::Repeat(_) => {
                    return Err(format!("{}: Module und Wiederholungen werden noch nicht ausgewertet", self.app.id));
                }
            }
        }
        Ok(())
    }
}

/// Baut die Parameteransicht fuer die gegebenen Werte in der gewuenschten Sprache (z. B. `de-DE`).
pub fn build_view(app: &AppProgram, values: &Values, lang: &str) -> Result<Vec<ViewNode>, String> {
    let defaults = Values::defaults(app)?;
    let cx = Cx { app, values, defaults: &defaults, lang };
    let mut out = Vec::new();
    cx.walk(&app.dynamic, &mut out)?;
    Ok(out)
}

/// Ein aktives Kommunikationsobjekt, wie es eine Oberflaeche auflistet.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectView {
    pub number: u32,
    pub name: String,
    pub function: String,
    /// Groesse in Bit; `None` bei Objekten veraenderlicher Laenge.
    pub size_bits: Option<u32>,
    /// Datenpunkttypen in der ueblichen Schreibweise, z. B. `1.001`.
    pub datapoint_types: Vec<String>,
    pub communication: bool,
    pub read: bool,
    pub write: bool,
    pub transmit: bool,
    pub update: bool,
    pub read_on_init: bool,
    pub priority: String,
}

/// `DPST-1-1` -> `1.001`, `DPT-5` -> `5.*`.
pub fn datapoint_text(id: &str) -> String {
    let mut parts = id.split('-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some("DPST"), Some(main), Some(sub)) => format!("{main}.{:0>3}", sub),
        (Some("DPT"), Some(main), None) => format!("{main}.*"),
        _ => id.to_string(),
    }
}

/// Listet die aktiven Kommunikationsobjekte nach Nummer.
pub fn build_objects(app: &AppProgram, values: &Values, ev: &Evaluation, lang: &str) -> Vec<ObjectView> {
    let cx = Cx { app, values, defaults: values, lang };
    let mut out = Vec::new();
    for (number, r) in ev.object_refs(app) {
        let cr = &app.com_refs[r as usize];
        let co = &app.com_objects[cr.com_object as usize];
        let text = |attr: &str, own: &Option<String>, base: &str| -> String {
            app.translations
                .get(lang, &cr.id, attr)
                .map(str::to_string)
                .or_else(|| own.clone())
                .or_else(|| app.translations.get(lang, &co.id, attr).map(str::to_string))
                .unwrap_or_else(|| base.to_string())
        };
        let on = |a: Option<bool>, b: Option<bool>| a.or(b).unwrap_or(false);
        out.push(ObjectView {
            number,
            name: cx.fill(text("Text", &cr.text, &co.text), cr.text_param_ref).trim().to_string(),
            function: cx.fill(text("FunctionText", &cr.function_text, &co.function_text), cr.text_param_ref).trim().to_string(),
            size_bits: match cr.object_size.unwrap_or(co.object_size) {
                ObjectSize::Bits(b) => Some(b),
                ObjectSize::LegacyVarData => None,
            },
            datapoint_types: cr.datapoint_types.as_ref().unwrap_or(&co.datapoint_types).iter().map(|d| datapoint_text(d)).collect(),
            communication: on(cr.flags.communication, co.flags.communication),
            read: on(cr.flags.read, co.flags.read),
            write: on(cr.flags.write, co.flags.write),
            transmit: on(cr.flags.transmit, co.flags.transmit),
            update: on(cr.flags.update, co.flags.update),
            read_on_init: on(cr.flags.read_on_init, co.flags.read_on_init),
            priority: cr.priority.clone().or_else(|| co.priority.clone()).unwrap_or_else(|| "Low".to_string()),
        });
    }
    out
}

//! Strenger Zugriff auf XML-Elemente.
//!
//! `El` merkt sich, welche Attribute gelesen wurden. `done()` meldet jedes Attribut, das niemand
//! angefasst hat. Kinder werden von den Lesern per `match` verteilt; der Sonst-Zweig ruft
//! `unknown()` auf. So kann kein Bestandteil eines Katalogs unbemerkt verloren gehen.

use std::cell::Cell;
use std::str::FromStr;

use roxmltree::Node;

use crate::diag::{Cx, Kind};

pub struct El<'a, 'i> {
    pub n: Node<'a, 'i>,
    seen: Cell<u64>,
}

/// Pfad eines Knotens fuer Fundstellen, z. B. `KNX/ManufacturerData/.../Parameter[M-0083_..._P-12]`.
pub fn path(n: Node) -> String {
    let mut parts = Vec::new();
    let mut cur = Some(n);
    while let Some(x) = cur {
        if x.is_element() {
            let mut s = x.tag_name().name().to_string();
            if let Some(id) = x.attribute("Id") {
                s.push('[');
                s.push_str(id);
                s.push(']');
            }
            parts.push(s);
        }
        cur = x.parent();
    }
    parts.reverse();
    parts.join("/")
}

impl<'a, 'i> El<'a, 'i> {
    pub fn new(n: Node<'a, 'i>) -> Self {
        El { n, seen: Cell::new(0) }
    }

    pub fn name(&self) -> &'a str {
        self.n.tag_name().name()
    }

    pub fn at(&self) -> String {
        path(self.n)
    }

    /// Optionales Attribut.
    pub fn opt(&self, key: &str) -> Option<&'a str> {
        for (i, a) in self.n.attributes().enumerate() {
            if a.name() == key {
                if i < 64 {
                    self.seen.set(self.seen.get() | (1 << i));
                }
                return Some(a.value());
            }
        }
        None
    }

    pub fn opt_string(&self, key: &str) -> Option<String> {
        self.opt(key).map(str::to_string)
    }

    /// Pflichtattribut. Fehlt es, wird das gemeldet und ein leerer Text geliefert.
    pub fn req(&self, key: &str, cx: &mut Cx) -> &'a str {
        match self.opt(key) {
            Some(v) => v,
            None => {
                cx.problem(Kind::MissingAttribute, self.name(), key, || self.at());
                ""
            }
        }
    }

    pub fn req_string(&self, key: &str, cx: &mut Cx) -> String {
        self.req(key, cx).to_string()
    }

    /// Optionale Zahl. Ein vorhandener, aber nicht deutbarer Wert wird gemeldet.
    pub fn num<T: FromStr>(&self, key: &str, cx: &mut Cx) -> Option<T> {
        let v = self.opt(key)?;
        match v.trim().parse::<T>() {
            Ok(x) => Some(x),
            Err(_) => {
                cx.problem(Kind::BadValue, self.name(), key, || format!("{} = {:?}", self.at(), v));
                None
            }
        }
    }

    pub fn req_num<T: FromStr + Default>(&self, key: &str, cx: &mut Cx) -> T {
        if self.opt(key).is_none() {
            cx.problem(Kind::MissingAttribute, self.name(), key, || self.at());
            return T::default();
        }
        self.num(key, cx).unwrap_or_default()
    }

    /// Wahrheitswert nach xs:boolean (`true`/`false`/`1`/`0`).
    pub fn flag(&self, key: &str, cx: &mut Cx) -> Option<bool> {
        let v = self.opt(key)?;
        match v.trim() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => {
                cx.problem(Kind::BadValue, self.name(), key, || format!("{} = {:?}", self.at(), v));
                None
            }
        }
    }

    /// `Enabled`/`Disabled`, wie bei den Flags der Kommunikationsobjekte.
    pub fn enabled(&self, key: &str, cx: &mut Cx) -> Option<bool> {
        let v = self.opt(key)?;
        match v {
            "Enabled" => Some(true),
            "Disabled" => Some(false),
            _ => {
                cx.problem(Kind::BadValue, self.name(), key, || format!("{} = {:?}", self.at(), v));
                None
            }
        }
    }

    /// Hex-Bytes, z. B. `InlineData`.
    pub fn hex(&self, key: &str, cx: &mut Cx) -> Option<Vec<u8>> {
        let v = self.opt(key)?;
        let t = v.trim();
        let ok = t.len() % 2 == 0 && t.bytes().all(|b| b.is_ascii_hexdigit());
        if !ok {
            cx.problem(Kind::BadValue, self.name(), key, || format!("{} = {:?}", self.at(), v));
            return None;
        }
        Some((0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).unwrap()).collect())
    }

    /// Attribute, die bekannt sind, aber bewusst nicht ausgewertet werden. Jedes Vorkommen
    /// erscheint mit Begruendung im Bericht.
    pub fn ignore(&self, cx: &mut Cx, keys: &[&str], reason: &str) {
        for k in keys {
            if self.opt(k).is_some() {
                cx.skip(&format!("{}@{}", self.name(), k), reason);
            }
        }
    }

    /// Meldet alle Attribute, die niemand gelesen hat.
    pub fn done(&self, cx: &mut Cx) {
        let seen = self.seen.get();
        for (i, a) in self.n.attributes().enumerate() {
            if i >= 64 || seen & (1 << i) == 0 {
                if a.name() == "InternalDescription" {
                    cx.skip("*@InternalDescription", "Notiz des Herstellers ohne Wirkung");
                    continue;
                }
                cx.problem(Kind::UnknownAttribute, self.name(), a.name(), || {
                    format!("{} = {:?}", self.at(), a.value())
                });
            }
        }
    }

    /// Element-Kinder.
    pub fn kids(&self) -> impl Iterator<Item = El<'a, 'i>> + use<'a, 'i> {
        self.n.children().filter(|c| c.is_element()).map(El::new)
    }

    /// Fuer Blatt-Elemente: Attribute pruefen und sicherstellen, dass es keine Kinder gibt.
    pub fn leaf(&self, cx: &mut Cx) {
        self.done(cx);
        for k in self.kids() {
            k.unknown(cx);
        }
    }

    /// Dieses Element kennt der Leser an dieser Stelle nicht.
    pub fn unknown(&self, cx: &mut Cx) {
        let parent = self.n.parent().map(|p| p.tag_name().name().to_string()).unwrap_or_default();
        cx.problem(Kind::UnknownElement, &parent, self.name(), || self.at());
    }

    /// Bewusst nicht ausgewerteter Teilbaum, mit Begruendung im Bericht.
    pub fn skip(&self, cx: &mut Cx, reason: &str) {
        cx.skip(self.name(), reason);
    }

    /// Textinhalt (leer, wenn keiner da ist).
    pub fn text(&self) -> &'a str {
        self.n.text().unwrap_or("")
    }

    /// Meldet einen nicht deutbaren Wert an diesem Element.
    pub fn bad(&self, cx: &mut Cx, what: &str, value: &str) {
        cx.problem(Kind::BadValue, self.name(), what, || format!("{} = {:?}", self.at(), value));
    }
}

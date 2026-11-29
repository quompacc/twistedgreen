//! Befunde beim Lesen eines Katalogs.
//!
//! Grundsatz: Nichts wird stillschweigend uebergangen. Jedes Element und jedes Attribut, das der
//! Leser nicht ausdruecklich auswertet, landet hier als Problem. Was bewusst (noch) nicht
//! ausgewertet wird, steht mit Begruendung unter `skipped` und ist damit im Bericht sichtbar.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Element, das der Leser nicht kennt.
    UnknownElement,
    /// Attribut, das der Leser nicht kennt.
    UnknownAttribute,
    /// Pflichtattribut fehlt.
    MissingAttribute,
    /// Wert laesst sich nicht deuten (Zahl, Aufzaehlung, Base64 ...).
    BadValue,
    /// Verweis auf eine Id, die es nicht gibt.
    DanglingRef,
    /// Id kommt mehrfach vor.
    Duplicate,
    /// Datei laesst sich gar nicht lesen (ZIP, Kodierung, XML).
    Unreadable,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::UnknownElement => "unbekanntes Element",
            Kind::UnknownAttribute => "unbekanntes Attribut",
            Kind::MissingAttribute => "Pflichtattribut fehlt",
            Kind::BadValue => "Wert nicht deutbar",
            Kind::DanglingRef => "Verweis ins Leere",
            Kind::Duplicate => "Id doppelt",
            Kind::Unreadable => "nicht lesbar",
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Entry {
    pub count: u64,
    /// Erste Fundstelle (Datei und Pfad im XML).
    pub example: String,
}

/// Sammelt Befunde. Gleichartige Befunde werden gezaehlt statt einzeln gespeichert,
/// weil ein unbekanntes Attribut an einem haeufigen Element sonst Millionen Eintraege erzeugt.
#[derive(Debug, Default, Clone)]
pub struct Cx {
    /// Aktuelle Datei, fuer die Fundstellen.
    pub file: String,
    /// (Art, Element bzw. Zusammenhang, Name) -> Anzahl und erste Fundstelle
    pub problems: BTreeMap<(Kind, String, String), Entry>,
    /// (Element, Begruendung) -> Anzahl: bewusst nicht ausgewertet
    pub skipped: BTreeMap<(String, String), u64>,
    /// (Thema, Wert) -> Anzahl: Merkmalsinventar, z. B. vorkommende Optionen und Ladeschritte
    pub notes: BTreeMap<(String, String), u64>,
}

impl Cx {
    pub fn new(file: impl Into<String>) -> Self {
        Cx { file: file.into(), ..Default::default() }
    }

    pub fn problem(&mut self, kind: Kind, context: &str, name: &str, at: impl FnOnce() -> String) {
        let e = self.problems.entry((kind, context.to_string(), name.to_string())).or_default();
        if e.count == 0 {
            e.example = format!("{} :: {}", self.file, at());
        }
        e.count += 1;
    }

    pub fn skip(&mut self, element: &str, reason: &str) {
        *self.skipped.entry((element.to_string(), reason.to_string())).or_default() += 1;
    }

    pub fn note(&mut self, topic: &str, value: &str) {
        *self.notes.entry((topic.to_string(), value.to_string())).or_default() += 1;
    }

    pub fn is_clean(&self) -> bool {
        self.problems.is_empty()
    }

    pub fn problem_count(&self) -> u64 {
        self.problems.values().map(|e| e.count).sum()
    }

    pub fn merge(&mut self, other: Cx) {
        for (k, v) in other.problems {
            let e = self.problems.entry(k).or_default();
            if e.count == 0 {
                e.example = v.example;
            }
            e.count += v.count;
        }
        for (k, v) in other.skipped {
            *self.skipped.entry(k).or_default() += v;
        }
        for (k, v) in other.notes {
            *self.notes.entry(k).or_default() += v;
        }
    }
}

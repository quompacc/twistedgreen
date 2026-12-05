//! Gemerkte Einstellungen der Oberflaeche: Darstellung, Breiten und Hoehen, Spaltenbreiten.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::theme::Theme;

const KEY: &str = "twistedgreen.oberflaeche";

pub const SIDEBAR: f32 = 340.0;

pub fn default_weights() -> BTreeMap<String, f32> {
    [("topologie", 3.0), ("gebaeude", 2.0), ("gruppenadressen", 3.0), ("katalog", 2.0)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: Theme,
    /// Breite der Seitenleiste.
    pub sidebar_width: f32,
    /// Zugeklappte Bereiche der Seitenleiste.
    pub closed: BTreeMap<String, bool>,
    /// Hoehenanteile der Bereiche der Seitenleiste.
    pub weights: BTreeMap<String, f32>,
    /// Breite der Seitenliste bei den Parametern; `None`: nach dem Inhalt.
    pub pages_width: Option<f32>,
    /// Breiten der Spalten "Parameter" und "Wert"; `None`: nach dem Inhalt.
    pub param_columns: [Option<f32>; 2],
    /// Spaltenbreiten der Tabellen, je Tabelle (alle Spalten ausser der letzten).
    pub columns: BTreeMap<String, Vec<f32>>,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: Theme::System,
            sidebar_width: SIDEBAR,
            closed: [("katalog".to_string(), true), ("gebaeude".to_string(), true)].into(),
            weights: default_weights(),
            pages_width: None,
            param_columns: [None, None],
            columns: BTreeMap::new(),
        }
    }
}

impl Prefs {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        storage.and_then(|s| s.get_string(KEY)).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        if let Ok(text) = serde_json::to_string(self) {
            storage.set_string(KEY, text);
        }
    }
}

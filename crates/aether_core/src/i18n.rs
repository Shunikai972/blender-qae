//! Pure-Rust localization / translation dictionary modeled on `source/blender/blentranslation/`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Locale {
    EnUs,
    FrFr,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Translator {
    pub locale: Locale,
    pub catalog: BTreeMap<String, String>,
}

impl Translator {
    pub fn with_defaults(locale: Locale) -> Self {
        let mut catalog = BTreeMap::new();
        if matches!(locale, Locale::FrFr) {
            for (k, v) in [
                ("Object Mode", "Mode Objet"),
                ("Edit Mode", "Mode Édition"),
                ("Sculpt Mode", "Mode Sculpture"),
                ("Mesh", "Maillage"),
                ("Modifier", "Modificateur"),
                ("Material", "Matériau"),
                ("Render", "Rendu"),
                ("Scene", "Scène"),
                ("Timeline", "Chronologie"),
                ("Save", "Enregistrer"),
            ] {
                catalog.insert(k.to_string(), v.to_string());
            }
        }
        Self { locale, catalog }
    }

    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.catalog.insert(key.into(), value.into());
    }

    pub fn translate<'a>(&'a self, msgid: &'a str) -> &'a str {
        self.catalog.get(msgid).map(String::as_str).unwrap_or(msgid)
    }
}

//! Pure-Rust Asset System catalog & metadata registry modeled on `source/blender/asset_system/`.
//! Stores UUIDs, tags, semantic types, provenance paths, and deterministic search/filtering.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetEntry {
    pub id: String,
    pub name: String,
    pub datablock_type: String,
    pub catalog_path: String,
    pub description: String,
    pub tags: Vec<String>,
    pub source_file: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AssetCatalog {
    pub assets: BTreeMap<String, AssetEntry>,
}

impl AssetCatalog {
    pub fn register(&mut self, entry: AssetEntry) {
        self.assets.insert(entry.id.clone(), entry);
    }

    pub fn search(&self, query: &str, tag: Option<&str>) -> Vec<&AssetEntry> {
        let q = query.to_ascii_lowercase();
        self.assets
            .values()
            .filter(|a| {
                let q_ok = q.is_empty()
                    || a.name.to_ascii_lowercase().contains(&q)
                    || a.description.to_ascii_lowercase().contains(&q)
                    || a.catalog_path.to_ascii_lowercase().contains(&q);
                let t_ok = tag.map_or(true, |t| a.tags.iter().any(|x| x.eq_ignore_ascii_case(t)));
                q_ok && t_ok
            })
            .collect()
    }
}

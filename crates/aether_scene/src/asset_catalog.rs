//! Blender `blender_assets.cats.txt` catalog index parser and writer (`source/blender/asset_system`).
use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetCatalogEntry {
    pub uuid: String,
    pub path: String,
    pub simple_name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AssetCatalog {
    pub version: u32,
    pub entries: BTreeMap<String, AssetCatalogEntry>,
}

impl AssetCatalog {
    pub fn new() -> Self {
        Self { version: 1, entries: BTreeMap::new() }
    }

    pub fn parse(text: &str) -> Result<Self, AetherError> {
        let mut cat = Self::new();
        for line in text.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            if let Some(v) = t.strip_prefix("VERSION ") {
                cat.version = v.trim().parse().map_err(|_| AetherError::ParseError("Invalid asset catalog VERSION".into()))?;
                continue;
            }
            let parts: Vec<&str> = t.splitn(3, ':').collect();
            if parts.len() != 3 || parts[0].is_empty() || parts[1].is_empty() {
                return Err(AetherError::ParseError(format!("Invalid asset catalog line: {t}")));
            }
            cat.entries.insert(
                parts[0].to_owned(),
                AssetCatalogEntry {
                    uuid: parts[0].to_owned(),
                    path: parts[1].to_owned(),
                    simple_name: parts[2].to_owned(),
                },
            );
        }
        Ok(cat)
    }

    pub fn serialize(&self) -> String {
        let mut out = format!("# This is an Asset Catalog Definition file for AETHER.\nVERSION {}\n\n", self.version);
        for e in self.entries.values() {
            out.push_str(&format!("{}:{}:{}\n", e.uuid, e.path, e.simple_name));
        }
        out
    }

    pub fn find_by_prefix<'a>(&'a self, prefix: &str) -> Vec<&'a AssetCatalogEntry> {
        self.entries.values().filter(|e| e.path == prefix || e.path.starts_with(&format!("{prefix}/"))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_catalog_roundtrip_and_hierarchy() {
        let txt = "# header\nVERSION 1\n11111111-1111-1111-1111-111111111111:Props/Chairs:Chairs\n22222222-2222-2222-2222-222222222222:Materials/Stone:Stone\n";
        let cat = AssetCatalog::parse(txt).unwrap();
        assert_eq!(cat.version, 1);
        assert_eq!(cat.find_by_prefix("Props").len(), 1);
        let back = AssetCatalog::parse(&cat.serialize()).unwrap();
        assert_eq!(back.entries, cat.entries);
        assert!(AssetCatalog::parse("BAD_LINE").is_err());
    }
}

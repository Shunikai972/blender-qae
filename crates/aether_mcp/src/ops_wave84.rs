//! In-memory asset metadata keyed by scene object ID, with a session catalog history.
//! No external libraries, script execution or operating-system actions.
use aether_core::{AetherError, ObjectId};
use aether_scene::Scene;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const WAVE84_OPERATORS: &[&str] = &[
    "asset.mark",
    "asset.mark_single",
    "asset.clear",
    "asset.clear_single",
    "asset.tag_add",
    "asset.tag_remove",
    "asset.catalog_new",
    "asset.catalog_delete",
    "asset.catalog_undo",
    "asset.catalog_redo",
    "asset.catalog_undo_push",
    "preferences.asset_library_add",
    "preferences.asset_library_remove",
];
pub fn supports_operator(id: &str) -> bool {
    WAVE84_OPERATORS.contains(&id)
}

#[derive(Default)]
pub(crate) struct Assets {
    tags: BTreeMap<ObjectId, Vec<String>>,
    catalogs: BTreeSet<String>,
    undo: Vec<BTreeSet<String>>,
    redo: Vec<BTreeSet<String>>,
    libraries: Vec<String>,
}

fn invalid() -> AetherError {
    AetherError::InvalidInput("Invalid asset, catalog, library, tag or history selection".into())
}

fn label<'a>(p: &'a Value, k: &str) -> Result<&'a str, AetherError> {
    p[k].as_str()
        .filter(|v| !v.trim().is_empty() && v.len() <= 255 && !v.chars().any(char::is_control))
        .ok_or_else(invalid)
}

impl Assets {
    fn checkpoint(&mut self) {
        if self.undo.len() == 32 {
            self.undo.remove(0);
        }
        self.undo.push(self.catalogs.clone());
        self.redo.clear();
    }
    fn catalog(&mut self, id: &str, p: &Value) -> Result<Value, AetherError> {
        match id {
            "asset.catalog_new" => {
                let name = label(p, "name")?;
                if self.catalogs.len() >= 1024
                    || self.catalogs.contains(name)
                    || name.split('/').any(|s| matches!(s, "" | "." | ".."))
                {
                    return Err(invalid());
                }
                self.checkpoint();
                self.catalogs.insert(name.into());
            }
            "asset.catalog_delete" => {
                let name = label(p, "name")?;
                if !self.catalogs.contains(name) {
                    return Err(invalid());
                }
                self.checkpoint();
                let prefix = format!("{name}/");
                self.catalogs.retain(|v| v != name && !v.starts_with(&prefix));
            }
            "asset.catalog_undo_push" => self.checkpoint(),
            "asset.catalog_undo" => {
                let prev = self.undo.pop().ok_or_else(invalid)?;
                self.redo.push(std::mem::replace(&mut self.catalogs, prev));
            }
            "asset.catalog_redo" => {
                let next = self.redo.pop().ok_or_else(invalid)?;
                self.undo.push(std::mem::replace(&mut self.catalogs, next));
            }
            _ => return Err(invalid()),
        }
        Ok(
            json!({"catalogs":self.catalogs,"can_undo":!self.undo.is_empty(),"can_redo":!self.redo.is_empty(),"scope":"session"}),
        )
    }
    pub(crate) fn execute(&mut self, scene: &Scene, id: &str, p: &Value) -> Result<Value, AetherError> {
        if id.starts_with("asset.catalog_") {
            return self.catalog(id, p);
        }
        if id.starts_with("preferences.") {
            match id {
                "preferences.asset_library_add" => {
                    let path = label(p, "directory")?;
                    if self.libraries.len() >= 128 || self.libraries.iter().any(|x| x == path) {
                        return Err(invalid());
                    }
                    self.libraries.push(path.to_owned());
                }
                "preferences.asset_library_remove" => {
                    let i = p["index"].as_u64().ok_or_else(invalid)? as usize;
                    if i >= self.libraries.len() {
                        return Err(invalid());
                    }
                    self.libraries.remove(i);
                }
                _ => return Err(invalid()),
            }
            return Ok(json!({"libraries":self.libraries,"scope":"session"}));
        }
        self.tags.retain(|key, _| scene.objects.contains_key(key));
        let names = if let Some(list) = p.get("objects") {
            let list = list.as_array().ok_or_else(invalid)?;
            if list.is_empty() || list.len() > 1024 || !matches!(id, "asset.mark" | "asset.clear") {
                return Err(invalid());
            }
            list.iter()
                .map(|n| n.as_str().ok_or_else(invalid))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            vec![label(p, "object")?]
        };
        let objects = names
            .iter()
            .map(|name| scene.find_by_name(name).map(|o| o.id).ok_or_else(invalid))
            .collect::<Result<BTreeSet<_>, _>>()?;
        match id {
            "asset.mark" | "asset.mark_single" => {
                for &obj in &objects {
                    self.tags.entry(obj).or_default();
                }
            }
            "asset.clear" | "asset.clear_single" => {
                for obj in &objects {
                    self.tags.remove(obj);
                }
            }
            "asset.tag_add" | "asset.tag_remove" => {
                let tags = self.tags.get_mut(objects.first().unwrap()).ok_or_else(invalid)?;
                if id == "asset.tag_add" {
                    let base = if p.get("name").is_some() {
                        label(p, "name")?
                    } else {
                        "Tag"
                    };
                    if tags.len() >= 256 || base.len() > 59 {
                        return Err(invalid());
                    }
                    let mut name = base.to_string();
                    let mut i = 1;
                    while tags.contains(&name) {
                        name = format!("{base}.{i:03}");
                        i += 1;
                    }
                    tags.push(name);
                } else {
                    let i = match p.get("index") {
                        Some(v) => v.as_u64().ok_or_else(invalid)? as usize,
                        None => tags.len().checked_sub(1).ok_or_else(invalid)?,
                    };
                    if i >= tags.len() {
                        return Err(invalid());
                    }
                    tags.remove(i);
                }
            }
            _ => return Err(invalid()),
        }
        let states:Vec<_>=objects.iter().map(|key| json!({"object":scene.objects[key].name, "marked":self.tags.contains_key(key),"tags":self.tags.get(key)})).collect();
        Ok(json!({"assets":states,"scope":"session"}))
    }
}

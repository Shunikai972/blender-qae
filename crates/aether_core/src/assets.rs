//! Pure-Rust Asset System catalog & metadata registry modeled on `source/blender/asset_system/`.
//! Stores UUIDs, tags, semantic types, provenance paths, and deterministic search/filtering.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap,BTreeSet};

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

/// Native asset browser filter semantics: empty type filter allows all types;
/// each requested tag must be present (case-sensitive as ED_asset_filter).
/// Unicode text query and catalog subtree are additional explicit AETHER filters.
#[derive(Debug,Clone,Default,Serialize,Deserialize)]
pub struct AssetFilter{
    pub datablock_types:BTreeSet<String>,
    pub required_tags:BTreeSet<String>,
    pub query:String,
    pub catalog_prefix:Option<String>,
}
#[derive(Debug,Clone,Default,Serialize,Deserialize)]
pub struct AssetGalleryIndex{
    /// IDs only. No preview file access or synthetic thumbnails.
    pub paths:BTreeMap<String,Vec<String>>,
    pub unassigned:Vec<String>,
    pub tree:BTreeSet<String>,
}
impl AssetCatalog {
    pub fn filter(&self,filter:&AssetFilter)->Vec<&AssetEntry>{
        let words:Vec<_>=filter.query.split_whitespace().map(str::to_lowercase).collect();
        self.assets.values().filter(|a|{
            if !filter.datablock_types.is_empty()&&!filter.datablock_types.contains(&a.datablock_type){return false}
            if !filter.required_tags.iter().all(|tag|a.tags.contains(tag)){return false}
            if let Some(prefix)=filter.catalog_prefix.as_ref(){
                if !prefix.is_empty()&&a.catalog_path!=*prefix&&!a.catalog_path.starts_with(&format!("{prefix}/")){return false}
            }
            let searchable=format!("{} {} {} {}",a.name,a.description,a.catalog_path,a.tags.join(" ")).to_lowercase();
            words.iter().all(|word|searchable.contains(word))
        }).collect()
    }
    /// Build the visible catalog tree from filtered metadata and an explicit set
    /// of available paths. Missing catalog references become Unassigned, not
    /// invented tree nodes. Ancestor paths of visible leaves are represented.
    pub fn gallery_index(&self,filter:&AssetFilter,known_paths:&BTreeSet<String>)->AssetGalleryIndex{
        let mut out=AssetGalleryIndex::default();
        for a in self.filter(filter){
            let path=&a.catalog_path;
            if path.is_empty()||!known_paths.contains(path){
                out.unassigned.push(a.id.clone());continue
            }
            out.paths.entry(path.clone()).or_default().push(a.id.clone());
            let mut prefix=String::new();
            for component in path.split('/').filter(|p|!p.is_empty()){
                if !prefix.is_empty(){prefix.push('/')}
                prefix.push_str(component);out.tree.insert(prefix.clone());
            }
        }
        out
    }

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

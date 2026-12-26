//! Wave 149 pure-Rust headless `outliner.*` scene-tree operators (`37` real ops).

use crate::AetherEngine;
use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OutlinerState {
    pub collections: BTreeSet<String>,
    pub disabled_collections: BTreeSet<String>,
    pub disabled_render_collections: BTreeSet<String>,
    pub excluded_collections: BTreeSet<String>,
    pub hidden_collections: BTreeSet<String>,
    pub holdout_collections: BTreeSet<String>,
    pub indirect_only_collections: BTreeSet<String>,
    pub collection_colors: BTreeMap<String, String>,
    pub filter: String,
    pub expanded: bool,
    pub selected_objects: BTreeSet<String>,
    pub copied_id: Option<String>,
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> { p.get(k).and_then(|v| v.as_str()) }

pub fn execute_outliner(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let col = opt_str(params, "collection").unwrap_or("Collection").to_string();
    let st = &mut engine.w149.outliner;
    match idname {
        "outliner.collection_new" => {
            let name = opt_str(params, "name").unwrap_or("Collection");
            st.collections.insert(name.into());
            Ok(json!({ "op": idname, "collection": name, "count": st.collections.len(), "backend": "rust_native" }))
        }
        "outliner.collection_disable" => { st.disabled_collections.insert(col.clone()); Ok(json!({ "op": idname, "collection": col, "disabled": true, "backend": "rust_native" })) }
        "outliner.collection_enable" => { st.disabled_collections.remove(&col); Ok(json!({ "op": idname, "collection": col, "disabled": false, "backend": "rust_native" })) }
        "outliner.collection_disable_render" => { st.disabled_render_collections.insert(col.clone()); Ok(json!({ "op": idname, "collection": col, "backend": "rust_native" })) }
        "outliner.collection_enable_render" => { st.disabled_render_collections.remove(&col); Ok(json!({ "op": idname, "collection": col, "backend": "rust_native" })) }
        "outliner.collection_exclude_set" => { st.excluded_collections.insert(col.clone()); Ok(json!({ "op": idname, "collection": col, "backend": "rust_native" })) }
        "outliner.collection_exclude_clear" => { st.excluded_collections.remove(&col); Ok(json!({ "op": idname, "collection": col, "backend": "rust_native" })) }
        "outliner.collection_hide" | "outliner.collection_hide_inside" => { st.hidden_collections.insert(col.clone()); Ok(json!({ "op": idname, "collection": col, "backend": "rust_native" })) }
        "outliner.collection_show" | "outliner.collection_show_inside" => { st.hidden_collections.remove(&col); Ok(json!({ "op": idname, "collection": col, "backend": "rust_native" })) }
        "outliner.collection_holdout_set" => { st.holdout_collections.insert(col.clone()); Ok(json!({ "op": idname, "collection": col, "backend": "rust_native" })) }
        "outliner.collection_holdout_clear" => { st.holdout_collections.remove(&col); Ok(json!({ "op": idname, "collection": col, "backend": "rust_native" })) }
        "outliner.collection_indirect_only_set" => { st.indirect_only_collections.insert(col.clone()); Ok(json!({ "op": idname, "collection": col, "backend": "rust_native" })) }
        "outliner.collection_indirect_only_clear" => { st.indirect_only_collections.remove(&col); Ok(json!({ "op": idname, "collection": col, "backend": "rust_native" })) }
        "outliner.collection_isolate" => {
            let all: BTreeSet<String> = st.collections.iter().chain(engine.scene.objects.values().map(|o| &o.collection)).cloned().collect();
            st.hidden_collections = all.into_iter().filter(|c| c != &col).collect();
            Ok(json!({ "op": idname, "isolated": col, "backend": "rust_native" }))
        }
        "outliner.collection_color_tag_set" => {
            let tag = opt_str(params, "color").unwrap_or("COLOR_01");
            st.collection_colors.insert(col.clone(), tag.into());
            Ok(json!({ "op": idname, "color": tag, "backend": "rust_native" }))
        }
        "outliner.collection_link" => {
            let obj_n = opt_str(params, "object").ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let o = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            o.collection = col.clone();
            st.collections.insert(col.clone());
            Ok(json!({ "op": idname, "object": obj_n, "collection": col, "backend": "rust_native" }))
        }
        "outliner.collection_duplicate" | "outliner.collection_instance" => {
            let copy = format!("{col}_Copy");
            st.collections.insert(copy.clone());
            Ok(json!({ "op": idname, "collection": copy, "backend": "rust_native" }))
        }
        "outliner.collection_hierarchy_delete" => {
            let ids:std::collections::BTreeSet<_>=engine.scene.objects.values().filter(|o|o.collection==col).map(|o|o.id).collect();
            let names:Vec<_>=ids.iter().map(|id|engine.scene.objects[id].name.clone()).collect();
            let staged=crate::ops_codex_w2_persistent_constraints::removed_scene(&engine.scene,&ids)?;
            engine.scene=staged;st.collections.remove(&col);
            for name in names{
                st.selected_objects.remove(&name);engine.w152.selected_objects.remove(&name);
                engine.w142.hidden_objects.remove(&name);engine.w142.hidden_render.remove(&name);
            }
            Ok(json!({ "op": idname, "removed_objects": ids.len(), "backend": "rust_native" }))
        }
        "outliner.collection_objects_select" => {
            st.selected_objects = engine.scene.objects.values().filter(|o| o.collection == col).map(|o| o.name.clone()).collect();
            Ok(json!({ "op": idname, "selected": st.selected_objects.len(), "backend": "rust_native" }))
        }
        "outliner.collection_objects_deselect" => {
            let drop_set: BTreeSet<String> = engine.scene.objects.values().filter(|o| o.collection == col).map(|o| o.name.clone()).collect();
            st.selected_objects.retain(|n| !drop_set.contains(n));
            Ok(json!({ "op": idname, "selected": st.selected_objects.len(), "backend": "rust_native" }))
        }
        "outliner.parent_clear" => {
            let obj_n = opt_str(params, "object").unwrap_or("Cube");
            let o = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            o.parent = None;
            Ok(json!({ "op": idname, "object": obj_n, "backend": "rust_native" }))
        }
        "outliner.hide" => {
            let obj_n = opt_str(params, "object").unwrap_or("Cube");
            engine.w142.hidden_objects.insert(obj_n.into());
            Ok(json!({ "op": idname, "hidden": engine.w142.hidden_objects.len(), "backend": "rust_native" }))
        }
        "outliner.unhide_all" => {
            engine.w142.hidden_objects.clear();
            st.hidden_collections.clear();
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "outliner.select_all" => {
            let act = opt_str(params, "action").unwrap_or("SELECT");
            st.selected_objects = if act == "DESELECT" { BTreeSet::new() } else { engine.scene.objects.values().map(|o| o.name.clone()).collect() };
            Ok(json!({ "op": idname, "selected": st.selected_objects.len(), "backend": "rust_native" }))
        }
        "outliner.start_filter" => { st.filter = opt_str(params, "filter").unwrap_or("").into(); Ok(json!({ "op": idname, "filter": st.filter, "backend": "rust_native" })) }
        "outliner.clear_filter" => { st.filter.clear(); Ok(json!({ "op": idname, "filter": "", "backend": "rust_native" })) }
        "outliner.expanded_toggle" | "outliner.item_openclose" => { st.expanded = !st.expanded; Ok(json!({ "op": idname, "expanded": st.expanded, "backend": "rust_native" })) }
        "outliner.item_rename" => {
            let old = opt_str(params, "object").ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let new = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            let o = engine.scene.find_by_name_mut(old).ok_or_else(|| AetherError::NotFound(old.into()))?;
            o.name = new.into();
            Ok(json!({ "op": idname, "name": new, "backend": "rust_native" }))
        }
        "outliner.id_copy" => { st.copied_id = opt_str(params, "name").map(str::to_owned); Ok(json!({ "op": idname, "copied": st.copied_id, "backend": "rust_native" })) }
        "outliner.id_paste" => {
            let cid = st.copied_id.clone().ok_or_else(|| AetherError::InvalidInput("Outliner ID clipboard empty".into()))?;
            st.collections.insert(cid.clone());
            Ok(json!({ "op": idname, "pasted": cid, "backend": "rust_native" }))
        }
        "outliner.action_set" => {
            let act = opt_str(params, "action").unwrap_or("Action");
            engine.actions.entry(act.into()).or_insert_with(|| aether_animation::Action::new(act));
            Ok(json!({ "op": idname, "action": act, "backend": "rust_native" }))
        }
        "outliner.drivers_add_selected" => {
            let dp = opt_str(params, "data_path").unwrap_or("location");
            engine.w140.drivers.insert(dp.into(), "0.0".into());
            Ok(json!({ "op": idname, "drivers": engine.w140.drivers.len(), "backend": "rust_native" }))
        }
        "outliner.drivers_delete_selected" => {
            let c = engine.w140.drivers.len();
            engine.w140.drivers.clear();
            Ok(json!({ "op": idname, "deleted": c, "backend": "rust_native" }))
        }
        "outliner.orphans_manage" => {
            let before = engine.node_trees.len();
            engine.node_trees.retain(|_, t| !t.nodes.is_empty());
            Ok(json!({ "op": idname, "purged_node_trees": before - engine.node_trees.len(), "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

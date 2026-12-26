#![forbid(unsafe_code)]
//! Wave 284 unified module and catalog router for Blender 5.2.2 LTS `GeometryNode*`
//! `other_core` nodes (55 target classes).
//!
//! Submodules:
//! - `w284_attrs_fields`: clustering, boundaries, attribute ops, sorting, transfer, tag/string/component nodes
//! - `w284_paths_inst`: Dijkstra shortest paths, path selection/curves, points-to-curves, full 4x4 instances
//! - `w284_curves_uv`: curve subdivide/sample/handles/normal/NURBS/deform/interpolate, UV sample/tangent/LSCM unwrap/pack
//!
//! Honest status for special/unavailable Blender 5.2.2 nodes:
//! - `GeometryNodeApplySimulatedData`: NOT_FOUND in Blender 5.2.2 LTS (`Error: Node type undefined`).
//! - `GeometryNodeStringToCurves`: CONTEXT_REQUIRED (requires TrueType/OpenType font glyph outline loader / Bfont).
//! - `GeometryNodeXPBDSolver`: PARTIAL (3,380-line multi-constraint Cosserat-rod + BVH collision bundle solver).
//! - `GeometryNodeMeshBevel`: delegates to `aether_modifiers::apply_bevel` (see `docs/VALIDATION_W284_NODES_CORE.md`).

#[path = "w284_attrs_fields.rs"]
pub mod attrs_fields;
#[path = "w284_curves_uv.rs"]
pub mod curves_uv;
#[path = "w284_paths_inst.rs"]
pub mod paths_inst;

pub use attrs_fields::*;
pub use curves_uv::*;
pub use paths_inst::*;

use crate::CatalogValue as V;
use std::collections::BTreeMap;

/// Exact port of `GeometryNodeMergeLayers` (`node_geo_merge_layers.cc`).
/// Modes: `MERGE_BY_NAME` and `MERGE_BY_ID`.
pub fn merge_layers(
    layers: &[(String, Vec<Vec<[f64; 3]>>)],
    mode: &str,
    selection: Option<&[bool]>,
    group_ids: Option<&[i32]>,
) -> Vec<(String, Vec<Vec<[f64; 3]>>)> {
    let mut out: Vec<(String, Vec<Vec<[f64; 3]>>)> = Vec::new();
    if mode.eq_ignore_ascii_case("MERGE_BY_ID") {
        let mut id_map = BTreeMap::<i32, usize>::new();
        for (i, (name, strokes)) in layers.iter().enumerate() {
            let sel = selection.and_then(|s| s.get(i).copied()).unwrap_or(true);
            if sel {
                let gid = group_ids.and_then(|g| g.get(i).copied()).unwrap_or(0);
                if let Some(&slot) = id_map.get(&gid) {
                    out[slot].1.extend(strokes.iter().cloned());
                } else {
                    let slot = out.len();
                    out.push((name.clone(), strokes.clone()));
                    id_map.insert(gid, slot);
                }
            } else {
                out.push((name.clone(), strokes.clone()));
            }
        }
    } else {
        // MERGE_BY_NAME
        let mut name_map = BTreeMap::<String, usize>::new();
        for (i, (name, strokes)) in layers.iter().enumerate() {
            let sel = selection.and_then(|s| s.get(i).copied()).unwrap_or(true);
            if sel {
                if let Some(&slot) = name_map.get(name) {
                    out[slot].1.extend(strokes.iter().cloned());
                } else {
                    let slot = out.len();
                    out.push((name.clone(), strokes.clone()));
                    name_map.insert(name.clone(), slot);
                }
            } else {
                out.push((name.clone(), strokes.clone()));
            }
        }
    }
    out
}

/// Optional router invoked from `catalog::eval_blender_node`.
/// Only intercepts calls supplying exact Blender 5.2.2 LTS sockets so legacy Wave 69-78
/// single-socket catalog unit tests remain 100% backwards-compatible.
pub(crate) fn route(bl_idname: &str, inputs: &BTreeMap<String, V>) -> Option<V> {
    let text = |k: &str| match inputs.get(k) {
        Some(V::Text(s)) => Some(s.as_str()),
        _ => None,
    };
    let bool_in = |k: &str, d: bool| match inputs.get(k) {
        Some(V::Bool(b)) => *b,
        _ => d,
    };
    let list_strings = |k: &str| -> Option<Vec<String>> {
        match inputs.get(k) {
            Some(V::List { values, .. }) => Some(
                values
                    .iter()
                    .filter_map(|v| if let V::Text(s) = v { Some(s.clone()) } else { None })
                    .collect(),
            ),
            _ => None,
        }
    };
    match bl_idname {
        "GeometryNodeTagFilter" if inputs.contains_key("Tag Filter") && inputs.contains_key("Tags") => {
            let filter = text("Tag Filter").unwrap_or("");
            let tags = list_strings("Tags")?;
            Some(V::Bool(tag_filter(filter, &tags)))
        }
        "GeometryNodeStringJoin" if inputs.contains_key("Strings") => {
            let delim = text("Delimiter").unwrap_or("");
            let strings = list_strings("Strings")?;
            Some(V::Text(string_join(delim, &strings)))
        }
        "GeometryNodeGetAttributeNames"
            if inputs.contains_key("Filter Data Type") || inputs.contains_key("Filter Domain") =>
        {
            let Some(V::Geometry(m)) = inputs.get("Geometry") else { return None };
            let f_dt = bool_in("Filter Data Type", false);
            let dt = text("Data Type").unwrap_or("FLOAT");
            let f_dom = bool_in("Filter Domain", false);
            let dom = text("Domain").unwrap_or("POINT");
            let names = get_attribute_names(m, f_dt, dt, f_dom, dom);
            Some(V::List {
                element: crate::ListElementKind::Text,
                values: names.into_iter().map(V::Text).collect(),
            })
        }
        "GeometryNodeRemoveAttribute" if inputs.contains_key("Pattern Mode") => {
            let Some(V::Geometry(m)) = inputs.get("Geometry") else { return None };
            let mode = text("Pattern Mode").unwrap_or("EXACT");
            let pat = text("Name").unwrap_or("");
            Some(V::Geometry(remove_attribute(m, mode, pat)))
        }
        "GeometryNodeRenameAttribute" if inputs.contains_key("Old") && inputs.contains_key("New") => {
            let Some(V::Geometry(m)) = inputs.get("Geometry") else { return None };
            let mode = text("Mode").unwrap_or("SINGLE");
            let old_n = text("Old").unwrap_or("");
            let new_n = text("New").unwrap_or("");
            let ow = bool_in("Overwrite", false);
            Some(V::Geometry(rename_attribute(m, mode, old_n, new_n, ow)))
        }
        "GeometryNodeSetGeometryName" => {
            let Some(V::Geometry(m)) = inputs.get("Geometry") else { return None };
            let name = text("Name").unwrap_or(&m.name);
            Some(V::Geometry(set_geometry_name(m, name)))
        }
        _ => None,
    }
}

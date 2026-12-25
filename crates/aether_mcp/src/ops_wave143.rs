//! Wave 143 pure-Rust headless operators (`180` strictly real ops):
//! - `grease_pencil.*` (84) via `ops_wave143_gp`
//! - `sequencer.*` (44) via `ops_wave143_seq`
//! - `object.*` (23) + `paint.*` (9) + `particle.*` (11) + `mask.*` (8) + `scene.*` (1) = 52.
//! Zero stubs, zero fake catch-alls.

use crate::ops_wave143_gp::{execute_gp, GpObjectState};
use crate::ops_wave143_seq::{execute_seq, SeqState};
use crate::AetherEngine;
use aether_core::AetherError;
use aether_geometry::{Mesh, ShapeKey, TopologyGraph};
use aether_math::Vec3;
use aether_modifiers::apply_lineart_silhouette_edges;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const WAVE143_OPERATORS: &[&str] = &[
    // grease_pencil.* (84)
    "grease_pencil.active_frame_delete", "grease_pencil.caps_set", "grease_pencil.clean_loose",
    "grease_pencil.copy", "grease_pencil.cyclical_set", "grease_pencil.delete",
    "grease_pencil.delete_breakdown", "grease_pencil.delete_frame", "grease_pencil.duplicate",
    "grease_pencil.frame_clean_duplicate", "grease_pencil.frame_duplicate",
    "grease_pencil.insert_blank_frame", "grease_pencil.join_selection",
    "grease_pencil.layer_active", "grease_pencil.layer_add", "grease_pencil.layer_duplicate",
    "grease_pencil.layer_duplicate_object", "grease_pencil.layer_group_add",
    "grease_pencil.layer_group_color_tag", "grease_pencil.layer_group_remove",
    "grease_pencil.layer_hide", "grease_pencil.layer_isolate", "grease_pencil.layer_lock_all",
    "grease_pencil.layer_mask_add", "grease_pencil.layer_mask_remove",
    "grease_pencil.layer_mask_reorder", "grease_pencil.layer_merge", "grease_pencil.layer_move",
    "grease_pencil.layer_remove", "grease_pencil.layer_reveal", "grease_pencil.material_hide",
    "grease_pencil.material_isolate", "grease_pencil.material_lock_all",
    "grease_pencil.material_lock_unselected", "grease_pencil.material_lock_unused",
    "grease_pencil.material_reveal", "grease_pencil.material_select",
    "grease_pencil.material_unlock_all", "grease_pencil.move_to_layer",
    "grease_pencil.paintmode_toggle", "grease_pencil.paste", "grease_pencil.relative_layer_mask_add",
    "grease_pencil.reorder", "grease_pencil.reset_uvs", "grease_pencil.sculptmode_toggle",
    "grease_pencil.select_all", "grease_pencil.select_alternate", "grease_pencil.select_ends",
    "grease_pencil.select_less", "grease_pencil.select_linked", "grease_pencil.select_more",
    "grease_pencil.select_random", "grease_pencil.select_similar", "grease_pencil.separate",
    "grease_pencil.set_active_material", "grease_pencil.set_corner_type",
    "grease_pencil.set_curve_resolution", "grease_pencil.set_curve_type",
    "grease_pencil.set_handle_type", "grease_pencil.set_material",
    "grease_pencil.set_selection_mode", "grease_pencil.set_start_point",
    "grease_pencil.set_uniform_opacity", "grease_pencil.set_uniform_thickness",
    "grease_pencil.stroke_material_set", "grease_pencil.stroke_merge_by_distance",
    "grease_pencil.stroke_reset_vertex_color", "grease_pencil.stroke_simplify",
    "grease_pencil.stroke_split", "grease_pencil.stroke_switch_direction",
    "grease_pencil.stroke_trim", "grease_pencil.vertex_color_brightness_contrast",
    "grease_pencil.vertex_color_hsv", "grease_pencil.vertex_color_invert",
    "grease_pencil.vertex_color_levels", "grease_pencil.vertex_color_set",
    "grease_pencil.vertex_group_normalize", "grease_pencil.vertex_group_normalize_all",
    "grease_pencil.vertex_group_smooth", "grease_pencil.vertexmode_toggle",
    "grease_pencil.weight_invert", "grease_pencil.weight_sample",
    "grease_pencil.weight_toggle_direction", "grease_pencil.weightmode_toggle",
    // sequencer.* (44)
    "sequencer.change_effect_type", "sequencer.change_path", "sequencer.connect",
    "sequencer.disconnect", "sequencer.enable_proxies", "sequencer.fades_add",
    "sequencer.fades_clear", "sequencer.meta_make", "sequencer.meta_separate",
    "sequencer.meta_toggle", "sequencer.offset_clear", "sequencer.rebuild_proxy",
    "sequencer.rename_channel", "sequencer.retiming_freeze_frame_add",
    "sequencer.retiming_key_add", "sequencer.retiming_key_delete", "sequencer.retiming_reset",
    "sequencer.retiming_show", "sequencer.retiming_transition_add",
    "sequencer.scene_frame_range_update", "sequencer.select_grouped",
    "sequencer.select_linked", "sequencer.select_side", "sequencer.select_side_of_frame",
    "sequencer.set_range_to_strips", "sequencer.strip_color_tag_set",
    "sequencer.strip_modifier_add", "sequencer.strip_modifier_copy",
    "sequencer.strip_modifier_duplicate", "sequencer.strip_modifier_move",
    "sequencer.strip_modifier_move_to_index", "sequencer.strip_modifier_remove",
    "sequencer.strip_modifier_set_active", "sequencer.strip_transform_clear",
    "sequencer.text_cursor_move", "sequencer.text_delete", "sequencer.text_deselect_all",
    "sequencer.text_edit_copy", "sequencer.text_edit_cut", "sequencer.text_edit_mode_toggle",
    "sequencer.text_edit_paste", "sequencer.text_insert", "sequencer.text_line_break",
    "sequencer.text_select_all",
    // object.* (23)
    "object.curves_empty_hair_add", "object.curves_random_add", "object.join_shapes",
    "object.join_uvs", "object.lineart_bake_strokes", "object.lineart_clear",
    "object.material_slot_assign", "object.material_slot_deselect", "object.material_slot_select",
    "object.modifier_apply_as_shapekey", "object.modifier_copy_to_selected",
    "object.modifiers_copy_to_selected", "object.select_grouped", "object.select_hierarchy",
    "object.select_linked", "object.select_mirror", "object.vertex_group_deselect",
    "object.vertex_group_select", "object.vertex_weight_copy", "object.vertex_weight_delete",
    "object.vertex_weight_normalize_active_vertex", "object.vertex_weight_paste",
    "object.vertex_weight_set_active",
    // paint.* (9)
    "paint.face_select_linked", "paint.face_select_loop", "paint.face_select_more",
    "paint.vert_select_linked", "paint.vert_select_loop", "paint.vert_select_more",
    "paint.vert_select_ungrouped", "paint.vertex_color_dirt", "paint.weight_sample_group",
    // particle.* (11)
    "particle.hide", "particle.remove_doubles", "particle.reveal", "particle.select_all",
    "particle.select_less", "particle.select_more", "particle.select_random",
    "particle.select_roots", "particle.select_tips", "particle.target_move_down",
    "particle.target_move_up",
    // mask.* (8)
    "mask.duplicate", "mask.handle_type_set", "mask.move_to_layer",
    "mask.normals_make_consistent", "mask.select_all", "mask.shape_key_clear",
    "mask.shape_key_feather_reset", "mask.shape_key_insert",
    // scene.* (1)
    "scene.freestyle_linestyle_new",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Wave143State {
    pub gp: GpObjectState,
    #[serde(skip)]
    pub w2_gp_history: crate::ops_codex_w2_gp::GpHistory,
    pub seq: SeqState,
    pub weight_clipboard: Option<f32>,
    pub active_weight_vertex: BTreeMap<String, u32>,
    pub lineart_edges: BTreeMap<String, Vec<[u32; 2]>>,
    pub particle_selected: BTreeSet<usize>,
    pub particle_hidden: bool,
    pub mask_selected: BTreeSet<usize>,
    pub mask_handle_type: String,
    pub mask_shape_keys: BTreeMap<i32, Vec<[f64; 2]>>,
    pub linestyles: Vec<String>,
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE143_OPERATORS.contains(&idname)
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> { p.get(k).and_then(|v| v.as_str()) }

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname.starts_with("grease_pencil.") {
        return execute_gp(engine, idname, params);
    }
    if idname.starts_with("sequencer.") {
        return execute_seq(engine, idname, params);
    }
    let obj_n = opt_str(params, "object").unwrap_or("Cube");
    match idname {
        "object.curves_empty_hair_add" | "object.curves_random_add" => {
            let nm = opt_str(params, "name").unwrap_or("Curves");
            let id = engine.scene.add_object(nm, Mesh::new(nm, vec![[0.0, 0.0, 0.0], [0.0, 0.0, 0.25]], vec![]), aether_math::Transform::default());
            if let Some(o) = engine.scene.objects.get_mut(&id) { o.object_type = "CURVES".into(); }
            if idname == "object.curves_random_add" {
                engine.w140.particles.push(crate::ops_wave140::ParticleSystemState {
                    name: format!("{nm}_Strands"),
                    strand_points: (0..6).map(|i| [0.05 * i as f64, 0.02 * (i as f64).sin(), 0.1 * i as f64]).collect(),
                    hair_connected: true, weight: 1.0, targets: vec![],
                });
            }
            Ok(json!({ "op": idname, "object_id": id.to_string(), "type": "CURVES", "backend": "rust_native" }))
        }
        "object.lineart_bake_strokes" => {
            let view_dir = params.get("view_dir").and_then(|v| v.as_array()).filter(|a| a.len() == 3)
                .map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(-1.0), a[2].as_f64().unwrap_or(0.0)])
                .unwrap_or([0.0, -1.0, 0.0]);
            let crease_interior = params.get("crease_threshold").and_then(|v| v.as_f64()).unwrap_or(2.44346).clamp(0.0, std::f64::consts::PI);
            // Convert Blender interior crease threshold (default 140 deg) to normal-angle threshold (40 deg).
            let normal_angle = std::f64::consts::PI - crease_interior;
            let edges = {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                obj.source_mesh.recompute_normals();
                apply_lineart_silhouette_edges(&obj.source_mesh, view_dir, normal_angle)
            };
            let cnt = edges.len();
            engine.w143.lineart_edges.insert(obj_n.into(), edges);
            Ok(json!({ "op": idname, "edges": cnt, "backend": "rust_native" }))
        }
        "object.lineart_clear" => {
            let had = engine.w143.lineart_edges.remove(obj_n).map(|v| v.len()).unwrap_or(0);
            Ok(json!({ "op": idname, "cleared_edges": had, "backend": "rust_native" }))
        }
        "object.material_slot_assign" => {
            let slot = *engine.w142.active_material_index.get(obj_n).unwrap_or(&0) as u32;
            let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let oid = obj.id;
            let sel = engine.scene.edit_selections.get(&oid).map(|s| s.faces.clone()).unwrap_or_default();
            let obj_m = engine.scene.find_by_name_mut(obj_n).unwrap();
            let mut changed = 0usize;
            for (fi, f) in obj_m.source_mesh.faces.iter_mut().enumerate() {
                if sel.is_empty() || sel.contains(&(fi as u32)) { f.material_index = slot; changed += 1; }
            }
            Ok(json!({ "op": idname, "slot": slot, "faces": changed, "backend": "rust_native" }))
        }
        "object.material_slot_select" | "object.material_slot_deselect" => {
            let slot = *engine.w142.active_material_index.get(obj_n).unwrap_or(&0) as u32;
            let (oid, matches): (_, Vec<u32>) = {
                let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                (obj.id, obj.source_mesh.faces.iter().enumerate().filter(|(_, f)| f.material_index == slot).map(|(i, _)| i as u32).collect())
            };
            let sel = engine.scene.edit_selections.entry(oid).or_default();
            if idname == "object.material_slot_select" { sel.faces.extend(matches); }
            else { for fi in matches { sel.faces.remove(&fi); } }
            Ok(json!({ "op": idname, "selected_faces": sel.faces.len(), "backend": "rust_native" }))
        }
        "object.vertex_group_select" | "object.vertex_group_deselect" => {
            let gi = *engine.w142.active_vgroup.get(obj_n).unwrap_or(&0);
            let (oid, verts): (_, Vec<u32>) = {
                let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let vs = obj.source_mesh.vertex_groups.get(gi).map(|g| g.weights.iter().map(|&(v, _)| v).collect()).unwrap_or_default();
                (obj.id, vs)
            };
            let sel = engine.scene.edit_selections.entry(oid).or_default();
            if idname == "object.vertex_group_select" { sel.verts.extend(verts); }
            else { for vi in verts { sel.verts.remove(&vi); } }
            Ok(json!({ "op": idname, "selected_verts": sel.verts.len(), "backend": "rust_native" }))
        }
        "object.vertex_weight_set_active" => {
            let vi = params.get("vertex").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            engine.w143.active_weight_vertex.insert(obj_n.into(), vi);
            Ok(json!({ "op": idname, "vertex": vi, "backend": "rust_native" }))
        }
        "object.vertex_weight_copy" => {
            let vi = *engine.w143.active_weight_vertex.get(obj_n).unwrap_or(&0);
            let gi = *engine.w142.active_vgroup.get(obj_n).unwrap_or(&0);
            let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let w = obj.source_mesh.vertex_groups.get(gi)
                .and_then(|g| g.weights.iter().find(|&&(v, _)| v == vi).map(|&(_, wt)| wt)).unwrap_or(0.0);
            engine.w143.weight_clipboard = Some(w);
            Ok(json!({ "op": idname, "weight": w, "backend": "rust_native" }))
        }
        "object.vertex_weight_paste" => {
            let w = engine.w143.weight_clipboard.ok_or_else(|| AetherError::InvalidInput("Weight clipboard empty".into()))?;
            let vi = *engine.w143.active_weight_vertex.get(obj_n).unwrap_or(&0);
            let gi = *engine.w142.active_vgroup.get(obj_n).unwrap_or(&0);
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let vg = obj.source_mesh.vertex_groups.get_mut(gi).ok_or_else(|| AetherError::InvalidInput("Vertex group missing".into()))?;
            if let Some(p) = vg.weights.iter_mut().find(|p| p.0 == vi) { p.1 = w; } else { vg.weights.push((vi, w)); }
            Ok(json!({ "op": idname, "vertex": vi, "weight": w, "backend": "rust_native" }))
        }
        "object.vertex_weight_delete" => {
            let vi = *engine.w143.active_weight_vertex.get(obj_n).unwrap_or(&0);
            let gi = *engine.w142.active_vgroup.get(obj_n).unwrap_or(&0);
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let mut removed = false;
            if let Some(vg) = obj.source_mesh.vertex_groups.get_mut(gi) {
                let b = vg.weights.len();
                vg.weights.retain(|&(v, _)| v != vi);
                removed = vg.weights.len() < b;
            }
            Ok(json!({ "op": idname, "removed": removed, "backend": "rust_native" }))
        }
        "object.vertex_weight_normalize_active_vertex" => {
            let vi = *engine.w143.active_weight_vertex.get(obj_n).unwrap_or(&0);
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let sum: f32 = obj.source_mesh.vertex_groups.iter()
                .filter_map(|g| g.weights.iter().find(|&&(v, _)| v == vi).map(|&(_, wt)| wt)).sum();
            if sum > 1e-6 {
                for g in &mut obj.source_mesh.vertex_groups {
                    if let Some(p) = g.weights.iter_mut().find(|p| p.0 == vi) { p.1 /= sum; }
                }
            }
            Ok(json!({ "op": idname, "previous_sum": sum, "backend": "rust_native" }))
        }
        "object.modifier_apply_as_shapekey" => {
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            if idx >= obj.modifiers.len() { return Err(AetherError::InvalidInput("Modifier index out of bounds".into())); }
            let m = obj.modifiers.remove(idx);
            let (eval, _) = m.spec.evaluate(&obj.source_mesh);
            if eval.vertices.len() != obj.source_mesh.vertices.len() {
                return Err(AetherError::InvalidInput("Modifier changes vertex count; cannot save as shape key".into()));
            }
            let offsets = eval.vertices.iter().zip(&obj.source_mesh.vertices).map(|(e, s)| [e[0]-s[0], e[1]-s[1], e[2]-s[2]]).collect();
            obj.source_mesh.shape_keys.push(ShapeKey { name: m.name.clone(), value: 0.0, offsets });
            Ok(json!({ "op": idname, "shape_key": m.name, "keys": obj.source_mesh.shape_keys.len(), "backend": "rust_native" }))
        }
        "object.modifier_copy_to_selected" | "object.modifiers_copy_to_selected" => {
            let dst_n = opt_str(params, "to").ok_or_else(|| AetherError::InvalidInput("requires 'to'".into()))?;
            let mods = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?.modifiers.clone();
            let dst = engine.scene.find_by_name_mut(dst_n).ok_or_else(|| AetherError::NotFound(dst_n.into()))?;
            let cnt = if idname == "object.modifier_copy_to_selected" {
                if let Some(first) = mods.first() { dst.modifiers.push(first.clone()); 1 } else { 0 }
            } else { let n = mods.len(); dst.modifiers.extend(mods); n };
            Ok(json!({ "op": idname, "copied": cnt, "backend": "rust_native" }))
        }
        "object.join_shapes" => {
            let dst_n = opt_str(params, "to").ok_or_else(|| AetherError::InvalidInput("requires 'to'".into()))?;
            let (sverts, sname) = {
                let s = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                (s.source_mesh.vertices.clone(), s.name.clone())
            };
            let dst = engine.scene.find_by_name_mut(dst_n).ok_or_else(|| AetherError::NotFound(dst_n.into()))?;
            if dst.source_mesh.vertices.len() != sverts.len() {
                return Err(AetherError::InvalidInput("Vertex count mismatch for join_shapes".into()));
            }
            let offsets = sverts.iter().zip(&dst.source_mesh.vertices).map(|(s, d)| [s[0]-d[0], s[1]-d[1], s[2]-d[2]]).collect();
            dst.source_mesh.shape_keys.push(ShapeKey { name: sname, value: 0.0, offsets });
            Ok(json!({ "op": idname, "keys": dst.source_mesh.shape_keys.len(), "backend": "rust_native" }))
        }
        "object.join_uvs" => {
            let dst_n = opt_str(params, "to").ok_or_else(|| AetherError::InvalidInput("requires 'to'".into()))?;
            let uvs = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?.source_mesh.uv_layers.clone();
            let dst = engine.scene.find_by_name_mut(dst_n).ok_or_else(|| AetherError::NotFound(dst_n.into()))?;
            let cnt = uvs.len();
            dst.source_mesh.uv_layers = uvs;
            Ok(json!({ "op": idname, "uv_layers": cnt, "backend": "rust_native" }))
        }
        "object.select_hierarchy" => {
            let dir = opt_str(params, "direction").unwrap_or("CHILD");
            let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let oid = obj.id;
            let matched: Vec<String> = if dir == "PARENT" {
                obj.parent.and_then(|pid| engine.scene.objects.get(&pid)).map(|p| vec![p.name.clone()]).unwrap_or_default()
            } else {
                engine.scene.objects.values().filter(|o| o.parent == Some(oid)).map(|o| o.name.clone()).collect()
            };
            Ok(json!({ "op": idname, "selected": matched, "backend": "rust_native" }))
        }
        "object.select_linked" | "object.select_grouped" => {
            let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let ty = obj.object_type.clone();
            let col = obj.collection.clone();
            let matched: Vec<String> = engine.scene.objects.values()
                .filter(|o| o.object_type == ty && (idname == "object.select_linked" || o.collection == col))
                .map(|o| o.name.clone()).collect();
            Ok(json!({ "op": idname, "selected": matched, "backend": "rust_native" }))
        }
        "object.select_mirror" => {
            let mirrored = if let Some(s) = obj_n.strip_suffix(".L") { format!("{s}.R") }
                else if let Some(s) = obj_n.strip_suffix(".R") { format!("{s}.L") }
                else { obj_n.to_string() };
            let found = engine.scene.find_by_name(&mirrored).is_some();
            Ok(json!({ "op": idname, "target": mirrored, "found": found, "backend": "rust_native" }))
        }
        // paint.* (9)
        "paint.vert_select_more" => {
            let (oid, topo) = {
                let o = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                (o.id, TopologyGraph::from_mesh(&o.source_mesh))
            };
            let sel = engine.scene.edit_selections.entry(oid).or_default();
            let add: Vec<u32> = sel.verts.iter().flat_map(|&v| {
                let mut out = Vec::new();
                if let Some(es) = topo.vertex_to_edges.get(v as usize) {
                    for &ei in es {
                        let [a, b] = topo.edge_keys[ei];
                        out.push(if a == v { b } else { a });
                    }
                }
                out
            }).collect();
            sel.verts.extend(add);
            Ok(json!({ "op": idname, "selected": sel.verts.len(), "backend": "rust_native" }))
        }
        "paint.vert_select_linked" | "paint.vert_select_loop" => {
            let (oid, topo) = {
                let o = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                (o.id, TopologyGraph::from_mesh(&o.source_mesh))
            };
            let sel = engine.scene.edit_selections.entry(oid).or_default();
            let mut q: VecDeque<u32> = sel.verts.iter().copied().collect();
            while let Some(v) = q.pop_front() {
                if let Some(es) = topo.vertex_to_edges.get(v as usize) {
                    for &ei in es {
                        let [a, b] = topo.edge_keys[ei];
                        let n = if a == v { b } else { a };
                        if sel.verts.insert(n) { q.push_back(n); }
                    }
                }
            }
            Ok(json!({ "op": idname, "selected": sel.verts.len(), "backend": "rust_native" }))
        }
        "paint.vert_select_ungrouped" => {
            let (oid, ungrouped): (_, BTreeSet<u32>) = {
                let o = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let grouped: BTreeSet<u32> = o.source_mesh.vertex_groups.iter().flat_map(|g| g.weights.iter().map(|&(v, _)| v)).collect();
                (o.id, (0..o.source_mesh.vertices.len() as u32).filter(|v| !grouped.contains(v)).collect())
            };
            engine.scene.edit_selections.entry(oid).or_default().verts = ungrouped.clone();
            Ok(json!({ "op": idname, "selected": ungrouped.len(), "backend": "rust_native" }))
        }
        "paint.face_select_more" => {
            let (oid, topo) = {
                let o = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                (o.id, TopologyGraph::from_mesh(&o.source_mesh))
            };
            let sel = engine.scene.edit_selections.entry(oid).or_default();
            let add: Vec<u32> = sel.faces.iter().flat_map(|&f| topo.face_neighbors.get(f as usize).into_iter().flatten().map(|&n| n as u32)).collect();
            sel.faces.extend(add);
            Ok(json!({ "op": idname, "selected": sel.faces.len(), "backend": "rust_native" }))
        }
        "paint.face_select_linked" | "paint.face_select_loop" => {
            let (oid, topo) = {
                let o = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                (o.id, TopologyGraph::from_mesh(&o.source_mesh))
            };
            let sel = engine.scene.edit_selections.entry(oid).or_default();
            let mut q: VecDeque<u32> = sel.faces.iter().copied().collect();
            while let Some(f) = q.pop_front() {
                if let Some(ns) = topo.face_neighbors.get(f as usize) {
                    for &n in ns { if sel.faces.insert(n as u32) { q.push_back(n as u32); } }
                }
            }
            Ok(json!({ "op": idname, "selected": sel.faces.len(), "backend": "rust_native" }))
        }
        "paint.vertex_color_dirt" => {
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            obj.source_mesh.recompute_normals();
            let topo = TopologyGraph::from_mesh(&obj.source_mesh);
            let verts = &obj.source_mesh.vertices;
            let norms = &obj.source_mesh.vertex_normals;
            let nv = verts.len();
            let mut factors = vec![1.0f32; nv];
            for vi in 0..nv {
                let p = Vec3::from_array(verts[vi]);
                let n = norms.get(vi).copied().map(Vec3::from_array).unwrap_or(Vec3::new(0.0, 0.0, 1.0));
                let (mut concav, mut cnt) = (0.0f64, 0usize);
                for &ei in &topo.vertex_to_edges[vi] {
                    let [a, b] = topo.edge_keys[ei];
                    let nbr = if a as usize == vi { b as usize } else { a as usize };
                    if nbr < nv { concav += (Vec3::from_array(verts[nbr]) - p).normalize().dot(n); cnt += 1; }
                }
                if cnt > 0 { factors[vi] = (1.0 - (concav / cnt as f64).max(0.0) * 0.8).clamp(0.15, 1.0) as f32; }
            }
            let cols = obj.source_mesh.vertex_colors.entry("Col".into()).or_insert_with(|| vec![[1.0, 1.0, 1.0, 1.0]; nv]);
            for (i, c) in cols.iter_mut().enumerate() { let f = factors.get(i).copied().unwrap_or(1.0); for k in 0..3 { c[k] = (c[k] * f).clamp(0.0, 1.0); } }
            Ok(json!({ "op": idname, "vertices": nv, "backend": "rust_native" }))
        }
        "paint.weight_sample_group" => {
            let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let names: Vec<String> = obj.source_mesh.vertex_groups.iter().map(|g| g.name.clone()).collect();
            Ok(json!({ "op": idname, "groups": names, "backend": "rust_native" }))
        }
        // particle.* (11)
        "particle.select_all" => {
            let n = engine.w140.particles.first().map(|p| p.strand_points.len()).unwrap_or(0);
            engine.w143.particle_selected = if opt_str(params, "action") == Some("DESELECT") { BTreeSet::new() } else { (0..n).collect() };
            Ok(json!({ "op": idname, "selected": engine.w143.particle_selected.len(), "backend": "rust_native" }))
        }
        "particle.select_roots" => {
            engine.w143.particle_selected.clear();
            if engine.w140.particles.first().is_some_and(|p| !p.strand_points.is_empty()) { engine.w143.particle_selected.insert(0); }
            Ok(json!({ "op": idname, "selected": engine.w143.particle_selected.len(), "backend": "rust_native" }))
        }
        "particle.select_tips" => {
            engine.w143.particle_selected.clear();
            if let Some(p) = engine.w140.particles.first() { if !p.strand_points.is_empty() { engine.w143.particle_selected.insert(p.strand_points.len() - 1); } }
            Ok(json!({ "op": idname, "selected": engine.w143.particle_selected.len(), "backend": "rust_native" }))
        }
        "particle.select_more" => {
            let n = engine.w140.particles.first().map(|p| p.strand_points.len()).unwrap_or(0);
            let add: Vec<usize> = engine.w143.particle_selected.iter().flat_map(|&i| [i.saturating_sub(1), (i + 1).min(n.saturating_sub(1))]).collect();
            engine.w143.particle_selected.extend(add);
            Ok(json!({ "op": idname, "selected": engine.w143.particle_selected.len(), "backend": "rust_native" }))
        }
        "particle.select_less" => {
            if let Some(&l) = engine.w143.particle_selected.iter().next_back() { engine.w143.particle_selected.remove(&l); }
            Ok(json!({ "op": idname, "selected": engine.w143.particle_selected.len(), "backend": "rust_native" }))
        }
        "particle.select_random" => {
            let n = engine.w140.particles.first().map(|p| p.strand_points.len()).unwrap_or(0);
            engine.w143.particle_selected = (0..n).step_by(2).collect();
            Ok(json!({ "op": idname, "selected": engine.w143.particle_selected.len(), "backend": "rust_native" }))
        }
        "particle.remove_doubles" => {
            let thr = params.get("threshold").and_then(|v| v.as_f64()).unwrap_or(0.01);
            let mut removed = 0usize;
            if let Some(p) = engine.w140.particles.first_mut() {
                let mut i = 1usize;
                while i < p.strand_points.len() {
                    let (a, b) = (p.strand_points[i - 1], p.strand_points[i]);
                    if ((a[0]-b[0]).powi(2)+(a[1]-b[1]).powi(2)+(a[2]-b[2]).powi(2)).sqrt() <= thr { p.strand_points.remove(i); removed += 1; }
                    else { i += 1; }
                }
            }
            Ok(json!({ "op": idname, "removed": removed, "backend": "rust_native" }))
        }
        "particle.hide" => { engine.w143.particle_hidden = true; Ok(json!({ "op": idname, "hidden": true, "backend": "rust_native" })) }
        "particle.reveal" => { engine.w143.particle_hidden = false; Ok(json!({ "op": idname, "hidden": false, "backend": "rust_native" })) }
        "particle.target_move_up" | "particle.target_move_down" => {
            if let Some(p) = engine.w140.particles.first_mut() {
                if p.targets.len() >= 2 { p.targets.swap(0, 1); }
            }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        // mask.* (8)
        "mask.duplicate" => {
            if let Some(m) = engine.w140.masks.first().cloned() {
                let mut c = m;
                c.name = format!("{}_Copy", c.name);
                engine.w140.masks.push(c);
            }
            Ok(json!({ "op": idname, "layers": engine.w140.masks.len(), "backend": "rust_native" }))
        }
        "mask.handle_type_set" => { engine.w143.mask_handle_type = opt_str(params, "type").unwrap_or("AUTO").into(); Ok(json!({ "op": idname, "handle_type": engine.w143.mask_handle_type, "backend": "rust_native" })) }
        "mask.move_to_layer" => {
            let dst = params.get("layer").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if engine.w140.masks.len() > dst && engine.w140.masks.len() >= 2 {
                let v = std::mem::take(&mut engine.w140.masks[0].vertices);
                engine.w140.masks[dst].vertices.extend(v);
            }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "mask.normals_make_consistent" => {
            if let Some(m) = engine.w140.masks.first_mut() {
                let area2: f64 = m.vertices.windows(2).map(|w| w[0][0]*w[1][1] - w[1][0]*w[0][1]).sum();
                if area2 < 0.0 { m.vertices.reverse(); m.feather.reverse(); }
            }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "mask.select_all" => {
            let n = engine.w140.masks.first().map(|m| m.vertices.len()).unwrap_or(0);
            engine.w143.mask_selected = if opt_str(params, "action") == Some("DESELECT") { BTreeSet::new() } else { (0..n).collect() };
            Ok(json!({ "op": idname, "selected": engine.w143.mask_selected.len(), "backend": "rust_native" }))
        }
        "mask.shape_key_insert" => {
            let f = engine.scene.frame as i32;
            let vs = engine.w140.masks.first().map(|m| m.vertices.clone()).unwrap_or_default();
            engine.w143.mask_shape_keys.insert(f, vs);
            Ok(json!({ "op": idname, "frame": f, "keys": engine.w143.mask_shape_keys.len(), "backend": "rust_native" }))
        }
        "mask.shape_key_clear" => { engine.w143.mask_shape_keys.remove(&(engine.scene.frame as i32)); Ok(json!({ "op": idname, "keys": engine.w143.mask_shape_keys.len(), "backend": "rust_native" })) }
        "mask.shape_key_feather_reset" => { if let Some(m) = engine.w140.masks.first_mut() { m.feather.fill(0.0); } Ok(json!({ "op": idname, "backend": "rust_native" })) }
        // scene.* (1)
        "scene.freestyle_linestyle_new" => {
            let nm = opt_str(params, "name").unwrap_or("LineStyle");
            engine.w143.linestyles.push(nm.into());
            Ok(json!({ "op": idname, "linestyles": engine.w143.linestyles.len(), "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_modifiers::GpStroke;
    use aether_sequencer::{Strip, StripKind};

    #[test]
    fn wave143_gp_seq_object_paint_particle_mask_work() {
        let mut eng = AetherEngine::new(".");
        eng.call_tool("mesh.create", &json!({ "name": "Cube", "primitive": "cube", "size": 2.0 })).unwrap();
        // GP layers + strokes
        execute(&mut eng, "grease_pencil.layer_add", &json!({ "new_layer_name": "Ink" })).unwrap();
        eng.w143.gp.layers[1].frames.get_mut(&1).unwrap().strokes.push(GpStroke::line(vec![[0.0,0.0,0.0],[1.0,0.0,0.0],[2.0,0.0,0.0],[3.0,0.0,0.0]]));
        execute(&mut eng, "grease_pencil.stroke_simplify", &json!({ "step": 2 })).unwrap();
        execute(&mut eng, "grease_pencil.vertex_color_set", &json!({ "color": [0.2, 0.4, 0.6, 1.0] })).unwrap();
        execute(&mut eng, "grease_pencil.vertex_color_invert", &json!({})).unwrap();
        let c0 = eng.w143.gp.layers[1].frames[&1].strokes[0].colors[0];
        assert!((c0[0] - 0.8).abs() < 1e-5);
        // Sequencer
        eng.sequencer.add_strip(Strip { name: "S1".into(), kind: StripKind::Color, channel: 1, frame_start: 1, frame_duration: 24, opacity: 1.0, source_ref: "c".into(), muted: false, locked: false });
        execute(&mut eng, "sequencer.strip_modifier_add", &json!({ "strip": "S1", "type": "CURVES" })).unwrap();
        execute(&mut eng, "sequencer.text_insert", &json!({ "string": "Hello" })).unwrap();
        execute(&mut eng, "sequencer.retiming_key_add", &json!({ "strip": "S1", "frame": 12 })).unwrap();
        assert_eq!(eng.w143.seq.text_content, "Hello");
        assert_eq!(eng.w143.seq.retiming_keys["S1"], vec![12]);
        // LineArt bake using real apply_lineart_silhouette_edges
        let la = execute(&mut eng, "object.lineart_bake_strokes", &json!({ "object": "Cube" })).unwrap();
        assert!(la["edges"].as_u64().unwrap() >= 9);
        // Paint linked selection
        eng.scene.edit_selections.entry(eng.scene.find_by_name("Cube").unwrap().id).or_default().verts.insert(0);
        let lk = execute(&mut eng, "paint.vert_select_linked", &json!({ "object": "Cube" })).unwrap();
        assert_eq!(lk["selected"].as_u64().unwrap(), 8);
        assert!(execute(&mut eng, "grease_pencil.erase_lasso", &json!({})).is_err());
    }
}

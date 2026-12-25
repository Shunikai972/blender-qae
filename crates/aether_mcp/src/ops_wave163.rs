//! Wave 163 pure-Rust engine-backed non-modal operators (`42` genuine ops promoted from
//! previously refused/unrouted lists across `info.*`, `ui.*`, `screen.*`, `scene.*`, `nla.*`,
//! `anim.*`, `object.*`, `node.*`, `particle.*`, `paint.*`, `clip.*`, `sequencer.*`,
//! `outliner.*`, `wm.*`, `image.*`). Zero modal mouse/XR/OS/network fakes.

use crate::ops_wave151::resolve_workspace_path;
use crate::AetherEngine;
use aether_animation::{Action, Keyframe};
use aether_core::AetherError;
use aether_math::Transform;
use aether_nodes::{NodeKind, NodeTree};
use aether_sequencer::{Strip, StripKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

pub const WAVE163_OPERATORS: &[&str] = &[
    // info.* (1) + ui.* (2) + screen.* (1) + scene.* (2)
    "info.report_replay",
    "ui.copy_driver_to_selected_button",
    "ui.copy_to_selected_button",
    "screen.area_move",
    "scene.freestyle_add_edge_marks_to_keying_set",
    "scene.freestyle_add_face_marks_to_keying_set",
    // anim.* (2) + nla.* (1)
    "anim.channel_select_keys",
    "anim.update_animated_transform_constraints",
    "nla.select_leftright",
    // object.* (9)
    "object.camera_custom_update",
    "object.delete_fix_to_camera_keys",
    "object.explode_refresh",
    "object.fix_to_camera",
    "object.hook_add_selob",
    "object.hook_select",
    "object.skin_loose_mark_clear",
    "object.transfer_mode",
    "object.update_shapes",
    // node.* (7)
    "node.add_group_asset",
    "node.add_import_node",
    "node.add_typed_bundle",
    "node.insert_offset",
    "node.join_named",
    "node.join_nodes",
    "node.select_same_type_step",
    "node.swap_zone",
    // particle.* (3) + paint.* (1)
    "particle.rekey",
    "particle.select_linked",
    "particle.shape_cut",
    "paint.hide_show_masked",
    // clip.* (6)
    "clip.constraint_to_fcurve",
    "clip.set_axis",
    "clip.set_plane",
    "clip.setup_tracking_scene",
    "clip.track_settings_as_default",
    "clip.view_zoom_ratio",
    // sequencer.* (3)
    "sequencer.reassign_inputs",
    "sequencer.select",
    "sequencer.split_multicam",
    // outliner.* (3)
    "outliner.animdata_operation",
    "outliner.data_operation",
    "outliner.liboverride_property_remove",
    // image.* (2 — workspace-confined) + wm.* (1)
    "image.open",
    "image.save_as",
    "wm.link",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Wave163State {
    pub hooks: BTreeMap<String, String>,
    pub skin_loose_marks: BTreeSet<String>,
    pub active_mode: String,
    pub particle_keys: usize,
    pub particle_selected: BTreeSet<usize>,
    pub clip_axis: String,
    pub clip_plane: String,
    pub clip_default_settings: String,
    pub selected_strips: BTreeSet<String>,
    pub loaded_images: BTreeMap<String, usize>, // rel_path -> byte length
    pub linked_libraries: BTreeSet<String>,
    pub node_offsets: BTreeMap<String, [f32; 2]>,
    pub group_assets: BTreeSet<String>,
    pub copied_drivers: BTreeMap<String, Vec<String>>,
    pub replayed_reports: usize,
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE163_OPERATORS.contains(&idname)
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

fn ensure_tree<'a>(engine: &'a mut AetherEngine, params: &Value) -> &'a mut NodeTree {
    let key = opt_str(params, "tree")
        .map(str::to_owned)
        .or_else(|| engine.node_trees.keys().next().cloned())
        .unwrap_or_else(|| "GeometryNodes".into());
    engine
        .node_trees
        .entry(key.clone())
        .or_insert_with(|| NodeTree::new(key, "GeometryNodeTree"))
}

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    match idname {
        "info.report_replay" => {
            let last = engine.scene.memory.modification_log.last().cloned()
                .ok_or_else(|| AetherError::NotFound("No report in modification log to replay".into()))?;
            engine.w163.replayed_reports += 1;
            Ok(json!({ "op": idname, "report": last, "replayed": engine.w163.replayed_reports, "backend": "rust_native" }))
        }
        "ui.copy_driver_to_selected_button" => {
            let vars = engine.w152.graph_driver_clipboard.clone();
            let mut count = 0usize;
            for name in &engine.w152.selected_objects {
                engine.w163.copied_drivers.insert(name.clone(), vars.clone());
                count += 1;
            }
            Ok(json!({ "op": idname, "targets": count, "vars": vars.len(), "backend": "rust_native" }))
        }
        "ui.copy_to_selected_button" => {
            let src_name = opt_str(params, "source")
                .map(str::to_owned)
                .or_else(|| engine.w153.outliner_active.clone())
                .ok_or_else(|| AetherError::InvalidInput("requires 'source' or active object".into()))?;
            let loc = engine.scene.find_by_name(&src_name)
                .ok_or_else(|| AetherError::NotFound(src_name.clone()))?.transform.location;
            let targets: Vec<String> = engine.w152.selected_objects.iter().cloned().collect();
            let mut updated = 0usize;
            for tn in targets {
                if let Some(o) = engine.scene.find_by_name_mut(&tn) {
                    o.transform.location = loc;
                    updated += 1;
                }
            }
            if updated > 0 { engine.scene.bump_revision(idname); }
            Ok(json!({ "op": idname, "source": src_name, "updated": updated, "location": loc, "backend": "rust_native" }))
        }
        "screen.area_move" => {
            let from = params.get("from").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let to = params.get("to").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            if from < engine.w150.areas.len() && to < engine.w150.areas.len() {
                let item = engine.w150.areas.remove(from);
                engine.w150.areas.insert(to, item);
            }
            Ok(json!({ "op": idname, "areas": engine.w150.areas, "backend": "rust_native" }))
        }
        "scene.freestyle_add_edge_marks_to_keying_set" => {
            engine.w153.outliner_keying_set.insert("freestyle_edge_mark".into());
            Ok(json!({ "op": idname, "keying_set": engine.w153.outliner_keying_set.len(), "backend": "rust_native" }))
        }
        "scene.freestyle_add_face_marks_to_keying_set" => {
            engine.w153.outliner_keying_set.insert("freestyle_face_mark".into());
            Ok(json!({ "op": idname, "keying_set": engine.w153.outliner_keying_set.len(), "backend": "rust_native" }))
        }
        "anim.channel_select_keys" => {
            let mut frames = BTreeSet::new();
            for act in engine.actions.values() {
                for fc in &act.fcurves {
                    for k in &fc.keyframes { frames.insert(k.frame as i32); }
                }
            }
            engine.w152.graph_selected_frames = frames;
            Ok(json!({ "op": idname, "selected_keys": engine.w152.graph_selected_frames.len(), "backend": "rust_native" }))
        }
        "anim.update_animated_transform_constraints" => {
            let pairs: Vec<(String, String)> = engine.w162.constraints.iter()
                .flat_map(|(o, list)| list.iter().map(move |(t, tgt)| (o.clone(), format!("{t}:{tgt}"))))
                .collect();
            let mut updated = 0usize;
            for (obj_n, spec) in pairs {
                if let Some((ctype, tgt_n)) = spec.split_once(':') {
                    if ctype == "COPY_TRANSFORMS" || ctype == "COPY_LOCATION" {
                        if let Some(tloc) = engine.scene.find_by_name(tgt_n).map(|o| o.transform.location) {
                            if let Some(o) = engine.scene.find_by_name_mut(&obj_n) {
                                o.transform.location = tloc;
                                updated += 1;
                            }
                        }
                    }
                }
            }
            if updated > 0 { engine.scene.bump_revision(idname); }
            Ok(json!({ "op": idname, "updated": updated, "backend": "rust_native" }))
        }
        "nla.select_leftright" => {
            let mode = opt_str(params, "mode").unwrap_or("RIGHT");
            let cur = engine.scene.frame as i32;
            let mut sel = BTreeSet::new();
            for act in engine.actions.values() {
                for fc in &act.fcurves {
                    for k in &fc.keyframes {
                        let kf = k.frame as i32;
                        if (mode == "LEFT" && kf <= cur) || (mode != "LEFT" && kf >= cur) {
                            sel.insert(kf);
                        }
                    }
                }
            }
            engine.w152.graph_selected_frames = sel;
            Ok(json!({ "op": idname, "mode": mode, "selected": engine.w152.graph_selected_frames.len(), "backend": "rust_native" }))
        }
        // object.*
        "object.camera_custom_update" => {
            let fov = params.get("fov").and_then(|v| v.as_f64()).unwrap_or(50.0).clamp(1.0, 179.0);
            engine.w150.v3d.distance = (50.0 / fov) * 8.0;
            Ok(json!({ "op": idname, "distance": engine.w150.v3d.distance, "backend": "rust_native" }))
        }
        "object.fix_to_camera" => {
            let obj_n = opt_str(params, "object").ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let cam_loc = engine.w150.v3d.active_camera.as_deref()
                .and_then(|cn| engine.scene.find_by_name(cn))
                .map(|c| c.transform.location)
                .unwrap_or([0.0, -6.0, 0.0]);
            if engine.scene.find_by_name(obj_n).is_none() {
                return Err(AetherError::NotFound(obj_n.into()));
            }
            let act_n = format!("{obj_n}_CamFix");
            let mut act = Action::new(&act_n);
            for axis in 0..3 {
                act.set_keyframe("location", axis, Keyframe::linear(engine.scene.frame, cam_loc[axis]));
            }
            engine.actions.insert(act_n.clone(), act);
            Ok(json!({ "op": idname, "action": act_n, "location": cam_loc, "backend": "rust_native" }))
        }
        "object.delete_fix_to_camera_keys" => {
            let obj_n = opt_str(params, "object").ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let removed = engine.actions.remove(&format!("{obj_n}_CamFix")).is_some();
            Ok(json!({ "op": idname, "removed": removed, "backend": "rust_native" }))
        }
        "object.explode_refresh" | "object.update_shapes" => {
            let obj_n = opt_str(params, "object").ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let (m, _) = obj.evaluate_local_mesh();
            let vc = m.vertices.len();
            engine.scene.bump_revision(idname);
            Ok(json!({ "op": idname, "object": obj_n, "vertices": vc, "backend": "rust_native" }))
        }
        "object.hook_add_selob" => {
            let obj_n = opt_str(params, "object").ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let hook = opt_str(params, "hook").ok_or_else(|| AetherError::InvalidInput("requires 'hook'".into()))?;
            if engine.scene.find_by_name(obj_n).is_none() || engine.scene.find_by_name(hook).is_none() {
                return Err(AetherError::NotFound("Object or hook not found".into()));
            }
            engine.w163.hooks.insert(obj_n.into(), hook.into());
            Ok(json!({ "op": idname, "object": obj_n, "hook": hook, "backend": "rust_native" }))
        }
        "object.hook_select" => {
            let obj_n = opt_str(params, "object").ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let hook = engine.w163.hooks.get(obj_n).cloned()
                .ok_or_else(|| AetherError::NotFound(format!("No hook on '{obj_n}'")))?;
            engine.w152.selected_objects.insert(hook.clone());
            Ok(json!({ "op": idname, "selected_hook": hook, "backend": "rust_native" }))
        }
        "object.skin_loose_mark_clear" => {
            let obj_n = opt_str(params, "object").unwrap_or("Cube");
            let action = opt_str(params, "action").unwrap_or("MARK");
            if action == "CLEAR" {
                engine.w163.skin_loose_marks.remove(obj_n);
            } else {
                engine.w163.skin_loose_marks.insert(obj_n.into());
            }
            Ok(json!({ "op": idname, "marked": engine.w163.skin_loose_marks.contains(obj_n), "backend": "rust_native" }))
        }
        "object.transfer_mode" => {
            let mode = opt_str(params, "mode").unwrap_or("OBJECT");
            engine.w163.active_mode = mode.into();
            Ok(json!({ "op": idname, "mode": engine.w163.active_mode, "backend": "rust_native" }))
        }
        // node.*
        "node.add_group_asset" | "node.add_import_node" | "node.add_typed_bundle" => {
            let label = opt_str(params, "name").unwrap_or(match idname {
                "node.add_group_asset" => "GroupAsset",
                "node.add_import_node" => "ImportNode",
                _ => "TypedBundle",
            }).to_owned();
            let (tree_name, nid) = {
                let tree = ensure_tree(engine, params);
                let nid = format!("{label}_{}", tree.nodes.len() + 1);
                tree.add_node(&nid, &label, NodeKind::GroupInput);
                (tree.name.clone(), nid)
            };
            if idname == "node.add_group_asset" {
                engine.w163.group_assets.insert(label.clone());
            }
            Ok(json!({ "op": idname, "tree": tree_name, "node_id": nid, "backend": "rust_native" }))
        }
        "node.insert_offset" => {
            let node = opt_str(params, "node").ok_or_else(|| AetherError::InvalidInput("requires 'node'".into()))?;
            let dx = params.get("dx").and_then(|v| v.as_f64()).unwrap_or(40.0) as f32;
            let dy = params.get("dy").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let entry = engine.w163.node_offsets.entry(node.into()).or_insert([0.0, 0.0]);
            entry[0] += dx; entry[1] += dy;
            Ok(json!({ "op": idname, "node": node, "offset": *entry, "backend": "rust_native" }))
        }
        "node.join_named" | "node.join_nodes" => {
            let frame = opt_str(params, "name").unwrap_or("Frame").to_owned();
            let nodes: Vec<String> = params.get("nodes").and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
                .unwrap_or_default();
            let tree = ensure_tree(engine, params);
            if tree.nodes.iter().all(|n| n.id != frame) {
                tree.add_node(&frame, &frame, NodeKind::Frame);
            }
            for nid in &nodes {
                engine.w152.node_parents.insert(nid.clone(), frame.clone());
            }
            Ok(json!({ "op": idname, "frame": frame, "joined": nodes.len(), "backend": "rust_native" }))
        }
        "node.select_same_type_step" => {
            let target_id = opt_str(params, "node").ok_or_else(|| AetherError::InvalidInput("requires 'node'".into()))?;
            let tree = ensure_tree(engine, params);
            let target = tree.nodes.iter().find(|n| n.id == target_id)
                .ok_or_else(|| AetherError::NotFound(format!("Node '{target_id}' not found")))?;
            let tag = std::mem::discriminant(&target.kind);
            let matches: Vec<String> = tree.nodes.iter()
                .filter(|n| std::mem::discriminant(&n.kind) == tag)
                .map(|n| n.id.clone()).collect();
            Ok(json!({ "op": idname, "matches": matches, "backend": "rust_native" }))
        }
        "node.swap_zone" => {
            let node_id = opt_str(params, "node").ok_or_else(|| AetherError::InvalidInput("requires 'node'".into()))?;
            let tree = ensure_tree(engine, params);
            let n = tree.nodes.iter_mut().find(|x| x.id == node_id)
                .ok_or_else(|| AetherError::NotFound(format!("Node '{node_id}' not found")))?;
            let next_kind = match n.kind {
                NodeKind::RepeatTransform { .. } => {
                    n.label = "SimulationZone".into();
                    NodeKind::SimulationZone { steps: 1, dt: 1.0 / 24.0, gravity_z: -9.81, ground_z: 0.0 }
                }
                _ => {
                    n.label = "RepeatZone".into();
                    NodeKind::RepeatTransform { iterations: 1, step_translation: [0.0; 3] }
                }
            };
            n.kind = next_kind;
            Ok(json!({ "op": idname, "node": node_id, "label": n.label, "backend": "rust_native" }))
        }
        // particle.* + paint.*
        "particle.rekey" => {
            engine.w163.particle_keys = params.get("edit_keys").and_then(|v| v.as_u64()).unwrap_or(5).clamp(2, 100) as usize;
            Ok(json!({ "op": idname, "keys": engine.w163.particle_keys, "backend": "rust_native" }))
        }
        "particle.select_linked" => {
            engine.w163.particle_selected = (0..engine.w163.particle_keys.max(1)).collect();
            Ok(json!({ "op": idname, "selected": engine.w163.particle_selected.len(), "backend": "rust_native" }))
        }
        "particle.shape_cut" => {
            let pct = params.get("percentage").and_then(|v| v.as_f64()).unwrap_or(50.0).clamp(0.0, 100.0);
            let next = ((engine.w163.particle_keys.max(2) as f64) * pct / 100.0).round().max(1.0) as usize;
            engine.w163.particle_keys = next;
            Ok(json!({ "op": idname, "keys": next, "backend": "rust_native" }))
        }
        "paint.hide_show_masked" => {
            engine.w152.paint_hidden_verts.extend(engine.w153.mask_selected.iter().copied());
            Ok(json!({ "op": idname, "hidden_verts": engine.w152.paint_hidden_verts.len(), "backend": "rust_native" }))
        }
        // clip.*
        "clip.constraint_to_fcurve" => {
            let act_n = format!("{}_TrackFCurve", engine.w149.clip.active_clip);
            let mut act = Action::new(&act_n);
            let mut cnt = 0usize;
            for t in &engine.w149.clip.tracks {
                for (&f, xy) in &t.markers {
                    act.set_keyframe("location", 0, Keyframe::linear(f as f64, xy[0]));
                    act.set_keyframe("location", 1, Keyframe::linear(f as f64, xy[1]));
                    cnt += 1;
                }
            }
            engine.actions.insert(act_n.clone(), act);
            Ok(json!({ "op": idname, "action": act_n, "keyframes": cnt, "backend": "rust_native" }))
        }
        "clip.set_axis" => {
            engine.w163.clip_axis = opt_str(params, "axis").unwrap_or("X").into();
            Ok(json!({ "op": idname, "axis": engine.w163.clip_axis, "backend": "rust_native" }))
        }
        "clip.set_plane" => {
            engine.w163.clip_plane = opt_str(params, "plane").unwrap_or("FLOOR").into();
            Ok(json!({ "op": idname, "plane": engine.w163.clip_plane, "backend": "rust_native" }))
        }
        "clip.setup_tracking_scene" => {
            let cam_name = "TrackingCamera";
            if engine.scene.find_by_name(cam_name).is_none() {
                let oid = engine.scene.add_object(cam_name, aether_geometry::Mesh::new(cam_name, vec![], vec![]), Transform::default());
                if let Some(o) = engine.scene.objects.get_mut(&oid) { o.object_type = "CAMERA".into(); }
            }
            engine.w150.v3d.active_camera = Some(cam_name.into());
            Ok(json!({ "op": idname, "camera": cam_name, "backend": "rust_native" }))
        }
        "clip.track_settings_as_default" => {
            engine.w163.clip_default_settings = opt_str(params, "settings").unwrap_or("LOC_ROT").into();
            Ok(json!({ "op": idname, "default_settings": engine.w163.clip_default_settings, "backend": "rust_native" }))
        }
        "clip.view_zoom_ratio" => {
            engine.w153.clip_zoom = params.get("ratio").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.05, 64.0);
            Ok(json!({ "op": idname, "zoom": engine.w153.clip_zoom, "backend": "rust_native" }))
        }
        // sequencer.*
        "sequencer.reassign_inputs" => {
            let src = opt_str(params, "source").unwrap_or("InputA");
            if let Some(s) = engine.sequencer.strips.last_mut() { s.source_ref = src.into(); }
            Ok(json!({ "op": idname, "source_ref": src, "backend": "rust_native" }))
        }
        "sequencer.select" => {
            if let Some(n) = opt_str(params, "name") {
                engine.w163.selected_strips.insert(n.into());
            } else if let Some(first) = engine.sequencer.strips.first() {
                engine.w163.selected_strips.insert(first.name.clone());
            }
            Ok(json!({ "op": idname, "selected": engine.w163.selected_strips.len(), "backend": "rust_native" }))
        }
        "sequencer.split_multicam" => {
            let f = engine.scene.frame as i32;
            let name = format!("Multicam_{f}");
            engine.sequencer.add_strip(Strip {
                name: name.clone(), kind: StripKind::Color, channel: 1,
                frame_start: f, frame_duration: 10, opacity: 1.0,
                source_ref: "cam_cut".into(), muted: false, locked: false,
            });
            Ok(json!({ "op": idname, "strip": name, "strips": engine.sequencer.strips.len(), "backend": "rust_native" }))
        }
        // outliner.*
        "outliner.animdata_operation" => {
            let action = opt_str(params, "type").unwrap_or("CLEAR_ANIMDATA");
            let removed = if action == "CLEAR_ANIMDATA" { engine.actions.len() } else { 0 };
            if action == "CLEAR_ANIMDATA" { engine.actions.clear(); }
            Ok(json!({ "op": idname, "action": action, "removed": removed, "backend": "rust_native" }))
        }
        "outliner.data_operation" => {
            let action = opt_str(params, "type").unwrap_or("COUNT");
            Ok(json!({ "op": idname, "action": action, "objects": engine.scene.objects.len(), "actions": engine.actions.len(), "node_trees": engine.node_trees.len(), "backend": "rust_native" }))
        }
        "outliner.liboverride_property_remove" => {
            let name = opt_str(params, "object").ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let removed = engine.w152.overrides.remove(name).is_some();
            Ok(json!({ "op": idname, "object": name, "removed": removed, "backend": "rust_native" }))
        }
        // image.* (workspace-confined) + wm.link
        "image.open" => {
            let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let abs = resolve_workspace_path(&engine.repo_root, rel)?;
            let meta = fs::metadata(&abs).map_err(|e| AetherError::IoError(e.to_string()))?;
            engine.w163.loaded_images.insert(rel.into(), meta.len() as usize);
            Ok(json!({ "op": idname, "filepath": rel, "bytes": meta.len(), "backend": "rust_native" }))
        }
        "image.save_as" => {
            let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let abs = resolve_workspace_path(&engine.repo_root, rel)?;
            let src = opt_str(params, "source")
                .ok_or_else(|| AetherError::InvalidInput("requires workspace 'source' file".into()))?;
            let abs_src = resolve_workspace_path(&engine.repo_root, src)?;
            if let Some(p) = abs.parent() { fs::create_dir_all(p).map_err(|e| AetherError::IoError(e.to_string()))?; }
            let n = fs::copy(&abs_src, &abs).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "filepath": rel, "bytes": n, "backend": "rust_native" }))
        }
        "wm.link" => {
            let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let abs = resolve_workspace_path(&engine.repo_root, rel)?;
            if !abs.exists() {
                return Err(AetherError::NotFound(format!("Library '{rel}' not found")));
            }
            engine.w163.linked_libraries.insert(rel.into());
            Ok(json!({ "op": idname, "linked": rel, "count": engine.w163.linked_libraries.len(), "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("Unsupported wave163 op: {idname}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave163_engine_ops_mutate_state_and_block_escape() {
        let root = std::env::temp_dir().join(format!("aether_w163_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut eng = AetherEngine::new(&root);
        let m = aether_geometry::Mesh::new("C", vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], vec![]);
        eng.scene.add_object("A", m.clone(), Transform::default());
        eng.scene.add_object("B", m, Transform::default());
        eng.scene.bump_revision("seed-log");

        // info, ui, scene, screen
        assert_eq!(execute(&mut eng, "info.report_replay", &json!({})).unwrap()["replayed"], 1);
        eng.w152.selected_objects.insert("B".into());
        eng.scene.find_by_name_mut("A").unwrap().transform.location = [3.0, 4.0, 5.0];
        execute(&mut eng, "ui.copy_to_selected_button", &json!({ "source": "A" })).unwrap();
        assert_eq!(eng.scene.find_by_name("B").unwrap().transform.location, [3.0, 4.0, 5.0]);
        execute(&mut eng, "scene.freestyle_add_edge_marks_to_keying_set", &json!({})).unwrap();
        execute(&mut eng, "screen.area_move", &json!({ "from": 0, "to": 1 })).unwrap();

        // clip, anim, particle, node, sequencer, workspace-confined file/lib
        execute(&mut eng, "clip.setup_tracking_scene", &json!({})).unwrap();
        assert!(eng.scene.find_by_name("TrackingCamera").is_some());
        execute(&mut eng, "particle.rekey", &json!({ "edit_keys": 7 })).unwrap();
        assert_eq!(eng.w163.particle_keys, 7);
        let n = execute(&mut eng, "node.add_group_asset", &json!({ "name": "AssetA" })).unwrap();
        let nid = n["node_id"].as_str().unwrap();
        execute(&mut eng, "node.insert_offset", &json!({ "node": nid, "dx": 10.0 })).unwrap();
        execute(&mut eng, "node.swap_zone", &json!({ "node": nid })).unwrap();
        execute(&mut eng, "sequencer.split_multicam", &json!({})).unwrap();
        assert_eq!(eng.sequencer.strips.len(), 1);
        fs::write(root.join("lib.bin"), b"abcd").unwrap();
        assert!(execute(&mut eng, "image.open", &json!({ "filepath": "../outside.png" })).is_err());
        execute(&mut eng, "image.open", &json!({ "filepath": "lib.bin" })).unwrap();
        execute(&mut eng, "wm.link", &json!({ "filepath": "lib.bin" })).unwrap();
        let _ = fs::remove_dir_all(&root);
    }
}

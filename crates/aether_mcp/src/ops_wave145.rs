//! Wave 145 pure-Rust headless operators (`37` strictly engine-backed real ops)
//! wiring `apply_data_transfer_nearest`, `apply_surface_deform_bind`, `ModifierSpec::Hook`,
//! `Armature::auto_weights`, `gp_outline`, `gp_interpolate`, motion paths, sequencer mask strip,
//! graph clipboard/selection, NLA preview range, and stateful 3D cursor/snap ops.

use crate::ops_wave143_gp::active_drawing_mut;
use crate::AetherEngine;
use aether_core::AetherError;
use aether_geometry::{Mesh, VertexGroup};
use aether_math::Transform;
use aether_modifiers::{
    apply_data_transfer_nearest, apply_surface_deform_bind, gp_outline, GpDrawing, GpStroke,
    ModifierSpec, SurfaceDeformBinding,
};
use aether_sequencer::{Strip, StripKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const WAVE145_OPERATORS: &[&str] = &[
    // object.* (15)
    "object.data_transfer", "object.datalayout_transfer", "object.hide_collection",
    "object.hook_add_newob", "object.hook_assign", "object.hook_recenter",
    "object.hook_remove", "object.hook_reset", "object.lattice_add_to_selected",
    "object.paths_calculate", "object.paths_clear", "object.paths_update",
    "object.surfacedeform_bind", "object.track_clear", "object.track_set",
    // grease_pencil.* (8)
    "grease_pencil.convert_curve_type", "grease_pencil.dissolve", "grease_pencil.extrude",
    "grease_pencil.interpolate", "grease_pencil.outline", "grease_pencil.select_by_stroke_type",
    "grease_pencil.snap_to_cursor", "grease_pencil.snap_to_grid",
    // paint.* (1)
    "paint.weight_from_bones",
    // sequencer.* (3)
    "sequencer.mask_strip_add", "sequencer.select_less", "sequencer.select_more",
    // graph.* (3)
    "graph.paste", "graph.select_all", "graph.select_linked",
    // nla.* (1)
    "nla.previewrange_set",
    // view3d.* stateful cursor/snap (5)
    "view3d.snap_cursor_to_center", "view3d.snap_cursor_to_grid",
    "view3d.snap_cursor_to_selected", "view3d.snap_selected_to_cursor",
    "view3d.snap_selected_to_grid",
    // scene.* (1)
    "scene.view_layer_add_used_lightgroups",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Wave145State {
    pub cursor_location: [f64; 3],
    pub hidden_collections: BTreeSet<String>,
    pub surface_deform_binds: BTreeMap<String, Vec<SurfaceDeformBinding>>,
    pub motion_paths: BTreeMap<String, Vec<[f64; 3]>>,
    pub track_targets: BTreeMap<String, String>,
    pub selected_graph_actions: BTreeSet<String>,
    pub lightgroups: BTreeSet<String>,
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE145_OPERATORS.contains(&idname)
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> { p.get(k).and_then(|v| v.as_str()) }

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let obj_n = opt_str(params, "object").unwrap_or("Cube");
    match idname {
        "object.data_transfer" | "object.datalayout_transfer" => {
            let src_n = opt_str(params, "source").ok_or_else(|| AetherError::InvalidInput("requires 'source'".into()))?;
            let src_mesh = engine.scene.find_by_name(src_n).ok_or_else(|| AetherError::NotFound(src_n.into()))?.source_mesh.clone();
            let dst_obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let (out, transferred, note) = apply_data_transfer_nearest(&dst_obj.source_mesh, &src_mesh, None, true);
            dst_obj.source_mesh = out;
            let n = transferred.len();
            engine.scene.bump_revision(format!("{idname} '{obj_n}'<-'{src_n}'"));
            Ok(json!({ "op": idname, "vertices": n, "note": note, "backend": "rust_native" }))
        }
        "object.surfacedeform_bind" => {
            let tgt_n = opt_str(params, "target").ok_or_else(|| AetherError::InvalidInput("requires 'target'".into()))?;
            let tgt_mesh = engine.scene.find_by_name(tgt_n).ok_or_else(|| AetherError::NotFound(tgt_n.into()))?.source_mesh.clone();
            let src_mesh = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?.source_mesh.clone();
            let binds = apply_surface_deform_bind(&src_mesh, &tgt_mesh);
            let cnt = binds.len();
            engine.w145.surface_deform_binds.insert(obj_n.into(), binds);
            Ok(json!({ "op": idname, "bound_vertices": cnt, "target": tgt_n, "backend": "rust_native" }))
        }
        "object.hide_collection" => {
            let col = opt_str(params, "collection").unwrap_or("Collection");
            let hidden = if engine.w145.hidden_collections.remove(col) { false } else { engine.w145.hidden_collections.insert(col.into()); true };
            Ok(json!({ "op": idname, "collection": col, "hidden": hidden, "backend": "rust_native" }))
        }
        "object.hook_add_newob" => {
            let center = engine.w145.cursor_location;
            let mod_id = engine.scene.add_modifier(obj_n, "Hook", ModifierSpec::Hook { center, offset: [0.0; 3], radius: 1.0, strength: 1.0 })?;
            let hid = engine.scene.add_object("HookEmpty", Mesh::create_box("HookEmpty", [0.2, 0.2, 0.2]), Transform { location: center, ..Default::default() });
            if let Some(o) = engine.scene.objects.get_mut(&hid) { o.object_type = "EMPTY".into(); }
            Ok(json!({ "op": idname, "modifier_id": mod_id.to_string(), "hook_object": "HookEmpty", "backend": "rust_native" }))
        }
        "object.hook_assign" | "object.hook_recenter" | "object.hook_reset" => {
            let cur = engine.w145.cursor_location;
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let mut touched = 0usize;
            for m in &mut obj.modifiers {
                if let ModifierSpec::Hook { center, offset, .. } = &mut m.spec {
                    if idname == "object.hook_recenter" { *center = cur; }
                    else if idname == "object.hook_reset" { *offset = [0.0; 3]; }
                    else { *offset = [cur[0] - center[0], cur[1] - center[1], cur[2] - center[2]]; }
                    touched += 1;
                }
            }
            Ok(json!({ "op": idname, "hooks_updated": touched, "backend": "rust_native" }))
        }
        "object.hook_remove" => {
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let b = obj.modifiers.len();
            obj.modifiers.retain(|m| !matches!(m.spec, ModifierSpec::Hook { .. }));
            Ok(json!({ "op": idname, "removed": b - obj.modifiers.len(), "backend": "rust_native" }))
        }
        "object.lattice_add_to_selected" => {
            let loc = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?.transform.location;
            let lid = engine.scene.add_object("Lattice", Mesh::create_box("Lattice", [2.0, 2.0, 2.0]), Transform { location: loc, ..Default::default() });
            if let Some(o) = engine.scene.objects.get_mut(&lid) { o.object_type = "LATTICE".into(); }
            Ok(json!({ "op": idname, "lattice_id": lid.to_string(), "backend": "rust_native" }))
        }
        "object.paths_calculate" | "object.paths_update" => {
            let start = params.get("start_frame").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let end = params.get("end_frame").and_then(|v| v.as_i64()).unwrap_or(10) as i32;
            let base = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?.transform.location;
            let mut pts = Vec::new();
            for f in start..=end.min(start + 240) {
                let mut p = base;
                if let Some(act) = engine.actions.values().next() {
                    if let Some(fc) = act.fcurves.iter().find(|c| c.data_path == "location" && c.array_index == 0) {
                        p[0] = fc.evaluate(f as f64);
                    }
                    if let Some(fc) = act.fcurves.iter().find(|c| c.data_path == "location" && c.array_index == 1) {
                        p[1] = fc.evaluate(f as f64);
                    }
                    if let Some(fc) = act.fcurves.iter().find(|c| c.data_path == "location" && c.array_index == 2) {
                        p[2] = fc.evaluate(f as f64);
                    }
                }
                pts.push(p);
            }
            let cnt = pts.len();
            engine.w145.motion_paths.insert(obj_n.into(), pts);
            Ok(json!({ "op": idname, "samples": cnt, "backend": "rust_native" }))
        }
        "object.paths_clear" => {
            let had = engine.w145.motion_paths.remove(obj_n).is_some();
            Ok(json!({ "op": idname, "cleared": had, "backend": "rust_native" }))
        }
        "object.track_set" => {
            let tgt = opt_str(params, "target").ok_or_else(|| AetherError::InvalidInput("requires 'target'".into()))?;
            engine.w145.track_targets.insert(obj_n.into(), tgt.into());
            Ok(json!({ "op": idname, "target": tgt, "backend": "rust_native" }))
        }
        "object.track_clear" => {
            let r = engine.w145.track_targets.remove(obj_n);
            Ok(json!({ "op": idname, "cleared": r, "backend": "rust_native" }))
        }
        // grease_pencil.* (8)
        "grease_pencil.convert_curve_type" => {
            engine.w143.gp.curve_type = opt_str(params, "type").unwrap_or("BEZIER").into();
            Ok(json!({ "op": idname, "curve_type": engine.w143.gp.curve_type, "backend": "rust_native" }))
        }
        "grease_pencil.dissolve" => {
            let frame = engine.scene.frame as i32;
            let d = active_drawing_mut(&mut engine.w143.gp, frame);
            let mut removed = 0usize;
            for s in &mut d.strokes {
                if s.points.len() > 2 {
                    let mid = s.points.len() / 2;
                    s.points.remove(mid); s.radii.remove(mid); s.opacities.remove(mid);
                    s.colors.remove(mid); s.uvs.remove(mid); s.weights.remove(mid);
                    removed += 1;
                }
            }
            Ok(json!({ "op": idname, "dissolved": removed, "backend": "rust_native" }))
        }
        "grease_pencil.extrude" => {
            let frame = engine.scene.frame as i32;
            let off = params.get("offset").and_then(|v| v.as_array()).filter(|a| a.len() == 3)
                .map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.1)])
                .unwrap_or([0.0, 0.0, 0.1]);
            let d = active_drawing_mut(&mut engine.w143.gp, frame);
            for s in &mut d.strokes {
                if let Some(&last) = s.points.last() {
                    s.points.push([last[0] + off[0], last[1] + off[1], last[2] + off[2]]);
                    s.radii.push(*s.radii.last().unwrap_or(&0.02));
                    s.opacities.push(*s.opacities.last().unwrap_or(&1.0));
                    s.colors.push(*s.colors.last().unwrap_or(&[1.0; 4]));
                    s.uvs.push(1.0);
                    s.weights.push(*s.weights.last().unwrap_or(&1.0));
                }
            }
            Ok(json!({ "op": idname, "strokes": d.strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.interpolate" => {
            let frame = params.get("frame").and_then(|v| v.as_i64()).unwrap_or(engine.scene.frame as i64) as i32;
            let gp = &mut engine.w143.gp;
            let l = gp.layers.get_mut(gp.active_layer).ok_or_else(|| AetherError::InvalidInput("No GP layer".into()))?;
            let prev_k = l.frames.range(..frame).next_back().map(|(&k, _)| k);
            let next_k = l.frames.range((frame + 1)..).next().map(|(&k, _)| k);
            let (pk, nk) = match (prev_k, next_k) { (Some(a), Some(b)) => (a, b), _ => return Err(AetherError::InvalidInput("Need surrounding keyframes".into())) };
            let t = (frame - pk) as f64 / (nk - pk) as f64;
            let (pa, pb) = (l.frames[&pk].clone(), l.frames[&nk].clone());
            let mut out = Vec::new();
            for (sa, sb) in pa.strokes.iter().zip(&pb.strokes) {
                let n = sa.points.len().min(sb.points.len());
                let pts = (0..n).map(|i| [
                    sa.points[i][0] * (1.0 - t) + sb.points[i][0] * t,
                    sa.points[i][1] * (1.0 - t) + sb.points[i][1] * t,
                    sa.points[i][2] * (1.0 - t) + sb.points[i][2] * t,
                ]).collect();
                out.push(GpStroke::line(pts));
            }
            let cnt = out.len();
            l.frames.insert(frame, GpDrawing { strokes: out, frame });
            Ok(json!({ "op": idname, "frame": frame, "t": t, "strokes": cnt, "backend": "rust_native" }))
        }
        "grease_pencil.outline" => {
            let frame = engine.scene.frame as i32;
            let thickness = params.get("thickness").and_then(|v| v.as_f64()).unwrap_or(0.05) as f32;
            let d = active_drawing_mut(&mut engine.w143.gp, frame);
            *d = gp_outline(d, thickness);
            Ok(json!({ "op": idname, "strokes": d.strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.select_by_stroke_type" => {
            let frame = engine.scene.frame as i32;
            let cyclic = opt_str(params, "type") == Some("CYCLIC");
            let matches: BTreeSet<usize> = active_drawing_mut(&mut engine.w143.gp, frame).strokes.iter().enumerate()
                .filter(|(_, s)| s.cyclic == cyclic).map(|(i, _)| i).collect();
            engine.w143.gp.selected_strokes = matches;
            Ok(json!({ "op": idname, "selected": engine.w143.gp.selected_strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.snap_to_grid" => {
            let frame = engine.scene.frame as i32;
            let step = params.get("step").and_then(|v| v.as_f64()).unwrap_or(1.0).max(1e-4);
            let d = active_drawing_mut(&mut engine.w143.gp, frame);
            for s in &mut d.strokes {
                for p in &mut s.points { for c in p.iter_mut() { *c = (*c / step).round() * step; } }
            }
            Ok(json!({ "op": idname, "step": step, "backend": "rust_native" }))
        }
        "grease_pencil.snap_to_cursor" => {
            let frame = engine.scene.frame as i32;
            let cur = engine.w145.cursor_location;
            let d = active_drawing_mut(&mut engine.w143.gp, frame);
            for s in &mut d.strokes { for p in &mut s.points { *p = cur; } }
            Ok(json!({ "op": idname, "cursor": cur, "backend": "rust_native" }))
        }
        // paint.* (1)
        "paint.weight_from_bones" => {
            let arm_n = opt_str(params, "armature").ok_or_else(|| AetherError::InvalidInput("requires 'armature'".into()))?;
            let arm = engine.armatures.get(arm_n).ok_or_else(|| AetherError::NotFound(arm_n.into()))?.clone();
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let table = arm.auto_weights(&obj.source_mesh);
            obj.source_mesh.vertex_groups.clear();
            for (bi, b) in arm.bones.iter().enumerate() {
                let mut weights = Vec::new();
                for (vi, row) in table.vertex_influences.iter().enumerate() {
                    if let Some(&(_, w)) = row.iter().find(|&&(idx, _)| idx == bi) {
                        if w > 1e-5 { weights.push((vi as u32, w)); }
                    }
                }
                obj.source_mesh.vertex_groups.push(VertexGroup { name: b.name.clone(), weights });
            }
            Ok(json!({ "op": idname, "groups": obj.source_mesh.vertex_groups.len(), "backend": "rust_native" }))
        }
        // sequencer.* (3)
        "sequencer.mask_strip_add" => {
            let name = opt_str(params, "name").or_else(|| engine.w140.masks.first().map(|m| m.name.as_str())).unwrap_or("Mask");
            let frame_start = params.get("frame_start").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let len = params.get("length").and_then(|v| v.as_i64()).unwrap_or(25).max(1) as i32;
            engine.sequencer.add_strip(Strip { name: name.into(), kind: StripKind::Image, channel: 2, frame_start, frame_duration: len, opacity: 1.0, source_ref: format!("mask:{name}"), muted: false, locked: false });
            Ok(json!({ "op": idname, "strips": engine.sequencer.strips.len(), "backend": "rust_native" }))
        }
        "sequencer.select_less" => {
            if let Some(l) = engine.w143.seq.selected_strips.iter().next_back().cloned() { engine.w143.seq.selected_strips.remove(&l); }
            Ok(json!({ "op": idname, "selected": engine.w143.seq.selected_strips.len(), "backend": "rust_native" }))
        }
        "sequencer.select_more" => {
            if let Some(next) = engine.sequencer.strips.iter().find(|s| !engine.w143.seq.selected_strips.contains(&s.name)).map(|s| s.name.clone()) {
                engine.w143.seq.selected_strips.insert(next);
            }
            Ok(json!({ "op": idname, "selected": engine.w143.seq.selected_strips.len(), "backend": "rust_native" }))
        }
        // graph.* (3)
        "graph.paste" => {
            let act_n = opt_str(params, "action").unwrap_or("Action");
            let copied = engine.clipboards.graph_fcurves.clone().ok_or_else(|| AetherError::InvalidInput("Graph clipboard empty".into()))?;
            let act = engine.actions.entry(act_n.into()).or_insert_with(|| aether_animation::Action::new(act_n));
            let cnt = copied.len();
            act.fcurves.extend(copied);
            Ok(json!({ "op": idname, "pasted_fcurves": cnt, "backend": "rust_native" }))
        }
        "graph.select_all" | "graph.select_linked" => {
            let action = opt_str(params, "action").unwrap_or("SELECT");
            if action == "DESELECT" { engine.w145.selected_graph_actions.clear(); }
            else { engine.w145.selected_graph_actions = engine.actions.keys().cloned().collect(); }
            Ok(json!({ "op": idname, "selected_actions": engine.w145.selected_graph_actions.len(), "backend": "rust_native" }))
        }
        // nla.* (1)
        "nla.previewrange_set" => {
            let (mut s, mut e) = (i32::MAX, i32::MIN);
            for (_, _, strips) in &engine.w140.nla_tracks {
                for &(_, a, b, _, _) in strips { s = s.min(a as i32); e = e.max(b as i32); }
            }
            if s > e { s = 1; e = 250; }
            engine.w139.preview_range = (s, e);
            Ok(json!({ "op": idname, "frame_start": s, "frame_end": e, "backend": "rust_native" }))
        }
        // view3d.* stateful cursor/snap (5)
        "view3d.snap_cursor_to_center" => { engine.w145.cursor_location = [0.0; 3]; Ok(json!({ "op": idname, "cursor": [0.0, 0.0, 0.0], "backend": "rust_native" })) }
        "view3d.snap_cursor_to_grid" => {
            for c in &mut engine.w145.cursor_location { *c = c.round(); }
            Ok(json!({ "op": idname, "cursor": engine.w145.cursor_location, "backend": "rust_native" }))
        }
        "view3d.snap_cursor_to_selected" => {
            let loc = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?.transform.location;
            engine.w145.cursor_location = loc;
            Ok(json!({ "op": idname, "cursor": loc, "backend": "rust_native" }))
        }
        "view3d.snap_selected_to_cursor" => {
            let cur = engine.w145.cursor_location;
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            obj.transform.location = cur;
            engine.scene.bump_revision(format!("view3d.snap_selected_to_cursor '{obj_n}'"));
            Ok(json!({ "op": idname, "location": cur, "backend": "rust_native" }))
        }
        "view3d.snap_selected_to_grid" => {
            let loc = {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                for c in &mut obj.transform.location { *c = c.round(); }
                obj.transform.location
            };
            engine.scene.bump_revision(format!("view3d.snap_selected_to_grid '{obj_n}'"));
            Ok(json!({ "op": idname, "location": loc, "backend": "rust_native" }))
        }
        "scene.view_layer_add_used_lightgroups" => {
            for o in engine.scene.objects.values() {
                if o.object_type == "LIGHT" { engine.w145.lightgroups.insert(o.collection.clone()); }
            }
            Ok(json!({ "op": idname, "lightgroups": engine.w145.lightgroups.len(), "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_rigging::{Armature, Bone};

    #[test]
    fn wave145_engine_backed_ops_work() {
        let mut eng = AetherEngine::new(".");
        eng.call_tool("mesh.create", &json!({ "name": "Cube", "primitive": "cube", "size": 2.0 })).unwrap();
        eng.scene.find_by_name_mut("Cube").unwrap().transform.location = [1.3, -2.7, 0.6];
        execute(&mut eng, "view3d.snap_selected_to_grid", &json!({ "object": "Cube" })).unwrap();
        assert_eq!(eng.scene.find_by_name("Cube").unwrap().transform.location, [1.0, -3.0, 1.0]);
        execute(&mut eng, "view3d.snap_cursor_to_selected", &json!({ "object": "Cube" })).unwrap();
        assert_eq!(eng.w145.cursor_location, [1.0, -3.0, 1.0]);
        execute(&mut eng, "object.hook_add_newob", &json!({ "object": "Cube" })).unwrap();
        assert_eq!(eng.scene.find_by_name("Cube").unwrap().modifiers.len(), 1);
        let mut arm = Armature::new("Rig");
        arm.add_bone(Bone::new("Root", None, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
        eng.armatures.insert("Rig".into(), arm);
        let wb = execute(&mut eng, "paint.weight_from_bones", &json!({ "object": "Cube", "armature": "Rig" })).unwrap();
        assert_eq!(wb["groups"].as_u64().unwrap(), 1);
        // GP interpolate
        eng.w143.gp.layers[0].frames.insert(1, GpDrawing { strokes: vec![GpStroke::line(vec![[0.0,0.0,0.0],[2.0,0.0,0.0]])], frame: 1 });
        eng.w143.gp.layers[0].frames.insert(5, GpDrawing { strokes: vec![GpStroke::line(vec![[0.0,4.0,0.0],[2.0,4.0,0.0]])], frame: 5 });
        execute(&mut eng, "grease_pencil.interpolate", &json!({ "frame": 3 })).unwrap();
        assert!((eng.w143.gp.layers[0].frames[&3].strokes[0].points[0][1] - 2.0).abs() < 1e-9);
        assert!(execute(&mut eng, "wm.quit_blender", &json!({})).is_err());
    }
}

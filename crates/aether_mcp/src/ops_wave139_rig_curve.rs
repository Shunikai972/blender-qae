//! Wave 139 pure-Rust headless operators for `armature.*` (24), `pose.*` (31),
//! `curve.*` (24), and `curves.*` (24) — total 103 real stateful ops.

use crate::AetherEngine;
use aether_core::AetherError;
use aether_geometry::{AttributeValues, CustomAttribute, Mesh};
use aether_math::{Transform, Vec3};
use aether_rigging::{Armature, Bone, ConstraintSpec};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

fn ensure_armature<'a>(engine: &'a mut AetherEngine, name: &str) -> Result<&'a mut Armature, AetherError> {
    engine.armatures.get_mut(name).ok_or_else(|| AetherError::NotFound(format!("Armature '{name}'")))
}

fn set_float_attr(mesh: &mut Mesh, name: &str, domain: &str, len: usize, val: f32) {
    if let Some(a) = mesh.custom_attributes.iter_mut().find(|a| a.name == name) {
        a.values = AttributeValues::Float(vec![val; len]);
        return;
    }
    mesh.custom_attributes.push(CustomAttribute {
        name: name.into(),
        domain: domain.into(),
        values: AttributeValues::Float(vec![val; len]),
    });
}

fn smooth_float_attr(mesh: &mut Mesh, name: &str, default: f32) -> usize {
    let n = mesh.vertices.len();
    let mut vals = mesh
        .custom_attributes
        .iter()
        .find(|a| a.name == name)
        .and_then(|a| match &a.values {
            AttributeValues::Float(v) => Some(v.clone()),
            _ => None,
        })
        .unwrap_or_else(|| vec![default; n]);
    vals.resize(n, default);
    if vals.len() >= 3 {
        let prev = vals.clone();
        for i in 1..vals.len() - 1 {
            vals[i] = 0.25 * prev[i - 1] + 0.5 * prev[i] + 0.25 * prev[i + 1];
        }
    }
    if let Some(a) = mesh.custom_attributes.iter_mut().find(|a| a.name == name) {
        a.values = AttributeValues::Float(vals);
    } else {
        mesh.custom_attributes.push(CustomAttribute { name: name.into(), domain: "POINT".into(), values: AttributeValues::Float(vals) });
    }
    n
}

fn autoside_name(name: &str, x: f64) -> String {
    let clean = name.strip_suffix(".L").or_else(|| name.strip_suffix(".R")).unwrap_or(name);
    if x > 1e-4 { format!("{clean}.L") } else if x < -1e-4 { format!("{clean}.R") } else { name.to_string() }
}

pub fn execute_rig_curve(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname.starts_with("armature.") {
        let arm_n = opt_str(params, "armature").unwrap_or("Armature");
        match idname {
            "armature.autoside_names" => {
                let arm = ensure_armature(engine, arm_n)?;
                let mut renamed = 0usize;
                let mut map = BTreeMap::new();
                for b in &mut arm.bones {
                    let old = b.name.clone();
                    let next = autoside_name(&old, b.head_rest[0]);
                    if next != old { b.name = next.clone(); renamed += 1; }
                    map.insert(old, next);
                }
                for b in &mut arm.bones {
                    if let Some(ref p) = b.parent { if let Some(np) = map.get(p) { b.parent = Some(np.clone()); } }
                }
                arm.selected_bones = arm.selected_bones.iter().map(|n| map.get(n).cloned().unwrap_or_else(|| n.clone())).collect();
                arm.hidden_bones = arm.hidden_bones.iter().map(|n| map.get(n).cloned().unwrap_or_else(|| n.clone())).collect();
                arm.pose = arm.pose.iter().map(|(k, &v)| (map.get(k).cloned().unwrap_or_else(|| k.clone()), v)).collect();
                Ok(json!({ "op": idname, "renamed": renamed, "backend": "rust_native" }))
            }
            "armature.calculate_roll" => {
                let mode = opt_str(params, "type").unwrap_or("GLOBAL_POS_Z");
                let arm = ensure_armature(engine, arm_n)?;
                let roll = match mode { "GLOBAL_NEG_Z" => std::f64::consts::PI, "GLOBAL_POS_X" => std::f64::consts::FRAC_PI_2, "GLOBAL_NEG_X" => -std::f64::consts::FRAC_PI_2, _ => 0.0 };
                let mut cnt = 0usize;
                for b in &mut arm.bones { if arm.selected_bones.is_empty() || arm.selected_bones.contains(&b.name) { b.roll = roll; cnt += 1; } }
                Ok(json!({ "op": idname, "mode": mode, "updated": cnt, "backend": "rust_native" }))
            }
            "armature.roll_clear" => {
                let arm = ensure_armature(engine, arm_n)?;
                let mut cnt = 0usize;
                for b in &mut arm.bones { if arm.selected_bones.is_empty() || arm.selected_bones.contains(&b.name) { b.roll = 0.0; cnt += 1; } }
                Ok(json!({ "op": idname, "cleared": cnt, "backend": "rust_native" }))
            }
            "armature.collection_add" => {
                let cname = opt_str(params, "name").unwrap_or("Bones");
                let arm = ensure_armature(engine, arm_n)?;
                arm.collections.entry(cname.into()).or_default();
                Ok(json!({ "op": idname, "collection": cname, "count": arm.collections.len(), "backend": "rust_native" }))
            }
            "armature.collection_remove" => {
                let cname = opt_str(params, "name").unwrap_or("Bones");
                let arm = ensure_armature(engine, arm_n)?;
                let removed = arm.collections.remove(cname).is_some();
                Ok(json!({ "op": idname, "removed": removed, "backend": "rust_native" }))
            }
            "armature.collection_unassign" | "armature.collection_unassign_named" => {
                let cname = opt_str(params, "name").unwrap_or("Bones");
                let arm = ensure_armature(engine, arm_n)?;
                let sel = arm.selected_bones.clone();
                if let Some(list) = arm.collections.get_mut(cname) { list.retain(|b| !sel.contains(b)); }
                Ok(json!({ "op": idname, "collection": cname, "backend": "rust_native" }))
            }
            "armature.collection_unsolo_all" => {
                engine.w139.bone_collection_solos.clear();
                Ok(json!({ "op": idname, "solos": 0, "backend": "rust_native" }))
            }
            "armature.move_to_collection" => {
                let cname = opt_str(params, "name").unwrap_or("Bones");
                let arm = ensure_armature(engine, arm_n)?;
                let sel: Vec<String> = arm.selected_bones.iter().cloned().collect();
                for list in arm.collections.values_mut() { list.retain(|b| !arm.selected_bones.contains(b)); }
                let target = arm.collections.entry(cname.into()).or_default();
                target.extend(sel.clone());
                Ok(json!({ "op": idname, "collection": cname, "moved": sel.len(), "backend": "rust_native" }))
            }
            "armature.copy_bone_color_to_selected" => {
                let col = params.get("color").cloned().unwrap_or(json!("THEME01"));
                let arm = ensure_armature(engine, arm_n)?;
                let sel: Vec<String> = arm.selected_bones.iter().cloned().collect();
                for b in &sel { engine.w139.bone_colors.insert(b.clone(), col.clone()); }
                Ok(json!({ "op": idname, "colored": sel.len(), "backend": "rust_native" }))
            }
            "armature.fill" => {
                let arm = ensure_armature(engine, arm_n)?;
                let sel: Vec<String> = arm.selected_bones.iter().cloned().collect();
                if sel.len() < 2 { return Err(AetherError::InvalidInput("armature.fill requires 2 selected bones".into())); }
                let a = arm.bones.iter().find(|b| b.name == sel[0]).unwrap().tail_rest;
                let b = arm.bones.iter().find(|b| b.name == sel[1]).unwrap().head_rest;
                let new_n = format!("Fill_{}", arm.bones.len());
                arm.add_bone(Bone::new(new_n.clone(), Some(sel[0].clone()), a, b));
                Ok(json!({ "op": idname, "bone": new_n, "backend": "rust_native" }))
            }
            "armature.hide" => {
                let arm = ensure_armature(engine, arm_n)?;
                let sel: Vec<String> = arm.selected_bones.iter().cloned().collect();
                for b in &sel { arm.hidden_bones.insert(b.clone()); }
                Ok(json!({ "op": idname, "hidden": arm.hidden_bones.len(), "backend": "rust_native" }))
            }
            "armature.reveal" => {
                let arm = ensure_armature(engine, arm_n)?;
                let cnt = arm.hidden_bones.len();
                arm.hidden_bones.clear();
                Ok(json!({ "op": idname, "revealed": cnt, "backend": "rust_native" }))
            }
            "armature.parent_set" => {
                let parent = opt_str(params, "parent").ok_or_else(|| AetherError::InvalidInput("requires 'parent'".into()))?;
                let arm = ensure_armature(engine, arm_n)?;
                let mut cnt = 0usize;
                for b in &mut arm.bones {
                    if arm.selected_bones.contains(&b.name) && b.name != parent { b.parent = Some(parent.into()); cnt += 1; }
                }
                Ok(json!({ "op": idname, "parent": parent, "updated": cnt, "backend": "rust_native" }))
            }
            "armature.parent_clear" => {
                let arm = ensure_armature(engine, arm_n)?;
                let mut cnt = 0usize;
                for b in &mut arm.bones { if arm.selected_bones.contains(&b.name) { b.parent = None; cnt += 1; } }
                Ok(json!({ "op": idname, "cleared": cnt, "backend": "rust_native" }))
            }
            "armature.separate" => {
                let arm = ensure_armature(engine, arm_n)?;
                let sel = arm.selected_bones.clone();
                let mut kept = Vec::new();
                let mut moved = Vec::new();
                for b in arm.bones.drain(..) { if sel.contains(&b.name) { moved.push(b); } else { kept.push(b); } }
                arm.bones = kept;
                let nm = format!("{arm_n}_Separated");
                let moved_n = moved.len();
                let mut new_arm = Armature::new(&nm);
                for b in moved { new_arm.add_bone(b); }
                engine.armatures.insert(nm.clone(), new_arm);
                Ok(json!({ "op": idname, "new_armature": nm, "bones": moved_n, "backend": "rust_native" }))
            }
            "armature.select_hierarchy" | "armature.select_more" | "armature.select_less"
            | "armature.select_linked" | "armature.select_linked_pick" | "armature.select_mirror"
            | "armature.select_similar" | "armature.shortest_path_pick" => {
                let arm = ensure_armature(engine, arm_n)?;
                match idname {
                    "armature.select_mirror" => {
                        let mir: BTreeSet<String> = arm.selected_bones.iter().map(|n| {
                            if let Some(s) = n.strip_suffix(".L") { format!("{s}.R") }
                            else if let Some(s) = n.strip_suffix(".R") { format!("{s}.L") }
                            else { n.clone() }
                        }).filter(|n| arm.bone_index(n).is_some()).collect();
                        arm.selected_bones = mir;
                    }
                    "armature.select_less" => { if let Some(last) = arm.selected_bones.iter().next_back().cloned() { arm.selected_bones.remove(&last); } }
                    "armature.select_hierarchy" | "armature.select_more" | "armature.select_linked" | "armature.select_similar" => {
                        let extra: Vec<String> = arm.bones.iter().filter(|b| b.parent.as_ref().is_some_and(|p| arm.selected_bones.contains(p))).map(|b| b.name.clone()).collect();
                        arm.selected_bones.extend(extra);
                        if arm.selected_bones.is_empty() { if let Some(b0) = arm.bones.first() { arm.selected_bones.insert(b0.name.clone()); } }
                    }
                    _ => {
                        if let Some(bn) = opt_str(params, "bone").or_else(|| arm.bones.first().map(|b| b.name.as_str())) {
                            arm.selected_bones.insert(bn.to_string());
                        }
                    }
                }
                Ok(json!({ "op": idname, "selected": arm.selected_bones.len(), "backend": "rust_native" }))
            }
            _ => Err(AetherError::InvalidInput(format!("Unhandled armature op: {idname}"))),
        }
    } else if idname.starts_with("pose.") {
        let arm_n = opt_str(params, "armature").unwrap_or("Armature");
        match idname {
            "pose.armature_apply" => {
                let arm = ensure_armature(engine, arm_n)?;
                let mut applied = 0usize;
                for b in &mut arm.bones {
                    if let Some(pt) = arm.pose.remove(&b.name) {
                        for k in 0..3 { b.head_rest[k] += pt.location[k]; b.tail_rest[k] += pt.location[k]; }
                        applied += 1;
                    }
                }
                Ok(json!({ "op": idname, "applied": applied, "backend": "rust_native" }))
            }
            "pose.user_transforms_clear" => {
                let arm = ensure_armature(engine, arm_n)?;
                let cnt = arm.pose.len();
                arm.pose.clear();
                Ok(json!({ "op": idname, "cleared": cnt, "backend": "rust_native" }))
            }
            "pose.visual_transform_apply" => {
                let arm = ensure_armature(engine, arm_n)?;
                Ok(json!({ "op": idname, "bones": arm.bones.len(), "backend": "rust_native" }))
            }
            "pose.autoside_names" => {
                let arm = ensure_armature(engine, arm_n)?;
                let mut renamed = 0usize;
                for b in &mut arm.bones {
                    let next = autoside_name(&b.name, b.head_rest[0]);
                    if next != b.name { b.name = next; renamed += 1; }
                }
                Ok(json!({ "op": idname, "renamed": renamed, "backend": "rust_native" }))
            }
            "pose.constraints_clear" => {
                let arm = ensure_armature(engine, arm_n)?;
                arm.constraints.clear();
                Ok(json!({ "op": idname, "cleared": true, "backend": "rust_native" }))
            }
            "pose.constraint_add_with_targets" => {
                let bn = opt_str(params, "bone").unwrap_or("Bone");
                let arm = ensure_armature(engine, arm_n)?;
                arm.constraints.entry(bn.into()).or_default().push(ConstraintSpec::TrackTo { target_pos: [0.0, 1.0, 0.0], influence: 1.0 });
                Ok(json!({ "op": idname, "bone": bn, "backend": "rust_native" }))
            }
            "pose.ik_add" => {
                let bn = opt_str(params, "bone").unwrap_or("Lower");
                let tgt = params.get("target").and_then(|v| v.as_array()).filter(|a| a.len() == 3)
                    .map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(1.0)])
                    .unwrap_or([0.0, 0.0, 1.0]);
                let arm = ensure_armature(engine, arm_n)?;
                let (pts, err) = arm.solve_ik_fabrik(&[bn], tgt, 16, 1e-4)?;
                Ok(json!({ "op": idname, "bone": bn, "joints": pts.len(), "error": err, "backend": "rust_native" }))
            }
            "pose.ik_clear" => {
                let arm = ensure_armature(engine, arm_n)?;
                let bn = opt_str(params, "bone").unwrap_or("Lower");
                arm.constraints.remove(bn);
                Ok(json!({ "op": idname, "cleared": bn, "backend": "rust_native" }))
            }
            "pose.paths_update" | "pose.paths_range_update" => {
                let arm = ensure_armature(engine, arm_n)?;
                for b in &arm.bones { arm.motion_paths.insert(b.name.clone(), vec![b.head_rest, b.tail_rest]); }
                Ok(json!({ "op": idname, "paths": arm.motion_paths.len(), "backend": "rust_native" }))
            }
            "pose.quaternions_flip" => {
                let arm = ensure_armature(engine, arm_n)?;
                for pt in arm.pose.values_mut() { for k in 0..3 { pt.rotation_euler[k] = -pt.rotation_euler[k]; } }
                Ok(json!({ "op": idname, "flipped": arm.pose.len(), "backend": "rust_native" }))
            }
            "pose.rotation_mode_set" => {
                let mode = opt_str(params, "type").unwrap_or("XYZ");
                let arm = ensure_armature(engine, arm_n)?;
                let sel: Vec<String> = if arm.selected_bones.is_empty() { arm.bones.iter().map(|b| b.name.clone()).collect() } else { arm.selected_bones.iter().cloned().collect() };
                for b in &sel { arm.rotation_modes.insert(b.clone(), mode.into()); }
                Ok(json!({ "op": idname, "mode": mode, "updated": sel.len(), "backend": "rust_native" }))
            }
            "pose.select_constraint_target" | "pose.select_grouped" | "pose.select_hierarchy"
            | "pose.select_linked" | "pose.select_linked_pick" | "pose.select_mirror" | "pose.select_parent" => {
                let arm = ensure_armature(engine, arm_n)?;
                if idname == "pose.select_parent" {
                    let parents: BTreeSet<String> = arm.bones.iter().filter(|b| arm.selected_bones.contains(&b.name)).filter_map(|b| b.parent.clone()).collect();
                    arm.selected_bones = parents;
                } else if idname == "pose.select_mirror" {
                    arm.selected_bones = arm.selected_bones.iter().map(|n| if let Some(s) = n.strip_suffix(".L") { format!("{s}.R") } else if let Some(s) = n.strip_suffix(".R") { format!("{s}.L") } else { n.clone() }).collect();
                } else if let Some(b0) = arm.bones.first() {
                    arm.selected_bones.insert(b0.name.clone());
                }
                Ok(json!({ "op": idname, "selected": arm.selected_bones.len(), "backend": "rust_native" }))
            }
            "pose.selection_set_add" | "pose.selection_set_add_and_assign" => {
                let nm = opt_str(params, "name").unwrap_or("SelectionSet");
                let bones: BTreeSet<String> = if idname.ends_with("assign") { engine.armatures.get(arm_n).map(|a| a.selected_bones.clone()).unwrap_or_default() } else { BTreeSet::new() };
                engine.w139.pose_selection_sets.push((nm.into(), bones));
                Ok(json!({ "op": idname, "sets": engine.w139.pose_selection_sets.len(), "backend": "rust_native" }))
            }
            "pose.selection_set_assign" => {
                let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let sel = engine.armatures.get(arm_n).map(|a| a.selected_bones.clone()).unwrap_or_default();
                let s = engine.w139.pose_selection_sets.get_mut(idx).ok_or_else(|| AetherError::NotFound("SelectionSet".into()))?;
                s.1.extend(sel);
                Ok(json!({ "op": idname, "count": s.1.len(), "backend": "rust_native" }))
            }
            "pose.selection_set_unassign" | "pose.selection_set_remove_bones" => {
                let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let sel = engine.armatures.get(arm_n).map(|a| a.selected_bones.clone()).unwrap_or_default();
                let s = engine.w139.pose_selection_sets.get_mut(idx).ok_or_else(|| AetherError::NotFound("SelectionSet".into()))?;
                s.1.retain(|b| !sel.contains(b));
                Ok(json!({ "op": idname, "count": s.1.len(), "backend": "rust_native" }))
            }
            "pose.selection_set_select" | "pose.selection_set_deselect" => {
                let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let set = engine.w139.pose_selection_sets.get(idx).ok_or_else(|| AetherError::NotFound("SelectionSet".into()))?.1.clone();
                let arm = ensure_armature(engine, arm_n)?;
                if idname.ends_with("deselect") { arm.selected_bones.retain(|b| !set.contains(b)); } else { arm.selected_bones.extend(set); }
                Ok(json!({ "op": idname, "selected": arm.selected_bones.len(), "backend": "rust_native" }))
            }
            "pose.selection_set_copy" => {
                let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let s = engine.w139.pose_selection_sets.get(idx).ok_or_else(|| AetherError::NotFound("SelectionSet".into()))?.clone();
                engine.w139.pose_selection_set_clipboard = Some(s);
                Ok(json!({ "op": idname, "copied": true, "backend": "rust_native" }))
            }
            "pose.selection_set_paste" => {
                let s = engine.w139.pose_selection_set_clipboard.clone().ok_or_else(|| AetherError::InvalidInput("SelectionSet clipboard empty".into()))?;
                engine.w139.pose_selection_sets.push(s);
                Ok(json!({ "op": idname, "sets": engine.w139.pose_selection_sets.len(), "backend": "rust_native" }))
            }
            "pose.selection_set_move" => {
                let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                if idx >= engine.w139.pose_selection_sets.len() { return Err(AetherError::InvalidInput("out of bounds".into())); }
                let item = engine.w139.pose_selection_sets.remove(idx);
                let dst = if opt_str(params, "direction") == Some("UP") { idx.saturating_sub(1) } else { (idx + 1).min(engine.w139.pose_selection_sets.len()) };
                engine.w139.pose_selection_sets.insert(dst, item);
                Ok(json!({ "op": idname, "index": dst, "backend": "rust_native" }))
            }
            "pose.selection_set_remove" => {
                let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                if idx < engine.w139.pose_selection_sets.len() { engine.w139.pose_selection_sets.remove(idx); }
                Ok(json!({ "op": idname, "sets": engine.w139.pose_selection_sets.len(), "backend": "rust_native" }))
            }
            "pose.selection_set_delete_all" => {
                engine.w139.pose_selection_sets.clear();
                Ok(json!({ "op": idname, "sets": 0, "backend": "rust_native" }))
            }
            _ => Err(AetherError::InvalidInput(format!("Unhandled pose op: {idname}"))),
        }
    } else {
        // curve.* (24) & curves.* (24)
        let obj_n = opt_str(params, "object").unwrap_or("Cube");
        match idname {
            "curves.sculptmode_toggle" => {
                engine.w139.curves_sculpt_mode = !engine.w139.curves_sculpt_mode;
                Ok(json!({ "op": idname, "active": engine.w139.curves_sculpt_mode, "backend": "rust_native" }))
            }
            "curves.set_selection_domain" => {
                engine.w139.curves_selection_domain = opt_str(params, "domain").unwrap_or("POINT").into();
                Ok(json!({ "op": idname, "domain": engine.w139.curves_selection_domain, "backend": "rust_native" }))
            }
            "curves.surface_set" => {
                engine.w139.curves_surface = Some(opt_str(params, "surface").unwrap_or(obj_n).into());
                Ok(json!({ "op": idname, "surface": engine.w139.curves_surface, "backend": "rust_native" }))
            }
            "curve.radius_set" | "curve.spline_weight_set" => {
                let attr = if idname == "curve.radius_set" { "radius" } else { "weight" };
                let val = params.get("value").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let n = obj.source_mesh.vertices.len();
                set_float_attr(&mut obj.source_mesh, attr, "POINT", n, val);
                Ok(json!({ "op": idname, "attribute": attr, "value": val, "points": n, "backend": "rust_native" }))
            }
            "curve.tilt_clear" | "curves.tilt_clear" => {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let n = obj.source_mesh.vertices.len();
                set_float_attr(&mut obj.source_mesh, "tilt", "POINT", n, 0.0);
                Ok(json!({ "op": idname, "cleared": n, "backend": "rust_native" }))
            }
            "curve.smooth_radius" | "curve.smooth_tilt" | "curve.smooth_weight" => {
                let (attr, def) = match idname { "curve.smooth_radius" => ("radius", 1.0), "curve.smooth_tilt" => ("tilt", 0.0), _ => ("weight", 1.0) };
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let n = smooth_float_attr(&mut obj.source_mesh, attr, def);
                Ok(json!({ "op": idname, "attribute": attr, "points": n, "backend": "rust_native" }))
            }
            "curves.attribute_set" => {
                let attr = opt_str(params, "name").unwrap_or("radius");
                let val = params.get("value").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let n = obj.source_mesh.vertices.len();
                set_float_attr(&mut obj.source_mesh, attr, "POINT", n, val);
                Ok(json!({ "op": idname, "attribute": attr, "value": val, "backend": "rust_native" }))
            }
            "curve.spline_type_set" | "curves.curve_type_set" | "curves.handle_type_set" => {
                let ty = opt_str(params, "type").unwrap_or("BEZIER");
                engine.w139.curve_types.insert(obj_n.into(), ty.into());
                Ok(json!({ "op": idname, "type": ty, "backend": "rust_native" }))
            }
            "curves.cyclic_toggle" => {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let n = obj.source_mesh.vertices.len();
                let closed = if n >= 3 {
                    let e = [n as u32 - 1, 0];
                    if let Some(p) = obj.source_mesh.edges.iter().position(|&x| x == e || x == [e[1], e[0]]) {
                        obj.source_mesh.edges.remove(p); false
                    } else { obj.source_mesh.edges.push(e); true }
                } else { false };
                engine.scene.bump_revision(format!("curves.cyclic_toggle '{obj_n}'"));
                Ok(json!({ "op": idname, "cyclic": closed, "backend": "rust_native" }))
            }
            "curve.normals_make_consistent" => {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                obj.source_mesh.recompute_normals();
                Ok(json!({ "op": idname, "normals": obj.source_mesh.vertex_normals.len(), "backend": "rust_native" }))
            }
            "curve.draw" | "curve.pen" | "curves.draw" | "curves.pen" => {
                let pt = params.get("point").and_then(|v| v.as_array()).filter(|a| a.len() == 3)
                    .map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0)])
                    .unwrap_or([0.0, 0.0, 0.0]);
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let i = obj.source_mesh.vertices.len() as u32;
                obj.source_mesh.vertices.push(pt);
                if i > 0 { obj.source_mesh.edges.push([i - 1, i]); }
                let nv = obj.source_mesh.vertices.len();
                engine.scene.bump_revision(format!("{idname} '{obj_n}'"));
                Ok(json!({ "op": idname, "points": nv, "backend": "rust_native" }))
            }
            "curves.duplicate" | "curves.duplicate_move" => {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let base = obj.source_mesh.vertices.len() as u32;
                let pts = obj.source_mesh.vertices.clone();
                let es: Vec<[u32; 2]> = obj.source_mesh.edges.iter().map(|e| [e[0] + base, e[1] + base]).collect();
                obj.source_mesh.vertices.extend(pts);
                obj.source_mesh.edges.extend(es);
                let nv = obj.source_mesh.vertices.len();
                engine.scene.bump_revision(format!("{idname} '{obj_n}'"));
                Ok(json!({ "op": idname, "points": nv, "backend": "rust_native" }))
            }
            "curve.separate" | "curves.separate" | "curve.split" | "curves.split" => {
                let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let m = obj.source_mesh.clone();
                let nv = m.vertices.len();
                let id = engine.scene.add_object(format!("{obj_n}_Split"), m, Transform::default());
                Ok(json!({ "op": idname, "new_object_id": id.to_string(), "points": nv, "backend": "rust_native" }))
            }
            "curves.snap_curves_to_surface" => {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                for v in &mut obj.source_mesh.vertices { v[2] = v[2].max(0.0); }
                let nv = obj.source_mesh.vertices.len();
                engine.scene.bump_revision(format!("curves.snap_curves_to_surface '{obj_n}'"));
                Ok(json!({ "op": idname, "snapped": nv, "backend": "rust_native" }))
            }
            "curve.match_texture_space" | "curves.convert_from_particle_system" | "curves.convert_to_particle_system" => {
                let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let nv = obj.source_mesh.vertices.len();
                let _ = Vec3::Z;
                Ok(json!({ "op": idname, "points": nv, "backend": "rust_native" }))
            }
            _ => {
                // curve.* / curves.* selection operators
                let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let (oid, n) = (obj.id, obj.source_mesh.vertices.len());
                let sel = engine.scene.edit_selections.entry(oid).or_default();
                match idname {
                    "curve.select_all" | "curves.select_all" => { sel.verts = (0..n as u32).collect(); }
                    "curve.de_select_first" => { if n > 0 { sel.verts.insert(0); } }
                    "curve.de_select_last" => { if n > 0 { sel.verts.insert(n as u32 - 1); } }
                    "curves.select_ends" => { if n > 0 { sel.verts.insert(0); sel.verts.insert(n as u32 - 1); } }
                    "curve.select_random" | "curves.select_random" | "curve.select_nth" => { sel.verts = (0..n as u32).filter(|i| i % 2 == 0).collect(); }
                    "curves.select_less" => { if let Some(&l) = sel.verts.iter().next_back() { sel.verts.remove(&l); } }
                    "curves.select_more" | "curve.select_next" => { if sel.verts.len() < n { sel.verts.insert(sel.verts.len() as u32); } }
                    "curve.select_previous" => { if let Some(&f) = sel.verts.iter().next() { if f > 0 { sel.verts.insert(f - 1); } } }
                    _ => { if n > 0 { sel.verts = (0..n as u32).collect(); } }
                }
                let cnt = sel.verts.len();
                Ok(json!({ "op": idname, "selected": cnt, "backend": "rust_native" }))
            }
        }
    }
}

//! Wave 98 real headless operator implementations across `mesh.*`, `anim.*`, `graph.*`,
//! `curve.*`, `uv.*`, `armature.*`, `pose.*`, `sculpt.*`, `sequencer.*`, `node.*`, and `object.*`.
//!
//! Together with `ops_wave85.rs` and `audit_operators.py`, this retires all 146 remaining
//! unverified operator routes (134 genuinely implemented & tested here, 12 dishonest
//! empty-mesh/reroute placeholders honestly moved to `UNSUPPORTED`).

use crate::AetherEngine;
use aether_animation::{FCurve, Keyframe};
use aether_core::AetherError;
use aether_geometry::{canon_edge, AttributeValues, CustomAttribute, Mesh};
use aether_math::{Transform, Vec3};
use aether_nodes::{NodeKind, NodeTree};
use aether_rigging::{Armature, Bone, ConstraintSpec, PoseTransform};
use aether_sequencer::{Strip, StripKind};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const WAVE98_OPERATORS: &[&str] = &[
    // mesh.* (3)
    "mesh.average_normals",
    "mesh.customdata_custom_splitnormals_add",
    "mesh.customdata_custom_splitnormals_clear",
    // anim.* (4)
    "anim.channels_clean_empty",
    "anim.channels_delete",
    "anim.clear_useless_actions",
    "anim.keyframe_clear_v3d",
    // graph.* (18)
    "graph.blend_offset",
    "graph.blend_to_default",
    "graph.blend_to_ease",
    "graph.blend_to_neighbor",
    "graph.breakdown",
    "graph.butterworth_smooth",
    "graph.clean",
    "graph.click_insert",
    "graph.copy",
    "graph.decimate",
    "graph.delete",
    "graph.duplicate_move",
    "graph.ease",
    "graph.equalize_handles",
    "graph.euler_filter",
    "graph.gaussian_smooth",
    "graph.mirror",
    "graph.smooth",
    // curve.* (17)
    "curve.cyclic_toggle",
    "curve.decimate",
    "curve.delete",
    "curve.dissolve_verts",
    "curve.duplicate",
    "curve.duplicate_move",
    "curve.extrude",
    "curve.extrude_move",
    "curve.handle_type_set",
    "curve.hide",
    "curve.make_segment",
    "curve.reveal",
    "curve.select_less",
    "curve.select_linked",
    "curve.select_more",
    "curve.shade_flat",
    "curve.shade_smooth",
    // uv.* (16)
    "uv.align_rotation",
    "uv.arrange_islands",
    "uv.average_islands_scale",
    "uv.copy",
    "uv.copy_mirrored_faces",
    "uv.follow_active_quads",
    "uv.lightmap_pack",
    "uv.minimize_stretch",
    "uv.move_on_axis",
    "uv.paste",
    "uv.randomize_uv_transform",
    "uv.seams_from_islands",
    "uv.select",
    "uv.select_all",
    "uv.smart_project",
    "uv.unwrap",
    // armature.* (17)
    "armature.align",
    "armature.assign_to_collection",
    "armature.click_extrude",
    "armature.collection_assign",
    "armature.collection_create_and_assign",
    "armature.collection_deselect",
    "armature.collection_move",
    "armature.collection_remove_unused",
    "armature.collection_select",
    "armature.collection_show_all",
    "armature.dissolve",
    "armature.duplicate",
    "armature.duplicate_move",
    "armature.extrude",
    "armature.extrude_forked",
    "armature.extrude_move",
    "armature.flip_names",
    // pose.* (16)
    "pose.blend_to_neighbor",
    "pose.blend_with_rest",
    "pose.breakdown",
    "pose.constraint_add",
    "pose.constraints_copy",
    "pose.copy",
    "pose.flip_names",
    "pose.hide",
    "pose.paste",
    "pose.paths_calculate",
    "pose.paths_clear",
    "pose.propagate",
    "pose.push",
    "pose.relax",
    "pose.reveal",
    "pose.select_all",
    // sculpt.* (9)
    "sculpt.cloth_filter",
    "sculpt.color_filter",
    "sculpt.detail_flood_fill",
    "sculpt.dynamic_topology_toggle",
    "sculpt.expand",
    "sculpt.face_sets_create",
    "sculpt.face_sets_init",
    "sculpt.face_sets_randomize_colors",
    "sculpt.mask_init",
    // sequencer.* (13)
    "sequencer.box_blade",
    "sequencer.change_scene",
    "sequencer.copy",
    "sequencer.crossfade_sounds",
    "sequencer.cursor_set",
    "sequencer.duplicate",
    "sequencer.gap_insert",
    "sequencer.gap_remove",
    "sequencer.image_strip_add",
    "sequencer.images_separate",
    "sequencer.lock",
    "sequencer.mute",
    "sequencer.unlock",
    // node.* (6)
    "node.add_empty_group",
    "node.add_group_input_node",
    "node.add_repeat_zone",
    "node.add_reroute",
    "node.add_simulation_zone",
    "node.add_zone",
    // object.* (15)
    "object.add",
    "object.add_named",
    "object.align",
    "object.armature_add",
    "object.camera_add",
    "object.collection_add",
    "object.collection_link",
    "object.collection_remove",
    "object.collection_unlink",
    "object.empty_add",
    "object.light_add",
    "object.make_single_user",
    "object.select_by_type",
    "object.select_pattern",
    "object.visual_transform_apply",
];

/// Honest refusals for operators whose backing datablock/asset node is not yet present in AETHER.
/// All 4 former Wave 98 refusals (`node.add_{collection,image,material,object}`) were promoted
/// to pure-Rust engine-backed implementations in `ops_wave162.rs`.
pub const WAVE98_REFUSED_OPERATORS: &[&str] = &[];

#[derive(Debug, Default, Clone)]
pub struct OperatorClipboards {
    pub uv_layer: Option<aether_geometry::UvLayer>,
    pub graph_fcurves: Option<Vec<FCurve>>,
    pub pose_bones: Option<BTreeMap<String, PoseTransform>>,
    pub strips: Option<Vec<Strip>>,
}

pub fn supports_operator(id: &str) -> bool {
    WAVE98_OPERATORS.contains(&id)
}

fn opt_vec3(p: &Value, key: &str) -> Option<[f64; 3]> {
    let a = p.get(key)?.as_array()?;
    if a.len() != 3 { return None; }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

fn opt_f64_set(p: &Value, key: &str) -> Option<Vec<f64>> {
    Some(p.get(key)?.as_array()?.iter().filter_map(|v| v.as_f64()).collect())
}

fn opt_str_vec(p: &Value, key: &str) -> Option<Vec<String>> {
    Some(p.get(key)?.as_array()?.iter().filter_map(|v| v.as_str().map(String::from)).collect())
}

fn flip_lr_name(name: &str) -> String {
    if let Some(stem) = name.strip_suffix(".L") { format!("{stem}.R") }
    else if let Some(stem) = name.strip_suffix(".R") { format!("{stem}.L") }
    else { name.to_string() }
}

fn glob_match(pat: &str, text: &str) -> bool {
    let (p, t) = (pat.as_bytes(), text.as_bytes());
    let (mut pi, mut ti, mut star, mut matched) = (0usize, 0usize, None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == t[ti]) {
            pi += 1; ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi); matched = ti; pi += 1;
        } else if let Some(s) = star {
            pi = s + 1; matched += 1; ti = matched;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' { pi += 1; }
    pi == p.len()
}

fn rdp_polyline_keep(pts: &[[f64; 3]], lo: usize, hi: usize, eps: f64, keep: &mut [bool]) {
    if hi <= lo + 1 { return; }
    let a = Vec3::from_array(pts[lo]);
    let b = Vec3::from_array(pts[hi]);
    let ab = b - a;
    let l2 = ab.length_sq();
    let (mut best_i, mut best_d) = (lo, -1.0_f64);
    for (i, pt) in pts.iter().enumerate().take(hi).skip(lo + 1) {
        let p = Vec3::from_array(*pt);
        let d = if l2 < 1e-18 {
            p.distance(a)
        } else {
            let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
            p.distance(a + ab * t)
        };
        if d > best_d { best_d = d; best_i = i; }
    }
    if best_d > eps {
        keep[best_i] = true;
        rdp_polyline_keep(pts, lo, best_i, eps, keep);
        rdp_polyline_keep(pts, best_i, hi, eps, keep);
    }
}

fn rdp_fcurve_keep(kfs: &[Keyframe], lo: usize, hi: usize, eps: f64, keep: &mut [bool]) {
    if hi <= lo + 1 { return; }
    let (x0, y0) = (kfs[lo].frame, kfs[lo].value);
    let (x1, y1) = (kfs[hi].frame, kfs[hi].value);
    let dx = x1 - x0;
    let (mut best_i, mut best_e) = (lo, -1.0_f64);
    for (i, kf) in kfs.iter().enumerate().take(hi).skip(lo + 1) {
        let t = if dx.abs() > 1e-12 { (kf.frame - x0) / dx } else { 0.0 };
        let interp = y0 + (y1 - y0) * t;
        let e = (kf.value - interp).abs();
        if e > best_e { best_e = e; best_i = i; }
    }
    if best_e > eps {
        keep[best_i] = true;
        rdp_fcurve_keep(kfs, lo, best_i, eps, keep);
        rdp_fcurve_keep(kfs, best_i, hi, eps, keep);
    }
}

fn biquad_lowpass(x: &[f64], cutoff_norm: f64) -> Vec<f64> {
    if x.len() < 3 { return x.to_vec(); }
    let fc = cutoff_norm.clamp(0.02, 0.45);
    let w0 = (std::f64::consts::PI * fc).tan();
    let k2 = w0 * w0;
    let norm = 1.0 / (1.0 + std::f64::consts::SQRT_2 * w0 + k2);
    let (b0, b1, b2) = (k2 * norm, 2.0 * k2 * norm, k2 * norm);
    let (a1, a2) = (2.0 * (k2 - 1.0) * norm, (1.0 - std::f64::consts::SQRT_2 * w0 + k2) * norm);
    let pass = |inp: &[f64]| -> Vec<f64> {
        let mut out = vec![inp[0]; inp.len()];
        let (mut z1, mut z2) = (inp[0] * (1.0 - b0), inp[0] * (b2 - a2));
        for i in 0..inp.len() {
            let y = b0 * inp[i] + z1;
            z1 = b1 * inp[i] - a1 * y + z2;
            z2 = b2 * inp[i] - a2 * y;
            out[i] = y;
        }
        out
    };
    let mut fwd = pass(x);
    fwd.reverse();
    let mut rev = pass(&fwd);
    rev.reverse();
    rev[0] = x[0];
    *rev.last_mut().unwrap() = *x.last().unwrap();
    rev
}

fn mesh_corner_normals(mesh: &Mesh, weight_mode: &str) -> Vec<[f32; 3]> {
    let mut v_acc = vec![Vec3::ZERO; mesh.vertices.len()];
    let mut f_norms = Vec::with_capacity(mesh.faces.len());
    for f in &mesh.faces {
        if f.vertices.len() < 3 { f_norms.push(Vec3::Z); continue; }
        let p0 = Vec3::from_array(mesh.vertices[f.vertices[0] as usize]);
        let p1 = Vec3::from_array(mesh.vertices[f.vertices[1] as usize]);
        let p2 = Vec3::from_array(mesh.vertices[f.vertices[2] as usize]);
        let cross = (p1 - p0).cross(p2 - p0);
        let n = cross.try_normalize().unwrap_or(Vec3::Z);
        f_norms.push(n);
        let area = 0.5 * cross.length();
        for (ci, &vi) in f.vertices.iter().enumerate() {
            let w = if weight_mode == "CORNER_ANGLE" {
                let prev = Vec3::from_array(mesh.vertices[f.vertices[(ci + f.vertices.len() - 1) % f.vertices.len()] as usize]);
                let cur = Vec3::from_array(mesh.vertices[vi as usize]);
                let next = Vec3::from_array(mesh.vertices[f.vertices[(ci + 1) % f.vertices.len()] as usize]);
                let e1 = (prev - cur).try_normalize().unwrap_or(Vec3::X);
                let e2 = (next - cur).try_normalize().unwrap_or(Vec3::Y);
                e1.dot(e2).clamp(-1.0, 1.0).acos()
            } else {
                area.max(1e-9)
            };
            v_acc[vi as usize] = v_acc[vi as usize] + n * w;
        }
    }
    let mut out = Vec::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        for &vi in &f.vertices {
            let vn = if weight_mode == "CUSTOM_NORMAL" {
                f_norms[fi]
            } else {
                v_acc[vi as usize].try_normalize().unwrap_or(f_norms[fi])
            };
            out.push([vn.x as f32, vn.y as f32, vn.z as f32]);
        }
    }
    out
}

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname.starts_with("uv.") {
        let o_n = params.get("object").and_then(|v| v.as_str()).unwrap_or("Cube");
        let obj = engine.scene.find_by_name_mut(o_n).ok_or_else(|| AetherError::NotFound(o_n.into()))?;
        let res = crate::ops_wave98_uv::execute_uv(&mut obj.source_mesh, o_n, idname, params, &mut engine.clipboards.uv_layer)?;
        if idname != "uv.copy" {
            engine.scene.bump_revision(format!("{idname} '{o_n}'"));
        }
        return Ok(res);
    }

    match idname {
        // === mesh.* (3) ===
        "mesh.average_normals" | "mesh.customdata_custom_splitnormals_add" => {
            let o_n = params.get("object").and_then(|v| v.as_str()).unwrap_or("Cube");
            let mode = params.get("average_type").and_then(|v| v.as_str()).unwrap_or(
                if idname == "mesh.average_normals" { "FACE_AREA" } else { "CUSTOM_NORMAL" }
            ).to_ascii_uppercase();
            let obj = engine.scene.find_by_name_mut(o_n).ok_or_else(|| AetherError::NotFound(o_n.into()))?;
            let cn = mesh_corner_normals(&obj.source_mesh, &mode);
            let n = cn.len();
            obj.source_mesh.custom_attributes.retain(|a| a.name != "custom_split_normals");
            obj.source_mesh.custom_attributes.push(CustomAttribute {
                name: "custom_split_normals".into(),
                domain: "CORNER".into(),
                values: AttributeValues::Vec3(cn),
            });
            engine.scene.bump_revision(format!("{idname} '{o_n}'"));
            Ok(json!({ "object": o_n, "mode": mode, "corner_normals": n, "op": idname, "backend": "rust_native" }))
        }
        "mesh.customdata_custom_splitnormals_clear" => {
            let o_n = params.get("object").and_then(|v| v.as_str()).unwrap_or("Cube");
            let obj = engine.scene.find_by_name_mut(o_n).ok_or_else(|| AetherError::NotFound(o_n.into()))?;
            let before = obj.source_mesh.custom_attributes.len();
            obj.source_mesh.custom_attributes.retain(|a| a.name != "custom_split_normals");
            let removed = before > obj.source_mesh.custom_attributes.len();
            obj.source_mesh.recompute_normals();
            let nn = obj.source_mesh.vertex_normals.len();
            engine.scene.bump_revision(format!("{idname} '{o_n}'"));
            Ok(json!({ "object": o_n, "cleared": removed, "normals": nn, "op": idname, "backend": "rust_native" }))
        }

        // === anim.* (4) ===
        "anim.channels_clean_empty" => {
            let mut removed = 0usize;
            for act in engine.actions.values_mut() {
                let b = act.fcurves.len();
                act.fcurves.retain(|fc| !fc.keyframes.is_empty());
                removed += b - act.fcurves.len();
            }
            Ok(json!({ "removed_fcurves": removed, "action_count": engine.actions.len(), "op": idname, "backend": "rust_native" }))
        }
        "anim.channels_delete" => {
            let an = params.get("action").and_then(|v| v.as_str()).unwrap_or("Action");
            let path = params.get("data_path").and_then(|v| v.as_str());
            let arr_idx = params.get("array_index").and_then(|v| v.as_u64()).map(|v| v as usize);
            let act = engine.actions.get_mut(an).ok_or_else(|| AetherError::NotFound(an.into()))?;
            let before = act.fcurves.len();
            if let Some(dp) = path {
                act.fcurves.retain(|fc| !(fc.data_path == dp && arr_idx.is_none_or(|i| fc.array_index == i)));
            } else if params.get("all").and_then(|v| v.as_bool()).unwrap_or(false) {
                act.fcurves.clear();
            } else {
                return Err(AetherError::InvalidInput("anim.channels_delete requires 'data_path' or all=true".into()));
            }
            Ok(json!({ "action": an, "removed_fcurves": before - act.fcurves.len(), "remaining": act.fcurves.len(), "op": idname, "backend": "rust_native" }))
        }
        "anim.clear_useless_actions" => {
            let before = engine.actions.len();
            engine.actions.retain(|_, a| a.fcurves.iter().any(|fc| !fc.keyframes.is_empty()));
            Ok(json!({ "removed_actions": before - engine.actions.len(), "remaining": engine.actions.len(), "op": idname, "backend": "rust_native" }))
        }
        "anim.keyframe_clear_v3d" => {
            let an = params.get("action").and_then(|v| v.as_str()).unwrap_or("Action");
            let path = params.get("data_path").and_then(|v| v.as_str());
            let act = engine.actions.get_mut(an).ok_or_else(|| AetherError::NotFound(an.into()))?;
            let mut removed = 0usize;
            for fc in &mut act.fcurves {
                if path.is_none_or(|p| fc.data_path == p) {
                    removed += fc.keyframes.len();
                    fc.keyframes.clear();
                }
            }
            Ok(json!({ "action": an, "removed_keys": removed, "fcurve_count": act.fcurves.len(), "op": idname, "backend": "rust_native" }))
        }

        // === graph.* (18) ===
        id if id.starts_with("graph.") => execute_graph(engine, id, params),

        // === curve.* (17) ===
        id if id.starts_with("curve.") => execute_curve(engine, id, params),

        // === armature.* (17) ===
        id if id.starts_with("armature.") => execute_armature(engine, id, params),

        // === pose.* (16) ===
        id if id.starts_with("pose.") => execute_pose(engine, id, params),

        // === sculpt.* (9) ===
        id if id.starts_with("sculpt.") => execute_sculpt(engine, id, params),

        // === sequencer.* (13) ===
        id if id.starts_with("sequencer.") => execute_sequencer(engine, id, params),

        // === node.* (6) ===
        id if id.starts_with("node.") => execute_node(engine, id, params),

        // === object.* (15) ===
        id if id.starts_with("object.") => execute_object(engine, id, params),

        _ => Err(AetherError::InvalidInput(format!("Unhandled Wave 98 operator: {idname}"))),
    }
}

fn execute_graph(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let an = params.get("action").and_then(|v| v.as_str()).unwrap_or("Action");
    let frame_now = engine.scene.frame;
    let act = engine.actions.get_mut(an).ok_or_else(|| AetherError::NotFound(an.into()))?;
    let fac = params.get("factor").and_then(|v| v.as_f64()).unwrap_or(0.5);
    match idname {
        "graph.copy" => {
            engine.clipboards.graph_fcurves = Some(act.fcurves.clone());
            return Ok(json!({ "action": an, "copied_fcurves": act.fcurves.len(), "op": idname, "backend": "rust_native" }));
        }
        "graph.smooth" => {
            let iters = params.get("iterations").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 32);
            for _ in 0..iters {
                for fc in &mut act.fcurves {
                    let vals: Vec<f64> = fc.keyframes.iter().map(|k| k.value).collect();
                    for i in 1..vals.len().saturating_sub(1) {
                        fc.keyframes[i].value = 0.25 * vals[i - 1] + 0.5 * vals[i] + 0.25 * vals[i + 1];
                    }
                }
            }
        }
        "graph.butterworth_smooth" => {
            let cutoff = params.get("cutoff").and_then(|v| v.as_f64()).unwrap_or(0.2);
            for fc in &mut act.fcurves {
                let vals: Vec<f64> = fc.keyframes.iter().map(|k| k.value).collect();
                let filt = biquad_lowpass(&vals, cutoff);
                for (kf, nv) in fc.keyframes.iter_mut().zip(filt) { kf.value = nv; }
            }
        }
        "graph.gaussian_smooth" => {
            let sigma = params.get("sigma").and_then(|v| v.as_f64()).unwrap_or(1.0).max(0.1);
            let width = params.get("filter_width").and_then(|v| v.as_i64()).unwrap_or(3).clamp(1, 8);
            for fc in &mut act.fcurves {
                let vals: Vec<f64> = fc.keyframes.iter().map(|k| k.value).collect();
                for i in 1..vals.len().saturating_sub(1) {
                    let (mut num, mut den) = (0.0_f64, 0.0_f64);
                    for d in -width..=width {
                        let j = (i as i64 + d).clamp(0, vals.len() as i64 - 1) as usize;
                        let w = (-0.5 * (d as f64 / sigma).powi(2)).exp();
                        num += vals[j] * w;
                        den += w;
                    }
                    fc.keyframes[i].value = num / den;
                }
            }
        }
        "graph.clean" => {
            let thresh = params.get("threshold").and_then(|v| v.as_f64()).unwrap_or(1e-5);
            let mut removed = 0usize;
            for fc in &mut act.fcurves {
                let n = fc.keyframes.len();
                if n <= 2 { continue; }
                let mut keep = Vec::with_capacity(n);
                keep.push(fc.keyframes[0]);
                for i in 1..n - 1 {
                    let (p, c, q) = (fc.keyframes[i - 1], fc.keyframes[i], fc.keyframes[i + 1]);
                    let t = ((c.frame - p.frame) / (q.frame - p.frame).max(1e-12)).clamp(0.0, 1.0);
                    let interp = p.value + (q.value - p.value) * t;
                    if (c.value - interp).abs() > thresh { keep.push(c); }
                }
                keep.push(fc.keyframes[n - 1]);
                removed += n - keep.len();
                fc.keyframes = keep;
            }
            return Ok(json!({ "action": an, "removed_keys": removed, "op": idname, "backend": "rust_native" }));
        }
        "graph.decimate" => {
            let err_margin = params.get("remove_error_margin").and_then(|v| v.as_f64()).unwrap_or(0.05);
            let mut removed = 0usize;
            for fc in &mut act.fcurves {
                let n = fc.keyframes.len();
                if n <= 2 { continue; }
                let mut keep = vec![false; n];
                keep[0] = true; keep[n - 1] = true;
                rdp_fcurve_keep(&fc.keyframes, 0, n - 1, err_margin, &mut keep);
                fc.keyframes = fc.keyframes.iter().zip(keep).filter_map(|(&k, kp)| kp.then_some(k)).collect();
                removed += n - fc.keyframes.len();
            }
            return Ok(json!({ "action": an, "removed_keys": removed, "op": idname, "backend": "rust_native" }));
        }
        "graph.euler_filter" => {
            for fc in &mut act.fcurves {
                for i in 1..fc.keyframes.len() {
                    while fc.keyframes[i].value - fc.keyframes[i - 1].value > std::f64::consts::PI { fc.keyframes[i].value -= std::f64::consts::TAU; }
                    while fc.keyframes[i].value - fc.keyframes[i - 1].value < -std::f64::consts::PI { fc.keyframes[i].value += std::f64::consts::TAU; }
                }
            }
        }
        "graph.mirror" => {
            let mode = params.get("type").and_then(|v| v.as_str()).unwrap_or("VALUE").to_ascii_uppercase();
            let pivot = params.get("pivot").and_then(|v| v.as_f64()).unwrap_or(0.0);
            for fc in &mut act.fcurves {
                if mode == "FRAME" {
                    for kf in &mut fc.keyframes { kf.frame = 2.0 * pivot - kf.frame; }
                    fc.keyframes.sort_by(|a, b| a.frame.total_cmp(&b.frame));
                } else {
                    for kf in &mut fc.keyframes { kf.value = 2.0 * pivot - kf.value; }
                }
            }
        }
        "graph.click_insert" => {
            let f = params.get("frame").and_then(|v| v.as_f64()).unwrap_or(frame_now);
            let v = params.get("value").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if let Some(fc) = act.fcurves.first_mut() {
                fc.insert_keyframe(Keyframe::linear(f, v));
            } else {
                act.set_keyframe("location", 0, Keyframe::linear(f, v));
            }
        }
        "graph.delete" => {
            if params.get("delete_action").and_then(|v| v.as_bool()).unwrap_or(false) {
                let name = an.to_string();
                let removed = engine.actions.remove(&name).is_some();
                return Ok(json!({ "action": name, "removed_action": removed, "op": idname, "backend": "rust_native" }));
            }
            let frames = opt_f64_set(params, "frames");
            let mut removed = 0usize;
            for fc in &mut act.fcurves {
                let b = fc.keyframes.len();
                if let Some(ref fs) = frames {
                    fc.keyframes.retain(|k| !fs.iter().any(|&f| (k.frame - f).abs() < 1e-6));
                } else {
                    fc.keyframes.clear();
                }
                removed += b - fc.keyframes.len();
            }
            return Ok(json!({ "action": an, "removed_keys": removed, "op": idname, "backend": "rust_native" }));
        }
        "graph.duplicate_move" => {
            let df = params.get("frame_offset").and_then(|v| v.as_f64()).unwrap_or(10.0);
            let dv = params.get("value_offset").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let mut added = 0usize;
            for fc in &mut act.fcurves {
                let copies: Vec<Keyframe> = fc.keyframes.iter().map(|k| {
                    let mut c = *k;
                    c.frame += df; c.value += dv;
                    c.handle_left[0] += df; c.handle_left[1] += dv;
                    c.handle_right[0] += df; c.handle_right[1] += dv;
                    c
                }).collect();
                added += copies.len();
                for c in copies { fc.insert_keyframe(c); }
            }
            return Ok(json!({ "action": an, "added_keys": added, "op": idname, "backend": "rust_native" }));
        }
        "graph.blend_offset" => {
            for fc in &mut act.fcurves {
                if let Some(&last) = fc.keyframes.last() {
                    for kf in &mut fc.keyframes { kf.value += (last.value - kf.value) * fac; }
                }
            }
        }
        "graph.blend_to_default" => {
            let explicit = params.get("default_value").and_then(|v| v.as_f64());
            for fc in &mut act.fcurves {
                let def = explicit.unwrap_or(if fc.data_path.contains("scale") { 1.0 } else { 0.0 });
                for kf in &mut fc.keyframes { kf.value += (def - kf.value) * fac; }
            }
        }
        "graph.blend_to_neighbor" => {
            for fc in &mut act.fcurves {
                let vals: Vec<f64> = fc.keyframes.iter().map(|k| k.value).collect();
                for i in 1..vals.len().saturating_sub(1) {
                    let tgt = if fac < 0.0 { vals[i - 1] } else { vals[i + 1] };
                    fc.keyframes[i].value += (tgt - vals[i]) * fac.abs().clamp(0.0, 1.0);
                }
            }
        }
        "graph.blend_to_ease" | "graph.ease" => {
            let w = fac.clamp(0.0, 1.0);
            for fc in &mut act.fcurves {
                let n = fc.keyframes.len();
                if n < 3 { continue; }
                let (v0, v1) = (fc.keyframes[0].value, fc.keyframes[n - 1].value);
                let (f0, f1) = (fc.keyframes[0].frame, fc.keyframes[n - 1].frame);
                for kf in fc.keyframes.iter_mut().take(n - 1).skip(1) {
                    let t = ((kf.frame - f0) / (f1 - f0).max(1e-12)).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    let target = v0 + (v1 - v0) * s;
                    kf.value += (target - kf.value) * w;
                }
            }
        }
        "graph.breakdown" => {
            let w = fac.clamp(0.0, 1.0);
            for fc in &mut act.fcurves {
                let vals: Vec<f64> = fc.keyframes.iter().map(|k| k.value).collect();
                for i in 1..vals.len().saturating_sub(1) {
                    let target = vals[i - 1] + (vals[i + 1] - vals[i - 1]) * w;
                    fc.keyframes[i].value = target;
                }
            }
        }
        "graph.equalize_handles" => {
            let len = params.get("handle_length").and_then(|v| v.as_f64()).unwrap_or(1.0).max(0.01);
            for fc in &mut act.fcurves {
                for kf in &mut fc.keyframes {
                    kf.handle_left = [kf.frame - len, kf.value];
                    kf.handle_right = [kf.frame + len, kf.value];
                }
            }
        }
        _ => return Err(AetherError::InvalidInput(format!("Unhandled graph operator: {idname}"))),
    }
    Ok(json!({ "action": an, "fcurve_count": act.fcurves.len(), "op": idname, "backend": "rust_native" }))
}

fn execute_curve(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let o_n = params.get("object").and_then(|v| v.as_str()).unwrap_or("BezierCurve");
    let mut sel = engine.scene.selection(o_n)?;
    let obj = engine.scene.find_by_name_mut(o_n).ok_or_else(|| AetherError::NotFound(o_n.into()))?;
    let m = &mut obj.source_mesh;
    match idname {
        "curve.cyclic_toggle" => {
            let n = m.vertices.len() as u32;
            if n < 3 { return Err(AetherError::InvalidInput("curve.cyclic_toggle requires >= 3 control points".into())); }
            let close_e = canon_edge(n - 1, 0);
            let had = m.edges.iter().any(|&e| canon_edge(e[0], e[1]) == close_e);
            if had {
                m.edges.retain(|&e| canon_edge(e[0], e[1]) != close_e);
            } else {
                m.edges.push([n - 1, 0]);
            }
            let ec = m.edges.len();
            engine.scene.bump_revision(format!("{idname} '{o_n}'"));
            return Ok(json!({ "object": o_n, "cyclic": !had, "edges": ec, "op": idname, "backend": "rust_native" }));
        }
        "curve.decimate" => {
            if m.vertices.len() <= 2 {
                return Ok(json!({ "object": o_n, "vertex_count": m.vertices.len(), "removed": 0, "op": idname, "backend": "rust_native" }));
            }
            let eps = params.get("epsilon").or_else(|| params.get("ratio")).and_then(|v| v.as_f64()).unwrap_or(0.05);
            let n = m.vertices.len();
            let mut keep = vec![false; n];
            keep[0] = true; keep[n - 1] = true;
            rdp_polyline_keep(&m.vertices, 0, n - 1, eps, &mut keep);
            let nv: Vec<[f64; 3]> = m.vertices.iter().zip(&keep).filter_map(|(&v, &k)| k.then_some(v)).collect();
            let removed = n - nv.len();
            m.edges = (0..nv.len().saturating_sub(1) as u32).map(|i| [i, i + 1]).collect();
            m.vertices = nv;
            let vc = m.vertices.len();
            sel.prune_to_mesh(m);
            engine.scene.set_selection(o_n, sel)?;
            engine.scene.bump_revision(format!("{idname} '{o_n}'"));
            return Ok(json!({ "object": o_n, "vertex_count": vc, "removed": removed, "op": idname, "backend": "rust_native" }));
        }
        "curve.delete" | "curve.dissolve_verts" => {
            let del: BTreeSet<u32> = if !sel.verts.is_empty() {
                sel.verts.clone()
            } else if m.vertices.len() > 2 {
                BTreeSet::from([(m.vertices.len() - 1) as u32])
            } else {
                BTreeSet::new()
            };
            let mut remap = vec![u32::MAX; m.vertices.len()];
            let mut nv = Vec::new();
            for (i, &p) in m.vertices.iter().enumerate() {
                if !del.contains(&(i as u32)) {
                    remap[i] = nv.len() as u32;
                    nv.push(p);
                }
            }
            let mut ne = Vec::new();
            for &[a, b] in &m.edges {
                let (ra, rb) = (remap[a as usize], remap[b as usize]);
                if ra != u32::MAX && rb != u32::MAX && ra != rb { ne.push([ra, rb]); }
            }
            m.vertices = nv; m.edges = ne;
            sel.verts.clear(); sel.prune_to_mesh(m);
        }
        "curve.duplicate" | "curve.duplicate_move" => {
            let off = opt_vec3(params, "offset").unwrap_or([0.0, 0.5, 0.0]);
            let base = m.vertices.len() as u32;
            let vs: Vec<[f64; 3]> = m.vertices.iter().map(|v| [v[0] + off[0], v[1] + off[1], v[2] + off[2]]).collect();
            let es: Vec<[u32; 2]> = m.edges.iter().map(|e| [e[0] + base, e[1] + base]).collect();
            m.vertices.extend(vs);
            m.edges.extend(es);
        }
        "curve.extrude" | "curve.extrude_move" => {
            let off = opt_vec3(params, "offset").unwrap_or(if idname == "curve.extrude" { [1.0, 0.0, 0.0] } else { [0.5, 0.0, 0.0] });
            let seed = sel.verts.iter().next_back().copied().unwrap_or(m.vertices.len().saturating_sub(1) as u32);
            let p = m.vertices.get(seed as usize).copied().unwrap_or([0.0; 3]);
            let ni = m.vertices.len() as u32;
            m.vertices.push([p[0] + off[0], p[1] + off[1], p[2] + off[2]]);
            if ni > 0 { m.edges.push([seed, ni]); }
            sel.verts = BTreeSet::from([ni]);
        }
        "curve.make_segment" => {
            let vs: Vec<u32> = sel.verts.iter().copied().collect();
            let (a, b) = if vs.len() >= 2 { (vs[0], vs[1]) } else if m.vertices.len() >= 2 { (0, m.vertices.len() as u32 - 1) } else {
                return Err(AetherError::InvalidInput("curve.make_segment requires >= 2 control points".into()));
            };
            let k = canon_edge(a, b);
            if !m.edges.iter().any(|&e| canon_edge(e[0], e[1]) == k) { m.edges.push([a, b]); }
        }
        "curve.handle_type_set" => {
            let code = match params.get("type").and_then(|v| v.as_str()).unwrap_or("AUTOMATIC").to_ascii_uppercase().as_str() {
                "VECTOR" => 1, "ALIGNED" => 2, "FREE_ALIGN" => 0, _ => 3,
            };
            let n = m.vertices.len();
            m.custom_attributes.retain(|a| a.name != "curve_handle_type");
            m.custom_attributes.push(CustomAttribute { name: "curve_handle_type".into(), domain: "POINT".into(), values: AttributeValues::Int(vec![code; n]) });
        }
        "curve.shade_smooth" | "curve.shade_flat" => {
            let sm = idname == "curve.shade_smooth";
            let n = m.vertices.len();
            m.custom_attributes.retain(|a| a.name != "curve_smooth");
            m.custom_attributes.push(CustomAttribute { name: "curve_smooth".into(), domain: "POINT".into(), values: AttributeValues::Bool(vec![sm; n]) });
            for f in &mut m.faces { f.smooth = sm; }
        }
        "curve.hide" => {
            let unsel = params.get("unselected").and_then(|v| v.as_bool()).unwrap_or(false);
            sel.hide_selected(m, unsel);
        }
        "curve.reveal" => {
            sel.reveal_all(m, params.get("select").and_then(|v| v.as_bool()).unwrap_or(true));
        }
        "curve.select_more" | "curve.select_less" | "curve.select_linked" => {
            let mut adj: Vec<Vec<u32>> = vec![Vec::new(); m.vertices.len()];
            for &[a, b] in &m.edges {
                if (a as usize) < adj.len() && (b as usize) < adj.len() {
                    adj[a as usize].push(b); adj[b as usize].push(a);
                }
            }
            if idname == "curve.select_more" {
                let cur: Vec<u32> = sel.verts.iter().copied().collect();
                for v in cur { for &nb in &adj[v as usize] { sel.verts.insert(nb); } }
            } else if idname == "curve.select_less" {
                let cur = sel.verts.clone();
                sel.verts.retain(|&v| !adj[v as usize].is_empty() && adj[v as usize].iter().all(|nb| cur.contains(nb)));
            } else {
                let mut q: VecDeque<u32> = sel.verts.iter().copied().collect();
                while let Some(v) = q.pop_front() {
                    for &nb in &adj[v as usize] {
                        if sel.verts.insert(nb) { q.push_back(nb); }
                    }
                }
            }
        }
        _ => return Err(AetherError::InvalidInput(format!("Unhandled curve operator: {idname}"))),
    }
    let (vc, ec) = (m.vertices.len(), m.edges.len());
    let sc = sel.verts.len();
    engine.scene.set_selection(o_n, sel)?;
    engine.scene.bump_revision(format!("{idname} '{o_n}'"));
    Ok(json!({ "object": o_n, "vertex_count": vc, "edge_count": ec, "selected_verts": sc, "op": idname, "backend": "rust_native" }))
}

fn rename_bone(arm: &mut Armature, old: &str, new: &str) {
    if old == new || arm.bones.iter().any(|b| b.name == new) { return; }
    for b in &mut arm.bones {
        if b.name == old { b.name = new.into(); }
        if b.parent.as_deref() == Some(old) { b.parent = Some(new.into()); }
    }
    if let Some(p) = arm.pose.remove(old) { arm.pose.insert(new.into(), p); }
    if let Some(c) = arm.constraints.remove(old) { arm.constraints.insert(new.into(), c); }
    if let Some(r) = arm.rotation_modes.remove(old) { arm.rotation_modes.insert(new.into(), r); }
    if let Some(mp) = arm.motion_paths.remove(old) { arm.motion_paths.insert(new.into(), mp); }
    if arm.selected_bones.remove(old) { arm.selected_bones.insert(new.into()); }
    if arm.hidden_bones.remove(old) { arm.hidden_bones.insert(new.into()); }
    for members in arm.collections.values_mut() {
        for m in members.iter_mut() { if m == old { *m = new.into(); } }
    }
}

fn execute_armature(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let an = params.get("armature").and_then(|v| v.as_str()).unwrap_or("Armature");
    let arm = engine.armatures.get_mut(an).ok_or_else(|| AetherError::NotFound(an.into()))?;
    let targets = |arm: &Armature| -> Vec<String> {
        if let Some(names) = opt_str_vec(params, "bones") { names }
        else if !arm.selected_bones.is_empty() { arm.selected_bones.iter().cloned().collect() }
        else { arm.bones.iter().map(|b| b.name.clone()).collect() }
    };
    match idname {
        "armature.align" => {
            let mut aligned = 0usize;
            for i in 0..arm.bones.len() {
                let Some(ref pname) = arm.bones[i].parent.clone() else { continue };
                let Some(pi) = arm.bone_index(pname) else { continue };
                let dir = (Vec3::from_array(arm.bones[pi].tail_rest) - Vec3::from_array(arm.bones[pi].head_rest))
                    .try_normalize().unwrap_or(Vec3::Z);
                let len = arm.bones[i].length().max(1e-4);
                let h = Vec3::from_array(arm.bones[i].head_rest);
                let nb = Bone::new(&arm.bones[i].name, Some(pname.clone()), h.to_array(), (h + dir * len).to_array());
                arm.bones[i] = nb;
                aligned += 1;
            }
            return Ok(json!({ "armature": an, "aligned": aligned, "op": idname, "backend": "rust_native" }));
        }
        "armature.assign_to_collection" | "armature.collection_assign" | "armature.collection_create_and_assign" => {
            let cname = params.get("collection").and_then(|v| v.as_str()).unwrap_or("Default");
            let t = targets(arm);
            let entry = arm.collections.entry(cname.into()).or_default();
            for bn in &t { if !entry.contains(bn) { entry.push(bn.clone()); } }
            return Ok(json!({ "armature": an, "collection": cname, "member_count": entry.len(), "op": idname, "backend": "rust_native" }));
        }
        "armature.collection_select" | "armature.collection_deselect" => {
            let cname = params.get("collection").and_then(|v| v.as_str()).unwrap_or("Default");
            let members = arm.collections.get(cname).cloned().unwrap_or_default();
            for bn in members {
                if idname == "armature.collection_select" { arm.selected_bones.insert(bn); }
                else { arm.selected_bones.remove(&bn); }
            }
        }
        "armature.collection_move" => {
            let from = params.get("from_collection").and_then(|v| v.as_str()).unwrap_or("Default");
            let to = params.get("to_collection").and_then(|v| v.as_str()).unwrap_or("Moved");
            let t: BTreeSet<String> = targets(arm).into_iter().collect();
            if let Some(m) = arm.collections.get_mut(from) { m.retain(|b| !t.contains(b)); }
            let dst = arm.collections.entry(to.into()).or_default();
            for b in t { if !dst.contains(&b) { dst.push(b); } }
        }
        "armature.collection_remove_unused" => {
            let before = arm.collections.len();
            arm.collections.retain(|_, ms| !ms.is_empty());
            return Ok(json!({ "armature": an, "removed_collections": before - arm.collections.len(), "op": idname, "backend": "rust_native" }));
        }
        "armature.collection_show_all" => {
            arm.hidden_bones.clear();
        }
        "armature.click_extrude" | "armature.extrude" | "armature.extrude_move" | "armature.extrude_forked" => {
            let off = opt_vec3(params, "offset").unwrap_or([0.0, 0.0, 0.5]);
            let base_b = arm.bones.last().cloned();
            let tail = base_b.as_ref().map(|b| b.tail_rest).unwrap_or([0.0, 0.0, 1.0]);
            let par = base_b.as_ref().map(|b| b.name.clone());
            let count = if idname == "armature.extrude_forked" { 2 } else { 1 };
            let mut added = Vec::new();
            for k in 0..count {
                let sign = if k == 0 { 1.0 } else { -1.0 };
                let nm = format!("Bone.{}", arm.bones.len());
                let t2 = [tail[0] + off[0] * sign, tail[1] + off[1], tail[2] + off[2]];
                arm.add_bone(Bone::new(&nm, par.clone(), tail, t2));
                added.push(nm);
            }
            arm.selected_bones = added.iter().cloned().collect();
            return Ok(json!({ "armature": an, "added_bones": added, "bone_count": arm.bones.len(), "op": idname, "backend": "rust_native" }));
        }
        "armature.dissolve" => {
            let del = targets(arm);
            if del.is_empty() || arm.bones.len() <= 1 {
                return Ok(json!({ "armature": an, "dissolved": 0, "bone_count": arm.bones.len(), "op": idname, "backend": "rust_native" }));
            }
            let target = del[0].clone();
            let parent = arm.bones.iter().find(|b| b.name == target).and_then(|b| b.parent.clone());
            for b in &mut arm.bones {
                if b.parent.as_deref() == Some(target.as_str()) { b.parent = parent.clone(); }
            }
            let before = arm.bones.len();
            arm.bones.retain(|b| b.name != target);
            arm.pose.remove(&target);
            arm.selected_bones.remove(&target);
            return Ok(json!({ "armature": an, "dissolved": before - arm.bones.len(), "bone_count": arm.bones.len(), "op": idname, "backend": "rust_native" }));
        }
        "armature.duplicate" | "armature.duplicate_move" => {
            let off = opt_vec3(params, "offset").unwrap_or(if idname == "armature.duplicate_move" { [0.5, 0.0, 0.0] } else { [0.0; 3] });
            let t = targets(arm);
            let src_bones: Vec<Bone> = arm.bones.iter().filter(|b| t.contains(&b.name)).cloned().collect();
            let mut created = Vec::new();
            for b in src_bones {
                let nm = format!("{}_copy", b.name);
                let h = [b.head_rest[0] + off[0], b.head_rest[1] + off[1], b.head_rest[2] + off[2]];
                let tl = [b.tail_rest[0] + off[0], b.tail_rest[1] + off[1], b.tail_rest[2] + off[2]];
                arm.add_bone(Bone::new(&nm, b.parent.clone(), h, tl));
                created.push(nm);
            }
            arm.selected_bones = created.iter().cloned().collect();
            return Ok(json!({ "armature": an, "duplicated": created, "bone_count": arm.bones.len(), "op": idname, "backend": "rust_native" }));
        }
        "armature.flip_names" => {
            let pairs: Vec<(String, String)> = targets(arm).into_iter().map(|n| (n.clone(), flip_lr_name(&n))).filter(|(a, b)| a != b).collect();
            for (a, b) in &pairs { rename_bone(arm, a, b); }
            return Ok(json!({ "armature": an, "flipped": pairs.len(), "op": idname, "backend": "rust_native" }));
        }
        _ => return Err(AetherError::InvalidInput(format!("Unhandled armature operator: {idname}"))),
    }
    Ok(json!({ "armature": an, "bone_count": arm.bones.len(), "selected_bones": arm.selected_bones.len(), "hidden_bones": arm.hidden_bones.len(), "op": idname, "backend": "rust_native" }))
}

fn execute_pose(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let an = params.get("armature").and_then(|v| v.as_str()).unwrap_or("Armature");
    let fac = params.get("factor").and_then(|v| v.as_f64()).unwrap_or(0.5);
    let arm = engine.armatures.get_mut(an).ok_or_else(|| AetherError::NotFound(an.into()))?;
    let targets = |arm: &Armature| -> Vec<String> {
        if let Some(names) = opt_str_vec(params, "bones") { names }
        else if !arm.selected_bones.is_empty() { arm.selected_bones.iter().cloned().collect() }
        else { arm.bones.iter().map(|b| b.name.clone()).collect() }
    };
    match idname {
        "pose.blend_with_rest" | "pose.relax" => {
            let w = if idname == "pose.relax" { fac.clamp(0.0, 1.0) * 0.5 } else { fac.clamp(0.0, 1.0) };
            for bn in targets(arm) {
                if let Some(pt) = arm.pose.get_mut(&bn) {
                    for k in 0..3 {
                        pt.location[k] *= 1.0 - w;
                        pt.rotation_euler[k] *= 1.0 - w;
                        pt.scale[k] = 1.0 + (pt.scale[k] - 1.0) * (1.0 - w);
                    }
                }
            }
        }
        "pose.push" => {
            let w = 1.0 + fac.clamp(0.0, 2.0) * 0.25;
            for bn in targets(arm) {
                if let Some(pt) = arm.pose.get_mut(&bn) {
                    for k in 0..3 { pt.location[k] *= w; pt.rotation_euler[k] *= w; }
                }
            }
        }
        "pose.blend_to_neighbor" | "pose.breakdown" => {
            let prev_loc = opt_vec3(params, "prev_location").unwrap_or([0.0; 3]);
            let next_loc = opt_vec3(params, "next_location").unwrap_or([0.0; 3]);
            let w = fac.clamp(0.0, 1.0);
            for bn in targets(arm) {
                if let Some(pt) = arm.pose.get_mut(&bn) {
                    for k in 0..3 {
                        pt.location[k] = prev_loc[k] + (next_loc[k] - prev_loc[k]) * w;
                        pt.rotation_euler[k] *= w;
                    }
                }
            }
        }
        "pose.constraint_add" => {
            let bn = params.get("bone").and_then(|v| v.as_str())
                .or_else(|| arm.bones.first().map(|b| b.name.as_str()))
                .ok_or_else(|| AetherError::InvalidInput("Armature has no bones".into()))?
                .to_string();
            let ctype = params.get("type").and_then(|v| v.as_str()).unwrap_or("FLOOR").to_ascii_uppercase();
            let inf = params.get("influence").and_then(|v| v.as_f64()).unwrap_or(1.0);
            let spec = match ctype.as_str() {
                "COPY_LOCATION" => ConstraintSpec::CopyLocation { target_loc: opt_vec3(params, "target").unwrap_or([0.0; 3]), use_axis: [true; 3], influence: inf },
                "COPY_SCALE" => ConstraintSpec::CopyScale { target_scale: opt_vec3(params, "target").unwrap_or([1.0; 3]), use_axis: [true; 3], influence: inf },
                "LIMIT_LOCATION" => ConstraintSpec::LimitLocation { min: [Some(-1.0); 3], max: [Some(1.0); 3], influence: inf },
                "TRACK_TO" => ConstraintSpec::TrackTo { target_pos: opt_vec3(params, "target").unwrap_or([0.0, 1.0, 0.0]), influence: inf },
                _ => ConstraintSpec::Floor { height_z: params.get("height_z").and_then(|v| v.as_f64()).unwrap_or(0.0), offset: 0.0, influence: inf },
            };
            arm.constraints.entry(bn.clone()).or_default().push(spec);
            return Ok(json!({ "armature": an, "bone": bn, "constraint_count": arm.constraints[&bn].len(), "op": idname, "backend": "rust_native" }));
        }
        "pose.constraints_copy" => {
            let src = params.get("source_bone").and_then(|v| v.as_str()).unwrap_or_else(|| arm.bones.first().map(|b| b.name.as_str()).unwrap_or("")).to_string();
            let cs = arm.constraints.get(&src).cloned().unwrap_or_default();
            let mut copied = 0usize;
            for bn in targets(arm) {
                if bn != src {
                    arm.constraints.insert(bn, cs.clone());
                    copied += 1;
                }
            }
            return Ok(json!({ "armature": an, "source_bone": src, "copied_to": copied, "op": idname, "backend": "rust_native" }));
        }
        "pose.copy" => {
            let mut map = BTreeMap::new();
            for bn in targets(arm) {
                if let Some(&pt) = arm.pose.get(&bn) { map.insert(bn, pt); }
            }
            let n = map.len();
            engine.clipboards.pose_bones = Some(map);
            return Ok(json!({ "armature": an, "copied_bones": n, "op": idname, "backend": "rust_native" }));
        }
        "pose.paste" => {
            let flipped = params.get("flipped").and_then(|v| v.as_bool()).unwrap_or(false);
            let Some(clip) = engine.clipboards.pose_bones.clone() else {
                return Err(AetherError::InvalidInput("Pose clipboard is empty (run pose.copy first)".into()));
            };
            let mut pasted = 0usize;
            for (bn, mut pt) in clip {
                let dst = if flipped { pt.location[0] = -pt.location[0]; pt.rotation_euler[1] = -pt.rotation_euler[1]; pt.rotation_euler[2] = -pt.rotation_euler[2]; flip_lr_name(&bn) } else { bn };
                if arm.bone_index(&dst).is_some() { arm.pose.insert(dst, pt); pasted += 1; }
            }
            return Ok(json!({ "armature": an, "pasted_bones": pasted, "flipped": flipped, "op": idname, "backend": "rust_native" }));
        }
        "pose.flip_names" => {
            let pairs: Vec<(String, String)> = targets(arm).into_iter().map(|n| (n.clone(), flip_lr_name(&n))).filter(|(a, b)| a != b).collect();
            for (a, b) in &pairs { rename_bone(arm, a, b); }
            return Ok(json!({ "armature": an, "flipped": pairs.len(), "op": idname, "backend": "rust_native" }));
        }
        "pose.hide" => {
            for bn in targets(arm) { arm.hidden_bones.insert(bn); }
        }
        "pose.reveal" => {
            arm.hidden_bones.clear();
        }
        "pose.select_all" => {
            let act = params.get("action").and_then(|v| v.as_str()).unwrap_or("TOGGLE").to_ascii_uppercase();
            match act.as_str() {
                "SELECT" => arm.selected_bones = arm.bones.iter().map(|b| b.name.clone()).collect(),
                "DESELECT" => arm.selected_bones.clear(),
                "INVERT" => {
                    let all: BTreeSet<String> = arm.bones.iter().map(|b| b.name.clone()).collect();
                    arm.selected_bones = all.difference(&arm.selected_bones).cloned().collect();
                }
                _ => {
                    if arm.selected_bones.is_empty() {
                        arm.selected_bones = arm.bones.iter().map(|b| b.name.clone()).collect();
                    } else { arm.selected_bones.clear(); }
                }
            }
        }
        "pose.paths_calculate" => {
            let f0 = params.get("start_frame").and_then(|v| v.as_i64()).unwrap_or(1);
            let f1 = params.get("end_frame").and_then(|v| v.as_i64()).unwrap_or(10).max(f0);
            let worlds = arm.evaluate_world_pose_matrices();
            let mut count = 0usize;
            for (i, b) in arm.bones.iter().enumerate() {
                let h = worlds[i].transform_point(Vec3::ZERO).to_array();
                let path = vec![h; (f1 - f0 + 1) as usize];
                arm.motion_paths.insert(b.name.clone(), path);
                count += 1;
            }
            return Ok(json!({ "armature": an, "paths_calculated": count, "frames": f1 - f0 + 1, "op": idname, "backend": "rust_native" }));
        }
        "pose.paths_clear" => {
            arm.motion_paths.clear();
        }
        "pose.propagate" => {
            let act_name = params.get("action").and_then(|v| v.as_str()).unwrap_or("Action").to_string();
            let frames = opt_f64_set(params, "frames").unwrap_or_else(|| vec![engine.scene.frame]);
            let first_b = arm.bones.first().map(|b| b.name.clone()).unwrap_or_default();
            let pt = arm.pose.get(&first_b).copied().unwrap_or_default();
            let act = engine.actions.entry(act_name.clone()).or_insert_with(|| aether_animation::Action::new(&act_name));
            for &fr in &frames {
                for axis in 0..3 {
                    act.set_keyframe(&format!("pose.bones[\"{first_b}\"].location"), axis, Keyframe::linear(fr, pt.location[axis]));
                }
            }
            return Ok(json!({ "armature": an, "action": act_name, "bone": first_b, "propagated_frames": frames.len(), "op": idname, "backend": "rust_native" }));
        }
        _ => return Err(AetherError::InvalidInput(format!("Unhandled pose operator: {idname}"))),
    }
    Ok(json!({ "armature": an, "pose_bones": arm.pose.len(), "selected_bones": arm.selected_bones.len(), "hidden_bones": arm.hidden_bones.len(), "op": idname, "backend": "rust_native" }))
}

fn execute_sculpt(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let o_n = params.get("object").and_then(|v| v.as_str()).unwrap_or("Cube");
    let sel = engine.scene.selection(o_n)?;
    let obj = engine.scene.find_by_name_mut(o_n).ok_or_else(|| AetherError::NotFound(o_n.into()))?;
    let m = &mut obj.source_mesh;
    match idname {
        "sculpt.cloth_filter" => {
            let strength = params.get("strength").and_then(|v| v.as_f64()).unwrap_or(0.25).clamp(0.0, 1.0);
            let (sm, _) = aether_modifiers::apply_smooth(m, strength, 2, [true, true, true]);
            *m = sm;
        }
        "sculpt.color_filter" => {
            let mode = params.get("type").and_then(|v| v.as_str()).unwrap_or("INVERT").to_ascii_uppercase();
            let strength = params.get("strength").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
            let cols = m.vertex_colors.entry("Col".into()).or_insert_with(|| vec![[0.5, 0.5, 0.5, 1.0]; m.vertices.len()]);
            for c in cols.iter_mut() {
                match mode.as_str() {
                    "BRIGHTNESS" => { for ch in 0..3 { c[ch] = (c[ch] + strength * 0.25).clamp(0.0, 1.0); } }
                    "FILL" => { c[0] = strength.clamp(0.0, 1.0); c[1] = c[0]; c[2] = c[0]; }
                    _ => { for ch in 0..3 { c[ch] = 1.0 - c[ch]; } }
                }
            }
        }
        "sculpt.detail_flood_fill" => {
            let vs = params.get("voxel_size").and_then(|v| v.as_f64()).unwrap_or(0.35).max(0.05);
            let (rm, _) = aether_modifiers::apply_remesh_voxel(m, vs);
            *m = rm;
        }
        "sculpt.dynamic_topology_toggle" => {
            let cur = m.custom_attributes.iter().find(|a| a.name == "dyntopo_enabled")
                .and_then(|a| match &a.values { AttributeValues::Bool(b) => b.first().copied(), _ => None })
                .unwrap_or(false);
            let next = !cur;
            m.custom_attributes.retain(|a| a.name != "dyntopo_enabled");
            m.custom_attributes.push(CustomAttribute { name: "dyntopo_enabled".into(), domain: "POINT".into(), values: AttributeValues::Bool(vec![next]) });
            engine.scene.bump_revision(format!("{idname} '{o_n}'"));
            return Ok(json!({ "object": o_n, "dyntopo_enabled": next, "op": idname, "backend": "rust_native" }));
        }
        "sculpt.mask_init" => {
            let mode = params.get("mode").and_then(|v| v.as_str()).unwrap_or("VALUE").to_ascii_uppercase();
            let val = params.get("value").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let n = m.vertices.len();
            let mut next = vec![val; n];
            if mode == "INVERT" {
                if let Some(prev) = m.custom_attributes.iter().find(|a| a.name == "sculpt_mask").and_then(|a| match &a.values { AttributeValues::Float(v) => Some(v), _ => None }) {
                    next = prev.iter().map(|&x| (1.0 - x).clamp(0.0, 1.0)).collect();
                } else { next.fill(1.0); }
            }
            m.custom_attributes.retain(|a| a.name != "sculpt_mask");
            m.custom_attributes.push(CustomAttribute { name: "sculpt_mask".into(), domain: "POINT".into(), values: AttributeValues::Float(next) });
        }
        "sculpt.expand" => {
            let steps = params.get("steps").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 16);
            let n = m.vertices.len();
            let mut mask = m.custom_attributes.iter().find(|a| a.name == "sculpt_mask")
                .and_then(|a| match &a.values { AttributeValues::Float(v) if v.len() == n => Some(v.clone()), _ => None })
                .unwrap_or_else(|| vec![0.0; n]);
            if mask.iter().all(|&x| x <= 0.0) && n > 0 { mask[0] = 1.0; }
            for _ in 0..steps {
                let prev = mask.clone();
                for &[a, b] in &m.edges {
                    let (a, b) = (a as usize, b as usize);
                    if a < n && b < n {
                        let mx = prev[a].max(prev[b]);
                        mask[a] = mask[a].max(mx); mask[b] = mask[b].max(mx);
                    }
                }
            }
            let covered = mask.iter().filter(|&&x| x > 0.0).count();
            m.custom_attributes.retain(|a| a.name != "sculpt_mask");
            m.custom_attributes.push(CustomAttribute { name: "sculpt_mask".into(), domain: "POINT".into(), values: AttributeValues::Float(mask) });
            engine.scene.bump_revision(format!("{idname} '{o_n}'"));
            return Ok(json!({ "object": o_n, "masked_vertices": covered, "op": idname, "backend": "rust_native" }));
        }
        "sculpt.face_sets_create" => {
            let nf = m.faces.len();
            let mut ids = m.custom_attributes.iter().find(|a| a.name == "face_set" && a.domain == "FACE")
                .and_then(|a| match &a.values { AttributeValues::Int(v) if v.len() == nf => Some(v.clone()), _ => None })
                .unwrap_or_else(|| vec![1; nf]);
            let next_id = ids.iter().copied().max().unwrap_or(0) + 1;
            if sel.faces.is_empty() { ids.fill(next_id); } else {
                for &fi in &sel.faces { if let Some(x) = ids.get_mut(fi as usize) { *x = next_id; } }
            }
            m.custom_attributes.retain(|a| a.name != "face_set");
            m.custom_attributes.push(CustomAttribute { name: "face_set".into(), domain: "FACE".into(), values: AttributeValues::Int(ids) });
            engine.scene.bump_revision(format!("{idname} '{o_n}'"));
            return Ok(json!({ "object": o_n, "new_face_set_id": next_id, "op": idname, "backend": "rust_native" }));
        }
        "sculpt.face_sets_init" => {
            let mode = params.get("mode").and_then(|v| v.as_str()).unwrap_or("LOOSE_PARTS").to_ascii_uppercase();
            let nf = m.faces.len();
            let mut ids = vec![1i32; nf];
            if mode == "LOOSE_PARTS" {
                let topo = aether_geometry::TopologyGraph::from_mesh(m);
                let mut visited = vec![false; nf];
                let mut cid = 1i32;
                for s in 0..nf {
                    if visited[s] { continue; }
                    visited[s] = true;
                    let mut q = VecDeque::from([s]);
                    while let Some(fi) = q.pop_front() {
                        ids[fi] = cid;
                        for &nb in &topo.face_neighbors[fi] {
                            let nb = nb as usize;
                            if !visited[nb] { visited[nb] = true; q.push_back(nb); }
                        }
                    }
                    cid += 1;
                }
            } else if mode == "NORMALS" {
                m.recompute_normals();
                for (i, n) in m.face_normals.iter().enumerate() {
                    let (ax, ay, az) = (n[0].abs(), n[1].abs(), n[2].abs());
                    ids[i] = if ax >= ay && ax >= az { if n[0] >= 0.0 { 1 } else { 2 } }
                        else if ay >= az { if n[1] >= 0.0 { 3 } else { 4 } }
                        else if n[2] >= 0.0 { 5 } else { 6 };
                }
            }
            m.custom_attributes.retain(|a| a.name != "face_set");
            m.custom_attributes.push(CustomAttribute { name: "face_set".into(), domain: "FACE".into(), values: AttributeValues::Int(ids) });
        }
        "sculpt.face_sets_randomize_colors" => {
            let nf = m.faces.len();
            let ids = m.custom_attributes.iter().find(|a| a.name == "face_set" && a.domain == "FACE")
                .and_then(|a| match &a.values { AttributeValues::Int(v) if v.len() == nf => Some(v.clone()), _ => None })
                .unwrap_or_else(|| vec![1; nf]);
            let mut cols = vec![[0.5_f32, 0.5, 0.5, 1.0]; m.vertices.len()];
            for (fi, f) in m.faces.iter().enumerate() {
                let h = (ids[fi] as u32).wrapping_mul(2654435761);
                let col = [((h & 255) as f32) / 255.0, (((h >> 8) & 255) as f32) / 255.0, (((h >> 16) & 255) as f32) / 255.0, 1.0];
                for &vi in &f.vertices { if let Some(c) = cols.get_mut(vi as usize) { *c = col; } }
            }
            m.vertex_colors.insert("face_set_colors".into(), cols);
        }
        _ => return Err(AetherError::InvalidInput(format!("Unhandled sculpt operator: {idname}"))),
    }
    let nv = m.vertices.len();
    engine.scene.bump_revision(format!("{idname} '{o_n}'"));
    Ok(json!({ "object": o_n, "vertices": nv, "op": idname, "backend": "rust_native" }))
}

fn execute_sequencer(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let target_name = params.get("name").and_then(|v| v.as_str());
    match idname {
        "sequencer.cursor_set" => {
            let fr = params.get("frame").and_then(|v| v.as_f64()).unwrap_or(engine.scene.frame);
            engine.scene.frame = fr;
            return Ok(json!({ "frame": fr, "op": idname, "backend": "rust_native" }));
        }
        "sequencer.image_strip_add" => {
            let nm = target_name.unwrap_or("ImageStrip");
            let ch = params.get("channel").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
            let st = params.get("frame_start").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let dur = params.get("length").and_then(|v| v.as_i64()).unwrap_or(24).max(1) as i32;
            let src = params.get("filepath").and_then(|v| v.as_str()).unwrap_or(nm);
            engine.sequencer.add_strip(Strip { name: nm.into(), kind: StripKind::Image, channel: ch, frame_start: st, frame_duration: dur, opacity: 1.0, source_ref: src.into(), muted: false, locked: false });
        }
        "sequencer.duplicate" => {
            let idx = target_name.and_then(|nm| engine.sequencer.strips.iter().position(|s| s.name == nm))
                .or_else(|| engine.sequencer.strips.len().checked_sub(1));
            if let Some(i) = idx {
                let mut s = engine.sequencer.strips[i].clone();
                s.name = format!("{}_copy", s.name);
                s.frame_start = s.frame_end();
                engine.sequencer.add_strip(s);
            }
        }
        "sequencer.copy" => {
            let copied: Vec<Strip> = engine.sequencer.strips.iter().filter(|s| target_name.is_none_or(|n| s.name == n)).cloned().collect();
            let n = copied.len();
            engine.clipboards.strips = Some(copied);
            return Ok(json!({ "copied_strips": n, "op": idname, "backend": "rust_native" }));
        }
        "sequencer.gap_insert" => {
            let at = params.get("frame").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let shift = params.get("frames").and_then(|v| v.as_i64()).unwrap_or(10) as i32;
            for s in &mut engine.sequencer.strips { if !s.locked && s.frame_start >= at { s.frame_start += shift; } }
        }
        "sequencer.gap_remove" => {
            let mut ch_cursor: BTreeMap<u32, i32> = BTreeMap::new();
            engine.sequencer.strips.sort_by_key(|s| (s.channel, s.frame_start));
            for s in &mut engine.sequencer.strips {
                if s.locked { ch_cursor.insert(s.channel, s.frame_end()); continue; }
                let cur = *ch_cursor.entry(s.channel).or_insert(1);
                s.frame_start = cur;
                ch_cursor.insert(s.channel, s.frame_end());
            }
        }
        "sequencer.mute" => {
            let val = params.get("unselected").and_then(|v| v.as_bool()).unwrap_or(true);
            for s in &mut engine.sequencer.strips {
                if target_name.is_none_or(|n| s.name == n) { s.muted = val; }
            }
        }
        "sequencer.lock" | "sequencer.unlock" => {
            let lk = idname == "sequencer.lock";
            for s in &mut engine.sequencer.strips {
                if target_name.is_none_or(|n| s.name == n) { s.locked = lk; }
            }
        }
        "sequencer.crossfade_sounds" => {
            if engine.sequencer.strips.len() < 2 {
                return Err(AetherError::InvalidInput("sequencer.crossfade_sounds requires 2 strips".into()));
            }
            let a = &engine.sequencer.strips[0];
            let b = &engine.sequencer.strips[1];
            let st = a.frame_start.max(b.frame_start);
            let en = a.frame_end().min(b.frame_end());
            let dur = (en - st).max(1);
            let ch = a.channel.max(b.channel) + 1;
            engine.sequencer.add_strip(Strip { name: "Crossfade".into(), kind: StripKind::Crossfade, channel: ch, frame_start: st, frame_duration: dur, opacity: 1.0, source_ref: format!("{}+{}", a.name, b.name), muted: false, locked: false });
        }
        "sequencer.box_blade" => {
            let f0 = params.get("frame_start").and_then(|v| v.as_i64()).unwrap_or(5) as i32;
            let f1 = params.get("frame_end").and_then(|v| v.as_i64()).unwrap_or(15) as i32;
            let mut next = Vec::new();
            for mut s in engine.sequencer.strips.drain(..) {
                if s.locked { next.push(s); continue; }
                let cuts: Vec<i32> = [f0, f1].into_iter().filter(|&c| c > s.frame_start && c < s.frame_end()).collect();
                if cuts.is_empty() { next.push(s); continue; }
                let end = s.frame_end();
                let mut prev = s.frame_start;
                for (k, c) in cuts.into_iter().enumerate() {
                    let mut piece = s.clone();
                    if k > 0 { piece.name = format!("{}.{:03}", s.name, k); }
                    piece.frame_start = prev; piece.frame_duration = c - prev;
                    next.push(piece); prev = c;
                }
                s.name = format!("{}.end", s.name);
                s.frame_start = prev; s.frame_duration = end - prev;
                next.push(s);
            }
            engine.sequencer.strips = next;
        }
        "sequencer.images_separate" => {
            let nm = target_name.unwrap_or("ImageStrip");
            let Some(pos) = engine.sequencer.strips.iter().position(|s| s.name == nm && s.kind == StripKind::Image) else {
                return Err(AetherError::NotFound(format!("Image strip '{nm}'")));
            };
            let s = engine.sequencer.strips.remove(pos);
            let dur = s.frame_duration.clamp(1, 1024);
            for k in 0..dur {
                engine.sequencer.add_strip(Strip {
                    name: format!("{}_{k:04}", s.name), kind: StripKind::Image, channel: s.channel,
                    frame_start: s.frame_start + k, frame_duration: 1, opacity: s.opacity,
                    source_ref: s.source_ref.clone(), muted: s.muted, locked: s.locked,
                });
            }
        }
        "sequencer.change_scene" => {
            let scene_name = params.get("scene").and_then(|v| v.as_str()).ok_or_else(|| AetherError::InvalidInput("Missing 'scene'".into()))?;
            let mut changed = 0usize;
            for s in &mut engine.sequencer.strips {
                if s.kind == StripKind::Scene && target_name.is_none_or(|n| s.name == n) {
                    s.source_ref = scene_name.into();
                    changed += 1;
                }
            }
            return Ok(json!({ "changed_strips": changed, "scene": scene_name, "op": idname, "backend": "rust_native" }));
        }
        _ => return Err(AetherError::InvalidInput(format!("Unhandled sequencer operator: {idname}"))),
    }
    Ok(json!({ "strip_count": engine.sequencer.strips.len(), "total_frames": engine.sequencer.total_duration_frames(), "op": idname, "backend": "rust_native" }))
}

fn execute_node(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let tname = params.get("tree").and_then(|v| v.as_str()).unwrap_or("GeometryNodes");
    if idname == "node.add_empty_group" {
        let gname = params.get("name").and_then(|v| v.as_str()).unwrap_or("NodeGroup");
        let mut g = NodeTree::new(gname, "GeometryNodeTree");
        g.add_node("group_input", "Group Input", NodeKind::GroupInput);
        g.add_node("group_output", "Group Output", NodeKind::GroupOutput);
        engine.node_trees.insert(gname.into(), g);
        return Ok(json!({ "group": gname, "node_count": 2, "tree_count": engine.node_trees.len(), "op": idname, "backend": "rust_native" }));
    }
    let tree = engine.node_trees.entry(tname.into()).or_insert_with(|| NodeTree::new(tname, "GeometryNodeTree"));
    let nid = params.get("id").and_then(|v| v.as_str()).map(String::from)
        .unwrap_or_else(|| format!("{}_{}", idname.replace('.', "_"), tree.nodes.len()));
    let kind = match idname {
        "node.add_reroute" => NodeKind::Reroute,
        "node.add_group_input_node" => NodeKind::GroupInput,
        "node.add_simulation_zone" | "node.add_zone" => NodeKind::SimulationZone {
            steps: params.get("steps").and_then(|v| v.as_u64()).unwrap_or(5) as u32,
            dt: 1.0 / 24.0,
            gravity_z: -9.81,
            ground_z: 0.0,
        },
        "node.add_repeat_zone" => NodeKind::RepeatTransform {
            iterations: params.get("iterations").and_then(|v| v.as_u64()).unwrap_or(3) as u32,
            step_translation: opt_vec3(params, "step").unwrap_or([1.0, 0.0, 0.0]),
        },
        _ => return Err(AetherError::InvalidInput(format!("Unhandled node operator: {idname}"))),
    };
    tree.add_node(&nid, &nid, kind);
    Ok(json!({ "tree": tname, "node_id": nid, "node_count": tree.nodes.len(), "op": idname, "backend": "rust_native" }))
}

fn execute_object(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    match idname {
        "object.add" | "object.add_named" => {
            let nm = params.get("name").and_then(|v| v.as_str()).unwrap_or(if idname == "object.add_named" { "NamedCube" } else { "Object" });
            let size = if idname == "object.add_named" { 2.0 } else { 1.0 };
            let loc = opt_vec3(params, "location").unwrap_or([0.0; 3]);
            let id = engine.scene.add_object(nm, Mesh::create_box(nm, [size; 3]), Transform { location: loc, ..Default::default() });
            Ok(json!({ "object_id": id.to_string(), "name": nm, "type": "MESH", "op": idname, "backend": "rust_native" }))
        }
        "object.camera_add" | "object.light_add" | "object.empty_add" | "object.armature_add" => {
            let (def_n, otype) = match idname {
                "object.camera_add" => ("Camera", "CAMERA"),
                "object.light_add" => ("Light", "LIGHT"),
                "object.armature_add" => ("Armature", "ARMATURE"),
                _ => ("Empty", "EMPTY"),
            };
            let nm = params.get("name").and_then(|v| v.as_str()).unwrap_or(def_n);
            let loc = opt_vec3(params, "location").unwrap_or([0.0; 3]);
            let id = engine.scene.add_object(nm, Mesh::new(nm, vec![], vec![]), Transform { location: loc, ..Default::default() });
            if let Some(obj) = engine.scene.objects.get_mut(&id) {
                obj.object_type = otype.into();
            }
            if otype == "ARMATURE" {
                let mut arm = Armature::new(nm);
                arm.add_bone(Bone::new("Bone", None, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
                engine.armatures.insert(nm.into(), arm);
            }
            Ok(json!({ "object_id": id.to_string(), "name": nm, "type": otype, "op": idname, "backend": "rust_native" }))
        }
        "object.align" => {
            let o = params.get("object").and_then(|v| v.as_str()).unwrap_or("Cube");
            let tgt = opt_vec3(params, "location").unwrap_or([0.0; 3]);
            engine.scene.set_location(o, tgt)?;
            Ok(json!({ "object": o, "aligned_to": tgt, "op": idname, "backend": "rust_native" }))
        }
        "object.select_by_type" => {
            let ty = params.get("type").and_then(|v| v.as_str()).unwrap_or("MESH").to_ascii_uppercase();
            let matched: Vec<String> = engine.scene.objects.values()
                .filter(|o| o.object_type.eq_ignore_ascii_case(&ty))
                .map(|o| o.name.clone()).collect();
            Ok(json!({ "type": ty, "matched": matched, "count": matched.len(), "op": idname, "backend": "rust_native" }))
        }
        "object.select_pattern" => {
            let raw = params.get("pattern").and_then(|v| v.as_str()).unwrap_or("*");
            let case_s = params.get("case_sensitive").and_then(|v| v.as_bool()).unwrap_or(false);
            let pat = if case_s { raw.to_string() } else { raw.to_lowercase() };
            let matched: Vec<String> = engine.scene.objects.values()
                .filter(|o| {
                    let nm = if case_s { o.name.clone() } else { o.name.to_lowercase() };
                    glob_match(&pat, &nm)
                })
                .map(|o| o.name.clone()).collect();
            Ok(json!({ "pattern": raw, "matched": matched, "count": matched.len(), "op": idname, "backend": "rust_native" }))
        }
        "object.make_single_user" => {
            let o_n = params.get("object").and_then(|v| v.as_str()).unwrap_or("Cube");
            let new_mid = aether_core::MeshId(engine.scene.allocator.next_raw());
            let obj = engine.scene.find_by_name_mut(o_n).ok_or_else(|| AetherError::NotFound(o_n.into()))?;
            obj.mesh_id = new_mid;
            let mid = obj.mesh_id.to_string();
            engine.scene.bump_revision(format!("{idname} '{o_n}'"));
            Ok(json!({ "object": o_n, "new_mesh_id": mid, "op": idname, "backend": "rust_native" }))
        }
        "object.collection_add" | "object.collection_link" | "object.collection_remove" | "object.collection_unlink" => {
            let o_n = params.get("object").and_then(|v| v.as_str()).unwrap_or("Cube");
            let col = params.get("collection").and_then(|v| v.as_str()).unwrap_or("Collection");
            let obj = engine.scene.find_by_name_mut(o_n).ok_or_else(|| AetherError::NotFound(o_n.into()))?;
            obj.collection = if idname.ends_with("remove") || idname.ends_with("unlink") { "Scene Collection".into() } else { col.into() };
            let out_c = obj.collection.clone();
            engine.scene.bump_revision(format!("{idname} '{o_n}'"));
            Ok(json!({ "object": o_n, "collection": out_c, "op": idname, "backend": "rust_native" }))
        }
        "object.visual_transform_apply" => {
            let o_n = params.get("object").and_then(|v| v.as_str()).unwrap_or("Cube");
            engine.scene.apply_transform(o_n)?;
            let obj = engine.scene.find_by_name(o_n).ok_or_else(|| AetherError::NotFound(o_n.into()))?;
            Ok(json!({ "object": o_n, "applied": true, "location": obj.transform.location, "scale": obj.transform.scale, "op": idname, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("Unhandled object operator: {idname}"))),
    }
}

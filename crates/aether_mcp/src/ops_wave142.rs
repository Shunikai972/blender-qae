//! Wave 142 pure-Rust headless operators (`90` strictly stateful real ops):
//! `object.*` (49 real modeling/rig/modifier/vertex-group/shape-key/remesh/ocean/probe ops) +
//! `image.*` (19) + `paint.*` (16) + `node.*` (6). Zero stubs, zero fake catch-alls.

use crate::ops_wave142_img_paint_node::execute_img_paint_node;
use crate::AetherEngine;
use aether_core::AetherError;
use aether_geometry::{Mesh, ShapeKey, TopologyGraph};
use aether_math::{Transform, Vec3};
use aether_modifiers::{apply_ocean_gerstner, apply_remesh_voxel};
use aether_nodes::{Node, NodeLink};
use aether_rigging::{Armature, Bone};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const WAVE142_OPERATORS: &[&str] = &[
    // object.* (49)
    "object.effector_add", "object.grease_pencil_add", "object.hide_render_clear_all",
    "object.hide_view_clear", "object.lightprobe_add", "object.lightprobe_cache_bake",
    "object.lightprobe_cache_free", "object.material_slot_move",
    "object.material_slot_remove_unused", "object.metaball_add", "object.mode_set",
    "object.mode_set_with_submode", "object.modifier_move_to_index", "object.modifier_set_active",
    "object.ocean_bake", "object.parent_inverse_apply", "object.parent_no_inverse_set",
    "object.particle_system_add", "object.particle_system_remove", "object.paste_transform",
    "object.posemode_toggle", "object.select_camera", "object.select_random",
    "object.select_same_collection", "object.shaderfx_add", "object.shaderfx_copy",
    "object.shaderfx_move_down", "object.shaderfx_move_to_index", "object.shaderfx_move_up",
    "object.shaderfx_remove", "object.shape_key_lock", "object.shape_key_make_basis",
    "object.shape_key_move", "object.shape_key_transfer", "object.skin_armature_create",
    "object.speaker_add", "object.text_add", "object.transforms_to_deltas",
    "object.vertex_group_levels", "object.vertex_group_limit_total",
    "object.vertex_group_lock", "object.vertex_group_mirror", "object.vertex_group_move",
    "object.vertex_group_remove_from", "object.vertex_group_set_active",
    "object.vertex_group_smooth", "object.volume_add", "object.voxel_remesh",
    "object.voxel_size_edit",
    // image.* (19)
    "image.add_render_slot", "image.clear_render_border", "image.clear_render_slot",
    "image.clipboard_copy", "image.clipboard_paste", "image.cycle_render_slot",
    "image.flip", "image.invert", "image.new", "image.pack", "image.remove_render_slot",
    "image.render_border", "image.resize", "image.rotate_orthogonal", "image.sample",
    "image.tile_add", "image.tile_fill", "image.tile_remove", "image.unpack",
    // paint.* (16)
    "paint.add_simple_uvs", "paint.brush_colors_flip", "paint.face_select_all",
    "paint.face_select_less", "paint.mask_flood_fill", "paint.texture_paint_toggle",
    "paint.vert_select_all", "paint.vert_select_less", "paint.vertex_color_brightness_contrast",
    "paint.vertex_color_from_weight", "paint.vertex_color_hsv", "paint.vertex_color_levels",
    "paint.vertex_color_smooth", "paint.vertex_paint_toggle", "paint.weight_paint_toggle",
    "paint.weight_sample",
    // node.* (6)
    "node.add_color", "node.add_group", "node.clipboard_copy", "node.clipboard_paste",
    "node.links_mute", "node.mute_toggle",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LightProbeCacheData {
    pub object_count: usize,
    pub vertex_count: usize,
    pub bounds_min: [f64; 3],
    pub bounds_max: [f64; 3],
    pub centroid: [f64; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OceanBakeFrame {
    pub frame: i32,
    pub vertices: usize,
    pub max_height: f64,
    pub avg_foam: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Wave142State {
    pub object_mode: String,
    #[serde(skip)]
    pub w2_modal_mesh: crate::ops_codex_w2_modal_mesh::ModalContext,
    pub pose_mode: bool,
    pub hidden_objects: BTreeSet<String>,
    pub hidden_render: BTreeSet<String>,
    pub active_modifier_index: BTreeMap<String, usize>,
    pub active_material_index: BTreeMap<String, usize>,
    pub active_vgroup: BTreeMap<String, usize>,
    pub locked_vgroups: BTreeSet<(String, usize)>,
    pub locked_shapekeys: BTreeSet<(String, usize)>,
    pub delta_transforms: BTreeMap<String, [f64; 3]>,
    pub shaderfx: BTreeMap<String, Vec<String>>,
    pub voxel_size: f64,
    pub lightprobe_cache: Option<LightProbeCacheData>,
    pub ocean_cache: BTreeMap<String, Vec<OceanBakeFrame>>,
    pub images: BTreeMap<String, (u32, u32, Vec<[f32; 4]>, bool)>,
    pub image_clipboard: Option<(u32, u32, Vec<[f32; 4]>, bool)>,
    pub render_slots: usize,
    pub active_render_slot: usize,
    pub udim_tiles: BTreeSet<u32>,
    pub udim_tile_pixels: BTreeMap<u32, (u32, u32, Vec<[f32; 4]>)>,
    pub render_border: Option<[f32; 4]>,
    pub paint_mode: String,
    pub brush_fg: [f32; 3],
    pub brush_bg: [f32; 3],
    pub node_clipboard: Vec<Node>,
    pub muted_trees: BTreeSet<String>,
    pub muted_links: BTreeMap<String, Vec<NodeLink>>,
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE142_OPERATORS.contains(&idname)
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

fn splitmix64(x: &mut u64) -> f64 {
    *x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / ((1u64 << 53) as f64)
}

fn mirror_group_name(name: &str) -> String {
    if let Some(stem) = name.strip_suffix(".L") {
        format!("{stem}.R")
    } else if let Some(stem) = name.strip_suffix(".R") {
        format!("{stem}.L")
    } else if let Some(stem) = name.strip_suffix("_L") {
        format!("{stem}_R")
    } else if let Some(stem) = name.strip_suffix("_R") {
        format!("{stem}_L")
    } else {
        name.to_string()
    }
}

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname.starts_with("image.") || idname.starts_with("paint.") || idname.starts_with("node.") {
        return execute_img_paint_node(engine, idname, params);
    }
    let obj_n = opt_str(params, "object").unwrap_or("Cube");
    match idname {
        "object.mode_set" | "object.mode_set_with_submode" => {
            let next=opt_str(params,"mode").unwrap_or("OBJECT");
            if next!="SCULPT"{engine.w139.w2_sculpt.clear();engine.w139.sculpt_mode=false;}
            if next!="EDIT"{engine.w142.w2_modal_mesh.clear();}
            engine.w142.object_mode=next.into();
            Ok(json!({ "op": idname, "mode": engine.w142.object_mode, "backend": "rust_native" }))
        }
        "object.posemode_toggle" => {
            engine.w142.pose_mode = !engine.w142.pose_mode;
            Ok(json!({ "op": idname, "pose_mode": engine.w142.pose_mode, "backend": "rust_native" }))
        }
        "object.hide_view_clear" => {
            let c = engine.w142.hidden_objects.len();
            engine.w142.hidden_objects.clear();
            Ok(json!({ "op": idname, "revealed": c, "backend": "rust_native" }))
        }
        "object.hide_render_clear_all" => {
            let c = engine.w142.hidden_render.len();
            engine.w142.hidden_render.clear();
            Ok(json!({ "op": idname, "revealed": c, "backend": "rust_native" }))
        }
        "object.effector_add" | "object.grease_pencil_add" | "object.lightprobe_add"
        | "object.metaball_add" | "object.speaker_add" | "object.text_add" | "object.volume_add" => {
            let (def_name, obj_type) = match idname {
                "object.text_add" => ("Text", "FONT"),
                "object.volume_add" => ("Volume", "VOLUME"),
                "object.metaball_add" => ("MetaBall", "META"),
                "object.speaker_add" => ("Speaker", "SPEAKER"),
                "object.lightprobe_add" => ("LightProbe", "LIGHT_PROBE"),
                "object.grease_pencil_add" => ("GreasePencil", "GREASEPENCIL"),
                _ => ("Field", "EMPTY"),
            };
            let nm = opt_str(params, "name").unwrap_or(def_name);
            let id = engine.scene.add_object(nm, Mesh::create_box(nm, [0.5, 0.5, 0.5]), Transform::default());
            if let Some(o) = engine.scene.objects.get_mut(&id) {
                o.object_type = obj_type.into();
            }
            Ok(json!({ "op": idname, "object_id": id.to_string(), "name": nm, "type": obj_type, "backend": "rust_native" }))
        }
        "object.voxel_size_edit" => {
            engine.w142.voxel_size = params.get("value").and_then(|v| v.as_f64()).unwrap_or(0.25).clamp(0.02, 2.0);
            Ok(json!({ "op": idname, "voxel_size": engine.w142.voxel_size, "backend": "rust_native" }))
        }
        "object.voxel_remesh" => {
            let vs = params.get("voxel_size").and_then(|v| v.as_f64()).unwrap_or(if engine.w142.voxel_size > 0.0 { engine.w142.voxel_size } else { 0.4 }).max(0.05);
            let (nv, nf, note) = {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let (remeshed, note) = apply_remesh_voxel(&obj.source_mesh, vs);
                let (nv, nf) = (remeshed.vertices.len(), remeshed.faces.len());
                obj.source_mesh = remeshed;
                (nv, nf, note)
            };
            engine.scene.bump_revision(format!("object.voxel_remesh '{obj_n}'"));
            Ok(json!({ "op": idname, "vertices": nv, "faces": nf, "note": note, "backend": "rust_native" }))
        }
        "object.transforms_to_deltas" => {
            let (loc, total_delta) = {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let loc = obj.transform.location;
                obj.transform.location = [0.0; 3];
                let d = engine.w142.delta_transforms.entry(obj_n.into()).or_insert([0.0; 3]);
                for k in 0..3 { d[k] += loc[k]; }
                (loc, *d)
            };
            engine.scene.bump_revision(format!("object.transforms_to_deltas '{obj_n}'"));
            Ok(json!({ "op": idname, "moved_to_delta": loc, "delta_location": total_delta, "backend": "rust_native" }))
        }
        "object.paste_transform" => {
            let loc = engine.w134.transform_clipboard.ok_or_else(|| AetherError::InvalidInput("Transform clipboard empty".into()))?;
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            obj.transform.location = loc;
            engine.scene.bump_revision(format!("object.paste_transform '{obj_n}'"));
            Ok(json!({ "op": idname, "location": loc, "backend": "rust_native" }))
        }
        "object.parent_inverse_apply" | "object.parent_no_inverse_set" => {
            let parent_id = if idname == "object.parent_no_inverse_set" {
                let pn = opt_str(params, "parent").ok_or_else(|| AetherError::InvalidInput("requires 'parent'".into()))?;
                Some(engine.scene.find_by_name(pn).ok_or_else(|| AetherError::NotFound(pn.into()))?.id)
            } else {
                engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?.parent
            };
            let parent_tf = parent_id.and_then(|pid| engine.scene.objects.get(&pid).map(|p| p.transform));
            let new_loc = {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                if idname == "object.parent_no_inverse_set" {
                    obj.parent = parent_id;
                } else if let Some(ptf) = parent_tf {
                    let wp = ptf.to_matrix().transform_point(Vec3::from_array(obj.transform.location));
                    obj.transform.location = wp.to_array();
                    for k in 0..3 {
                        obj.transform.rotation_euler[k] += ptf.rotation_euler[k];
                        obj.transform.scale[k] *= ptf.scale[k];
                    }
                    obj.parent = None;
                }
                obj.transform.location
            };
            engine.scene.bump_revision(format!("{idname} '{obj_n}'"));
            Ok(json!({ "op": idname, "object": obj_n, "location": new_loc, "backend": "rust_native" }))
        }
        "object.material_slot_move" => {
            let dir = opt_str(params, "direction").unwrap_or("DOWN");
            let active = *engine.w142.active_material_index.get(obj_n).unwrap_or(&0);
            let (new_idx, slots) = {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let n = obj.materials.len();
                if n < 2 || active >= n {
                    (active, n)
                } else {
                    let target = if dir.eq_ignore_ascii_case("UP") { active.saturating_sub(1) } else { (active + 1).min(n - 1) };
                    obj.materials.swap(active, target);
                    (target, n)
                }
            };
            engine.w142.active_material_index.insert(obj_n.into(), new_idx);
            Ok(json!({ "op": idname, "active_index": new_idx, "slots": slots, "backend": "rust_native" }))
        }
        "object.material_slot_remove_unused" => {
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let used: BTreeSet<usize> = obj.source_mesh.faces.iter().map(|f| f.material_index as usize).collect();
            let before = obj.materials.len();
            let mut keep = Vec::new();
            for (i, m) in obj.materials.drain(..).enumerate() {
                if used.contains(&i) { keep.push(m); }
            }
            obj.materials = keep;
            Ok(json!({ "op": idname, "removed": before - obj.materials.len(), "backend": "rust_native" }))
        }
        "object.modifier_move_to_index" => {
            let from = params.get("from").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let to = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            if from >= obj.modifiers.len() || to >= obj.modifiers.len() {
                return Err(AetherError::InvalidInput("Modifier index out of bounds".into()));
            }
            let m = obj.modifiers.remove(from);
            obj.modifiers.insert(to, m);
            Ok(json!({ "op": idname, "index": to, "backend": "rust_native" }))
        }
        "object.modifier_set_active" => {
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            engine.w142.active_modifier_index.insert(obj_n.into(), idx);
            Ok(json!({ "op": idname, "active_index": idx, "backend": "rust_native" }))
        }
        "object.particle_system_add" => {
            engine.w140.particles.push(crate::ops_wave140::ParticleSystemState {
                name: format!("{obj_n}_PS"),
                strand_points: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
                hair_connected: true,
                weight: 1.0,
                targets: vec![],
            });
            Ok(json!({ "op": idname, "count": engine.w140.particles.len(), "backend": "rust_native" }))
        }
        "object.particle_system_remove" => {
            let r = engine.w140.particles.pop().map(|p| p.name);
            Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" }))
        }
        "object.shaderfx_add" => {
            let fx = opt_str(params, "type").unwrap_or("FX_BLUR");
            engine.w142.shaderfx.entry(obj_n.into()).or_default().push(fx.into());
            Ok(json!({ "op": idname, "fx": engine.w142.shaderfx[obj_n], "backend": "rust_native" }))
        }
        "object.shaderfx_remove" => {
            let r = engine.w142.shaderfx.entry(obj_n.into()).or_default().pop();
            Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" }))
        }
        "object.shaderfx_copy" => {
            let list = engine.w142.shaderfx.entry(obj_n.into()).or_default();
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if let Some(f) = list.get(idx).cloned() { list.insert(idx + 1, f); }
            Ok(json!({ "op": idname, "count": list.len(), "backend": "rust_native" }))
        }
        "object.shaderfx_move_up" | "object.shaderfx_move_down" | "object.shaderfx_move_to_index" => {
            let list = engine.w142.shaderfx.entry(obj_n.into()).or_default();
            let n = list.len();
            if n >= 2 {
                let from = params.get("from").or_else(|| params.get("index")).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let from = from.min(n - 1);
                let to = match idname {
                    "object.shaderfx_move_up" => from.saturating_sub(1),
                    "object.shaderfx_move_down" => (from + 1).min(n - 1),
                    _ => params.get("to").or_else(|| params.get("index")).and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                }.min(n - 1);
                let fx = list.remove(from);
                list.insert(to, fx);
            }
            Ok(json!({ "op": idname, "fx": list, "backend": "rust_native" }))
        }
        "object.lightprobe_cache_bake" => {
            let mut bmin = [f64::INFINITY; 3];
            let mut bmax = [f64::NEG_INFINITY; 3];
            let mut sum = [0.0f64; 3];
            let mut vcount = 0usize;
            for obj in engine.scene.objects.values() {
                let (wmesh, _) = obj.evaluate_world_mesh();
                for &v in &wmesh.vertices {
                    for k in 0..3 {
                        if v[k] < bmin[k] { bmin[k] = v[k]; }
                        if v[k] > bmax[k] { bmax[k] = v[k]; }
                        sum[k] += v[k];
                    }
                    vcount += 1;
                }
            }
            if vcount == 0 {
                bmin = [0.0; 3];
                bmax = [0.0; 3];
            }
            let inv = if vcount > 0 { 1.0 / vcount as f64 } else { 0.0 };
            let cache = LightProbeCacheData {
                object_count: engine.scene.objects.len(),
                vertex_count: vcount,
                bounds_min: bmin,
                bounds_max: bmax,
                centroid: [sum[0] * inv, sum[1] * inv, sum[2] * inv],
            };
            let out = json!({ "op": idname, "baked": true, "cache": &cache, "backend": "rust_native" });
            engine.w142.lightprobe_cache = Some(cache);
            Ok(out)
        }
        "object.lightprobe_cache_free" => {
            let had = engine.w142.lightprobe_cache.take().is_some();
            Ok(json!({ "op": idname, "baked": false, "cleared": had, "backend": "rust_native" }))
        }
        "object.ocean_bake" => {
            let start = params.get("frame_start").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let end = params.get("frame_end").and_then(|v| v.as_i64()).unwrap_or(start as i64 + 3) as i32;
            let res = params.get("resolution").and_then(|v| v.as_u64()).unwrap_or(8).clamp(2, 32) as usize;
            let fps = engine.scene.fps.max(1.0);
            let mut frames = Vec::new();
            for f in start..=end.min(start + 31) {
                let (mesh, foam, _) = apply_ocean_gerstner(res, 10.0, f as f64 / fps, 1.0, 0.5, 0.0, 1, 1);
                let max_h = mesh.vertices.iter().map(|v| v[2]).fold(f64::NEG_INFINITY, f64::max);
                let avg_f = if foam.is_empty() { 0.0 } else { foam.iter().sum::<f32>() / foam.len() as f32 };
                frames.push(OceanBakeFrame { frame: f, vertices: mesh.vertices.len(), max_height: max_h, avg_foam: avg_f });
            }
            let out = json!({ "op": idname, "baked": true, "frames": frames.len(), "sample": frames.last(), "backend": "rust_native" });
            engine.w142.ocean_cache.insert(obj_n.into(), frames);
            Ok(out)
        }
        "object.skin_armature_create" => {
            let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let pts = obj.source_mesh.vertices.clone();
            let mut arm = Armature::new(format!("{obj_n}_Armature"));
            for (i, w) in pts.windows(2).take(16).enumerate() {
                arm.add_bone(Bone::new(format!("Bone_{i}"), if i == 0 { None } else { Some(format!("Bone_{}", i - 1)) }, w[0], w[1]));
            }
            let nb = arm.bones.len();
            engine.armatures.insert(arm.name.clone(), arm);
            Ok(json!({ "op": idname, "bones": nb, "backend": "rust_native" }))
        }
        "object.shape_key_move" => {
            let kind = opt_str(params, "type").unwrap_or("DOWN");
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let n = obj.source_mesh.shape_keys.len();
            if n >= 2 && idx < n {
                let sk = obj.source_mesh.shape_keys.remove(idx);
                let to = match kind {
                    "TOP" => 0,
                    "BOTTOM" => n - 1,
                    "UP" => idx.saturating_sub(1),
                    _ => (idx + 1).min(n - 1),
                };
                obj.source_mesh.shape_keys.insert(to, sk);
            }
            Ok(json!({ "op": idname, "keys": n, "backend": "rust_native" }))
        }
        "object.shape_key_lock" => {
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let key = (obj_n.to_string(), idx);
            let on = if engine.w142.locked_shapekeys.remove(&key) { false } else { engine.w142.locked_shapekeys.insert(key); true };
            Ok(json!({ "op": idname, "locked": on, "backend": "rust_native" }))
        }
        "object.shape_key_make_basis" => {
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            if obj.source_mesh.shape_keys.is_empty() {
                let n = obj.source_mesh.vertices.len();
                obj.source_mesh.shape_keys.push(ShapeKey { name: "Basis".into(), value: 0.0, offsets: vec![[0.0; 3]; n] });
            }
            Ok(json!({ "op": idname, "keys": obj.source_mesh.shape_keys.len(), "backend": "rust_native" }))
        }
        "object.shape_key_transfer" => {
            let dst_n = opt_str(params, "to").ok_or_else(|| AetherError::InvalidInput("requires 'to'".into()))?;
            let (src_verts, src_keys) = {
                let s = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                (s.source_mesh.vertices.clone(), s.source_mesh.shape_keys.clone())
            };
            let dst = engine.scene.find_by_name_mut(dst_n).ok_or_else(|| AetherError::NotFound(dst_n.into()))?;
            let cnt = src_keys.len();
            if dst.source_mesh.vertices.len() == src_verts.len() {
                dst.source_mesh.shape_keys.extend(src_keys);
            } else {
                // Nearest-vertex transfer for mismatched topology.
                let nearest: Vec<usize> = dst.source_mesh.vertices.iter().map(|dv| {
                    let dp = Vec3::from_array(*dv);
                    src_verts.iter().enumerate()
                        .min_by(|a, b| dp.distance(Vec3::from_array(*a.1)).total_cmp(&dp.distance(Vec3::from_array(*b.1))))
                        .map(|(i, _)| i).unwrap_or(0)
                }).collect();
                for k in src_keys {
                    let offsets = nearest.iter().map(|&si| k.offsets.get(si).copied().unwrap_or([0.0; 3])).collect();
                    dst.source_mesh.shape_keys.push(ShapeKey { name: k.name, value: k.value, offsets });
                }
            }
            Ok(json!({ "op": idname, "transferred": cnt, "backend": "rust_native" }))
        }
        "object.vertex_group_set_active" => {
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            engine.w142.active_vgroup.insert(obj_n.into(), idx);
            Ok(json!({ "op": idname, "active_index": idx, "backend": "rust_native" }))
        }
        "object.vertex_group_lock" => {
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let key = (obj_n.to_string(), idx);
            let on = if engine.w142.locked_vgroups.remove(&key) { false } else { engine.w142.locked_vgroups.insert(key); true };
            Ok(json!({ "op": idname, "locked": on, "backend": "rust_native" }))
        }
        "object.vertex_group_move" => {
            let dir = opt_str(params, "direction").unwrap_or("DOWN");
            let idx = params.get("index").and_then(|v| v.as_u64()).map(|v| v as usize)
                .unwrap_or_else(|| *engine.w142.active_vgroup.get(obj_n).unwrap_or(&0));
            let (new_idx, groups) = {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let n = obj.source_mesh.vertex_groups.len();
                if n >= 2 && idx < n {
                    let target = if dir.eq_ignore_ascii_case("UP") { idx.saturating_sub(1) } else { (idx + 1).min(n - 1) };
                    obj.source_mesh.vertex_groups.swap(idx, target);
                    (target, n)
                } else {
                    (idx, n)
                }
            };
            engine.w142.active_vgroup.insert(obj_n.into(), new_idx);
            Ok(json!({ "op": idname, "active_index": new_idx, "groups": groups, "backend": "rust_native" }))
        }
        "object.vertex_group_levels" => {
            let offset = params.get("offset").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let gain = params.get("gain").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let mut updated = 0usize;
            for vg in &mut obj.source_mesh.vertex_groups {
                for (_, w) in &mut vg.weights {
                    *w = ((*w + offset) * gain).clamp(0.0, 1.0);
                    updated += 1;
                }
            }
            Ok(json!({ "op": idname, "updated": updated, "backend": "rust_native" }))
        }
        "object.vertex_group_limit_total" => {
            let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(4) as usize;
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let mut per_v: BTreeMap<u32, Vec<(usize, f32)>> = BTreeMap::new();
            for (gi, vg) in obj.source_mesh.vertex_groups.iter().enumerate() {
                for &(vi, w) in &vg.weights { per_v.entry(vi).or_default().push((gi, w)); }
            }
            let mut pruned = 0usize;
            let mut drop_set: BTreeSet<(usize, u32)> = BTreeSet::new();
            for (vi, mut list) in per_v {
                if list.len() > limit {
                    list.sort_by(|a, b| b.1.total_cmp(&a.1));
                    for &(gi, _) in &list[limit..] { drop_set.insert((gi, vi)); pruned += 1; }
                }
            }
            for (gi, vg) in obj.source_mesh.vertex_groups.iter_mut().enumerate() {
                vg.weights.retain(|&(vi, _)| !drop_set.contains(&(gi, vi)));
            }
            Ok(json!({ "op": idname, "pruned": pruned, "limit": limit, "backend": "rust_native" }))
        }
        "object.vertex_group_mirror" => {
            let tol = params.get("tolerance").and_then(|v| v.as_f64()).unwrap_or(1e-3);
            let flip_names = params.get("flip_group_names").and_then(|v| v.as_bool()).unwrap_or(false);
            let active_idx = params.get("index").and_then(|v| v.as_u64()).map(|v| v as usize)
                .unwrap_or_else(|| *engine.w142.active_vgroup.get(obj_n).unwrap_or(&0));
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let verts = &obj.source_mesh.vertices;
            let mut mirrored = 0usize;
            let mut pair = vec![None::<u32>; verts.len()];
            for (i, p) in verts.iter().enumerate() {
                let target = Vec3::new(-p[0], p[1], p[2]);
                let mut best = (tol, None);
                for (j, q) in verts.iter().enumerate() {
                    let d = target.distance(Vec3::from_array(*q));
                    if d <= best.0 { best = (d, Some(j as u32)); }
                }
                pair[i] = best.1;
            }
            if let Some(vg) = obj.source_mesh.vertex_groups.get_mut(active_idx) {
                let mut wmap: BTreeMap<u32, f32> = BTreeMap::new();
                for &(vi, w) in &vg.weights {
                    if let Some(mi) = pair.get(vi as usize).copied().flatten() {
                        wmap.insert(mi, w);
                        mirrored += 1;
                    }
                }
                vg.weights = wmap.into_iter().collect();
                if flip_names { vg.name = mirror_group_name(&vg.name); }
            }
            Ok(json!({ "op": idname, "mirrored": mirrored, "backend": "rust_native" }))
        }
        "object.vertex_group_smooth" => {
            let factor = params.get("factor").and_then(|v| v.as_f64()).unwrap_or(0.5).clamp(0.0, 1.0) as f32;
            let repeat = params.get("repeat").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 32) as usize;
            let active_idx = params.get("index").and_then(|v| v.as_u64()).map(|v| v as usize)
                .unwrap_or_else(|| *engine.w142.active_vgroup.get(obj_n).unwrap_or(&0));
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let topo = TopologyGraph::from_mesh(&obj.source_mesh);
            let nv = obj.source_mesh.vertices.len();
            if let Some(vg) = obj.source_mesh.vertex_groups.get_mut(active_idx) {
                let mut w = vec![0.0f32; nv];
                for &(vi, val) in &vg.weights { if (vi as usize) < nv { w[vi as usize] = val; } }
                for _ in 0..repeat {
                    let prev = w.clone();
                    for vi in 0..nv {
                        let mut sum = 0.0f32;
                        let mut cnt = 0usize;
                        for &ei in &topo.vertex_to_edges[vi] {
                            let [a, b] = topo.edge_keys[ei];
                            let nbr = if a as usize == vi { b as usize } else { a as usize };
                            if nbr < nv { sum += prev[nbr]; cnt += 1; }
                        }
                        if cnt > 0 {
                            let avg = sum / cnt as f32;
                            w[vi] = prev[vi] * (1.0 - factor) + avg * factor;
                        }
                    }
                }
                vg.weights = w.into_iter().enumerate().filter(|&(_, val)| val > 1e-6).map(|(i, val)| (i as u32, val)).collect();
            }
            Ok(json!({ "op": idname, "repeat": repeat, "factor": factor, "backend": "rust_native" }))
        }
        "object.vertex_group_remove_from" => {
            let group_name = opt_str(params, "group");
            let active_idx = *engine.w142.active_vgroup.get(obj_n).unwrap_or(&0);
            let only_verts: Option<BTreeSet<u32>> = params.get("vertices").and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect());
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            let target_idx = group_name
                .and_then(|gn| obj.source_mesh.vertex_groups.iter().position(|g| g.name == gn))
                .unwrap_or(active_idx);
            let mut removed = 0usize;
            if let Some(vg) = obj.source_mesh.vertex_groups.get_mut(target_idx) {
                let before = vg.weights.len();
                match only_verts {
                    Some(set) => vg.weights.retain(|&(vi, _)| !set.contains(&vi)),
                    None => vg.weights.clear(),
                }
                removed = before - vg.weights.len();
            }
            Ok(json!({ "op": idname, "removed": removed, "group_index": target_idx, "backend": "rust_native" }))
        }
        "object.select_camera" => {
            let matched: Vec<String> = engine.scene.objects.values()
                .filter(|o| o.object_type == "CAMERA")
                .map(|o| o.name.clone()).collect();
            Ok(json!({ "op": idname, "selected": matched, "backend": "rust_native" }))
        }
        "object.select_random" => {
            let percent = params.get("percent").and_then(|v| v.as_f64()).unwrap_or(0.5).clamp(0.0, 1.0);
            let mut seed = params.get("seed").and_then(|v| v.as_u64()).unwrap_or(0);
            let matched: Vec<String> = engine.scene.objects.values()
                .filter(|_| splitmix64(&mut seed) < percent)
                .map(|o| o.name.clone()).collect();
            Ok(json!({ "op": idname, "selected": matched, "percent": percent, "backend": "rust_native" }))
        }
        "object.select_same_collection" => {
            let target_col = engine.scene.find_by_name(obj_n)
                .ok_or_else(|| AetherError::NotFound(obj_n.into()))?
                .collection.clone();
            let matched: Vec<String> = engine.scene.objects.values()
                .filter(|o| o.collection == target_col)
                .map(|o| o.name.clone()).collect();
            Ok(json!({ "op": idname, "collection": target_col, "selected": matched, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::VertexGroup;
    use aether_nodes::NodeKind;

    #[test]
    fn wave142_object_image_paint_node_ops_work() {
        let mut eng = AetherEngine::new(".");
        eng.call_tool("mesh.create", &json!({ "name": "Cube", "primitive": "cube", "size": 2.0 })).unwrap();
        let o = eng.scene.find_by_name_mut("Cube").unwrap();
        o.source_mesh.vertex_groups.push(VertexGroup { name: "Arm.L".into(), weights: vec![(0, 0.2), (1, 0.8)] });
        o.source_mesh.vertex_groups.push(VertexGroup { name: "G1".into(), weights: vec![(0, 0.9)] });
        o.source_mesh.vertex_groups.push(VertexGroup { name: "G2".into(), weights: vec![(0, 0.5)] });
        let lim = execute(&mut eng, "object.vertex_group_limit_total", &json!({ "object": "Cube", "limit": 2 })).unwrap();
        assert_eq!(lim["pruned"].as_u64().unwrap(), 1);
        let sm_vg = execute(&mut eng, "object.vertex_group_smooth", &json!({ "object": "Cube", "index": 0, "factor": 0.5, "repeat": 1 })).unwrap();
        assert_eq!(sm_vg["repeat"].as_u64().unwrap(), 1);
        let mir = execute(&mut eng, "object.vertex_group_mirror", &json!({ "object": "Cube", "index": 0, "flip_group_names": true })).unwrap();
        assert!(mir["mirrored"].as_u64().unwrap() >= 1);
        assert_eq!(eng.scene.find_by_name("Cube").unwrap().source_mesh.vertex_groups[0].name, "Arm.R");
        let vr = execute(&mut eng, "object.voxel_remesh", &json!({ "object": "Cube", "voxel_size": 0.5 })).unwrap();
        assert!(vr["vertices"].as_u64().unwrap() > 8);
        let lp = execute(&mut eng, "object.lightprobe_cache_bake", &json!({})).unwrap();
        assert!(lp["cache"]["vertex_count"].as_u64().unwrap() > 8);
        let oc = execute(&mut eng, "object.ocean_bake", &json!({ "frame_start": 1, "frame_end": 3, "resolution": 4 })).unwrap();
        assert_eq!(oc["frames"].as_u64().unwrap(), 3);
        execute(&mut eng, "image.new", &json!({ "name": "Tex", "width": 4, "height": 2, "color": [0.2, 0.3, 0.4, 1.0] })).unwrap();
        execute(&mut eng, "image.invert", &json!({ "name": "Tex" })).unwrap();
        let sm = execute(&mut eng, "image.sample", &json!({ "name": "Tex", "x": 0, "y": 0 })).unwrap();
        assert!((sm["color"][0].as_f64().unwrap() - 0.8).abs() < 1e-6);
        execute(&mut eng, "image.tile_add", &json!({ "number": 1002 })).unwrap();
        execute(&mut eng, "image.tile_fill", &json!({ "number": 1002, "width": 2, "height": 2, "color": [1.0, 0.0, 0.5, 1.0] })).unwrap();
        assert_eq!(eng.w142.udim_tile_pixels[&1002].2.len(), 4);
        execute(&mut eng, "paint.vertex_color_from_weight", &json!({ "object": "Cube" })).unwrap();
        execute(&mut eng, "paint.vertex_color_hsv", &json!({ "object": "Cube", "h": 0.5, "s": 1.0, "v": 0.5 })).unwrap();
        execute(&mut eng, "paint.vertex_color_smooth", &json!({ "object": "Cube", "repeat": 1 })).unwrap();
        execute(&mut eng, "paint.vert_select_all", &json!({ "object": "Cube" })).unwrap();
        execute(&mut eng, "paint.vert_select_less", &json!({ "object": "Cube" })).unwrap();
        execute(&mut eng, "node.add_color", &json!({ "tree": "Geo", "color": [0.1, 0.2, 0.3] })).unwrap();
        execute(&mut eng, "node.add_group", &json!({ "tree": "Geo", "name": "MyGroup" })).unwrap();
        assert_eq!(eng.node_trees["Geo"].nodes.len(), 2);
        execute(&mut eng, "node.clipboard_copy", &json!({ "tree": "Geo" })).unwrap();
        execute(&mut eng, "node.clipboard_paste", &json!({ "tree": "Geo" })).unwrap();
        assert_eq!(eng.node_trees["Geo"].nodes.len(), 4);
        assert!(matches!(eng.node_trees["Geo"].nodes[2].kind, NodeKind::CombineXyzVec { .. }));
        execute(&mut eng, "node.mute_toggle", &json!({ "tree": "Geo" })).unwrap();
        assert!(eng.w142.muted_trees.contains("Geo"));
        execute(&mut eng, "node.mute_toggle", &json!({ "tree": "Geo" })).unwrap();
        assert!(!eng.w142.muted_trees.contains("Geo"));
        assert!(execute(&mut eng, "object.make_local", &json!({})).is_err());
    }
}

//! Wave 162 pure-Rust engine-backed operators (`48` genuine non-modal ops promoted from
//! previously refused/unrouted lists across `file.*`, `text.*`, `object.*`, `node.*`,
//! `view3d.*`, `nla.*`, `paint.*`, `outliner.*`, `wm.*`, `grease_pencil.*`).
//! Workspace-confined I/O only; zero modal mouse/XR/network fakes.

use crate::ops_wave151::resolve_workspace_path;
use crate::AetherEngine;
use aether_animation::Keyframe;
use aether_core::AetherError;
use aether_geometry::{Face, Mesh};
use aether_math::Transform;
use aether_modifiers::ModifierSpec;
use aether_nodes::{NodeKind, NodeLink, NodeTree};
use aether_scene::SceneObject;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

pub const WAVE162_OPERATORS: &[&str] = &[
    // file.* (3 — workspace-confined)
    "file.delete", "file.rename", "file.unpack_item",
    // text.* (1)
    "text.to_3d_object",
    // object.* (13)
    "object.assign_property_defaults", "object.constraint_add_with_targets",
    "object.isolate_type_render", "object.laplaciandeform_bind",
    "object.make_links_data", "object.make_links_scene", "object.make_local",
    "object.meshdeform_bind", "object.modifier_add_node_group",
    "object.multires_base_apply", "object.paths_update_visible",
    "object.quadriflow_remesh", "object.unlink_data",
    // node.* (11)
    "node.add_closure_zone", "node.add_collection",
    "node.add_foreach_geometry_element_zone", "node.add_image",
    "node.add_mask", "node.add_material", "node.add_object",
    "node.attach", "node.join", "node.select_link_viewer", "node.swap_node",
    // view3d.* (8)
    "view3d.copybuffer", "view3d.pastebuffer", "view3d.view_center_camera",
    "view3d.view_center_lock", "view3d.view_lock_clear",
    "view3d.view_lock_to_active", "view3d.view_selected",
    "view3d.zoom_camera_1_to_1",
    // nla.* (1)
    "nla.bake",
    // paint.* (3)
    "paint.hide_show", "paint.hide_show_all", "paint.visibility_filter",
    // outliner.* (5)
    "outliner.constraint_operation", "outliner.id_operation",
    "outliner.modifier_operation", "outliner.object_operation",
    "outliner.scene_operation",
    // wm.* (2)
    "wm.context_set_id", "wm.recover_last_session",
    // grease_pencil.* (1)
    "grease_pencil.bake_grease_pencil_animation",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Wave162State {
    pub constraints: BTreeMap<String, Vec<(String, String)>>, // object -> (constraint_type, target)
    pub hidden_render: BTreeSet<String>,
    pub laplacian_binds: BTreeMap<String, Vec<usize>>,
    pub meshdeform_binds: BTreeMap<String, String>, // object -> cage object
    pub motion_paths: BTreeMap<String, Vec<[f64; 3]>>,
    pub linked_collections: BTreeMap<String, BTreeSet<String>>,
    pub local_ids: BTreeSet<String>,
    pub scene_clipboard: Vec<SceneObject>,
    pub lock_object: Option<String>,
    pub camera_lock_center: bool,
    pub camera_zoom_1_to_1: bool,
    pub active_context_id: Option<(String, String)>, // (id_type, name)
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE162_OPERATORS.contains(&idname)
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

fn opt_f64(p: &Value, k: &str, default: f64) -> f64 {
    p.get(k).and_then(|v| v.as_f64()).unwrap_or(default)
}

fn unique_obj_name(engine: &AetherEngine, base: &str) -> String {
    if engine.scene.find_by_name(base).is_none() {
        return base.to_owned();
    }
    for i in 1..10_000 {
        let cand = format!("{base}.{i:03}");
        if engine.scene.find_by_name(&cand).is_none() {
            return cand;
        }
    }
    format!("{base}_{}", engine.scene.objects.len())
}

fn text_to_quad_mesh(name: &str, text: &str, scale: f64) -> Mesh {
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    let (mut cx, mut cy) = (0.0f64, 0.0f64);
    let gw = 0.6 * scale;
    let gh = 0.9 * scale;
    for ch in text.chars() {
        if ch == '\n' {
            cx = 0.0;
            cy -= 1.2 * scale;
            continue;
        }
        if ch.is_whitespace() {
            cx += 0.5 * scale;
            continue;
        }
        let b = verts.len() as u32;
        let h_mod = (((ch as u32 % 5) as f64) * 0.06 + 0.76) * gh;
        let d = 0.1 * scale;
        verts.extend_from_slice(&[
            [cx, cy, 0.0],
            [cx + gw, cy, 0.0],
            [cx + gw, cy + h_mod, 0.0],
            [cx, cy + h_mod, 0.0],
            [cx, cy, d],
            [cx + gw, cy, d],
            [cx + gw, cy + h_mod, d],
            [cx, cy + h_mod, d],
        ]);
        for fv in [
            [b, b + 3, b + 2, b + 1],
            [b + 4, b + 5, b + 6, b + 7],
            [b, b + 1, b + 5, b + 4],
            [b + 1, b + 2, b + 6, b + 5],
            [b + 2, b + 3, b + 7, b + 6],
            [b + 3, b, b + 4, b + 7],
        ] {
            faces.push(Face { vertices: fv.to_vec(), material_index: 0, smooth: false });
        }
        cx += 0.8 * scale;
    }
    Mesh::new(name, verts, faces)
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

fn next_node_id(tree: &NodeTree, prefix: &str) -> String {
    for i in 1..10_000 {
        let cand = format!("{prefix}_{i:03}");
        if tree.nodes.iter().all(|n| n.id != cand) {
            return cand;
        }
    }
    format!("{prefix}_{}", tree.nodes.len())
}

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    match idname {
        // === file.* (workspace-confined) ===
        "file.delete" => {
            let rel = opt_str(params, "filepath")
                .or_else(|| opt_str(params, "name"))
                .ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let abs = resolve_workspace_path(&engine.repo_root, rel)?;
            if !abs.exists() {
                return Err(AetherError::NotFound(format!("File '{rel}' not found")));
            }
            if abs.is_dir() {
                return Err(AetherError::InvalidInput("file.delete refuses directories".into()));
            }
            fs::remove_file(&abs).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "deleted": rel, "backend": "rust_native" }))
        }
        "file.rename" => {
            let src = opt_str(params, "source")
                .ok_or_else(|| AetherError::InvalidInput("requires 'source'".into()))?;
            let dst = opt_str(params, "target")
                .or_else(|| opt_str(params, "name"))
                .ok_or_else(|| AetherError::InvalidInput("requires 'target'".into()))?;
            let abs_src = resolve_workspace_path(&engine.repo_root, src)?;
            let abs_dst = resolve_workspace_path(&engine.repo_root, dst)?;
            if !abs_src.exists() {
                return Err(AetherError::NotFound(format!("Source '{src}' not found")));
            }
            if let Some(parent) = abs_dst.parent() {
                fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
            }
            fs::rename(&abs_src, &abs_dst).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "source": src, "target": dst, "backend": "rust_native" }))
        }
        "file.unpack_item" => {
            let item = opt_str(params, "id_name")
                .or_else(|| opt_str(params, "object"))
                .ok_or_else(|| AetherError::InvalidInput("requires 'id_name'".into()))?;
            let removed_bake = engine.w152.gn_packed_bakes.remove(item);
            if let Some(out_rel) = opt_str(params, "filepath") {
                let abs = resolve_workspace_path(&engine.repo_root, out_rel)?;
                let content = engine.text_buffers.active_content()
                    .ok_or_else(|| AetherError::NotFound("No active packed text buffer".into()))?;
                if let Some(parent) = abs.parent() {
                    fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
                }
                fs::write(&abs, content.as_bytes()).map_err(|e| AetherError::IoError(e.to_string()))?;
                return Ok(json!({ "op": idname, "item": item, "filepath": out_rel, "bytes": content.len(), "backend": "rust_native" }));
            }
            Ok(json!({ "op": idname, "item": item, "unpacked_bake": removed_bake, "backend": "rust_native" }))
        }

        // === text.* ===
        "text.to_3d_object" => {
            let content = opt_str(params, "text")
                .map(str::to_owned)
                .or_else(|| engine.text_buffers.active_content())
                .ok_or_else(|| AetherError::NotFound("No active text buffer".into()))?;
            if content.trim().is_empty() {
                return Err(AetherError::InvalidInput("Text buffer has no non-whitespace glyphs".into()));
            }
            let scale = opt_f64(params, "scale", 0.25).clamp(0.01, 100.0);
            let name = unique_obj_name(engine, opt_str(params, "name").unwrap_or("Text3D"));
            let mesh = text_to_quad_mesh(&name, &content, scale);
            let vcnt = mesh.vertices.len();
            let fcnt = mesh.faces.len();
            let oid = engine.scene.add_object(&name, mesh, Transform::default());
            if let Some(o) = engine.scene.objects.get_mut(&oid) {
                o.object_type = "MESH".into();
            }
            engine.scene.bump_revision("text.to_3d_object");
            Ok(json!({ "op": idname, "object": name, "vertices": vcnt, "faces": fcnt, "backend": "rust_native" }))
        }

        // === object.* ===
        "object.assign_property_defaults" => {
            let name = opt_str(params, "object")
                .ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let obj = engine.scene.find_by_name_mut(name)
                .ok_or_else(|| AetherError::NotFound(name.into()))?;
            obj.transform = Transform::default();
            obj.modifiers.clear();
            engine.w162.hidden_render.remove(name);
            engine.scene.bump_revision("object.assign_property_defaults");
            Ok(json!({ "op": idname, "object": name, "location": [0.0, 0.0, 0.0], "backend": "rust_native" }))
        }
        "object.constraint_add_with_targets" => {
            let name = opt_str(params, "object")
                .ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let target = opt_str(params, "target")
                .ok_or_else(|| AetherError::InvalidInput("requires 'target'".into()))?;
            let ctype = opt_str(params, "type").unwrap_or("COPY_TRANSFORMS");
            if engine.scene.find_by_name(name).is_none() {
                return Err(AetherError::NotFound(name.into()));
            }
            if engine.scene.find_by_name(target).is_none() {
                return Err(AetherError::NotFound(format!("Target '{target}' not found")));
            }
            let list = engine.w162.constraints.entry(name.into()).or_default();
            list.push((ctype.into(), target.into()));
            engine.scene.bump_revision("object.constraint_add_with_targets");
            Ok(json!({ "op": idname, "object": name, "type": ctype, "target": target, "count": list.len(), "backend": "rust_native" }))
        }
        "object.isolate_type_render" => {
            let keep = opt_str(params, "object_type").unwrap_or("MESH");
            let mut hidden = 0usize;
            for obj in engine.scene.objects.values() {
                if obj.object_type != keep {
                    engine.w162.hidden_render.insert(obj.name.clone());
                    hidden += 1;
                } else {
                    engine.w162.hidden_render.remove(&obj.name);
                }
            }
            Ok(json!({ "op": idname, "isolated_type": keep, "hidden_count": hidden, "backend": "rust_native" }))
        }
        "object.laplaciandeform_bind" => {
            let name = opt_str(params, "object")
                .ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let obj = engine.scene.find_by_name(name)
                .ok_or_else(|| AetherError::NotFound(name.into()))?;
            let anchors: Vec<usize> = params.get("anchors")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_u64().map(|u| u as usize)).filter(|&i| i < obj.source_mesh.vertices.len()).collect())
                .unwrap_or_else(|| if obj.source_mesh.vertices.is_empty() { Vec::new() } else { vec![0] });
            if anchors.is_empty() {
                return Err(AetherError::InvalidInput("No valid anchor vertices to bind".into()));
            }
            engine.w162.laplacian_binds.insert(name.into(), anchors.clone());
            Ok(json!({ "op": idname, "object": name, "anchors": anchors.len(), "bound": true, "backend": "rust_native" }))
        }
        "object.meshdeform_bind" => {
            let name = opt_str(params, "object")
                .ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let cage = opt_str(params, "cage")
                .ok_or_else(|| AetherError::InvalidInput("requires 'cage'".into()))?;
            if engine.scene.find_by_name(name).is_none() || engine.scene.find_by_name(cage).is_none() {
                return Err(AetherError::NotFound("Object or cage not found".into()));
            }
            engine.w162.meshdeform_binds.insert(name.into(), cage.into());
            Ok(json!({ "op": idname, "object": name, "cage": cage, "bound": true, "backend": "rust_native" }))
        }
        "object.make_links_data" => {
            let src_name = opt_str(params, "source")
                .ok_or_else(|| AetherError::InvalidInput("requires 'source'".into()))?;
            let dst_name = opt_str(params, "target")
                .ok_or_else(|| AetherError::InvalidInput("requires 'target'".into()))?;
            let kind = opt_str(params, "type").unwrap_or("OBDATA");
            let src = engine.scene.find_by_name(src_name)
                .ok_or_else(|| AetherError::NotFound(src_name.into()))?.clone();
            let dst = engine.scene.find_by_name_mut(dst_name)
                .ok_or_else(|| AetherError::NotFound(dst_name.into()))?;
            match kind {
                "MODIFIERS" => dst.modifiers = src.modifiers,
                "MATERIAL" => dst.materials = src.materials,
                _ => { dst.source_mesh = src.source_mesh; dst.mesh_id = src.mesh_id; }
            }
            engine.scene.bump_revision("object.make_links_data");
            Ok(json!({ "op": idname, "source": src_name, "target": dst_name, "link_type": kind, "backend": "rust_native" }))
        }
        "object.make_links_scene" => {
            let name = opt_str(params, "object")
                .ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let col = opt_str(params, "collection").unwrap_or("Collection");
            if engine.scene.find_by_name(name).is_none() {
                return Err(AetherError::NotFound(name.into()));
            }
            engine.w162.linked_collections.entry(col.into()).or_default().insert(name.into());
            Ok(json!({ "op": idname, "object": name, "collection": col, "count": engine.w162.linked_collections[col].len(), "backend": "rust_native" }))
        }
        "object.make_local" => {
            let name = opt_str(params, "object")
                .ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            if engine.scene.find_by_name(name).is_none() {
                return Err(AetherError::NotFound(name.into()));
            }
            engine.w162.local_ids.insert(name.into());
            engine.w152.overrides.remove(name);
            Ok(json!({ "op": idname, "object": name, "local": true, "backend": "rust_native" }))
        }
        "object.unlink_data" => {
            let name = opt_str(params, "object")
                .ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let new_mesh_id = aether_core::MeshId(engine.scene.allocator.next_raw());
            let obj = engine.scene.find_by_name_mut(name)
                .ok_or_else(|| AetherError::NotFound(name.into()))?;
            obj.mesh_id = new_mesh_id;
            obj.source_mesh.name = format!("{}_SingleUser", obj.source_mesh.name);
            engine.scene.bump_revision("object.unlink_data");
            Ok(json!({ "op": idname, "object": name, "mesh_id": new_mesh_id.0, "backend": "rust_native" }))
        }
        "object.modifier_add_node_group" => {
            let name = opt_str(params, "object")
                .ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let tree = opt_str(params, "tree").unwrap_or("GeometryNodes");
            if !engine.node_trees.contains_key(tree) {
                engine.node_trees.insert(tree.into(), NodeTree::new(tree, "GeometryNodeTree"));
            }
            let mid = engine.scene.add_modifier(name, format!("GN_{tree}"), ModifierSpec::Subsurf { levels: 0 })?;
            engine.w152.gn_input_attrs.insert(format!("{name}:node_group:{tree}"), true);
            Ok(json!({ "op": idname, "object": name, "tree": tree, "modifier_id": mid.0, "backend": "rust_native" }))
        }
        "object.multires_base_apply" => {
            let name = opt_str(params, "object")
                .ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let obj = engine.scene.find_by_name(name)
                .ok_or_else(|| AetherError::NotFound(name.into()))?;
            let (eval_mesh, _) = obj.evaluate_local_mesh();
            let vcnt = eval_mesh.vertices.len();
            let obj_m = engine.scene.find_by_name_mut(name).unwrap();
            obj_m.source_mesh = eval_mesh;
            engine.scene.bump_revision("object.multires_base_apply");
            Ok(json!({ "op": idname, "object": name, "vertices": vcnt, "backend": "rust_native" }))
        }
        "object.paths_update_visible" => {
            let f0 = opt_f64(params, "frame_start", 1.0) as i32;
            let f1 = opt_f64(params, "frame_end", 10.0) as i32;
            let end = f1.max(f0).min(f0 + 500);
            let mut updated = 0usize;
            for obj in engine.scene.objects.values() {
                let mut samples = Vec::new();
                for f in f0..=end {
                    let loc = engine.actions.values().next()
                        .map(|a| a.evaluate_vec3(&format!("{}.location", obj.name), f as f64, obj.transform.location))
                        .unwrap_or(obj.transform.location);
                    samples.push(loc);
                }
                engine.w162.motion_paths.insert(obj.name.clone(), samples);
                updated += 1;
            }
            Ok(json!({ "op": idname, "objects": updated, "frames": (end - f0 + 1), "backend": "rust_native" }))
        }
        "object.quadriflow_remesh" => {
            let name = opt_str(params, "object")
                .ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let voxel_size = opt_f64(params, "voxel_size", 0.2).clamp(0.02, 10.0);
            let obj = engine.scene.find_by_name(name)
                .ok_or_else(|| AetherError::NotFound(name.into()))?;
            use aether_geometry::quad_remesh::{quad_remesh_advanced, QuadTarget};
            // Explicit Blender target modes; retain the historical voxel_size route when no mode/target is provided.
            let inval = |s: &str| AetherError::InvalidInput(s.into());
            let face_count = || -> Result<usize, AetherError> {
                match params.get("target_faces") {
                    Some(v) => v.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| inval("Invalid target_faces")),
                    None => Ok(4000),
                }
            };
            let number = |name: &str, default: f64| -> Result<f64, AetherError> {
                match params.get(name) {
                    Some(v) => v.as_f64().filter(|n| n.is_finite() && *n > 0.0).ok_or_else(|| inval("Invalid positive target value")),
                    None => Ok(default),
                }
            };
            let boolean = |name: &str, default: bool| -> Result<bool, AetherError> {
                match params.get(name) {
                    Some(v) => v.as_bool().ok_or_else(|| inval("Invalid boolean option")),
                    None => Ok(default),
                }
            };
            let spec = match params.get("mode") {
                Some(m) => match m.as_str() {
                    Some("FACES") => QuadTarget::Faces(face_count()?),
                    Some("RATIO") => QuadTarget::Ratio(number("target_ratio", 1.0)?),
                    Some("EDGE") => QuadTarget::EdgeLength(number("target_edge_length", 0.1)?),
                    _ => return Err(inval("Unknown quadriflow target mode")),
                },
                None if params.get("target_faces").is_some() => QuadTarget::Faces(face_count()?),
                None if params.get("target_ratio").is_some() => QuadTarget::Ratio(number("target_ratio", 1.0)?),
                None if params.get("target_edge_length").is_some() => QuadTarget::EdgeLength(number("target_edge_length", 0.1)?),
                None => QuadTarget::Faces((obj.source_mesh.surface_area() / voxel_size.powi(2)).round().clamp(1., 250_000.) as usize),
            };
            let target = spec.faces(&obj.source_mesh)?;
            // AETHER's mesh does not expose Blender's symmetry flags. Require explicit axes instead of guessing.
            let axes = [boolean("symmetry_x", false)?, boolean("symmetry_y", false)?, boolean("symmetry_z", false)?];
            let has_axes = ["symmetry_x", "symmetry_y", "symmetry_z"].iter().any(|k| params.get(*k).is_some());
            let use_symmetry = boolean("use_mesh_symmetry", axes.contains(&true))?;
            if use_symmetry && !has_axes { return Err(inval("Symmetry requires explicit symmetry_x/y/z context")); }
            let symmetry = if use_symmetry { axes } else { [false; 3] };
            let options = aether_geometry::QuadOptions {
                target_faces: target,
                preserve_sharp: boolean("use_preserve_sharp", true)?,
                preserve_boundary: boolean("use_preserve_boundary", true)?,
                ..Default::default()
            };
            let mut rm = quad_remesh_advanced(&obj.source_mesh, options, spec, symmetry)?;
            if boolean("smooth_normals", false)? { for face in &mut rm.faces { face.smooth = true; } }
            let note = format!("Native QEM reduction and conforming projected quad patches; requested {target} faces, actual {}. Quality comparison only, not identical QuadriFlow topology; attributes reprojected where supported.", rm.faces.len());
            let (vc, fc) = (rm.vertices.len(), rm.faces.len());
            if vc == 0 || fc == 0 {
                return Err(AetherError::InvalidInput("Remesh produced empty geometry".into()));
            }
            let obj_m = engine.scene.find_by_name_mut(name).unwrap();
            obj_m.source_mesh = rm;
            engine.scene.bump_revision("object.quadriflow_remesh");
            Ok(json!({ "op": idname, "object": name, "vertices": vc, "faces": fc, "method": "projected_quad_patches", "note": note, "backend": "rust_native" }))
        }

        // === node.* ===
        "node.add_collection" | "node.add_image" | "node.add_mask" | "node.add_material" | "node.add_object" => {
            let label = opt_str(params, "name").unwrap_or(match idname {
                "node.add_collection" => "CollectionInfo",
                "node.add_image" => "ImageTexture",
                "node.add_mask" => "Mask",
                "node.add_material" => "SetMaterial",
                _ => "ObjectInfo",
            }).to_owned();
            let tree = ensure_tree(engine, params);
            let nid = next_node_id(tree, &label);
            let kind = match idname {
                "node.add_material" => NodeKind::SetMaterialIndex { material_index: params.get("material_index").and_then(|v| v.as_u64()).unwrap_or(0) as u32 },
                _ => NodeKind::GroupInput,
            };
            tree.add_node(&nid, label, kind);
            Ok(json!({ "op": idname, "tree": tree.name, "node_id": nid, "nodes": tree.nodes.len(), "backend": "rust_native" }))
        }
        "node.add_foreach_geometry_element_zone" | "node.add_closure_zone" => {
            let is_foreach = idname.ends_with("foreach_geometry_element_zone");
            let tree = ensure_tree(engine, params);
            let n_in = next_node_id(tree, if is_foreach { "ForeachIn" } else { "ClosureIn" });
            let n_out = next_node_id(tree, if is_foreach { "ForeachOut" } else { "ClosureOut" });
            tree.add_node(&n_in, if is_foreach { "Foreach Input" } else { "Closure Input" }, NodeKind::GroupInput);
            tree.add_node(&n_out, if is_foreach { "Foreach Output" } else { "Closure Output" }, NodeKind::RepeatTransform { iterations: 1, step_translation: [0.0; 3] });
            tree.links.push(NodeLink { from_node: n_in.clone(), from_socket: "Geometry".into(), to_node: n_out.clone(), to_socket: "Geometry".into() });
            Ok(json!({ "op": idname, "tree": tree.name, "input": n_in, "output": n_out, "links": tree.links.len(), "backend": "rust_native" }))
        }
        "node.attach" | "node.join" => {
            let frame = opt_str(params, "frame").unwrap_or("Frame").to_owned();
            let node = opt_str(params, "node").ok_or_else(|| AetherError::InvalidInput("requires 'node'".into()))?.to_owned();
            let tree_name = {
                let tree = ensure_tree(engine, params);
                if tree.nodes.iter().all(|n| n.id != frame) {
                    tree.add_node(&frame, "Frame", NodeKind::Frame);
                }
                if tree.nodes.iter().all(|n| n.id != node) {
                    return Err(AetherError::NotFound(format!("Node '{node}' not found in '{}'", tree.name)));
                }
                tree.name.clone()
            };
            engine.w152.node_parents.insert(node.clone(), frame.clone());
            Ok(json!({ "op": idname, "tree": tree_name, "node": node, "parent": frame, "backend": "rust_native" }))
        }
        "node.select_link_viewer" => {
            let node = opt_str(params, "node").ok_or_else(|| AetherError::InvalidInput("requires 'node'".into()))?.to_owned();
            let tree = ensure_tree(engine, params);
            if tree.nodes.iter().all(|n| n.id != node) {
                return Err(AetherError::NotFound(format!("Node '{node}' not found")));
            }
            if tree.nodes.iter().all(|n| n.id != "Viewer") {
                tree.add_node("Viewer", "Viewer", NodeKind::GroupOutput);
            }
            tree.links.retain(|l| l.to_node != "Viewer");
            tree.links.push(NodeLink { from_node: node.clone(), from_socket: "Geometry".into(), to_node: "Viewer".into(), to_socket: "Geometry".into() });
            engine.w152.node_linked_viewer = Some(node.clone());
            Ok(json!({ "op": idname, "viewer_source": node, "backend": "rust_native" }))
        }
        "node.swap_node" => {
            let node = opt_str(params, "node").ok_or_else(|| AetherError::InvalidInput("requires 'node'".into()))?.to_owned();
            let new_kind = opt_str(params, "kind").unwrap_or("Reroute");
            let tree = ensure_tree(engine, params);
            let n = tree.nodes.iter_mut().find(|x| x.id == node)
                .ok_or_else(|| AetherError::NotFound(format!("Node '{node}' not found")))?;
            n.kind = match new_kind {
                "MathAdd" => NodeKind::MathAdd,
                "MathMultiply" => NodeKind::MathMultiply,
                "JoinGeometry" => NodeKind::JoinGeometry,
                "Triangulate" => NodeKind::Triangulate,
                _ => NodeKind::Reroute,
            };
            n.label = new_kind.into();
            Ok(json!({ "op": idname, "node": node, "kind": new_kind, "backend": "rust_native" }))
        }

        // === view3d.* ===
        "view3d.copybuffer" => {
            let names: Vec<String> = if let Some(arr) = params.get("objects").and_then(|v| v.as_array()) {
                arr.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()
            } else {
                engine.w152.selected_objects.iter().cloned().collect()
            };
            let copied: Vec<SceneObject> = engine.scene.objects.values()
                .filter(|o| names.is_empty() || names.contains(&o.name))
                .cloned().collect();
            let count = copied.len();
            engine.w162.scene_clipboard = copied;
            Ok(json!({ "op": idname, "copied": count, "backend": "rust_native" }))
        }
        "view3d.pastebuffer" => {
            let src = engine.w162.scene_clipboard.clone();
            if src.is_empty() {
                return Err(AetherError::InvalidInput("3D copy buffer is empty".into()));
            }
            let mut pasted = Vec::new();
            for obj in src {
                let name = unique_obj_name(engine, &obj.name);
                let oid = engine.scene.add_object(&name, obj.source_mesh, obj.transform);
                if let Some(o) = engine.scene.objects.get_mut(&oid) {
                    o.modifiers = obj.modifiers;
                    o.materials = obj.materials;
                    o.object_type = obj.object_type;
                }
                pasted.push(name);
            }
            engine.scene.bump_revision("view3d.pastebuffer");
            Ok(json!({ "op": idname, "pasted": pasted, "backend": "rust_native" }))
        }
        "view3d.view_center_camera" => {
            let cam_name = engine.w150.v3d.active_camera.clone()
                .or_else(|| engine.scene.objects.values().find(|o| o.object_type == "CAMERA").map(|o| o.name.clone()));
            if let Some(cn) = cam_name {
                if let Some(c) = engine.scene.find_by_name(&cn) {
                    engine.w150.v3d.target = c.transform.location;
                }
            }
            Ok(json!({ "op": idname, "target": engine.w150.v3d.target, "backend": "rust_native" }))
        }
        "view3d.view_center_lock" => {
            engine.w162.camera_lock_center = !engine.w162.camera_lock_center;
            Ok(json!({ "op": idname, "camera_lock_center": engine.w162.camera_lock_center, "backend": "rust_native" }))
        }
        "view3d.view_lock_clear" => {
            engine.w162.lock_object = None;
            Ok(json!({ "op": idname, "locked": Value::Null, "backend": "rust_native" }))
        }
        "view3d.view_lock_to_active" => {
            let active = opt_str(params, "object")
                .map(str::to_owned)
                .or_else(|| engine.w152.selected_objects.iter().next().cloned())
                .or_else(|| engine.scene.objects.values().next().map(|o| o.name.clone()))
                .ok_or_else(|| AetherError::NotFound("No object to lock viewport to".into()))?;
            engine.w162.lock_object = Some(active.clone());
            Ok(json!({ "op": idname, "locked": active, "backend": "rust_native" }))
        }
        "view3d.view_selected" => {
            let mut mn = [f64::INFINITY; 3];
            let mut mx = [f64::NEG_INFINITY; 3];
            let mut found = false;
            for o in engine.scene.objects.values() {
                if !engine.w152.selected_objects.is_empty() && !engine.w152.selected_objects.contains(&o.name) {
                    continue;
                }
                let (m, _) = o.evaluate_world_mesh();
                for v in &m.vertices {
                    for k in 0..3 { mn[k] = mn[k].min(v[k]); mx[k] = mx[k].max(v[k]); }
                    found = true;
                }
            }
            if found {
                engine.w150.v3d.target = [(mn[0] + mx[0]) * 0.5, (mn[1] + mx[1]) * 0.5, (mn[2] + mx[2]) * 0.5];
                let dx = mx[0] - mn[0]; let dy = mx[1] - mn[1]; let dz = mx[2] - mn[2];
                engine.w150.v3d.distance = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0) * 1.6;
            }
            Ok(json!({ "op": idname, "target": engine.w150.v3d.target, "distance": engine.w150.v3d.distance, "backend": "rust_native" }))
        }
        "view3d.zoom_camera_1_to_1" => {
            engine.w162.camera_zoom_1_to_1 = true;
            engine.w150.v3d.distance = 1.0;
            Ok(json!({ "op": idname, "zoom_1_to_1": true, "backend": "rust_native" }))
        }

        // === nla.*, paint.*, outliner.*, wm.*, grease_pencil.* ===
        "nla.bake" => {
            let obj_name = opt_str(params, "object")
                .or_else(|| engine.scene.objects.values().next().map(|o| o.name.as_str()))
                .ok_or_else(|| AetherError::NotFound("No object to bake".into()))?
                .to_owned();
            let obj = engine.scene.find_by_name(&obj_name)
                .ok_or_else(|| AetherError::NotFound(obj_name.clone()))?;
            let f0 = opt_f64(params, "frame_start", 1.0) as i32;
            let f1 = opt_f64(params, "frame_end", 5.0) as i32;
            let end = f1.max(f0).min(f0 + 500);
            let act_name = format!("{obj_name}_Baked");
            let mut act = aether_animation::Action::new(&act_name);
            for f in f0..=end {
                for axis in 0..3 {
                    act.set_keyframe("location", axis, Keyframe::linear(f as f64, obj.transform.location[axis]));
                }
            }
            engine.actions.insert(act_name.clone(), act);
            Ok(json!({ "op": idname, "action": act_name, "frames": (end - f0 + 1), "backend": "rust_native" }))
        }
        "paint.hide_show" => {
            let mode = opt_str(params, "action").unwrap_or("HIDE");
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if mode == "SHOW" {
                engine.w152.paint_hidden_verts.remove(&idx);
                engine.w152.paint_hidden_faces.remove(&idx);
            } else {
                engine.w152.paint_hidden_verts.insert(idx);
            }
            Ok(json!({ "op": idname, "hidden_verts": engine.w152.paint_hidden_verts.len(), "backend": "rust_native" }))
        }
        "paint.hide_show_all" => {
            if opt_str(params, "action") == Some("SHOW") {
                engine.w152.paint_hidden_verts.clear();
                engine.w152.paint_hidden_faces.clear();
            } else if let Some(o) = engine.scene.objects.values().next() {
                engine.w152.paint_hidden_verts = (0..o.source_mesh.vertices.len()).collect();
            }
            Ok(json!({ "op": idname, "hidden_verts": engine.w152.paint_hidden_verts.len(), "backend": "rust_native" }))
        }
        "paint.visibility_filter" => {
            let o = engine.scene.objects.values().next();
            let vcnt = o.map(|x| x.source_mesh.vertices.len()).unwrap_or(0);
            let mut next = BTreeSet::new();
            for i in 0..vcnt {
                if !engine.w152.paint_hidden_verts.contains(&i) { next.insert(i); }
            }
            engine.w152.paint_hidden_verts = next;
            Ok(json!({ "op": idname, "hidden_verts": engine.w152.paint_hidden_verts.len(), "backend": "rust_native" }))
        }
        "outliner.id_operation" | "outliner.object_operation" => {
            let name = opt_str(params, "name").or_else(|| engine.w153.outliner_active.as_deref())
                .ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?.to_owned();
            let action = opt_str(params, "type").unwrap_or("SELECT");
            match action {
                "DELETE" => {
                    let id = engine.scene.find_by_name(&name).map(|o| o.id)
                        .ok_or_else(|| AetherError::NotFound(name.clone()))?;
                    let gone=std::collections::BTreeSet::from([id]);
                    engine.scene=crate::ops_codex_w2_persistent_constraints::removed_scene(&engine.scene,&gone)?;
                    engine.w152.selected_objects.remove(&name);engine.w149.outliner.selected_objects.remove(&name);
                    engine.w142.hidden_objects.remove(&name);engine.w142.hidden_render.remove(&name);
                    if engine.w153.outliner_active.as_deref()==Some(name.as_str()){engine.w153.outliner_active=None;}
                }
                "DUPLICATE" => {
                    let src = engine.scene.find_by_name(&name)
                        .ok_or_else(|| AetherError::NotFound(name.clone()))?.id;
                    let nn = unique_obj_name(engine, &name);
                    engine.scene.duplicate_object(src,&nn,false)?;
                }
                _ => {
                    engine.w153.outliner_active = Some(name.clone());
                    engine.w152.selected_objects.insert(name.clone());
                }
            }
            Ok(json!({ "op": idname, "target": name, "action": action, "objects": engine.scene.objects.len(), "backend": "rust_native" }))
        }
        "outliner.modifier_operation" => {
            let obj_n = opt_str(params, "object").ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let action = opt_str(params, "type").unwrap_or("TOGGLE");
            let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
            match action {
                "DELETE" => { obj.modifiers.pop(); }
                "CLEAR" => obj.modifiers.clear(),
                _ => if let Some(m) = obj.modifiers.last_mut() { m.enabled = !m.enabled; },
            }
            let cnt = obj.modifiers.len();
            engine.scene.bump_revision(idname);
            Ok(json!({ "op": idname, "object": obj_n, "action": action, "modifiers": cnt, "backend": "rust_native" }))
        }
        "outliner.constraint_operation" => {
            let obj_n = opt_str(params, "object").ok_or_else(|| AetherError::InvalidInput("requires 'object'".into()))?;
            let action = opt_str(params, "type").unwrap_or("CLEAR");
            let removed = match action {
                "DELETE" => usize::from(engine.w162.constraints.get_mut(obj_n).and_then(|v| v.pop()).is_some()),
                _ => engine.w162.constraints.remove(obj_n).map(|v| v.len()).unwrap_or(0),
            };
            Ok(json!({ "op": idname, "object": obj_n, "removed": removed, "backend": "rust_native" }))
        }
        "outliner.scene_operation" => {
            let action = opt_str(params, "type").unwrap_or("STATS");
            Ok(json!({ "op": idname, "action": action, "objects": engine.scene.objects.len(), "revision": engine.scene.revision.0, "backend": "rust_native" }))
        }
        "wm.context_set_id" => {
            let id_type = opt_str(params, "id_type").unwrap_or("OBJECT");
            let name = opt_str(params, "value").ok_or_else(|| AetherError::InvalidInput("requires 'value'".into()))?;
            let exists = match id_type {
                "NODE_TREE" => engine.node_trees.contains_key(name),
                "ACTION" => engine.actions.contains_key(name),
                _ => engine.scene.find_by_name(name).is_some(),
            };
            if !exists {
                return Err(AetherError::NotFound(format!("{id_type} '{name}' not found")));
            }
            engine.w162.active_context_id = Some((id_type.into(), name.into()));
            Ok(json!({ "op": idname, "id_type": id_type, "value": name, "backend": "rust_native" }))
        }
        "wm.recover_last_session" => {
            let key = engine.snapshots.keys().last().cloned()
                .ok_or_else(|| AetherError::NotFound("No snapshot session available to recover".into()))?;
            engine.scene = engine.snapshots[&key].clone();
            Ok(json!({ "op": idname, "snapshot": key, "objects": engine.scene.objects.len(), "backend": "rust_native" }))
        }
        "grease_pencil.bake_grease_pencil_animation" => {
            let f_a = opt_f64(params, "frame_start", 1.0) as i32;
            let f_b = opt_f64(params, "frame_end", 5.0) as i32;
            let mut baked = 0usize;
            if let Some(layer) = engine.w143.gp.layers.get_mut(engine.w143.gp.active_layer) {
                let mut prev = None;
                for f in f_a..=f_b.max(f_a).min(f_a + 500) {
                    if let Some(fr) = layer.frames.get(&f) {
                        prev = Some(fr.clone());
                    } else if let Some(ref p) = prev {
                        layer.frames.insert(f, p.clone());
                        baked += 1;
                    }
                }
            }
            Ok(json!({ "op": idname, "baked_frames": baked, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("Unsupported wave162 op: {idname}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_quad_mcp_explicit_targets_and_context() {
        let root = std::env::temp_dir().join(format!("aether_codex_quad_mcp_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut eng = AetherEngine::new(&root);
        eng.scene.add_object("QuadBox", aether_geometry::Mesh::create_box("QuadBox", [2.0; 3]), Transform::default());
        assert!(execute(&mut eng, "object.quadriflow_remesh", &json!({"object":"QuadBox","mode":"EDGE","target_edge_length":0.0})).is_err());
        assert!(execute(&mut eng, "object.quadriflow_remesh", &json!({"object":"QuadBox","use_mesh_symmetry":true})).is_err());
        let result=execute(&mut eng,"object.quadriflow_remesh",&json!({"object":"QuadBox","mode":"RATIO","target_ratio":4.0,"use_mesh_symmetry":false})).unwrap();
        assert_eq!(result["method"],"projected_quad_patches");
        let mesh=&eng.scene.find_by_name("QuadBox").unwrap().source_mesh;
        assert!(!mesh.faces.is_empty() && mesh.faces.iter().all(|face|face.vertices.len()==4));
    }

    #[test]
    fn wave162_scene_node_and_workspace_ops_work() {
        let root = std::env::temp_dir().join(format!("aether_w162_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut eng = AetherEngine::new(&root);
        let cube = aether_geometry::Mesh::new(
            "Cube",
            vec![
                [-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0],
                [-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0],
            ],
            vec![
                Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false },
                Face { vertices: vec![4, 5, 6, 7], material_index: 0, smooth: false },
                Face { vertices: vec![0, 1, 5, 4], material_index: 0, smooth: false },
                Face { vertices: vec![1, 2, 6, 5], material_index: 0, smooth: false },
                Face { vertices: vec![2, 3, 7, 6], material_index: 0, smooth: false },
                Face { vertices: vec![3, 0, 4, 7], material_index: 0, smooth: false },
            ],
        );
        eng.scene.add_object("Cube", cube, Transform::default());

        // Workspace-confined file ops + traversal block
        fs::write(root.join("a.txt"), b"hi").unwrap();
        assert!(execute(&mut eng, "file.delete", &json!({ "filepath": "../evil.txt" })).is_err());
        execute(&mut eng, "file.rename", &json!({ "source": "a.txt", "target": "b.txt" })).unwrap();
        assert!(root.join("b.txt").exists());
        execute(&mut eng, "file.delete", &json!({ "filepath": "b.txt" })).unwrap();
        assert!(!root.join("b.txt").exists());

        // Text -> 3D object
        let t = execute(&mut eng, "text.to_3d_object", &json!({ "text": "AB", "name": "Logo" })).unwrap();
        assert_eq!(t["vertices"], 16);
        assert_eq!(t["faces"], 12);

        // Object ops + clipboard
        execute(&mut eng, "object.constraint_add_with_targets", &json!({ "object": "Cube", "target": "Logo" })).unwrap();
        execute(&mut eng, "object.paths_update_visible", &json!({ "frame_start": 1, "frame_end": 4 })).unwrap();
        assert_eq!(eng.w162.motion_paths["Cube"].len(), 4);
        execute(&mut eng, "object.quadriflow_remesh", &json!({ "object": "Cube", "voxel_size": 0.5 })).unwrap();
        execute(&mut eng, "view3d.copybuffer", &json!({ "objects": ["Cube"] })).unwrap();
        let pasted = execute(&mut eng, "view3d.pastebuffer", &json!({})).unwrap();
        assert_eq!(pasted["pasted"].as_array().unwrap().len(), 1);
        execute(&mut eng, "view3d.view_selected", &json!({})).unwrap();

        // Node ops
        let z = execute(&mut eng, "node.add_foreach_geometry_element_zone", &json!({})).unwrap();
        let nid = z["input"].as_str().unwrap().to_owned();
        execute(&mut eng, "node.attach", &json!({ "node": nid, "frame": "F1" })).unwrap();
        execute(&mut eng, "node.select_link_viewer", &json!({ "node": nid })).unwrap();
        execute(&mut eng, "node.swap_node", &json!({ "node": nid, "kind": "MathAdd" })).unwrap();

        // NLA bake + paint + outliner + wm
        execute(&mut eng, "nla.bake", &json!({ "object": "Cube", "frame_start": 1, "frame_end": 3 })).unwrap();
        assert!(eng.actions.contains_key("Cube_Baked"));
        execute(&mut eng, "paint.hide_show", &json!({ "action": "HIDE", "index": 0 })).unwrap();
        assert_eq!(eng.w152.paint_hidden_verts.len(), 1);
        execute(&mut eng, "paint.hide_show_all", &json!({ "action": "SHOW" })).unwrap();
        assert!(eng.w152.paint_hidden_verts.is_empty());
        execute(&mut eng, "wm.context_set_id", &json!({ "id_type": "OBJECT", "value": "Cube" })).unwrap();
        eng.snapshots.insert("autosave".into(), eng.scene.clone());
        execute(&mut eng, "outliner.object_operation", &json!({ "name": "Logo", "type": "DELETE" })).unwrap();
        assert!(eng.scene.find_by_name("Logo").is_none());
        execute(&mut eng, "wm.recover_last_session", &json!({})).unwrap();
        assert!(eng.scene.find_by_name("Logo").is_some());

        let _ = fs::remove_dir_all(&root);
    }
}

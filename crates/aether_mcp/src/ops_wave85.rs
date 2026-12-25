//! Wave 85 real headless Edit-Mode selection, visibility, and attribute-preserving
//! mesh topology operators matching Blender 5.2.2 LTS `editors/mesh/`.
//!
//! All operators operate strictly on `Scene::edit_selections` + `aether_bmesh::edit`
//! and never delegate `mesh.delete` / `mesh.duplicate` to object-level operations.

use aether_bmesh::edit::{
    bridge_selected_edge_loops, cleanup_non_manifold_report, convex_hull_exact,
    delete_edgeloop_selected, delete_loose_preserve_attrs, delete_selected,
    dissolve_edges_selected, dissolve_verts_selected, duplicate_selected,
    edge_collapse_selected, edge_rotate_selected, extrude_edges_individual,
    extrude_faces_individual, extrude_region_with_attrs, extrude_repeat,
    extrude_verts_individual, face_make_planar_selected, face_split_by_edges,
    fill_boundary_holes, fill_grid_loop, flatten_selected, separate_mesh,
    shade_selected, split_selected, translate_selected_proportional, DeleteMode,
    SeparateMode,
};
use aether_bmesh::BMesh;
use aether_core::AetherError;
use aether_geometry::{Mesh, MeshSelection, SelectMode};
use aether_math::{Transform, Vec3};
use aether_scene::Scene;
use serde_json::{json, Value};

pub const WAVE85_OPERATORS: &[&str] = &[
    "mesh.select_all",
    "mesh.delete",
    "mesh.duplicate",
    "mesh.duplicate_move",
    "mesh.separate",
    "mesh.split",
    "mesh.extrude_context",
    "mesh.extrude_context_move",
    "mesh.extrude_edges_indiv",
    "mesh.extrude_edges_move",
    "mesh.extrude_faces_indiv",
    "mesh.extrude_faces_move",
    "mesh.extrude_manifold",
    "mesh.extrude_region_move",
    "mesh.extrude_region_shrink_fatten",
    "mesh.extrude_repeat",
    "mesh.extrude_vertices_move",
    "mesh.extrude_verts_indiv",
    "mesh.fill",
    "mesh.fill_holes",
    "mesh.fill_grid",
    "mesh.beautify_fill",
    "mesh.edge_face_add",
    "mesh.delete_loose",
    "mesh.delete_edgeloop",
    "mesh.dissolve_verts",
    "mesh.dissolve_edges",
    "mesh.dissolve_mode",
    "mesh.edge_collapse",
    "mesh.edge_rotate",
    "mesh.bridge_edge_loops",
    "mesh.face_split_by_edges",
    "mesh.face_make_planar",
    "mesh.flatten",
    "mesh.faces_shade_smooth",
    "mesh.faces_shade_flat",
    "mesh.convex_hull",
    "mesh.hide",
    "mesh.faces_select_linked_flat",
    "mesh.edges_select_sharp",
    "mesh.edgering_select",
];

pub fn supports_operator(id: &str) -> bool {
    WAVE85_OPERATORS.contains(&id)
}

/// Operators implemented in `aether_mcp/src/lib.rs` and individually state-verified
/// by `crates/aether_mcp/tests/wave96_operator_verify.rs`.
pub const WAVE96_VERIFIED_OPERATORS: &[&str] = &[
    "mesh.attribute_set",
    "mesh.bisect",
    "mesh.blend_from_shape",
    "mesh.circularize",
    "mesh.colors_reverse",
    "mesh.colors_rotate",
    "mesh.customdata_skin_add",
    "mesh.customdata_skin_clear",
    "mesh.customdata_face_sets_clear",
    "mesh.customdata_mask_clear",
    "mesh.dissolve_limited",
    "mesh.flip_quad_tessellation",
    "mesh.loopcut_slide",
    "mesh.symmetrize",
    "mesh.tris_convert_to_quads",
    "mesh.vertices_smooth",
    "mesh.vertices_smooth_laplacian",
    "material.new",
    "material.copy",
    "material.paste",
    "wm.batch_rename",
    "wm.blend_strings_utf8_validate",
    "wm.alembic_export",
    "wm.alembic_import",
    "render.swap_dimensions",
];

pub fn is_verified_wave96(id: &str) -> bool {
    WAVE96_VERIFIED_OPERATORS.contains(&id)
}

/// Wave 97 individually executed and state-verified operators (`wave97_families.rs`).
pub const WAVE97_VERIFIED_OPERATORS: &[&str] = &[
    "uv.cube_project",
    "uv.cylinder_project",
    "uv.sphere_project",
    "uv.reset",
    "curve.primitive_bezier_curve_add",
    "curve.primitive_nurbs_path_add",
    "curve.primitive_nurbs_curve_add",
    "curve.primitive_bezier_circle_add",
    "curve.primitive_nurbs_circle_add",
    "node.new_geometry_node_group_assign",
    "node.add_node",
    "node.delete",
    "node.duplicate",
    "node.select_all",
    "node.link",
    "node.links_cut",
    "sequencer.scene_strip_add",
    "sequencer.effect_strip_add",
    "sequencer.delete",
    "sequencer.split",
    "sequencer.select_all",
    "armature.bone_primitive_add",
    "armature.delete",
    "armature.select_all",
    "pose.transforms_clear",
    "pose.loc_clear",
    "pose.rot_clear",
    "pose.scale_clear",
    "sculpt.mesh_filter",
    "sculpt.symmetrize",
    "scene.delete",
];

pub fn is_verified_wave97(id: &str) -> bool {
    WAVE97_VERIFIED_OPERATORS.contains(&id)
}

fn opt_vec3(p: &Value, key: &str) -> Option<[f64; 3]> {
    let a = p.get(key)?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

fn opt_u32_vec(p: &Value, key: &str) -> Option<Vec<u32>> {
    let a = p.get(key)?.as_array()?;
    let mut out = Vec::with_capacity(a.len());
    for v in a {
        out.push(v.as_u64()? as u32);
    }
    Some(out)
}

fn resolve_selection(scene: &Scene, obj_name: &str, mesh: &Mesh, params: &Value) -> Result<MeshSelection, AetherError> {
    let mut sel = scene.selection(obj_name)?;
    let vs = opt_u32_vec(params, "verts");
    let es = opt_u32_vec(params, "edges");
    let fs = opt_u32_vec(params, "faces");
    if vs.is_some() || es.is_some() || fs.is_some() {
        let extend = params.get("extend").and_then(|v| v.as_bool()).unwrap_or(false);
        sel.select_by_indices(
            mesh,
            vs.as_deref().unwrap_or(&[]),
            es.as_deref().unwrap_or(&[]),
            fs.as_deref().unwrap_or(&[]),
            extend,
        );
    }
    Ok(sel)
}

pub fn execute_select_tool(scene: &mut Scene, args: &Value) -> Result<Value, AetherError> {
    let obj_name = args
        .get("object")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AetherError::InvalidInput("Missing 'object' parameter".into()))?;
    let mesh = scene
        .find_by_name(obj_name)
        .ok_or_else(|| AetherError::NotFound(format!("Object '{obj_name}'")))?
        .source_mesh
        .clone();
    let mut sel = scene.selection(obj_name)?;
    let extend = args.get("extend").and_then(|v| v.as_bool()).unwrap_or(false);
    let mode_str = args.get("mode").and_then(|v| v.as_str()).unwrap_or("FACE");
    sel.mode = match mode_str.to_ascii_uppercase().as_str() {
        "VERT" | "VERTEX" => SelectMode::Vert,
        "EDGE" => SelectMode::Edge,
        _ => SelectMode::Face,
    };
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("INDICES");
    match action.to_ascii_uppercase().as_str() {
        "ALL" | "SELECT" => sel.select_all(&mesh),
        "NONE" | "DESELECT" => sel.deselect_all(),
        "INVERT" => sel.invert(&mesh),
        "BOUNDS" => {
            let min = opt_vec3(args, "min")
                .ok_or_else(|| AetherError::InvalidInput("BOUNDS requires [x,y,z] 'min'".into()))?;
            let max = opt_vec3(args, "max")
                .ok_or_else(|| AetherError::InvalidInput("BOUNDS requires [x,y,z] 'max'".into()))?;
            sel.select_by_bounds(&mesh, min, max, extend);
        }
        "NORMAL" => {
            let dir = opt_vec3(args, "normal").unwrap_or([0.0, 0.0, 1.0]);
            let angle = args.get("angle_rad").and_then(|v| v.as_f64()).unwrap_or(0.5);
            sel.select_by_normal(&mesh, dir, angle, extend);
        }
        "ATTRIBUTE" => {
            let name = args
                .get("attribute")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AetherError::InvalidInput("ATTRIBUTE requires 'attribute' name".into()))?;
            let min_v = args.get("min_value").and_then(|v| v.as_f64()).unwrap_or(0.5);
            let max_v = args.get("max_value").and_then(|v| v.as_f64()).unwrap_or(f64::INFINITY);
            if !sel.select_by_attribute(&mesh, name, min_v, max_v, extend) {
                return Err(AetherError::NotFound(format!("Attribute '{name}' on '{obj_name}'")));
            }
        }
        "LINKED" => {
            let seeds = opt_u32_vec(args, "faces").unwrap_or_default();
            let sharpness = args.get("sharpness_rad").and_then(|v| v.as_f64());
            sel.select_linked_faces(&mesh, &seeds, sharpness, extend);
        }
        "SHARP_EDGES" => {
            let sharpness = args.get("sharpness_rad").and_then(|v| v.as_f64()).unwrap_or(0.523599);
            sel.select_sharp_edges(&mesh, sharpness, extend);
        }
        "EDGE_RING" => {
            let seed = args.get("edge").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            sel.select_edge_ring(&mesh, seed, extend);
        }
        "NON_MANIFOLD" => sel.select_non_manifold(&mesh),
        "REVEAL" => sel.reveal_all(&mesh, args.get("select").and_then(|v| v.as_bool()).unwrap_or(true)),
        _ => {
            let vs = opt_u32_vec(args, "verts").unwrap_or_default();
            let es = opt_u32_vec(args, "edges").unwrap_or_default();
            let fs = opt_u32_vec(args, "faces").unwrap_or_default();
            sel.select_by_indices(&mesh, &vs, &es, &fs, extend);
        }
    }
    let summary = sel.summary();
    let vert_indices: Vec<u32> = sel.verts.iter().take(256).copied().collect();
    let edge_indices: Vec<u32> = sel.edges.iter().take(256).copied().collect();
    let face_indices: Vec<u32> = sel.faces.iter().take(256).copied().collect();
    scene.set_selection(obj_name, sel)?;
    Ok(json!({
        "object": obj_name,
        "selection": summary,
        "verts_preview": vert_indices,
        "edges_preview": edge_indices,
        "faces_preview": face_indices,
        "backend": "rust_native",
    }))
}

pub fn execute_proportional_move(scene: &mut Scene, args: &Value) -> Result<Value, AetherError> {
    let obj_name = args
        .get("object")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AetherError::InvalidInput("Missing 'object' parameter".into()))?;
    let offset = opt_vec3(args, "offset").unwrap_or([0.0, 0.0, 0.0]);
    let radius = args.get("radius").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let falloff = args.get("falloff").and_then(|v| v.as_str()).unwrap_or("SMOOTH");
    let mesh = scene
        .find_by_name(obj_name)
        .ok_or_else(|| AetherError::NotFound(format!("Object '{obj_name}'")))?
        .source_mesh
        .clone();
    let sel = resolve_selection(scene, obj_name, &mesh, args)?;
    let (next, touched) = translate_selected_proportional(&mesh, &sel, offset, radius, falloff);
    scene.find_by_name_mut(obj_name).unwrap().source_mesh = next;
    scene.bump_revision(format!("mesh.proportional_move '{obj_name}'"));
    Ok(json!({
        "object": obj_name,
        "touched_vertices": touched,
        "radius": radius,
        "falloff": falloff,
        "backend": "rust_native",
    }))
}

pub fn execute(scene: &mut Scene, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let obj_name = params.get("object").and_then(|v| v.as_str()).unwrap_or("Cube");
    let (mesh, obj_transform) = {
        let obj = scene
            .find_by_name(obj_name)
            .ok_or_else(|| AetherError::NotFound(format!("Object '{obj_name}'")))?;
        (obj.source_mesh.clone(), obj.transform)
    };
    let mut sel = resolve_selection(scene, obj_name, &mesh, params)?;

    match idname {
        "mesh.select_all" => {
            let action = params.get("action").and_then(|v| v.as_str()).unwrap_or("TOGGLE");
            match action.to_ascii_uppercase().as_str() {
                "SELECT" => sel.select_all(&mesh),
                "DESELECT" => sel.deselect_all(),
                "INVERT" => sel.invert(&mesh),
                _ => {
                    if sel.is_empty() {
                        sel.select_all(&mesh);
                    } else {
                        sel.deselect_all();
                    }
                }
            }
            let summary = sel.summary();
            scene.set_selection(obj_name, sel)?;
            Ok(json!({
                "object": obj_name,
                "selected_vertices": summary["verts"],
                "selected_edges": summary["edges"],
                "selected_faces": summary["faces"],
                "selection": summary,
                "backend": "rust_native",
            }))
        }
        "mesh.hide" => {
            let unselected = params.get("unselected").and_then(|v| v.as_bool()).unwrap_or(false);
            sel.hide_selected(&mesh, unselected);
            let summary = sel.summary();
            scene.set_selection(obj_name, sel)?;
            scene.bump_revision(format!("mesh.hide '{obj_name}'"));
            Ok(json!({ "object": obj_name, "unselected": unselected, "selection": summary, "backend": "rust_native" }))
        }
        "mesh.faces_select_linked_flat" => {
            let sharpness = params.get("sharpness").and_then(|v| v.as_f64()).unwrap_or(0.0174533);
            let seeds = opt_u32_vec(params, "faces").unwrap_or_default();
            let extend = params.get("extend").and_then(|v| v.as_bool()).unwrap_or(false);
            sel.select_linked_faces(&mesh, &seeds, Some(sharpness), extend);
            let summary = sel.summary();
            scene.set_selection(obj_name, sel)?;
            Ok(json!({ "object": obj_name, "sharpness_rad": sharpness, "selection": summary, "backend": "rust_native" }))
        }
        "mesh.edges_select_sharp" => {
            let sharpness = params.get("sharpness").and_then(|v| v.as_f64()).unwrap_or(0.523599);
            let extend = params.get("extend").and_then(|v| v.as_bool()).unwrap_or(false);
            sel.select_sharp_edges(&mesh, sharpness, extend);
            let summary = sel.summary();
            scene.set_selection(obj_name, sel)?;
            Ok(json!({ "object": obj_name, "sharpness_rad": sharpness, "selection": summary, "backend": "rust_native" }))
        }
        "mesh.edgering_select" => {
            let seed = params.get("edge").and_then(|v| v.as_u64())
                .map(|v| v as u32)
                .or_else(|| sel.edges.iter().next().copied())
                .unwrap_or(0);
            let extend = params.get("extend").and_then(|v| v.as_bool()).unwrap_or(false);
            sel.select_edge_ring(&mesh, seed, extend);
            let summary = sel.summary();
            scene.set_selection(obj_name, sel)?;
            Ok(json!({ "object": obj_name, "seed_edge": seed, "selection": summary, "backend": "rust_native" }))
        }
        "mesh.delete" => {
            if sel.is_empty() {
                return Err(AetherError::InvalidInput(
                    "No geometry selected for mesh.delete (select verts/edges/faces first; object is never deleted)".into(),
                ));
            }
            let mode = match params.get("type").and_then(|v| v.as_str()).unwrap_or("FACE").to_ascii_uppercase().as_str() {
                "VERT" => DeleteMode::Vert,
                "EDGE" => DeleteMode::Edge,
                "ONLY_FACE" => DeleteMode::OnlyFace,
                "EDGE_FACE" => DeleteMode::EdgeFace,
                _ => DeleteMode::Face,
            };
            let (out, nsel, stats) = delete_selected(&mesh, &sel, mode);
            let (nv, ne, nf) = (out.vertices.len(), out.edges.len(), out.faces.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("mesh.delete '{obj_name}' mode={mode:?}"));
            Ok(json!({
                "object": obj_name,
                "mode": mode,
                "vertices": nv,
                "edges": ne,
                "faces": nf,
                "stats": stats,
                "backend": "rust_native",
            }))
        }
        "mesh.duplicate" | "mesh.duplicate_move" => {
            if sel.is_empty() {
                return Err(AetherError::InvalidInput(
                    "No geometry selected for mesh.duplicate (select verts/edges/faces first)".into(),
                ));
            }
            let off = opt_vec3(params, "offset").unwrap_or(if idname == "mesh.duplicate_move" { [1.0, 0.0, 0.0] } else { [0.0; 3] });
            let (out, nsel, stats) = duplicate_selected(&mesh, &sel, off);
            let (nv, ne, nf) = (out.vertices.len(), out.edges.len(), out.faces.len());
            let sel_sum = nsel.summary();
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("{idname} '{obj_name}'"));
            Ok(json!({
                "object": obj_name,
                "vertices": nv,
                "edges": ne,
                "faces": nf,
                "stats": stats,
                "selection": sel_sum,
                "backend": "rust_native",
            }))
        }
        "mesh.separate" => {
            let mode = match params.get("type").and_then(|v| v.as_str()).unwrap_or("SELECTED").to_ascii_uppercase().as_str() {
                "MATERIAL" => SeparateMode::Material,
                "LOOSE" => SeparateMode::Loose,
                _ => SeparateMode::Selected,
            };
            if mode == SeparateMode::Selected && sel.faces.is_empty() {
                return Err(AetherError::InvalidInput(
                    "mesh.separate(SELECTED) requires selected faces".into(),
                ));
            }
            let (rem, parts, nsel) = separate_mesh(&mesh, &sel, mode);
            if parts.is_empty() {
                return Ok(json!({ "object": obj_name, "separated": false, "separated_objects": [], "backend": "rust_native" }));
            }
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = rem;
            scene.set_selection(obj_name, nsel)?;
            let mut created = Vec::new();
            for p in parts {
                let pname = p.name.clone();
                let id = scene.add_object(&pname, p, obj_transform);
                created.push(json!({ "name": pname, "object_id": id.to_string() }));
            }
            scene.bump_revision(format!("mesh.separate '{obj_name}' mode={mode:?}"));
            Ok(json!({
                "object": obj_name,
                "mode": mode,
                "separated": true,
                "separated_objects": created,
                "backend": "rust_native",
            }))
        }
        "mesh.split" => {
            if sel.faces.is_empty() {
                return Err(AetherError::InvalidInput("mesh.split requires selected faces".into()));
            }
            let (out, nsel, dups) = split_selected(&mesh, &sel);
            let (nv, nf) = (out.vertices.len(), out.faces.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("mesh.split '{obj_name}'"));
            Ok(json!({
                "object": obj_name,
                "duplicated_boundary_vertices": dups,
                "vertices": nv,
                "faces": nf,
                "backend": "rust_native",
            }))
        }
        "mesh.extrude_context"
        | "mesh.extrude_context_move"
        | "mesh.extrude_manifold"
        | "mesh.extrude_region_move"
        | "mesh.extrude_region_shrink_fatten" => {
            let dist = params.get("distance").and_then(|v| v.as_f64()).unwrap_or(0.25);
            let off = opt_vec3(params, "offset");
            let (out, nsel, stats) = extrude_region_with_attrs(&mesh, &sel, off, dist);
            let (nv, nf) = (out.vertices.len(), out.faces.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("{idname} '{obj_name}'"));
            Ok(json!({ "object": obj_name, "vertices": nv, "faces": nf, "stats": stats, "op": idname, "backend": "rust_native" }))
        }
        "mesh.extrude_faces_indiv" | "mesh.extrude_faces_move" => {
            let dist = params.get("distance").and_then(|v| v.as_f64()).unwrap_or(0.25);
            let (out, nsel, stats) = extrude_faces_individual(&mesh, &sel, dist);
            let (nv, nf) = (out.vertices.len(), out.faces.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("{idname} '{obj_name}'"));
            Ok(json!({ "object": obj_name, "vertices": nv, "faces": nf, "stats": stats, "op": idname, "backend": "rust_native" }))
        }
        "mesh.extrude_edges_indiv" | "mesh.extrude_edges_move" => {
            let off = opt_vec3(params, "offset").unwrap_or([0.0, 0.0, 0.25]);
            let (out, nsel, stats) = extrude_edges_individual(&mesh, &sel, off);
            let (nv, nf) = (out.vertices.len(), out.faces.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("{idname} '{obj_name}'"));
            Ok(json!({ "object": obj_name, "vertices": nv, "faces": nf, "stats": stats, "op": idname, "backend": "rust_native" }))
        }
        "mesh.extrude_verts_indiv" | "mesh.extrude_vertices_move" => {
            let off = opt_vec3(params, "offset").unwrap_or([0.0, 0.0, 0.25]);
            let (out, nsel, stats) = extrude_verts_individual(&mesh, &sel, off);
            let (nv, ne) = (out.vertices.len(), out.edges.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("{idname} '{obj_name}'"));
            Ok(json!({ "object": obj_name, "vertices": nv, "edges": ne, "stats": stats, "op": idname, "backend": "rust_native" }))
        }
        "mesh.extrude_repeat" => {
            let steps = params.get("steps").and_then(|v| v.as_u64()).unwrap_or(2) as u32;
            let off = opt_vec3(params, "offset").unwrap_or([0.0, 0.0, 0.25]);
            let (out, nsel, stats) = extrude_repeat(&mesh, &sel, steps, off);
            let (nv, nf) = (out.vertices.len(), out.faces.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("mesh.extrude_repeat '{obj_name}' steps={steps}"));
            Ok(json!({ "object": obj_name, "steps": steps, "vertices": nv, "faces": nf, "stats": stats, "backend": "rust_native" }))
        }
        "mesh.fill" => {
            let (out, filled) = fill_boundary_holes(&mesh, 0);
            let (nf, added) = if filled == 0 && out.faces.is_empty() && out.vertices.len() >= 3 {
                let mut m = out;
                let vs: Vec<u32> = (0..m.vertices.len() as u32).collect();
                m.faces.push(aether_geometry::Face { vertices: vs, material_index: 0, smooth: false });
                m.recompute_normals();
                let nf = m.faces.len();
                scene.find_by_name_mut(obj_name).unwrap().source_mesh = m;
                (nf, 1)
            } else {
                let nf = out.faces.len();
                scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
                (nf, filled)
            };
            if added > 0 { scene.bump_revision(format!("mesh.fill '{obj_name}'")); }
            Ok(json!({ "object": obj_name, "faces_added": added, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.fill_holes" => {
            let sides = params.get("sides").and_then(|v| v.as_u64()).unwrap_or(4) as usize;
            let (out, filled) = fill_boundary_holes(&mesh, sides);
            let nf = out.faces.len();
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            if filled > 0 { scene.bump_revision(format!("mesh.fill_holes '{obj_name}'")); }
            Ok(json!({ "object": obj_name, "holes_filled": filled, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.fill_grid" => {
            let span = params.get("span").and_then(|v| v.as_u64()).map(|v| v as usize);
            let (out, quads) = fill_grid_loop(&mesh, &sel, span).map_err(AetherError::InvalidInput)?;
            let (nv, nf) = (out.vertices.len(), out.faces.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.bump_revision(format!("mesh.fill_grid '{obj_name}'"));
            Ok(json!({ "object": obj_name, "quads_added": quads, "vertices": nv, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.edge_face_add" => {
            let vs: Vec<u32> = sel.verts.iter().copied().collect();
            if vs.len() >= 3 && sel.faces.is_empty() {
                let mut out = mesh;
                out.faces.push(aether_geometry::Face { vertices: vs, material_index: 0, smooth: false });
                out.edges = aether_geometry::derive_edges_from_faces(&out.faces);
                out.recompute_normals();
                let nf = out.faces.len();
                scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
                scene.bump_revision(format!("mesh.edge_face_add '{obj_name}'"));
                Ok(json!({ "object": obj_name, "faces": nf, "face_added": true, "backend": "rust_native" }))
            } else if vs.len() == 2 {
                let mut out = mesh;
                let e = aether_geometry::canon_edge(vs[0], vs[1]);
                if !out.edges.contains(&e) { out.edges.push(e); }
                let ne = out.edges.len();
                scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
                scene.bump_revision(format!("mesh.edge_face_add '{obj_name}'"));
                Ok(json!({ "object": obj_name, "edges": ne, "edge_added": true, "backend": "rust_native" }))
            } else {
                Err(AetherError::InvalidInput("mesh.edge_face_add requires 2+ selected vertices forming an edge or face".into()))
            }
        }
        "mesh.beautify_fill" => {
            let mut bm = BMesh::from_mesh(&mesh);
            bm.triangulate(aether_bmesh::QuadSplitMethod::ShortEdge, 4);
            let out = bm.to_mesh();
            let nf = out.faces.len();
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.bump_revision(format!("mesh.beautify_fill '{obj_name}'"));
            Ok(json!({ "object": obj_name, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.delete_loose" => {
            let uv = params.get("use_verts").and_then(|v| v.as_bool()).unwrap_or(true);
            let ue = params.get("use_edges").and_then(|v| v.as_bool()).unwrap_or(true);
            let uf = params.get("use_faces").and_then(|v| v.as_bool()).unwrap_or(false);
            let (out, stats) = delete_loose_preserve_attrs(&mesh, uv, ue, uf);
            let (nv, ne, nf) = (out.vertices.len(), out.edges.len(), out.faces.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.bump_revision(format!("mesh.delete_loose '{obj_name}'"));
            Ok(json!({ "object": obj_name, "vertices": nv, "edges": ne, "faces": nf, "removed_vertices": stats.removed_verts, "stats": stats, "backend": "rust_native" }))
        }
        "mesh.delete_edgeloop" => {
            if sel.edges.is_empty() {
                return Err(AetherError::InvalidInput("mesh.delete_edgeloop requires selected edges".into()));
            }
            let (out, nsel, dissolved) = delete_edgeloop_selected(&mesh, &sel);
            let nf = out.faces.len();
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("mesh.delete_edgeloop '{obj_name}'"));
            Ok(json!({ "object": obj_name, "dissolved": dissolved, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.dissolve_edges" => {
            if sel.edges.is_empty() {
                return Err(AetherError::InvalidInput("mesh.dissolve_edges requires selected edges".into()));
            }
            let (out, nsel, dissolved) = dissolve_edges_selected(&mesh, &sel);
            let nf = out.faces.len();
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("mesh.dissolve_edges '{obj_name}'"));
            Ok(json!({ "object": obj_name, "dissolved": dissolved, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.dissolve_verts" => {
            if sel.verts.is_empty() {
                return Err(AetherError::InvalidInput("mesh.dissolve_verts requires selected vertices".into()));
            }
            let (out, nsel, dissolved) = dissolve_verts_selected(&mesh, &sel);
            let (nv, nf) = (out.vertices.len(), out.faces.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("mesh.dissolve_verts '{obj_name}'"));
            Ok(json!({ "object": obj_name, "dissolved": dissolved, "vertices": nv, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.dissolve_mode" => {
            let (out, nsel, dissolved) = match sel.mode {
                SelectMode::Vert if !sel.verts.is_empty() => dissolve_verts_selected(&mesh, &sel),
                SelectMode::Edge if !sel.edges.is_empty() => dissolve_edges_selected(&mesh, &sel),
                SelectMode::Face if sel.faces.len() >= 2 => {
                    let mut bm = BMesh::from_mesh(&mesh);
                    let mut list: Vec<usize> = sel.faces.iter().map(|&f| f as usize).collect();
                    let anchor = list.remove(0);
                    let mut merged = 0usize;
                    for other in list {
                        if bm.dissolve_face_pair(anchor, other) { merged += 1; }
                    }
                    let m = bm.to_mesh();
                    let mut ns = MeshSelection { mode: SelectMode::Face, ..Default::default() };
                    ns.prune_to_mesh(&m);
                    (m, ns, merged)
                }
                _ => return Err(AetherError::InvalidInput("mesh.dissolve_mode requires active selection matching current mode".into())),
            };
            let nf = out.faces.len();
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("mesh.dissolve_mode '{obj_name}'"));
            Ok(json!({ "object": obj_name, "dissolved": dissolved, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.edge_collapse" => {
            if sel.edges.is_empty() {
                return Err(AetherError::InvalidInput("mesh.edge_collapse requires selected edges".into()));
            }
            let (out, nsel, collapsed) = edge_collapse_selected(&mesh, &sel);
            let (nv, nf) = (out.vertices.len(), out.faces.len());
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.set_selection(obj_name, nsel)?;
            scene.bump_revision(format!("mesh.edge_collapse '{obj_name}'"));
            Ok(json!({ "object": obj_name, "collapsed": collapsed, "vertices": nv, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.edge_rotate" => {
            if sel.edges.is_empty() {
                return Err(AetherError::InvalidInput("mesh.edge_rotate requires selected edges".into()));
            }
            let ccw = params.get("use_ccw").and_then(|v| v.as_bool()).unwrap_or(false);
            let (out, rotated) = edge_rotate_selected(&mesh, &sel, ccw);
            let nf = out.faces.len();
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.bump_revision(format!("mesh.edge_rotate '{obj_name}'"));
            Ok(json!({ "object": obj_name, "rotated": rotated, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.bridge_edge_loops" => {
            let (out, added) = if sel.edges.len() >= 2 {
                bridge_selected_edge_loops(&mesh, &sel).map_err(AetherError::InvalidInput)?
            } else if params.get("radius").is_some() {
                let r = params.get("radius").and_then(|v| v.as_f64()).unwrap_or(1.0);
                let segs = params.get("segments").and_then(|v| v.as_u64()).unwrap_or(8).max(3) as usize;
                let mut bm = BMesh::from_mesh(&mesh);
                let mut la = Vec::with_capacity(segs);
                let mut lb = Vec::with_capacity(segs);
                for i in 0..segs {
                    let a = (i as f64 / segs as f64) * std::f64::consts::TAU;
                    la.push(bm.add_vert(Vec3::new(a.cos() * r, a.sin() * r, -1.0)));
                    lb.push(bm.add_vert(Vec3::new(a.cos() * r, a.sin() * r, 1.0)));
                }
                let q = bm.bridge_edge_loops(&la, &lb, true);
                (bm.to_mesh(), q)
            } else {
                return Err(AetherError::InvalidInput("mesh.bridge_edge_loops requires two selected edge loops".into()));
            };
            let nf = out.faces.len();
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.bump_revision(format!("mesh.bridge_edge_loops '{obj_name}'"));
            Ok(json!({ "object": obj_name, "quads_added": added, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.face_split_by_edges" => {
            let (out, splits) = face_split_by_edges(&mesh, &sel);
            let nf = out.faces.len();
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            if splits > 0 { scene.bump_revision(format!("mesh.face_split_by_edges '{obj_name}'")); }
            Ok(json!({ "object": obj_name, "splits": splits, "faces": nf, "backend": "rust_native" }))
        }
        "mesh.face_make_planar" => {
            let fac = params.get("factor").and_then(|v| v.as_f64()).unwrap_or(1.0);
            let (out, moved) = face_make_planar_selected(&mesh, &sel, fac);
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.bump_revision(format!("mesh.face_make_planar '{obj_name}'"));
            Ok(json!({ "object": obj_name, "moved_vertices": moved, "backend": "rust_native" }))
        }
        "mesh.flatten" => {
            let axis = opt_vec3(params, "axis");
            let (out, moved) = flatten_selected(&mesh, &sel, axis);
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.bump_revision(format!("mesh.flatten '{obj_name}'"));
            Ok(json!({ "object": obj_name, "moved_vertices": moved, "backend": "rust_native" }))
        }
        "mesh.faces_shade_smooth" | "mesh.faces_shade_flat" => {
            let sm = idname == "mesh.faces_shade_smooth";
            let (out, touched) = shade_selected(&mesh, &sel, sm);
            scene.find_by_name_mut(obj_name).unwrap().source_mesh = out;
            scene.bump_revision(format!("{idname} '{obj_name}'"));
            Ok(json!({ "object": obj_name, "smooth": sm, "faces": touched, "backend": "rust_native" }))
        }
        "mesh.convex_hull" => {
            let (hull, hv) = convex_hull_exact(&mesh, &sel).map_err(AetherError::InvalidInput)?;
            let vol = hull.signed_volume();
            let area = hull.surface_area();
            let hf = hull.faces.len();
            let name = format!("{obj_name}_Hull");
            let id = scene.add_object(&name, hull, Transform { location: obj_transform.location, ..Default::default() });
            Ok(json!({
                "object": obj_name,
                "hull_object": name,
                "hull_id": id.to_string(),
                "hull_vertices": hv,
                "hull_faces": hf,
                "surface_area": area,
                "signed_volume": vol,
                "method": "exact_incremental_3d",
                "backend": "rust_native",
            }))
        }
        _ => Err(AetherError::InvalidInput(format!("Unhandled Wave 85 operator: {idname}"))),
    }
}

pub fn cleanup_report(scene: &Scene, obj_name: &str) -> Result<Value, AetherError> {
    let obj = scene
        .find_by_name(obj_name)
        .ok_or_else(|| AetherError::NotFound(format!("Object '{obj_name}'")))?;
    serde_json::to_value(cleanup_non_manifold_report(&obj.source_mesh))
        .map_err(|e| AetherError::InvalidInput(e.to_string()))
}

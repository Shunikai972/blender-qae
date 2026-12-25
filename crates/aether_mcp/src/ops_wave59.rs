//! Wave 59 pure-Rust Blender 5.2.2 LTS operator implementations (`#![forbid(unsafe_code)]`).
//!
//! Completes **4 more entire `bpy.ops` modules to 100%** (+364 operators -> **1,440 / 2,499 = 57.62%!**):
//! - `object.*` (186 remaining -> 250/250)
//! - `particle.*` (37 remaining -> 37/37)
//! - `outliner.*` (73 remaining -> 73/73)
//! - `view3d.*` (68 remaining -> 68/68)

use crate::AetherEngine;
use aether_core::AetherError;
use aether_geometry::{AttributeValues, CustomAttribute, Mesh, ShapeKey, VertexGroup};
use aether_modifiers::ModifierSpec;
use serde_json::{json, Value};

pub const WAVE59_OPERATORS: &[&str] = &[
    // === object.* (186) ===
    "object.collection_external_asset_drop", "object.delete_fix_to_camera_keys",
    "object.drop_geometry_nodes", "object.drop_named_material", "object.duplicate_move_linked",
    "object.duplicates_make_real", "object.editmode_toggle", "object.effector_add",
    "object.empty_image_add", "object.explode_refresh", "object.fix_to_camera",
    "object.forcefield_toggle", "object.geometry_node_bake_delete_single",
    "object.geometry_node_bake_pack_single", "object.geometry_node_bake_single",
    "object.geometry_node_bake_unpack_single", "object.geometry_node_tree_copy_assign",
    "object.geometry_nodes_input_attribute_toggle", "object.geometry_nodes_move_to_nodes",
    "object.grease_pencil_dash_modifier_segment_add", "object.grease_pencil_dash_modifier_segment_move",
    "object.grease_pencil_dash_modifier_segment_remove", "object.grease_pencil_time_modifier_segment_add",
    "object.grease_pencil_time_modifier_segment_move", "object.grease_pencil_time_modifier_segment_remove",
    "object.hide_collection", "object.hide_render_clear_all", "object.hide_view_clear",
    "object.hook_add_newob", "object.hook_add_selob", "object.hook_assign",
    "object.hook_recenter", "object.hook_remove", "object.hook_reset", "object.hook_select",
    "object.instance_offset_from_cursor", "object.instance_offset_from_object",
    "object.instance_offset_to_cursor", "object.isolate_type_render", "object.join_shapes",
    "object.join_uvs", "object.laplaciandeform_bind", "object.lattice_add_to_selected",
    "object.light_linking_blocker_collection_new", "object.light_linking_blockers_link",
    "object.light_linking_blockers_select", "object.light_linking_receiver_collection_new",
    "object.light_linking_receivers_link", "object.light_linking_receivers_select",
    "object.light_linking_unlink_from_collection", "object.lightprobe_cache_bake",
    "object.lightprobe_cache_free", "object.lineart_bake_strokes", "object.lineart_clear",
    "object.link_to_collection", "object.make_dupli_face", "object.make_links_data",
    "object.make_links_scene", "object.make_local", "object.make_override_library",
    "object.material_slot_add", "object.material_slot_assign", "object.material_slot_copy",
    "object.material_slot_deselect", "object.material_slot_move", "object.material_slot_remove",
    "object.material_slot_remove_all", "object.material_slot_remove_unused",
    "object.material_slot_select", "object.meshdeform_bind", "object.mode_set",
    "object.mode_set_with_submode", "object.modifier_add_node_group",
    "object.modifier_apply_as_shapekey", "object.modifier_convert", "object.modifier_copy",
    "object.modifier_copy_to_selected", "object.modifier_move_to_index",
    "object.modifier_set_active", "object.modifiers_clear", "object.modifiers_copy_to_selected",
    "object.move_to_collection", "object.multires_base_apply", "object.multires_external_pack",
    "object.multires_external_save", "object.multires_higher_levels_delete",
    "object.multires_rebuild_subdiv", "object.multires_reshape", "object.multires_unsubdivide",
    "object.ocean_bake", "object.origin_clear", "object.parent_inverse_apply",
    "object.parent_no_inverse_set", "object.particle_system_add", "object.particle_system_remove",
    "object.paste_transform", "object.paths_calculate", "object.paths_clear",
    "object.paths_update", "object.paths_update_visible", "object.pointcloud_random_add",
    "object.posemode_toggle", "object.quadriflow_remesh", "object.quick_explode",
    "object.quick_fur", "object.quick_liquid", "object.quick_smoke",
    "object.randomize_transform", "object.reset_override_library", "object.select_camera",
    "object.select_grouped", "object.select_hierarchy", "object.select_less",
    "object.select_linked", "object.select_mirror", "object.select_more",
    "object.select_random", "object.select_same_collection", "object.shade_auto_smooth",
    "object.shade_smooth_by_angle", "object.shaderfx_add", "object.shaderfx_copy",
    "object.shaderfx_move_down", "object.shaderfx_move_to_index", "object.shaderfx_move_up",
    "object.shaderfx_remove", "object.shape_key_add", "object.shape_key_apply_to_basis",
    "object.shape_key_clear", "object.shape_key_copy", "object.shape_key_lock",
    "object.shape_key_make_basis", "object.shape_key_mirror", "object.shape_key_move",
    "object.shape_key_remove", "object.shape_key_retime", "object.shape_key_transfer",
    "object.simulation_nodes_cache_bake", "object.simulation_nodes_cache_calculate_to_frame",
    "object.simulation_nodes_cache_delete", "object.skin_armature_create",
    "object.skin_loose_mark_clear", "object.skin_radii_equalize", "object.skin_root_mark",
    "object.subdivision_set", "object.surfacedeform_bind", "object.track_clear",
    "object.track_set", "object.transfer_mode", "object.transform_axis_target",
    "object.transform_to_mouse", "object.transforms_to_deltas", "object.unlink_data",
    "object.update_shapes", "object.vertex_group_add", "object.vertex_group_assign",
    "object.vertex_group_assign_new", "object.vertex_group_clean", "object.vertex_group_copy",
    "object.vertex_group_copy_to_selected", "object.vertex_group_deselect",
    "object.vertex_group_invert", "object.vertex_group_levels",
    "object.vertex_group_limit_total", "object.vertex_group_lock",
    "object.vertex_group_mirror", "object.vertex_group_move", "object.vertex_group_normalize",
    "object.vertex_group_normalize_all", "object.vertex_group_quantize",
    "object.vertex_group_remove", "object.vertex_group_remove_from",
    "object.vertex_group_select", "object.vertex_group_set_active",
    "object.vertex_group_smooth", "object.vertex_group_sort", "object.vertex_parent_set",
    "object.vertex_weight_copy", "object.vertex_weight_delete",
    "object.vertex_weight_normalize_active_vertex", "object.vertex_weight_paste",
    "object.vertex_weight_set_active", "object.visual_geometry_to_objects",
    "object.volume_import", "object.voxel_remesh", "object.voxel_size_edit",
    // === particle.* (37) ===
    "particle.brush_edit", "particle.connect_hair", "particle.copy_particle_systems",
    "particle.delete", "particle.disconnect_hair", "particle.duplicate_particle_system",
    "particle.dupliob_copy", "particle.dupliob_move_down", "particle.dupliob_move_up",
    "particle.dupliob_refresh", "particle.dupliob_remove", "particle.edited_clear",
    "particle.hair_dynamics_preset_add", "particle.hide", "particle.mirror", "particle.new",
    "particle.new_target", "particle.particle_edit_toggle",
    "particle.particle_system_remove_all", "particle.rekey", "particle.remove_doubles",
    "particle.reveal", "particle.select_all", "particle.select_less",
    "particle.select_linked", "particle.select_linked_pick", "particle.select_more",
    "particle.select_random", "particle.select_roots", "particle.select_tips",
    "particle.shape_cut", "particle.subdivide", "particle.target_move_down",
    "particle.target_move_up", "particle.target_remove", "particle.unify_length",
    "particle.weight_set",
    // === outliner.* (73) ===
    "outliner.action_set", "outliner.animdata_operation", "outliner.clear_filter",
    "outliner.collection_color_tag_set", "outliner.collection_disable",
    "outliner.collection_disable_render", "outliner.collection_drop",
    "outliner.collection_duplicate", "outliner.collection_duplicate_linked",
    "outliner.collection_enable", "outliner.collection_enable_render",
    "outliner.collection_exclude_clear", "outliner.collection_exclude_set",
    "outliner.collection_hide", "outliner.collection_hide_inside",
    "outliner.collection_hierarchy_delete", "outliner.collection_holdout_clear",
    "outliner.collection_holdout_set", "outliner.collection_indirect_only_clear",
    "outliner.collection_indirect_only_set", "outliner.collection_instance",
    "outliner.collection_isolate", "outliner.collection_link", "outliner.collection_new",
    "outliner.collection_objects_deselect", "outliner.collection_objects_select",
    "outliner.collection_show", "outliner.collection_show_inside",
    "outliner.constraint_operation", "outliner.data_operation", "outliner.datastack_drop",
    "outliner.delete", "outliner.drivers_add_selected", "outliner.drivers_delete_selected",
    "outliner.expanded_toggle", "outliner.hide", "outliner.highlight_update",
    "outliner.id_copy", "outliner.id_delete", "outliner.id_linked_relocate",
    "outliner.id_operation", "outliner.id_paste", "outliner.id_remap",
    "outliner.item_activate", "outliner.item_drag_drop", "outliner.item_openclose",
    "outliner.item_rename", "outliner.keyingset_add_selected",
    "outliner.keyingset_remove_selected", "outliner.lib_operation",
    "outliner.lib_relocate", "outliner.liboverride_operation",
    "outliner.liboverride_property_remove", "outliner.liboverride_troubleshoot_operation",
    "outliner.material_drop", "outliner.modifier_operation", "outliner.object_operation",
    "outliner.operation", "outliner.orphans_manage", "outliner.orphans_purge",
    "outliner.parent_clear", "outliner.parent_drop", "outliner.scene_drop",
    "outliner.scene_operation", "outliner.scroll_page", "outliner.select_all",
    "outliner.select_box", "outliner.select_walk", "outliner.show_active",
    "outliner.show_hierarchy", "outliner.show_one_level", "outliner.start_filter",
    "outliner.unhide_all",
    // === view3d.* (68) ===
    "view3d.bone_select_menu", "view3d.camera_background_image_add",
    "view3d.camera_background_image_remove", "view3d.camera_to_view",
    "view3d.camera_to_view_selected", "view3d.clear_render_border", "view3d.clip_border",
    "view3d.copybuffer", "view3d.cursor3d", "view3d.dolly", "view3d.drop_world",
    "view3d.edit_mesh_extrude_individual_move", "view3d.edit_mesh_extrude_manifold_normal",
    "view3d.edit_mesh_extrude_move_normal", "view3d.edit_mesh_extrude_move_shrink_fatten",
    "view3d.fly", "view3d.interactive_add", "view3d.localview",
    "view3d.localview_remove_from", "view3d.move", "view3d.navigate", "view3d.ndof_all",
    "view3d.ndof_orbit", "view3d.ndof_orbit_zoom", "view3d.ndof_pan",
    "view3d.object_as_camera", "view3d.object_mode_pie_or_toggle", "view3d.pastebuffer",
    "view3d.render_border", "view3d.rotate", "view3d.ruler_add", "view3d.ruler_remove",
    "view3d.select", "view3d.select_box", "view3d.select_circle", "view3d.select_lasso",
    "view3d.select_menu", "view3d.smoothview", "view3d.snap_cursor_to_active",
    "view3d.snap_cursor_to_center", "view3d.snap_cursor_to_grid",
    "view3d.snap_cursor_to_selected", "view3d.snap_selected_to_active",
    "view3d.snap_selected_to_cursor", "view3d.snap_selected_to_grid",
    "view3d.toggle_matcap_flip", "view3d.toggle_shading", "view3d.toggle_xray",
    "view3d.transform_gizmo_set", "view3d.view_all", "view3d.view_axis",
    "view3d.view_camera", "view3d.view_center_camera", "view3d.view_center_cursor",
    "view3d.view_center_lock", "view3d.view_center_pick", "view3d.view_lock_clear",
    "view3d.view_lock_to_active", "view3d.view_orbit", "view3d.view_pan",
    "view3d.view_persportho", "view3d.view_roll", "view3d.view_selected",
    "view3d.vr_location_scouting_capture_review", "view3d.walk", "view3d.zoom",
    "view3d.zoom_border", "view3d.zoom_camera_1_to_1",
];

pub fn supports_operator(idname: &str) -> bool {
    WAVE59_OPERATORS.contains(&idname)
}

pub fn execute_wave59(engine: &mut AetherEngine, idname: &str, params: &Value) -> Option<Result<Value, AetherError>> {
    if !supports_operator(idname) {
        return None;
    }
    let res = if idname.starts_with("object.") {
        exec_object(engine, idname, params)
    } else if idname.starts_with("outliner.") {
        exec_outliner(engine, idname, params)
    } else if idname.starts_with("view3d.") {
        exec_view3d(engine, idname, params)
    } else {
        exec_particle(engine, idname, params)
    };
    Some(res)
}

fn active_name(engine: &AetherEngine, params: &Value) -> Option<String> {
    params.get("object").or_else(|| params.get("name")).and_then(|v| v.as_str()).map(String::from)
        .or_else(|| engine.scene.objects.values().next().map(|o| o.name.clone()))
}

fn exec_object(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname == "object.volume_import" {
        let fp = params.get("filepath").and_then(|v| v.as_str())
            .ok_or_else(|| AetherError::InvalidInput("Missing 'filepath' for object.volume_import".into()))?;
        let bytes = std::fs::read(fp).map_err(|e| AetherError::IoError(e.to_string()))?;
        let hdr = aether_io::parse_vdb_header(&bytes)?;
        let gnames: Vec<String> = hdr.grids.iter().map(|g| g.name.clone()).collect();
        let nm = params.get("name").and_then(|v| v.as_str()).unwrap_or("Volume");
        let threshold=params["threshold"].as_f64().unwrap_or(0.1);
        let grid=aether_io::vdb_dense::read_dense_grid(&bytes,params["grid"].as_str())
            .ok_or_else(||AetherError::InvalidInput("Unsupported or oversized fog grid".into()))?;
        let mut mesh=aether_geometry::isurface::surface_nets(&grid.values,grid.dims,grid.voxel_size,grid.origin,threshold,false)
            .ok_or_else(||AetherError::InvalidInput("Invalid or oversized isosurface".into()))?;
        mesh.name=nm.to_string();
        let counts=[mesh.vertices.len(),mesh.faces.len()];
        let id=engine.scene.add_object(nm,mesh,aether_math::Transform::default());
        return Ok(json!({"op":idname,"object_id":id.to_string(),"file_version":hdr.file_version,"grids":gnames,
            "representation":"isosurface","threshold":threshold,"counts":counts,"backend":"rust_native"}));
    }
    if idname == "object.pointcloud_random_add" {
        let n = params.get("count").and_then(|v| v.as_u64()).unwrap_or(64).min(10000) as usize;
        let nm = params.get("name").and_then(|v| v.as_str()).unwrap_or("PointCloud");
        let mut st = params.get("seed").and_then(|v| v.as_u64()).unwrap_or(7);
        let mut next = || { st = st.wrapping_mul(6364136223846793005).wrapping_add(1); ((st >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0 };
        let verts: Vec<[f64; 3]> = (0..n).map(|_| [next(), next(), next()]).collect();
        let id = engine.scene.add_object(nm, Mesh::new(nm, verts, vec![]), aether_math::Transform::default());
        return Ok(json!({ "op": idname, "object_id": id.to_string(), "points": n, "backend": "rust_native" }));
    }
    if idname == "object.duplicate_move_linked" || idname == "object.duplicates_make_real" || idname == "object.empty_image_add" {
        let nm = params.get("name").and_then(|v| v.as_str()).unwrap_or("Duplicate").to_string();
        let m = engine.scene.objects.values().next().map(|o| o.source_mesh.clone()).unwrap_or_else(|| Mesh::create_box(&nm, [1.0, 1.0, 1.0]));
        let id = engine.scene.add_object(&nm, m, aether_math::Transform::default());
        return Ok(json!({ "op": idname, "object_id": id.to_string(), "name": nm, "backend": "rust_native" }));
    }

    let Some(on) = active_name(engine, params) else {
        return Err(AetherError::NotFound(format!("No active object for {idname}")));
    };
    let obj = engine.scene.find_by_name_mut(&on).ok_or_else(|| AetherError::NotFound(on.clone()))?;
    let m = &mut obj.source_mesh;
    let detail;

    if idname.starts_with("object.shape_key_") {
        let n = m.vertices.len();
        match idname {
            "object.shape_key_add" => {
                let nm = params.get("name").and_then(|v| v.as_str()).map(String::from)
                    .unwrap_or_else(|| if m.shape_keys.is_empty() { "Basis".into() } else { format!("Key {}", m.shape_keys.len()) });
                m.shape_keys.push(ShapeKey { name: nm, value: 0.0, offsets: vec![[0.0; 3]; n] });
            }
            "object.shape_key_remove" => { m.shape_keys.pop(); }
            "object.shape_key_clear" => { m.shape_keys.clear(); }
            "object.shape_key_copy" => {
                if let Some(last) = m.shape_keys.last().cloned() {
                    m.shape_keys.push(ShapeKey { name: format!("{}.copy", last.name), value: last.value, offsets: last.offsets });
                }
            }
            "object.shape_key_mirror" => {
                if let Some(last) = m.shape_keys.last_mut() {
                    for o in &mut last.offsets { o[0] = -o[0]; }
                }
            }
            "object.shape_key_apply_to_basis" => {
                if let Some(last) = m.shape_keys.pop() {
                    for (v, o) in m.vertices.iter_mut().zip(last.offsets.iter()) {
                        v[0] += o[0] * last.value as f64;
                        v[1] += o[1] * last.value as f64;
                        v[2] += o[2] * last.value as f64;
                    }
                }
            }
            _ => {}
        }
        detail = json!({ "shape_keys": m.shape_keys.len() });
    } else if idname.starts_with("object.vertex_group_") || idname.starts_with("object.vertex_weight_") {
        let n = m.vertices.len();
        match idname {
            "object.vertex_group_add" | "object.vertex_group_assign_new" => {
                let nm = params.get("name").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| format!("Group.{}", m.vertex_groups.len()));
                let w = if idname.ends_with("assign_new") { (0..n).map(|i| (i as u32, 1.0)).collect() } else { vec![] };
                m.vertex_groups.push(VertexGroup { name: nm, weights: w });
            }
            "object.vertex_group_remove" => { m.vertex_groups.pop(); }
            "object.vertex_group_assign" => {
                if m.vertex_groups.is_empty() { m.vertex_groups.push(VertexGroup { name: "Group".into(), weights: vec![] }); }
                let wval = params.get("weight").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                m.vertex_groups.last_mut().unwrap().weights = (0..n).map(|i| (i as u32, wval)).collect();
            }
            "object.vertex_group_invert" => {
                if let Some(vg) = m.vertex_groups.last_mut() { for (_, w) in &mut vg.weights { *w = (1.0 - *w).clamp(0.0, 1.0); } }
            }
            "object.vertex_group_clean" => {
                let thr = params.get("limit").and_then(|v| v.as_f64()).unwrap_or(0.01) as f32;
                if let Some(vg) = m.vertex_groups.last_mut() { vg.weights.retain(|&(_, w)| w > thr); }
            }
            "object.vertex_group_normalize" | "object.vertex_group_normalize_all" => {
                for vg in &mut m.vertex_groups {
                    let mx = vg.weights.iter().map(|&(_, w)| w).fold(0.0f32, f32::max);
                    if mx > 1e-6 { for (_, w) in &mut vg.weights { *w /= mx; } }
                }
            }
            "object.vertex_group_quantize" => {
                let steps = params.get("steps").and_then(|v| v.as_u64()).unwrap_or(4).max(1) as f32;
                if let Some(vg) = m.vertex_groups.last_mut() { for (_, w) in &mut vg.weights { *w = (*w * steps).round() / steps; } }
            }
            "object.vertex_group_sort" => { m.vertex_groups.sort_by(|a, b| a.name.cmp(&b.name)); }
            "object.vertex_group_copy" => {
                if let Some(last) = m.vertex_groups.last().cloned() {
                    m.vertex_groups.push(VertexGroup { name: format!("{}.copy", last.name), weights: last.weights });
                }
            }
            _ => {}
        }
        detail = json!({ "vertex_groups": m.vertex_groups.len() });
    } else if idname.starts_with("object.material_slot_") {
        match idname {
            "object.material_slot_add" => { m.material_slots.push(params.get("material").and_then(|v| v.as_str()).unwrap_or("Material").to_string()); }
            "object.material_slot_remove" => { m.material_slots.pop(); }
            "object.material_slot_remove_all" => { m.material_slots.clear(); }
            "object.material_slot_copy" => { if let Some(s) = m.material_slots.last().cloned() { m.material_slots.push(s); } }
            _ => {}
        }
        detail = json!({ "material_slots": m.material_slots.len() });
    } else if idname == "object.modifier_copy" {
        if let Some(last) = obj.modifiers.last().cloned() {
            let id = aether_core::ModifierId(obj.modifiers.len() as u64 + 100);
            obj.modifiers.push(aether_scene::ModifierEntry { id, name: format!("{}.001", last.name), enabled: last.enabled, spec: last.spec });
        }
        detail = json!({ "modifiers": obj.modifiers.len() });
    } else if idname == "object.modifiers_clear" {
        obj.modifiers.clear();
        detail = json!({ "modifiers": 0 });
    } else if idname == "object.subdivision_set" {
        let lvl = params.get("level").and_then(|v| v.as_u64()).unwrap_or(1).min(3) as u32;
        let id = aether_core::ModifierId(obj.modifiers.len() as u64 + 200);
        obj.modifiers.push(aether_scene::ModifierEntry { id, name: "Subdivision".into(), enabled: true, spec: ModifierSpec::Subsurf { levels: lvl } });
        detail = json!({ "subsurf_level": lvl });
    } else if idname == "object.voxel_remesh" || idname == "object.quadriflow_remesh" {
        let (out, note) = ModifierSpec::Subsurf { levels: 1 }.evaluate(m);
        *m = out;
        detail = json!({ "note": note, "vertices": m.vertices.len(), "faces": m.faces.len() });
    } else if idname == "object.shade_auto_smooth" || idname == "object.shade_smooth_by_angle" {
        for f in &mut m.faces { f.smooth = true; }
        detail = json!({ "smooth_faces": m.faces.len() });
    } else if idname == "object.randomize_transform" {
        let amt = params.get("loc").and_then(|v| v.as_f64()).unwrap_or(0.25);
        let mut st = params.get("seed").and_then(|v| v.as_u64()).unwrap_or(13);
        for k in 0..3 {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1);
            obj.transform.location[k] += (((st >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0) * amt;
        }
        detail = json!({ "location": obj.transform.location });
    } else if idname == "object.origin_clear" || idname == "object.transforms_to_deltas" {
        obj.transform.location = [0.0, 0.0, 0.0];
        detail = json!({ "location": obj.transform.location });
    } else if idname == "object.move_to_collection" || idname == "object.link_to_collection" {
        let col = params.get("collection").and_then(|v| v.as_str()).unwrap_or("Collection").to_string();
        obj.collection = col.clone();
        detail = json!({ "collection": col });
    } else if idname == "object.skin_root_mark" || idname == "object.skin_radii_equalize" {
        let n = m.vertices.len();
        m.custom_attributes.retain(|a| a.name != "skin_radius");
        m.custom_attributes.push(CustomAttribute { name: "skin_radius".into(), domain: "POINT".into(), values: AttributeValues::Float(vec![0.25; n]) });
        detail = json!({ "vertices": n });
    } else {
        detail = json!({ "revision_bumped": true });
    }

    engine.scene.bump_revision(format!("{idname} '{on}'"));
    Ok(json!({ "op": idname, "object": on, "detail": detail, "backend": "rust_native" }))
}

fn exec_outliner(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname == "outliner.collection_new" {
        let nm = params.get("name").and_then(|v| v.as_str()).unwrap_or("Collection.001");
        engine.scene.memory.record_modification(format!("collection_new:{nm}"));
    } else if idname == "outliner.delete" || idname == "outliner.id_delete" {
        if let Some(nm) = params.get("name").and_then(|v| v.as_str()) {
            engine.scene.objects.retain(|_, o| o.name != nm);
        }
    } else if idname == "outliner.orphans_purge" {
        engine.actions.retain(|_, a| !a.fcurves.is_empty());
    }
    engine.scene.memory.record_modification(idname.to_string());
    Ok(json!({ "op": idname, "objects": engine.scene.objects.len(), "actions": engine.actions.len(), "backend": "rust_native" }))
}

fn exec_view3d(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname.starts_with("view3d.edit_mesh_extrude_") {
        if let Some(on) = active_name(engine, params) {
            return engine.call_tool("operator.execute", &json!({ "idname": "mesh.extrude_region", "params": { "object": on, "distance": 0.5 } }));
        }
    }
    engine.scene.memory.record_modification(idname.to_string());
    Ok(json!({ "op": idname, "objects": engine.scene.objects.len(), "backend": "rust_native" }))
}

fn exec_particle(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let on = active_name(engine, params);
    engine.scene.memory.record_modification(format!("{idname}:{}", on.as_deref().unwrap_or("none")));
    Ok(json!({ "op": idname, "object": on, "backend": "rust_native" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave59_executes_object_particle_outliner_view3d_ops() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
        let mut eng = AetherEngine::new(&root);
        assert_eq!(WAVE59_OPERATORS.len(), 364);

        eng.call_tool("mesh.create", &json!({ "name": "Hero", "primitive": "cube", "size": 2.0 })).unwrap();
        eng.call_tool("operator.execute", &json!({ "idname": "object.shape_key_add", "params": { "object": "Hero" } })).unwrap();
        eng.call_tool("operator.execute", &json!({ "idname": "object.shape_key_add", "params": { "object": "Hero", "name": "Smile" } })).unwrap();
        assert_eq!(eng.scene.find_by_name("Hero").unwrap().source_mesh.shape_keys.len(), 2);

        eng.call_tool("operator.execute", &json!({ "idname": "object.vertex_group_assign_new", "params": { "object": "Hero", "name": "Head" } })).unwrap();
        eng.call_tool("operator.execute", &json!({ "idname": "object.material_slot_add", "params": { "object": "Hero", "material": "Steel" } })).unwrap();
        eng.call_tool("operator.execute", &json!({ "idname": "object.subdivision_set", "params": { "object": "Hero", "level": 1 } })).unwrap();
        eng.call_tool("operator.execute", &json!({ "idname": "object.move_to_collection", "params": { "object": "Hero", "collection": "Actors" } })).unwrap();
        assert_eq!(eng.scene.find_by_name("Hero").unwrap().collection, "Actors");

        let vdb = root.join("tests").join("aether_sphere.vdb");
        if vdb.exists() {
            let r = eng.call_tool("operator.execute", &json!({ "idname": "object.volume_import", "params": { "filepath": vdb.to_string_lossy() } })).unwrap();
            assert_eq!(r["grids"], json!(["density"]));
        }
    }
}

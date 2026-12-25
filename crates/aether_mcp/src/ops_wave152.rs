//! Wave 152 pure-Rust engine-backed operators (`105` real ops):
//! `object.*` (24), `node.*` (19), `wm.*` (18), `image.*` (10), `sequencer.*` (11),
//! `graph.*` (9), `nla.*` (4), `scene.*` (5), `paint.*` (5).

use crate::AetherEngine;
use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const WAVE152_OPERATORS: &[&str] = &[
    // object.* (24)
    "object.clear_override_library", "object.geometry_node_bake_delete_single",
    "object.geometry_node_bake_pack_single", "object.geometry_node_bake_single",
    "object.geometry_node_bake_unpack_single", "object.geometry_node_tree_copy_assign",
    "object.geometry_nodes_input_attribute_toggle", "object.grease_pencil_time_modifier_segment_add",
    "object.grease_pencil_time_modifier_segment_move", "object.grease_pencil_time_modifier_segment_remove",
    "object.light_linking_blocker_collection_new", "object.light_linking_blockers_link",
    "object.light_linking_blockers_select", "object.light_linking_receiver_collection_new",
    "object.light_linking_receivers_link", "object.light_linking_receivers_select",
    "object.light_linking_unlink_from_collection", "object.make_override_library",
    "object.reset_override_library", "object.select_less", "object.select_more",
    "object.shape_key_retime", "object.simulation_nodes_cache_bake",
    "object.simulation_nodes_cache_calculate_to_frame",
    // node.* (19)
    "node.clear_viewer_border", "node.group_edit", "node.group_enter_exit", "node.group_insert",
    "node.group_separate", "node.group_ungroup", "node.link_viewer", "node.node_color_preset_add",
    "node.node_copy_color", "node.parent_set", "node.read_viewlayers", "node.render_changed",
    "node.resize", "node.shader_script_update", "node.sockets_sync", "node.tree_path_parent",
    "node.view_all", "node.view_selected", "node.viewer_border",
    // wm.* (18)
    "wm.collection_export_all", "wm.grease_pencil_export_svg", "wm.interface_theme_preset_add",
    "wm.interface_theme_preset_remove", "wm.interface_theme_preset_save", "wm.keyconfig_preset_add",
    "wm.keyconfig_preset_remove", "wm.operator_cheat_sheet", "wm.operator_preset_add",
    "wm.operator_presets_cleanup", "wm.read_factory_userpref", "wm.read_history",
    "wm.read_userpref", "wm.recover_auto_save", "wm.revert_mainfile", "wm.save_auto_save",
    "wm.save_homefile", "wm.save_userpref",
    // image.* (10)
    "image.change_frame", "image.view_all", "image.view_center_cursor", "image.view_cursor_center",
    "image.view_pan", "image.view_selected", "image.view_zoom", "image.view_zoom_in",
    "image.view_zoom_out", "image.view_zoom_ratio",
    // sequencer.* (11)
    "sequencer.export_subtitles", "sequencer.refresh_all", "sequencer.reload",
    "sequencer.rendersize", "sequencer.strip_transform_fit", "sequencer.text_cursor_set",
    "sequencer.text_strip_style_preset_add", "sequencer.view_all", "sequencer.view_all_preview",
    "sequencer.view_selected", "sequencer.view_zoom_ratio",
    // graph.* (9)
    "graph.driver_variables_copy", "graph.driver_variables_paste", "graph.local_view",
    "graph.select_column", "graph.select_leftright", "graph.select_less", "graph.select_more",
    "graph.view_all", "graph.view_selected",
    // nla.* (4)
    "nla.selected_objects_add", "nla.view_all", "nla.view_frame", "nla.view_selected",
    // scene.* (5)
    "scene.freestyle_fill_range_by_selection", "scene.freestyle_stroke_material_create",
    "scene.gltf2_action_filter_refresh", "scene.gpencil_brush_preset_add",
    "scene.gpencil_material_preset_add",
    // paint.* (5)
    "paint.add_texture_paint_slot", "paint.face_select_hide", "paint.face_vert_reveal",
    "paint.vert_select_hide", "paint.visibility_invert",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Wave152State {
    pub light_receivers: BTreeMap<String, BTreeSet<String>>,
    pub light_blockers: BTreeMap<String, BTreeSet<String>>,
    pub selected_objects: BTreeSet<String>,
    #[serde(skip)]
    pub w2_socket_graphs: crate::ops_codex_w2_socket_items::SocketEditorSession,
    #[serde(default)]
    pub w2_selected_nodes: BTreeMap<String,BTreeSet<String>>,
    #[serde(skip)]
    pub w2_selection_history: crate::ops_codex_w2_selection::SelectionHistory,
    pub gn_input_attrs: BTreeMap<String, bool>,
    pub gn_bakes: BTreeMap<String, i64>,
    pub gn_packed_bakes: BTreeSet<String>,
    pub overrides: BTreeMap<String, [f64; 3]>,
    pub shape_key_times: BTreeMap<String, Vec<f64>>,
    pub gp_time_segments: Vec<(i32, i32)>,
    pub node_path_stack: Vec<String>,
    pub node_group_members: BTreeMap<String, BTreeSet<String>>,
    pub node_color: [f32; 3],
    pub node_color_presets: BTreeMap<String, [f32; 3]>,
    pub node_parents: BTreeMap<String, String>,
    pub node_sizes: BTreeMap<String, [f32; 2]>,
    pub node_view: [f32; 3],
    pub node_viewer_border: Option<[f32; 4]>,
    pub node_sockets_synced: usize,
    pub node_render_dirty: bool,
    pub node_linked_viewer: Option<String>,
    pub operator_presets: BTreeSet<String>,
    pub theme_presets: BTreeSet<String>,
    pub keyconfig_presets: BTreeSet<String>,
    pub image_pan: [f32; 2],
    pub image_zoom: f32,
    pub seq_zoom: f32,
    pub seq_text_presets: Vec<String>,
    pub seq_refreshes: usize,
    pub graph_driver_clipboard: Vec<String>,
    pub graph_local_view: bool,
    pub graph_selected_frames: BTreeSet<i32>,
    pub graph_view_range: (f64, f64),
    pub nla_tracks: Vec<String>,
    pub nla_view_range: (f64, f64),
    pub freestyle_materials: Vec<String>,
    pub freestyle_range: (i32, i32),
    pub gltf2_actions: Vec<String>,
    pub gp_brush_presets: Vec<String>,
    pub gp_material_presets: Vec<String>,
    pub paint_slots: Vec<String>,
    pub paint_hidden_faces: BTreeSet<usize>,
    pub paint_hidden_verts: BTreeSet<usize>,
}

impl Default for Wave152State {
    fn default() -> Self {
        Self {
            light_receivers: BTreeMap::new(),
            light_blockers: BTreeMap::new(),
            selected_objects: BTreeSet::new(),
            w2_socket_graphs: Default::default(),
            w2_selected_nodes: BTreeMap::new(),
            w2_selection_history: Default::default(),
            gn_input_attrs: BTreeMap::new(),
            gn_bakes: BTreeMap::new(),
            gn_packed_bakes: BTreeSet::new(),
            overrides: BTreeMap::new(),
            shape_key_times: BTreeMap::new(),
            gp_time_segments: Vec::new(),
            node_path_stack: Vec::new(),
            node_group_members: BTreeMap::new(),
            node_color: [0.35, 0.35, 0.35],
            node_color_presets: BTreeMap::new(),
            node_parents: BTreeMap::new(),
            node_sizes: BTreeMap::new(),
            node_view: [0.0, 0.0, 1.0],
            node_viewer_border: None,
            node_sockets_synced: 0,
            node_render_dirty: false,
            node_linked_viewer: None,
            operator_presets: BTreeSet::new(),
            theme_presets: BTreeSet::new(),
            keyconfig_presets: BTreeSet::new(),
            image_pan: [0.0, 0.0],
            image_zoom: 1.0,
            seq_zoom: 1.0,
            seq_text_presets: Vec::new(),
            seq_refreshes: 0,
            graph_driver_clipboard: Vec::new(),
            graph_local_view: false,
            graph_selected_frames: BTreeSet::new(),
            graph_view_range: (1.0, 250.0),
            nla_tracks: Vec::new(),
            nla_view_range: (1.0, 250.0),
            freestyle_materials: Vec::new(),
            freestyle_range: (1, 250),
            gltf2_actions: Vec::new(),
            gp_brush_presets: Vec::new(),
            gp_material_presets: Vec::new(),
            paint_slots: Vec::new(),
            paint_hidden_faces: BTreeSet::new(),
            paint_hidden_verts: BTreeSet::new(),
        }
    }
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE152_OPERATORS.contains(&idname)
}

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname.starts_with("object.") || idname.starts_with("node.") {
        crate::ops_wave152_obj_node::execute_obj_node(engine, idname, params)
    } else {
        crate::ops_wave152_wm_media::execute_wm_media(engine, idname, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::Mesh;
    use aether_math::Transform;
    use serde_json::json;

    #[test]
    fn wave152_obj_node_wm_and_media_ops_work() {
        let mut eng = AetherEngine::new(".");
        eng.scene.add_object("Cube", Mesh::create_box("Cube", [2.0, 2.0, 2.0]), Transform::default());
        eng.scene.add_object("Sun", Mesh::create_box("Sun", [0.2, 0.2, 0.2]), Transform::default());
        execute(&mut eng, "object.light_linking_receivers_link", &json!({ "object": "Sun", "target": "Cube" })).unwrap();
        let sel = execute(&mut eng, "object.light_linking_receivers_select", &json!({ "object": "Sun" })).unwrap();
        assert_eq!(sel["selected"], json!(["Cube"]));

        execute(&mut eng, "object.make_override_library", &json!({ "object": "Cube" })).unwrap();
        eng.scene.find_by_name_mut("Cube").unwrap().transform.location = [5.0, 0.0, 0.0];
        execute(&mut eng, "object.reset_override_library", &json!({ "object": "Cube" })).unwrap();
        assert_eq!(eng.scene.find_by_name("Cube").unwrap().transform.location, [0.0, 0.0, 0.0]);

        execute(&mut eng, "node.group_edit", &json!({ "tree": "MyGroup" })).unwrap();
        execute(&mut eng, "node.group_insert", &json!({ "tree": "MyGroup", "node": "Math_1" })).unwrap();
        assert_eq!(eng.w152.node_group_members["MyGroup"].len(), 1);
        execute(&mut eng, "node.group_ungroup", &json!({ "tree": "MyGroup" })).unwrap();
        assert!(!eng.node_trees.contains_key("MyGroup"));

        execute(&mut eng, "wm.operator_preset_add", &json!({ "name": "BevelWide" })).unwrap();
        assert!(eng.w152.operator_presets.contains("BevelWide"));
        assert!(execute(&mut eng, "wm.save_userpref", &json!({ "filepath": "../escape.json" })).is_err());

        execute(&mut eng, "image.view_zoom_in", &json!({})).unwrap();
        assert!(eng.w152.image_zoom > 1.0);
        execute(&mut eng, "paint.face_select_hide", &json!({ "indices": [0, 2] })).unwrap();
        let inv = execute(&mut eng, "paint.visibility_invert", &json!({ "object": "Cube" })).unwrap();
        assert_eq!(inv["hidden_faces"], 4);
        execute(&mut eng, "scene.freestyle_stroke_material_create", &json!({ "name": "Ink" })).unwrap();
        assert_eq!(eng.w152.freestyle_materials, vec!["Ink"]);
    }
}

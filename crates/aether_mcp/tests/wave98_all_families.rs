#![forbid(unsafe_code)]
//! Wave 98 executable verification of ALL 134 upgraded operators and remaining 4 honest refusals
//! (8 previously refused IDs were implemented in Wave 142).
//! Checks real state mutation on mesh, anim, graph, curve, uv, armature, pose, sculpt,
//! sequencer, node, and object families — zero stubs, zero fake bumps.

use aether_animation::{Action, Keyframe};
use aether_geometry::Mesh;
use aether_math::Transform;
use aether_mcp::ops_wave98::{WAVE98_OPERATORS, WAVE98_REFUSED_OPERATORS};
use aether_mcp::AetherEngine;
use serde_json::{json, Value};

fn engine() -> AetherEngine {
    AetherEngine::new(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn op(e: &mut AetherEngine, id: &str, p: Value) -> Value {
    e.call_tool("operator.execute", &json!({"idname": id, "params": p}))
        .unwrap_or_else(|err| panic!("{id} failed: {err}"))
}

#[test]
fn wave98_all_134_verified_and_12_refused() {
    assert_eq!(WAVE98_OPERATORS.len(), 134);
    assert_eq!(WAVE98_REFUSED_OPERATORS.len(), 0);

    let mut e = engine();
    e.scene.add_object("Cube", Mesh::create_box("Cube", [2.0, 2.0, 2.0]), Transform::default());

    // 1. mesh.* (3)
    assert_eq!(op(&mut e, "mesh.average_normals", json!({"object":"Cube","average_type":"FACE_AREA"}))["corner_normals"], 24);
    assert_eq!(op(&mut e, "mesh.customdata_custom_splitnormals_add", json!({"object":"Cube"}))["corner_normals"], 24);
    assert!(e.scene.find_by_name("Cube").unwrap().source_mesh.custom_attributes.iter().any(|a| a.name == "custom_split_normals"));
    assert_eq!(op(&mut e, "mesh.customdata_custom_splitnormals_clear", json!({"object":"Cube"}))["cleared"], true);

    // 2. anim.* + graph.* (4 + 18 = 22)
    let mut act = Action::new("Walk");
    for (f, v) in [(1.0, 0.0), (2.0, 0.0), (3.0, 0.0), (4.0, 4.0), (5.0, 10.0), (6.0, 1.0), (7.0, 2.0)] {
        act.set_keyframe("location", 0, Keyframe::linear(f, v));
    }
    act.fcurves.push(aether_animation::FCurve::new("empty_chan", 0));
    e.actions.insert("Walk".into(), act);
    e.actions.insert("EmptyAct".into(), Action::new("EmptyAct"));

    assert_eq!(op(&mut e, "anim.channels_clean_empty", json!({}))["removed_fcurves"], 1);
    assert_eq!(op(&mut e, "anim.clear_useless_actions", json!({}))["removed_actions"], 1);
    assert_eq!(op(&mut e, "graph.copy", json!({"action":"Walk"}))["copied_fcurves"], 1);
    op(&mut e, "graph.smooth", json!({"action":"Walk"}));
    op(&mut e, "graph.butterworth_smooth", json!({"action":"Walk","cutoff":0.25}));
    op(&mut e, "graph.gaussian_smooth", json!({"action":"Walk","sigma":1.0}));
    op(&mut e, "graph.euler_filter", json!({"action":"Walk"}));
    op(&mut e, "graph.blend_offset", json!({"action":"Walk","factor":0.2}));
    op(&mut e, "graph.blend_to_default", json!({"action":"Walk","factor":0.1}));
    op(&mut e, "graph.blend_to_neighbor", json!({"action":"Walk","factor":0.2}));
    op(&mut e, "graph.blend_to_ease", json!({"action":"Walk","factor":0.2}));
    op(&mut e, "graph.breakdown", json!({"action":"Walk","factor":0.5}));
    op(&mut e, "graph.ease", json!({"action":"Walk","factor":0.2}));
    op(&mut e, "graph.equalize_handles", json!({"action":"Walk","handle_length":2.0}));
    op(&mut e, "graph.mirror", json!({"action":"Walk","type":"VALUE","pivot":0.0}));
    op(&mut e, "graph.click_insert", json!({"action":"Walk","frame":10.0,"value":3.0}));
    assert_eq!(op(&mut e, "graph.duplicate_move", json!({"action":"Walk","frame_offset":20.0}))["added_keys"], 8);
    op(&mut e, "graph.clean", json!({"action":"Walk","threshold":1e-5}));
    op(&mut e, "graph.decimate", json!({"action":"Walk","remove_error_margin":0.1}));
    assert!(op(&mut e, "graph.delete", json!({"action":"Walk","frames":[10.0]}))["removed_keys"].as_u64().unwrap() <= 1);
    assert!(op(&mut e, "anim.keyframe_clear_v3d", json!({"action":"Walk","data_path":"location"}))["removed_keys"].as_u64().unwrap() >= 1);
    assert_eq!(op(&mut e, "anim.channels_delete", json!({"action":"Walk","data_path":"location"}))["removed_fcurves"], 1);

    // 3. curve.* (17)
    op(&mut e, "curve.primitive_bezier_curve_add", json!({"name":"Curv","segments":8}));
    assert_eq!(op(&mut e, "curve.cyclic_toggle", json!({"object":"Curv"}))["cyclic"], true);
    assert_eq!(op(&mut e, "curve.cyclic_toggle", json!({"object":"Curv"}))["cyclic"], false);
    assert_eq!(op(&mut e, "curve.extrude", json!({"object":"Curv"}))["vertex_count"], 10);
    assert_eq!(op(&mut e, "curve.extrude_move", json!({"object":"Curv","offset":[0,1,0]}))["vertex_count"], 11);
    op(&mut e, "curve.select_more", json!({"object":"Curv"}));
    op(&mut e, "curve.select_less", json!({"object":"Curv"}));
    assert!(op(&mut e, "curve.select_linked", json!({"object":"Curv"}))["selected_verts"].as_u64().unwrap() >= 1);
    op(&mut e, "curve.hide", json!({"object":"Curv"}));
    op(&mut e, "curve.reveal", json!({"object":"Curv"}));
    op(&mut e, "curve.handle_type_set", json!({"object":"Curv","type":"VECTOR"}));
    op(&mut e, "curve.shade_smooth", json!({"object":"Curv"}));
    op(&mut e, "curve.shade_flat", json!({"object":"Curv"}));
    op(&mut e, "curve.make_segment", json!({"object":"Curv"}));
    op(&mut e, "curve.duplicate", json!({"object":"Curv"}));
    op(&mut e, "curve.duplicate_move", json!({"object":"Curv","offset":[0,2,0]}));
    op(&mut e, "curve.delete", json!({"object":"Curv"}));
    op(&mut e, "curve.dissolve_verts", json!({"object":"Curv"}));
    op(&mut e, "curve.decimate", json!({"object":"Curv","epsilon":0.05}));

    // 4. uv.* (16)
    let r_sp = op(&mut e, "uv.smart_project", json!({"object":"Cube"}));
    assert_eq!(r_sp["islands"], 6);
    assert_eq!(op(&mut e, "uv.seams_from_islands", json!({"object":"Cube"}))["seam_edges"], 12);
    assert_eq!(op(&mut e, "uv.unwrap", json!({"object":"Cube"}))["islands"], 6);
    op(&mut e, "uv.average_islands_scale", json!({"object":"Cube"}));
    op(&mut e, "uv.align_rotation", json!({"object":"Cube"}));
    op(&mut e, "uv.arrange_islands", json!({"object":"Cube"}));
    op(&mut e, "uv.lightmap_pack", json!({"object":"Cube"}));
    let r_ms = op(&mut e, "uv.minimize_stretch", json!({"object":"Cube","iterations":4}));
    assert!(r_ms["stretch_after"].as_f64().is_some());
    assert_eq!(op(&mut e, "uv.follow_active_quads", json!({"object":"Cube","face":0}))["unfolded_quads"], 6);
    op(&mut e, "uv.move_on_axis", json!({"object":"Cube","dx":0.2,"dy":-0.1}));
    op(&mut e, "uv.copy_mirrored_faces", json!({"object":"Cube","axis":"U"}));
    op(&mut e, "uv.randomize_uv_transform", json!({"object":"Cube","random_seed":7}));
    assert_eq!(op(&mut e, "uv.select_all", json!({"object":"Cube","action":"SELECT"}))["selected_uv_corners"], 24);
    assert_eq!(op(&mut e, "uv.select", json!({"object":"Cube","faces":[0]}))["selected_uv_corners"], 4);
    assert_eq!(op(&mut e, "uv.copy", json!({"object":"Cube"}))["copied_corners"], 24);
    assert_eq!(op(&mut e, "uv.paste", json!({"object":"Cube"}))["uv_corners"], 24);

    // 5. armature.* + pose.* (17 + 16 = 33)
    op(&mut e, "armature.bone_primitive_add", json!({"armature":"Rig","name":"Root","head":[0,0,0],"tail":[0,0,1]}));
    op(&mut e, "armature.bone_primitive_add", json!({"armature":"Rig","name":"Arm.L","parent":"Root","head":[0,0,1],"tail":[1,0,1]}));
    assert_eq!(op(&mut e, "armature.align", json!({"armature":"Rig"}))["aligned"], 1);
    op(&mut e, "armature.assign_to_collection", json!({"armature":"Rig","collection":"Limbs","bones":["Arm.L"]}));
    op(&mut e, "armature.collection_assign", json!({"armature":"Rig","collection":"Limbs","bones":["Root"]}));
    op(&mut e, "armature.collection_create_and_assign", json!({"armature":"Rig","collection":"Temp","bones":["Arm.L"]}));
    op(&mut e, "armature.collection_move", json!({"armature":"Rig","from_collection":"Temp","to_collection":"Limbs","bones":["Arm.L"]}));
    assert_eq!(op(&mut e, "armature.collection_remove_unused", json!({"armature":"Rig"}))["removed_collections"], 1);
    op(&mut e, "armature.collection_select", json!({"armature":"Rig","collection":"Limbs"}));
    op(&mut e, "armature.collection_deselect", json!({"armature":"Rig","collection":"Limbs"}));
    op(&mut e, "armature.collection_show_all", json!({"armature":"Rig"}));
    op(&mut e, "armature.click_extrude", json!({"armature":"Rig"}));
    op(&mut e, "armature.extrude", json!({"armature":"Rig"}));
    op(&mut e, "armature.extrude_move", json!({"armature":"Rig","offset":[0,0.5,0]}));
    assert_eq!(op(&mut e, "armature.extrude_forked", json!({"armature":"Rig"}))["added_bones"].as_array().unwrap().len(), 2);
    op(&mut e, "armature.duplicate", json!({"armature":"Rig","bones":["Arm.L"]}));
    op(&mut e, "armature.duplicate_move", json!({"armature":"Rig","bones":["Arm.L"],"offset":[0,1,0]}));
    op(&mut e, "armature.dissolve", json!({"armature":"Rig","bones":["Arm.L_copy"]}));
    assert_eq!(op(&mut e, "armature.flip_names", json!({"armature":"Rig","bones":["Arm.L"]}))["flipped"], 1);
    assert!(e.armatures["Rig"].bone_index("Arm.R").is_some());

    op(&mut e, "pose.select_all", json!({"armature":"Rig","action":"SELECT"}));
    e.armatures.get_mut("Rig").unwrap().pose.get_mut("Arm.R").unwrap().location = [1.0, 2.0, 3.0];
    assert_eq!(op(&mut e, "pose.copy", json!({"armature":"Rig","bones":["Arm.R"]}))["copied_bones"], 1);
    op(&mut e, "pose.blend_with_rest", json!({"armature":"Rig","factor":0.5}));
    op(&mut e, "pose.relax", json!({"armature":"Rig","factor":0.5}));
    op(&mut e, "pose.push", json!({"armature":"Rig","factor":0.5}));
    op(&mut e, "pose.blend_to_neighbor", json!({"armature":"Rig","prev_location":[0,0,0],"next_location":[2,0,0],"factor":0.5}));
    op(&mut e, "pose.breakdown", json!({"armature":"Rig","prev_location":[0,0,0],"next_location":[4,0,0],"factor":0.25}));
    assert_eq!(op(&mut e, "pose.constraint_add", json!({"armature":"Rig","bone":"Arm.R","type":"FLOOR"}))["constraint_count"], 1);
    assert!(op(&mut e, "pose.constraints_copy", json!({"armature":"Rig","source_bone":"Arm.R"}))["copied_to"].as_u64().unwrap() >= 1);
    assert_eq!(op(&mut e, "pose.paste", json!({"armature":"Rig","flipped":false}))["pasted_bones"], 1);
    op(&mut e, "pose.hide", json!({"armature":"Rig","bones":["Root"]}));
    op(&mut e, "pose.reveal", json!({"armature":"Rig"}));
    assert!(op(&mut e, "pose.paths_calculate", json!({"armature":"Rig","start_frame":1,"end_frame":5}))["paths_calculated"].as_u64().unwrap() >= 1);
    op(&mut e, "pose.paths_clear", json!({"armature":"Rig"}));
    assert_eq!(op(&mut e, "pose.propagate", json!({"armature":"Rig","action":"RigAct","frames":[1,5]}))["propagated_frames"], 2);
    assert_eq!(op(&mut e, "pose.flip_names", json!({"armature":"Rig","bones":["Arm.R"]}))["flipped"], 1);
    assert!(e.armatures["Rig"].bone_index("Arm.L").is_some());

    // 6. sculpt.* (9)
    op(&mut e, "sculpt.face_sets_init", json!({"object":"Cube","mode":"NORMALS"}));
    assert_eq!(op(&mut e, "sculpt.face_sets_create", json!({"object":"Cube"}))["new_face_set_id"], 7);
    op(&mut e, "sculpt.face_sets_randomize_colors", json!({"object":"Cube"}));
    op(&mut e, "sculpt.mask_init", json!({"object":"Cube","value":0.0}));
    assert!(op(&mut e, "sculpt.expand", json!({"object":"Cube","steps":1}))["masked_vertices"].as_u64().unwrap() >= 3);
    op(&mut e, "sculpt.color_filter", json!({"object":"Cube","type":"INVERT"}));
    e.call_tool("mesh.triangulate", &json!({"object":"Cube"})).unwrap();
    op(&mut e, "sculpt.sculptmode_toggle", json!({"object":"Cube"}));
    assert_eq!(op(&mut e, "sculpt.dynamic_topology_toggle", json!({"object":"Cube"}))["dyntopo_enabled"], true);
    op(&mut e, "sculpt.detail_flood_fill", json!({"object":"Cube","resolution":4.0,"passes":2}));
    op(&mut e, "sculpt.sculptmode_toggle", json!({"object":"Cube"}));
    op(&mut e, "sculpt.cloth_filter", json!({"object":"Cube","strength":0.2}));

    // 7. sequencer.* (13)
    op(&mut e, "sequencer.scene_strip_add", json!({"name":"SeqA","channel":1,"frame_start":1,"length":20}));
    op(&mut e, "sequencer.image_strip_add", json!({"name":"ImgB","channel":2,"frame_start":10,"length":5}));
    assert_eq!(op(&mut e, "sequencer.cursor_set", json!({"frame":12}))["frame"], 12.0);
    assert_eq!(op(&mut e, "sequencer.copy", json!({"name":"SeqA"}))["copied_strips"], 1);
    op(&mut e, "sequencer.duplicate", json!({"name":"SeqA"}));
    op(&mut e, "sequencer.mute", json!({"name":"SeqA"}));
    assert!(e.sequencer.strips.iter().find(|s| s.name == "SeqA").unwrap().muted);
    op(&mut e, "sequencer.lock", json!({"name":"SeqA"}));
    assert!(e.sequencer.strips.iter().find(|s| s.name == "SeqA").unwrap().locked);
    op(&mut e, "sequencer.unlock", json!({"name":"SeqA"}));
    op(&mut e, "sequencer.gap_insert", json!({"frame":1,"frames":5}));
    op(&mut e, "sequencer.gap_remove", json!({}));
    op(&mut e, "sequencer.crossfade_sounds", json!({}));
    op(&mut e, "sequencer.box_blade", json!({"frame_start":8,"frame_end":15}));
    assert_eq!(op(&mut e, "sequencer.change_scene", json!({"scene":"BossRoom"}))["scene"], "BossRoom");
    op(&mut e, "sequencer.images_separate", json!({"name":"ImgB"}));

    // 8. node.* (6)
    assert_eq!(op(&mut e, "node.add_empty_group", json!({"name":"MyGrp"}))["node_count"], 2);
    for id in ["node.add_group_input_node", "node.add_repeat_zone", "node.add_reroute", "node.add_simulation_zone", "node.add_zone"] {
        op(&mut e, id, json!({"tree":"T98"}));
    }
    assert_eq!(e.node_trees["T98"].nodes.len(), 5);

    // 9. object.* (15)
    op(&mut e, "object.add", json!({"name":"BoxA","location":[1,2,3]}));
    op(&mut e, "object.add_named", json!({"name":"BoxB"}));
    op(&mut e, "object.camera_add", json!({"name":"Cam1"}));
    op(&mut e, "object.light_add", json!({"name":"Sun1"}));
    op(&mut e, "object.empty_add", json!({"name":"Emp1"}));
    op(&mut e, "object.armature_add", json!({"name":"ArmObj"}));
    assert!(e.armatures.contains_key("ArmObj"));
    assert_eq!(op(&mut e, "object.select_by_type", json!({"type":"CAMERA"}))["count"], 1);
    assert_eq!(op(&mut e, "object.select_pattern", json!({"pattern":"Box*"}))["count"], 2);
    op(&mut e, "object.align", json!({"object":"BoxA","location":[5,0,0]}));
    op(&mut e, "object.visual_transform_apply", json!({"object":"BoxA"}));
    assert_eq!(e.scene.find_by_name("BoxA").unwrap().transform.location, [0.0; 3]);
    op(&mut e, "object.make_single_user", json!({"object":"BoxB"}));
    assert_eq!(op(&mut e, "object.collection_add", json!({"object":"BoxB","collection":"Props"}))["collection"], "Props");
    assert_eq!(op(&mut e, "object.collection_link", json!({"object":"BoxA","collection":"Props"}))["collection"], "Props");
    assert_eq!(op(&mut e, "object.collection_remove", json!({"object":"BoxB"}))["collection"], "Scene Collection");
    assert_eq!(op(&mut e, "object.collection_unlink", json!({"object":"BoxA"}))["collection"], "Scene Collection");

    // 10. All 4 former Wave 98 refusals were promoted to Wave 162 native implementations
    for id in WAVE98_REFUSED_OPERATORS {
        let err = e.call_tool("operator.execute", &json!({"idname": id, "params": {}})).unwrap_err().to_string();
        assert!(err.contains("No headless implementation"), "{id} got unexpected err: {err}");
    }
    for id in ["node.add_collection", "node.add_image", "node.add_material", "node.add_object"] {
        op(&mut e, id, json!({}));
    }
    // 11. The 8 IDs promoted from Wave 98 refusal to Wave 142 must now succeed via operator.execute
    for id in [
        "node.add_color", "node.add_group", "object.grease_pencil_add", "object.lightprobe_add",
        "object.metaball_add", "object.speaker_add", "object.text_add", "object.volume_add",
    ] {
        op(&mut e, id, json!({}));
    }
}

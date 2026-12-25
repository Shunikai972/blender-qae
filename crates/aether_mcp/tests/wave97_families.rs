#![forbid(unsafe_code)]
//! Wave 97 executable state-mutation verification for 31 distinct operators across
//! `uv.*`, `curve.*`, `node.*`, `sequencer.*`, `armature.*`, `pose.*`, `sculpt.*`, `scene.delete`.
use aether_geometry::Mesh;
use aether_math::Transform;
use aether_mcp::AetherEngine;
use serde_json::{json, Value};

fn op(e: &mut AetherEngine, id: &str, p: Value) -> Value {
    e.call_tool("operator.execute", &json!({"idname": id, "params": p})).unwrap()
}

#[test]
fn wave97_uv_curve_node_sequencer_armature_pose_sculpt_scene() {
    let mut e = AetherEngine::new(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    e.scene.add_object("Cube", Mesh::create_box("Cube", [2.0, 2.0, 2.0]), Transform::default());

    // UV projections (4 distinct)
    for id in ["uv.cube_project", "uv.cylinder_project", "uv.sphere_project", "uv.reset"] {
        let r = op(&mut e, id, json!({"object":"Cube"}));
        assert_eq!(r["corner_uv_count"], 24, "{id}");
    }
    assert_eq!(
        e.scene.find_by_name("Cube").unwrap().source_mesh.uv_layers[0].face_corner_uvs[0][0],
        [0.0, 0.0]
    );

    // Curves (5 primitives)
    for (id, nm) in [
        ("curve.primitive_bezier_curve_add", "Bez"),
        ("curve.primitive_nurbs_path_add", "Path"),
        ("curve.primitive_nurbs_curve_add", "Nurbs"),
        ("curve.primitive_bezier_circle_add", "BezCirc"),
        ("curve.primitive_nurbs_circle_add", "NurbsCirc"),
    ] {
        op(&mut e, id, json!({"name": nm}));
        assert!(e.scene.find_by_name(nm).is_some(), "{id}");
    }

    // Nodes (7 ops)
    op(&mut e, "node.new_geometry_node_group_assign", json!({"tree":"T"}));
    op(&mut e, "node.add_node", json!({"tree":"T","id":"n1"}));
    op(&mut e, "node.duplicate", json!({"tree":"T","id":"n1"}));
    op(&mut e, "node.link", json!({"tree":"T","from":"n1","to":"n1_copy"}));
    assert_eq!(op(&mut e, "node.select_all", json!({"tree":"T"}))["node_count"], 2);
    assert_eq!(op(&mut e, "node.links_cut", json!({"tree":"T"}))["cleared_links"], 1);
    assert_eq!(op(&mut e, "node.delete", json!({"tree":"T","id":"n1_copy"}))["removed"], 1);

    // Sequencer (5 ops)
    op(&mut e, "sequencer.scene_strip_add", json!({"name":"S1","frame_start":1,"length":20}));
    op(&mut e, "sequencer.effect_strip_add", json!({"name":"FX","frame_start":1,"length":10}));
    assert_eq!(op(&mut e, "sequencer.split", json!({"name":"S1","frame":10}))["split"], true);
    assert_eq!(op(&mut e, "sequencer.select_all", json!({}))["strip_count"], 3);
    assert_eq!(op(&mut e, "sequencer.delete", json!({"name":"FX"}))["removed"], 1);

    // Armature & Pose (7 ops)
    op(&mut e, "armature.bone_primitive_add", json!({"armature":"Rig","name":"Root","head":[0,0,0],"tail":[0,0,1]}));
    op(&mut e, "armature.bone_primitive_add", json!({"armature":"Rig","name":"Tip","parent":"Root","head":[0,0,1],"tail":[0,0,2]}));
    assert_eq!(op(&mut e, "armature.select_all", json!({"armature":"Rig"}))["bone_count"], 2);
    let arm = e.armatures.get_mut("Rig").unwrap();
    arm.pose.insert("Root".into(), aether_rigging::PoseTransform { location: [1.0, 2.0, 3.0], rotation_euler: [0.5, 0.0, 0.0], scale: [2.0, 2.0, 2.0] });
    op(&mut e, "pose.loc_clear", json!({"armature":"Rig"}));
    assert_eq!(e.armatures["Rig"].pose["Root"].location, [0.0; 3]);
    op(&mut e, "pose.rot_clear", json!({"armature":"Rig"}));
    assert_eq!(e.armatures["Rig"].pose["Root"].rotation_euler, [0.0; 3]);
    op(&mut e, "pose.scale_clear", json!({"armature":"Rig"}));
    assert_eq!(e.armatures["Rig"].pose["Root"].scale, [1.0; 3]);
    e.armatures.get_mut("Rig").unwrap().pose.get_mut("Root").unwrap().location = [4.0, 0.0, 0.0];
    op(&mut e, "pose.transforms_clear", json!({"armature":"Rig"}));
    assert_eq!(e.armatures["Rig"].pose["Root"].location, [0.0; 3]);
    assert_eq!(op(&mut e, "armature.delete", json!({"armature":"Rig","name":"Tip"}))["removed"], 1);

    // Sculpt (2 ops)
    op(&mut e, "sculpt.mesh_filter", json!({"object":"Cube"}));
    assert!(e.scene.find_by_name("Cube").unwrap().source_mesh.bounds().max.x < 1.0);
    op(&mut e, "sculpt.symmetrize", json!({"object":"Cube"}));

    // Scene delete (1 op)
    assert_eq!(op(&mut e, "scene.delete", json!({}))["reset"], true);
    assert!(e.scene.objects.is_empty());
}

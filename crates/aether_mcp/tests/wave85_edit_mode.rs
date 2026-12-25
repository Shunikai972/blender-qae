#![forbid(unsafe_code)]
use aether_geometry::{AttributeValues, CustomAttribute, Mesh, UvLayer};
use aether_math::Transform;
use aether_mcp::AetherEngine;
use serde_json::{json, Value};

fn engine_with_cube() -> AetherEngine {
    let mut e = AetherEngine::new(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let mut cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    cube.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: (0..6)
            .map(|fi| {
                let u = fi as f32 * 0.1;
                vec![[u, 0.0], [u + 0.1, 0.0], [u + 0.1, 1.0], [u, 1.0]]
            })
            .collect(),
    });
    cube.custom_attributes.push(CustomAttribute {
        name: "height".into(),
        domain: "POINT".into(),
        values: AttributeValues::Float(cube.vertices.iter().map(|v| v[2] as f32).collect()),
    });
    cube.faces[1].material_index = 1; // +Z face has distinct material
    e.scene.add_object("Cube", cube, Transform::default());
    e
}

fn op(e: &mut AetherEngine, id: &str, p: Value) -> Result<Value, aether_core::AetherError> {
    e.call_tool("operator.execute", &json!({"idname": id, "params": p}))
}

#[test]
fn edit_mode_delete_duplicate_separate_split_and_undo() {
    let mut e = engine_with_cube();
    // Refuses empty selection, never deletes object!
    assert!(op(&mut e, "mesh.delete", json!({"object": "Cube"})).is_err());
    assert!(op(&mut e, "mesh.duplicate", json!({"object": "Cube"})).is_err());
    assert!(e.scene.find_by_name("Cube").is_some());

    // Select +Z face by normal
    let s = e
        .call_tool("mesh.select", &json!({"object": "Cube", "action": "NORMAL", "normal": [0, 0, 1], "angle_rad": 0.1}))
        .unwrap();
    assert_eq!(s["selection"]["faces"], 1);

    // Duplicate + offset inside same mesh preserving UV layer
    e.call_tool("transaction.begin", &json!({"label": "dup"})).unwrap();
    let d = op(&mut e, "mesh.duplicate_move", json!({"object": "Cube", "offset": [0, 0, 2]})).unwrap();
    assert_eq!(d["vertices"], 12);
    assert_eq!(d["faces"], 7);
    assert_eq!(d["stats"]["preserved_uv_layers"], 1);
    e.call_tool("transaction.rollback", &json!({})).unwrap();
    assert_eq!(e.scene.find_by_name("Cube").unwrap().source_mesh.vertices.len(), 8);

    // Delete +Z face inside transaction, verify object still exists and hole can be filled
    e.call_tool("transaction.begin", &json!({"label": "del_face"})).unwrap();
    let del = op(&mut e, "mesh.delete", json!({"object": "Cube", "type": "FACE"})).unwrap();
    assert_eq!(del["faces"], 5);
    assert_eq!(del["vertices"], 8);
    assert!(e.scene.find_by_name("Cube").is_some());
    let fill = op(&mut e, "mesh.fill_holes", json!({"object": "Cube", "sides": 4})).unwrap();
    assert_eq!(fill["holes_filled"], 1);
    assert_eq!(fill["faces"], 6);
    e.call_tool("transaction.rollback", &json!({})).unwrap();

    // Separate by material
    let sep = op(&mut e, "mesh.separate", json!({"object": "Cube", "type": "MATERIAL"})).unwrap();
    assert_eq!(sep["separated"], true);
    assert_eq!(e.scene.find_by_name("Cube").unwrap().source_mesh.faces.len(), 5);
    assert_eq!(e.scene.find_by_name("Cube_Mat1").unwrap().source_mesh.faces.len(), 1);

    // Separate loose on joined geometry
    e.call_tool("mesh.join", &json!({"target": "Cube", "objects": ["Cube_Mat1"]})).unwrap();
    let loose = op(&mut e, "mesh.separate", json!({"object": "Cube", "type": "LOOSE"})).unwrap();
    assert_eq!(loose["separated"], true);
    assert_eq!(e.scene.objects.len(), 2);

    // Split detaches selected faces in-place
    e.call_tool("mesh.select", &json!({"object": "Cube", "action": "INDICES", "faces": [0]})).unwrap();
    let sp = op(&mut e, "mesh.split", json!({"object": "Cube"})).unwrap();
    assert_eq!(sp["duplicated_boundary_vertices"], 4);
}

#[test]
fn selection_hide_reveal_extrude_hull_and_proportional_move() {
    let mut e = engine_with_cube();
    // Hide +Z face, select_all must skip hidden face
    e.call_tool("mesh.select", &json!({"object": "Cube", "action": "INDICES", "faces": [1]})).unwrap();
    op(&mut e, "mesh.hide", json!({"object": "Cube"})).unwrap();
    let sa = op(&mut e, "mesh.select_all", json!({"object": "Cube", "action": "SELECT"})).unwrap();
    assert_eq!(sa["selected_faces"], 5);
    e.call_tool("mesh.select", &json!({"object": "Cube", "action": "REVEAL"})).unwrap();

    // Sharp edges on cube = all 12 edges
    let sharp = op(&mut e, "mesh.edges_select_sharp", json!({"object": "Cube", "sharpness": 0.5})).unwrap();
    assert_eq!(sharp["selection"]["edges"], 12);

    // Linked flat from face 0 = only 1 face on a 90-degree cube
    let lf = op(&mut e, "mesh.faces_select_linked_flat", json!({"object": "Cube", "faces": [0], "sharpness": 0.1})).unwrap();
    assert_eq!(lf["selection"]["faces"], 1);

    // Edge ring on cube = 4 parallel edges
    let er = op(&mut e, "mesh.edgering_select", json!({"object": "Cube", "edge": 0})).unwrap();
    assert_eq!(er["selection"]["edges"], 4);

    // Extrude repeat 2x on face 1
    let ex = op(&mut e, "mesh.extrude_repeat", json!({"object": "Cube", "faces": [1], "steps": 2, "offset": [0, 0, 1]})).unwrap();
    assert_eq!(ex["faces"], 14);

    // Exact convex hull matches volume 16.0 (2x2x4 box)
    op(&mut e, "mesh.select_all", json!({"object": "Cube", "action": "SELECT"})).unwrap();
    let hull = op(&mut e, "mesh.convex_hull", json!({"object": "Cube"})).unwrap();
    let vol = hull["signed_volume"].as_f64().unwrap();
    assert!((vol - 16.0).abs() < 1e-8, "vol={vol}");

    // Attribute selection on preserved POINT attribute (4 original + 2x4 extruded copies = 12)
    let asel = e.call_tool("mesh.select", &json!({"object": "Cube", "action": "ATTRIBUTE", "attribute": "height", "min_value": 0.5})).unwrap();
    assert_eq!(asel["selection"]["verts"], 12);

    // Proportional move
    let pm = e.call_tool("mesh.proportional_move", &json!({"object": "Cube", "verts": [4], "offset": [0, 0, 0.5], "radius": 3.0, "falloff": "LINEAR"})).unwrap();
    assert!(pm["touched_vertices"].as_u64().unwrap() >= 2);

    // Cleanup report
    let rep = e.call_tool("mesh.cleanup_report", &json!({"object": "Cube"})).unwrap();
    assert_eq!(rep["watertight_manifold"], true);
}

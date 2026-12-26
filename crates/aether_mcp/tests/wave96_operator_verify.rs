#![forbid(unsafe_code)]
//! Wave 96 executable verification for 25 previously unverified operator routes in `aether_mcp`.
use aether_geometry::{AttributeValues, Mesh, ShapeKey};
use aether_math::Transform;
use aether_mcp::AetherEngine;
use serde_json::{json, Value};

fn fresh() -> AetherEngine {
    let mut e = AetherEngine::new(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let mut c = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    c.vertex_colors.insert("Col".into(), (0..8).map(|i| [i as f32 / 8.0, 0.0, 0.0, 1.0]).collect());
    c.shape_keys.push(ShapeKey { name: "Tall".into(), value: 1.0, offsets: vec![[0.0, 0.0, 1.0]; 8] });
    e.scene.add_object("Cube", c, Transform::default());
    e
}

fn op(e: &mut AetherEngine, id: &str, p: Value) -> Value {
    e.call_tool("operator.execute", &json!({"idname": id, "params": p})).unwrap()
}

#[test]
fn wave96_mesh_material_wm_operators_mutate_real_state() {
    // 1. mesh.attribute_set
    let mut e = fresh();
    let r = op(&mut e, "mesh.attribute_set", json!({"object":"Cube","name":"w","value":0.75}));
    assert_eq!(r["count"], 8);
    assert!(e.scene.find_by_name("Cube").unwrap().source_mesh.custom_attributes.iter().any(|a| a.name == "w"));

    // 2. mesh.bisect (strict EDIT context required by ops_codex_w2_modal_mesh)
    let mut e_bis = fresh();
    let cube_m = e_bis.scene.find_by_name("Cube").unwrap().source_mesh.clone();
    let all_v: Vec<u32> = (0..cube_m.vertices.len() as u32).collect();
    let all_e: Vec<u32> = (0..cube_m.edges.len() as u32).collect();
    let all_f: Vec<u32> = (0..cube_m.faces.len() as u32).collect();
    e_bis.call_tool("mesh.edit_context_set", &json!({
        "object":"Cube",
        "selection":{"mode":"FACE","verts":all_v,"edges":all_e,"faces":all_f,"hidden_verts":[],"hidden_edges":[],"hidden_faces":[],"active_vert":0,"active_face":0}
    })).unwrap();
    let r = op(&mut e_bis, "mesh.bisect", json!({"object":"Cube","plane_co":[0,0,0],"plane_no":[0,0,1]}));
    assert_eq!(r["inserted_edges"].as_array().unwrap().len(), 4);

    // 3. mesh.blend_from_shape
    let mut e = fresh();
    let r = op(&mut e, "mesh.blend_from_shape", json!({"object":"Cube","blend":0.5}));
    assert_eq!(r["blended_vertices"], 8);
    assert!((e.scene.find_by_name("Cube").unwrap().source_mesh.bounds().max.z - 1.5).abs() < 1e-9);

    // 4. mesh.circularize
    let mut e = fresh();
    let r = op(&mut e, "mesh.circularize", json!({"object":"Cube"}));
    assert_eq!(r["vertices"], 8);

    // 5-6. mesh.colors_reverse & mesh.colors_rotate
    let mut e = fresh();
    let first0 = e.scene.find_by_name("Cube").unwrap().source_mesh.vertex_colors["Col"][0][0];
    op(&mut e, "mesh.colors_reverse", json!({"object":"Cube"}));
    let first1 = e.scene.find_by_name("Cube").unwrap().source_mesh.vertex_colors["Col"][0][0];
    assert_ne!(first0, first1);
    op(&mut e, "mesh.colors_rotate", json!({"object":"Cube"}));
    let first2 = e.scene.find_by_name("Cube").unwrap().source_mesh.vertex_colors["Col"][0][0];
    assert_ne!(first1, first2);

    // 7-10. mesh.customdata_skin_add/clear, face_sets_clear, mask_clear
    let mut e = fresh();
    op(&mut e, "mesh.customdata_skin_add", json!({"object":"Cube"}));
    assert!(e.scene.find_by_name("Cube").unwrap().source_mesh.custom_attributes.iter().any(|a| a.name == "skin_radius"));
    op(&mut e, "mesh.customdata_skin_clear", json!({"object":"Cube"}));
    assert!(!e.scene.find_by_name("Cube").unwrap().source_mesh.custom_attributes.iter().any(|a| a.name == "skin_radius"));
    let m = &mut e.scene.find_by_name_mut("Cube").unwrap().source_mesh;
    m.custom_attributes.push(aether_geometry::CustomAttribute { name: "face_set".into(), domain: "FACE".into(), values: AttributeValues::Int(vec![1; 6]) });
    m.custom_attributes.push(aether_geometry::CustomAttribute { name: "sculpt_mask".into(), domain: "POINT".into(), values: AttributeValues::Float(vec![0.5; 8]) });
    op(&mut e, "mesh.customdata_face_sets_clear", json!({"object":"Cube"}));
    op(&mut e, "mesh.customdata_mask_clear", json!({"object":"Cube"}));
    assert!(!e.scene.find_by_name("Cube").unwrap().source_mesh.custom_attributes.iter().any(|a| a.name == "face_set" || a.name == "sculpt_mask"));

    // 11. mesh.dissolve_limited (dissolves coplanar faces at default 5 deg limit; respects angle_limit)
    let mut e = fresh();
    let r_none = op(&mut e, "mesh.dissolve_limited", json!({"object":"Cube","angle_limit":0.0872665}));
    assert_eq!(r_none["dissolved"], false); // 90 deg cube edges exceed 5 deg
    e.call_tool("mesh.triangulate", &json!({"object":"Cube"})).unwrap();
    let r = op(&mut e, "mesh.dissolve_limited", json!({"object":"Cube","angle_limit":0.0872665}));
    assert_eq!(r["dissolved"], true);
    assert_eq!(r["dissolved_count"], 6); // 12 coplanar tris merged back to 6 cube quads!

    // 12. mesh.flip_quad_tessellation
    let mut e = fresh();
    let v0 = e.scene.find_by_name("Cube").unwrap().source_mesh.faces[0].vertices.clone();
    op(&mut e, "mesh.flip_quad_tessellation", json!({"object":"Cube"}));
    let v1 = e.scene.find_by_name("Cube").unwrap().source_mesh.faces[0].vertices.clone();
    assert_ne!(v0, v1);

    // 13. mesh.loopcut_slide (strict EDIT context + explicit macro schema)
    let mut e = fresh();
    let cube_m = e.scene.find_by_name("Cube").unwrap().source_mesh.clone();
    let all_v: Vec<u32> = (0..cube_m.vertices.len() as u32).collect();
    let all_e: Vec<u32> = (0..cube_m.edges.len() as u32).collect();
    let all_f: Vec<u32> = (0..cube_m.faces.len() as u32).collect();
    e.call_tool("mesh.edit_context_set", &json!({
        "object":"Cube",
        "selection":{"mode":"EDGE","verts":all_v,"edges":all_e,"faces":all_f,"hidden_verts":[],"hidden_edges":[],"hidden_faces":[],"active_vert":0,"active_face":0}
    })).unwrap();
    let r = op(&mut e, "mesh.loopcut_slide", json!({
        "object":"Cube",
        "MESH_OT_loopcut":{"edge_index":0,"number_cuts":1},
        "TRANSFORM_OT_edge_slide":{"value":0.0}
    }));
    assert!(!r["inserted_vertices"].as_array().unwrap().is_empty());
    assert!(e.scene.find_by_name("Cube").unwrap().source_mesh.faces.len() > 6);

    // 14. mesh.symmetrize
    let mut e = fresh();
    let r = op(&mut e, "mesh.symmetrize", json!({"object":"Cube"}));
    assert!(r["note"].is_string());

    // 15. mesh.tris_convert_to_quads
    let mut e = fresh();
    e.call_tool("mesh.triangulate", &json!({"object":"Cube"})).unwrap();
    let r = op(&mut e, "mesh.tris_convert_to_quads", json!({"object":"Cube"}));
    assert_eq!(r["quads_formed"], 6);

    // 16-17. mesh.vertices_smooth & mesh.vertices_smooth_laplacian
    let mut e = fresh();
    op(&mut e, "mesh.vertices_smooth", json!({"object":"Cube","factor":0.5,"repeat":1}));
    assert!(e.scene.find_by_name("Cube").unwrap().source_mesh.bounds().max.x < 1.0);
    op(&mut e, "mesh.vertices_smooth_laplacian", json!({"object":"Cube","lambda_factor":0.5,"repeat":1}));

    // 18-20. material.new, copy, paste
    let mut e = fresh();
    op(&mut e, "material.new", json!({"object":"Cube","name":"Gold"}));
    let cp = op(&mut e, "material.copy", json!({"object":"Cube"}));
    assert_eq!(cp["copied_material"], "Gold");
    e.scene.add_object("Other", Mesh::create_box("Other", [1.0; 3]), Transform::default());
    op(&mut e, "material.paste", json!({"object":"Other"}));
    assert!(e.scene.find_by_name("Other").unwrap().source_mesh.material_slots.contains(&"Gold".to_string()));

    // 21-22. wm.batch_rename & wm.blend_strings_utf8_validate
    let v = op(&mut e, "wm.blend_strings_utf8_validate", json!({}));
    assert_eq!(v["all_utf8_valid"], true);
    let br = op(&mut e, "wm.batch_rename", json!({"prefix":"Hero_"}));
    assert_eq!(br["renamed"], 2);
    assert!(e.scene.find_by_name("Hero_Cube").is_some());

    // 23-24. wm.alembic_export & wm.alembic_import roundtrip
    let tmp = std::env::temp_dir().join("aether_w96_abc.abc");
    let p = tmp.to_string_lossy().to_string();
    let ex = op(&mut e, "wm.alembic_export", json!({"object":"Hero_Cube","filepath":p}));
    assert!(ex["bytes"].as_u64().unwrap() > 100);
    let im = op(&mut e, "wm.alembic_import", json!({"filepath":p}));
    assert_eq!(im["vertices"], 8);
    assert_eq!(im["faces"], 6);
    let _ = std::fs::remove_file(tmp);

    // 25. render.swap_dimensions
    let r = op(&mut e, "render.swap_dimensions", json!({"width":1280,"height":720}));
    assert_eq!(r["width"], 720);
    assert_eq!(r["height"], 1280);
}

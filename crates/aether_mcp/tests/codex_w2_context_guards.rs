#![forbid(unsafe_code)]
//! Counterparts to the successful Wave83, Wave96 and Wave98 calls.
use aether_geometry::Mesh;
use aether_math::Transform;
use aether_mcp::AetherEngine;
use serde_json::{json, Value};

fn fresh() -> AetherEngine {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut engine = AetherEngine::new(root);
    engine.scene.add_object("Cube", Mesh::create_box("Cube", [2.; 3]), Transform::default());
    engine
}

fn reject(engine: &mut AetherEngine, op: &str, params: Value, reason: &str) {
    let before = serde_json::to_value(&engine.scene).unwrap();
    let err = engine.call_tool("operator.execute", &json!({"idname":op, "params":params})).unwrap_err();
    assert!(err.to_string().contains(reason), "{op}: {err}");
    assert_eq!(before, serde_json::to_value(&engine.scene).unwrap(), "{op}");
}

#[test]
fn edit_operations_reject_an_object_without_edit_context() {
    let mut e = fresh();
    reject(&mut e, "mesh.bisect", json!({
        "object":"Cube", "plane_co":[0,0,0], "plane_no":[0,0,1]
    }), "EDIT");
    reject(&mut e, "mesh.loopcut_slide", json!({
        "object":"Cube", "MESH_OT_loopcut":{"edge_index":0,"number_cuts":1},
        "TRANSFORM_OT_edge_slide":{"value":0.0}
    }), "EDIT");
}

#[test]
fn triangulation_alone_does_not_enter_sculpt_mode() {
    let mut e = fresh();
    e.call_tool("mesh.triangulate", &json!({"object":"Cube"})).unwrap();
    reject(&mut e, "sculpt.dynamic_topology_toggle", json!({"object":"Cube"}), "SCULPT");
}

#[test]
fn png_batch_requires_explicit_detection_flags() {
    let mut e = fresh();
    for flag in ["use_sequence_detection", "use_udim_detection"] {
        let mut p = json!({"directory":"tests","files":[],"use_sequence_detection":false,"use_udim_detection":false});
        p[flag] = json!(true);
        reject(&mut e, "image.open_images", p, "sequence and UDIM");
    }
    let result = e.call_tool("operator.execute", &json!({
        "idname":"image.open_images","params":{"directory":"tests","files":[],
        "use_sequence_detection":false,"use_udim_detection":false}
    })).unwrap();
    assert_eq!(result["status"], "CANCELLED");
    assert_eq!(result["changed"], false);
}

#[test]
fn active_rail_supports_signed_slide_and_undo_but_rejects_ambiguous_destinations() {
    let mut e = fresh();
    let m = &e.scene.find_by_name("Cube").unwrap().source_mesh;
    let [a,b] = m.edges[0];
    let start = m.vertices[a as usize];
    let end = m.vertices[b as usize];
    e.call_tool("mesh.edit_context_set", &json!({
        "object":"Cube","selection":{"mode":"VERT","verts":[a],"edges":[],"faces":[],
        "hidden_verts":[],"hidden_edges":[],"hidden_faces":[],"active_vert":a,"active_face":null}
    })).unwrap();
    let before = serde_json::to_value(&e.scene).unwrap();
    let mut params = json!({"object":"Cube","value":-0.25,"use_clamp":false,"correct_uv":false,
                            "rails":{(a.to_string()):[b,null]}});
    params["active_vertex"] = json!(b);
    reject(&mut e, "transform.vert_slide", params.clone(), "conflicts");
    params["active_vertex"] = json!(a);
    params["rails"][a.to_string()][1] = json!(b);
    reject(&mut e, "transform.vert_slide", params.clone(), "proportional");
    params["rails"][a.to_string()][1] = Value::Null;
    let result = e.call_tool("operator.execute",&json!({"idname":"transform.vert_slide","params":params})).unwrap();
    assert_eq!(result["changed"],true);
    let point=e.scene.find_by_name("Cube").unwrap().source_mesh.vertices[a as usize];
    for i in 0..3 {
        assert!((point[i] - (start[i]-0.25*(end[i]-start[i]))).abs()<1e-10);
    }
    e.call_tool("transaction.undo",&json!({})).unwrap();
    assert_eq!(before, serde_json::to_value(&e.scene).unwrap());
}

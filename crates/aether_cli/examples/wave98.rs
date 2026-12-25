//! Wave 98 differential probe driver exercising real Rust operators against Blender 5.2.2 LTS.
use aether_animation::{Action, Keyframe};
use aether_geometry::Mesh;
use aether_math::Transform;
use aether_mcp::AetherEngine;
use serde_json::json;

fn main() {
    let mut e = AetherEngine::new(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    e.scene.add_object("Cube", Mesh::create_box("Cube", [2.0, 2.0, 2.0]), Transform::default());

    let sp = e.call_tool("operator.execute", &json!({"idname":"uv.smart_project","params":{"object":"Cube"}})).unwrap();
    let seams = e.call_tool("operator.execute", &json!({"idname":"uv.seams_from_islands","params":{"object":"Cube"}})).unwrap();

    // Curve cyclic toggle (open -> closed -> open)
    e.call_tool("operator.execute", &json!({"idname":"curve.primitive_bezier_curve_add","params":{"name":"C","segments":4}})).unwrap();
    let cyc_on = e.call_tool("operator.execute", &json!({"idname":"curve.cyclic_toggle","params":{"object":"C"}})).unwrap();
    let cyc_off = e.call_tool("operator.execute", &json!({"idname":"curve.cyclic_toggle","params":{"object":"C"}})).unwrap();

    // Graph euler filter unwrapping +/- 2*pi jump & mirror
    let mut act = Action::new("Rot");
    for (f, v) in [(1.0, 0.1), (2.0, 0.1 + std::f64::consts::TAU), (3.0, 0.2 + std::f64::consts::TAU)] {
        act.set_keyframe("rotation_euler", 0, Keyframe::linear(f, v));
    }
    e.actions.insert("Rot".into(), act);
    e.call_tool("operator.execute", &json!({"idname":"graph.euler_filter","params":{"action":"Rot"}})).unwrap();
    let euler_vals: Vec<f64> = e.actions["Rot"].fcurves[0].keyframes.iter().map(|k| k.value).collect();
    e.call_tool("operator.execute", &json!({"idname":"graph.mirror","params":{"action":"Rot","type":"VALUE","pivot":0.0}})).unwrap();
    let mirrored_vals: Vec<f64> = e.actions["Rot"].fcurves[0].keyframes.iter().map(|k| k.value).collect();

    // Armature flip_names
    e.call_tool("operator.execute", &json!({"idname":"armature.bone_primitive_add","params":{"armature":"Rig","name":"Hand.L","head":[0,0,0],"tail":[1,0,0]}})).unwrap();
    e.call_tool("operator.execute", &json!({"idname":"armature.flip_names","params":{"armature":"Rig","bones":["Hand.L"]}})).unwrap();
    let flipped_name = e.armatures["Rig"].bones[0].name.clone();

    println!("{}", serde_json::to_string(&json!({
        "uv_islands": sp["islands"],
        "uv_seam_edges": seams["seam_edges"],
        "cyclic_on": cyc_on["cyclic"],
        "cyclic_off": cyc_off["cyclic"],
        "euler_vals": euler_vals,
        "mirrored_vals": mirrored_vals,
        "flipped_name": flipped_name,
    })).unwrap());
}

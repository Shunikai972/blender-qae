use aether_mcp::ops_wave145::execute;
use aether_mcp::AetherEngine;
use aether_modifiers::{GpDrawing, GpStroke};
use aether_rigging::{Armature, Bone};
use serde_json::json;

fn main() {
    let mut eng = AetherEngine::new(".");
    eng.call_tool("mesh.create", &json!({ "name": "Cube", "primitive": "cube", "size": 2.0 })).unwrap();
    eng.scene.find_by_name_mut("Cube").unwrap().transform.location = [1.3, -2.7, 0.6];
    execute(&mut eng, "view3d.snap_selected_to_grid", &json!({ "object": "Cube" })).unwrap();
    let snapped_loc = eng.scene.find_by_name("Cube").unwrap().transform.location;
    execute(&mut eng, "view3d.snap_cursor_to_selected", &json!({ "object": "Cube" })).unwrap();
    let cur = eng.w145.cursor_location;

    // GP linear interpolation frame 1 -> frame 5 at frame 3
    eng.w143.gp.layers[0].frames.insert(1, GpDrawing { strokes: vec![GpStroke::line(vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0]])], frame: 1 });
    eng.w143.gp.layers[0].frames.insert(5, GpDrawing { strokes: vec![GpStroke::line(vec![[0.0, 4.0, 0.0], [2.0, 4.0, 0.0]])], frame: 5 });
    execute(&mut eng, "grease_pencil.interpolate", &json!({ "frame": 3 })).unwrap();
    let gp_mid = eng.w143.gp.layers[0].frames[&3].strokes[0].points[0];

    // Weight from bones + hook + data_transfer + surface deform bind
    let mut arm = Armature::new("Rig");
    arm.add_bone(Bone::new("Root", None, [0.0, 0.0, -1.0], [0.0, 0.0, 1.0]));
    eng.armatures.insert("Rig".into(), arm);
    let wb = execute(&mut eng, "paint.weight_from_bones", &json!({ "object": "Cube", "armature": "Rig" })).unwrap();
    eng.call_tool("mesh.create", &json!({ "name": "Proxy", "primitive": "cube", "size": 2.0 })).unwrap();
    let dt = execute(&mut eng, "object.data_transfer", &json!({ "object": "Proxy", "source": "Cube" })).unwrap();
    let sb = execute(&mut eng, "object.surfacedeform_bind", &json!({ "object": "Proxy", "target": "Cube" })).unwrap();
    println!("{}", json!({
        "snapped_loc": snapped_loc,
        "cursor": cur,
        "gp_mid": gp_mid,
        "bone_groups": wb["groups"],
        "dt_verts": dt["vertices"],
        "sd_bound": sb["bound_vertices"],
    }));
}

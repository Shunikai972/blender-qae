use aether_mcp::ops_wave136::execute;
use aether_mcp::AetherEngine;
use serde_json::json;

fn main() {
    let mut eng = AetherEngine::new(".");
    eng.call_tool("mesh.create", &json!({ "name": "Cube", "primitive": "cube", "size": 2.0 })).unwrap();
    eng.call_tool("mesh.transform", &json!({ "name": "Cube", "location": [0.0, 0.0, 5.0] })).unwrap();

    // 1. BVH export -> import roundtrip (stdout JSON includes BVH for Blender 5.2.2 LTS import_anim.bvh)
    let bvh_in = std::fs::read_to_string(std::env::args().nth(1).expect("bvh path")).unwrap();
    let imp = execute(&mut eng, "import_anim.bvh", &json!({ "name": "Rig", "bvh": bvh_in })).unwrap();
    let exp = execute(&mut eng, "export_anim.bvh", &json!({
        "armature": "Rig", "action": "Rig_Action", "frame_start": 1, "frame_end": 5
    })).unwrap();

    // 2. SVG import
    let svg_in = std::fs::read_to_string(std::env::args().nth(2).expect("svg path")).unwrap();
    let svg_r = execute(&mut eng, "import_curve.svg", &json!({ "name": "SvgObj", "svg": svg_in })).unwrap();

    // 3. UV pack_islands with seams
    execute(&mut eng, "uv.project_from_view", &json!({ "object": "Cube" })).unwrap();
    execute(&mut eng, "uv.mark_seam", &json!({ "object": "Cube", "edges": [0, 1, 2, 3] })).unwrap();
    let uv_pk = execute(&mut eng, "uv.pack_islands", &json!({ "object": "Cube", "margin": 0.02 })).unwrap();

    // 4. Rigid body ballistic bake z(f) = 5.0 - 0.5*9.81*t^2
    execute(&mut eng, "rigidbody.bake_to_keyframes", &json!({
        "object": "Cube", "frame_start": 1, "frame_end": 25
    })).unwrap();
    let z_f13 = eng.actions["Cube_RigidBake"].evaluate_vec3("location", 13.0, [0.0; 3])[2];
    let z_f25 = eng.actions["Cube_RigidBake"].evaluate_vec3("location", 25.0, [0.0; 3])[2];

    println!("{}", json!({
        "bvh_bones": imp["bones"],
        "bvh_frames": imp["frames"],
        "bvh_exported": exp["bvh"],
        "svg_verts": svg_r["vertices"],
        "svg_edges": svg_r["edges"],
        "uv_islands": uv_pk["islands"],
        "rb_z_f13": z_f13,
        "rb_z_f25": z_f25,
    }));
}

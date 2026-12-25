use aether_geometry::VertexGroup;
use aether_mcp::ops_wave142::execute;
use aether_mcp::AetherEngine;
use serde_json::json;

fn main() {
    let mut eng = AetherEngine::new(".");
    eng.call_tool("mesh.create", &json!({ "name": "Cube", "primitive": "cube", "size": 2.0 })).unwrap();
    {
        let o = eng.scene.find_by_name_mut("Cube").unwrap();
        o.transform.location = [1.5, -2.0, 3.25];
        o.source_mesh.vertex_groups.push(VertexGroup {
            name: "G0".into(),
            weights: vec![(0, 0.1), (1, 0.3), (2, 0.6), (3, 0.9)],
        });
        o.source_mesh.vertex_groups.push(VertexGroup { name: "G1".into(), weights: vec![(0, 0.9)] });
        o.source_mesh.vertex_groups.push(VertexGroup { name: "G2".into(), weights: vec![(0, 0.5)] });
    }
    execute(&mut eng, "object.transforms_to_deltas", &json!({ "object": "Cube" })).unwrap();
    let loc = eng.scene.find_by_name("Cube").unwrap().transform.location;
    let delta_loc = eng.w142.delta_transforms["Cube"];

    execute(&mut eng, "object.vertex_group_limit_total", &json!({ "object": "Cube", "limit": 2 })).unwrap();
    let vg_after_limit: Vec<(String, Vec<(u32, f32)>)> = eng.scene.find_by_name("Cube").unwrap()
        .source_mesh.vertex_groups.iter()
        .map(|g| (g.name.clone(), g.weights.clone())).collect();

    execute(&mut eng, "object.vertex_group_levels", &json!({ "object": "Cube", "offset": 0.1, "gain": 1.2 })).unwrap();
    let vg_after_levels: Vec<(String, Vec<(u32, f32)>)> = eng.scene.find_by_name("Cube").unwrap()
        .source_mesh.vertex_groups.iter()
        .map(|g| (g.name.clone(), g.weights.clone())).collect();

    // Image invert + flip
    execute(&mut eng, "image.new", &json!({ "name": "Img", "width": 2, "height": 2, "color": [0.2, 0.3, 0.4, 1.0] })).unwrap();
    execute(&mut eng, "image.invert", &json!({ "name": "Img" })).unwrap();
    let inv_px = execute(&mut eng, "image.sample", &json!({ "name": "Img", "x": 0, "y": 0 })).unwrap()["color"].clone();

    // Voxel remesh bounds on unit 2m cube
    eng.call_tool("mesh.create", &json!({ "name": "RemCube", "primitive": "cube", "size": 2.0 })).unwrap();
    let vr = execute(&mut eng, "object.voxel_remesh", &json!({ "object": "RemCube", "voxel_size": 0.5 })).unwrap();
    let b = eng.scene.find_by_name("RemCube").unwrap().source_mesh.bounds();
    let rem_size = b.size().to_array();

    println!("{}", json!({
        "location": loc,
        "delta_location": delta_loc,
        "vg_after_limit": vg_after_limit,
        "vg_after_levels": vg_after_levels,
        "inv_px": inv_px,
        "remesh_verts": vr["vertices"],
        "remesh_size": rem_size,
    }));
}

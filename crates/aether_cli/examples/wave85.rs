#![forbid(unsafe_code)]
use aether_geometry::{Mesh, TopologyGraph};
use aether_math::Transform;
use aether_mcp::AetherEngine;
use serde_json::{json, Value};

fn fresh_cube() -> AetherEngine {
    let mut e = AetherEngine::new(".");
    e.scene.add_object("Cube", Mesh::create_box("Cube", [2.0, 2.0, 2.0]), Transform::default());
    e
}

fn stats(m: &Mesh) -> Value {
    let topo = TopologyGraph::from_mesh(m);
    let b = m.bounds();
    json!({
        "verts": m.vertices.len(),
        "edges": m.edges.len(),
        "faces": m.faces.len(),
        "area": m.polygon_area_sum(),
        "volume": m.signed_volume(),
        "boundary_edges": topo.boundary_edges.len(),
        "components": topo.connected_components,
        "watertight": topo.is_watertight_manifold(),
        "bounds_min": b.min.to_array(),
        "bounds_max": b.max.to_array(),
    })
}

fn main() {
    let mut out = serde_json::Map::new();

    // 1. delete FACE (+Z face = index 1)
    {
        let mut e = fresh_cube();
        e.call_tool("mesh.select", &json!({"object":"Cube","action":"NORMAL","normal":[0,0,1],"angle_rad":0.1})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.delete","params":{"object":"Cube","type":"FACE"}})).unwrap();
        out.insert("delete_face".into(), stats(&e.scene.find_by_name("Cube").unwrap().source_mesh));
    }
    // 2. delete ONLY_FACE (+Z face)
    {
        let mut e = fresh_cube();
        e.call_tool("mesh.select", &json!({"object":"Cube","action":"NORMAL","normal":[0,0,1],"angle_rad":0.1})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.delete","params":{"object":"Cube","type":"ONLY_FACE"}})).unwrap();
        out.insert("delete_only_face".into(), stats(&e.scene.find_by_name("Cube").unwrap().source_mesh));
    }
    // 3. delete VERT (vertex 0)
    {
        let mut e = fresh_cube();
        e.call_tool("mesh.select", &json!({"object":"Cube","action":"INDICES","verts":[0]})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.delete","params":{"object":"Cube","type":"VERT"}})).unwrap();
        out.insert("delete_vert".into(), stats(&e.scene.find_by_name("Cube").unwrap().source_mesh));
    }
    // 4. duplicate_move (+Z face shifted [0,0,2])
    {
        let mut e = fresh_cube();
        e.call_tool("mesh.select", &json!({"object":"Cube","action":"NORMAL","normal":[0,0,1],"angle_rad":0.1})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.duplicate_move","params":{"object":"Cube","offset":[0,0,2]}})).unwrap();
        out.insert("duplicate_move".into(), stats(&e.scene.find_by_name("Cube").unwrap().source_mesh));
    }
    // 5. separate SELECTED (+Z face)
    {
        let mut e = fresh_cube();
        e.call_tool("mesh.select", &json!({"object":"Cube","action":"NORMAL","normal":[0,0,1],"angle_rad":0.1})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.separate","params":{"object":"Cube","type":"SELECTED"}})).unwrap();
        out.insert("separate_selected".into(), json!({
            "remaining": stats(&e.scene.find_by_name("Cube").unwrap().source_mesh),
            "separated": stats(&e.scene.find_by_name("Cube_Separated").unwrap().source_mesh),
        }));
    }
    // 6. split (+Z face)
    {
        let mut e = fresh_cube();
        e.call_tool("mesh.select", &json!({"object":"Cube","action":"NORMAL","normal":[0,0,1],"angle_rad":0.1})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.split","params":{"object":"Cube"}})).unwrap();
        out.insert("split_face".into(), stats(&e.scene.find_by_name("Cube").unwrap().source_mesh));
    }
    // 7. extrude_repeat (2 steps of [0,0,1] on +Z face)
    {
        let mut e = fresh_cube();
        e.call_tool("mesh.select", &json!({"object":"Cube","action":"NORMAL","normal":[0,0,1],"angle_rad":0.1})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.extrude_repeat","params":{"object":"Cube","steps":2,"offset":[0,0,1]}})).unwrap();
        out.insert("extrude_repeat".into(), stats(&e.scene.find_by_name("Cube").unwrap().source_mesh));
    }
    // 8. extrude_faces_indiv (+Z and +X faces)
    {
        let mut e = fresh_cube();
        e.call_tool("mesh.select", &json!({"object":"Cube","action":"INDICES","faces":[1,4]})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.extrude_faces_indiv","params":{"object":"Cube","distance":0.5}})).unwrap();
        out.insert("extrude_faces_indiv".into(), stats(&e.scene.find_by_name("Cube").unwrap().source_mesh));
    }
    // 9. fill_holes (delete +Z face, fill hole)
    {
        let mut e = fresh_cube();
        e.call_tool("mesh.select", &json!({"object":"Cube","action":"NORMAL","normal":[0,0,1],"angle_rad":0.1})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.delete","params":{"object":"Cube","type":"FACE"}})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.fill_holes","params":{"object":"Cube","sides":4}})).unwrap();
        out.insert("fill_holes".into(), stats(&e.scene.find_by_name("Cube").unwrap().source_mesh));
    }
    // 10. convex_hull (on extruded box)
    {
        let mut e = fresh_cube();
        e.call_tool("mesh.select", &json!({"object":"Cube","action":"NORMAL","normal":[0,0,1],"angle_rad":0.1})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.extrude_repeat","params":{"object":"Cube","steps":2,"offset":[0,0,1]}})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.select_all","params":{"object":"Cube","action":"SELECT"}})).unwrap();
        let r = e.call_tool("operator.execute", &json!({"idname":"mesh.convex_hull","params":{"object":"Cube"}})).unwrap();
        out.insert("convex_hull".into(), json!({
            "hull_verts": r["hull_vertices"],
            "area": r["surface_area"],
            "volume": r["signed_volume"],
        }));
    }
    // 11. selection queries: sharp edges, linked flat, edge ring
    {
        let mut e = fresh_cube();
        let sh = e.call_tool("operator.execute", &json!({"idname":"mesh.edges_select_sharp","params":{"object":"Cube","sharpness":0.523599}})).unwrap();
        let lf = e.call_tool("operator.execute", &json!({"idname":"mesh.faces_select_linked_flat","params":{"object":"Cube","faces":[0],"sharpness":0.174533}})).unwrap();
        let er = e.call_tool("operator.execute", &json!({"idname":"mesh.edgering_select","params":{"object":"Cube","edge":0}})).unwrap();
        out.insert("selections".into(), json!({
            "sharp_edges": sh["selection"]["edges"],
            "linked_flat": lf["selection"]["faces"],
            "edge_ring": er["selection"]["edges"],
        }));
    }
    // 12. fill_grid (8-vertex square loop span=2)
    {
        let mut e = AetherEngine::new(".");
        let vs = vec![
            [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0], [2.0, 2.0, 0.0], [1.0, 2.0, 0.0],
            [0.0, 2.0, 0.0], [0.0, 1.0, 0.0],
        ];
        let mut m = Mesh::new("Loop", vs, vec![]);
        m.edges = (0..8u32).map(|i| aether_geometry::canon_edge(i, (i + 1) % 8)).collect();
        e.scene.add_object("Loop", m, Transform::default());
        e.call_tool("operator.execute", &json!({"idname":"mesh.select_all","params":{"object":"Loop","action":"SELECT"}})).unwrap();
        e.call_tool("operator.execute", &json!({"idname":"mesh.fill_grid","params":{"object":"Loop","span":2}})).unwrap();
        out.insert("fill_grid".into(), stats(&e.scene.find_by_name("Loop").unwrap().source_mesh));
    }

    println!("{}", serde_json::to_string(&Value::Object(out)).unwrap());
}

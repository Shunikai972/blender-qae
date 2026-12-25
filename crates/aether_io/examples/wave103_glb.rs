//! Wave 103 full glTF 2.0 (`.glb`) importer probe driver against Blender 5.2.2 LTS exports.
use aether_io::import_glb_scene;
use serde_json::json;
use std::fs;

fn main() {
    let path = std::env::args().nth(1).expect("glb path");
    let bytes = fs::read(&path).unwrap();
    let sc = import_glb_scene(&bytes).unwrap();
    let objs: Vec<_> = sc
        .objects
        .iter()
        .map(|o| {
            let uv_corners: usize = o.mesh.uv_layers.first().map(|l| l.face_corner_uvs.iter().map(|f| f.len()).sum()).unwrap_or(0);
            json!({
                "name": o.name,
                "vertices": o.mesh.vertices.len(),
                "faces": o.mesh.faces.len(),
                "uv_corners": uv_corners,
                "material_slots": o.mesh.material_slots,
                "tx": [o.world_matrix.m[0][3], o.world_matrix.m[1][3], o.world_matrix.m[2][3]],
            })
        })
        .collect();
    let mats: Vec<_> = sc
        .materials
        .iter()
        .map(|m| json!({ "name": m.name, "base_color": m.base_color, "metallic": m.metallic, "roughness": m.roughness }))
        .collect();
    println!("{}", serde_json::to_string(&json!({ "objects": objs, "materials": mats })).unwrap());
}

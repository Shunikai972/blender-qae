//! Wave 114 example: verify FBX binary `Material` import (`DiffuseColor`, `Shininess`)
//! and OpenVDB `Tree_vec3s_5_4_3` vector velocity grid decoding (`read_dense_vec3_grid`).
use aether_io::{import_fbx_scene, vdb_dense::read_dense_vec3_grid};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("dir"));
    let fbx_bytes = fs::read(dir.join("mat.fbx")).expect("read mat.fbx");
    let fbx = import_fbx_scene(&fbx_bytes).expect("import_fbx_scene");
    let vdb_path = dir.join("vel.vdb");
    let vdb_info = if vdb_path.exists() {
        let vb = fs::read(&vdb_path).expect("read vel.vdb");
        match read_dense_vec3_grid(&vb, None) {
            Some(g) => json!({ "ok": true, "dims": g.dims, "voxel_size": g.voxel_size, "nonzero": g.values.iter().filter(|v| v[0]!=0.0||v[1]!=0.0||v[2]!=0.0).count() }),
            None => json!({ "ok": false }),
        }
    } else {
        json!({ "ok": false, "skipped": true })
    };
    println!(
        "{}",
        serde_json::to_string(&json!({
            "materials": fbx.materials.iter().map(|m| json!({ "name": m.name, "diffuse": m.diffuse_color, "shininess": m.shininess })).collect::<Vec<_>>(),
            "meshes": fbx.meshes.len(),
            "vdb_vec3": vdb_info,
        }))
        .unwrap()
    );
}

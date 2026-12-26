#![forbid(unsafe_code)]
//! Wave 264 differential OBJ + MTL + vertex color roundtrip runner against Blender 5.2.2 LTS.
use aether_io::obj_mtl::{export_obj_mtl, import_obj_mtl};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let obj_in = Path::new(&args[1]);
    let mtl_in = Path::new(&args[2]);
    let obj_out = Path::new(&args[3]);
    let mtl_out = Path::new(&args[4]);

    let obj_txt = fs::read_to_string(obj_in).unwrap();
    let mtl_txt = fs::read_to_string(mtl_in).unwrap();
    let scene = import_obj_mtl(&obj_txt, Some(&mtl_txt), "Imported").unwrap();

    // Roundtrip re-export through AETHER's writer so Blender re-imports our output too.
    let mtl_name = mtl_out.file_name().unwrap().to_str().unwrap();
    let (re_obj, re_mtl) = export_obj_mtl(&scene.mesh, &scene.materials, Some(mtl_name));
    fs::write(obj_out, re_obj).unwrap();
    fs::write(mtl_out, re_mtl).unwrap();

    let mut verts = scene.mesh.vertices.clone();
    verts.sort_by(|a, b| {
        a[0].total_cmp(&b[0])
            .then_with(|| a[1].total_cmp(&b[1]))
            .then_with(|| a[2].total_cmp(&b[2]))
    });
    let mat_indices: Vec<u32> = scene.mesh.faces.iter().map(|f| f.material_index).collect();
    let smooths: Vec<bool> = scene.mesh.faces.iter().map(|f| f.smooth).collect();
    let mut cols: Vec<[f32; 3]> = scene
        .mesh
        .vertex_colors
        .values()
        .next()
        .map(|cs| cs.iter().map(|c| [c[0], c[1], c[2]]).collect())
        .unwrap_or_default();
    cols.sort_by(|a, b| {
        a[0].total_cmp(&b[0])
            .then_with(|| a[1].total_cmp(&b[1]))
            .then_with(|| a[2].total_cmp(&b[2]))
    });
    let mut mats_json: Vec<Value> = scene
        .materials
        .iter()
        .map(|m| {
            json!({
                "name": m.name,
                "kd": m.kd,
                "d": m.d,
                "ns": m.ns,
            })
        })
        .collect();
    mats_json.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));

    println!(
        "{}",
        json!({
            "vert_count": scene.mesh.vertices.len(),
            "face_count": scene.mesh.faces.len(),
            "sorted_verts": verts,
            "material_slots": scene.mesh.material_slots,
            "face_materials": mat_indices,
            "face_smooth": smooths,
            "has_uv": !scene.mesh.uv_layers.is_empty(),
            "sorted_colors": cols,
            "materials": mats_json,
        })
    );
}

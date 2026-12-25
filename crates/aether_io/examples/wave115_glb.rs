//! Wave 115 example: import glTF 2.0 `.glb` containing embedded PNG texture + morph target ShapeKeys.
use aether_io::import_glb_scene;
use serde_json::json;
use std::fs;
use std::path::PathBuf;

fn main() {
    let p = PathBuf::from(std::env::args().nth(1).expect("glb path"));
    let scene = import_glb_scene(&fs::read(&p).expect("read glb")).expect("import_glb_scene");
    println!(
        "{}",
        serde_json::to_string(&json!({
            "images": scene.images.iter().map(|i| json!({
                "name": i.name, "mime": i.mime_type, "len": i.bytes.len(),
                "is_png": i.bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            })).collect::<Vec<_>>(),
            "materials": scene.materials.iter().map(|m| json!({
                "name": m.name, "base_color_image_index": m.base_color_image_index,
            })).collect::<Vec<_>>(),
            "objects": scene.objects.iter().map(|o| json!({
                "name": o.name,
                "vertices": o.mesh.vertices.len(),
                "shape_keys": o.mesh.shape_keys.iter().map(|k| json!({
                    "name": k.name,
                    "value": k.value,
                    "max_delta": k.offsets.iter().flat_map(|d| d.iter().map(|x| x.abs())).fold(0.0_f64, f64::max),
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        }))
        .unwrap()
    );
}

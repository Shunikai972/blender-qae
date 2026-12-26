#![forbid(unsafe_code)]
//! W273 differential runner for `fbx.multilayer`, `fbx.blends.inbetween`, and `fbx.normals.smooth`.
use aether_geometry::{Face, Mesh};
use aether_io::fbx_import::{clips, models, skin};
use aether_io::usda::advanced::blender_normals;
use serde_json::{json, Value};
use std::fs;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args[0].as_str();
    match mode {
        "multilayer" => {
            let bytes = fs::read(&args[1]).unwrap();
            let tr = models::read(&bytes).unwrap();
            let stack_map = clips::read(&bytes).unwrap();
            let (_, clip) = stack_map.into_iter().next().unwrap();
            let node_id: i64 = args[2].parse().unwrap();
            let ticks: Vec<i64> = args[3].split(',').map(|s| s.parse().unwrap()).collect();
            let mut layer_meta = Vec::new();
            for &lid in &clip.layer_order {
                let l = &clip.layers[&lid];
                layer_meta.push(json!({
                    "id": lid,
                    "name": l.name,
                    "weight": l.meta.weight,
                    "mute": l.meta.mute,
                    "solo": l.meta.solo,
                    "blend_mode": l.meta.blend_mode,
                    "rotation_accumulation": l.meta.rotation_accumulation,
                    "scale_accumulation": l.meta.scale_accumulation,
                }));
            }
            let samples: Vec<Value> = ticks
                .iter()
                .map(|&t| json!(tr.world_stack(node_id, false, &clip, t).unwrap()))
                .collect();
            println!("{}", json!({ "layers": layer_meta, "matrices": samples }));
        }
        "inbetween" => {
            let bytes = fs::read(&args[1]).unwrap();
            let tr = models::read(&bytes).unwrap();
            let stack_map = clips::read(&bytes).unwrap();
            let (_, clip) = stack_map.into_iter().next().unwrap();
            let base_layer = &clip.layers[&clip.layer_order[0]];
            let meshes = skin::read(&bytes).unwrap();
            let m = &meshes[0];
            let ticks: Vec<i64> = args[2].split(',').map(|s| s.parse().unwrap()).collect();
            let target_info: Vec<Value> = m.morphs.iter().map(|mo| json!({
                "channel_id": mo.channel_id,
                "full_weights": mo.targets.iter().map(|t| t.full_weight).collect::<Vec<_>>(),
            })).collect();
            let verts: Vec<Value> = ticks
                .iter()
                .map(|&t| json!(m.evaluate(&tr, base_layer, t).unwrap()))
                .collect();
            println!("{}", json!({ "morphs": target_info, "verts": verts }));
        }
        "normals" => {
            let spec: Value = serde_json::from_str(&fs::read_to_string(&args[1]).unwrap()).unwrap();
            let vertices: Vec<[f64; 3]> = serde_json::from_value(spec["vertices"].clone()).unwrap();
            let faces_raw: Vec<Value> = spec["faces"].as_array().unwrap().clone();
            let faces: Vec<Face> = faces_raw.iter().map(|f| Face {
                vertices: serde_json::from_value(f["verts"].clone()).unwrap(),
                material_index: 0,
                smooth: f["smooth"].as_bool().unwrap(),
            }).collect();
            let sharp: Vec<[u32; 2]> = serde_json::from_value(spec["sharp_edges"].clone()).unwrap();
            let authored: Vec<[f32; 3]> = serde_json::from_value(spec["authored_corner_normals"].clone()).unwrap();
            let mut mesh = Mesh::new("NormTest", vertices, faces);
            mesh.recompute_normals();
            let decoded = blender_normals::smooth_corner_normals(&mesh, &authored, &sharp).unwrap();
            println!("{}", json!({ "corner_normals": decoded }));
        }
        _ => panic!("unknown mode {mode}"),
    }
}

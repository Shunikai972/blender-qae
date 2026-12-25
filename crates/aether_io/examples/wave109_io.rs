//! Wave 109 example: import rigged & animated `.glb` and binary `.fbx` exported by Blender 5.2.2 LTS.
use aether_io::{import_fbx_scene, import_glb_scene};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("dir"));
    let glb_bytes = fs::read(dir.join("rig.glb")).expect("read rig.glb");
    let fbx_bytes = fs::read(dir.join("rig.fbx")).expect("read rig.fbx");

    let glb = import_glb_scene(&glb_bytes).expect("import_glb_scene");
    let fbx = import_fbx_scene(&fbx_bytes).expect("import_fbx_scene");

    let glb_out = json!({
        "objects": glb.objects.iter().map(|o| json!({
            "name": o.name,
            "vertices": o.mesh.vertices.len(),
            "faces": o.mesh.faces.len(),
            "skin_index": o.skin_index,
            "joints_len": o.joint_indices.len(),
            "weights_len": o.joint_weights.len(),
            "weight_sums_min": o.joint_weights.iter().map(|w| w[0]+w[1]+w[2]+w[3]).fold(f32::INFINITY, f32::min),
            "weight_sums_max": o.joint_weights.iter().map(|w| w[0]+w[1]+w[2]+w[3]).fold(f32::NEG_INFINITY, f32::max),
        })).collect::<Vec<_>>(),
        "skins": glb.skins.iter().map(|s| json!({
            "name": s.name,
            "joint_names": s.joint_names,
            "joint_parents": s.joint_parents,
            "ibm_count": s.inverse_bind_matrices.len(),
            "ibm_m": s.inverse_bind_matrices.iter().map(|m| m.m).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "animations": glb.animations.iter().map(|a| json!({
            "name": a.name,
            "channels": a.channels.iter().map(|c| json!({
                "node_name": c.node_name,
                "path": c.path,
                "interpolation": c.interpolation,
                "keys": c.times.len(),
                "t_first": c.times.first().copied(),
                "t_last": c.times.last().copied(),
                "v_first": c.values.iter().take(4).copied().collect::<Vec<_>>(),
                "v_last": c.values.iter().rev().take(if c.path=="rotation" {4} else {3}).rev().copied().collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    });

    let fbx_out = json!({
        "meshes": fbx.meshes.iter().map(|m| json!({
            "name": m.name,
            "vertices": m.vertices.len(),
            "faces": m.faces.len(),
        })).collect::<Vec<_>>(),
        "bones": fbx.bones.iter().map(|b| json!({
            "name": b.name,
            "parent": b.parent,
            "t": b.local_translation,
        })).collect::<Vec<_>>(),
        "clusters": fbx.clusters.iter().map(|c| json!({
            "bone_name": c.bone_name,
            "indexes": c.indexes.len(),
            "weights_sum": c.weights.iter().sum::<f64>(),
            "tl_diag": [c.transform_link[0], c.transform_link[5], c.transform_link[10], c.transform_link[15]],
        })).collect::<Vec<_>>(),
        "anim_curves": fbx.anim_curves.iter().map(|a| json!({
            "bone": a.target_bone,
            "property": a.property,
            "axis": a.axis,
            "keys": a.times_sec.len(),
            "t_first": a.times_sec.first().copied(),
            "t_last": a.times_sec.last().copied(),
            "v_first": a.values.first().copied(),
            "v_last": a.values.last().copied(),
        })).collect::<Vec<_>>(),
    });

    println!("{}", serde_json::to_string(&json!({"glb": glb_out, "fbx": fbx_out})).unwrap());
}

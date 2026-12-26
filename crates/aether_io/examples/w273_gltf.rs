#![forbid(unsafe_code)]
//! W273 differential runner for `gltf.extensions` (materials, texture transform, punctual lights, required guard).
use aether_geometry::Mesh;
use aether_io::gltf_import::import_glb_scene;
use aether_io::gltf_pbr::{export_scene_glb_extensions, GlbExtLight, GlbExtMaterial};
use serde_json::{json, Value};
use std::fs;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bl_glb = fs::read(&args[0]).unwrap();
    let scene = import_glb_scene(&bl_glb).unwrap();

    // Also export an AETHER GLB exercising all 6 KHR extensions for Blender re-import.
    let cube = Mesh::create_box("ExtCube", [1.0, 1.0, 1.0]);
    let rgba = [255u8, 64, 32, 255, 32, 220, 64, 255, 32, 64, 255, 255, 255, 255, 0, 255];
    let ae_glb = export_scene_glb_extensions(
        &[GlbExtMaterial {
            name: "ExtMat",
            mesh: &cube,
            base_color: [0.8, 0.2, 0.1, 1.0],
            metallic: 0.25,
            roughness: 0.35,
            emissive_factor: [1.0, 0.5, 0.25],
            emissive_strength: 4.5,
            clearcoat_factor: 0.75,
            clearcoat_roughness_factor: 0.15,
            transmission_factor: 0.6,
            ior: 1.65,
            tex_rgba: Some((2, 2, &rgba)),
            tex_offset: [0.25, 0.5],
            tex_rotation: 0.5,
            tex_scale: [2.0, 3.0],
        }],
        &[
            GlbExtLight {
                name: "KeyPoint",
                kind: "point",
                color: [1.0, 0.9, 0.8],
                intensity: 120.0,
                translation: [2.0, 3.0, 4.0],
                inner_cone_angle: 0.0,
                outer_cone_angle: 0.0,
            },
            GlbExtLight {
                name: "KeySpot",
                kind: "spot",
                color: [0.5, 0.8, 1.0],
                intensity: 80.0,
                translation: [-2.0, 4.0, 1.0],
                inner_cone_angle: 0.2,
                outer_cone_angle: 0.6,
            },
        ],
    );
    fs::write(&args[1], &ae_glb).unwrap();

    // Verify self-roundtrip and unknown-required rejection guard.
    let ae_back = import_glb_scene(&ae_glb).unwrap();
    let bad_req = json!({
        "asset": { "version": "2.0" },
        "extensionsUsed": ["KHR_totally_fake_ext"],
        "extensionsRequired": ["KHR_totally_fake_ext"],
        "scene": 0, "scenes": [{ "nodes": [] }], "nodes": []
    }).to_string();
    let mut jb = bad_req.into_bytes();
    while jb.len() % 4 != 0 { jb.push(b' '); }
    let tot = 12 + 8 + jb.len();
    let mut bad_glb = Vec::with_capacity(tot);
    bad_glb.extend_from_slice(b"glTF");
    bad_glb.extend_from_slice(&2u32.to_le_bytes());
    bad_glb.extend_from_slice(&(tot as u32).to_le_bytes());
    bad_glb.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    bad_glb.extend_from_slice(b"JSON");
    bad_glb.extend_from_slice(&jb);
    let rejects_unknown_req = import_glb_scene(&bad_glb).is_err();

    let mats_json: Vec<Value> = scene.materials.iter().map(|m| json!({
        "name": m.name,
        "base_color": m.base_color,
        "metallic": m.metallic,
        "roughness": m.roughness,
        "emissive_factor": m.emissive_factor,
        "emissive_strength": m.emissive_strength,
        "clearcoat_factor": m.clearcoat_factor,
        "clearcoat_roughness_factor": m.clearcoat_roughness_factor,
        "transmission_factor": m.transmission_factor,
        "ior": m.ior,
        "tex_transform": m.base_color_tex_transform.as_ref().map(|tt| json!({
            "offset": tt.offset, "rotation": tt.rotation, "scale": tt.scale, "tex_coord": tt.tex_coord
        })),
    })).collect();
    let lights_json: Vec<Value> = scene.lights.iter().map(|l| json!({
        "name": l.name,
        "kind": l.kind,
        "color": l.color,
        "intensity": l.intensity,
        "range": l.range,
        "inner_cone_angle": l.inner_cone_angle,
        "outer_cone_angle": l.outer_cone_angle,
        "translation": [l.world_matrix.m[0][3], l.world_matrix.m[1][3], l.world_matrix.m[2][3]],
    })).collect();
    println!("{}", json!({
        "materials": mats_json,
        "lights": lights_json,
        "extensions_used": scene.extensions_used,
        "ae_back_lights": ae_back.lights.len(),
        "ae_back_has_tt": ae_back.materials[0].base_color_tex_transform.is_some(),
        "rejects_unknown_required": rejects_unknown_req,
    }));
}

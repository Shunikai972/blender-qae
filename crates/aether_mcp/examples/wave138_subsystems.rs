use aether_compositor::shader_fx::{apply_shader_fx, ShaderFxKind};
use aether_compositor::ImageBuffer;
use aether_core::cpu_caps::CpuCaps;
use aether_dna::blend_thumb::{decode_blend_thumb_block, encode_blend_thumb_block};
use aether_geometry::Mesh;
use aether_io::extract_silhouette_and_crease_segments;
use aether_rigging::{Armature, Bone};
use aether_scene::asset_catalog::AssetCatalog;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cats_path = &args[1];
    let thumb_path = &args[2];

    // 1. asset_system: parse real Blender 5.2.2 LTS blender_assets.cats.txt
    let cats_txt = fs::read_to_string(cats_path).unwrap();
    let cat = AssetCatalog::parse(&cats_txt).unwrap();
    let brush_count = cat.find_by_prefix("Brushes").len();

    // 2. blendthumb: real TEST block decode/re-encode roundtrip
    let raw_thumb = fs::read(thumb_path).unwrap();
    let (tw, th, rgba) = decode_blend_thumb_block(&raw_thumb).unwrap();
    let reenc = encode_blend_thumb_block(tw, th, &rgba).unwrap();
    let thumb_exact = reenc == raw_thumb;

    // 3. cpucheck: real SIMD feature detection
    let caps = CpuCaps::detect();

    // 4. freestyle: 3D cube silhouette + crease edges
    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let vis = extract_silhouette_and_crease_segments(
        &cube, [3.2, -3.2, 2.2], [0.0, 0.0, 0.0], 45.0, 640, 480, 60.0_f64.to_radians(), false,
    );
    let all = extract_silhouette_and_crease_segments(
        &cube, [3.2, -3.2, 2.2], [0.0, 0.0, 0.0], 45.0, 640, 480, 60.0_f64.to_radians(), true,
    );

    // 5. ikplugin: 2-bone chain FABRIK reaching (1.0, 0.0, 1.0)
    let b1 = Bone::new("Upper", None, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let b2 = Bone::new("Lower", Some("Upper".into()), [0.0, 0.0, 1.0], [0.0, 0.0, 2.0]);
    let arm = Armature {
        name: "Rig".into(),
        bones: vec![b1, b2],
        pose: BTreeMap::new(),
        collections: BTreeMap::new(),
        selected_bones: BTreeSet::new(),
        hidden_bones: BTreeSet::new(),
        constraints: BTreeMap::new(),
        rotation_modes: BTreeMap::new(),
        motion_paths: BTreeMap::new(),
    };
    let (joints, ik_err) = arm.solve_ik_fabrik(&["Upper", "Lower"], [1.0, 0.0, 1.0], 64, 1e-6).unwrap();

    // 6. shader_fx: deterministic pixel ops on 4x4 RGBA image
    let mut px = vec![[0.0f32, 0.0, 0.0, 1.0]; 16];
    px[5] = [1.0, 0.5, 0.25, 1.0];
    let buf = ImageBuffer { width: 4, height: 4, pixels: px };
    let blur = apply_shader_fx(&buf, &ShaderFxKind::Blur { radius: 1 });
    let pix = apply_shader_fx(&buf, &ShaderFxKind::Pixelate { block_size: 2 });
    let glow = apply_shader_fx(&buf, &ShaderFxKind::Glow { threshold: 0.2, intensity: 1.5 });
    let col = apply_shader_fx(&buf, &ShaderFxKind::Colorize { tint: [0.2, 0.8, 1.0], factor: 1.0 });

    println!("{}", json!({
        "asset_version": cat.version,
        "asset_entries": cat.entries.len(),
        "asset_brushes": brush_count,
        "thumb_w": tw,
        "thumb_h": th,
        "thumb_exact": thumb_exact,
        "cpu_arch": caps.arch,
        "cpu_sse2": caps.sse2,
        "cpu_avx": caps.avx,
        "cpu_avx2": caps.avx2,
        "cpu_cores": caps.logical_cores,
        "cpu_simd_w": caps.recommended_simd_width_f32(),
        "freestyle_visible": vis.len(),
        "freestyle_all": all.len(),
        "freestyle_sample": vis.first(),
        "ik_tip": joints.last(),
        "ik_err": ik_err,
        "fx_blur_5": blur.pixels[5],
        "fx_pix_4": pix.pixels[4],
        "fx_glow_5": glow.pixels[5],
        "fx_col_5": col.pixels[5],
    }));
}

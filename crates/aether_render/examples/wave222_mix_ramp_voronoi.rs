//! Wave 222 differential harness: `MixColor` blend modes, `MapRange` modes,
//! `TexVoronoi` `Randomness`, and `ColorRamp` `HSV`/`HSL` (`NEAR`/`FAR`/`CW`/`CCW`).

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject,
};

fn patch_at_z0() -> Mesh {
    Mesh::new(
        "Patch",
        vec![[-2.0, -2.0, 0.0], [2.0, -2.0, 0.0], [2.0, 2.0, 0.0], [-2.0, 2.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn eval_tree(tree: ShaderNodeTree) -> Result<[f32; 3], String> {
    let mesh = patch_at_z0();
    let objs = [GpuPathTraceObject { mesh: &mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
    let cfg = GpuPathTraceConfig {
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 222,
        cam_pos: [0.27, 0.41, 4.0], cam_target: [0.27, 0.41, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    Ok(render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], &[], Some(&env_b))?.color[8 * 17 + 8])
}

fn emit_mix(bt: f32, fac: f32, a: [f32; 3], b: [f32; 3]) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "bt".into(), kind: K::ValueFloat { value: bt } },
            ShaderNode { id: "m".into(), kind: K::MixColor { a, b, factor: fac } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "bt".into(), to: "m".into(), to_socket: "Blend Type".into() },
            ShaderLink { from: "m".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    }
}

fn emit_map(val: f32, mode: f32, steps: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "v".into(), kind: K::ValueFloat { value: val } },
            ShaderNode { id: "rt".into(), kind: K::ValueFloat { value: mode } },
            ShaderNode { id: "st".into(), kind: K::ValueFloat { value: steps } },
            ShaderNode { id: "mr".into(), kind: K::MapRange { from_min: 0.2, from_max: 0.8, to_min: 0.1, to_max: 0.9 } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "v".into(), to: "mr".into(), to_socket: "Value".into() },
            ShaderLink { from: "rt".into(), to: "mr".into(), to_socket: "Range Type".into() },
            ShaderLink { from: "st".into(), to: "mr".into(), to_socket: "Steps".into() },
            ShaderLink { from: "mr".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    }
}

fn emit_ramp_hsv(fac: f32, cm: f32, hm: f32) -> ShaderNodeTree {
    let stops = vec![(0.0, [0.9, 0.2, 0.15]), (1.0, [0.15, 0.25, 0.9])];
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "f".into(), kind: K::ValueFloat { value: fac } },
            ShaderNode { id: "cm".into(), kind: K::ValueFloat { value: cm } },
            ShaderNode { id: "hm".into(), kind: K::ValueFloat { value: hm } },
            ShaderNode { id: "r".into(), kind: K::ColorRamp { stops } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "f".into(), to: "r".into(), to_socket: "Fac".into() },
            ShaderLink { from: "cm".into(), to: "r".into(), to_socket: "Color Mode".into() },
            ShaderLink { from: "hm".into(), to: "r".into(), to_socket: "Hue Interpolation".into() },
            ShaderLink { from: "r".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave222_mix_ramp_voronoi <out.json>".into());
    }
    let a = [0.72, 0.35, 0.62];
    let b = [0.28, 0.84, 0.41];
    let vor_rnd = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
            ShaderNode { id: "rn".into(), kind: K::ValueFloat { value: 0.35 } },
            ShaderNode { id: "v".into(), kind: K::TexVoronoi { scale: 3.1 } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "tc".into(), to: "v".into(), to_socket: "Vector".into() },
            ShaderLink { from: "rn".into(), to: "v".into(), to_socket: "Randomness".into() },
            ShaderLink { from: "v".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    };
    let cases = [
        ("mix_multiply", eval_tree(emit_mix(2.0, 0.7, a, b))?),
        ("mix_screen", eval_tree(emit_mix(5.0, 0.7, a, b))?),
        ("mix_overlay", eval_tree(emit_mix(8.0, 0.7, a, b))?),
        ("mix_soft_light", eval_tree(emit_mix(9.0, 0.7, a, b))?),
        ("mix_difference", eval_tree(emit_mix(11.0, 0.7, a, b))?),
        ("mix_color_dodge", eval_tree(emit_mix(6.0, 0.6, a, b))?),
        ("mix_hue", eval_tree(emit_mix(15.0, 0.8, a, b))?),
        ("map_stepped", eval_tree(emit_map(0.57, 1.0, 4.0))?),
        ("map_smoothstep", eval_tree(emit_map(0.38, 2.0, 4.0))?),
        ("map_smootherstep", eval_tree(emit_map(0.61, 3.0, 4.0))?),
        ("voronoi_randomness_035", eval_tree(vor_rnd)?),
        ("ramp_hsv_near", eval_tree(emit_ramp_hsv(0.42, 1.0, 0.0))?),
        ("ramp_hsv_far", eval_tree(emit_ramp_hsv(0.42, 1.0, 1.0))?),
        ("ramp_hsl_cw", eval_tree(emit_ramp_hsv(0.42, 2.0, 2.0))?),
        ("ramp_hsl_ccw", eval_tree(emit_ramp_hsv(0.42, 2.0, 3.0))?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

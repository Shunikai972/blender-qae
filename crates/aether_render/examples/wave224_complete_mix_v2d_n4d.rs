//! Wave 224 differential harness: remaining 12 `MixColor` blend modes (completing 19/19),
//! `TexVoronoi` 2D `DTE`/`SMOOTH_F1`/`N_SPHERE_RADIUS`, `TexNoise` 4D `RIDGED`/`HYBRID`/`HETERO_TERRAIN`,
//! and `TexBrick` `Fac` output.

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
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 224,
        cam_pos: [0.27, 0.41, 4.0], cam_target: [0.27, 0.41, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    Ok(render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], &[], Some(&env_b))?.color[8 * 17 + 8])
}

fn emit_mix(bt: f32, fac: f32, a: [f32; 3], b: [f32; 3], clamp_r: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "bt".into(), kind: K::ValueFloat { value: bt } },
            ShaderNode { id: "cr".into(), kind: K::ValueFloat { value: clamp_r } },
            ShaderNode { id: "m".into(), kind: K::MixColor { a, b, factor: fac } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "bt".into(), to: "m".into(), to_socket: "Blend Type".into() },
            ShaderLink { from: "cr".into(), to: "m".into(), to_socket: "Clamp Result".into() },
            ShaderLink { from: "m".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    }
}

fn emit_tc_opts(kind: K, opts: &[(&str, f32)]) -> ShaderNodeTree {
    let mut nodes = vec![
        ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
        ShaderNode { id: "n".into(), kind },
        ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
    ];
    let mut links = vec![
        ShaderLink { from: "tc".into(), to: "n".into(), to_socket: "Vector".into() },
        ShaderLink { from: "n".into(), to: "em".into(), to_socket: "Color".into() },
    ];
    for (i, &(sock, val)) in opts.iter().enumerate() {
        let id = format!("p{i}");
        nodes.push(ShaderNode { id: id.clone(), kind: K::ValueFloat { value: val } });
        links.push(ShaderLink { from: id, to: "n".into(), to_socket: sock.into() });
    }
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave224_complete_mix_v2d_n4d <out.json>".into());
    }
    let a = [0.72, 0.35, 0.62];
    let b = [0.28, 0.84, 0.41];
    let cases = [
        ("mix_base", eval_tree(emit_mix(0.0, 0.65, a, b, 0.0))?),
        ("mix_darken", eval_tree(emit_mix(1.0, 0.65, a, b, 0.0))?),
        ("mix_color_burn", eval_tree(emit_mix(3.0, 0.65, a, b, 0.0))?),
        ("mix_lighten", eval_tree(emit_mix(4.0, 0.65, a, b, 0.0))?),
        ("mix_add", eval_tree(emit_mix(7.0, 0.65, a, b, 1.0))?),
        ("mix_linear_light", eval_tree(emit_mix(10.0, 0.65, a, b, 0.0))?),
        ("mix_exclusion", eval_tree(emit_mix(12.0, 0.65, a, b, 0.0))?),
        ("mix_subtract", eval_tree(emit_mix(13.0, 0.65, a, b, 1.0))?),
        ("mix_divide", eval_tree(emit_mix(14.0, 0.65, a, b, 1.0))?),
        ("mix_saturation", eval_tree(emit_mix(16.0, 0.65, a, b, 0.0))?),
        ("mix_color", eval_tree(emit_mix(17.0, 0.65, a, b, 0.0))?),
        ("mix_value", eval_tree(emit_mix(18.0, 0.65, a, b, 0.0))?),
        ("voronoi_2d_dte", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.1 }, &[("Dimension", 2.0), ("Feature", 2.0)]))?),
        ("voronoi_2d_smooth_f1", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.1 }, &[("Dimension", 2.0), ("Feature", 3.0), ("Smoothness", 0.4)]))?),
        ("voronoi_2d_nsphere", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.1 }, &[("Dimension", 2.0), ("Feature", 4.0)]))?),
        ("noise_4d_ridged", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("W", 1.37), ("Noise Type", 2.0), ("Detail", 3.0), ("Roughness", 0.5), ("Lacunarity", 2.0), ("Offset", 1.0), ("Gain", 2.0)]))?),
        ("noise_4d_hybrid", eval_tree({
            let mut t = emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("W", 1.37), ("Noise Type", 3.0), ("Detail", 2.5), ("Roughness", 0.5), ("Lacunarity", 2.0), ("Offset", 0.25), ("Gain", 2.0)]);
            t.nodes.push(ShaderNode { id: "sh".into(), kind: K::MathAdd { constant: 1.0 } });
            t.links[1] = ShaderLink { from: "n".into(), to: "sh".into(), to_socket: "Value".into() };
            t.links.push(ShaderLink { from: "sh".into(), to: "em".into(), to_socket: "Color".into() });
            t
        })?),
        ("noise_4d_hetero", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("W", 1.37), ("Noise Type", 4.0), ("Detail", 2.5), ("Roughness", 0.5), ("Lacunarity", 2.0), ("Offset", 1.0)]))?),
        ("brick_fac_mortar", eval_tree(emit_tc_opts(K::TexBrick { scale: 2.0, mortar_size: 0.03, color1: [0.85, 0.25, 0.15], color2: [0.2, 0.45, 0.75], mortar_color: [0.9, 0.88, 0.8] }, &[("Mortar Smooth", 0.25), ("Brick Width", 0.4), ("Row Height", 0.2), ("Offset", 0.35), ("Offset Freq", 2.0), ("Squash", 1.3), ("Squash Freq", 3.0), ("Output Mode", 1.0)]))?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

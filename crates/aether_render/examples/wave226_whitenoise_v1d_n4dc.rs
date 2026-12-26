//! Wave 226 differential harness: `TexWhiteNoise` `1D`/`2D`/`3D`/`4D` `Color`/`Value`,
//! `TexVoronoi` `1D` (`F1`/`F2`/`DTE`/`SMOOTH_F1`/`N_SPHERE_RADIUS`), and `TexNoise` `4D` `Color` + `Distortion`.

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
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 226,
        cam_pos: [0.27, 0.41, 4.0], cam_target: [0.27, 0.41, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    Ok(render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], &[], Some(&env_b))?.color[8 * 17 + 8])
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
        return Err("Usage: wave226_whitenoise_v1d_n4dc <out.json>".into());
    }
    let emit_wn_const = |dim: f32, w: f32| ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::CombineXyz { x: 0.25, y: 0.5, z: 0.75 } },
            ShaderNode { id: "d".into(), kind: K::ValueFloat { value: dim } },
            ShaderNode { id: "w".into(), kind: K::ValueFloat { value: w } },
            ShaderNode { id: "om".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "n".into(), kind: K::TexWhiteNoise },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Vector".into() },
            ShaderLink { from: "d".into(), to: "n".into(), to_socket: "Dimension".into() },
            ShaderLink { from: "w".into(), to: "n".into(), to_socket: "W".into() },
            ShaderLink { from: "om".into(), to: "n".into(), to_socket: "Output Mode".into() },
            ShaderLink { from: "n".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    };
    let cases = [
        ("wn_1d_color", eval_tree(emit_wn_const(1.0, 1.37))?),
        ("wn_2d_color", eval_tree(emit_wn_const(2.0, 0.0))?),
        ("wn_3d_color", eval_tree(emit_wn_const(3.0, 0.0))?),
        ("wn_4d_color", eval_tree(emit_wn_const(4.0, 1.37))?),
        ("voronoi_1d_f1", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.1 }, &[("W", 1.37), ("Feature", 0.0), ("Randomness", 0.8)]))?),
        ("voronoi_1d_f2", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.1 }, &[("W", 1.37), ("Feature", 1.0), ("Randomness", 1.0)]))?),
        ("voronoi_1d_dte", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.1 }, &[("W", 1.37), ("Feature", 2.0)]))?),
        ("voronoi_1d_smooth", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.1 }, &[("W", 1.37), ("Feature", 3.0), ("Smoothness", 0.4)]))?),
        ("voronoi_1d_nsphere", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.1 }, &[("W", 1.37), ("Feature", 4.0)]))?),
        ("noise_4d_color_dist", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("W", 1.37), ("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Distortion", 0.6), ("Output Mode", 1.0)]))?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

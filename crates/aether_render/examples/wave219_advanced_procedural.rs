//! Wave 219 differential harness: `TexVoronoi` `Position` & `N-Sphere Radius`,
//! `ColorRamp` `B_SPLINE` & `CARDINAL`, and `TexNoise` `4D` / `MULTIFRACTAL` /
//! `RIDGED_MULTIFRACTAL` / `HYBRID_MULTIFRACTAL` / `HETERO_TERRAIN`.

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
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 219,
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

fn emit_ramp(fac: f32, mode: f32) -> ShaderNodeTree {
    let stops = vec![
        (0.0, [0.1, 0.2, 0.8]),
        (0.3, [0.9, 0.2, 0.1]),
        (0.7, [0.2, 0.9, 0.3]),
        (1.0, [0.95, 0.85, 0.15]),
    ];
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "f".into(), kind: K::ValueFloat { value: fac } },
            ShaderNode { id: "m".into(), kind: K::ValueFloat { value: mode } },
            ShaderNode { id: "r".into(), kind: K::ColorRamp { stops } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "f".into(), to: "r".into(), to_socket: "Fac".into() },
            ShaderLink { from: "m".into(), to: "r".into(), to_socket: "Spline Mode".into() },
            ShaderLink { from: "r".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave219_advanced_procedural <out.json>".into());
    }
    let cases = [
        ("voronoi_position_f1", eval_tree({
            let mut t = emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("Voronoi Output", 2.0)]);
            t.nodes.push(ShaderNode { id: "sh".into(), kind: K::Mapping { offset: [0.5, 0.5, 0.5], scale: [1.0, 1.0, 1.0] } });
            t.links[1] = ShaderLink { from: "n".into(), to: "sh".into(), to_socket: "Vector".into() };
            t.links.push(ShaderLink { from: "sh".into(), to: "em".into(), to_socket: "Color".into() });
            t
        })?),
        ("voronoi_n_sphere_radius", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("Voronoi Output", 3.0)]))?),
        ("ramp_bspline_mid", eval_tree(emit_ramp(0.46, 3.0))?),
        ("ramp_cardinal_mid", eval_tree(emit_ramp(0.46, 4.0))?),
        ("ramp_bspline_edge", eval_tree(emit_ramp(0.12, 3.0))?),
        ("noise_4d_fbm", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("W", 1.37), ("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1)]))?),
        ("noise_multifractal", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("Noise Type", 1.0), ("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1)]))?),
        ("noise_ridged_multifractal", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("Noise Type", 2.0), ("Detail", 3.0), ("Roughness", 0.5), ("Lacunarity", 2.0), ("Offset", 1.0), ("Gain", 2.0)]))?),
        ("noise_hybrid_multifractal", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("Noise Type", 3.0), ("Detail", 2.5), ("Roughness", 0.5), ("Lacunarity", 2.0), ("Offset", 0.25), ("Gain", 2.0)]))?),
        ("noise_hetero_terrain", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("Noise Type", 4.0), ("Detail", 2.5), ("Roughness", 0.5), ("Lacunarity", 2.0), ("Offset", 1.0)]))?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

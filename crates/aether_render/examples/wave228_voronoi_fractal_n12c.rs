//! Wave 228 differential harness: fractal `TexVoronoi` 3D (`F1`/`F2`/`DTE`, normalized & unnormalized)
//! and `TexNoise` `1D` & `2D` RGB `Color` + `Distortion`.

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
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 228,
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
        return Err("Usage: wave228_voronoi_fractal_n12c <out.json>".into());
    }
    let cases = [
        ("voronoi_frac_f1_norm", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 0.8), ("Feature", 0.0), ("Normalize", 1.0)]))?),
        ("voronoi_frac_f2_raw", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 1.0), ("Feature", 1.0), ("Normalize", 0.0)]))?),
        ("voronoi_frac_dte_norm", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 1.0), ("Feature", 2.0), ("Normalize", 1.0)]))?),
        ("noise_1d_color_dist", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("Dimension", 1.0), ("W", 1.37), ("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Distortion", 0.6), ("Output Mode", 1.0)]))?),
        ("noise_2d_color_dist", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("Dimension", 2.0), ("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Distortion", 0.6), ("Output Mode", 1.0)]))?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

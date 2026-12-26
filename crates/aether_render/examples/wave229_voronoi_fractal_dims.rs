//! Wave 229 differential harness: fractal `TexVoronoi` `1D`/`2D`/`4D` (`F1`/`F2`/`DTE`)
//! and fractal `TexVoronoi` `3D` `Color` & `Position` outputs.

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

fn eval_tree(tree: ShaderNodeTree, cam_xy: [f32; 2]) -> Result<[f32; 3], String> {
    let mesh = patch_at_z0();
    let objs = [GpuPathTraceObject { mesh: &mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
    let cfg = GpuPathTraceConfig {
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 229,
        cam_pos: [cam_xy[0], cam_xy[1], 4.0], cam_target: [cam_xy[0], cam_xy[1], 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    Ok(render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], &[], Some(&env_b))?.color[8 * 17 + 8])
}

fn emit_tc_opts(kind: K, opts: &[(&str, f32)], offset: Option<[f64; 3]>) -> ShaderNodeTree {
    let mut nodes = vec![
        ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
        ShaderNode { id: "n".into(), kind },
        ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
    ];
    let mut links = vec![ShaderLink { from: "n".into(), to: "em".into(), to_socket: "Color".into() }];
    if let Some(off) = offset {
        nodes.push(ShaderNode { id: "map".into(), kind: K::Mapping { offset: off, scale: [1.0; 3] } });
        links.push(ShaderLink { from: "tc".into(), to: "map".into(), to_socket: "Vector".into() });
        links.push(ShaderLink { from: "map".into(), to: "n".into(), to_socket: "Vector".into() });
    } else {
        links.push(ShaderLink { from: "tc".into(), to: "n".into(), to_socket: "Vector".into() });
    }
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
        return Err("Usage: wave229_voronoi_fractal_dims <out.json>".into());
    }
    let xy = [0.27, 0.41];
    let cases = [
        ("vfrac_1d_f1_norm", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("W", 1.37), ("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 0.8), ("Feature", 0.0), ("Normalize", 1.0)], None), xy)?),
        ("vfrac_1d_dte_norm", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("W", 1.37), ("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 0.85), ("Feature", 2.0), ("Normalize", 1.0)], None), xy)?),
        ("vfrac_2d_f1_norm", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("Dimension", 2.0), ("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 0.75), ("Feature", 0.0), ("Normalize", 1.0)], None), xy)?),
        ("vfrac_2d_f2_raw", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("Dimension", 2.0), ("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 0.9), ("Feature", 1.0), ("Normalize", 0.0)], None), xy)?),
        ("vfrac_2d_dte_norm", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("Dimension", 2.0), ("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 0.8), ("Feature", 2.0), ("Normalize", 1.0)], None), xy)?),
        ("vfrac_4d_f1_norm", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 1.9 }, &[("Dimension", 4.0), ("W", 0.73), ("Detail", 1.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 0.85), ("Feature", 0.0), ("Normalize", 1.0)], None), xy)?),
        ("vfrac_4d_dte_norm", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 1.9 }, &[("Dimension", 4.0), ("W", 0.73), ("Detail", 1.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 0.8), ("Feature", 2.0), ("Normalize", 1.0)], None), xy)?),
        ("vfrac_3d_color_norm", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 0.8), ("Feature", 0.0), ("Normalize", 1.0), ("Output Mode", 1.0)], None), xy)?),
        ("vfrac_3d_pos_f2", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 2.3 }, &[("Detail", 2.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Randomness", 0.8), ("Feature", 1.0), ("Normalize", 0.0), ("Output Mode", 2.0)], Some([1.2, 1.3, 1.4])), xy)?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

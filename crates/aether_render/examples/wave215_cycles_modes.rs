//! Wave 215 differential harness: 8 additional exact Cycles SVM modes vs Blender 5.2.2 LTS:
//! `Mapping` Euler rotation, `TexNoise` custom fBM (`Detail`/`Roughness`/`Lacunarity`),
//! `TexVoronoi` (`MANHATTAN`/`CHEBYCHEV`/`MINKOWSKI` F1/F2), `VectorMath` `Dot`/`Cross` 2-input.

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
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 215,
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

fn emit_mapping_rot() -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
            ShaderNode { id: "rot".into(), kind: K::RgbConstant { rgb: [0.4, -0.3, 0.7] } },
            ShaderNode { id: "m".into(), kind: K::Mapping { offset: [0.3, -0.2, 0.5], scale: [1.2, 0.8, 1.5] } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "tc".into(), to: "m".into(), to_socket: "Vector".into() },
            ShaderLink { from: "rot".into(), to: "m".into(), to_socket: "Rotation".into() },
            ShaderLink { from: "m".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()), ..Default::default()
    }
}

fn emit_vec2(kind: K, va: [f32; 3], vb: [f32; 3]) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "a".into(), kind: K::RgbConstant { rgb: va } },
            ShaderNode { id: "b".into(), kind: K::RgbConstant { rgb: vb } },
            ShaderNode { id: "vm".into(), kind },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "a".into(), to: "vm".into(), to_socket: "Vector".into() },
            ShaderLink { from: "b".into(), to: "vm".into(), to_socket: "Vector2".into() },
            ShaderLink { from: "vm".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()), ..Default::default()
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave215_cycles_modes <out.json>".into());
    }
    let cases = [
        ("mapping_point_rot", eval_tree(emit_mapping_rot())?),
        ("noise_fbm_custom", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.5 }, &[("Detail", 4.5), ("Roughness", 0.65), ("Lacunarity", 2.3)]))?),
        ("voronoi_manhattan_f1", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.5 }, &[("Feature", 0.0), ("Metric", 1.0)]))?),
        ("voronoi_chebychev_f1", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.5 }, &[("Feature", 0.0), ("Metric", 2.0)]))?),
        ("voronoi_minkowski_f2", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.5 }, &[("Feature", 1.0), ("Metric", 3.0), ("Exponent", 1.5)]))?),
        ("voronoi_manhattan_f2", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.5 }, &[("Feature", 1.0), ("Metric", 1.0)]))?),
        ("vector_math_dot", eval_tree(emit_vec2(K::VectorMathDot, [0.4, 0.7, 0.5], [0.2, 0.9, 0.3]))?),
        ("vector_math_cross", eval_tree(emit_vec2(K::VectorMathCross, [0.2, 0.9, 0.3], [0.4, 0.7, 0.5]))?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

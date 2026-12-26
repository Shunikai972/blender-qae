//! Wave 227 differential harness: `TexVoronoi` `4D` ALL features (`F1`/`F2`/`DTE`/`SMOOTH_F1`/`N_SPHERE_RADIUS`),
//! `Color`, and `Position` (shifted `+0.5` to verify negative coordinates).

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
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 227,
        cam_pos: [0.27, 0.41, 4.0], cam_target: [0.27, 0.41, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    Ok(render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], &[], Some(&env_b))?.color[8 * 17 + 8])
}

fn emit_v4d(opts: &[(&str, f32)], shift: bool) -> ShaderNodeTree {
    let mut nodes = vec![
        ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
        ShaderNode { id: "n".into(), kind: K::TexVoronoi { scale: 2.3 } },
        ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
    ];
    let mut links = vec![ShaderLink { from: "tc".into(), to: "n".into(), to_socket: "Vector".into() }];
    if shift {
        nodes.push(ShaderNode { id: "sh".into(), kind: K::Mapping { offset: [0.5, 0.5, 0.5], scale: [1.0, 1.0, 1.0] } });
        links.push(ShaderLink { from: "n".into(), to: "sh".into(), to_socket: "Vector".into() });
        links.push(ShaderLink { from: "sh".into(), to: "em".into(), to_socket: "Color".into() });
    } else {
        links.push(ShaderLink { from: "n".into(), to: "em".into(), to_socket: "Color".into() });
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
        return Err("Usage: wave227_voronoi_4d <out.json>".into());
    }
    let cases = [
        ("voronoi_4d_f1", eval_tree(emit_v4d(&[("Dimension", 4.0), ("W", 1.37), ("Feature", 0.0), ("Randomness", 0.8)], false))?),
        ("voronoi_4d_f2", eval_tree(emit_v4d(&[("Dimension", 4.0), ("W", 1.37), ("Feature", 1.0)], false))?),
        ("voronoi_4d_dte", eval_tree(emit_v4d(&[("Dimension", 4.0), ("W", 1.37), ("Feature", 2.0)], false))?),
        ("voronoi_4d_smooth", eval_tree(emit_v4d(&[("Dimension", 4.0), ("W", 1.37), ("Feature", 3.0), ("Smoothness", 0.4)], false))?),
        ("voronoi_4d_nsphere", eval_tree(emit_v4d(&[("Dimension", 4.0), ("W", 1.37), ("Feature", 4.0)], false))?),
        ("voronoi_4d_color", eval_tree(emit_v4d(&[("Dimension", 4.0), ("W", 1.37), ("Output Mode", 1.0)], false))?),
        ("voronoi_4d_position", eval_tree(emit_v4d(&[("Dimension", 4.0), ("W", 1.37), ("Output Mode", 2.0)], true))?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

//! Wave 225 differential harness: `TexGabor` `3D` + `Phase` + `Intensity`,
//! `TexVoronoi` `2D` `Color`/`Position`, and `TexWave` `BANDS` `Y`/`DIAGONAL` & `RINGS` `Z`/`SPHERICAL`.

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
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 225,
        cam_pos: [0.27, 0.41, 4.0], cam_target: [0.27, 0.41, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    Ok(render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], &[], Some(&env_b))?.color[8 * 17 + 8])
}

fn emit_tc_opts(kind: K, opts: &[(&str, f32)], ori3d: Option<[f32; 3]>) -> ShaderNodeTree {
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
    if let Some(o) = ori3d {
        nodes.push(ShaderNode { id: "o3".into(), kind: K::RgbConstant { rgb: o } });
        links.push(ShaderLink { from: "o3".into(), to: "n".into(), to_socket: "Orientation 3D".into() });
    }
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave225_gabor3d_v2d_wave <out.json>".into());
    }
    let cases = [
        ("gabor_2d_phase", eval_tree(emit_tc_opts(K::TexGabor { scale: 2.5, orientation: 0.78539816 }, &[("Frequency", 2.0), ("Anisotropy", 0.6), ("Dimension", 2.0), ("Output Mode", 1.0)], None))?),
        ("gabor_2d_intensity", eval_tree(emit_tc_opts(K::TexGabor { scale: 2.5, orientation: 0.78539816 }, &[("Frequency", 2.0), ("Anisotropy", 0.6), ("Dimension", 2.0), ("Output Mode", 2.0)], None))?),
        ("gabor_3d_value", eval_tree(emit_tc_opts(K::TexGabor { scale: 2.5, orientation: 0.0 }, &[("Frequency", 2.0), ("Anisotropy", 0.7), ("Dimension", 3.0), ("Output Mode", 0.0)], Some([0.3, 0.7, 0.64807407])))?),
        ("gabor_3d_phase", eval_tree(emit_tc_opts(K::TexGabor { scale: 2.5, orientation: 0.0 }, &[("Frequency", 2.0), ("Anisotropy", 0.7), ("Dimension", 3.0), ("Output Mode", 1.0)], Some([0.3, 0.7, 0.64807407])))?),
        ("gabor_3d_intensity", eval_tree(emit_tc_opts(K::TexGabor { scale: 2.5, orientation: 0.0 }, &[("Frequency", 2.0), ("Anisotropy", 0.7), ("Dimension", 3.0), ("Output Mode", 2.0)], Some([0.3, 0.7, 0.64807407])))?),
        ("voronoi_2d_color", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.1 }, &[("Dimension", 2.0), ("Output Mode", 1.0)], None))?),
        ("voronoi_2d_position", eval_tree(emit_tc_opts(K::TexVoronoi { scale: 3.1 }, &[("Dimension", 2.0), ("Output Mode", 2.0)], None))?),
        ("wave_bands_y", eval_tree(emit_tc_opts(K::TexWave { scale: 1.5, distortion: 0.0 }, &[("Wave Type", 0.0), ("Bands Direction", 1.0), ("Profile", 0.0)], None))?),
        ("wave_bands_diagonal", eval_tree(emit_tc_opts(K::TexWave { scale: 1.5, distortion: 0.0 }, &[("Wave Type", 0.0), ("Bands Direction", 3.0), ("Profile", 1.0)], None))?),
        ("wave_rings_z", eval_tree(emit_tc_opts(K::TexWave { scale: 1.5, distortion: 0.0 }, &[("Wave Type", 1.0), ("Rings Direction", 2.0), ("Profile", 2.0)], None))?),
        ("wave_rings_spherical", eval_tree(emit_tc_opts(K::TexWave { scale: 1.5, distortion: 0.0 }, &[("Wave Type", 1.0), ("Rings Direction", 3.0), ("Profile", 0.0)], None))?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

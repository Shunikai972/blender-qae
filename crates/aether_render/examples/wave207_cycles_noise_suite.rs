//! Wave 207 differential harness verifying 5 exact Cycles procedural generators against Blender 5.2.2 LTS:
//! `TexNoise` (Perlin FBM), `TexWave` (distorted), `TexVoronoi` (F1 3D PCG3D), `TexWhiteNoise` (Jenkins Lookup3), `TexGabor` (2D complex phasor).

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
    let env_black = vec![[0.0f32; 3]; 32];
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &env_black, strength: 0.0 };
    let cfg = GpuPathTraceConfig {
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 207,
        cam_pos: [0.27, 0.41, 4.0], cam_target: [0.27, 0.41, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let out = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], &[], Some(&env_b))?;
    Ok(out.color[8 * 17 + 8])
}

fn emit_from_tc(kind: K) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
            ShaderNode { id: "n".into(), kind },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "tc".into(), to: "n".into(), to_socket: "Vector".into() },
            ShaderLink { from: "n".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave207_cycles_noise_suite <out.json>".into());
    }
    let noise = eval_tree(emit_from_tc(K::TexNoise { scale: 3.0 }))?;
    let wave_dist = eval_tree(emit_from_tc(K::TexWave { scale: 1.5, distortion: 4.0 }))?;
    let voronoi = eval_tree(emit_from_tc(K::TexVoronoi { scale: 4.0 }))?;
    // Exact dyadic Vector avoids ray-intersection ULP avalanche on WhiteNoise hash.
    let white = eval_tree(ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "v".into(), kind: K::CombineXyz { x: 0.25, y: 0.5, z: 0.75 } },
            ShaderNode { id: "n".into(), kind: K::TexWhiteNoise },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "v".into(), to: "n".into(), to_socket: "Vector".into() },
            ShaderLink { from: "n".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    })?;
    let gabor = eval_tree(emit_from_tc(K::TexGabor { scale: 3.0, orientation: 0.4 }))?;

    let f3 = |v: [f32; 3]| format!("[{:.6},{:.6},{:.6}]", v[0], v[1], v[2]);
    let json = format!(
        "{{\"tex_noise\":{},\"tex_wave_distorted\":{},\"tex_voronoi_f1\":{},\"tex_white_noise\":{},\"tex_gabor_2d\":{}}}",
        f3(noise), f3(wave_dist), f3(voronoi), f3(white), f3(gabor)
    );
    std::fs::write(&args[1], json).map_err(|e| e.to_string())?;
    Ok(())
}

//! Wave 216 differential harness: Cycles Preetham physical sky (`sky.h`),
//! `TexNoise` distortion (`noisetex.h`), `TexWave` custom detail (`wave.h`), and
//! `Mapping` `TEXTURE`/`VECTOR`/`NORMAL` modes (`mapping_util.h`).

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
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 216,
        cam_pos: [0.27, 0.41, 4.0], cam_target: [0.27, 0.41, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    Ok(render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], &[], Some(&env_b))?.color[8 * 17 + 8])
}

fn emit_sky(view_dir: [f32; 3], sun_dir: [f32; 3], turbidity: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "vd".into(), kind: K::RgbConstant { rgb: view_dir } },
            ShaderNode { id: "sd".into(), kind: K::RgbConstant { rgb: sun_dir } },
            ShaderNode { id: "tb".into(), kind: K::ValueFloat { value: turbidity } },
            ShaderNode { id: "st".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "sk".into(), kind: K::TexSky { elevation_rad: 0.5 } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "vd".into(), to: "sk".into(), to_socket: "Vector".into() },
            ShaderLink { from: "sd".into(), to: "sk".into(), to_socket: "Sun Direction".into() },
            ShaderLink { from: "tb".into(), to: "sk".into(), to_socket: "Turbidity".into() },
            ShaderLink { from: "st".into(), to: "sk".into(), to_socket: "Sky Type".into() },
            ShaderLink { from: "sk".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()), ..Default::default()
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

fn emit_mapping_mode(mode: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
            ShaderNode { id: "rot".into(), kind: K::RgbConstant { rgb: [0.4, -0.3, 0.7] } },
            ShaderNode { id: "mt".into(), kind: K::ValueFloat { value: mode } },
            ShaderNode { id: "m".into(), kind: K::Mapping { offset: [0.3, -0.2, 0.5], scale: [1.2, 0.8, 1.5] } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "tc".into(), to: "m".into(), to_socket: "Vector".into() },
            ShaderLink { from: "rot".into(), to: "m".into(), to_socket: "Rotation".into() },
            ShaderLink { from: "mt".into(), to: "m".into(), to_socket: "Mapping Type".into() },
            ShaderLink { from: "m".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()), ..Default::default()
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave216_sky_and_modes <out.json>".into());
    }
    let cases = [
        ("sky_preetham_zenith", eval_tree(emit_sky([0.2, 0.3, 0.93], [0.4, 0.2, 0.89], 2.2))?),
        ("sky_preetham_horizon", eval_tree(emit_sky([0.8, 0.5, 0.32], [0.4, 0.2, 0.89], 3.5))?),
        ("noise_distorted_3d", eval_tree(emit_tc_opts(K::TexNoise { scale: 2.0 }, &[("Detail", 3.5), ("Roughness", 0.55), ("Lacunarity", 2.1), ("Distortion", 1.2)]))?),
        ("wave_bands_detail", eval_tree(emit_tc_opts(K::TexWave { scale: 1.5, distortion: 2.2 }, &[("Detail", 3.5), ("Detail Scale", 1.8), ("Detail Roughness", 0.65)]))?),
        ("mapping_texture", eval_tree(emit_mapping_mode(1.0))?),
        ("mapping_vector", eval_tree(emit_mapping_mode(2.0))?),
        ("mapping_normal", eval_tree(emit_mapping_mode(3.0))?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

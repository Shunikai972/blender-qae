//! Wave 206 differential harness verifying 8 secondary Cycles shader nodes against Blender 5.2.2 LTS:
//! `TexMagic`, `TexBrick`, `TexChecker`, `TexWave`, `HueSaturation`, `LayerWeight`, `Fresnel`, `Blackbody`, `Wavelength`.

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

fn eval_tree_at_center(tree: ShaderNodeTree, cam_pos: [f32; 3]) -> Result<[f32; 3], String> {
    let mesh = patch_at_z0();
    let objs = [GpuPathTraceObject { mesh: &mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let env_black = vec![[0.0f32; 3]; 32];
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &env_black, strength: 0.0 };
    let cfg = GpuPathTraceConfig {
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 206,
        cam_pos, cam_target: [0.27, 0.41, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let out = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], &[], Some(&env_b))?;
    // Odd 17x17 center pixel (8, 8) hits exact world (0.27, 0.41, 0.0).
    Ok(out.color[8 * 17 + 8])
}

fn emit_from(node_id: &str, mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    links.push(ShaderLink { from: node_id.into(), to: "em".into(), to_socket: "Color".into() });
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave206_shader_nodes <out.json>".into());
    }
    let top_cam = [0.27, 0.41, 4.0];
    let tilt_cam = [0.27, 0.41 - 3.0, 2.5]; // non-zero facing angle for Fresnel / LayerWeight

    let magic = eval_tree_at_center(
        emit_from(
            "n",
            vec![
                ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
                ShaderNode { id: "n".into(), kind: K::TexMagic { scale: 2.5, depth: 2 } },
            ],
            vec![ShaderLink { from: "tc".into(), to: "n".into(), to_socket: "Vector".into() }],
        ),
        top_cam,
    )?;
    let brick = eval_tree_at_center(
        emit_from(
            "n",
            vec![
                ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
                ShaderNode {
                    id: "n".into(),
                    kind: K::TexBrick {
                        scale: 2.0, mortar_size: 0.02,
                        color1: [0.8, 0.2, 0.15], color2: [0.25, 0.55, 0.85], mortar_color: [0.1, 0.1, 0.1],
                    },
                },
            ],
            vec![ShaderLink { from: "tc".into(), to: "n".into(), to_socket: "Vector".into() }],
        ),
        top_cam,
    )?;
    let checker = eval_tree_at_center(
        emit_from(
            "n",
            vec![
                ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
                ShaderNode { id: "n".into(), kind: K::TexChecker { scale: 3.0 } },
            ],
            vec![ShaderLink { from: "tc".into(), to: "n".into(), to_socket: "Vector".into() }],
        ),
        top_cam,
    )?;
    let wave = eval_tree_at_center(
        emit_from(
            "n",
            vec![
                ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
                ShaderNode { id: "n".into(), kind: K::TexWave { scale: 1.5, distortion: 0.0 } },
            ],
            vec![ShaderLink { from: "tc".into(), to: "n".into(), to_socket: "Vector".into() }],
        ),
        top_cam,
    )?;
    let hsv = eval_tree_at_center(
        emit_from(
            "n",
            vec![
                ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.3, 0.2] } },
                ShaderNode { id: "n".into(), kind: K::HueSaturation { hue_shift: 0.7, sat: 0.8, val: 1.1 } },
            ],
            vec![ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Color".into() }],
        ),
        top_cam,
    )?;
    let lw = eval_tree_at_center(
        emit_from("n", vec![ShaderNode { id: "n".into(), kind: K::LayerWeight { blend: 0.35 } }], vec![]),
        tilt_cam,
    )?;
    let fr = eval_tree_at_center(
        emit_from("n", vec![ShaderNode { id: "n".into(), kind: K::Fresnel { ior: 1.5 } }], vec![]),
        tilt_cam,
    )?;
    let bb = eval_tree_at_center(
        emit_from("n", vec![ShaderNode { id: "n".into(), kind: K::Blackbody { temperature_k: 2800.0 } }], vec![]),
        top_cam,
    )?;
    let wl = eval_tree_at_center(
        emit_from("n", vec![ShaderNode { id: "n".into(), kind: K::Wavelength { nm: 550.0 } }], vec![]),
        top_cam,
    )?;

    let f3 = |v: [f32; 3]| format!("[{:.6},{:.6},{:.6}]", v[0], v[1], v[2]);
    let json = format!(
        "{{\"tex_magic\":{},\"tex_brick\":{},\"tex_checker\":{},\"tex_wave\":{},\"hue_saturation\":{},\"layer_weight_facing\":{},\"fresnel_15\":{},\"blackbody_2800k\":{},\"wavelength_550nm\":{}}}",
        f3(magic), f3(brick), f3(checker), f3(wave), f3(hsv), f3(lw), f3(fr), f3(bb), f3(wl)
    );
    std::fs::write(&args[1], json).map_err(|e| e.to_string())?;
    Ok(())
}

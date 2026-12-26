//! Wave 210 differential harness verifying 10 additional exact Cycles procedural modes vs Blender 5.2.2 LTS:
//! - `TexGradient`: `RADIAL`, `EASING`, `SPHERICAL`
//! - `TexVoronoi`: `F2`, `DISTANCE_TO_EDGE`, `SMOOTH_F1`
//! - `TexWave`: `RINGS` (`SPHERICAL`, `SAW`, phase), `BANDS` (`DIAGONAL`, `TRI`)
//! - `ColorRamp`: `CONSTANT`, `EASE`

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
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 210,
        cam_pos: [0.27, 0.41, 4.0], cam_target: [0.27, 0.41, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let out = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], &[], Some(&env_b))?;
    Ok(out.color[8 * 17 + 8])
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

fn emit_ramp(interp: f32, fac: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "fac".into(), kind: K::ValueFloat { value: fac } },
            ShaderNode { id: "im".into(), kind: K::ValueFloat { value: interp } },
            ShaderNode {
                id: "r".into(),
                kind: K::ColorRamp {
                    stops: vec![(0.0, [0.1, 0.2, 0.8]), (0.5, [0.9, 0.3, 0.1]), (1.0, [0.2, 0.9, 0.4])],
                },
            },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "fac".into(), to: "r".into(), to_socket: "Fac".into() },
            ShaderLink { from: "im".into(), to: "r".into(), to_socket: "Interpolation".into() },
            ShaderLink { from: "r".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave210_procedural_modes <out.json>".into());
    }
    let run = |name: &str, tree: ShaderNodeTree| -> Result<[f32; 3], String> {
        eprintln!("[w210] START {name}");
        let t0 = std::time::Instant::now();
        let v = eval_tree(tree)?;
        eprintln!("[w210] DONE  {name}: {:.2}s", t0.elapsed().as_secs_f32());
        Ok(v)
    };
    let cases = [
        ("ramp_constant", run("ramp_constant", emit_ramp(1.0, 0.35))?),
        ("ramp_ease", run("ramp_ease", emit_ramp(2.0, 0.35))?),
        ("grad_radial", run("grad_radial", emit_tc_opts(K::TexGradient, &[("Gradient Type", 4.0)]))?),
        ("grad_easing", run("grad_easing", emit_tc_opts(K::TexGradient, &[("Gradient Type", 2.0)]))?),
        ("grad_spherical", run("grad_spherical", emit_tc_opts(K::TexGradient, &[("Gradient Type", 6.0)]))?),
        ("voronoi_f2", run("voronoi_f2", emit_tc_opts(K::TexVoronoi { scale: 4.0 }, &[("Feature", 1.0)]))?),
        ("voronoi_dte", run("voronoi_dte", emit_tc_opts(K::TexVoronoi { scale: 4.0 }, &[("Feature", 2.0)]))?),
        ("voronoi_smooth_f1", run("voronoi_smooth_f1", emit_tc_opts(K::TexVoronoi { scale: 4.0 }, &[("Feature", 3.0), ("Smoothness", 0.35)]))?),
        ("wave_rings_saw", run("wave_rings_saw", emit_tc_opts(K::TexWave { scale: 1.5, distortion: 0.0 }, &[("Wave Type", 1.0), ("Rings Direction", 3.0), ("Profile", 1.0), ("Phase", 0.7)]))?),
        ("wave_bands_tri", run("wave_bands_tri", emit_tc_opts(K::TexWave { scale: 1.2, distortion: 2.5 }, &[("Wave Type", 0.0), ("Bands Direction", 3.0), ("Profile", 2.0)]))?),
    ];
    let items: Vec<String> = cases
        .iter()
        .map(|(k, v)| format!("\"{k}\":[{:.6},{:.6},{:.6}]", v[0], v[1], v[2]))
        .collect();
    std::fs::write(&args[1], format!("{{{}}}", items.join(","))).map_err(|e| e.to_string())?;
    Ok(())
}

//! Wave 233 differential harness: `TexNoise` `1D`/`2D` fractal types (`MULTIFRACTAL`, `RIDGED_MULTIFRACTAL`,
//! `HYBRID_MULTIFRACTAL`, `HETERO_TERRAIN`) and `TexImage` projections (`SPHERE`, `TUBE`, `BOX` 1-way/2-way/3-way).
//! All 13 trees render in one single Vulkan dispatch on contiguous quads `[2i-1, 2i+1]`.

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject, GpuTexture,
};

fn emit_shifted(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_node: &str) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "off".into(), kind: K::RgbConstant { rgb: [4.0, 4.0, 4.0] } });
    nodes.push(ShaderNode { id: "bt".into(), kind: K::ValueFloat { value: 7.0 } });
    nodes.push(ShaderNode { id: "clm".into(), kind: K::ValueFloat { value: 0.0 } });
    nodes.push(ShaderNode { id: "sh".into(), kind: K::MixColor { factor: 1.0, a: [0.0; 3], b: [4.0; 3] } });
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    links.push(ShaderLink { from: out_node.into(), to: "sh".into(), to_socket: "A".into() });
    links.push(ShaderLink { from: "off".into(), to: "sh".into(), to_socket: "B".into() });
    links.push(ShaderLink { from: "bt".into(), to: "sh".into(), to_socket: "Blend Type".into() });
    links.push(ShaderLink { from: "clm".into(), to: "sh".into(), to_socket: "Clamp Result".into() });
    links.push(ShaderLink { from: "sh".into(), to: "em".into(), to_socket: "Color".into() });
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn n12(dim: f32, nt: f32, off: f32, gain: f32) -> ShaderNodeTree {
    let nodes = vec![
        ShaderNode { id: "v".into(), kind: K::CombineXyz { x: 0.37, y: 0.61, z: 0.0 } },
        ShaderNode { id: "dm".into(), kind: K::ValueFloat { value: dim } },
        ShaderNode { id: "w".into(), kind: K::ValueFloat { value: 1.43 } },
        ShaderNode { id: "dt".into(), kind: K::ValueFloat { value: 2.5 } },
        ShaderNode { id: "rg".into(), kind: K::ValueFloat { value: 0.55 } },
        ShaderNode { id: "lc".into(), kind: K::ValueFloat { value: 2.1 } },
        ShaderNode { id: "of".into(), kind: K::ValueFloat { value: off } },
        ShaderNode { id: "gn".into(), kind: K::ValueFloat { value: gain } },
        ShaderNode { id: "nt".into(), kind: K::ValueFloat { value: nt } },
        ShaderNode { id: "tn".into(), kind: K::TexNoise { scale: 2.3 } },
    ];
    let links = vec![
        ShaderLink { from: "v".into(), to: "tn".into(), to_socket: "Vector".into() },
        ShaderLink { from: "dm".into(), to: "tn".into(), to_socket: "Dimension".into() },
        ShaderLink { from: "w".into(), to: "tn".into(), to_socket: "W".into() },
        ShaderLink { from: "dt".into(), to: "tn".into(), to_socket: "Detail".into() },
        ShaderLink { from: "rg".into(), to: "tn".into(), to_socket: "Roughness".into() },
        ShaderLink { from: "lc".into(), to: "tn".into(), to_socket: "Lacunarity".into() },
        ShaderLink { from: "of".into(), to: "tn".into(), to_socket: "Offset".into() },
        ShaderLink { from: "gn".into(), to: "tn".into(), to_socket: "Gain".into() },
        ShaderLink { from: "nt".into(), to: "tn".into(), to_socket: "Noise Type".into() },
    ];
    emit_shifted(nodes, links, "tn")
}

fn tip(co: [f32; 3], proj: f32, blend: f32) -> ShaderNodeTree {
    let nodes = vec![
        ShaderNode { id: "co".into(), kind: K::CombineXyz { x: co[0], y: co[1], z: co[2] } },
        ShaderNode { id: "pr".into(), kind: K::ValueFloat { value: proj } },
        ShaderNode { id: "bl".into(), kind: K::ValueFloat { value: blend } },
        ShaderNode { id: "ti".into(), kind: K::TexImage { tint: [1.0; 3] } },
    ];
    let links = vec![
        ShaderLink { from: "co".into(), to: "ti".into(), to_socket: "Vector".into() },
        ShaderLink { from: "pr".into(), to: "ti".into(), to_socket: "Projection".into() },
        ShaderLink { from: "bl".into(), to: "ti".into(), to_socket: "Box Blend".into() },
    ];
    emit_shifted(nodes, links, "ti")
}

/// Build a quad centered at `(cx, 0, 0)` whose plane normal is `nrm` (facing +Z).
fn tilted_quad(name: &str, cx: f64, nrm: [f64; 3]) -> Mesh {
    let nl = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
    let n = [nrm[0] / nl, nrm[1] / nl, nrm[2] / nl];
    let dz = |dx: f64, dy: f64| -> f64 { -(n[0] * dx + n[1] * dy) / n[2] };
    Mesh::new(
        name,
        vec![
            [cx - 1.0, -2.0, dz(-1.0, -2.0)],
            [cx + 1.0, -2.0, dz(1.0, -2.0)],
            [cx + 1.0, 2.0, dz(1.0, 2.0)],
            [cx - 1.0, 2.0, dz(-1.0, 2.0)],
        ],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err("Usage: wave233_noise12t_texproj <rgba_raw> <out.json>".into());
    }
    let rgba = std::fs::read(&args[1]).map_err(|e| e.to_string())?;
    let tex = GpuTexture { width: 4, height: 4, rgba8: &rgba };
    let specs: Vec<(&str, ShaderNodeTree, [f64; 3], bool)> = vec![
        ("n1d_multifractal", n12(1.0, 1.0, 0.0, 1.0), [0.0, 0.0, 1.0], false),
        ("n1d_ridged", n12(1.0, 2.0, 1.0, 2.0), [0.0, 0.0, 1.0], false),
        ("n1d_hybrid", n12(1.0, 3.0, 0.5, 1.8), [0.0, 0.0, 1.0], false),
        ("n1d_hetero", n12(1.0, 4.0, 0.3, 1.0), [0.0, 0.0, 1.0], false),
        ("n2d_multifractal", n12(2.0, 1.0, 0.0, 1.0), [0.0, 0.0, 1.0], false),
        ("n2d_ridged", n12(2.0, 2.0, 1.0, 2.0), [0.0, 0.0, 1.0], false),
        ("n2d_hybrid", n12(2.0, 3.0, 0.5, 1.8), [0.0, 0.0, 1.0], false),
        ("n2d_hetero", n12(2.0, 4.0, 0.3, 1.0), [0.0, 0.0, 1.0], false),
        ("tip_sphere", tip([0.73, 0.28, 0.64], 2.0, 0.0), [0.0, 0.0, 1.0], true),
        ("tip_tube", tip([0.73, 0.28, 0.64], 3.0, 0.0), [0.0, 0.0, 1.0], true),
        ("tip_box_1way_z", tip([0.31, 0.67, 0.22], 1.0, 0.5), [0.0, 0.0, 1.0], true),
        ("tip_box_2way_xz", tip([0.31, 0.67, 0.22], 1.0, 0.5), [0.65, 0.0, 0.76], true),
        ("tip_box_3way_xyz", tip([0.31, 0.67, 0.22], 1.0, 0.8), [0.55, 0.52, 0.65], true),
    ];
    let mut json_parts = Vec::new();
    let run_batch = |batch: &[(&str, ShaderNodeTree, [f64; 3], bool)]| -> Result<Vec<String>, String> {
        let n = batch.len();
        let meshes: Vec<Mesh> = batch.iter().enumerate().map(|(i, (nm, _, nrm, _))| {
            tilted_quad(nm, (i as f64) * 2.0, *nrm)
        }).collect();
        let objs: Vec<GpuPathTraceObject<'_>> = meshes.iter().map(|mesh| GpuPathTraceObject {
            mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0,
        }).collect();
        let trees: Vec<ShaderNodeTree> = batch.iter().map(|(_, t, _, _)| t.clone()).collect();
        let imgs: Vec<Option<GpuTexture<'_>>> = batch.iter().map(|(_, _, _, has_t)| has_t.then_some(tex.clone())).collect();
        let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
        let cx = (n as f32) - 1.0;
        let w = (n * 8) as u32;
        let cfg = GpuPathTraceConfig {
            width: w, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 233,
            cam_pos: [cx, 0.0, 100.0], cam_target: [cx, 0.0, 0.0],
            fov_deg: 2.0 * (0.01f32).atan().to_degrees(),
            aperture: 0.0, focus_dist: 100.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
            cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
        };
        let hdr = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &trees, &imgs, &[], Some(&env_b))?;
        Ok(batch.iter().enumerate().map(|(i, (k, _, _, _))| {
            let v = hdr.color[4 * (w as usize) + i * 8 + 4];
            format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2])
        }).collect())
    };
    json_parts.extend(run_batch(&specs[..8])?);
    json_parts.extend(run_batch(&specs[8..])?);
    std::fs::write(&args[2], format!("{{{}}}", json_parts.join(","))).map_err(|e| e.to_string())
}

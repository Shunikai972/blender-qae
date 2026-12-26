//! Wave 236 differential harness:
//! - `TexEnvironment` `EQUIRECTANGULAR` & `MIRROR_BALL` projections (+ `EXTENSION`/`INTERPOLATION`/`sRGB`)
//! - `TexVoronoi` fractal `SMOOTH_F1` (`1D`, `2D`, `3D` normalized/raw)
//! - `TexNoise` `Color` + `Distortion` across `1D`–`4D` and non-FBM `noise_type`s (`MULTIFRACTAL`/`RIDGED`/`HYBRID`/`HETERO`).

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

fn tex_env(co: [f32; 3], proj: f32, ext: f32, interp: f32, srgb: f32) -> ShaderNodeTree {
    let nodes = vec![
        ShaderNode { id: "co".into(), kind: K::CombineXyz { x: co[0], y: co[1], z: co[2] } },
        ShaderNode { id: "pr".into(), kind: K::ValueFloat { value: proj } },
        ShaderNode { id: "ex".into(), kind: K::ValueFloat { value: ext } },
        ShaderNode { id: "ip".into(), kind: K::ValueFloat { value: interp } },
        ShaderNode { id: "sr".into(), kind: K::ValueFloat { value: srgb } },
        ShaderNode { id: "te".into(), kind: K::TexEnvironment { exposure: 0.0 } },
    ];
    let links = vec![
        ShaderLink { from: "co".into(), to: "te".into(), to_socket: "Vector".into() },
        ShaderLink { from: "pr".into(), to: "te".into(), to_socket: "Projection".into() },
        ShaderLink { from: "ex".into(), to: "te".into(), to_socket: "Extension".into() },
        ShaderLink { from: "ip".into(), to: "te".into(), to_socket: "Interpolation".into() },
        ShaderLink { from: "sr".into(), to: "te".into(), to_socket: "sRGB".into() },
    ];
    emit_shifted(nodes, links, "te")
}

fn vfrac_sm(dim: u32, detail: f32, norm: f32) -> ShaderNodeTree {
    let mut nodes = vec![
        ShaderNode { id: "v".into(), kind: K::CombineXyz { x: 0.37, y: 0.61, z: 0.29 } },
        ShaderNode { id: "dt".into(), kind: K::ValueFloat { value: detail } },
        ShaderNode { id: "rg".into(), kind: K::ValueFloat { value: 0.55 } },
        ShaderNode { id: "lc".into(), kind: K::ValueFloat { value: 2.1 } },
        ShaderNode { id: "rn".into(), kind: K::ValueFloat { value: 0.85 } },
        ShaderNode { id: "ft".into(), kind: K::ValueFloat { value: 3.0 } },
        ShaderNode { id: "sm".into(), kind: K::ValueFloat { value: 0.45 } },
        ShaderNode { id: "nr".into(), kind: K::ValueFloat { value: norm } },
        ShaderNode { id: "tv".into(), kind: K::TexVoronoi { scale: 2.3 } },
    ];
    let mut links = vec![
        ShaderLink { from: "v".into(), to: "tv".into(), to_socket: "Vector".into() },
        ShaderLink { from: "dt".into(), to: "tv".into(), to_socket: "Detail".into() },
        ShaderLink { from: "rg".into(), to: "tv".into(), to_socket: "Roughness".into() },
        ShaderLink { from: "lc".into(), to: "tv".into(), to_socket: "Lacunarity".into() },
        ShaderLink { from: "rn".into(), to: "tv".into(), to_socket: "Randomness".into() },
        ShaderLink { from: "ft".into(), to: "tv".into(), to_socket: "Feature".into() },
        ShaderLink { from: "sm".into(), to: "tv".into(), to_socket: "Smoothness".into() },
        ShaderLink { from: "nr".into(), to: "tv".into(), to_socket: "Normalize".into() },
    ];
    if dim == 1 {
        nodes.push(ShaderNode { id: "w".into(), kind: K::ValueFloat { value: 1.43 } });
        links.push(ShaderLink { from: "w".into(), to: "tv".into(), to_socket: "W".into() });
    } else if dim == 2 {
        nodes.push(ShaderNode { id: "dm".into(), kind: K::ValueFloat { value: 2.0 } });
        links.push(ShaderLink { from: "dm".into(), to: "tv".into(), to_socket: "Dimension".into() });
    }
    emit_shifted(nodes, links, "tv")
}

fn nct(dim: u32, nt: f32, off: f32, gain: f32, dist: f32) -> ShaderNodeTree {
    let mut nodes = vec![
        ShaderNode { id: "v".into(), kind: K::CombineXyz { x: 0.37, y: 0.61, z: 0.29 } },
        ShaderNode { id: "dt".into(), kind: K::ValueFloat { value: 2.5 } },
        ShaderNode { id: "rg".into(), kind: K::ValueFloat { value: 0.55 } },
        ShaderNode { id: "lc".into(), kind: K::ValueFloat { value: 2.1 } },
        ShaderNode { id: "of".into(), kind: K::ValueFloat { value: off } },
        ShaderNode { id: "gn".into(), kind: K::ValueFloat { value: gain } },
        ShaderNode { id: "ds".into(), kind: K::ValueFloat { value: dist } },
        ShaderNode { id: "nt".into(), kind: K::ValueFloat { value: nt } },
        ShaderNode { id: "om".into(), kind: K::ValueFloat { value: 1.0 } },
        ShaderNode { id: "tn".into(), kind: K::TexNoise { scale: 2.3 } },
    ];
    let mut links = vec![
        ShaderLink { from: "v".into(), to: "tn".into(), to_socket: "Vector".into() },
        ShaderLink { from: "dt".into(), to: "tn".into(), to_socket: "Detail".into() },
        ShaderLink { from: "rg".into(), to: "tn".into(), to_socket: "Roughness".into() },
        ShaderLink { from: "lc".into(), to: "tn".into(), to_socket: "Lacunarity".into() },
        ShaderLink { from: "of".into(), to: "tn".into(), to_socket: "Offset".into() },
        ShaderLink { from: "gn".into(), to: "tn".into(), to_socket: "Gain".into() },
        ShaderLink { from: "ds".into(), to: "tn".into(), to_socket: "Distortion".into() },
        ShaderLink { from: "nt".into(), to: "tn".into(), to_socket: "Noise Type".into() },
        ShaderLink { from: "om".into(), to: "tn".into(), to_socket: "Output Mode".into() },
    ];
    if dim <= 2 {
        nodes.push(ShaderNode { id: "dm".into(), kind: K::ValueFloat { value: dim as f32 } });
        nodes.push(ShaderNode { id: "w".into(), kind: K::ValueFloat { value: 1.43 } });
        links.push(ShaderLink { from: "dm".into(), to: "tn".into(), to_socket: "Dimension".into() });
        links.push(ShaderLink { from: "w".into(), to: "tn".into(), to_socket: "W".into() });
    } else if dim == 4 {
        nodes.push(ShaderNode { id: "w".into(), kind: K::ValueFloat { value: 1.43 } });
        links.push(ShaderLink { from: "w".into(), to: "tn".into(), to_socket: "W".into() });
    }
    emit_shifted(nodes, links, "tn")
}

fn quad(name: &str, cx: f64) -> Mesh {
    Mesh::new(
        name,
        vec![[cx - 1.0, -2.0, 0.0], [cx + 1.0, -2.0, 0.0], [cx + 1.0, 2.0, 0.0], [cx - 1.0, 2.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err("Usage: wave236_env_noise_voronoi <rgba_raw> <out.json>".into());
    }
    let rgba = std::fs::read(&args[1]).map_err(|e| e.to_string())?;
    let tex = GpuTexture { width: 4, height: 4, rgba8: &rgba };
    let b_env: Vec<(&str, ShaderNodeTree, bool)> = vec![
        ("env_equirect_linear", tex_env([0.63, -0.47, 0.58], 0.0, 0.0, 0.0, 0.0), true),
        ("env_equirect_srgb", tex_env([-0.35, 0.81, -0.22], 0.0, 0.0, 0.0, 1.0), true),
        ("env_mirrorball_linear", tex_env([0.35, -0.62, 0.48], 1.0, 0.0, 0.0, 0.0), true),
        ("env_mirrorball_cubic", tex_env([-0.42, 0.25, 0.71], 1.0, 0.0, 2.0, 1.0), true),
    ];
    let b_vs12: Vec<(&str, ShaderNodeTree, bool)> = vec![
        ("vfrac_smooth_1d", vfrac_sm(1, 2.4, 1.0), false),
        ("vfrac_smooth_2d", vfrac_sm(2, 2.4, 1.0), false),
    ];
    let b_vs3: Vec<(&str, ShaderNodeTree, bool)> = vec![
        ("vfrac_smooth_3d_norm", vfrac_sm(3, 2.3, 1.0), false),
        ("vfrac_smooth_3d_raw", vfrac_sm(3, 2.3, 0.0), false),
    ];
    let b_n1: Vec<(&str, ShaderNodeTree, bool)> = vec![
        ("nct_1d_multi", nct(1, 1.0, 0.0, 1.0, 0.35), false),
        ("nct_1d_ridged", nct(1, 2.0, 1.0, 2.0, 0.0), false),
    ];
    let b_n2: Vec<(&str, ShaderNodeTree, bool)> = vec![
        ("nct_2d_hybrid", nct(2, 3.0, 0.5, 1.8, 0.25), false),
        ("nct_2d_hetero", nct(2, 4.0, 0.3, 1.0, 0.0), false),
    ];
    let b_n3: Vec<(&str, ShaderNodeTree, bool)> = vec![
        ("nct_3d_multi", nct(3, 1.0, 0.0, 1.0, 0.4), false),
        ("nct_3d_ridged", nct(3, 2.0, 1.0, 2.0, 0.2), false),
    ];
    let b_n4: Vec<(&str, ShaderNodeTree, bool)> = vec![
        ("nct_4d_hybrid", nct(4, 3.0, 0.5, 1.8, 0.3), false),
        ("nct_4d_hetero", nct(4, 4.0, 0.3, 1.0, 0.0), false),
    ];
    let batches: [(&str, &Vec<(&str, ShaderNodeTree, bool)>); 7] = [
        ("env", &b_env), ("vs12", &b_vs12), ("vs3", &b_vs3),
        ("n1", &b_n1), ("n2", &b_n2), ("n3", &b_n3), ("n4", &b_n4),
    ];
    let mut parts = Vec::new();
    for (bname, batch) in batches {
        let t0 = std::time::Instant::now();
        eprintln!("[w236] dispatch {bname} ({} cases)...", batch.len());
        let n = batch.len();
        let meshes: Vec<Mesh> = batch.iter().enumerate().map(|(i, (nm, _, _))| quad(nm, (i as f64) * 2.0)).collect();
        let objs: Vec<GpuPathTraceObject<'_>> = meshes.iter().map(|mesh| GpuPathTraceObject {
            mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0,
        }).collect();
        let trees: Vec<ShaderNodeTree> = batch.iter().map(|(_, t, _)| t.clone()).collect();
        let imgs: Vec<Option<GpuTexture<'_>>> = batch.iter().map(|(_, _, ht)| ht.then_some(tex.clone())).collect();
        let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
        let cx = (n as f32) - 1.0;
        let w = (n * 8) as u32;
        let cfg = GpuPathTraceConfig {
            width: w, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 236,
            cam_pos: [cx, 0.0, 100.0], cam_target: [cx, 0.0, 0.0],
            fov_deg: 2.0 * (0.01f32).atan().to_degrees(),
            aperture: 0.0, focus_dist: 100.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
            cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
        };
        let hdr = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &trees, &imgs, &[], Some(&env_b))?;
        eprintln!("[w236] dispatch {bname} done in {:.2}s", t0.elapsed().as_secs_f32());
        for (i, (k, _, _)) in batch.iter().enumerate() {
            let v = hdr.color[4 * (w as usize) + i * 8 + 4];
            parts.push(format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
        }
    }
    std::fs::write(&args[2], format!("{{{}}}", parts.join(","))).map_err(|e| e.to_string())
}

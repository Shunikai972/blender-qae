//! Wave 246 differential harness:
//! Pure-Rust LM-63 `.ies` parser (`IesProfile::parse`) + zero-extra-binding GPU bicubic sampler
//! (`IES_WGSL` reading IEEE-754 words directly from `@binding(5) tex_rgba`) vs Blender 5.2.2 LTS Cycles.

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject, GpuTexture,
};
use aether_render::ies::IesProfile;

fn ies_tree(dir: [f32; 3], strength: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "v".into(), kind: K::CombineXyz { x: dir[0], y: dir[1], z: dir[2] } },
            ShaderNode { id: "s".into(), kind: K::ValueFloat { value: strength } },
            ShaderNode { id: "ie".into(), kind: K::TexIes { strength } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "v".into(), to: "ie".into(), to_socket: "Vector".into() },
            ShaderLink { from: "s".into(), to: "ie".into(), to_socket: "Strength".into() },
            ShaderLink { from: "ie".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err("Usage: wave246_ies <profile.ies> <out.json>".into());
    }
    let ies_txt = std::fs::read_to_string(&args[1]).map_err(|e| e.to_string())?;
    let prof = IesProfile::parse(&ies_txt)?;
    let (pw, ph, pbytes) = prof.pack_as_rgba8_bytes();
    let tex = GpuTexture { width: pw, height: ph, rgba8: &pbytes };

    let cases: [(&str, [f32; 3], f32); 6] = [
        ("ies_nadir", [0.0, 0.0, -1.0], 1.0),
        ("ies_mid_h0", [0.0, 0.5, -0.8660254], 1.0),
        ("ies_mid_asym", [0.6, 0.3, -0.74], 2.5),
        ("ies_quadrant3", [-0.7, -0.2, -0.68], 1.5),
        ("ies_interp_bicubic", [0.25, -0.45, -0.5], 0.8),
        ("ies_above_horizon_zero", [0.3, 0.4, 0.8], 1.0),
    ];
    let n = cases.len();
    let meshes: Vec<Mesh> = cases.iter().enumerate().map(|(i, (nm, _, _))| {
        let cx = (i as f64) * 2.0;
        Mesh::new(*nm, vec![[cx - 1.0, -2.0, 0.0], [cx + 1.0, -2.0, 0.0], [cx + 1.0, 2.0, 0.0], [cx - 1.0, 2.0, 0.0]], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }])
    }).collect();
    let objs: Vec<GpuPathTraceObject<'_>> = meshes.iter().map(|mesh| GpuPathTraceObject {
        mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0,
    }).collect();
    let trees: Vec<ShaderNodeTree> = cases.iter().map(|(_, d, s)| ies_tree(*d, *s)).collect();
    let imgs: Vec<Option<GpuTexture<'_>>> = (0..n).map(|_| Some(tex.clone())).collect();
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
    let cx = (n as f32) - 1.0;
    let w = (n * 8) as u32;
    let cfg = GpuPathTraceConfig {
        width: w, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 246,
        cam_pos: [cx, 0.0, 100.0], cam_target: [cx, 0.0, 0.0],
        fov_deg: 2.0 * (0.01f32).atan().to_degrees(),
        aperture: 0.0, focus_dist: 100.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let hdr = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &trees, &imgs, &[], Some(&env_b))?;
    let parts: Vec<String> = cases.iter().enumerate().map(|(i, (k, d, s))| {
        let v = hdr.color[4 * (w as usize) + i * 8 + 4];
        let cpu = prof.eval_dir(*d) * *s;
        format!("\"{k}\":{{\"gpu\":[{},{},{}],\"cpu\":{cpu}}}", v[0], v[1], v[2])
    }).collect();
    std::fs::write(&args[2], format!("{{{}}}", parts.join(","))).map_err(|e| e.to_string())
}

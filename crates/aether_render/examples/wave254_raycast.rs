//! Wave 254 differential harness: `ShaderNodeRaycast` (`svm/raycast.h:24-188`)
//! Tests all 5 Cycles outputs (`Is Hit`, `Is Self Hit`, `Hit Distance`, `Hit Position`, `Hit Normal`)
//! plus `only_local` filtering against Blender 5.2.2 LTS Cycles.

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject,
};

fn emit_rc(dist: f32, only_local: bool, mode: f32, dir: [f32; 3], remap_unit: bool) -> ShaderNodeTree {
    let mut nodes = vec![
        ShaderNode { id: "d".into(), kind: K::RgbConstant { rgb: dir } },
        ShaderNode { id: "m".into(), kind: K::ValueFloat { value: mode } },
        ShaderNode { id: "rc".into(), kind: K::Raycast { distance: dist, only_local } },
        ShaderNode { id: "e".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
    ];
    let mut links = vec![
        ShaderLink { from: "d".into(), to: "rc".into(), to_socket: "Direction".into() },
        ShaderLink { from: "m".into(), to: "rc".into(), to_socket: "Output".into() },
    ];
    if remap_unit {
        nodes.push(ShaderNode { id: "vm".into(), kind: K::ValueFloat { value: 1.0 } });
        nodes.push(ShaderNode { id: "fmn".into(), kind: K::RgbConstant { rgb: [-1.0; 3] } });
        nodes.push(ShaderNode { id: "fmx".into(), kind: K::RgbConstant { rgb: [1.0; 3] } });
        nodes.push(ShaderNode { id: "tmn".into(), kind: K::RgbConstant { rgb: [0.0; 3] } });
        nodes.push(ShaderNode { id: "tmx".into(), kind: K::RgbConstant { rgb: [1.0; 3] } });
        nodes.push(ShaderNode { id: "mr".into(), kind: K::MapRange { from_min: -1.0, from_max: 1.0, to_min: 0.0, to_max: 1.0 } });
        links.push(ShaderLink { from: "rc".into(), to: "mr".into(), to_socket: "Vector".into() });
        links.push(ShaderLink { from: "vm".into(), to: "mr".into(), to_socket: "Vector Mode".into() });
        links.push(ShaderLink { from: "fmn".into(), to: "mr".into(), to_socket: "From Min".into() });
        links.push(ShaderLink { from: "fmx".into(), to: "mr".into(), to_socket: "From Max".into() });
        links.push(ShaderLink { from: "tmn".into(), to: "mr".into(), to_socket: "To Min".into() });
        links.push(ShaderLink { from: "tmx".into(), to: "mr".into(), to_socket: "To Max".into() });
        links.push(ShaderLink { from: "mr".into(), to: "e".into(), to_socket: "Color".into() });
    } else {
        links.push(ShaderLink { from: "rc".into(), to: "e".into(), to_socket: "Color".into() });
    }
    ShaderNodeTree { nodes, links, output_node: Some("e".into()), ..Default::default() }
}

fn avg_patch(color: &[[f32; 3]]) -> [f32; 3] {
    let mut s = [0.0f64; 3];
    for c in color { s[0] += c[0] as f64; s[1] += c[1] as f64; s[2] += c[2] as f64; }
    let inv = 1.0 / color.len() as f64;
    [(s[0] * inv) as f32, (s[1] * inv) as f32, (s[2] * inv) as f32]
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave254_raycast <out.json>".into());
    }
    // Source plane at z=0, tilted blocker plane at z=2.0 (normal tilted 20 deg around X -> [0, -sin20, -cos20] facing source)
    let src = Mesh::new(
        "src",
        vec![[-5.0, -5.0, 0.0], [5.0, -5.0, 0.0], [5.0, 5.0, 0.0], [-5.0, 5.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let ang = 20.0f64.to_radians();
    let (sa, ca) = (ang.sin(), ang.cos());
    let blk = Mesh::new(
        "blk",
        vec![
            [-5.0, -5.0 * ca, 2.0 - 5.0 * sa],
            [5.0, -5.0 * ca, 2.0 - 5.0 * sa],
            [5.0, 5.0 * ca, 2.0 + 5.0 * sa],
            [-5.0, 5.0 * ca, 2.0 + 5.0 * sa],
        ],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let black = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [0.0; 3], strength: 0.0 } }],
        links: vec![],
        output_node: Some("e".into()),
        ..Default::default()
    };
    let objs = [
        GpuPathTraceObject { mesh: &src, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &blk, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
    ];
    let im = [None, None];
    let cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 16, max_bounces: 1, seed: 254,
        cam_pos: [0.3, 0.15, 1.0], cam_target: [0.3, 0.15, 0.0], fov_deg: 0.5,
        aperture: 0.0, focus_dist: 1.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let run = |dist: f32, loc: bool, md: f32, remap: bool| -> Result<[f32; 3], String> {
        Ok(avg_patch(&render_gpu_shader_trees_hdr_black_world(
            &objs, &cfg, None, &[emit_rc(dist, loc, md, [0.0, 0.0, 1.0], remap), black.clone()], &im,
        )?.color))
    };

    let r_hit = run(5.0, false, 0.0, false)?;
    let r_miss_dist = run(1.2, false, 2.0, false)?;
    let r_loc_miss = run(5.0, true, 0.0, false)?;
    let r_dist = run(5.0, false, 2.0, false)?;
    let r_pos = run(5.0, false, 3.0, false)?;
    let r_nrm = run(5.0, false, 4.0, true)?;
    let r_self = run(5.0, false, 1.0, false)?;

    let fmt = |k: &str, v: [f32; 3]| format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]);
    std::fs::write(&args[1], format!("{{{},{},{},{},{},{},{}}}",
        fmt("raycast_is_hit", r_hit),
        fmt("raycast_is_self_hit_ext", r_self),
        fmt("raycast_miss_returns_dist", r_miss_dist),
        fmt("raycast_only_local_miss", r_loc_miss),
        fmt("raycast_hit_distance", r_dist),
        fmt("raycast_hit_position", r_pos),
        fmt("raycast_hit_normal", r_nrm),
    )).map_err(|e| e.to_string())
}

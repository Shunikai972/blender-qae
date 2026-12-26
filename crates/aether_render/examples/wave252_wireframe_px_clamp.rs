//! Wave 252 differential harness:
//! - `Wireframe` `use_pixel_size = true` (`svm/wireframe.h:54-78`) at two camera distances & resolutions
//! - `MathClamp` `MINMAX` (`min > max`) & `RANGE` (`min > max` & `min <= max`) (`svm/clamp.h:14-27`)

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject,
};

fn emit_wire(size: f32, use_px: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "up".into(), kind: K::ValueFloat { value: use_px } },
            ShaderNode { id: "w".into(), kind: K::Wireframe { size } },
            ShaderNode { id: "e".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "up".into(), to: "w".into(), to_socket: "Use Pixel Size".into() },
            ShaderLink { from: "w".into(), to: "e".into(), to_socket: "Color".into() },
        ],
        output_node: Some("e".into()),
        ..Default::default()
    }
}

fn emit_clamp(val: f32, mn: f32, mx: f32, mode: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "v".into(), kind: K::ValueFloat { value: val } },
            ShaderNode { id: "md".into(), kind: K::ValueFloat { value: mode } },
            ShaderNode { id: "cl".into(), kind: K::MathClamp { min: mn, max: mx } },
            ShaderNode { id: "e".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "v".into(), to: "cl".into(), to_socket: "Value".into() },
            ShaderLink { from: "md".into(), to: "cl".into(), to_socket: "Mode".into() },
            ShaderLink { from: "cl".into(), to: "e".into(), to_socket: "Color".into() },
        ],
        output_node: Some("e".into()),
        ..Default::default()
    }
}

fn avg_patch(color: &[[f32; 3]]) -> [f32; 3] {
    let mut s = [0.0f64; 3];
    for c in color { s[0] += c[0] as f64; s[1] += c[1] as f64; s[2] += c[2] as f64; }
    let inv = 1.0 / color.len() as f64;
    [(s[0] * inv) as f32, (s[1] * inv) as f32, (s[2] * inv) as f32]
}

fn wire_fraction(color: &[[f32; 3]]) -> f32 {
    let sum: f64 = color.iter().map(|c| c[0] as f64).sum();
    (sum / color.len() as f64) as f32
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave252_wireframe_px_clamp <out.json>".into());
    }
    let plane = Mesh::new(
        "p",
        vec![[-2.0, -2.0, 0.0], [2.0, -2.0, 0.0], [2.0, 2.0, 0.0], [-2.0, 2.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let objs = [GpuPathTraceObject { mesh: &plane, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let im = [None];

    let cfg_near = GpuPathTraceConfig {
        width: 64, height: 64, samples_per_pixel: 16, max_bounces: 1, seed: 252,
        cam_pos: [0.0, 0.0, 4.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 50.0,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let cfg_far = GpuPathTraceConfig { cam_pos: [0.0, 0.0, 8.0], focus_dist: 8.0, ..cfg_near };
    let cfg_px = GpuPathTraceConfig { width: 8, height: 8, samples_per_pixel: 16, fov_deg: 0.5, ..cfg_near };

    // 1. Wireframe pixel-size=4.0 at z=4 (near)
    let w_near = wire_fraction(&render_gpu_shader_trees_hdr_black_world(&objs, &cfg_near, None, &[emit_wire(4.0, 1.0)], &im)?.color);
    // 2. Wireframe pixel-size=4.0 at z=8 (far — covers ~2x metric width, ~same screen px width along diagonal!)
    let w_far = wire_fraction(&render_gpu_shader_trees_hdr_black_world(&objs, &cfg_far, None, &[emit_wire(4.0, 1.0)], &im)?.color);
    // 3. Wireframe pixel-size=2.0 on tilted plane at z=4 (projected view-plane differential)
    let cfg_tilt = GpuPathTraceConfig { cam_pos: [0.0, -3.0, 3.0], cam_target: [0.0, 0.0, 0.0], ..cfg_near };
    let w_tilt = wire_fraction(&render_gpu_shader_trees_hdr_black_world(&objs, &cfg_tilt, None, &[emit_wire(2.5, 1.0)], &im)?.color);
    // 4. MathClamp MINMAX normal (0.85, [0.2, 0.7]) -> 0.7
    let c_mm_ok = avg_patch(&render_gpu_shader_trees_hdr_black_world(&objs, &cfg_px, None, &[emit_clamp(0.85, 0.2, 0.7, 0.0)], &im)?.color);
    // 5. MathClamp MINMAX inverted (0.5, [0.8, 0.3]) -> 0.3 (Cycles clamp returns max)
    let c_mm_inv = avg_patch(&render_gpu_shader_trees_hdr_black_world(&objs, &cfg_px, None, &[emit_clamp(0.5, 0.8, 0.3, 0.0)], &im)?.color);
    // 6. MathClamp RANGE inverted (0.5, [0.8, 0.3]) -> 0.5 (swapped to [0.3, 0.8])
    let c_rg_mid = avg_patch(&render_gpu_shader_trees_hdr_black_world(&objs, &cfg_px, None, &[emit_clamp(0.5, 0.8, 0.3, 1.0)], &im)?.color);
    // 7. MathClamp RANGE inverted low (0.1, [0.8, 0.3]) -> 0.3
    let c_rg_lo = avg_patch(&render_gpu_shader_trees_hdr_black_world(&objs, &cfg_px, None, &[emit_clamp(0.1, 0.8, 0.3, 1.0)], &im)?.color);
    // 8. MathClamp RANGE inverted high (1.2, [0.8, 0.3]) -> 0.8
    let c_rg_hi = avg_patch(&render_gpu_shader_trees_hdr_black_world(&objs, &cfg_px, None, &[emit_clamp(1.2, 0.8, 0.3, 1.0)], &im)?.color);

    let fmt = |k: &str, v: [f32; 3]| format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]);
    std::fs::write(&args[1], format!("{{{},{},{},{},{},{},{},{}}}",
        fmt("wire_px_near", [w_near; 3]),
        fmt("wire_px_far", [w_far; 3]),
        fmt("wire_px_tilted", [w_tilt; 3]),
        fmt("clamp_minmax_ok", c_mm_ok),
        fmt("clamp_minmax_inv", c_mm_inv),
        fmt("clamp_range_inv_mid", c_rg_mid),
        fmt("clamp_range_inv_lo", c_rg_lo),
        fmt("clamp_range_inv_hi", c_rg_hi),
    )).map_err(|e| e.to_string())
}

//! Wave 253 differential harness:
//! - Exact 2-strategy GGX MIS for Principled BSDF Metallic (`m_spec`) & Dielectric (`d_spec`)
//!   at low roughness (0.03-0.05) on PointSphere, SpotSphere, AreaRect, AreaDisk
//! - Cycles `fresnel_f82_Fss` energy preservation with Thin Film conductor (HDR peak check vs W193)

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_lights, GpuLight, GpuPathTraceConfig, GpuPathTraceObject,
};

fn make_ground(half: f64) -> Mesh {
    Mesh::new(
        "ground",
        vec![[-half, -half, 0.0], [half, -half, 0.0], [half, half, 0.0], [-half, half, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn pbr_tree(base: [f32; 3], metallic: f32, roughness: f32, floats: &[(&str, f32)]) -> ShaderNodeTree {
    let mut nodes = vec![
        ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: base } },
        ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { metallic, roughness, emission_strength: 0.0 } },
    ];
    let mut links = vec![ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() }];
    for (i, (sock, val)) in floats.iter().enumerate() {
        let id = format!("f{i}");
        nodes.push(ShaderNode { id: id.clone(), kind: K::ValueFloat { value: *val } });
        links.push(ShaderLink { from: id, to: "p".into(), to_socket: (*sock).into() });
    }
    ShaderNodeTree { nodes, links, output_node: Some("p".into()), ..Default::default() }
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
        return Err("Usage: wave253_spec_mis_thinfilm <out.json>".into());
    }
    let g = make_ground(40.0);
    let objs = [GpuPathTraceObject { mesh: &g, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let im = [None];
    let cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 256, max_bounces: 1, seed: 253,
        cam_pos: [0.0, -3.0, 2.5], cam_target: [0.0, 0.0, 0.0], fov_deg: 0.5,
        aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };

    let pt = [GpuLight::PointSphere { pos: [0.0, 2.5, 2.5], color: [1.0, 0.95, 0.9], energy: 220.0, radius: 0.6 }];
    let rect = [GpuLight::AreaRect {
        pos: [0.0, 3.0, 2.5], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
        size_x: 2.0, size_y: 2.0, color: [1.0; 3], energy: 150.0,
    }];
    let disk = [GpuLight::AreaDisk {
        pos: [0.0, 2.8, 2.4], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
        size_x: 1.8, size_y: 1.8, color: [1.0, 0.98, 0.94], energy: 180.0,
    }];
    let spot = [GpuLight::SpotSphere {
        pos: [0.0, 2.5, 2.5], dir: [0.0, -2.5, -2.5], color: [1.0, 0.95, 0.9], energy: 260.0,
        radius: 0.6, spot_size: 55.0f32.to_radians(), spot_blend: 0.3,
    }];

    // 1. Low-roughness metal (0.03) under PointSphere
    let r1 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &[pbr_tree([0.9, 0.72, 0.45], 1.0, 0.03, &[])], &im, &pt, true)?.color);
    // 2. Low-roughness metal (0.05) under AreaRect
    let r2 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &[pbr_tree([0.85, 0.85, 0.92], 1.0, 0.05, &[])], &im, &rect, true)?.color);
    // 3. Low-roughness dielectric (0.03) under PointSphere
    let r3 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &[pbr_tree([0.15, 0.35, 0.65], 0.0, 0.03, &[])], &im, &pt, true)?.color);
    // 4. Low-roughness dielectric (0.04) under AreaDisk
    let r4 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &[pbr_tree([0.2, 0.5, 0.3], 0.0, 0.04, &[])], &im, &disk, true)?.color);
    // 5. Coat (0.03) + Dielectric (0.03) under SpotSphere
    let r5 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &[pbr_tree([0.25, 0.3, 0.5], 0.0, 0.03, &[("Coat Weight", 1.0), ("Coat Roughness", 0.03)])], &im, &spot, true)?.color);
    // 6. Thin Film conductor (450 nm, IOR 1.45, roughness 0.3) under Point light (W193 HDR peak)
    let cfg_nrm = GpuPathTraceConfig { cam_pos: [0.0, 0.0, 4.0], cam_target: [0.0, 0.0, 0.0], samples_per_pixel: 512, ..cfg };
    let pt_front = [GpuLight::Point { pos: [0.0, 0.0, 2.5], color: [1.0; 3], energy: 40.0 }];
    let r6 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg_nrm, None, &[pbr_tree([0.9, 0.75, 0.55], 1.0, 0.3, &[("Thin Film Thickness", 450.0), ("Thin Film IOR", 1.45)])], &im, &pt_front, true)?.color);

    let fmt = |k: &str, v: [f32; 3]| format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]);
    std::fs::write(&args[1], format!("{{{},{},{},{},{},{}}}",
        fmt("metal_r003_point_sphere", r1),
        fmt("metal_r005_area_rect", r2),
        fmt("diel_r003_point_sphere", r3),
        fmt("diel_r004_area_disk", r4),
        fmt("coat_diel_r003_spot_sphere", r5),
        fmt("metal_thin_film_f82_fss_peak", r6),
    )).map_err(|e| e.to_string())
}

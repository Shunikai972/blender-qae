//! Wave 251 differential audit:
//! All remaining Principled BSDF sockets under angled finite analytic lights vs Blender 5.2.2 LTS Cycles:
//! 1. Default dielectric Principled BSDF (`is_pbr = 1.0` fix: 4% dielectric GGX specular!)
//! 2. Combined Sheen + Coat under AreaDisk (verifies non-double-attenuation fix from W250!)
//! 3. Coat Tint + tilted Coat Normal under SpotSphere
//! 4. Anisotropic metal under Urena AreaRect
//! 5. Thin Film dielectric under PointSphere
//! 6. Diffuse Roughness (Oren-Nayar) under AreaRectSpread 50°
//! 7. Rough Transmission glass reflection lobe under PointSphere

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

fn pbr_tree(
    base: [f32; 3],
    metallic: f32,
    roughness: f32,
    floats: &[(&str, f32)],
    colors: &[(&str, [f32; 3])],
) -> ShaderNodeTree {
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
    for (i, (sock, rgb)) in colors.iter().enumerate() {
        let id = format!("k{i}");
        nodes.push(ShaderNode { id: id.clone(), kind: K::RgbConstant { rgb: *rgb } });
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
        return Err("Usage: wave251_principled_analytic_audit <out.json>".into());
    }
    let g = make_ground(40.0);
    let objs = [GpuPathTraceObject { mesh: &g, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let im = [None];
    let cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 512, max_bounces: 1, seed: 251,
        cam_pos: [0.0, -3.0, 2.5], cam_target: [0.0, 0.0, 0.0], fov_deg: 0.5,
        aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };

    // 1. Default dielectric Principled BSDF (only Base Color & Roughness) under PointSphere
    let t1 = [pbr_tree([0.2, 0.4, 0.7], 0.0, 0.45, &[], &[])];
    let l1 = [GpuLight::PointSphere { pos: [0.0, 2.5, 2.5], color: [1.0, 0.95, 0.9], energy: 220.0, radius: 0.6 }];
    let r1 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &t1, &im, &l1, true)?.color);

    // 2. Combined Sheen + Coat under AreaDisk
    let t2 = [pbr_tree(
        [0.18, 0.32, 0.55], 0.0, 0.5,
        &[("Sheen Weight", 0.8), ("Sheen Roughness", 0.4), ("Coat Weight", 0.6), ("Coat Roughness", 0.18)],
        &[("Sheen Tint", [0.9, 0.5, 0.7])],
    )];
    let l2 = [GpuLight::AreaDisk {
        pos: [0.0, 2.8, 2.4], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
        size_x: 1.8, size_y: 1.8, color: [1.0, 0.98, 0.94], energy: 180.0,
    }];
    let r2 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &t2, &im, &l2, true)?.color);

    // 3. Coat Tint + tilted Coat Normal under SpotSphere
    let tilt = 12.0f32.to_radians();
    let t3 = [pbr_tree(
        [0.8, 0.85, 0.9], 0.0, 0.6,
        &[("Coat Weight", 1.0), ("Coat Roughness", 0.2), ("Specular IOR Level", 0.0)],
        &[("Coat Tint", [0.55, 0.25, 0.15]), ("Coat Normal", [0.0, -tilt.sin(), tilt.cos()])],
    )];
    let l3 = [GpuLight::SpotSphere {
        pos: [0.0, 2.2, 2.6], dir: [0.0, -2.2, -2.6], color: [1.0, 0.95, 0.9], energy: 260.0,
        radius: 0.45, spot_size: 55.0f32.to_radians(), spot_blend: 0.35,
    }];
    let r3 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &t3, &im, &l3, true)?.color);

    // 4. Anisotropic metal under Urena AreaRect
    let t4 = [pbr_tree(
        [0.88, 0.72, 0.48], 1.0, 0.35,
        &[("Anisotropic", 0.75), ("Anisotropic Rotation", 0.125)],
        &[("Tangent", [1.0, 0.0, 0.0])],
    )];
    let l4 = [GpuLight::AreaRect {
        pos: [0.0, 3.0, 2.5], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
        size_x: 2.0, size_y: 2.0, color: [1.0; 3], energy: 150.0,
    }];
    let r4 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &t4, &im, &l4, true)?.color);

    // 5. Thin Film dielectric under PointSphere
    let t5 = [pbr_tree(
        [0.12, 0.16, 0.22], 0.0, 0.35,
        &[("Thin Film Thickness", 420.0), ("Thin Film IOR", 1.6)],
        &[],
    )];
    let r5 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &t5, &im, &l1, true)?.color);

    // 6. Oren-Nayar (Diffuse Roughness = 0.8) under AreaRectSpread 50°
    let t6 = [pbr_tree(
        [0.85, 0.55, 0.3], 0.0, 0.5,
        &[("Diffuse Roughness", 0.8), ("Specular IOR Level", 0.0)],
        &[],
    )];
    let l6 = [GpuLight::AreaRectSpread {
        pos: [0.0, 1.5, 2.5], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
        size_x: 1.6, size_y: 1.6, color: [1.0, 0.96, 0.9], energy: 140.0, spread_rad: 50.0f32.to_radians(),
    }];
    let r6 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &t6, &im, &l6, true)?.color);

    // 7. Rough Transmission glass reflection lobe under PointSphere
    let t7 = [pbr_tree(
        [0.7, 0.9, 1.0], 0.0, 0.3,
        &[("Transmission Weight", 1.0), ("IOR", 1.5)],
        &[],
    )];
    let r7 = avg_patch(&render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &t7, &im, &l1, true)?.color);

    let fmt = |k: &str, v: [f32; 3]| format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]);
    std::fs::write(&args[1], format!("{{{},{},{},{},{},{},{}}}",
        fmt("default_principled_dielectric_point_sphere", r1),
        fmt("principled_sheen_coat_area_disk", r2),
        fmt("principled_coat_tint_normal_spot_sphere", r3),
        fmt("principled_aniso_metal_urena_area", r4),
        fmt("principled_thin_film_diel_point_sphere", r5),
        fmt("principled_oren_nayar_area_spread", r6),
        fmt("principled_rough_glass_point_sphere", r7),
    )).map_err(|e| e.to_string())
}

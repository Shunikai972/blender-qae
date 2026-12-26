//! Wave 248 differential harness:
//! - `GpuLight::PointSphere` (solid-angle cone sampling + soft shadow penumbra)
//! - `GpuLight::SpotSphere` (soft cone spot shadow penumbra)
//! - `GpuLight::AreaDisk` (circular) and `AreaEllipse` (anisotropic aspect 3:1)
//! vs Blender 5.2.2 LTS Cycles.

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

fn make_box(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> Mesh {
    Mesh::new(
        "wall",
        vec![
            [x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0],
            [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1],
        ],
        vec![
            Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false },
            Face { vertices: vec![4, 5, 6, 7], material_index: 0, smooth: false },
            Face { vertices: vec![0, 1, 5, 4], material_index: 0, smooth: false },
            Face { vertices: vec![2, 3, 7, 6], material_index: 0, smooth: false },
            Face { vertices: vec![0, 4, 7, 3], material_index: 0, smooth: false },
            Face { vertices: vec![1, 2, 6, 5], material_index: 0, smooth: false },
        ],
    )
}

fn matte(rgb: [f32; 3]) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb } },
            ShaderNode { id: "d".into(), kind: K::BsdfDiffuse { roughness: 0.0 } },
        ],
        links: vec![ShaderLink { from: "c".into(), to: "d".into(), to_socket: "Color".into() }],
        output_node: Some("d".into()),
        ..Default::default()
    }
}

fn avg_patch(color: &[[f32; 3]], w: usize) -> [f32; 3] {
    let mut s = [0.0f64; 3];
    for c in color {
        s[0] += c[0] as f64;
        s[1] += c[1] as f64;
        s[2] += c[2] as f64;
    }
    let inv = 1.0 / (w * w) as f64;
    [(s[0] * inv) as f32, (s[1] * inv) as f32, (s[2] * inv) as f32]
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave248_lights_full <out.json>".into());
    }
    let g = make_ground(40.0);
    let wall = make_box(-4.0, 4.0, 1.0, 1.5, 0.0, 1.5);
    let objs_g = [GpuPathTraceObject { mesh: &g, albedo: [0.8; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let objs_gw = [
        GpuPathTraceObject { mesh: &g, albedo: [0.8; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &wall, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
    ];
    let tr_g = [matte([0.8; 3])];
    let tr_gw = [matte([0.8; 3]), matte([0.0; 3])];
    let im_g = [None];
    let im_gw = [None, None];
    let cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 512, max_bounces: 1, seed: 248,
        cam_pos: [0.0, 0.0, 5.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 0.5,
        aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };

    // 1. PointSphere lit (pos=(0, 0, 2.5), radius=0.8, energy=200)
    let r_ps_lit = avg_patch(&render_gpu_shader_trees_hdr_lights(
        &objs_g, &cfg, None, &tr_g, &im_g,
        &[GpuLight::PointSphere { pos: [0.0, 0.0, 2.5], color: [1.0, 0.9, 0.8], energy: 200.0, radius: 0.8 }],
        true,
    )?.color, 8);
    // 2. PointSphere soft shadow penumbra (pos=(0, 2.0, 3.0), radius=0.8 right behind wall y=1.0, z=1.5 -> ray to (0,0,0) grazes wall top!)
    let r_ps_sh = avg_patch(&render_gpu_shader_trees_hdr_lights(
        &objs_gw, &cfg, None, &tr_gw, &im_gw,
        &[GpuLight::PointSphere { pos: [0.0, 2.0, 3.0], color: [1.0; 3], energy: 250.0, radius: 0.8 }],
        true,
    )?.color, 8);
    // 3. SpotSphere soft shadow (pos=(0, 2.0, 3.0), dir=(0,-2,-3), radius=0.7, spot_size=60 deg, blend=0.3)
    let r_ss_sh = avg_patch(&render_gpu_shader_trees_hdr_lights(
        &objs_gw, &cfg, None, &tr_gw, &im_gw,
        &[GpuLight::SpotSphere {
            pos: [0.0, 2.0, 3.0], dir: [0.0, -2.0, -3.0], color: [0.9, 1.0, 0.85],
            energy: 250.0, spot_size: 60.0f32.to_radians(), spot_blend: 0.3, radius: 0.7,
        }],
        true,
    )?.color, 8);
    // 4. AreaDisk (emits along cross(X, -Y) = -Z downward!)
    let r_disk = avg_patch(&render_gpu_shader_trees_hdr_lights(
        &objs_g, &cfg, None, &tr_g, &im_g,
        &[GpuLight::AreaDisk {
            pos: [0.0, 0.0, 2.5], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
            size_x: 1.6, size_y: 1.6, color: [1.0, 0.85, 0.7], energy: 150.0,
        }],
        true,
    )?.color, 8);
    // 5. AreaEllipse (aspect 3:1: size_x=3.0, size_y=1.0, energy=150)
    let r_ellipse = avg_patch(&render_gpu_shader_trees_hdr_lights(
        &objs_g, &cfg, None, &tr_g, &im_g,
        &[GpuLight::AreaDisk {
            pos: [0.0, 0.0, 2.5], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
            size_x: 3.0, size_y: 1.0, color: [0.8, 0.9, 1.0], energy: 150.0,
        }],
        true,
    )?.color, 8);

    let fmt = |k: &str, v: [f32; 3]| format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]);
    std::fs::write(&args[1], format!("{{{},{},{},{},{}}}",
        fmt("point_sphere_lit", r_ps_lit),
        fmt("point_sphere_penumbra", r_ps_sh),
        fmt("spot_sphere_penumbra", r_ss_sh),
        fmt("area_disk_lit", r_disk),
        fmt("area_ellipse_lit", r_ellipse),
    )).map_err(|e| e.to_string())
}

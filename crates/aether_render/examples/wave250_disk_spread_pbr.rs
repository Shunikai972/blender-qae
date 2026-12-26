//! Wave 250 differential harness:
//! - `GpuLight::AreaDiskSpread` (`DISK` & `ELLIPSE` with louver spread) surface & volume
//! - `PrincipledBSDF` glossy metal (`roughness=0.25`) + clearcoat dielectric lit by `AreaRect` Urena,
//!   `PointSphere`, `SpotSphere` (volume beam) vs Blender 5.2.2 LTS Cycles.

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_lights, render_gpu_shader_trees_hdr_volume_ex, GpuLight,
    GpuPathTraceConfig, GpuPathTraceObject, GpuVolume, GpuVolumeMode, GpuVolumeOptions,
};

fn make_ground(half: f64) -> Mesh {
    Mesh::new(
        "ground",
        vec![[-half, -half, 0.0], [half, -half, 0.0], [half, half, 0.0], [-half, half, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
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

fn principled_tree(base: [f32; 3], metallic: f32, roughness: f32, coat_w: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: base } },
            ShaderNode { id: "cw".into(), kind: K::ValueFloat { value: coat_w } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { metallic, roughness, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "cw".into(), to: "p".into(), to_socket: "Coat Weight".into() },
        ],
        output_node: Some("p".into()),
        ..Default::default()
    }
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
        return Err("Usage: wave250_disk_spread_pbr <out.json>".into());
    }
    let g = make_ground(40.0);
    let objs = [GpuPathTraceObject { mesh: &g, albedo: [0.8; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let tr_m = [matte([0.8; 3])];
    let im = [None];
    let cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 512, max_bounces: 1, seed: 250,
        cam_pos: [0.0, 0.0, 5.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 0.5,
        aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };

    // 1. AreaDiskSpread 45 deg center
    let r_ds = avg_patch(&render_gpu_shader_trees_hdr_lights(
        &objs, &cfg, None, &tr_m, &im,
        &[GpuLight::AreaDiskSpread {
            pos: [0.0, 0.0, 2.5], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
            size_x: 1.4, size_y: 1.4, color: [1.0, 0.9, 0.8], energy: 90.0, spread_rad: 45.0f32.to_radians(),
        }],
        true,
    )?.color);

    // 2. AreaEllipseSpread 55 deg off-axis at x=0.7
    let cfg_off = GpuPathTraceConfig { cam_pos: [0.7, 0.0, 5.0], cam_target: [0.7, 0.0, 0.0], ..cfg };
    let r_es = avg_patch(&render_gpu_shader_trees_hdr_lights(
        &objs, &cfg_off, None, &tr_m, &im,
        &[GpuLight::AreaDiskSpread {
            pos: [0.0, 0.0, 2.5], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
            size_x: 2.2, size_y: 0.8, color: [0.85, 0.95, 1.0], energy: 120.0, spread_rad: 55.0f32.to_radians(),
        }],
        true,
    )?.color);

    // 3. AreaDiskSpread 45 deg volumetric beam
    let bg_black = Mesh::new(
        "bg",
        vec![[-1.0, 19.0, -1.0], [1.0, 19.0, -1.0], [1.0, 19.0, 1.0], [-1.0, 19.0, 1.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let bg_obj = [GpuPathTraceObject { mesh: &bg_black, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let bg_tr = [matte([0.0; 3])];
    let dens = vec![0.4f32; 8];
    let vol = GpuVolume { dims: [2, 2, 2], bmin: [-1.0, -1.0, -1.0], bmax: [1.0, 1.0, 1.0], density_scale: 1.0, scatter_color: [1.0; 3], densities: &dens };
    let cfg_v = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 256, max_bounces: 1, seed: 250,
        cam_pos: [0.0, -4.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 5.0,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let r_dsv = avg_patch(&render_gpu_shader_trees_hdr_volume_ex(
        &bg_obj, &cfg_v, Some(&vol), GpuVolumeOptions { anisotropy: 0.0, mode: GpuVolumeMode::Scatter, volume_bounces: 0 },
        &bg_tr, &im,
        &[GpuLight::AreaDiskSpread {
            pos: [0.0, 0.0, 2.5], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
            size_x: 1.2, size_y: 1.2, color: [0.6, 0.85, 1.0], energy: 220.0, spread_rad: 45.0f32.to_radians(),
        }],
        None, true,
    )?.color);

    // 4. Glossy metal (metallic=1.0, roughness=0.3) lit by Urena AreaRect at angled view
    let cfg_ang = GpuPathTraceConfig {
        cam_pos: [0.0, -3.0, 2.5], cam_target: [0.0, 0.0, 0.0], samples_per_pixel: 512, ..cfg
    };
    let tr_metal = [principled_tree([0.9, 0.72, 0.45], 1.0, 0.3, 0.0)];
    let r_metal = avg_patch(&render_gpu_shader_trees_hdr_lights(
        &objs, &cfg_ang, None, &tr_metal, &im,
        &[GpuLight::AreaRect {
            pos: [0.0, 3.0, 2.5], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
            size_x: 2.0, size_y: 2.0, color: [1.0; 3], energy: 150.0,
        }],
        true,
    )?.color);

    // 5. Coated dielectric (coat=1.0, roughness=0.45) lit by PointSphere
    let tr_coat = [principled_tree([0.2, 0.4, 0.7], 0.0, 0.45, 1.0)];
    let r_coat = avg_patch(&render_gpu_shader_trees_hdr_lights(
        &objs, &cfg_ang, None, &tr_coat, &im,
        &[GpuLight::PointSphere { pos: [0.0, 2.5, 2.5], color: [1.0, 0.95, 0.9], energy: 220.0, radius: 0.6 }],
        true,
    )?.color);

    let fmt = |k: &str, v: [f32; 3]| format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]);
    std::fs::write(&args[1], format!("{{{},{},{},{},{}}}",
        fmt("area_disk_spread45", r_ds),
        fmt("area_ellipse_spread55_offaxis", r_es),
        fmt("area_disk_spread45_volume", r_dsv),
        fmt("pbr_metal_urena_area", r_metal),
        fmt("pbr_coat_point_sphere", r_coat),
    )).map_err(|e| e.to_string())
}

//! Wave 242 differential harness:
//! - `GpuLight::Sun` exact RGB irradiance (`angle=0` hard & `angle=12 deg` soft penumbra)
//! - `GpuLight::Sun` scattering inside heterogeneous `GpuVolume` (colored volumetric sun beam)
//! - Low-variance Nishita MS sun-guided splitting (`bake_equirect_no_disc` + `bake_nishita_sun_light`)
//!   at `SPP=32` vs Blender 5.2.2 LTS Cycles `Nishita sun_disc=True`.

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    bake_nishita_sun_light, render_gpu_shader_trees_hdr_env, render_gpu_shader_trees_hdr_lights,
    render_gpu_shader_trees_hdr_volume_ex, GpuEnvMap, GpuLight, GpuPathTraceConfig,
    GpuPathTraceObject, GpuVolume, GpuVolumeMode, GpuVolumeOptions,
};
use aether_render::sky_nishita::{NishitaMode, NishitaParams, NishitaSkyState};

fn make_ground(half: f64) -> Mesh {
    Mesh::new(
        "ground",
        vec![[-half, -half, 0.0], [half, -half, 0.0], [half, half, 0.0], [-half, half, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn make_box(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> Mesh {
    Mesh::new(
        "blocker",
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

fn matte_tree(rgb: [f32; 3]) -> ShaderNodeTree {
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

fn avg_patch(color: &[[f32; 3]], w: usize, x0: usize, x1: usize, y0: usize, y1: usize) -> [f32; 3] {
    let mut s = [0.0f64; 3];
    let mut n = 0.0f64;
    for y in y0..y1 {
        for x in x0..x1 {
            let c = color[y * w + x];
            s[0] += c[0] as f64;
            s[1] += c[1] as f64;
            s[2] += c[2] as f64;
            n += 1.0;
        }
    }
    [(s[0] / n) as f32, (s[1] / n) as f32, (s[2] / n) as f32]
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave242_sun_guided <out.json>".into());
    }
    let ground = make_ground(40.0);
    let g_obj = [GpuPathTraceObject { mesh: &ground, albedo: [0.8; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let g_tree = [matte_tree([0.8; 3])];
    let g_img = [None];

    // 1. Colored directional sun light (hard angle=0): elev=30, az=0 -> dir=(0, 0.866, 0.5)
    let dir_s = [0.0f32, 30.0f32.to_radians().cos(), 30.0f32.to_radians().sin()];
    let sun_hard = [GpuLight::Sun { dir: dir_s, color: [1.0, 0.75, 0.5], irradiance: 5.0, angle_rad: 0.0 }];
    let cfg_s = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 32, max_bounces: 1, seed: 242,
        cam_pos: [0.0, 0.0, 5.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 20.0,
        aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let r_sun_hard = avg_patch(
        &render_gpu_shader_trees_hdr_lights(&g_obj, &cfg_s, None, &g_tree, &g_img, &sun_hard, true)?.color,
        16, 4, 12, 4, 12,
    );

    // 2. Soft sun disc penumbra (angle=20 deg) right at the shadow edge of wall z=0..2, y=3.464
    // (For elev=30, a top edge at y=3.464, z=2.0 casts its center shadow right at origin (0,0,0)!)
    let wall = make_box(-4.0, 4.0, 3.464, 4.0, 0.0, 2.0);
    let gw_obj = [
        GpuPathTraceObject { mesh: &ground, albedo: [0.8; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &wall, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
    ];
    let gw_tree = [matte_tree([0.8; 3]), matte_tree([0.0; 3])];
    let gw_img = [None, None];
    let sun_soft = [GpuLight::Sun { dir: dir_s, color: [1.0, 1.0, 1.0], irradiance: 4.0, angle_rad: 20.0f32.to_radians() }];
    let cfg_soft = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 256, max_bounces: 1, seed: 242,
        cam_pos: [0.0, 0.0, 5.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 0.5,
        aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let r_sun_penumbra = avg_patch(
        &render_gpu_shader_trees_hdr_lights(&gw_obj, &cfg_soft, None, &gw_tree, &gw_img, &sun_soft, true)?.color,
        8, 2, 6, 2, 6,
    );

    // 3. Nishita MS sun-guided splitting at LOW SPP=32 (smooth 128x64 dome without disc + exact RGB GpuLight::Sun!)
    let p_sun = NishitaParams {
        mode: NishitaMode::MultipleScattering,
        sun_disc: true,
        sun_size: 2.5f32.to_radians(),
        sun_intensity: 0.5,
        sun_elevation: 30.0f32.to_radians(),
        sun_rotation: 35.0f32.to_radians(),
        altitude: 200.0,
        air_density: 1.0,
        aerosol_density: 1.2,
        ozone_density: 1.0,
    };
    let n_sun = NishitaSkyState::new(p_sun);
    let dome_rgb = n_sun.bake_equirect_no_disc(128, 64);
    let dome_env = GpuEnvMap { width: 128, height: 64, rgb: &dome_rgb, strength: 1.0 };
    let guided_sun = [bake_nishita_sun_light(&n_sun)];
    let blocker = make_box(0.5, 1.5, 0.9, 1.9, 0.0, 3.0);
    let gb_obj = [
        GpuPathTraceObject { mesh: &ground, albedo: [0.8; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &blocker, albedo: [0.1; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
    ];
    let gb_tree = [matte_tree([0.8; 3]), matte_tree([0.1; 3])];
    let cfg_lit = GpuPathTraceConfig {
        width: 32, height: 32, samples_per_pixel: 32, max_bounces: 2, seed: 242,
        cam_pos: [2.5, 2.5, 5.0], cam_target: [2.5, 2.5, 0.0], fov_deg: 20.0,
        aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let cfg_sh = GpuPathTraceConfig { cam_pos: [0.0, 0.0, 5.0], cam_target: [0.0, 0.0, 0.0], ..cfg_lit };
    let r_guided_lit = avg_patch(
        &render_gpu_shader_trees_hdr_env(&gb_obj, &cfg_lit, None, &gb_tree, &gw_img, &guided_sun, Some(&dome_env))?.color,
        32, 12, 20, 12, 20,
    );
    let r_guided_sh = avg_patch(
        &render_gpu_shader_trees_hdr_env(&gb_obj, &cfg_sh, None, &gb_tree, &gw_img, &guided_sun, Some(&dome_env))?.color,
        32, 12, 20, 12, 20,
    );

    // 4. Colored Sun volumetric single-scattering inside uniform slab [-1..1]^3
    let dens = vec![0.5f32; 8];
    let vol = GpuVolume { dims: [2, 2, 2], bmin: [-1.0, -1.0, -1.0], bmax: [1.0, 1.0, 1.0], density_scale: 1.0, scatter_color: [0.9, 0.95, 1.0], densities: &dens };
    let cfg_vol = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 64, max_bounces: 1, seed: 242,
        cam_pos: [0.0, -4.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 5.0,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let bg_black = make_box(-1.0, 1.0, 19.0, 21.0, -1.0, 1.0);
    let bg_obj = [GpuPathTraceObject { mesh: &bg_black, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let bg_tree = [matte_tree([0.0; 3])];
    let sun_vol = [GpuLight::Sun { dir: [1.0, 0.0, 0.0], color: [1.0, 0.6, 0.3], irradiance: 8.0, angle_rad: 0.0 }];
    let r_sun_vol = avg_patch(
        &render_gpu_shader_trees_hdr_volume_ex(&bg_obj, &cfg_vol, Some(&vol), GpuVolumeOptions { anisotropy: 0.0, mode: GpuVolumeMode::Scatter, volume_bounces: 0 }, &bg_tree, &g_img, &sun_vol, None, true)?.color,
        8, 2, 6, 2, 6,
    );

    let fmt = |k: &str, v: [f32; 3]| format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]);
    let json = format!(
        "{{{},{},{},{},{}}}",
        fmt("sun_hard_diffuse", r_sun_hard),
        fmt("sun_soft_penumbra", r_sun_penumbra),
        fmt("nishita_guided_lit_32spp", r_guided_lit),
        fmt("nishita_guided_shadow_32spp", r_guided_sh),
        fmt("sun_volume_scatter", r_sun_vol),
    );
    std::fs::write(&args[1], json).map_err(|e| e.to_string())
}

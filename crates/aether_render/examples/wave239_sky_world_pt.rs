//! Wave 239: End-to-end pure-Rust physical sky (`Hosek-Wilkie` & `Nishita MS/SS`)
//! baked into `GpuEnvMap` with 2D sine-weighted CDF MIS and path-traced on AMD Radeon RX 6600 Vulkan.

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject,
};
use aether_render::sky_hosek::HosekSkyState;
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
        links: vec![aether_materials::ShaderLink {
            from: "c".into(),
            to: "d".into(),
            to_socket: "Color".into(),
        }],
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

fn render_ground_with_env(
    env_w: u32,
    env_h: u32,
    env_rgb: &[[f32; 3]],
    spp: u32,
    cam_pos: [f32; 3],
    cam_target: [f32; 3],
    blocker: Option<&Mesh>,
) -> Result<[f32; 3], String> {
    let ground = make_ground(40.0);
    let mut objs = vec![GpuPathTraceObject {
        mesh: &ground, albedo: [0.8, 0.8, 0.8], roughness: 1.0, metallic: 0.0, emission: 0.0,
    }];
    let mut trees = vec![matte_tree([0.8, 0.8, 0.8])];
    if let Some(bm) = blocker {
        objs.push(GpuPathTraceObject {
            mesh: bm, albedo: [0.1, 0.1, 0.1], roughness: 1.0, metallic: 0.0, emission: 0.0,
        });
        trees.push(matte_tree([0.1, 0.1, 0.1]));
    }
    let imgs = vec![None; objs.len()];
    let env = GpuEnvMap { width: env_w, height: env_h, rgb: env_rgb, strength: 1.0 };
    let cfg = GpuPathTraceConfig {
        width: 32, height: 32, samples_per_pixel: spp, max_bounces: 2, seed: 239,
        cam_pos, cam_target, fov_deg: 20.0, aperture: 0.0, focus_dist: 10.0,
        sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let hdr = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &trees, &imgs, &[], Some(&env))?;
    Ok(avg_patch(&hdr.color, 32, 12, 20, 12, 20))
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave239_sky_world_pt <out.json>".into());
    }
    // 1. Hosek-Wilkie sky (turbidity=2.5, albedo=0.3, elev=35 deg, az=40 deg)
    let elev_h = 35.0_f32.to_radians();
    let az_h = 40.0_f32.to_radians();
    let sd_h = [elev_h.cos() * az_h.cos(), elev_h.cos() * az_h.sin(), elev_h.sin()];
    let hosek = HosekSkyState::from_sun_dir(sd_h, 2.5, 0.3);
    let hosek_rgb = hosek.bake_equirect(128, 64);
    let r_hosek_ground = render_ground_with_env(128, 64, &hosek_rgb, 256, [0.0, 0.0, 5.0], [0.0, 0.0, 0.0], None)?;
    // Sky dome camera ray pointing toward az=120, elev=20
    let sky_t = [20.0_f32.to_radians().cos() * 120.0_f32.to_radians().cos(), 20.0_f32.to_radians().cos() * 120.0_f32.to_radians().sin(), 20.0_f32.to_radians().sin()];
    let r_hosek_sky = render_ground_with_env(128, 64, &hosek_rgb, 16, [0.0, 0.0, 2.0], [sky_t[0] * 10.0, sky_t[1] * 10.0, 2.0 + sky_t[2] * 10.0], None)?;

    // 2. Nishita MS (sun_disc=false)
    let p_ms = NishitaParams {
        mode: NishitaMode::MultipleScattering,
        sun_disc: false,
        sun_elevation: 30.0_f32.to_radians(),
        sun_rotation: 35.0_f32.to_radians(),
        altitude: 200.0,
        air_density: 1.0,
        aerosol_density: 1.2,
        ozone_density: 1.0,
        ..Default::default()
    };
    let n_ms = NishitaSkyState::new(p_ms);
    let n_ms_rgb = n_ms.bake_equirect(128, 64);
    let r_ms_ground = render_ground_with_env(128, 64, &n_ms_rgb, 256, [0.0, 0.0, 5.0], [0.0, 0.0, 0.0], None)?;

    // 3. Nishita SS (sun_disc=false)
    let n_ss = NishitaSkyState::new(NishitaParams { mode: NishitaMode::SingleScattering, ..p_ms });
    let n_ss_rgb = n_ss.bake_equirect(128, 64);
    let r_ss_ground = render_ground_with_env(128, 64, &n_ss_rgb, 256, [0.0, 0.0, 5.0], [0.0, 0.0, 0.0], None)?;

    // 4. Nishita MS (sun_disc=true, 2.5 deg wide for clean equirect bake & shadow check)
    let p_sun = NishitaParams { sun_disc: true, sun_size: 2.5_f32.to_radians(), sun_intensity: 0.5, ..p_ms };
    let n_sun = NishitaSkyState::new(p_sun);
    let n_sun_rgb = n_sun.bake_equirect(512, 256);
    // Sun direction for elev=30, rot=35 -> (+sin(35)*cos(30), +cos(35)*cos(30), sin(30)) = (+0.4967, +0.7094, +0.5)
    // Put blocker at (+1.0, +1.42, 0..3.0) so it shadows origin (0,0,0) directly!
    // Put lit probe at (+2.5, +2.5, 0) (completely unobstructed toward sun (+0.497, +0.709, +0.5))
    // and shadow probe at (0, 0, 0) (directly behind blocker [0.5..1.5, 0.9..1.9, 0..3.0]).
    let blocker = make_box(0.5, 1.5, 0.9, 1.9, 0.0, 3.0);
    let r_sun_lit = render_ground_with_env(512, 256, &n_sun_rgb, 512, [2.5, 2.5, 5.0], [2.5, 2.5, 0.0], Some(&blocker))?;
    let r_sun_shadow = render_ground_with_env(512, 256, &n_sun_rgb, 512, [0.0, 0.0, 5.0], [0.0, 0.0, 0.0], Some(&blocker))?;

    let fmt = |k: &str, v: [f32; 3]| format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]);
    let json = format!(
        "{{{},{},{},{},{},{}}}",
        fmt("hosek_world_diffuse_ground", r_hosek_ground),
        fmt("hosek_world_sky_ray", r_hosek_sky),
        fmt("nishita_ms_world_diffuse_ground", r_ms_ground),
        fmt("nishita_ss_world_diffuse_ground", r_ss_ground),
        fmt("nishita_ms_sun_lit", r_sun_lit),
        fmt("nishita_ms_sun_shadow", r_sun_shadow),
    );
    std::fs::write(&args[1], json).map_err(|e| e.to_string())
}

//! Wave 203 differential verification harness for Cycles **Principled Hair BSDF (Huang 2022)**
//! across 3 panels (`COLOR` Sun, `MELANIN + HDRI` importance sampling, `ABSORPTION` backlit `Point`).

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuLight, GpuPathTraceConfig, GpuPathTraceObject,
};

fn hair_patch() -> Mesh {
    let mut m = Mesh::new(
        "HairPatch",
        vec![[-4.0, 0.0, -2.0], [4.0, 0.0, -2.0], [0.0, 0.0, 4.0]],
        vec![Face { vertices: vec![0, 1, 2], material_index: 0, smooth: false }],
    );
    // Align UV u-axis with +X (dPdu = p1 - p0 = (+8, 0, 0) matching Cycles triangle.h:258).
    m.uv_layers.push(aether_geometry::UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]],
    });
    m
}

fn mean_center(img: &[[f32; 3]], w: u32, h: u32) -> [f32; 3] {
    let mut sum = [0.0f64; 3];
    let mut cnt = 0.0f64;
    for y in (h / 4)..(3 * h / 4) {
        for x in (w / 4)..(3 * w / 4) {
            let p = img[(y * w + x) as usize];
            for k in 0..3 { sum[k] += p[k] as f64; }
            cnt += 1.0;
        }
    }
    [(sum[0] / cnt) as f32, (sum[1] / cnt) as f32, (sum[2] / cnt) as f32]
}

#[allow(clippy::too_many_arguments)]
fn render_case(
    param: f32,
    color: [f32; 3],
    melanin: f32,
    redness: f32,
    tint: [f32; 3],
    rough: f32,
    aspect: f32,
    ior: f32,
    offset_rad: f32,
    rw: f32,
    ttw: f32,
    trtw: f32,
    spp: u32,
    lights: &[GpuLight],
    env: Option<&GpuEnvMap<'_>>,
    sun_dir: [f32; 3],
    sun_energy: f32,
) -> Result<[f32; 3], String> {
    let mesh = hair_patch();
    let objs = [GpuPathTraceObject { mesh: &mesh, albedo: [1.0; 3], roughness: rough, metallic: 0.0, emission: 0.0 }];
    let tree = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "md".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "pa".into(), kind: K::ValueFloat { value: param } },
            ShaderNode { id: "co".into(), kind: K::RgbConstant { rgb: color } },
            ShaderNode { id: "me".into(), kind: K::ValueFloat { value: melanin } },
            ShaderNode { id: "re".into(), kind: K::ValueFloat { value: redness } },
            ShaderNode { id: "ti".into(), kind: K::RgbConstant { rgb: tint } },
            ShaderNode { id: "rl".into(), kind: K::ValueFloat { value: rough } },
            ShaderNode { id: "as".into(), kind: K::ValueFloat { value: aspect } },
            ShaderNode { id: "io".into(), kind: K::ValueFloat { value: ior } },
            ShaderNode { id: "of".into(), kind: K::ValueFloat { value: offset_rad } },
            ShaderNode { id: "rw".into(), kind: K::ValueFloat { value: rw } },
            ShaderNode { id: "tt".into(), kind: K::ValueFloat { value: ttw } },
            ShaderNode { id: "tr".into(), kind: K::ValueFloat { value: trtw } },
            ShaderNode { id: "h".into(), kind: K::BsdfHair { offset: offset_rad } },
        ],
        links: vec![
            ShaderLink { from: "md".into(), to: "h".into(), to_socket: "Hair Model".into() },
            ShaderLink { from: "pa".into(), to: "h".into(), to_socket: "Parametrization".into() },
            ShaderLink { from: "co".into(), to: "h".into(), to_socket: "Color".into() },
            ShaderLink { from: "me".into(), to: "h".into(), to_socket: "Melanin".into() },
            ShaderLink { from: "re".into(), to: "h".into(), to_socket: "Melanin Redness".into() },
            ShaderLink { from: "ti".into(), to: "h".into(), to_socket: "Tint".into() },
            ShaderLink { from: "rl".into(), to: "h".into(), to_socket: "Roughness".into() },
            ShaderLink { from: "as".into(), to: "h".into(), to_socket: "Aspect Ratio".into() },
            ShaderLink { from: "io".into(), to: "h".into(), to_socket: "IOR".into() },
            ShaderLink { from: "of".into(), to: "h".into(), to_socket: "Offset".into() },
            ShaderLink { from: "rw".into(), to: "h".into(), to_socket: "R Weight".into() },
            ShaderLink { from: "tt".into(), to: "h".into(), to_socket: "TT Weight".into() },
            ShaderLink { from: "tr".into(), to: "h".into(), to_socket: "TRT Weight".into() },
        ],
        output_node: Some("h".into()),
        ..Default::default()
    };
    let cfg = GpuPathTraceConfig {
        width: 32, height: 32, samples_per_pixel: spp, max_bounces: 2, seed: 203,
        cam_pos: [0.0, -3.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 20.0,
        aperture: 0.0, focus_dist: 3.0, sun_dir, sun_intensity: sun_energy,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let out = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], lights, env)?;
    Ok(mean_center(&out.color, 32, 32))
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave203_cycles_huang_hair <out.json>".into());
    }
    let env_black = vec![[0.0f32; 3]; 32];
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &env_black, strength: 0.0 };
    let env_rgb = vec![[1.2f32, 1.15, 1.1]; 32];
    let env_s = GpuEnvMap { width: 8, height: 4, rgb: &env_rgb, strength: 1.0 };

    // 1. COLOR + Sun (z=0 avoids PRIMITIVE_TRIANGLE bump_shadowing_term edge)
    let m1 = render_case(0.0, [0.75, 0.32, 0.14], 0.0, 0.0, [1.0; 3], 0.35, 1.0, 1.55, 0.0, 1.0, 1.0, 1.0, 256, &[], Some(&env_b), [0.25, -0.95, 0.0], 3.0)?;
    // 2. MELANIN + HDRI importance sampling
    let m2 = render_case(1.0, [0.8; 3], 0.55, 0.7, [1.0, 0.9, 0.85], 0.3, 1.0, 1.55, 2.0f32.to_radians(), 1.0, 1.0, 1.0, 512, &[], Some(&env_s), [0.0, -1.0, 0.0], 0.0)?;
    // 3. ABSORPTION + backlit Point
    let pt = [GpuLight::Point { pos: [0.3, 2.0, 0.0], color: [1.0, 0.95, 0.85], energy: 40.0 }];
    let m3 = render_case(2.0, [0.18, 0.55, 1.35], 0.0, 0.0, [1.0; 3], 0.25, 1.0, 1.55, 2.0f32.to_radians(), 1.0, 1.0, 1.0, 256, &pt, Some(&env_b), [0.0, 1.0, 0.0], 0.0)?;

    let json = format!(
        "{{\"huang_color_sun\":[{:.6},{:.6},{:.6}],\"huang_melanin_hdri\":[{:.6},{:.6},{:.6}],\"huang_absorption_backlit_point\":[{:.6},{:.6},{:.6}]}}",
        m1[0], m1[1], m1[2], m2[0], m2[1], m2[2], m3[0], m3[1], m3[2]
    );
    std::fs::write(&args[1], json).map_err(|e| e.to_string())?;
    Ok(())
}

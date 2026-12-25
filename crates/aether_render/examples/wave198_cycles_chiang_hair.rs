use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuLight, GpuPathTraceConfig, GpuPathTraceObject,
};

fn quad_uv() -> Mesh {
    let mut m = Mesh::new(
        "Tri",
        vec![
            [-4.0, 0.0, -2.0],
            [4.0, 0.0, -2.0],
            [0.0, 0.0, 4.0],
        ],
        vec![Face { vertices: vec![0, 1, 2], material_index: 0, smooth: false }],
    );
    // Align UV u-axis with +X (face vertices are [0, 1, 2]: dPdu = p1 - p0 = (+8, 0, 0) -> +X exact in Cycles triangle.h:258!)
    m.uv_layers.push(aether_geometry::UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]],
    });
    m
}

fn avg4x4(hdr: &[[f32; 3]], w: usize, h: usize) -> [f32; 3] {
    let (cx, cy) = (w / 2, h / 2);
    let mut a = [0.0f32; 3];
    for dy in 0..4 {
        for dx in 0..4 {
            let p = hdr[(cy - 2 + dy) * w + (cx - 2 + dx)];
            for c in 0..3 { a[c] += p[c]; }
        }
    }
    [a[0] / 16.0, a[1] / 16.0, a[2] / 16.0]
}

fn render_case(
    param: f32, color: [f32; 3], melanin: f32, redness: f32, rough: f32, rad_rough: f32,
    coat: f32, ior: f32, offset: f32, lights: &[GpuLight], env: Option<&GpuEnvMap<'_>>,
    sun_dir: [f32; 3], sun_energy: f32,
) -> [f32; 3] {
    let mesh = quad_uv();
    let objs = [GpuPathTraceObject { mesh: &mesh, albedo: [1.0; 3], roughness: 0.5, metallic: 0.0, emission: 0.0 }];
    let tree = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: color } },
            ShaderNode { id: "pa".into(), kind: K::ValueFloat { value: param } },
            ShaderNode { id: "mel".into(), kind: K::ValueFloat { value: melanin } },
            ShaderNode { id: "red".into(), kind: K::ValueFloat { value: redness } },
            ShaderNode { id: "rl".into(), kind: K::ValueFloat { value: rough } },
            ShaderNode { id: "rr".into(), kind: K::ValueFloat { value: rad_rough } },
            ShaderNode { id: "co".into(), kind: K::ValueFloat { value: coat } },
            ShaderNode { id: "io".into(), kind: K::ValueFloat { value: ior } },
            ShaderNode { id: "of".into(), kind: K::ValueFloat { value: offset } },
            ShaderNode { id: "h".into(), kind: K::BsdfHair { offset } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "h".into(), to_socket: "Color".into() },
            ShaderLink { from: "pa".into(), to: "h".into(), to_socket: "Parametrization".into() },
            ShaderLink { from: "mel".into(), to: "h".into(), to_socket: "Melanin".into() },
            ShaderLink { from: "red".into(), to: "h".into(), to_socket: "Melanin Redness".into() },
            ShaderLink { from: "rl".into(), to: "h".into(), to_socket: "Roughness".into() },
            ShaderLink { from: "rr".into(), to: "h".into(), to_socket: "Radial Roughness".into() },
            ShaderLink { from: "co".into(), to: "h".into(), to_socket: "Coat".into() },
            ShaderLink { from: "io".into(), to: "h".into(), to_socket: "IOR".into() },
            ShaderLink { from: "of".into(), to: "h".into(), to_socket: "Offset".into() },
        ],
        output_node: Some("h".into()), ..Default::default()
    };
    let cfg = GpuPathTraceConfig {
        width: 32, height: 32, samples_per_pixel: 2048, max_bounces: 4, seed: 198,
        cam_pos: [0.0, -4.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 28.0,
        aperture: 0.0, focus_dist: 4.0, sun_dir, sun_intensity: sun_energy,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let out = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[None], lights, env).unwrap();
    avg4x4(&out.color, 32, 32)
}

fn main() {
    let env_black = vec![[0.0f32; 3]; 32];
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &env_black, strength: 0.0 };
    let env_rgb = vec![[0.35f32, 0.42, 0.52]; 32];
    let env_s = GpuEnvMap { width: 8, height: 4, rgb: &env_rgb, strength: 1.0 };

    // 0: COLOR parametrization, Sun direct reflection (rough=0.3, radial=0.3, coat=0.0, IOR=1.55, offset=2 deg)
    let c0 = render_case(0.0, [0.7, 0.35, 0.15], 0.0, 0.0, 0.3, 0.3, 0.0, 1.55, 0.034906585, &[], Some(&env_b), [0.0, -1.0, 0.0], 3.0);
    // 1: MELANIN parametrization, HDRI sky + Coat=0.5 (tests importance sampling + melanin concentration + coat lobe!)
    let c1 = render_case(1.0, [1.0, 1.0, 1.0], 0.65, 0.85, 0.35, 0.4, 0.5, 1.55, 0.034906585, &[], Some(&env_s), [0.0, -1.0, 0.0], 0.0);
    // 2: ABSORPTION parametrization, Point light + backlit transmission (sun behind hair, x=+0.3 tests cuticle tilt!)
    let pt = [GpuLight::Point { pos: [0.3, 2.0, 0.0], color: [1.0, 0.9, 0.8], energy: 60.0 }];
    let c2 = render_case(2.0, [0.25, 0.65, 1.4], 0.0, 0.0, 0.25, 0.3, 0.0, 1.55, 0.034906585, &pt, Some(&env_b), [0.0, 1.0, 0.0], 0.0);

    println!(
        "{{\"chiang_color_sun\":[{},{},{}],\"chiang_melanin_hdri_coat\":[{},{},{}],\"chiang_absorption_backlit_point\":[{},{},{}]}}",
        c0[0], c0[1], c0[2], c1[0], c1[1], c1[2], c2[0], c2[1], c2[2]
    );
}

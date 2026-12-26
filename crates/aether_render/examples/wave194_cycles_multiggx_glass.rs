use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject,
};

fn slab(y0: f64, y1: f64) -> Mesh {
    let m = Mesh::create_box("Slab", [8.0, y1 - y0, 8.0]);
    m.transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(0.0, (y0 + y1) * 0.5, 0.0)))
}

fn plane(y: f64) -> Mesh {
    Mesh::new(
        "P",
        vec![[-20.0, y, -20.0], [20.0, y, -20.0], [20.0, y, 20.0], [-20.0, y, 20.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn center4x4(px: &[[f32; 3]]) -> [f32; 3] {
    let mut s = [0.0f32; 3];
    for y in 6..10usize {
        for x in 6..10usize {
            let c = px[y * 16 + x];
            s[0] += c[0];
            s[1] += c[1];
            s[2] += c[2];
        }
    }
    [s[0] / 16.0, s[1] / 16.0, s[2] / 16.0]
}

fn main() {
    let env_rgb = vec![[0.6f32, 0.75, 1.0]; 32];
    let env = GpuEnvMap { width: 8, height: 4, rgb: &env_rgb, strength: 1.0 };
    let sl = slab(0.0, 1.0);
    let pl = plane(0.0);
    let o_sl = GpuPathTraceObject { mesh: &sl, albedo: [1.0; 3], roughness: 0.7, metallic: 0.0, emission: 0.0 };
    let o_pl = GpuPathTraceObject { mesh: &pl, albedo: [1.0; 3], roughness: 0.7, metallic: 0.0, emission: 0.0 };
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 4096, max_bounces: 12, seed: 194,
        cam_pos: [0.0, -4.0, 0.0], cam_target: [0.0, 0.5, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 4.5, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };

    // 1) Frosted Principled glass slab (roughness = 0.7, IOR = 1.5)
    let t1 = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.9, 0.85, 0.95] } },
            ShaderNode { id: "tw".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "io".into(), kind: K::ValueFloat { value: 1.5 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.7, metallic: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "tw".into(), to: "p".into(), to_socket: "Transmission Weight".into() },
            ShaderLink { from: "io".into(), to: "p".into(), to_socket: "IOR".into() },
        ],
        output_node: Some("p".into()), ..Default::default()
    };
    let c1 = center4x4(&render_gpu_shader_trees_hdr_env(&[o_sl.clone()], &cfg, None, &[t1], &[None], &[], Some(&env)).unwrap().color);

    // 2) Frosted BsdfGlass slab (roughness = 0.75, tinted [0.7, 0.9, 0.8], IOR = 1.5)
    let t2 = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.7, 0.9, 0.8] } },
            ShaderNode { id: "g".into(), kind: K::BsdfGlass { ior: 1.5, roughness: 0.75 } },
        ],
        links: vec![ShaderLink { from: "c".into(), to: "g".into(), to_socket: "Color".into() }],
        output_node: Some("g".into()), ..Default::default()
    };
    let c2 = center4x4(&render_gpu_shader_trees_hdr_env(&[o_sl], &cfg, None, &[t2], &[None], &[], Some(&env)).unwrap().color);

    // 3) Frosted Thin Wall Glass (roughness = 0.7, [0.85, 0.9, 0.95], IOR = 1.5)
    let cfg3 = GpuPathTraceConfig { cam_target: [0.0, 0.0, 0.0], focus_dist: 4.0, ..cfg };
    let t3 = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.85, 0.9, 0.95] } },
            ShaderNode { id: "tw".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "io".into(), kind: K::ValueFloat { value: 1.5 } },
            ShaderNode { id: "th".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.7, metallic: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "tw".into(), to: "p".into(), to_socket: "Transmission Weight".into() },
            ShaderLink { from: "io".into(), to: "p".into(), to_socket: "IOR".into() },
            ShaderLink { from: "th".into(), to: "p".into(), to_socket: "Thin Wall".into() },
        ],
        output_node: Some("p".into()), ..Default::default()
    };
    let c3 = center4x4(&render_gpu_shader_trees_hdr_env(&[o_pl], &cfg3, None, &[t3], &[None], &[], Some(&env)).unwrap().color);

    println!(
        "{{\"frosted_principled_07\":[{},{},{}],\"frosted_bsdf_glass_075\":[{},{},{}],\"frosted_thin_wall_07\":[{},{},{}]}}",
        c1[0], c1[1], c1[2], c2[0], c2[1], c2[2], c3[0], c3[1], c3[2]
    );
}

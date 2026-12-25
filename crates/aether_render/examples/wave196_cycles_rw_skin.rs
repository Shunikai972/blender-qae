use aether_geometry::Mesh;
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject,
};

fn skin_tree(ior: f32, scale: f32, radius: [f32; 3], col: [f32; 3]) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: col } },
            ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "sr".into(), kind: K::ValueFloat { value: scale } },
            ShaderNode { id: "sd".into(), kind: K::RgbConstant { rgb: radius } },
            ShaderNode { id: "si".into(), kind: K::ValueFloat { value: 0.0 } },
            ShaderNode { id: "io".into(), kind: K::ValueFloat { value: ior } },
            ShaderNode { id: "sk".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.5, metallic: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "sw".into(), to: "p".into(), to_socket: "Subsurface Weight".into() },
            ShaderLink { from: "sr".into(), to: "p".into(), to_socket: "Subsurface Scale".into() },
            ShaderLink { from: "sd".into(), to: "p".into(), to_socket: "Subsurface Radius".into() },
            ShaderLink { from: "si".into(), to: "p".into(), to_socket: "Specular IOR Level".into() },
            ShaderLink { from: "io".into(), to: "p".into(), to_socket: "Subsurface IOR".into() },
            ShaderLink { from: "sk".into(), to: "p".into(), to_socket: "Subsurface Skin".into() },
        ],
        output_node: Some("p".into()),
        ..Default::default()
    }
}

fn main() {
    let thick = Mesh::create_box("Thick", [4.0, 2.0, 4.0])
        .transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(0.0, 1.0, 0.0)));
    let thin = Mesh::create_box("Thin", [4.0, 0.25, 4.0])
        .transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(0.0, 0.125, 0.0)));
    let o_tk = GpuPathTraceObject { mesh: &thick, albedo: [1.0; 3], roughness: 0.5, metallic: 0.0, emission: 0.0 };
    let o_tn = GpuPathTraceObject { mesh: &thin, albedo: [1.0; 3], roughness: 0.5, metallic: 0.0, emission: 0.0 };
    let cfg_front = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 2048, max_bounces: 2, seed: 196,
        cam_pos: [0.0, -4.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 3.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let cfg_back = GpuPathTraceConfig { sun_dir: [0.0, 1.0, 0.0], ..cfg_front };
    let avg = |img: &[[f32; 3]]| -> [f32; 3] {
        let mut a = [0.0f32; 3];
        for ry in 6..10 { for rx in 6..10 { let p = img[ry * 16 + rx]; for c in 0..3 { a[c] += p[c]; } } }
        [a[0] / 16.0, a[1] / 16.0, a[2] / 16.0]
    };
    let c_ior14 = avg(&render_gpu_shader_trees_hdr_black_world(
        &[o_tk.clone()], &cfg_front, None, &[skin_tree(1.4, 0.05, [1.0, 0.2, 0.1], [0.85, 0.55, 0.4])], &[None],
    ).unwrap().color);
    let c_ior18 = avg(&render_gpu_shader_trees_hdr_black_world(
        &[o_tk], &cfg_front, None, &[skin_tree(1.8, 0.05, [1.0, 0.2, 0.1], [0.85, 0.55, 0.4])], &[None],
    ).unwrap().color);
    let c_back = avg(&render_gpu_shader_trees_hdr_black_world(
        &[o_tn], &cfg_back, None, &[skin_tree(1.4, 0.15, [1.0, 0.5, 0.25], [0.9, 0.6, 0.4])], &[None],
    ).unwrap().color);
    println!(
        "{{\"rw_skin_ior14\":[{},{},{}],\"rw_skin_ior18\":[{},{},{}],\"rw_skin_backlit\":[{},{},{}]}}",
        c_ior14[0], c_ior14[1], c_ior14[2], c_ior18[0], c_ior18[1], c_ior18[2], c_back[0], c_back[1], c_back[2]
    );
}

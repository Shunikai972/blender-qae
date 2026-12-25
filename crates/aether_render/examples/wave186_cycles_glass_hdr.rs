use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject,
};

fn slab(y0: f64, y1: f64) -> Mesh {
    // Closed outward-normal slab [-4,4] x [y0,y1] x [-4,4]
    let m = Mesh::create_box("Slab", [8.0, y1 - y0, 8.0]);
    m.transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(0.0, (y0 + y1) * 0.5, 0.0)))
}

fn plane(y: f64) -> Mesh {
    Mesh::new(
        "Bg",
        vec![[-20.0, y, -20.0], [20.0, y, -20.0], [20.0, y, 20.0], [-20.0, y, 20.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn principled_tree(color: [f32; 3], rough: f32, metal: f32, trans: f32, ior: f32, sheen: f32, coat: f32, coat_r: f32) -> ShaderNodeTree {
    let mut nodes = vec![
        ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: color } },
        ShaderNode { id: "tw".into(), kind: K::ValueFloat { value: trans } },
        ShaderNode { id: "io".into(), kind: K::ValueFloat { value: ior } },
        ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: sheen } },
        ShaderNode { id: "cw".into(), kind: K::ValueFloat { value: coat } },
        ShaderNode { id: "cr".into(), kind: K::ValueFloat { value: coat_r } },
        ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: rough, metallic: metal, emission_strength: 0.0 } },
    ];
    let links = vec![
        ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
        ShaderLink { from: "tw".into(), to: "p".into(), to_socket: "Transmission Weight".into() },
        ShaderLink { from: "io".into(), to: "p".into(), to_socket: "IOR".into() },
        ShaderLink { from: "sw".into(), to: "p".into(), to_socket: "Sheen Weight".into() },
        ShaderLink { from: "cw".into(), to: "p".into(), to_socket: "Coat Weight".into() },
        ShaderLink { from: "cr".into(), to: "p".into(), to_socket: "Coat Roughness".into() },
    ];
    let _ = &mut nodes;
    ShaderNodeTree { nodes, links, output_node: Some("p".into()), ..Default::default() }
}

fn main() {
    // Simple uniform bright sky HDRI: [0.6, 0.75, 1.0] everywhere (bottom-up row 0 = -Z).
    let ew = 8u32;
    let eh = 4u32;
    let env_rgb = vec![[0.6f32, 0.75, 1.0]; (ew * eh) as usize];
    let env = GpuEnvMap { width: ew, height: eh, rgb: &env_rgb, strength: 1.0 };

    let sl = slab(0.0, 1.0);
    let bg = plane(3.0);
    let t_bg = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [2.0, 1.8, 1.6], strength: 1.0 } }],
        links: vec![], output_node: Some("e".into()), ..Default::default()
    };
    let o_bg = GpuPathTraceObject { mesh: &bg, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let o_sl = GpuPathTraceObject { mesh: &sl, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };

    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 2048, max_bounces: 8, seed: 186,
        cam_pos: [0.0, -4.0, 0.0], cam_target: [0.0, 0.5, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 4.5, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };

    // 1) Tinted Principled glass slab over emissive backdrop (no sun, pure HDRI + backdrop)
    let t1 = principled_tree([0.6, 0.9, 0.7], 0.0, 0.0, 1.0, 1.5, 0.0, 0.0, 0.03);
    let c1 = render_gpu_shader_trees_hdr_env(&[o_sl.clone(), o_bg.clone()], &cfg, None, &[t1, t_bg.clone()], &[None, None], &[], Some(&env)).unwrap().color[8 * 16 + 8];

    // 2) Rough Principled glass slab under uniform HDRI (no backdrop)
    let t2 = principled_tree([0.9, 0.85, 0.95], 0.25, 0.0, 1.0, 1.5, 0.0, 0.0, 0.03);
    let c2 = render_gpu_shader_trees_hdr_env(&[o_sl.clone()], &cfg, None, &[t2], &[None], &[], Some(&env)).unwrap().color[8 * 16 + 8];

    // 3) Smooth ShaderNodeBsdfGlass slab over emissive backdrop
    let t3 = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.95, 1.0] } },
            ShaderNode { id: "g".into(), kind: K::BsdfGlass { ior: 1.5, roughness: 0.0 } },
        ],
        links: vec![ShaderLink { from: "c".into(), to: "g".into(), to_socket: "Color".into() }],
        output_node: Some("g".into()), ..Default::default()
    };
    let c3 = render_gpu_shader_trees_hdr_env(&[o_sl.clone(), o_bg], &cfg, None, &[t3, t_bg], &[None, None], &[], Some(&env)).unwrap().color[8 * 16 + 8];

    // 4) Principled Sheen + Coat under sun + uniform HDRI
    let cfg4 = GpuPathTraceConfig {
        sun_dir: [0.0, -0.5, 0.8660254], sun_intensity: 2.5, ..cfg
    };
    let t4 = principled_tree([0.3, 0.4, 0.8], 0.4, 0.0, 0.0, 1.5, 0.8, 0.6, 0.1);
    let c4 = render_gpu_shader_trees_hdr_env(&[o_sl], &cfg4, None, &[t4], &[None], &[], Some(&env)).unwrap().color[8 * 16 + 8];

    println!(
        "{{\"principled_glass_slab_tinted\":[{},{},{}],\"principled_rough_glass_hdri\":[{},{},{}],\"bsdf_glass_smooth\":[{},{},{}],\"principled_sheen_coat_hdri\":[{},{},{}]}}",
        c1[0], c1[1], c1[2], c2[0], c2[1], c2[2], c3[0], c3[1], c3[2], c4[0], c4[1], c4[2]
    );
}

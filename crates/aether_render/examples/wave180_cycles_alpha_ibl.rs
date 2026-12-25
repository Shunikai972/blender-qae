use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_black_world, render_gpu_shader_trees_hdr_env, GpuEnvMap,
    GpuPathTraceConfig, GpuPathTraceObject,
};

fn plane_at(y: f64, half: f64) -> Mesh {
    Mesh::new(
        "P",
        vec![[-half, y, -half], [half, y, -half], [half, y, half], [-half, y, half]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn cube_mesh() -> Mesh {
    Mesh::new(
        "C",
        vec![
            [-2.0, 2.0, -2.0], [2.0, 2.0, -2.0], [2.0, 6.0, -2.0], [-2.0, 6.0, -2.0],
            [-2.0, 2.0, 2.0], [2.0, 2.0, 2.0], [2.0, 6.0, 2.0], [-2.0, 6.0, 2.0],
        ],
        vec![
            Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false },
            Face { vertices: vec![4, 5, 6, 7], material_index: 0, smooth: false },
            Face { vertices: vec![0, 1, 5, 4], material_index: 0, smooth: false },
            Face { vertices: vec![1, 2, 6, 5], material_index: 0, smooth: false },
            Face { vertices: vec![2, 3, 7, 6], material_index: 0, smooth: false },
            Face { vertices: vec![3, 0, 4, 7], material_index: 0, smooth: false },
        ],
    )
}

fn env_4x2() -> Vec<[f32; 3]> {
    vec![
        [0.4, 0.2, 0.1], [0.1, 0.8, 0.2], [0.9, 0.1, 0.1], [0.2, 0.2, 0.9],
        [0.8, 0.6, 0.2], [0.2, 1.2, 0.6], [1.6, 0.3, 0.2], [0.3, 0.5, 1.4],
    ]
}

fn main() {
    // 1) Secondary-bounce HDRI reflection on smooth metal plane (Metallic=1, Roughness=0)
    let p_refl = plane_at(2.0, 10.0);
    let env_rgb = env_4x2();
    let env = GpuEnvMap { width: 4, height: 2, rgb: &env_rgb, strength: 1.5 };
    let mut t_m = ShaderNodeTree::default();
    t_m.nodes.push(ShaderNode { id: "bc".into(), kind: K::RgbConstant { rgb: [0.9, 0.8, 0.7] } });
    t_m.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.0, metallic: 1.0, emission_strength: 0.0 } });
    t_m.links.push(ShaderLink { from: "bc".into(), to: "p".into(), to_socket: "Base Color".into() });
    t_m.output_node = Some("p".into());
    let cfg_env = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 64, max_bounces: 3, seed: 80,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o_m = GpuPathTraceObject { mesh: &p_refl, albedo: [1.0; 3], roughness: 0.0, metallic: 1.0, emission: 0.0 };
    let hdri_metal_refl = render_gpu_shader_trees_hdr_env(&[o_m], &cfg_env, None, &[t_m], &[None], &[], Some(&env)).unwrap().color[8 * 16 + 8];

    // 2) Subsurface IOR = 1.8 (different from IOR = 1.4) on RANDOM_WALK SSS cube
    let cube = cube_mesh();
    let mut t_s = ShaderNodeTree::default();
    t_s.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.35, 0.25] } });
    t_s.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
    t_s.nodes.push(ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: 1.0 } });
    t_s.nodes.push(ShaderNode { id: "sc".into(), kind: K::ValueFloat { value: 0.2 } });
    t_s.nodes.push(ShaderNode { id: "ior".into(), kind: K::ValueFloat { value: 1.4 } });
    t_s.nodes.push(ShaderNode { id: "sior".into(), kind: K::ValueFloat { value: 1.8 } });
    t_s.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
    for (f, s) in [("c", "Base Color"), ("sp", "Specular IOR Level"), ("sw", "Subsurface Weight"), ("sc", "Subsurface Scale"), ("ior", "IOR"), ("sior", "Subsurface IOR")] {
        t_s.links.push(ShaderLink { from: f.into(), to: "p".into(), to_socket: s.into() });
    }
    t_s.output_node = Some("p".into());
    let cfg_sun = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 512, max_bounces: 3, seed: 80,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: std::f32::consts::PI,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o_s = GpuPathTraceObject { mesh: &cube, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let sss_ior_18 = render_gpu_shader_trees_hdr_black_world(&[o_s], &cfg_sun, None, &[t_s], &[None]).unwrap().color[8 * 16 + 8];

    // 3) Principled Alpha = 0.4 shadow casting onto matte floor behind it (camera behind blocker at y=-6, floor at y=4, blocker at y=1)
    let p_floor = plane_at(4.0, 10.0);
    let p_occ = plane_at(1.0, 5.0);
    let mut t_f = ShaderNodeTree::default();
    t_f.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.8, 0.8] } });
    t_f.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
    t_f.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
    t_f.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
    t_f.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
    t_f.output_node = Some("p".into());
    let mut t_a = ShaderNodeTree::default();
    t_a.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.0, 0.0, 0.0] } });
    t_a.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
    t_a.nodes.push(ShaderNode { id: "al".into(), kind: K::ValueFloat { value: 0.4 } });
    t_a.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
    for (f, s) in [("c", "Base Color"), ("sp", "Specular IOR Level"), ("al", "Alpha")] {
        t_a.links.push(ShaderLink { from: f.into(), to: "p".into(), to_socket: s.into() });
    }
    t_a.output_node = Some("p".into());
    // Camera looks at floor from y=-6, wait: camera ray must NOT hit blocker! Put blocker at z=+0..+5? Better: sun comes from +Z (0, -0.5, 0.866) and blocker sits above ray path at y=1.5, z=1.8!
    let p_occ_hi = Mesh::new(
        "Occ",
        vec![[-5.0, -3.0, 2.0], [5.0, -3.0, 2.0], [5.0, 3.0, 2.0], [-5.0, 3.0, 2.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let cfg_sh = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 256, max_bounces: 2, seed: 80,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 4.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 10.0, sun_dir: [0.0, -1.0, 1.0], sun_intensity: std::f32::consts::PI * 2.0_f32.sqrt(),
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o_f = GpuPathTraceObject { mesh: &p_floor, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let o_a = GpuPathTraceObject { mesh: &p_occ_hi, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let alpha_shadow_transmit = render_gpu_shader_trees_hdr_black_world(&[o_f.clone(), o_a], &cfg_sh, None, &[t_f.clone(), t_a], &[None, None]).unwrap().color[8 * 16 + 8];

    // 4) Colored Transparent BSDF shadow casting onto matte floor
    let mut t_tr = ShaderNodeTree::default();
    t_tr.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.2, 0.8, 0.5] } });
    t_tr.nodes.push(ShaderNode { id: "tr".into(), kind: K::BsdfTransparent });
    t_tr.links.push(ShaderLink { from: "c".into(), to: "tr".into(), to_socket: "Color".into() });
    t_tr.output_node = Some("tr".into());
    let o_tr = GpuPathTraceObject { mesh: &p_occ_hi, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let transparent_colored_shadow = render_gpu_shader_trees_hdr_black_world(&[o_f, o_tr], &cfg_sh, None, &[t_f, t_tr], &[None, None]).unwrap().color[8 * 16 + 8];
    let _ = p_occ;

    println!(
        "{{\"hdri_metal_refl\":[{},{},{}],\"sss_ior_18\":[{},{},{}],\"alpha_shadow_transmit\":[{},{},{}],\"transparent_colored_shadow\":[{},{},{}]}}",
        hdri_metal_refl[0], hdri_metal_refl[1], hdri_metal_refl[2],
        sss_ior_18[0], sss_ior_18[1], sss_ior_18[2],
        alpha_shadow_transmit[0], alpha_shadow_transmit[1], alpha_shadow_transmit[2],
        transparent_colored_shadow[0], transparent_colored_shadow[1], transparent_colored_shadow[2],
    );
}

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_black_world, render_gpu_shader_trees_hdr_env, GpuEnvMap,
    GpuPathTraceConfig, GpuPathTraceObject,
};

fn plane() -> Mesh {
    Mesh::new(
        "P",
        vec![[-10.0, 2.0, -10.0], [10.0, 2.0, -10.0], [10.0, 2.0, 10.0], [-10.0, 2.0, 10.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn env_4x2() -> Vec<[f32; 3]> {
    // 4x2 equirectangular HDRI matching Blender 5.2.2 LTS bottom-up rows (row 0 = -Z, row 1 = +Z).
    // Col 0 (-X), Col 1 (+Y), Col 2 (+X), Col 3 (-Y) under u = 0.5 - atan2(y, x)/(2*PI).
    vec![
        [0.4, 0.2, 0.1], [0.1, 0.8, 0.2], [0.9, 0.1, 0.1], [0.2, 0.2, 0.9], // row 0 (south)
        [0.8, 0.6, 0.2], [0.2, 1.2, 0.6], [1.6, 0.3, 0.2], [0.3, 0.5, 1.4], // row 1 (north)
    ]
}

fn main() {
    // 1) Direct equirectangular HDRI environment background lookup looking along +Y (u=0.25, z~0)
    let tiny = Mesh::new("T", vec![[0.0, 0.0, -50.0], [0.1, 0.0, -50.0], [0.0, 0.1, -50.0]], vec![Face { vertices: vec![0, 1, 2], material_index: 0, smooth: false }]);
    let env_rgb = env_4x2();
    let env = GpuEnvMap { width: 4, height: 2, rgb: &env_rgb, strength: 1.5 };
    let cfg_env = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 64, max_bounces: 2, seed: 78,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.6], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o_env = GpuPathTraceObject { mesh: &tiny, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let t_env = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } }],
        links: vec![],
        output_node: Some("p".into()),
        ..Default::default()
    };
    let hdri_bg = render_gpu_shader_trees_hdr_env(&[o_env], &cfg_env, None, &[t_env], &[None], &[], Some(&env)).unwrap().color[8 * 16 + 8];

    // 2) Coat Normal socket: flat plane with Coat Normal tilted 15 deg around X (reflection moves!)
    let mut t_cn = ShaderNodeTree::default();
    t_cn.nodes.push(ShaderNode { id: "bc".into(), kind: K::RgbConstant { rgb: [0.0, 0.0, 0.0] } });
    t_cn.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
    t_cn.nodes.push(ShaderNode { id: "cw".into(), kind: K::ValueFloat { value: 1.0 } });
    t_cn.nodes.push(ShaderNode { id: "cr".into(), kind: K::ValueFloat { value: 0.25 } });
    t_cn.nodes.push(ShaderNode { id: "cn".into(), kind: K::RgbConstant { rgb: [0.0, -0.9659258, 0.25881904] } });
    t_cn.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
    for (from, to_socket) in [("bc", "Base Color"), ("sp", "Specular IOR Level"), ("cw", "Coat Weight"), ("cr", "Coat Roughness"), ("cn", "Coat Normal")] {
        t_cn.links.push(ShaderLink { from: from.into(), to: "p".into(), to_socket: to_socket.into() });
    }
    t_cn.output_node = Some("p".into());
    let cfg_cn = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 256, max_bounces: 2, seed: 78,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, -0.8660254, 0.5], sun_intensity: 3.1415927,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let p_mesh = plane();
    let o_cn = GpuPathTraceObject { mesh: &p_mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let coat_normal = render_gpu_shader_trees_hdr_black_world(&[o_cn], &cfg_cn, None, &[t_cn], &[None]).unwrap().color[8 * 16 + 8];

    // 3) Tangent socket on anisotropic metal (Z-aligned tangent vs default X-aligned)
    let mut t_tg = ShaderNodeTree::default();
    t_tg.nodes.push(ShaderNode { id: "bc".into(), kind: K::RgbConstant { rgb: [0.9, 0.8, 0.7] } });
    t_tg.nodes.push(ShaderNode { id: "an".into(), kind: K::ValueFloat { value: 0.8 } });
    t_tg.nodes.push(ShaderNode { id: "tg".into(), kind: K::RgbConstant { rgb: [0.0, 0.0, 1.0] } });
    t_tg.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.4, metallic: 1.0, emission_strength: 0.0 } });
    for (from, to_socket) in [("bc", "Base Color"), ("an", "Anisotropic"), ("tg", "Tangent")] {
        t_tg.links.push(ShaderLink { from: from.into(), to: "p".into(), to_socket: to_socket.into() });
    }
    t_tg.output_node = Some("p".into());
    let cfg_tg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 256, max_bounces: 2, seed: 78,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.25, -0.9682458, 0.0], sun_intensity: 3.1415927,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o_tg = GpuPathTraceObject { mesh: &p_mesh, albedo: [1.0; 3], roughness: 0.4, metallic: 1.0, emission: 0.0 };
    let aniso_tangent = render_gpu_shader_trees_hdr_black_world(&[o_tg], &cfg_tg, None, &[t_tg], &[None]).unwrap().color[8 * 16 + 8];

    println!(
        "{{\"hdri_bg\":[{},{},{}],\"coat_normal\":[{},{},{}],\"aniso_tangent\":[{},{},{}]}}",
        hdri_bg[0], hdri_bg[1], hdri_bg[2],
        coat_normal[0], coat_normal[1], coat_normal[2],
        aniso_tangent[0], aniso_tangent[1], aniso_tangent[2],
    );
}

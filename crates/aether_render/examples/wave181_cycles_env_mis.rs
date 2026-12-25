use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject,
};

fn plane_xy() -> Mesh {
    Mesh::new(
        "Floor",
        vec![[-10.0, -10.0, 0.0], [10.0, -10.0, 0.0], [10.0, 10.0, 0.0], [-10.0, 10.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn env_hotspot_8x4() -> Vec<[f32; 3]> {
    // Bottom-up 8x4 HDRI: dim cool sky + single bright sun hotspot at upper row (y=3, x=2 -> ~+Y/+Z).
    let mut rgb = vec![[0.05f32, 0.08, 0.12]; 32];
    rgb[3 * 8 + 2] = [24.0, 18.0, 10.0];
    rgb
}

fn env_uniform_4x2() -> Vec<[f32; 3]> {
    vec![[0.6, 0.4, 0.25]; 8]
}

fn diffuse_tree(rgb: [f32; 3]) -> ShaderNodeTree {
    let mut t = ShaderNodeTree::default();
    t.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb } });
    t.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
    t.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
    t.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
    t.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
    t.output_node = Some("p".into());
    t
}

fn main() {
    let floor = plane_xy();
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 8192, max_bounces: 2, seed: 81,
        cam_pos: [0.0, -4.0, 4.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 5.6, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o_f = GpuPathTraceObject { mesh: &floor, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let t_f = diffuse_tree([0.8, 0.8, 0.8]);

    // 1) Uniform HDRI irradiance conservation (exact analytic = 0.8 * [0.6, 0.4, 0.25] = [0.48, 0.32, 0.20])
    let u_rgb = env_uniform_4x2();
    let env_u = GpuEnvMap { width: 4, height: 2, rgb: &u_rgb, strength: 1.0 };
    let env_uniform_mis = render_gpu_shader_trees_hdr_env(&[o_f.clone()], &cfg, None, &[t_f.clone()], &[None], &[], Some(&env_u)).unwrap().color[8 * 16 + 8];

    // 2) Bright HDRI hotspot MIS illumination on matte floor
    let h_rgb = env_hotspot_8x4();
    let env_h = GpuEnvMap { width: 8, height: 4, rgb: &h_rgb, strength: 1.0 };
    let env_hotspot_mis = render_gpu_shader_trees_hdr_env(&[o_f], &cfg, None, &[t_f], &[None], &[], Some(&env_h)).unwrap().color[8 * 16 + 8];

    println!(
        "{{\"env_uniform_mis\":[{},{},{}],\"env_hotspot_mis\":[{},{},{}]}}",
        env_uniform_mis[0], env_uniform_mis[1], env_uniform_mis[2],
        env_hotspot_mis[0], env_hotspot_mis[1], env_hotspot_mis[2],
    );
}

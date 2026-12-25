use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, render_gpu_shader_trees_hdr_volume_ex, GpuEnvMap, GpuLight,
    GpuPathTraceConfig, GpuPathTraceObject, GpuVolume, GpuVolumeMode, GpuVolumeOptions,
};

fn plane(y: f64) -> Mesh {
    Mesh::new(
        "P",
        vec![[-20.0, y, -20.0], [20.0, y, -20.0], [20.0, y, 20.0], [-20.0, y, 20.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn thin_glass_tree(color: [f32; 3], rough: f32, ior: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: color } },
            ShaderNode { id: "tw".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "io".into(), kind: K::ValueFloat { value: ior } },
            ShaderNode { id: "th".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: rough, metallic: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "tw".into(), to: "p".into(), to_socket: "Transmission Weight".into() },
            ShaderLink { from: "io".into(), to: "p".into(), to_socket: "IOR".into() },
            ShaderLink { from: "th".into(), to: "p".into(), to_socket: "Thin Wall".into() },
        ],
        output_node: Some("p".into()),
        ..Default::default()
    }
}

fn main() {
    let env_rgb = vec![[0.6f32, 0.75, 1.0]; 32];
    let env = GpuEnvMap { width: 8, height: 4, rgb: &env_rgb, strength: 1.0 };
    let pane = plane(0.0);
    let bg = plane(3.0);
    let t_bg = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [2.0, 1.8, 1.6], strength: 1.0 } }],
        links: vec![], output_node: Some("e".into()), ..Default::default()
    };
    let o_pane = GpuPathTraceObject { mesh: &pane, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let o_bg = GpuPathTraceObject { mesh: &bg, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 2048, max_bounces: 6, seed: 188,
        cam_pos: [0.0, -4.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let tg_s = render_gpu_shader_trees_hdr_env(
        &[o_pane.clone(), o_bg.clone()], &cfg, None,
        &[thin_glass_tree([0.6, 0.9, 0.7], 0.0, 1.5), t_bg.clone()], &[None, None], &[], Some(&env),
    ).unwrap().color[8 * 16 + 8];
    let tg_r = render_gpu_shader_trees_hdr_env(
        &[o_pane.clone()], &cfg, None,
        &[thin_glass_tree([0.85, 0.9, 0.95], 0.3, 1.5)], &[None], &[], Some(&env),
    ).unwrap().color[8 * 16 + 8];

    // Volume lit by analytic SPOT and normalized AREA rect lights
    let dens = vec![0.5f32; 8];
    let vol = GpuVolume {
        dims: [2, 2, 2], bmin: [-2.0, 0.0, -2.0], bmax: [2.0, 4.0, 2.0],
        density_scale: 1.0, scatter_color: [0.9, 0.8, 0.7], densities: &dens,
    };
    let far = plane(50.0);
    let o_far = GpuPathTraceObject { mesh: &far, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let t_blk = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [0.0; 3], strength: 0.0 } }],
        links: vec![], output_node: Some("e".into()), ..Default::default()
    };
    let cfg_v = GpuPathTraceConfig {
        cam_target: [0.0, 2.0, 0.0], focus_dist: 8.0, cam_pos: [0.0, -6.0, 0.0], samples_per_pixel: 1024, ..cfg
    };
    let spot = [GpuLight::Spot {
        pos: [0.0, 2.0, 4.0], dir: [0.0, 0.0, -1.0], color: [1.0, 0.9, 0.7],
        energy: 400.0, spot_size: 1.2, spot_blend: 0.5,
    }];
    let v_sp = render_gpu_shader_trees_hdr_volume_ex(
        &[o_far.clone()], &cfg_v, Some(&vol),
        GpuVolumeOptions { anisotropy: 0.25, mode: GpuVolumeMode::Scatter, volume_bounces: 0 },
        &[t_blk.clone()], &[None], &spot, None, true,
    ).unwrap().color[8 * 16 + 8];

    let area = [GpuLight::AreaRect {
        pos: [0.0, 2.0, 4.0], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, -1.0, 0.0],
        size_x: 2.0, size_y: 2.0, color: [0.8, 0.9, 1.0], energy: 400.0,
    }];
    let v_ar = render_gpu_shader_trees_hdr_volume_ex(
        &[o_far], &cfg_v, Some(&vol),
        GpuVolumeOptions { anisotropy: 0.0, mode: GpuVolumeMode::Scatter, volume_bounces: 0 },
        &[t_blk], &[None], &area, None, true,
    ).unwrap().color[8 * 16 + 8];

    println!(
        "{{\"thin_glass_smooth\":[{},{},{}],\"thin_glass_rough\":[{},{},{}],\"vol_spot_light\":[{},{},{}],\"vol_area_light\":[{},{},{}]}}",
        tg_s[0], tg_s[1], tg_s[2], tg_r[0], tg_r[1], tg_r[2], v_sp[0], v_sp[1], v_sp[2], v_ar[0], v_ar[1], v_ar[2]
    );
}

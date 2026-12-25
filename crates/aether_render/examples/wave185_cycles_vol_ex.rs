use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_volume_ex, GpuLight, GpuPathTraceConfig, GpuPathTraceObject,
    GpuVolume, GpuVolumeMode, GpuVolumeOptions,
};

fn plane(y: f64) -> Mesh {
    Mesh::new(
        "P",
        vec![[-10.0, y, -10.0], [10.0, y, -10.0], [10.0, y, 10.0], [-10.0, y, 10.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn main() {
    let dens = vec![0.5f32; 8];
    let vol_sc = GpuVolume {
        dims: [2, 2, 2], bmin: [-2.0, 0.0, -2.0], bmax: [2.0, 4.0, 2.0],
        density_scale: 1.0, scatter_color: [0.9, 0.7, 0.5], densities: &dens,
    };
    let vol_ab = GpuVolume {
        dims: [2, 2, 2], bmin: [-2.0, 0.0, -2.0], bmax: [2.0, 4.0, 2.0],
        density_scale: 1.0, scatter_color: [0.8, 0.4, 0.2], densities: &dens,
    };
    let sun_w = 4.0 * std::f32::consts::PI;
    let far = plane(50.0);
    let o_far = GpuPathTraceObject { mesh: &far, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let t_blk = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [0.0; 3], strength: 0.0 } }],
        links: vec![], output_node: Some("e".into()), ..Default::default()
    };
    let cfg_aniso = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 512, max_bounces: 2, seed: 185,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, 1.0, 0.25], sun_intensity: sun_w,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let fwd = render_gpu_shader_trees_hdr_volume_ex(
        &[o_far.clone()], &cfg_aniso, Some(&vol_sc),
        GpuVolumeOptions { anisotropy: 0.6, mode: GpuVolumeMode::Scatter, volume_bounces: 0 },
        &[t_blk.clone()], &[None], &[], None, true,
    ).unwrap().color[8 * 16 + 8];
    let back = render_gpu_shader_trees_hdr_volume_ex(
        &[o_far.clone()], &cfg_aniso, Some(&vol_sc),
        GpuVolumeOptions { anisotropy: -0.5, mode: GpuVolumeMode::Scatter, volume_bounces: 0 },
        &[t_blk.clone()], &[None], &[], None, true,
    ).unwrap().color[8 * 16 + 8];

    let bg_p = plane(5.0);
    let o_bg = GpuPathTraceObject { mesh: &bg_p, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let t_bg = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [2.0, 2.0, 2.0], strength: 1.0 } }],
        links: vec![], output_node: Some("e".into()), ..Default::default()
    };
    let abs_bg = render_gpu_shader_trees_hdr_volume_ex(
        &[o_bg], &cfg_aniso, Some(&vol_ab),
        GpuVolumeOptions { anisotropy: 0.0, mode: GpuVolumeMode::Absorption, volume_bounces: 0 },
        &[t_bg], &[None], &[], None, true,
    ).unwrap().color[8 * 16 + 8];

    let cfg_pt = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 1024, max_bounces: 2, seed: 185,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let lights = [GpuLight::Point { pos: [1.5, 2.0, 2.5], color: [1.0, 0.9, 0.8], energy: 200.0 }];
    let pt = render_gpu_shader_trees_hdr_volume_ex(
        &[o_far], &cfg_pt, Some(&vol_sc),
        GpuVolumeOptions { anisotropy: 0.35, mode: GpuVolumeMode::Scatter, volume_bounces: 0 },
        &[t_blk], &[None], &lights, None, true,
    ).unwrap().color[8 * 16 + 8];

    println!(
        "{{\"vol_aniso_fwd\":[{},{},{}],\"vol_aniso_back\":[{},{},{}],\"vol_absorption_bg\":[{},{},{}],\"vol_point_light\":[{},{},{}]}}",
        fwd[0], fwd[1], fwd[2], back[0], back[1], back[2], abs_bg[0], abs_bg[1], abs_bg[2], pt[0], pt[1], pt[2]
    );
}

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_volume_ex, GpuPathTraceConfig, GpuPathTraceObject, GpuVolume,
    GpuVolumeMode, GpuVolumeOptions,
};

fn far_plane() -> Mesh {
    Mesh::new(
        "Far",
        vec![[-10.0, 50.0, -10.0], [10.0, 50.0, -10.0], [10.0, 50.0, 10.0], [-10.0, 50.0, 10.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn main() {
    let dens = vec![0.6f32; 8];
    let vol = GpuVolume {
        dims: [2, 2, 2], bmin: [-2.0, 0.0, -2.0], bmax: [2.0, 4.0, 2.0],
        density_scale: 1.0, scatter_color: [0.95, 0.9, 0.85], densities: &dens,
    };
    let far = far_plane();
    let o_far = GpuPathTraceObject { mesh: &far, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let t_blk = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [0.0; 3], strength: 0.0 } }],
        links: vec![], output_node: Some("e".into()), ..Default::default()
    };
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 2048, max_bounces: 6, seed: 187,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 4.0 * std::f32::consts::PI,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let b0 = render_gpu_shader_trees_hdr_volume_ex(
        &[o_far.clone()], &cfg, Some(&vol),
        GpuVolumeOptions { anisotropy: 0.3, mode: GpuVolumeMode::Scatter, volume_bounces: 0 },
        &[t_blk.clone()], &[None], &[], None, true,
    ).unwrap().color[8 * 16 + 8];
    let b1 = render_gpu_shader_trees_hdr_volume_ex(
        &[o_far.clone()], &cfg, Some(&vol),
        GpuVolumeOptions { anisotropy: 0.3, mode: GpuVolumeMode::Scatter, volume_bounces: 1 },
        &[t_blk.clone()], &[None], &[], None, true,
    ).unwrap().color[8 * 16 + 8];
    let b2 = render_gpu_shader_trees_hdr_volume_ex(
        &[o_far], &cfg, Some(&vol),
        GpuVolumeOptions { anisotropy: 0.3, mode: GpuVolumeMode::Scatter, volume_bounces: 2 },
        &[t_blk], &[None], &[], None, true,
    ).unwrap().color[8 * 16 + 8];

    println!(
        "{{\"vol_bounces_0\":[{},{},{}],\"vol_bounces_1\":[{},{},{}],\"vol_bounces_2\":[{},{},{}]}}",
        b0[0], b0[1], b0[2], b1[0], b1[1], b1[2], b2[0], b2[1], b2[2]
    );
}

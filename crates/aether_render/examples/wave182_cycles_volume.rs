use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject, GpuVolume,
};

fn emit_plane(y: f64) -> Mesh {
    Mesh::new(
        "Bg",
        vec![[-10.0, y, -10.0], [10.0, y, -10.0], [10.0, y, 10.0], [-10.0, y, 10.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn mirror_plane(y: f64) -> Mesh {
    Mesh::new(
        "Mir",
        vec![[-10.0, y, -10.0], [10.0, y, -10.0], [10.0, y, 10.0], [-10.0, y, 10.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn main() {
    let dens = vec![0.5f32; 8];
    let vol = GpuVolume {
        dims: [2, 2, 2], bmin: [-2.0, 0.0, -2.0], bmax: [2.0, 4.0, 2.0],
        density_scale: 1.0, scatter_color: [0.9, 0.7, 0.5], densities: &dens,
    };
    let sun_w = 4.0 * std::f32::consts::PI;
    // 1) Pure single-scattered volume lit by directional sun from +Z (black background)
    let far = emit_plane(50.0);
    let o_far = GpuPathTraceObject { mesh: &far, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let t_blk = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [0.0; 3], strength: 0.0 } }],
        links: vec![], output_node: Some("e".into()), ..Default::default()
    };
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 512, max_bounces: 2, seed: 82,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: sun_w,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let vol_single_scatter = render_gpu_shader_trees_hdr_black_world(&[o_far], &cfg, Some(&vol), &[t_blk], &[None]).unwrap().color[8 * 16 + 8];

    // 2) Emissive background plane [2, 2, 2] behind the volume box (extinction + in-scatter)
    let bg_p = emit_plane(5.0);
    let o_bg = GpuPathTraceObject { mesh: &bg_p, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let t_bg = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [2.0, 2.0, 2.0], strength: 1.0 } }],
        links: vec![], output_node: Some("e".into()), ..Default::default()
    };
    let vol_attenuates_bg = render_gpu_shader_trees_hdr_black_world(&[o_bg], &cfg, Some(&vol), &[t_bg], &[None]).unwrap().color[8 * 16 + 8];

    // 3) Secondary bounce: smooth mirror metal at y=6 reflecting back through the volume box!
    let mir = mirror_plane(6.0);
    let o_mir = GpuPathTraceObject { mesh: &mir, albedo: [1.0; 3], roughness: 0.0, metallic: 1.0, emission: 0.0 };
    let t_mir = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.0, metallic: 1.0, emission_strength: 0.0 } }],
        links: vec![], output_node: Some("p".into()), ..Default::default()
    };
    let cfg_m = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 512, max_bounces: 3, seed: 82,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: sun_w,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let vol_mirror_bounce = render_gpu_shader_trees_hdr_black_world(&[o_mir], &cfg_m, Some(&vol), &[t_mir], &[None]).unwrap().color[8 * 16 + 8];

    println!(
        "{{\"vol_single_scatter\":[{},{},{}],\"vol_attenuates_bg\":[{},{},{}],\"vol_mirror_bounce\":[{},{},{}]}}",
        vol_single_scatter[0], vol_single_scatter[1], vol_single_scatter[2],
        vol_attenuates_bg[0], vol_attenuates_bg[1], vol_attenuates_bg[2],
        vol_mirror_bounce[0], vol_mirror_bounce[1], vol_mirror_bounce[2],
    );
}

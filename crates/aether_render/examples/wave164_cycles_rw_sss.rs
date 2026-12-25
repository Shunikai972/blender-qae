use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject};

fn render_rw(g: f32) -> [f32; 3] {
    let cube = Mesh::new(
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
    );
    let mut tree = ShaderNodeTree::default();
    tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.3, 0.2] } });
    tree.nodes.push(ShaderNode { id: "a".into(), kind: K::ValueFloat { value: g } });
    tree.nodes.push(ShaderNode { id: "i".into(), kind: K::ValueFloat { value: 1.4 } });
    tree.nodes.push(ShaderNode { id: "s".into(), kind: K::SubsurfaceScattering { radius: 0.1 } });
    tree.links.push(ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Color".into() });
    tree.links.push(ShaderLink { from: "a".into(), to: "s".into(), to_socket: "Anisotropy".into() });
    tree.links.push(ShaderLink { from: "i".into(), to: "s".into(), to_socket: "IOR".into() });
    tree.output_node = Some("s".into());

    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 512, max_bounces: 4, seed: 47,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 3.1415927,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o = GpuPathTraceObject { mesh: &cube, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let hdr = render_gpu_shader_trees_hdr_black_world(&[o], &cfg, None, &[tree], &[None]).expect("render rw");
    hdr.color[8 * 16 + 8]
}

fn main() {
    let g0 = render_rw(0.0);
    let g5 = render_rw(0.5);
    println!("{{\"rw_g0\":[{},{},{}],\"rw_g5\":[{},{},{}]}}", g0[0], g0[1], g0[2], g5[0], g5[1], g5[2]);
}

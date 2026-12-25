use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr, GpuPathTraceConfig, GpuPathTraceObject};

fn render_center(use_vol: bool) -> [f32; 3] {
    let plane = Mesh::new(
        "BG",
        vec![[-5.0, 2.0, -5.0], [5.0, 2.0, -5.0], [5.0, 2.0, 5.0], [-5.0, 2.0, 5.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let mut bg_tree = ShaderNodeTree::default();
    bg_tree.nodes.push(ShaderNode {
        id: "em".into(),
        kind: K::Emission {
            color: if use_vol { [1.0, 1.0, 1.0] } else { [0.25, 0.5, 1.0] },
            strength: if use_vol { 1.0 } else { 2.0 },
        },
    });
    bg_tree.output_node = Some("em".into());

    let slab = Mesh::create_box("Slab", [4.0, 2.0, 4.0]);
    let mut vol_tree = ShaderNodeTree::default();
    vol_tree.nodes.push(ShaderNode {
        id: "col".into(),
        kind: K::RgbConstant { rgb: [0.2, 0.5, 0.8] },
    });
    vol_tree.nodes.push(ShaderNode {
        id: "va".into(),
        kind: K::VolumeAbsorption { density: 0.7 },
    });
    vol_tree.links.push(ShaderLink {
        from: "col".into(),
        to: "va".into(),
        to_socket: "Color".into(),
    });
    vol_tree.output_node = Some("va".into());

    let cfg = GpuPathTraceConfig {
        width: 16,
        height: 16,
        samples_per_pixel: 8,
        max_bounces: 5,
        seed: 7,
        cam_pos: [0.0, -6.0, 0.0],
        cam_target: [0.0, 0.0, 0.0],
        fov_deg: 25.0,
        aperture: 0.0,
        focus_dist: 6.0,
        sun_dir: [0.0, 0.0, 1.0],
        sun_intensity: 0.0,
        cam_pos_end: None,
        cam_target_end: None,
        fog_density: 0.0,
        fog_color: [0.0; 3],
        use_aces: false,
    };

    let bg_obj = GpuPathTraceObject { mesh: &plane, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let hdr = if use_vol {
        let slab_obj = GpuPathTraceObject { mesh: &slab, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
        render_gpu_shader_trees_hdr(&[bg_obj, slab_obj], &cfg, None, &[bg_tree, vol_tree], &[None, None]).expect("render vol")
    } else {
        render_gpu_shader_trees_hdr(&[bg_obj], &cfg, None, &[bg_tree], &[None]).expect("render em")
    };
    hdr.color[8 * 16 + 8]
}

fn main() {
    let em = render_center(false);
    let vol = render_center(true);
    println!("{{\"em_rgb\":[{},{},{}],\"vol_rgb\":[{},{},{}]}}", em[0], em[1], em[2], vol[0], vol[1], vol[2]);
}

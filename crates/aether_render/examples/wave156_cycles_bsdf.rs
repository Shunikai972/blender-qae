use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject};

fn render_case(case: &str) -> [f32; 3] {
    let plane = Mesh::new(
        "BG",
        vec![[-5.0, 2.0, -5.0], [5.0, 2.0, -5.0], [5.0, 2.0, 5.0], [-5.0, 2.0, 5.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let mut bg_tree = ShaderNodeTree::default();
    bg_tree.nodes.push(ShaderNode {
        id: "em".into(),
        kind: K::Emission { color: [1.0, 1.0, 1.0], strength: 1.0 },
    });
    bg_tree.output_node = Some("em".into());

    let slab = Mesh::create_box("Slab", [4.0, 2.0, 4.0]);
    let mut slab_tree = ShaderNodeTree::default();
    let kind = match case {
        "vol_scatter" => K::VolumeScatter { density: 0.5, anisotropy: 0.0 },
        "refraction" => K::BsdfRefraction { ior: 1.5 },
        _ => K::BsdfGlass { ior: 1.5, roughness: 0.0 },
    };
    slab_tree.nodes.push(ShaderNode { id: "s".into(), kind });
    slab_tree.output_node = Some("s".into());

    let cfg = GpuPathTraceConfig {
        width: 16,
        height: 16,
        samples_per_pixel: 64,
        max_bounces: 8,
        seed: 19,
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
    let slab_obj = GpuPathTraceObject { mesh: &slab, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let hdr = render_gpu_shader_trees_hdr_black_world(&[bg_obj, slab_obj], &cfg, None, &[bg_tree, slab_tree], &[None, None]).expect("render");
    hdr.color[8 * 16 + 8]
}

fn main() {
    let vs = render_case("vol_scatter");
    let rf = render_case("refraction");
    let gl = render_case("glass");
    println!(
        "{{\"vol_scatter\":[{},{},{}],\"refraction\":[{},{},{}],\"glass\":[{},{},{}]}}",
        vs[0], vs[1], vs[2], rf[0], rf[1], rf[2], gl[0], gl[1], gl[2]
    );
}

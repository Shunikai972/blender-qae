use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject};

fn render_case(case: &str) -> [f32; 3] {
    let plane = Mesh::new(
        "P",
        vec![[-5.0, 2.0, -5.0], [5.0, 2.0, -5.0], [5.0, 2.0, 5.0], [-5.0, 2.0, 5.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let mut tree = ShaderNodeTree::default();
    match case {
        "add_em" => {
            tree.nodes.push(ShaderNode { id: "a".into(), kind: K::Emission { color: [0.4, 0.2, 0.1], strength: 1.0 } });
            tree.nodes.push(ShaderNode { id: "b".into(), kind: K::Emission { color: [0.1, 0.5, 0.2], strength: 1.0 } });
            tree.nodes.push(ShaderNode { id: "add".into(), kind: K::AddShader });
            tree.links.push(ShaderLink { from: "a".into(), to: "add".into(), to_socket: "A".into() });
            tree.links.push(ShaderLink { from: "b".into(), to: "add".into(), to_socket: "B".into() });
            tree.output_node = Some("add".into());
        }
        "zero_em" => {
            tree.nodes.push(ShaderNode { id: "e".into(), kind: K::Emission { color: [1.0, 0.5, 0.2], strength: 0.0 } });
            tree.output_node = Some("e".into());
        }
        _ => {
            // Double-sided translucent card lit from behind by white emitter at y=4
            let em_behind = Mesh::new(
                "E",
                vec![[-6.0, 4.0, -6.0], [6.0, 4.0, -6.0], [6.0, 4.0, 6.0], [-6.0, 4.0, 6.0]],
                vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
            );
            let card = Mesh::new(
                "C",
                vec![[-2.0, 0.0, -2.0], [2.0, 0.0, -2.0], [2.0, 0.0, 2.0], [-2.0, 0.0, 2.0]],
                vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
            );
            let mut te = ShaderNodeTree::default();
            te.nodes.push(ShaderNode { id: "e".into(), kind: K::Emission { color: [1.0, 1.0, 1.0], strength: 1.0 } });
            te.output_node = Some("e".into());
            let mut tc = ShaderNodeTree::default();
            tc.nodes.push(ShaderNode { id: "t".into(), kind: K::BsdfTranslucent { color: [0.8, 0.4, 0.2] } });
            tc.output_node = Some("t".into());
            let cfg = GpuPathTraceConfig {
                width: 16, height: 16, samples_per_pixel: 64, max_bounces: 4, seed: 23,
                cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 25.0,
                aperture: 0.0, focus_dist: 6.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
                cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
            };
            let o0 = GpuPathTraceObject { mesh: &em_behind, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
            let o1 = GpuPathTraceObject { mesh: &card, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
            let hdr = render_gpu_shader_trees_hdr_black_world(&[o0, o1], &cfg, None, &[te, tc], &[None, None]).expect("render trl");
            return hdr.color[8 * 16 + 8];
        }
    }
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 256, max_bounces: 4, seed: 23,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 25.0,
        aperture: 0.0, focus_dist: 6.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o = GpuPathTraceObject { mesh: &plane, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let hdr = render_gpu_shader_trees_hdr_black_world(&[o], &cfg, None, &[tree], &[None]).expect("render");
    hdr.color[8 * 16 + 8]
}

fn main() {
    let a = render_case("add_em");
    let z = render_case("zero_em");
    let trl = render_case("translucent");
    println!(
        "{{\"add_em\":[{},{},{}],\"zero_em\":[{},{},{}],\"translucent\":[{},{},{}]}}",
        a[0], a[1], a[2], z[0], z[1], z[2], trl[0], trl[1], trl[2]
    );
}

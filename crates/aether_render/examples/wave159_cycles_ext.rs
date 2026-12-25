use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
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

    let slab = Mesh::new(
        "Card",
        vec![[-2.0, 0.0, -2.0], [2.0, 0.0, -2.0], [2.0, 0.0, 2.0], [-2.0, 0.0, 2.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let mut tree = ShaderNodeTree::default();
    match case {
        "transparent" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.25, 0.5, 0.8] } });
            tree.nodes.push(ShaderNode { id: "t".into(), kind: K::BsdfTransparent });
            tree.links.push(ShaderLink { from: "c".into(), to: "t".into(), to_socket: "Color".into() });
            tree.output_node = Some("t".into());
        }
        "mix_em_trans" => {
            tree.nodes.push(ShaderNode { id: "e".into(), kind: K::Emission { color: [1.0, 0.0, 0.0], strength: 1.0 } });
            tree.nodes.push(ShaderNode { id: "t".into(), kind: K::BsdfTransparent });
            tree.nodes.push(ShaderNode { id: "m".into(), kind: K::MixShader { factor: 0.4 } });
            tree.links.push(ShaderLink { from: "e".into(), to: "m".into(), to_socket: "A".into() });
            tree.links.push(ShaderLink { from: "t".into(), to: "m".into(), to_socket: "B".into() });
            tree.output_node = Some("m".into());
        }
        _ => {
            // Two-bounce metallic mirror reflection of the emission card at y=2 onto a metal quad at y=0?
            // Actually place camera at (0,-6,0) looking at metal card angled or straight back at emitter behind camera!
            let emitter_behind = Mesh::new(
                "Behind",
                vec![[-5.0, -8.0, -5.0], [5.0, -8.0, -5.0], [5.0, -8.0, 5.0], [-5.0, -8.0, 5.0]],
                vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
            );
            let mut e_tree = ShaderNodeTree::default();
            e_tree.nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [0.8, 0.4, 0.2], strength: 2.0 } });
            e_tree.output_node = Some("em".into());
            let mut m_tree = ShaderNodeTree::default();
            m_tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.9, 0.7, 0.5] } });
            m_tree.nodes.push(ShaderNode {
                id: "p".into(),
                kind: K::PrincipledBsdf { metallic: 1.0, roughness: 0.0, emission_strength: 0.0 },
            });
            m_tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            m_tree.output_node = Some("p".into());
            let cfg = GpuPathTraceConfig {
                width: 16, height: 16, samples_per_pixel: 32, max_bounces: 4, seed: 11,
                cam_pos: [0.0, -4.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 25.0,
                aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
                cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
            };
            let o0 = GpuPathTraceObject { mesh: &slab, albedo: [1.0; 3], roughness: 0.0, metallic: 1.0, emission: 0.0 };
            let o1 = GpuPathTraceObject { mesh: &emitter_behind, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
            let hdr = render_gpu_shader_trees_hdr_black_world(&[o0, o1], &cfg, None, &[m_tree, e_tree], &[None, None]).expect("render metal");
            return hdr.color[8 * 16 + 8];
        }
    }

    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 64, max_bounces: 4, seed: 11,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 25.0,
        aperture: 0.0, focus_dist: 6.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let bg_obj = GpuPathTraceObject { mesh: &plane, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let card_obj = GpuPathTraceObject { mesh: &slab, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let hdr = render_gpu_shader_trees_hdr_black_world(&[bg_obj, card_obj], &cfg, None, &[bg_tree, tree], &[None, None]).expect("render");
    hdr.color[8 * 16 + 8]
}

fn main() {
    let tr = render_case("transparent");
    let mx = render_case("mix_em_trans");
    let mt = render_case("metal_mirror");
    println!(
        "{{\"transparent\":[{},{},{}],\"mix_em_trans\":[{},{},{}],\"metal_mirror\":[{},{},{}]}}",
        tr[0], tr[1], tr[2], mx[0], mx[1], mx[2], mt[0], mt[1], mt[2]
    );
}

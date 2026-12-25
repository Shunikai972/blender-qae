use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject};

fn box_mesh(name: &str, hx: f64, y0: f64, y1: f64, hz: f64) -> Mesh {
    Mesh::new(
        name,
        vec![
            [-hx, y0, -hz], [hx, y0, -hz], [hx, y1, -hz], [-hx, y1, -hz],
            [-hx, y0, hz], [hx, y0, hz], [hx, y1, hz], [-hx, y1, hz],
        ],
        vec![
            Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false },
            Face { vertices: vec![4, 5, 6, 7], material_index: 0, smooth: false },
            Face { vertices: vec![0, 1, 5, 4], material_index: 0, smooth: false },
            Face { vertices: vec![1, 2, 6, 5], material_index: 0, smooth: false },
            Face { vertices: vec![2, 3, 7, 6], material_index: 0, smooth: false },
            Face { vertices: vec![3, 0, 4, 7], material_index: 0, smooth: false },
        ],
    )
}

fn render_case(case: &str) -> [f32; 3] {
    match case {
        "thin_sss_backlit" => {
            // Thin 0.15m slab backlit by sun behind (+Y).
            let slab = box_mesh("Slab", 2.0, 2.0, 2.15, 2.0);
            let mut tree = ShaderNodeTree::default();
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.3, 0.2] } });
            tree.nodes.push(ShaderNode { id: "i".into(), kind: K::ValueFloat { value: 1.4 } });
            tree.nodes.push(ShaderNode { id: "s".into(), kind: K::SubsurfaceScattering { radius: 0.1 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Color".into() });
            tree.links.push(ShaderLink { from: "i".into(), to: "s".into(), to_socket: "IOR".into() });
            tree.output_node = Some("s".into());
            let cfg = GpuPathTraceConfig {
                width: 16, height: 16, samples_per_pixel: 512, max_bounces: 4, seed: 53,
                cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
                aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, 1.0, 0.0], sun_intensity: 3.1415927,
                cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
            };
            let o = GpuPathTraceObject { mesh: &slab, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
            render_gpu_shader_trees_hdr_black_world(&[o], &cfg, None, &[tree], &[None]).unwrap().color[8 * 16 + 8]
        }
        "coat_black" => {
            // Pure black diffuse base with glossy clearcoat (Coat Weight=1.0, Coat Roughness=0.1, Coat IOR=1.5).
            let plane = Mesh::new(
                "P",
                vec![[-5.0, 2.0, -5.0], [5.0, 2.0, -5.0], [5.0, 2.0, 5.0], [-5.0, 2.0, 5.0]],
                vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
            );
            let mut tree = ShaderNodeTree::default();
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.0, 0.0, 0.0] } });
            tree.nodes.push(ShaderNode { id: "cw".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "cr".into(), kind: K::ValueFloat { value: 0.25 } });
            tree.nodes.push(ShaderNode { id: "ci".into(), kind: K::ValueFloat { value: 1.5 } });
            tree.nodes.push(ShaderNode {
                id: "p".into(),
                kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 },
            });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "cw".into(), to: "p".into(), to_socket: "Coat Weight".into() });
            tree.links.push(ShaderLink { from: "cr".into(), to: "p".into(), to_socket: "Coat Roughness".into() });
            tree.links.push(ShaderLink { from: "ci".into(), to: "p".into(), to_socket: "Coat IOR".into() });
            tree.output_node = Some("p".into());
            let cfg = GpuPathTraceConfig {
                width: 16, height: 16, samples_per_pixel: 64, max_bounces: 4, seed: 53,
                cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
                aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 3.1415927,
                cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
            };
            let o = GpuPathTraceObject { mesh: &plane, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
            render_gpu_shader_trees_hdr_black_world(&[o], &cfg, None, &[tree], &[None]).unwrap().color[8 * 16 + 8]
        }
        _ => {
            // Principled BSDF full Transmission (Weight=1.0, Roughness=0.0, IOR=1.5) over white emitter.
            let bg = Mesh::new(
                "BG",
                vec![[-5.0, 4.0, -5.0], [5.0, 4.0, -5.0], [5.0, 4.0, 5.0], [-5.0, 4.0, 5.0]],
                vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
            );
            let slab = box_mesh("Glass", 2.0, 0.0, 2.0, 2.0);
            let mut te = ShaderNodeTree::default();
            te.nodes.push(ShaderNode { id: "e".into(), kind: K::Emission { color: [1.0, 1.0, 1.0], strength: 1.0 } });
            te.output_node = Some("e".into());
            let mut tp = ShaderNodeTree::default();
            tp.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [1.0, 1.0, 1.0] } });
            tp.nodes.push(ShaderNode { id: "tw".into(), kind: K::ValueFloat { value: 1.0 } });
            tp.nodes.push(ShaderNode { id: "ior".into(), kind: K::ValueFloat { value: 1.5 } });
            tp.nodes.push(ShaderNode {
                id: "p".into(),
                kind: K::PrincipledBsdf { roughness: 0.0, metallic: 0.0, emission_strength: 0.0 },
            });
            tp.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tp.links.push(ShaderLink { from: "tw".into(), to: "p".into(), to_socket: "Transmission Weight".into() });
            tp.links.push(ShaderLink { from: "ior".into(), to: "p".into(), to_socket: "IOR".into() });
            tp.output_node = Some("p".into());
            let cfg = GpuPathTraceConfig {
                width: 16, height: 16, samples_per_pixel: 64, max_bounces: 6, seed: 53,
                cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 39.597753,
                aperture: 0.0, focus_dist: 6.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
                cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
            };
            let o0 = GpuPathTraceObject { mesh: &bg, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
            let o1 = GpuPathTraceObject { mesh: &slab, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
            render_gpu_shader_trees_hdr_black_world(&[o0, o1], &cfg, None, &[te, tp], &[None, None]).unwrap().color[8 * 16 + 8]
        }
    }
}

fn main() {
    let s = render_case("thin_sss_backlit");
    let c = render_case("coat_black");
    let t = render_case("transmission");
    println!(
        "{{\"thin_sss_backlit\":[{},{},{}],\"coat_black\":[{},{},{}],\"transmission\":[{},{},{}]}}",
        s[0], s[1], s[2], c[0], c[1], c[2], t[0], t[1], t[2]
    );
}

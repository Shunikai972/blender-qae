use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject};

fn plane() -> Mesh {
    Mesh::new(
        "P",
        vec![[-10.0, 2.0, -10.0], [10.0, 2.0, -10.0], [10.0, 2.0, 10.0], [-10.0, 2.0, 10.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn cube_mesh() -> Mesh {
    Mesh::new(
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
    )
}

fn render_case(case: &str) -> [f32; 3] {
    let mut tree = ShaderNodeTree::default();
    let mesh = match case {
        "thinfilm_dielectric_450nm" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.0, 0.0, 0.0] } });
            tree.nodes.push(ShaderNode { id: "tft".into(), kind: K::ValueFloat { value: 450.0 } });
            tree.nodes.push(ShaderNode { id: "tfi".into(), kind: K::ValueFloat { value: 1.33 } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.25, metallic: 0.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "tft".into(), to: "p".into(), to_socket: "Thin Film Thickness".into() });
            tree.links.push(ShaderLink { from: "tfi".into(), to: "p".into(), to_socket: "Thin Film IOR".into() });
            tree.output_node = Some("p".into());
            plane()
        }
        "thinfilm_metal_300nm" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.6, 0.2] } });
            tree.nodes.push(ShaderNode { id: "tft".into(), kind: K::ValueFloat { value: 300.0 } });
            tree.nodes.push(ShaderNode { id: "tfi".into(), kind: K::ValueFloat { value: 1.5 } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.25, metallic: 1.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "tft".into(), to: "p".into(), to_socket: "Thin Film Thickness".into() });
            tree.links.push(ShaderLink { from: "tfi".into(), to: "p".into(), to_socket: "Thin Film IOR".into() });
            tree.output_node = Some("p".into());
            plane()
        }
        _ => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.6, 0.5] } });
            tree.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            tree.nodes.push(ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "sc".into(), kind: K::ValueFloat { value: 0.2 } });
            tree.nodes.push(ShaderNode { id: "sr".into(), kind: K::RgbConstant { rgb: [1.0, 0.2, 0.1] } });
            tree.nodes.push(ShaderNode { id: "ior".into(), kind: K::ValueFloat { value: 1.4 } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tree.links.push(ShaderLink { from: "sw".into(), to: "p".into(), to_socket: "Subsurface Weight".into() });
            tree.links.push(ShaderLink { from: "sc".into(), to: "p".into(), to_socket: "Subsurface Scale".into() });
            tree.links.push(ShaderLink { from: "sr".into(), to: "p".into(), to_socket: "Subsurface Radius".into() });
            tree.links.push(ShaderLink { from: "ior".into(), to: "p".into(), to_socket: "IOR".into() });
            tree.output_node = Some("p".into());
            cube_mesh()
        }
    };
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 512, max_bounces: 4, seed: 71,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 3.1415927,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o = GpuPathTraceObject { mesh: &mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    render_gpu_shader_trees_hdr_black_world(&[o], &cfg, None, &[tree], &[None]).unwrap().color[8 * 16 + 8]
}

fn main() {
    let a = render_case("thinfilm_dielectric_450nm");
    let b = render_case("thinfilm_metal_300nm");
    let c = render_case("sss_rgb_radius");
    println!(
        "{{\"thinfilm_dielectric_450nm\":[{},{},{}],\"thinfilm_metal_300nm\":[{},{},{}],\"sss_rgb_radius\":[{},{},{}]}}",
        a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]
    );
}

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
    let (mesh, sun_dir) = match case {
        "thin_wall_sss_backlit" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.5, 0.3] } });
            tree.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            tree.nodes.push(ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "sa".into(), kind: K::ValueFloat { value: 0.4 } });
            tree.nodes.push(ShaderNode { id: "tw".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tree.links.push(ShaderLink { from: "sw".into(), to: "p".into(), to_socket: "Subsurface Weight".into() });
            tree.links.push(ShaderLink { from: "sa".into(), to: "p".into(), to_socket: "Subsurface Anisotropy".into() });
            tree.links.push(ShaderLink { from: "tw".into(), to: "p".into(), to_socket: "Thin Wall".into() });
            tree.output_node = Some("p".into());
            (plane(), [0.0, 1.0, 0.0])
        }
        "thin_wall_sss_frontlit" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.5, 0.3] } });
            tree.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            tree.nodes.push(ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "sa".into(), kind: K::ValueFloat { value: 0.4 } });
            tree.nodes.push(ShaderNode { id: "tw".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tree.links.push(ShaderLink { from: "sw".into(), to: "p".into(), to_socket: "Subsurface Weight".into() });
            tree.links.push(ShaderLink { from: "sa".into(), to: "p".into(), to_socket: "Subsurface Anisotropy".into() });
            tree.links.push(ShaderLink { from: "tw".into(), to: "p".into(), to_socket: "Thin Wall".into() });
            tree.output_node = Some("p".into());
            (plane(), [0.0, -1.0, 0.0])
        }
        _ => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.35, 0.25] } });
            tree.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            tree.nodes.push(ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "sc".into(), kind: K::ValueFloat { value: 0.2 } });
            tree.nodes.push(ShaderNode { id: "sa".into(), kind: K::ValueFloat { value: 0.6 } });
            tree.nodes.push(ShaderNode { id: "ior".into(), kind: K::ValueFloat { value: 1.4 } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tree.links.push(ShaderLink { from: "sw".into(), to: "p".into(), to_socket: "Subsurface Weight".into() });
            tree.links.push(ShaderLink { from: "sc".into(), to: "p".into(), to_socket: "Subsurface Scale".into() });
            tree.links.push(ShaderLink { from: "sa".into(), to: "p".into(), to_socket: "Subsurface Anisotropy".into() });
            tree.links.push(ShaderLink { from: "ior".into(), to: "p".into(), to_socket: "IOR".into() });
            tree.output_node = Some("p".into());
            (cube_mesh(), [0.0, -1.0, 0.0])
        }
    };
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 512, max_bounces: 4, seed: 76,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir, sun_intensity: 3.1415927,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o = GpuPathTraceObject { mesh: &mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    render_gpu_shader_trees_hdr_black_world(&[o], &cfg, None, &[tree], &[None]).unwrap().color[8 * 16 + 8]
}

fn main() {
    let a = render_case("thin_wall_sss_backlit");
    let b = render_case("thin_wall_sss_frontlit");
    let c = render_case("rw_sss_anisotropy");
    println!(
        "{{\"thin_wall_sss_backlit\":[{},{},{}],\"thin_wall_sss_frontlit\":[{},{},{}],\"rw_sss_anisotropy\":[{},{},{}]}}",
        a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]
    );
}

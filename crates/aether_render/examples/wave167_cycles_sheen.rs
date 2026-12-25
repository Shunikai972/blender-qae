use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject};

fn tilted_plane_mesh(deg: f64) -> Mesh {
    let r = deg.to_radians();
    let (s, c) = r.sin_cos();
    let h = 12.0_f64;
    Mesh::new(
        "P",
        vec![
            [-h, 2.0 - h * c, -h * s],
            [h, 2.0 - h * c, -h * s],
            [h, 2.0 + h * c, h * s],
            [-h, 2.0 + h * c, h * s],
        ],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn render_case(case: &str) -> [f32; 3] {
    let mut tree = ShaderNodeTree::default();
    let mesh = tilted_plane_mesh(20.0);
    match case {
        "principled_sheen_grazing" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.1, 0.1, 0.1] } });
            tree.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            tree.nodes.push(ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "sr".into(), kind: K::ValueFloat { value: 0.3 } });
            tree.nodes.push(ShaderNode { id: "st".into(), kind: K::RgbConstant { rgb: [0.9, 0.4, 0.2] } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tree.links.push(ShaderLink { from: "sw".into(), to: "p".into(), to_socket: "Sheen Weight".into() });
            tree.links.push(ShaderLink { from: "sr".into(), to: "p".into(), to_socket: "Sheen Roughness".into() });
            tree.links.push(ShaderLink { from: "st".into(), to: "p".into(), to_socket: "Sheen Tint".into() });
            tree.output_node = Some("p".into());
        }
        "principled_sheen_layering" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.8, 0.8] } });
            tree.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            tree.nodes.push(ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "sr".into(), kind: K::ValueFloat { value: 0.5 } });
            tree.nodes.push(ShaderNode { id: "st".into(), kind: K::RgbConstant { rgb: [0.2, 0.6, 1.0] } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tree.links.push(ShaderLink { from: "sw".into(), to: "p".into(), to_socket: "Sheen Weight".into() });
            tree.links.push(ShaderLink { from: "sr".into(), to: "p".into(), to_socket: "Sheen Roughness".into() });
            tree.links.push(ShaderLink { from: "st".into(), to: "p".into(), to_socket: "Sheen Tint".into() });
            tree.output_node = Some("p".into());
        }
        "principled_oren_nayar_grazing" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.7, 0.5, 0.3] } });
            tree.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            tree.nodes.push(ShaderNode { id: "dr".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tree.links.push(ShaderLink { from: "dr".into(), to: "p".into(), to_socket: "Diffuse Roughness".into() });
            tree.output_node = Some("p".into());
        }
        _ => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.4, 0.2] } });
            tree.nodes.push(ShaderNode { id: "d".into(), kind: K::BsdfDiffuse { roughness: 0.8 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "d".into(), to_socket: "Color".into() });
            tree.output_node = Some("d".into());
        }
    }
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 256, max_bounces: 4, seed: 67,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 3.1415927,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o = GpuPathTraceObject { mesh: &mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    // Row 7 matches Blender's bottom-up EXR row 8 (jy = +0.5/8 in both engines).
    render_gpu_shader_trees_hdr_black_world(&[o], &cfg, None, &[tree], &[None]).unwrap().color[7 * 16 + 8]
}

fn main() {
    let a = render_case("principled_sheen_grazing");
    let b = render_case("principled_sheen_layering");
    let c = render_case("principled_oren_nayar_grazing");
    let d = render_case("bsdf_diffuse_oren_nayar");
    println!(
        "{{\"principled_sheen_grazing\":[{},{},{}],\"principled_sheen_layering\":[{},{},{}],\"principled_oren_nayar_grazing\":[{},{},{}],\"bsdf_diffuse_oren_nayar\":[{},{},{}]}}",
        a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2], d[0], d[1], d[2]
    );
}

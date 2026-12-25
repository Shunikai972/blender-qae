use aether_geometry::{Face, Mesh, UvLayer};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject};

fn tilted_uv_plane(deg: f64) -> Mesh {
    let (s, c) = deg.to_radians().sin_cos();
    let h = 12.0_f64;
    let mut m = Mesh::new(
        "P",
        vec![[-h, 2.0 - h * c, -h * s], [h, 2.0 - h * c, -h * s], [h, 2.0 + h * c, h * s], [-h, 2.0 + h * c, h * s]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    m.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
    });
    m
}

fn render_case(case: &str) -> [f32; 3] {
    let mut tree = ShaderNodeTree::default();
    let mesh = match case {
        "principled_metal_multiggx_rough08" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.9, 0.7, 0.4] } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.8, metallic: 1.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.output_node = Some("p".into());
            tilted_uv_plane(75.0)
        }
        "principled_metal_aniso_rot" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.85, 0.85, 0.85] } });
            tree.nodes.push(ShaderNode { id: "an".into(), kind: K::ValueFloat { value: 0.8 } });
            tree.nodes.push(ShaderNode { id: "ar".into(), kind: K::ValueFloat { value: 0.25 } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.45, metallic: 1.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "an".into(), to: "p".into(), to_socket: "Anisotropic".into() });
            tree.links.push(ShaderLink { from: "ar".into(), to: "p".into(), to_socket: "Anisotropic Rotation".into() });
            tree.output_node = Some("p".into());
            tilted_uv_plane(75.0)
        }
        _ => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.0, 0.0, 0.0] } });
            tree.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 1.0 } });
            tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.8, metallic: 0.0, emission_strength: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            tree.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tree.output_node = Some("p".into());
            tilted_uv_plane(75.0)
        }
    };
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 256, max_bounces: 4, seed: 72,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 3.1415927,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o = GpuPathTraceObject { mesh: &mesh, albedo: [1.0; 3], roughness: 0.8, metallic: 1.0, emission: 0.0 };
    render_gpu_shader_trees_hdr_black_world(&[o], &cfg, None, &[tree], &[None]).unwrap().color[7 * 16 + 8]
}

fn main() {
    let a = render_case("principled_metal_multiggx_rough08");
    let b = render_case("principled_metal_aniso_rot");
    let c = render_case("principled_dielectric_multiggx_rough08");
    println!(
        "{{\"principled_metal_multiggx_rough08\":[{},{},{}],\"principled_metal_aniso_rot\":[{},{},{}],\"principled_dielectric_multiggx_rough08\":[{},{},{}]}}",
        a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]
    );
}

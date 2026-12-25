use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject};

fn plane(y: f64, h: f64, deg: f64) -> Mesh {
    let (s, c) = deg.to_radians().sin_cos();
    Mesh::new(
        "P",
        vec![[-h, y - h * c, -h * s], [h, y - h * c, -h * s], [h, y + h * c, h * s], [-h, y + h * c, h * s]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn flat_plane(y: f64, h: f64) -> Mesh {
    Mesh::new(
        "F",
        vec![[-h, y, -h], [h, y, -h], [h, y, h], [-h, y, h]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn render_case(case: &str) -> [f32; 3] {
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 2048, max_bounces: 4, seed: 68,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 8.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 3.1415927,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    match case {
        "principled_alpha_blend" => {
            let bg = flat_plane(4.0, 10.0);
            let fg = flat_plane(2.0, 10.0);
            let mut tb = ShaderNodeTree::default();
            tb.nodes.push(ShaderNode { id: "e".into(), kind: K::Emission { color: [0.0, 1.0, 0.0], strength: 2.0 } });
            tb.output_node = Some("e".into());
            let mut tf = ShaderNodeTree::default();
            tf.nodes.push(ShaderNode { id: "ec".into(), kind: K::RgbConstant { rgb: [1.0, 0.0, 0.0] } });
            tf.nodes.push(ShaderNode { id: "al".into(), kind: K::ValueFloat { value: 0.4 } });
            tf.nodes.push(ShaderNode { id: "bc".into(), kind: K::RgbConstant { rgb: [0.0, 0.0, 0.0] } });
            tf.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            tf.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 1.0 } });
            tf.links.push(ShaderLink { from: "bc".into(), to: "p".into(), to_socket: "Base Color".into() });
            tf.links.push(ShaderLink { from: "ec".into(), to: "p".into(), to_socket: "Emission Color".into() });
            tf.links.push(ShaderLink { from: "al".into(), to: "p".into(), to_socket: "Alpha".into() });
            tf.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tf.output_node = Some("p".into());
            let ob = GpuPathTraceObject { mesh: &bg, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
            let of = GpuPathTraceObject { mesh: &fg, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
            let mut c_no = cfg;
            c_no.sun_intensity = 0.0;
            render_gpu_shader_trees_hdr_black_world(&[ob, of], &c_no, None, &[tb, tf], &[None, None]).unwrap().color[7 * 16 + 8]
        }
        "principled_emission_coat_tint" => {
            let fg = flat_plane(2.0, 10.0);
            let mut tf = ShaderNodeTree::default();
            tf.nodes.push(ShaderNode { id: "bc".into(), kind: K::RgbConstant { rgb: [0.0, 0.0, 0.0] } });
            tf.nodes.push(ShaderNode { id: "ec".into(), kind: K::RgbConstant { rgb: [0.4, 0.8, 1.0] } });
            tf.nodes.push(ShaderNode { id: "cw".into(), kind: K::ValueFloat { value: 1.0 } });
            tf.nodes.push(ShaderNode { id: "ct".into(), kind: K::RgbConstant { rgb: [0.8, 0.25, 0.5] } });
            tf.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            tf.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 2.0 } });
            tf.links.push(ShaderLink { from: "bc".into(), to: "p".into(), to_socket: "Base Color".into() });
            tf.links.push(ShaderLink { from: "ec".into(), to: "p".into(), to_socket: "Emission Color".into() });
            tf.links.push(ShaderLink { from: "cw".into(), to: "p".into(), to_socket: "Coat Weight".into() });
            tf.links.push(ShaderLink { from: "ct".into(), to: "p".into(), to_socket: "Coat Tint".into() });
            tf.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tf.output_node = Some("p".into());
            let of = GpuPathTraceObject { mesh: &fg, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
            let mut c_no = cfg;
            c_no.sun_intensity = 0.0;
            render_gpu_shader_trees_hdr_black_world(&[of], &c_no, None, &[tf], &[None]).unwrap().color[7 * 16 + 8]
        }
        "principled_metallic_f82" => {
            let fg = plane(2.0, 12.0, 15.0);
            let mut tf = ShaderNodeTree::default();
            tf.nodes.push(ShaderNode { id: "bc".into(), kind: K::RgbConstant { rgb: [0.8, 0.6, 0.2] } });
            tf.nodes.push(ShaderNode { id: "st".into(), kind: K::RgbConstant { rgb: [0.3, 0.5, 0.9] } });
            tf.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.35, metallic: 1.0, emission_strength: 0.0 } });
            tf.links.push(ShaderLink { from: "bc".into(), to: "p".into(), to_socket: "Base Color".into() });
            tf.links.push(ShaderLink { from: "st".into(), to: "p".into(), to_socket: "Specular Tint".into() });
            tf.output_node = Some("p".into());
            let of = GpuPathTraceObject { mesh: &fg, albedo: [1.0; 3], roughness: 0.35, metallic: 1.0, emission: 0.0 };
            render_gpu_shader_trees_hdr_black_world(&[of], &cfg, None, &[tf], &[None]).unwrap().color[7 * 16 + 8]
        }
        _ => {
            let fg = flat_plane(2.0, 10.0);
            let mut tf = ShaderNodeTree::default();
            tf.nodes.push(ShaderNode { id: "bc".into(), kind: K::RgbConstant { rgb: [0.2, 0.4, 0.8] } });
            tf.nodes.push(ShaderNode { id: "st".into(), kind: K::RgbConstant { rgb: [1.0, 0.3, 0.2] } });
            tf.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.8 } });
            tf.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.3, metallic: 0.0, emission_strength: 0.0 } });
            tf.links.push(ShaderLink { from: "bc".into(), to: "p".into(), to_socket: "Base Color".into() });
            tf.links.push(ShaderLink { from: "st".into(), to: "p".into(), to_socket: "Specular Tint".into() });
            tf.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            tf.output_node = Some("p".into());
            let of = GpuPathTraceObject { mesh: &fg, albedo: [1.0; 3], roughness: 0.3, metallic: 0.0, emission: 0.0 };
            render_gpu_shader_trees_hdr_black_world(&[of], &cfg, None, &[tf], &[None]).unwrap().color[7 * 16 + 8]
        }
    }
}

fn main() {
    let a = render_case("principled_alpha_blend");
    let b = render_case("principled_emission_coat_tint");
    let c = render_case("principled_metallic_f82");
    let d = render_case("principled_dielectric_spec_tint");
    println!(
        "{{\"principled_alpha_blend\":[{},{},{}],\"principled_emission_coat_tint\":[{},{},{}],\"principled_metallic_f82\":[{},{},{}],\"principled_dielectric_spec_tint\":[{},{},{}]}}",
        a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2], d[0], d[1], d[2]
    );
}

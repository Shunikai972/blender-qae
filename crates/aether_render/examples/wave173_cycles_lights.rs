use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_lights, GpuLight, GpuPathTraceConfig, GpuPathTraceObject,
};

fn floor_mesh() -> Mesh {
    Mesh::new(
        "F",
        vec![[-10.0, -8.0, 0.0], [10.0, -8.0, 0.0], [10.0, 12.0, 0.0], [-10.0, 12.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn render_case(case: &str) -> [f32; 3] {
    let floor = floor_mesh();
    let mut tree = ShaderNodeTree::default();
    tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.6, 0.4] } });
    tree.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
    tree.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
    tree.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
    tree.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
    tree.output_node = Some("p".into());
    let lights = match case {
        "point_light_inverse_sq" => vec![GpuLight::Point { pos: [1.0, 2.0, 3.0], color: [1.0, 0.9, 0.8], energy: 100.0 }],
        "spot_light_cone_blend" => vec![GpuLight::Spot {
            pos: [1.5, 2.0, 3.0],
            dir: [-0.35, 0.0, -1.0],
            color: [0.8, 0.9, 1.0],
            energy: 200.0,
            spot_size: 1.1,
            spot_blend: 0.6,
        }],
        _ => vec![GpuLight::AreaRect {
            pos: [0.0, 2.0, 3.0],
            axis_u: [1.0, 0.0, 0.0],
            axis_v: [0.0, -1.0, 0.0],
            size_x: 2.0,
            size_y: 1.5,
            color: [1.0, 0.85, 0.7],
            energy: 150.0,
        }],
    };
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 512, max_bounces: 2, seed: 73,
        cam_pos: [0.0, -4.0, 4.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 7.2, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o = GpuPathTraceObject { mesh: &floor, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    render_gpu_shader_trees_hdr_lights(&[o], &cfg, None, &[tree], &[None], &lights, true).unwrap().color[8 * 16 + 8]
}

fn main() {
    let a = render_case("point_light_inverse_sq");
    let b = render_case("spot_light_cone_blend");
    let c = render_case("area_rect_normalized");
    println!(
        "{{\"point_light_inverse_sq\":[{},{},{}],\"spot_light_cone_blend\":[{},{},{}],\"area_rect_normalized\":[{},{},{}]}}",
        a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]
    );
}

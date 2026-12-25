use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_lights, GpuLight, GpuPathTraceConfig, GpuPathTraceObject,
};

fn box_mesh(cx: f64, cy: f64, cz: f64, hx: f64, hy: f64, hz: f64) -> Mesh {
    Mesh::new(
        "B",
        vec![
            [cx - hx, cy - hy, cz - hz], [cx + hx, cy - hy, cz - hz], [cx + hx, cy + hy, cz - hz], [cx - hx, cy + hy, cz - hz],
            [cx - hx, cy - hy, cz + hz], [cx + hx, cy - hy, cz + hz], [cx + hx, cy + hy, cz + hz], [cx - hx, cy + hy, cz + hz],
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

fn matte(rgb: [f32; 3]) -> ShaderNodeTree {
    let mut t = ShaderNodeTree::default();
    t.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb } });
    t.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
    t.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
    t.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
    t.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
    t.output_node = Some("p".into());
    t
}

fn render_case(case: &str) -> [f32; 3] {
    let floor = Mesh::new(
        "F",
        vec![[-10.0, -8.0, 0.0], [10.0, -8.0, 0.0], [10.0, 12.0, 0.0], [-10.0, 12.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 1024, max_bounces: 4, seed: 75,
        cam_pos: [0.0, -4.0, 4.0], cam_target: [0.0, 2.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 7.2, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    match case {
        "point_hard_shadow" => {
            let occluder = box_mesh(0.5, 2.0, 1.5, 0.75, 0.75, 0.2);
            let lights = [GpuLight::Point { pos: [1.0, 2.0, 3.0], color: [1.0, 0.9, 0.8], energy: 100.0 }];
            let objs = [
                GpuPathTraceObject { mesh: &floor, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
                GpuPathTraceObject { mesh: &occluder, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
            ];
            render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &[matte([0.8, 0.8, 0.8]), matte([0.2, 0.2, 0.2])], &[None, None], &lights, true).unwrap().color[8 * 16 + 8]
        }
        "point_metal_ggx_highlight" => {
            let mut mt = ShaderNodeTree::default();
            mt.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.9, 0.7, 0.3] } });
            mt.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.35, metallic: 1.0, emission_strength: 0.0 } });
            mt.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            mt.output_node = Some("p".into());
            let lights = [GpuLight::Point { pos: [0.0, 8.0, 4.0], color: [1.0, 1.0, 1.0], energy: 500.0 }];
            let objs = [GpuPathTraceObject { mesh: &floor, albedo: [1.0; 3], roughness: 0.35, metallic: 1.0, emission: 0.0 }];
            render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &[mt], &[None], &lights, true).unwrap().color[8 * 16 + 8]
        }
        _ => {
            // Cornell-style 2-bounce red color bleed: white floor receives light bounced from a red wall at x=-1.6.
            let red_wall = Mesh::new(
                "RW",
                vec![[-1.6, -2.0, 0.0], [-1.6, 6.0, 0.0], [-1.6, 6.0, 4.0], [-1.6, -2.0, 4.0]],
                vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
            );
            let blocker = box_mesh(0.0, 2.0, 2.0, 1.0, 2.0, 0.1);
            let lights = [GpuLight::Point { pos: [0.0, 2.0, 3.5], color: [1.0, 1.0, 1.0], energy: 400.0 }];
            let objs = [
                GpuPathTraceObject { mesh: &floor, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
                GpuPathTraceObject { mesh: &red_wall, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
                GpuPathTraceObject { mesh: &blocker, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
            ];
            let trees = [matte([0.9, 0.9, 0.9]), matte([0.95, 0.05, 0.05]), matte([0.1, 0.1, 0.1])];
            render_gpu_shader_trees_hdr_lights(&objs, &cfg, None, &trees, &[None, None, None], &lights, true).unwrap().color[8 * 16 + 8]
        }
    }
}

fn main() {
    let a = render_case("point_hard_shadow");
    let b = render_case("point_metal_ggx_highlight");
    let c = render_case("cornell_red_color_bleed");
    println!(
        "{{\"point_hard_shadow\":[{},{},{}],\"point_metal_ggx_highlight\":[{},{},{}],\"cornell_red_color_bleed\":[{},{},{}]}}",
        a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]
    );
}

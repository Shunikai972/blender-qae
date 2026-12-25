use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject};

fn quad(x: f64, y: f64, z: f64, half: f64) -> Mesh {
    Mesh::new(
        "Q",
        vec![[x - half, y - half, z], [x + half, y - half, z], [x + half, y + half, z], [x - half, y + half, z]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn render_case(case: &str) -> [f32; 3] {
    let floor = quad(0.0, 2.0, -1.0, 8.0);
    let (light_mesh, em_col, em_str, floor_tree) = match case {
        "mis_small_area_emitter" => {
            let mut ft = ShaderNodeTree::default();
            ft.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.7, 0.5, 0.3] } });
            ft.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            ft.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
            ft.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            ft.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            ft.output_node = Some("p".into());
            (quad(0.0, 2.0, 2.5, 0.25), [1.0, 0.8, 0.5], 40.0, ft)
        }
        "mis_large_panel_balance" => {
            let mut ft = ShaderNodeTree::default();
            ft.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.6, 0.6, 0.6] } });
            ft.nodes.push(ShaderNode { id: "d".into(), kind: K::BsdfDiffuse { roughness: 0.0 } });
            ft.links.push(ShaderLink { from: "c".into(), to: "d".into(), to_socket: "Color".into() });
            ft.output_node = Some("d".into());
            (quad(0.0, 2.0, 1.5, 3.0), [0.8, 0.9, 1.0], 3.0, ft)
        }
        _ => {
            let mut ft = ShaderNodeTree::default();
            ft.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.75, 0.45, 0.25] } });
            ft.nodes.push(ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } });
            ft.nodes.push(ShaderNode { id: "dr".into(), kind: K::ValueFloat { value: 1.0 } });
            ft.nodes.push(ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 1.0, metallic: 0.0, emission_strength: 0.0 } });
            ft.links.push(ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() });
            ft.links.push(ShaderLink { from: "sp".into(), to: "p".into(), to_socket: "Specular IOR Level".into() });
            ft.links.push(ShaderLink { from: "dr".into(), to: "p".into(), to_socket: "Diffuse Roughness".into() });
            ft.output_node = Some("p".into());
            (quad(0.0, 2.0, 2.0, 1.0), [1.0, 0.9, 0.8], 12.0, ft)
        }
    };
    let mut lt = ShaderNodeTree::default();
    lt.nodes.push(ShaderNode { id: "e".into(), kind: K::Emission { color: em_col, strength: em_str } });
    lt.output_node = Some("e".into());
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 512, max_bounces: 4, seed: 69,
        cam_pos: [0.0, -3.0, 1.5], cam_target: [0.0, 2.0, -1.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 5.5, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o_floor = GpuPathTraceObject { mesh: &floor, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    let o_light = GpuPathTraceObject { mesh: &light_mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 };
    render_gpu_shader_trees_hdr_black_world(&[o_floor, o_light], &cfg, None, &[floor_tree, lt], &[None, None]).unwrap().color[8 * 16 + 8]
}

fn main() {
    let a = render_case("mis_small_area_emitter");
    let b = render_case("mis_large_panel_balance");
    let c = render_case("mis_oren_nayar_area_light");
    println!(
        "{{\"mis_small_area_emitter\":[{},{},{}],\"mis_large_panel_balance\":[{},{},{}],\"mis_oren_nayar_area_light\":[{},{},{}]}}",
        a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]
    );
}

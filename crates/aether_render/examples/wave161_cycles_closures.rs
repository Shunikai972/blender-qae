use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject};

fn render_closure(case: &str) -> [f32; 3] {
    // Large flat plane at y=2 facing -Y (normal = [0, -1, 0]) toward camera at (0, -6, 0).
    let plane = Mesh::new(
        "P",
        vec![[-5.0, 2.0, -5.0], [5.0, 2.0, -5.0], [5.0, 2.0, 5.0], [-5.0, 2.0, 5.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    );
    // White emitter quad at y=-1 (behind/beside camera) or sun light pointing from (0, -1, 0) toward +Y.
    let mut tree = ShaderNodeTree::default();
    match case {
        "sheen" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.5, 0.3] } });
            tree.nodes.push(ShaderNode { id: "s".into(), kind: K::BsdfSheen { roughness: 0.5 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Color".into() });
            tree.output_node = Some("s".into());
        }
        "toon" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.4, 0.2] } });
            tree.nodes.push(ShaderNode { id: "s".into(), kind: K::BsdfToon { size: 0.5 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Color".into() });
            tree.output_node = Some("s".into());
        }
        "toon_grazing" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.4, 0.2] } });
            tree.nodes.push(ShaderNode { id: "s".into(), kind: K::BsdfToon { size: 0.2 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Color".into() });
            tree.output_node = Some("s".into());
        }
        "anisotropic" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.6, 0.4] } });
            tree.nodes.push(ShaderNode { id: "r".into(), kind: K::ValueFloat { value: 0.4 } });
            tree.nodes.push(ShaderNode { id: "s".into(), kind: K::BsdfAnisotropic { anisotropy: 0.5 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Color".into() });
            tree.links.push(ShaderLink { from: "r".into(), to: "s".into(), to_socket: "Roughness".into() });
            tree.output_node = Some("s".into());
        }
        "hair" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.6, 0.3, 0.1] } });
            tree.nodes.push(ShaderNode { id: "s".into(), kind: K::BsdfHair { offset: 0.0 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Color".into() });
            tree.output_node = Some("s".into());
        }
        "sss" => {
            tree.nodes.push(ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.3, 0.2] } });
            tree.nodes.push(ShaderNode { id: "s".into(), kind: K::SubsurfaceScattering { radius: 0.1 } });
            tree.links.push(ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Color".into() });
            tree.output_node = Some("s".into());
        }
        _ => unreachable!(),
    }
    let sun_dir = if case == "toon_grazing" {
        [0.8660254, -0.5, 0.0] // 60 deg off normal (ndl = 0.5 < cos(0.2*pi/2)=0.951)
    } else {
        [0.0, -1.0, 0.0] // head-on sun aligned with -Y normal
    };
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 64, max_bounces: 4, seed: 31,
        cam_pos: [0.0, -6.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 6.0, sun_dir, sun_intensity: 3.1415927,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let o = GpuPathTraceObject { mesh: &plane, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let hdr = render_gpu_shader_trees_hdr_black_world(&[o], &cfg, None, &[tree], &[None]).expect("render");
    hdr.color[8 * 16 + 8]
}

fn main() {
    let cases = ["sheen", "toon", "toon_grazing", "anisotropic", "hair", "sss"];
    let mut parts = Vec::new();
    for c in cases {
        let v = render_closure(c);
        parts.push(format!("\"{c}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    println!("{{{}}}", parts.join(","));
}

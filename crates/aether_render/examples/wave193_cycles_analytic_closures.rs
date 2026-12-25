use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_lights, GpuLight, GpuPathTraceConfig, GpuPathTraceObject,
};

fn plane_uv() -> Mesh {
    let mut m = Mesh::new(
        "P",
        vec![[-4.0, 0.0, -4.0], [4.0, 0.0, -4.0], [4.0, 0.0, 4.0], [-4.0, 0.0, 4.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    );
    m.uv_layers.push(aether_geometry::UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]],
    });
    m
}

fn main() {
    let pl = plane_uv();
    let obj = GpuPathTraceObject { mesh: &pl, albedo: [1.0; 3], roughness: 0.3, metallic: 1.0, emission: 0.0 };
    let cfg = GpuPathTraceConfig {
        width: 16, height: 16, samples_per_pixel: 512, max_bounces: 2, seed: 193,
        cam_pos: [0.0, -4.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 39.597753,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };

    // 1) Point light on Metallic Thin Film (450 nm, IOR 1.45)
    let pt_front = [GpuLight::Point { pos: [0.0, -2.5, 0.0], color: [1.0; 3], energy: 40.0 }];
    let t1 = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.9, 0.75, 0.55] } },
            ShaderNode { id: "tf".into(), kind: K::ValueFloat { value: 450.0 } },
            ShaderNode { id: "ti".into(), kind: K::ValueFloat { value: 1.45 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.3, metallic: 1.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "tf".into(), to: "p".into(), to_socket: "Thin Film Thickness".into() },
            ShaderLink { from: "ti".into(), to: "p".into(), to_socket: "Thin Film IOR".into() },
        ],
        output_node: Some("p".into()), ..Default::default()
    };
    let c1 = render_gpu_shader_trees_hdr_lights(&[obj.clone()], &cfg, None, &[t1], &[None], &pt_front, true).unwrap().color[8 * 16 + 8];

    // 2) Backlit Spot light through Thin Wall SSS
    let sp_back = [GpuLight::Spot { pos: [0.0, 2.5, 0.0], dir: [0.0, -1.0, 0.0], color: [1.0; 3], energy: 100.0, spot_size: 1.5, spot_blend: 0.2 }];
    let t2 = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.9, 0.5, 0.3] } },
            ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "sa".into(), kind: K::ValueFloat { value: 0.6 } },
            ShaderNode { id: "tw".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "si".into(), kind: K::ValueFloat { value: 0.0 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.5, metallic: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "sw".into(), to: "p".into(), to_socket: "Subsurface Weight".into() },
            ShaderLink { from: "sa".into(), to: "p".into(), to_socket: "Subsurface Anisotropy".into() },
            ShaderLink { from: "tw".into(), to: "p".into(), to_socket: "Thin Wall".into() },
            ShaderLink { from: "si".into(), to: "p".into(), to_socket: "Specular IOR Level".into() },
        ],
        output_node: Some("p".into()), ..Default::default()
    };
    let c2 = render_gpu_shader_trees_hdr_lights(&[obj.clone()], &cfg, None, &[t2], &[None], &sp_back, true).unwrap().color[8 * 16 + 8];

    // 3) Normalized AreaRect on Diffuse Toon
    let area = [GpuLight::AreaRect { pos: [0.0, -2.5, 0.0], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, 0.0, -1.0], size_x: 2.0, size_y: 2.0, color: [1.0; 3], energy: 100.0 }];
    let t3 = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.3, 0.2] } },
            ShaderNode { id: "t".into(), kind: K::BsdfToon { size: 0.7 } },
        ],
        links: vec![ShaderLink { from: "c".into(), to: "t".into(), to_socket: "Color".into() }],
        output_node: Some("t".into()), ..Default::default()
    };
    let c3 = render_gpu_shader_trees_hdr_lights(&[obj.clone()], &cfg, None, &[t3], &[None], &area, true).unwrap().color[8 * 16 + 8];

    // 4) Point light on Anisotropic BSDF
    let pt_an = [GpuLight::Point { pos: [0.5, -2.5, 0.5], color: [1.0; 3], energy: 50.0 }];
    let t4 = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.9, 0.7, 0.4] } },
            ShaderNode { id: "r".into(), kind: K::ValueFloat { value: 0.25 } },
            ShaderNode { id: "a".into(), kind: K::BsdfAnisotropic { anisotropy: 0.6 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "a".into(), to_socket: "Color".into() },
            ShaderLink { from: "r".into(), to: "a".into(), to_socket: "Roughness".into() },
        ],
        output_node: Some("a".into()), ..Default::default()
    };
    let c4 = render_gpu_shader_trees_hdr_lights(&[obj], &cfg, None, &[t4], &[None], &pt_an, true).unwrap().color[8 * 16 + 8];

    println!(
        "{{\"point_thin_film_conductor\":[{},{},{}],\"spot_thin_wall_sss_backlit\":[{},{},{}],\"area_toon_bsdf\":[{},{},{}],\"point_aniso_bsdf\":[{},{},{}]}}",
        c1[0], c1[1], c1[2], c2[0], c2[1], c2[2], c3[0], c3[1], c3[2], c4[0], c4[1], c4[2]
    );
}

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{render_gpu_shader_trees_hdr, GpuPathTraceConfig, GpuPathTraceObject};

fn quad(x: f64) -> Mesh {
    Mesh::new(
        "Q",
        vec![[x - 0.4, -0.4, 0.0], [x + 0.4, -0.4, 0.0], [x + 0.4, 0.4, 0.0], [x - 0.4, 0.4, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn emit_eval(node: ShaderNodeKindWrap) -> [f32; 3] {
    let m = quad(0.0);
    let obj = [GpuPathTraceObject { mesh: &m, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let tree = ShaderNodeTree {
        name: "T".into(),
        output_node: Some("out".into()),
        nodes: vec![
            ShaderNode { id: "v".into(), kind: node.0 },
            ShaderNode { id: "out".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![ShaderLink { from: "v".into(), to: "out".into(), to_socket: "Color".into() }],
    };
    let cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 137,
        cam_pos: [0.0, 0.0, 2.5], cam_target: [0.0, 0.0, 0.0], fov_deg: 40.0,
        aperture: 0.0, focus_dist: 2.5, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    render_gpu_shader_trees_hdr(&obj, &cfg, None, &[tree], &[]).unwrap().color[8 * 4 + 4]
}

fn emit_chain(nodes: Vec<ShaderNode>, links: Vec<ShaderLink>) -> [f32; 3] {
    let m = quad(0.0);
    let obj = [GpuPathTraceObject { mesh: &m, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let tree = ShaderNodeTree { name: "T".into(), output_node: Some("out".into()), nodes, links };
    let cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 137,
        cam_pos: [0.0, 0.0, 2.5], cam_target: [0.0, 0.0, 0.0], fov_deg: 40.0,
        aperture: 0.0, focus_dist: 2.5, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    render_gpu_shader_trees_hdr(&obj, &cfg, None, &[tree], &[]).unwrap().color[8 * 4 + 4]
}

struct ShaderNodeKindWrap(K);

fn main() {
    let bb_2500 = emit_eval(ShaderNodeKindWrap(K::Blackbody { temperature_k: 2500.0 }));
    let bb_6500 = emit_eval(ShaderNodeKindWrap(K::Blackbody { temperature_k: 6500.0 }));
    let wl_550 = emit_eval(ShaderNodeKindWrap(K::Wavelength { nm: 550.0 }));
    let wl_620 = emit_eval(ShaderNodeKindWrap(K::Wavelength { nm: 620.0 }));
    let hsv = emit_chain(
        vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.3, 0.2] } },
            ShaderNode { id: "h".into(), kind: K::HueSaturation { hue_shift: 0.25, sat: 1.2, val: 0.8 } },
            ShaderNode { id: "out".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        vec![
            ShaderLink { from: "c".into(), to: "h".into(), to_socket: "Color".into() },
            ShaderLink { from: "h".into(), to: "out".into(), to_socket: "Color".into() },
        ],
    );
    let mix = emit_eval(ShaderNodeKindWrap(K::MixColor { a: [0.2, 0.4, 0.8], b: [0.9, 0.1, 0.3], factor: 0.35 }));
    let ramp = emit_chain(
        vec![
            ShaderNode { id: "f".into(), kind: K::ValueFloat { value: 0.4 } },
            ShaderNode { id: "r".into(), kind: K::ColorRamp { stops: vec![(0.0, [0.1, 0.2, 0.8]), (1.0, [0.9, 0.5, 0.1])] } },
            ShaderNode { id: "out".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        vec![
            ShaderLink { from: "f".into(), to: "r".into(), to_socket: "Fac".into() },
            ShaderLink { from: "r".into(), to: "out".into(), to_socket: "Color".into() },
        ],
    );
    let sep = emit_chain(
        vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.2, 0.65, 0.9] } },
            ShaderNode { id: "s".into(), kind: K::SeparateColor { channel: 1 } },
            ShaderNode { id: "out".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        vec![
            ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Color".into() },
            ShaderLink { from: "s".into(), to: "out".into(), to_socket: "Color".into() },
        ],
    );
    let comb = emit_eval(ShaderNodeKindWrap(K::CombineColor { r: 0.3, g: 0.6, b: 0.9 }));
    let fresnel_facing = emit_eval(ShaderNodeKindWrap(K::Fresnel { ior: 1.5 }));
    let lw_facing = emit_eval(ShaderNodeKindWrap(K::LayerWeight { blend: 0.3 }));

    // Extended BSDF grazing/head-on numeric sanity under overhead sun
    let m = quad(0.0);
    let bsdf_cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 32, max_bounces: 2, seed: 137,
        cam_pos: [0.0, 0.0, 2.5], cam_target: [0.0, 0.0, 0.0], fov_deg: 40.0,
        aperture: 0.0, focus_dist: 2.5, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 2.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let test_bsdf = |k: K| -> [f32; 3] {
        let obj = [GpuPathTraceObject { mesh: &m, albedo: [0.8, 0.4, 0.2], roughness: 0.5, metallic: 0.0, emission: 0.0 }];
        let tree = ShaderNodeTree { name: "B".into(), output_node: Some("b".into()), nodes: vec![ShaderNode { id: "b".into(), kind: k }], links: vec![] };
        render_gpu_shader_trees_hdr(&obj, &bsdf_cfg, None, &[tree], &[]).unwrap().color[8 * 4 + 4]
    };
    let glass = test_bsdf(K::BsdfGlass { ior: 1.45, roughness: 0.0 });
    let refract = test_bsdf(K::BsdfRefraction { ior: 1.45 });
    let sheen = test_bsdf(K::BsdfSheen { roughness: 0.5 });
    let toon = test_bsdf(K::BsdfToon { size: 0.5 });
    let aniso = test_bsdf(K::BsdfAnisotropic { anisotropy: 0.4 });
    let hair = test_bsdf(K::BsdfHair { offset: 0.1 });
    let sss = test_bsdf(K::SubsurfaceScattering { radius: 0.5 });
    let metallic = test_bsdf(K::BsdfMetallic { roughness: 0.2, metallic: 1.0 });

    println!("{}", format!(
        "{{\"bb_2500\":{bb_2500:?},\"bb_6500\":{bb_6500:?},\"wl_550\":{wl_550:?},\"wl_620\":{wl_620:?},\"hsv\":{hsv:?},\"mix\":{mix:?},\"ramp\":{ramp:?},\"sep\":{sep:?},\"comb\":{comb:?},\"fresnel\":{fresnel_facing:?},\"layer_weight\":{lw_facing:?},\"glass\":{glass:?},\"refract\":{refract:?},\"sheen\":{sheen:?},\"toon\":{toon:?},\"aniso\":{aniso:?},\"hair\":{hair:?},\"sss\":{sss:?},\"metallic\":{metallic:?}}}"
    ));
}

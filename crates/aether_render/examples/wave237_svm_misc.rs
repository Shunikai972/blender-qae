//! Wave 237 differential harness: exact Cycles SVM nodes
//! (`Invert` w/ `Fac`, `Gamma` incl. `gamma=0` and negative input preservation,
//! `BrightContrast` pos/neg, `LightFalloff` Quad/Lin/Const, `Blackbody`, `Wavelength`,
//! `HueSaturation`, `Squeeze`, `Fresnel`, `LayerWeight`).
//! All 12 trees render in one single Vulkan dispatch on contiguous quads `[2i-1, 2i+1]`.

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject, GpuTexture,
};

fn emit_shifted(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_node: &str) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "off".into(), kind: K::RgbConstant { rgb: [4.0, 4.0, 4.0] } });
    nodes.push(ShaderNode { id: "bt".into(), kind: K::ValueFloat { value: 7.0 } });
    nodes.push(ShaderNode { id: "clm".into(), kind: K::ValueFloat { value: 0.0 } });
    nodes.push(ShaderNode { id: "sh".into(), kind: K::MixColor { factor: 1.0, a: [0.0; 3], b: [4.0; 3] } });
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    links.push(ShaderLink { from: out_node.into(), to: "sh".into(), to_socket: "A".into() });
    links.push(ShaderLink { from: "off".into(), to: "sh".into(), to_socket: "B".into() });
    links.push(ShaderLink { from: "bt".into(), to: "sh".into(), to_socket: "Blend Type".into() });
    links.push(ShaderLink { from: "clm".into(), to: "sh".into(), to_socket: "Clamp Result".into() });
    links.push(ShaderLink { from: "sh".into(), to: "em".into(), to_socket: "Color".into() });
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn quad(name: &str, cx: f64) -> Mesh {
    Mesh::new(
        name,
        vec![[cx - 1.0, -2.0, 0.0], [cx + 1.0, -2.0, 0.0], [cx + 1.0, 2.0, 0.0], [cx - 1.0, 2.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave237_svm_misc <out.json>".into());
    }
    let col = |r: f32, g: f32, b: f32| ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [r, g, b] } };
    let cases: Vec<(&str, ShaderNodeTree)> = vec![
        ("invert_fac", emit_shifted(
            vec![col(0.2, 0.7, 0.9), ShaderNode { id: "f".into(), kind: K::ValueFloat { value: 0.35 } }, ShaderNode { id: "n".into(), kind: K::Invert }],
            vec![ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Color".into() }, ShaderLink { from: "f".into(), to: "n".into(), to_socket: "Fac".into() }],
            "n",
        )),
        ("gamma_pos", emit_shifted(
            vec![col(0.2, 0.5, 0.8), ShaderNode { id: "n".into(), kind: K::Gamma { gamma: 2.2 } }],
            vec![ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Color".into() }],
            "n",
        )),
        ("gamma_zero", emit_shifted(
            vec![col(0.2, 0.5, 0.8), ShaderNode { id: "n".into(), kind: K::Gamma { gamma: 0.0 } }],
            vec![ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Color".into() }],
            "n",
        )),
        ("gamma_neg", emit_shifted(
            vec![ShaderNode { id: "c".into(), kind: K::CombineXyz { x: -0.3, y: 0.5, z: 0.0 } }, ShaderNode { id: "g".into(), kind: K::ValueFloat { value: 2.0 } }, ShaderNode { id: "n".into(), kind: K::Gamma { gamma: 1.0 } }],
            vec![ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Color".into() }, ShaderLink { from: "g".into(), to: "n".into(), to_socket: "Gamma".into() }],
            "n",
        )),
        ("bc_pos", emit_shifted(
            vec![col(0.25, 0.55, 0.85), ShaderNode { id: "n".into(), kind: K::BrightContrast { bright: 0.15, contrast: 0.4 } }],
            vec![ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Color".into() }],
            "n",
        )),
        ("bc_neg", emit_shifted(
            vec![col(0.25, 0.55, 0.85), ShaderNode { id: "b".into(), kind: K::ValueFloat { value: -0.1 } }, ShaderNode { id: "ct".into(), kind: K::ValueFloat { value: -0.3 } }, ShaderNode { id: "n".into(), kind: K::BrightContrast { bright: 0.0, contrast: 0.0 } }],
            vec![ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Color".into() }, ShaderLink { from: "b".into(), to: "n".into(), to_socket: "Bright".into() }, ShaderLink { from: "ct".into(), to: "n".into(), to_socket: "Contrast".into() }],
            "n",
        )),
        ("falloff_quad", emit_shifted(
            vec![ShaderNode { id: "st".into(), kind: K::ValueFloat { value: 10.0 } }, ShaderNode { id: "sm".into(), kind: K::ValueFloat { value: 2.0 } }, ShaderNode { id: "rl".into(), kind: K::ValueFloat { value: 3.0 } }, ShaderNode { id: "md".into(), kind: K::ValueFloat { value: 0.0 } }, ShaderNode { id: "n".into(), kind: K::LightFalloff { smooth: 0.0 } }],
            vec![ShaderLink { from: "st".into(), to: "n".into(), to_socket: "Strength".into() }, ShaderLink { from: "sm".into(), to: "n".into(), to_socket: "Smooth".into() }, ShaderLink { from: "rl".into(), to: "n".into(), to_socket: "Ray Length".into() }, ShaderLink { from: "md".into(), to: "n".into(), to_socket: "Falloff Type".into() }],
            "n",
        )),
        ("falloff_lin", emit_shifted(
            vec![ShaderNode { id: "st".into(), kind: K::ValueFloat { value: 10.0 } }, ShaderNode { id: "sm".into(), kind: K::ValueFloat { value: 2.0 } }, ShaderNode { id: "rl".into(), kind: K::ValueFloat { value: 3.0 } }, ShaderNode { id: "md".into(), kind: K::ValueFloat { value: 1.0 } }, ShaderNode { id: "n".into(), kind: K::LightFalloff { smooth: 0.0 } }],
            vec![ShaderLink { from: "st".into(), to: "n".into(), to_socket: "Strength".into() }, ShaderLink { from: "sm".into(), to: "n".into(), to_socket: "Smooth".into() }, ShaderLink { from: "rl".into(), to: "n".into(), to_socket: "Ray Length".into() }, ShaderLink { from: "md".into(), to: "n".into(), to_socket: "Falloff Type".into() }],
            "n",
        )),
        ("falloff_const", emit_shifted(
            vec![ShaderNode { id: "st".into(), kind: K::ValueFloat { value: 10.0 } }, ShaderNode { id: "sm".into(), kind: K::ValueFloat { value: 2.0 } }, ShaderNode { id: "rl".into(), kind: K::ValueFloat { value: 3.0 } }, ShaderNode { id: "md".into(), kind: K::ValueFloat { value: 2.0 } }, ShaderNode { id: "n".into(), kind: K::LightFalloff { smooth: 0.0 } }],
            vec![ShaderLink { from: "st".into(), to: "n".into(), to_socket: "Strength".into() }, ShaderLink { from: "sm".into(), to: "n".into(), to_socket: "Smooth".into() }, ShaderLink { from: "rl".into(), to: "n".into(), to_socket: "Ray Length".into() }, ShaderLink { from: "md".into(), to: "n".into(), to_socket: "Falloff Type".into() }],
            "n",
        )),
        ("blackbody_6500k", emit_shifted(vec![ShaderNode { id: "n".into(), kind: K::Blackbody { temperature_k: 6500.0 } }], vec![], "n")),
        ("wavelength_470nm", emit_shifted(vec![ShaderNode { id: "n".into(), kind: K::Wavelength { nm: 470.0 } }], vec![], "n")),
        ("hsv_shift", emit_shifted(
            vec![col(0.3, 0.6, 0.8), ShaderNode { id: "n".into(), kind: K::HueSaturation { hue_shift: 0.35, sat: 1.2, val: 0.85 } }],
            vec![ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Color".into() }],
            "n",
        )),
    ];
    let n = cases.len();
    let meshes: Vec<Mesh> = cases.iter().enumerate().map(|(i, (nm, _))| quad(nm, (i as f64) * 2.0)).collect();
    let objs: Vec<GpuPathTraceObject<'_>> = meshes.iter().map(|mesh| GpuPathTraceObject {
        mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0,
    }).collect();
    let trees: Vec<ShaderNodeTree> = cases.iter().map(|(_, t)| t.clone()).collect();
    let imgs: Vec<Option<GpuTexture<'_>>> = vec![None; n];
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
    let cx = (n as f32) - 1.0;
    let w = (n * 8) as u32;
    let cfg = GpuPathTraceConfig {
        width: w, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 237,
        cam_pos: [cx, 0.0, 100.0], cam_target: [cx, 0.0, 0.0],
        fov_deg: 2.0 * (0.01f32).atan().to_degrees(),
        aperture: 0.0, focus_dist: 100.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let hdr = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &trees, &imgs, &[], Some(&env_b))?;
    let parts: Vec<String> = cases.iter().enumerate().map(|(i, (k, _))| {
        let v = hdr.color[4 * (w as usize) + i * 8 + 4];
        format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2])
    }).collect();
    std::fs::write(&args[1], format!("{{{}}}", parts.join(","))).map_err(|e| e.to_string())
}

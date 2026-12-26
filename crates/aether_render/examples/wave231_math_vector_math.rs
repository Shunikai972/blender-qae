//! Wave 231 differential harness: Cycles `svm_vector_math` and `svm_math` extended ops
//! (`PROJECT`, `REFLECT`, `REFRACT`, `FACEFORWARD`, `MULTIPLY_ADD`, `DISTANCE`, `SNAP`, `MODULO`, `WRAP`, `SIGN`, `POWER`,
//!  `SINH`, `COSH`, `TANH`, `ARCSINE`, `ARCCOSINE`, `ARCTANGENT`, `INV_SQRT`, `TRUNC`, `FLOORED_MODULO`, `COMPARE`, `SMOOTH_MIN`, `SMOOTH_MAX`, `LOGARITHM`).
//! All 25 trees render in one single Vulkan dispatch on 25 side-by-side quads (shifted +10.0 to preserve signed values).

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject,
};

fn emit_shifted(src_nodes: Vec<ShaderNode>, src_links: Vec<ShaderLink>, out_node: &str) -> ShaderNodeTree {
    let mut nodes = src_nodes;
    let mut links = src_links;
    nodes.push(ShaderNode { id: "off".into(), kind: K::RgbConstant { rgb: [10.0, 10.0, 10.0] } });
    nodes.push(ShaderNode { id: "bt".into(), kind: K::ValueFloat { value: 7.0 } });
    nodes.push(ShaderNode { id: "cl".into(), kind: K::ValueFloat { value: 0.0 } });
    nodes.push(ShaderNode { id: "sh".into(), kind: K::MixColor { factor: 1.0, a: [0.0; 3], b: [10.0; 3] } });
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    links.push(ShaderLink { from: out_node.into(), to: "sh".into(), to_socket: "A".into() });
    links.push(ShaderLink { from: "off".into(), to: "sh".into(), to_socket: "B".into() });
    links.push(ShaderLink { from: "bt".into(), to: "sh".into(), to_socket: "Blend Type".into() });
    links.push(ShaderLink { from: "cl".into(), to: "sh".into(), to_socket: "Clamp Result".into() });
    links.push(ShaderLink { from: "sh".into(), to: "em".into(), to_socket: "Color".into() });
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn vmath(a: [f32; 3], b: [f32; 3], c: [f32; 3], sc: f32, op: f32) -> ShaderNodeTree {
    let nodes = vec![
        ShaderNode { id: "a".into(), kind: K::CombineXyz { x: a[0], y: a[1], z: a[2] } },
        ShaderNode { id: "b".into(), kind: K::CombineXyz { x: b[0], y: b[1], z: b[2] } },
        ShaderNode { id: "c".into(), kind: K::CombineXyz { x: c[0], y: c[1], z: c[2] } },
        ShaderNode { id: "s".into(), kind: K::ValueFloat { value: sc } },
        ShaderNode { id: "o".into(), kind: K::ValueFloat { value: op } },
        ShaderNode { id: "vm".into(), kind: K::VectorMathDot },
    ];
    let links = vec![
        ShaderLink { from: "a".into(), to: "vm".into(), to_socket: "Vector".into() },
        ShaderLink { from: "b".into(), to: "vm".into(), to_socket: "Vector2".into() },
        ShaderLink { from: "c".into(), to: "vm".into(), to_socket: "Vector3".into() },
        ShaderLink { from: "s".into(), to: "vm".into(), to_socket: "Scale".into() },
        ShaderLink { from: "o".into(), to: "vm".into(), to_socket: "Op".into() },
    ];
    emit_shifted(nodes, links, "vm")
}

fn smath(a: f32, b: f32, c: f32, op: f32) -> ShaderNodeTree {
    let nodes = vec![
        ShaderNode { id: "a".into(), kind: K::ValueFloat { value: a } },
        ShaderNode { id: "b".into(), kind: K::ValueFloat { value: b } },
        ShaderNode { id: "c".into(), kind: K::ValueFloat { value: c } },
        ShaderNode { id: "o".into(), kind: K::ValueFloat { value: op } },
        ShaderNode { id: "m".into(), kind: K::MathAdd { constant: b } },
    ];
    let links = vec![
        ShaderLink { from: "a".into(), to: "m".into(), to_socket: "Value".into() },
        ShaderLink { from: "b".into(), to: "m".into(), to_socket: "Value2".into() },
        ShaderLink { from: "c".into(), to: "m".into(), to_socket: "Value3".into() },
        ShaderLink { from: "o".into(), to: "m".into(), to_socket: "Op".into() },
    ];
    emit_shifted(nodes, links, "m")
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave231_math_vector_math <out.json>".into());
    }
    let cases = vec![
        ("vm_project", vmath([1.3, -2.1, 0.7], [0.5, 1.2, -0.4], [0.0; 3], 1.0, 5.0)),
        ("vm_reflect", vmath([0.6, -0.8, 0.3], [0.2, 1.0, -0.3], [0.0; 3], 1.0, 6.0)),
        ("vm_refract", vmath([0.4, -0.9, 0.1], [0.0, 1.0, 0.0], [0.0; 3], 0.67, 7.0)),
        ("vm_faceforward", vmath([0.2, 0.8, -0.5], [1.0, -0.5, 0.2], [0.3, 1.0, 0.0], 1.0, 8.0)),
        ("vm_mul_add", vmath([1.2, -0.5, 2.0], [0.4, 3.0, -1.5], [-0.3, 0.2, 1.1], 1.0, 9.0)),
        ("vm_distance", vmath([1.2, -0.5, 0.7], [-0.8, 1.5, -0.3], [0.0; 3], 1.0, 11.0)),
        ("vm_snap", vmath([1.37, -1.62, 0.91], [0.5, 0.4, 0.25], [0.0; 3], 1.0, 14.0)),
        ("vm_modulo", vmath([1.37, -1.62, 0.91], [0.5, 0.7, 0.4], [0.0; 3], 1.0, 15.0)),
        ("vm_wrap", vmath([1.37, -1.62, 0.91], [0.8, 0.5, 0.4], [-0.2, -0.5, -0.1], 1.0, 16.0)),
        ("vm_sign", vmath([-1.5, 0.0, 2.3], [0.0; 3], [0.0; 3], 1.0, 18.0)),
        ("vm_power", vmath([-2.0, 1.5, -2.0], [3.0, 2.2, 2.0], [0.0; 3], 1.0, 19.0)),
        ("m_sinh", smath(0.85, 0.0, 0.0, 0.0)),
        ("m_cosh", smath(-0.85, 0.0, 0.0, 1.0)),
        ("m_tanh", smath(1.1, 0.0, 0.0, 2.0)),
        ("m_arcsin", smath(-0.42, 0.0, 0.0, 3.0)),
        ("m_arccos", smath(0.37, 0.0, 0.0, 4.0)),
        ("m_arctan", smath(-1.25, 0.0, 0.0, 5.0)),
        ("m_inv_sqrt", smath(2.5, 0.0, 0.0, 6.0)),
        ("m_trunc", smath(-2.73, 0.0, 0.0, 7.0)),
        ("m_floored_mod", smath(-1.62, 0.7, 0.0, 8.0)),
        ("m_wrap", smath(-1.62, 0.5, -0.5, 9.0)),
        ("m_compare", smath(1.23, 1.25, 0.05, 10.0)),
        ("m_smooth_min", smath(0.6, 0.75, 0.5, 12.0)),
        ("m_smooth_max", smath(0.6, 0.75, 0.5, 13.0)),
        ("m_log_base", smath(12.0, 3.0, 0.0, 14.0)),
    ];
    let n = cases.len();
    let meshes: Vec<Mesh> = (0..n).map(|i| {
        let cx = (i as f64) * 2.0;
        Mesh::new(
            &format!("Q{i}"),
            vec![[cx - 1.0, -2.0, 0.0], [cx + 1.0, -2.0, 0.0], [cx + 1.0, 2.0, 0.0], [cx - 1.0, 2.0, 0.0]],
            vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
        )
    }).collect();
    let objs: Vec<GpuPathTraceObject<'_>> = meshes.iter().map(|mesh| GpuPathTraceObject {
        mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0,
    }).collect();
    let trees: Vec<ShaderNodeTree> = cases.iter().map(|(_, t)| t.clone()).collect();
    let imgs: Vec<Option<_>> = vec![None; n];
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
    let cx = (n as f32) - 1.0;
    let w = (n * 8) as u32;
    let cfg = GpuPathTraceConfig {
        width: w, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 231,
        cam_pos: [cx, 0.0, 100.0], cam_target: [cx, 0.0, 0.0],
        fov_deg: 2.0 * (0.01f32).atan().to_degrees(),
        aperture: 0.0, focus_dist: 100.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let hdr = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &trees, &imgs, &[], Some(&env_b))?;
    let mut s = String::from("{");
    for (i, (k, _)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        let v = hdr.color[4 * (w as usize) + i * 8 + 4];
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}

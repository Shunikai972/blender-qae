//! Wave 232 differential harness: Cycles `VectorRotate` (`AXIS_ANGLE`, `X`/`Y`/`Z`, `EULER_XYZ`, `Center`, `Invert`),
//! `CombineColor` / `SeparateColor` (`HSV`, `HSL`), and `MapRange` (`FLOAT_VECTOR`, `LINEAR`/`STEPPED`/`SMOOTHSTEP`/`SMOOTHERSTEP` + `Clamp`).
//! All 16 trees execute in one single Vulkan dispatch on contiguous quads `[2i-1, 2i+1]`.

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject,
};

fn emit_shifted(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_node: &str) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "off".into(), kind: K::RgbConstant { rgb: [4.0, 4.0, 4.0] } });
    nodes.push(ShaderNode { id: "bt".into(), kind: K::ValueFloat { value: 7.0 } });
    nodes.push(ShaderNode { id: "cl".into(), kind: K::ValueFloat { value: 0.0 } });
    nodes.push(ShaderNode { id: "sh".into(), kind: K::MixColor { factor: 1.0, a: [0.0; 3], b: [4.0; 3] } });
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    links.push(ShaderLink { from: out_node.into(), to: "sh".into(), to_socket: "A".into() });
    links.push(ShaderLink { from: "off".into(), to: "sh".into(), to_socket: "B".into() });
    links.push(ShaderLink { from: "bt".into(), to: "sh".into(), to_socket: "Blend Type".into() });
    links.push(ShaderLink { from: "cl".into(), to: "sh".into(), to_socket: "Clamp Result".into() });
    links.push(ShaderLink { from: "sh".into(), to: "em".into(), to_socket: "Color".into() });
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn vrot(v: [f32; 3], ctr: [f32; 3], ax: [f32; 3], euler: [f32; 3], ang: f32, rt: f32, inv: f32) -> ShaderNodeTree {
    let nodes = vec![
        ShaderNode { id: "v".into(), kind: K::CombineXyz { x: v[0], y: v[1], z: v[2] } },
        ShaderNode { id: "c".into(), kind: K::CombineXyz { x: ctr[0], y: ctr[1], z: ctr[2] } },
        ShaderNode { id: "ax".into(), kind: K::CombineXyz { x: ax[0], y: ax[1], z: ax[2] } },
        ShaderNode { id: "eu".into(), kind: K::CombineXyz { x: euler[0], y: euler[1], z: euler[2] } },
        ShaderNode { id: "an".into(), kind: K::ValueFloat { value: ang } },
        ShaderNode { id: "rt".into(), kind: K::ValueFloat { value: rt } },
        ShaderNode { id: "iv".into(), kind: K::ValueFloat { value: inv } },
        ShaderNode { id: "vr".into(), kind: K::VectorRotate { angle_rad: ang } },
    ];
    let links = vec![
        ShaderLink { from: "v".into(), to: "vr".into(), to_socket: "Vector".into() },
        ShaderLink { from: "c".into(), to: "vr".into(), to_socket: "Center".into() },
        ShaderLink { from: "ax".into(), to: "vr".into(), to_socket: "Axis".into() },
        ShaderLink { from: "eu".into(), to: "vr".into(), to_socket: "Rotation".into() },
        ShaderLink { from: "an".into(), to: "vr".into(), to_socket: "Angle".into() },
        ShaderLink { from: "rt".into(), to: "vr".into(), to_socket: "Rotate Type".into() },
        ShaderLink { from: "iv".into(), to: "vr".into(), to_socket: "Invert".into() },
    ];
    emit_shifted(nodes, links, "vr")
}

fn comb_col(c: [f32; 3], cm: f32) -> ShaderNodeTree {
    let nodes = vec![
        ShaderNode { id: "cm".into(), kind: K::ValueFloat { value: cm } },
        ShaderNode { id: "cc".into(), kind: K::CombineColor { r: c[0], g: c[1], b: c[2] } },
    ];
    let links = vec![ShaderLink { from: "cm".into(), to: "cc".into(), to_socket: "Color Mode".into() }];
    emit_shifted(nodes, links, "cc")
}

fn sep_col(rgb: [f32; 3], cm: f32) -> ShaderNodeTree {
    let nodes = vec![
        ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb } },
        ShaderNode { id: "cm".into(), kind: K::ValueFloat { value: cm } },
        ShaderNode { id: "s0".into(), kind: K::SeparateColor { channel: 0 } },
        ShaderNode { id: "s1".into(), kind: K::SeparateColor { channel: 1 } },
        ShaderNode { id: "s2".into(), kind: K::SeparateColor { channel: 2 } },
        ShaderNode { id: "out".into(), kind: K::CombineColor { r: 0.0, g: 0.0, b: 0.0 } },
    ];
    let links = vec![
        ShaderLink { from: "c".into(), to: "s0".into(), to_socket: "Color".into() },
        ShaderLink { from: "cm".into(), to: "s0".into(), to_socket: "Color Mode".into() },
        ShaderLink { from: "c".into(), to: "s1".into(), to_socket: "Color".into() },
        ShaderLink { from: "cm".into(), to: "s1".into(), to_socket: "Color Mode".into() },
        ShaderLink { from: "c".into(), to: "s2".into(), to_socket: "Color".into() },
        ShaderLink { from: "cm".into(), to: "s2".into(), to_socket: "Color Mode".into() },
        ShaderLink { from: "s0".into(), to: "out".into(), to_socket: "Red".into() },
        ShaderLink { from: "s1".into(), to: "out".into(), to_socket: "Green".into() },
        ShaderLink { from: "s2".into(), to: "out".into(), to_socket: "Blue".into() },
    ];
    emit_shifted(nodes, links, "out")
}

fn mrange_vec(v: [f32; 3], fmn: [f32; 3], fmx: [f32; 3], tmn: [f32; 3], tmx: [f32; 3], st: [f32; 3], rt: f32, cl: f32) -> ShaderNodeTree {
    let nodes = vec![
        ShaderNode { id: "v".into(), kind: K::CombineXyz { x: v[0], y: v[1], z: v[2] } },
        ShaderNode { id: "fmn".into(), kind: K::CombineXyz { x: fmn[0], y: fmn[1], z: fmn[2] } },
        ShaderNode { id: "fmx".into(), kind: K::CombineXyz { x: fmx[0], y: fmx[1], z: fmx[2] } },
        ShaderNode { id: "tmn".into(), kind: K::CombineXyz { x: tmn[0], y: tmn[1], z: tmn[2] } },
        ShaderNode { id: "tmx".into(), kind: K::CombineXyz { x: tmx[0], y: tmx[1], z: tmx[2] } },
        ShaderNode { id: "st".into(), kind: K::CombineXyz { x: st[0], y: st[1], z: st[2] } },
        ShaderNode { id: "vm".into(), kind: K::ValueFloat { value: 1.0 } },
        ShaderNode { id: "rt".into(), kind: K::ValueFloat { value: rt } },
        ShaderNode { id: "clm".into(), kind: K::ValueFloat { value: cl } },
        ShaderNode { id: "mr".into(), kind: K::MapRange { from_min: 0.0, from_max: 1.0, to_min: 0.0, to_max: 1.0 } },
    ];
    let links = vec![
        ShaderLink { from: "v".into(), to: "mr".into(), to_socket: "Vector".into() },
        ShaderLink { from: "vm".into(), to: "mr".into(), to_socket: "Vector Mode".into() },
        ShaderLink { from: "fmn".into(), to: "mr".into(), to_socket: "From Min".into() },
        ShaderLink { from: "fmx".into(), to: "mr".into(), to_socket: "From Max".into() },
        ShaderLink { from: "tmn".into(), to: "mr".into(), to_socket: "To Min".into() },
        ShaderLink { from: "tmx".into(), to: "mr".into(), to_socket: "To Max".into() },
        ShaderLink { from: "st".into(), to: "mr".into(), to_socket: "Steps".into() },
        ShaderLink { from: "rt".into(), to: "mr".into(), to_socket: "Range Type".into() },
        ShaderLink { from: "clm".into(), to: "mr".into(), to_socket: "Clamp".into() },
    ];
    emit_shifted(nodes, links, "mr")
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave232_rot_color_range <out.json>".into());
    }
    let cases = vec![
        ("vrot_axis_angle", vrot([1.2, -0.5, 0.8], [0.2, 0.1, -0.3], [1.0, 2.0, -0.5], [0.0; 3], 0.9, 0.0, 0.0)),
        ("vrot_axis_inv", vrot([1.2, -0.5, 0.8], [0.2, 0.1, -0.3], [1.0, 2.0, -0.5], [0.0; 3], 0.9, 0.0, 1.0)),
        ("vrot_x", vrot([1.2, -0.5, 0.8], [0.1, -0.2, 0.3], [0.0; 3], [0.0; 3], 1.1, 1.0, 0.0)),
        ("vrot_y", vrot([1.2, -0.5, 0.8], [0.1, -0.2, 0.3], [0.0; 3], [0.0; 3], 0.7, 2.0, 0.0)),
        ("vrot_z", vrot([1.2, -0.5, 0.8], [0.1, -0.2, 0.3], [0.0; 3], [0.0; 3], -0.6, 3.0, 0.0)),
        ("vrot_euler", vrot([1.2, -0.5, 0.8], [0.2, 0.1, -0.3], [0.0; 3], [0.4, -0.7, 1.2], 0.0, 4.0, 0.0)),
        ("vrot_euler_inv", vrot([1.2, -0.5, 0.8], [0.2, 0.1, -0.3], [0.0; 3], [0.4, -0.7, 1.2], 0.0, 4.0, 1.0)),
        ("comb_hsv", comb_col([0.62, 0.75, 0.85], 1.0)),
        ("comb_hsl", comb_col([0.18, 0.65, 0.45], 2.0)),
        ("sep_hsv", sep_col([0.17, 0.82, 0.41], 1.0)),
        ("sep_hsl", sep_col([0.17, 0.82, 0.41], 2.0)),
        ("mrv_linear_noclamp", mrange_vec([1.4, -0.2, 0.5], [0.0; 3], [1.0; 3], [0.2, 0.5, -1.0], [1.2, 2.5, 1.0], [4.0; 3], 0.0, 0.0)),
        ("mrv_linear_clamp", mrange_vec([1.4, -0.2, 0.5], [0.0; 3], [1.0; 3], [0.2, 0.5, -1.0], [1.2, 2.5, 1.0], [4.0; 3], 0.0, 1.0)),
        ("mrv_stepped", mrange_vec([0.23, 0.67, 0.88], [0.0; 3], [1.0; 3], [-0.5, 0.0, 1.0], [1.5, 2.0, 3.0], [3.0, 4.0, 5.0], 1.0, 1.0)),
        ("mrv_smoothstep", mrange_vec([0.25, 0.7, 1.2], [0.0; 3], [1.0; 3], [0.0, 1.0, -1.0], [2.0, 0.0, 1.0], [4.0; 3], 2.0, 1.0)),
        ("mrv_smootherstep", mrange_vec([0.25, 0.7, 0.45], [0.0; 3], [1.0; 3], [0.0, 1.0, -1.0], [2.0, 0.0, 1.0], [4.0; 3], 3.0, 1.0)),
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
        width: w, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 232,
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

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_lights, GpuPathTraceConfig, GpuPathTraceObject,
};

fn plane_uv() -> Mesh {
    let mut m = Mesh::new(
        "P",
        vec![[-2.0, 0.0, -2.0], [2.0, 0.0, -2.0], [2.0, 0.0, 2.0], [-2.0, 0.0, 2.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    );
    m.uv_layers.push(aether_geometry::UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]],
    });
    m
}

fn emit_node(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_id: &str, remap: bool) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    if remap {
        nodes.push(ShaderNode { id: "vm".into(), kind: K::ValueFloat { value: 1.0 } });
        nodes.push(ShaderNode { id: "f0".into(), kind: K::ValueFloat { value: -2.0 } });
        nodes.push(ShaderNode { id: "f1".into(), kind: K::ValueFloat { value: 2.0 } });
        nodes.push(ShaderNode { id: "t0".into(), kind: K::ValueFloat { value: 0.0 } });
        nodes.push(ShaderNode { id: "t1".into(), kind: K::ValueFloat { value: 1.0 } });
        nodes.push(ShaderNode { id: "mr".into(), kind: K::MapRange { from_min: -2.0, from_max: 2.0, to_min: 0.0, to_max: 1.0 } });
        links.push(ShaderLink { from: "vm".into(), to: "mr".into(), to_socket: "Vector Mode".into() });
        links.push(ShaderLink { from: out_id.into(), to: "mr".into(), to_socket: "Vector".into() });
        links.push(ShaderLink { from: "f0".into(), to: "mr".into(), to_socket: "From Min".into() });
        links.push(ShaderLink { from: "f1".into(), to: "mr".into(), to_socket: "From Max".into() });
        links.push(ShaderLink { from: "t0".into(), to: "mr".into(), to_socket: "To Min".into() });
        links.push(ShaderLink { from: "t1".into(), to: "mr".into(), to_socket: "To Max".into() });
        links.push(ShaderLink { from: "mr".into(), to: "em".into(), to_socket: "Color".into() });
    } else {
        links.push(ShaderLink { from: out_id.into(), to: "em".into(), to_socket: "Color".into() });
    }
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn unary_math(k: K, x: f32, remap: bool) -> ShaderNodeTree {
    emit_node(
        vec![
            ShaderNode { id: "x".into(), kind: K::ValueFloat { value: x } },
            ShaderNode { id: "m".into(), kind: k },
        ],
        vec![ShaderLink { from: "x".into(), to: "m".into(), to_socket: "Value".into() }],
        "m",
        remap,
    )
}

fn binary_math(k: K, x: f32, y: f32, remap: bool) -> ShaderNodeTree {
    emit_node(
        vec![
            ShaderNode { id: "x".into(), kind: K::ValueFloat { value: x } },
            ShaderNode { id: "y".into(), kind: K::ValueFloat { value: y } },
            ShaderNode { id: "m".into(), kind: k },
        ],
        vec![
            ShaderLink { from: "x".into(), to: "m".into(), to_socket: "Value".into() },
            ShaderLink { from: "y".into(), to: "m".into(), to_socket: "Value2".into() },
        ],
        "m",
        remap,
    )
}

fn main() {
    let pl = plane_uv();
    let obj = GpuPathTraceObject { mesh: &pl, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let cfg = GpuPathTraceConfig {
        width: 4, height: 4, samples_per_pixel: 4, max_bounces: 1, seed: 256,
        cam_pos: [0.0, -3.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 2.0,
        aperture: 0.0, focus_dist: 3.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let run = |t: ShaderNodeTree| -> [f32; 3] {
        render_gpu_shader_trees_hdr_lights(&[obj.clone()], &cfg, None, &[t], &[None], &[], true).unwrap().color[2 * 4 + 2]
    };

    let cases: Vec<(&str, [f32; 3])> = vec![
        ("mix_float", run(emit_node(vec![ShaderNode { id: "m".into(), kind: K::MixFloat { a: 0.2, b: 0.8, factor: 0.25 } }], vec![], "m", false))),
        ("math_floor_neg", run(unary_math(K::MathFloor, -1.2, true))),
        ("math_ceil", run(unary_math(K::MathCeil, 1.2, false))),
        ("math_round_neg_half", run(unary_math(K::MathRound, -0.5, true))),
        ("math_round_pos_half", run(unary_math(K::MathRound, 1.5, false))),
        ("math_log_base2", run(binary_math(K::MathLog, 8.0, 2.0, false))),
        ("math_log_neg", run(binary_math(K::MathLog, -1.0, 2.0, false))),
        ("math_negate", run(unary_math(K::MathNegate, 0.7, true))),
        ("math_sign_neg", run(unary_math(K::MathSign, -0.4, true))),
        ("math_sign_zero", run(unary_math(K::MathSign, 0.0, true))),
        ("math_sign_pos", run(unary_math(K::MathSign, 0.4, true))),
        ("math_snap", run(unary_math(K::MathSnap { increment: 0.25 }, 1.37, false))),
        ("math_pingpong_pos", run(unary_math(K::MathPingPong { scale: 1.0 }, 2.7, false))),
        ("math_pingpong_neg", run(unary_math(K::MathPingPong { scale: 1.0 }, -0.3, false))),
        ("math_fract_neg", run(unary_math(K::MathFract, -0.3, false))),
        ("math_atan2", run(binary_math(K::MathAtan2, 1.0, 1.0, false))),
        ("math_tan", run(unary_math(K::MathTan, 0.5, false))),
        ("math_degrees", run(unary_math(K::MathDegrees, std::f32::consts::FRAC_PI_4, false))),
        ("math_radians", run(unary_math(K::MathRadians, 90.0, false))),
        ("math_smoothstep", run(unary_math(K::MathSmoothstep { edge0: 0.2, edge1: 0.8 }, 0.35, false))),
        ("comb_sep_xyz", run(emit_node(
            vec![
                ShaderNode { id: "c".into(), kind: K::CombineXyz { x: 0.2, y: 0.7, z: 0.4 } },
                ShaderNode { id: "s".into(), kind: K::SeparateXyz { axis: 1 } },
            ],
            vec![ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Vector".into() }],
            "s", false,
        ))),
        ("vec_normalize", run(emit_node(
            vec![
                ShaderNode { id: "c".into(), kind: K::CombineXyz { x: 3.0, y: 4.0, z: 0.0 } },
                ShaderNode { id: "n".into(), kind: K::VectorMathNormalize },
            ],
            vec![ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Vector".into() }],
            "n", false,
        ))),
        ("vec_length", run(emit_node(
            vec![
                ShaderNode { id: "c".into(), kind: K::CombineXyz { x: 3.0, y: 4.0, z: 0.0 } },
                ShaderNode { id: "l".into(), kind: K::VectorMathLength },
            ],
            vec![ShaderLink { from: "c".into(), to: "l".into(), to_socket: "Vector".into() }],
            "l", false,
        ))),
        ("uv_map", run(emit_node(vec![ShaderNode { id: "u".into(), kind: K::UvMap }], vec![], "u", false))),
        ("vertex_color", run(emit_node(vec![ShaderNode { id: "v".into(), kind: K::VertexColor { color: [0.2, 0.5, 0.8] } }], vec![], "v", false))),
    ];
    let parts: Vec<String> = cases
        .iter()
        .map(|(k, v)| format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]))
        .collect();
    println!("{{{}}}", parts.join(","));
}

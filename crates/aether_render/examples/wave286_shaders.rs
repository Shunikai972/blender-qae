use aether_geometry::{AttributeValues, CustomAttribute, Face, Mesh, UvLayer};
use aether_materials::{
    flatten_shader_node_groups_with_defaults, ShaderGroupDef, ShaderGroupInputDefault, ShaderLink,
    ShaderNode, ShaderNodeKind as K, ShaderNodeTree,
};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_aov, render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig,
    GpuPathTraceObject,
};
use std::collections::BTreeMap;

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

fn make_attr_quad() -> Mesh {
    let mut m = Mesh::new(
        "Q",
        vec![
            [-2.0, 0.0, -2.0],
            [2.0, 0.0, -2.0],
            [2.0, 0.0, 2.0],
            [-2.0, 0.0, 2.0],
        ],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    m.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
    });
    m.uv_layers.push(UvLayer {
        name: "UVTips".into(),
        face_corner_uvs: vec![vec![[0.1, 0.2], [0.9, 0.2], [0.9, 0.8], [0.1, 0.8]]],
    });
    // BTreeMap sorts alphabetically, so "ColA" is active fallback first.
    m.vertex_colors.insert(
        "ColA".into(),
        vec![
            [0.9, 0.2, 0.1, 0.75],
            [0.1, 0.8, 0.3, 0.25],
            [0.2, 0.3, 0.9, 0.50],
            [0.7, 0.7, 0.2, 0.90],
        ],
    );
    m.vertex_colors.insert(
        "ColB".into(),
        vec![
            [0.2, 0.6, 0.8, 0.4],
            [0.9, 0.5, 0.1, 0.8],
            [0.4, 0.1, 0.7, 0.2],
            [0.3, 0.9, 0.5, 0.6],
        ],
    );
    m.custom_attributes.push(CustomAttribute {
        name: "w_val".into(),
        domain: "POINT".into(),
        values: AttributeValues::Float(vec![0.1, 0.3, 0.7, 0.9]),
    });
    m.custom_attributes.push(CustomAttribute {
        name: "v_dir".into(),
        domain: "POINT".into(),
        values: AttributeValues::Vec3(vec![
            [0.1, 0.2, 0.9],
            [0.8, 0.2, 0.3],
            [0.2, 0.9, 0.4],
            [0.5, 0.5, 0.1],
        ]),
    });
    m
}

fn emit(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_id: &str) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    links.push(ShaderLink { from: out_id.into(), to: "em".into(), to_socket: "Color".into() });
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn main() {
    let quad = make_attr_quad();
    let cfg_center = GpuPathTraceConfig {
        width: 4, height: 4, samples_per_pixel: 4, max_bounces: 4, seed: 286,
        cam_pos: [0.0, -3.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 0.05,
        aperture: 0.0, focus_dist: 3.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let cfg_off = GpuPathTraceConfig {
        cam_pos: [0.35, -3.0, -0.25], cam_target: [0.35, 0.0, -0.25], ..cfg_center
    };
    let sun_dir = norm3([0.3, -0.8, 0.5]);
    let cfg_sun = GpuPathTraceConfig {
        samples_per_pixel: 1, max_bounces: 1, sun_dir, sun_intensity: 2.0, ..cfg_center
    };
    let run = |label: &str, cfg: &GpuPathTraceConfig, t: ShaderNodeTree| -> [f32; 3] {
        let t0 = std::time::Instant::now();
        let obj = GpuPathTraceObject { mesh: &quad, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
        let px = render_gpu_shader_trees_hdr_black_world(&[obj], cfg, None, &[t], &[None])
            .unwrap()
            .color[2 * 4 + 2];
        eprintln!("[w286] {label}: {:.2}s", t0.elapsed().as_secs_f32());
        px
    };

    // 1. ShaderNodeAttribute
    let attr_case = |label: &str, name: &str, mode: f32| {
        run(label, &cfg_off, emit(
            vec![
                ShaderNode { id: "om".into(), kind: K::ValueFloat { value: mode } },
                ShaderNode { id: "at".into(), kind: K::Attribute { name: name.into(), domain: "GEOMETRY".into() } },
            ],
            vec![ShaderLink { from: "om".into(), to: "at".into(), to_socket: "Output".into() }],
            "at",
        ))
    };

    // 2. ShaderNodeBsdfMetallic (F82 / Physical Conductor, Multi-GGX / GGX, Anisotropy)
    let metallic_case = |label: &str, fresnel_t: f32, dist: f32, aniso: f32, rot: f32| {
        run(label, &cfg_sun, ShaderNodeTree {
            nodes: vec![
                ShaderNode { id: "bc".into(), kind: K::RgbConstant { rgb: [0.9, 0.65, 0.25] } },
                ShaderNode { id: "et".into(), kind: K::RgbConstant { rgb: [0.7, 0.85, 0.95] } },
                ShaderNode { id: "ior".into(), kind: K::CombineXyz { x: 0.18, y: 0.42, z: 1.37 } },
                ShaderNode { id: "ext".into(), kind: K::CombineXyz { x: 3.42, y: 2.35, z: 1.77 } },
                ShaderNode { id: "ft".into(), kind: K::ValueFloat { value: fresnel_t } },
                ShaderNode { id: "ds".into(), kind: K::ValueFloat { value: dist } },
                ShaderNode { id: "an".into(), kind: K::ValueFloat { value: aniso } },
                ShaderNode { id: "rt".into(), kind: K::ValueFloat { value: rot } },
                ShaderNode { id: "bm".into(), kind: K::BsdfMetallic { metallic: 1.0, roughness: 0.35 } },
            ],
            links: vec![
                ShaderLink { from: "bc".into(), to: "bm".into(), to_socket: "Base Color".into() },
                ShaderLink { from: "et".into(), to: "bm".into(), to_socket: "Edge Tint".into() },
                ShaderLink { from: "ior".into(), to: "bm".into(), to_socket: "IOR".into() },
                ShaderLink { from: "ext".into(), to: "bm".into(), to_socket: "Extinction".into() },
                ShaderLink { from: "ft".into(), to: "bm".into(), to_socket: "Fresnel Type".into() },
                ShaderLink { from: "ds".into(), to: "bm".into(), to_socket: "Distribution".into() },
                ShaderLink { from: "an".into(), to: "bm".into(), to_socket: "Anisotropy".into() },
                ShaderLink { from: "rt".into(), to: "bm".into(), to_socket: "Rotation".into() },
            ],
            output_node: Some("bm".into()),
            ..Default::default()
        })
    };

    // 3. ShaderNodeGroup (3-level nested + unlinked socket default) & 4. ShaderNodeCustomGroup (2-level)
    let defs = BTreeMap::from([
        ("L3".into(), ShaderGroupDef {
            name: "L3".into(),
            tree: ShaderNodeTree {
                nodes: vec![ShaderNode { id: "add".into(), kind: K::MathAdd { constant: 0.0 } }],
                links: vec![], output_node: Some("add".into()), ..Default::default()
            },
            input_map: BTreeMap::from([
                ("A".into(), ("add".into(), "Value".into())),
                ("B".into(), ("add".into(), "Value2".into())),
            ]),
            output_node: "add".into(),
        }),
        ("L2".into(), ShaderGroupDef {
            name: "L2".into(),
            tree: ShaderNodeTree {
                nodes: vec![
                    ShaderNode { id: "sub".into(), kind: K::Group { group_name: "L3".into() } },
                    ShaderNode { id: "mul".into(), kind: K::MathMultiply { constant: 1.5 } },
                ],
                links: vec![ShaderLink { from: "sub".into(), to: "mul".into(), to_socket: "Value".into() }],
                output_node: Some("mul".into()), ..Default::default()
            },
            input_map: BTreeMap::from([("X".into(), ("sub".into(), "A".into()))]),
            output_node: "mul".into(),
        }),
        ("L1".into(), ShaderGroupDef {
            name: "L1".into(),
            tree: ShaderNodeTree {
                nodes: vec![ShaderNode { id: "mid".into(), kind: K::Group { group_name: "L2".into() } }],
                links: vec![], output_node: Some("mid".into()), ..Default::default()
            },
            input_map: BTreeMap::from([("Val".into(), ("mid".into(), "X".into()))]),
            output_node: "mid".into(),
        }),
        ("CGInner".into(), ShaderGroupDef {
            name: "CGInner".into(),
            tree: ShaderNodeTree {
                nodes: vec![ShaderNode { id: "mul".into(), kind: K::MathMultiply { constant: 2.0 } }],
                links: vec![], output_node: Some("mul".into()), ..Default::default()
            },
            input_map: BTreeMap::from([("In".into(), ("mul".into(), "Value".into()))]),
            output_node: "mul".into(),
        }),
        ("CGOuter".into(), ShaderGroupDef {
            name: "CGOuter".into(),
            tree: ShaderNodeTree {
                nodes: vec![
                    ShaderNode { id: "add".into(), kind: K::MathAdd { constant: 0.15 } },
                    ShaderNode { id: "cg".into(), kind: K::CustomGroup { group_name: "CGInner".into() } },
                ],
                links: vec![ShaderLink { from: "add".into(), to: "cg".into(), to_socket: "In".into() }],
                output_node: Some("cg".into()), ..Default::default()
            },
            input_map: BTreeMap::from([("Val".into(), ("add".into(), "Value".into()))]),
            output_node: "cg".into(),
        }),
    ]);
    let group_defaults = BTreeMap::from([(
        "L3".into(),
        BTreeMap::from([("B".into(), ShaderGroupInputDefault::Float(0.25))]),
    )]);
    let grp_root = emit(
        vec![
            ShaderNode { id: "v".into(), kind: K::ValueFloat { value: 0.35 } },
            ShaderNode { id: "g".into(), kind: K::Group { group_name: "L1".into() } },
        ],
        vec![ShaderLink { from: "v".into(), to: "g".into(), to_socket: "Val".into() }],
        "g",
    );
    let group_nested = run("group_nested", &cfg_center, flatten_shader_node_groups_with_defaults(&grp_root, &defs, &[], &group_defaults, 8).unwrap());
    let cgrp_root = emit(
        vec![
            ShaderNode { id: "v".into(), kind: K::ValueFloat { value: 0.30 } },
            ShaderNode { id: "cg".into(), kind: K::CustomGroup { group_name: "CGOuter".into() } },
        ],
        vec![ShaderLink { from: "v".into(), to: "cg".into(), to_socket: "Val".into() }],
        "cg",
    );
    let custom_group = run("custom_group", &cfg_center, flatten_shader_node_groups_with_defaults(&cgrp_root, &defs, &[], &group_defaults, 8).unwrap());

    // 5. ShaderNodeEeveeSpecular (exact GLSL direct diffuse + single-scatter GGX + clearcoat + unattenuated emissive)
    let eevee_spec = run("eevee_spec", &cfg_sun, ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "em".into(), kind: K::RgbConstant { rgb: [0.1, 0.05, 0.02] } },
            ShaderNode { id: "cc".into(), kind: K::ValueFloat { value: 0.8 } },
            ShaderNode { id: "ccr".into(), kind: K::ValueFloat { value: 0.2 } },
            ShaderNode { id: "es".into(), kind: K::EeveeSpecular { base_color: [0.6, 0.3, 0.2], specular: [0.08, 0.05, 0.04], roughness: 0.35 } },
        ],
        links: vec![
            ShaderLink { from: "em".into(), to: "es".into(), to_socket: "Emissive Color".into() },
            ShaderLink { from: "cc".into(), to: "es".into(), to_socket: "Clear Coat".into() },
            ShaderLink { from: "ccr".into(), to: "es".into(), to_socket: "Clear Coat Roughness".into() },
        ],
        output_node: Some("es".into()),
        ..Default::default()
    });

    // 6. ShaderNodeLightFalloff (unlinked Ray Length -> real ri.ray_len = 3.0)
    let lf_case = |label: &str, mode: f32| {
        run(label, &cfg_center, emit(
            vec![
                ShaderNode { id: "st".into(), kind: K::ValueFloat { value: 2.0 } },
                ShaderNode { id: "sm".into(), kind: K::ValueFloat { value: 1.5 } },
                ShaderNode { id: "md".into(), kind: K::ValueFloat { value: mode } },
                ShaderNode { id: "lf".into(), kind: K::LightFalloff { smooth: 1.5 } },
            ],
            vec![
                ShaderLink { from: "st".into(), to: "lf".into(), to_socket: "Strength".into() },
                ShaderLink { from: "sm".into(), to: "lf".into(), to_socket: "Smooth".into() },
                ShaderLink { from: "md".into(), to: "lf".into(), to_socket: "Falloff Type".into() },
            ],
            "lf",
        ))
    };

    // 7. ShaderNodeOutputAOV (Color + Value alongside beauty shader)
    let aov_tree = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "bcol".into(), kind: K::RgbConstant { rgb: [0.2, 0.4, 0.6] } },
            ShaderNode { id: "bsdf".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
            ShaderNode { id: "ac".into(), kind: K::RgbConstant { rgb: [1.4, 0.35, 0.72] } },
            ShaderNode { id: "av".into(), kind: K::ValueFloat { value: 0.625 } },
            ShaderNode { id: "aov_c".into(), kind: K::OutputAov { name: "aov_col".into(), is_color: true } },
            ShaderNode { id: "aov_v".into(), kind: K::OutputAov { name: "aov_val".into(), is_color: false } },
        ],
        links: vec![
            ShaderLink { from: "bcol".into(), to: "bsdf".into(), to_socket: "Color".into() },
            ShaderLink { from: "ac".into(), to: "aov_c".into(), to_socket: "Color".into() },
            ShaderLink { from: "bsdf".into(), to: "aov_c".into(), to_socket: "Surface".into() },
            ShaderLink { from: "av".into(), to: "aov_v".into(), to_socket: "Value".into() },
        ],
        output_node: Some("bsdf".into()),
        ..Default::default()
    };
    let obj_q = GpuPathTraceObject { mesh: &quad, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let aov_beauty = run("aov_beauty", &cfg_center, aov_tree.clone());
    let t_aov = std::time::Instant::now();
    let aov_color = render_gpu_shader_trees_hdr_aov(&[obj_q.clone()], &cfg_center, None, &[aov_tree.clone()], &[None], "aov_col", true).unwrap().color[2 * 4 + 2];
    eprintln!("[w286] aov_color: {:.2}s", t_aov.elapsed().as_secs_f32());
    let t_aov2 = std::time::Instant::now();
    let aov_value = render_gpu_shader_trees_hdr_aov(&[obj_q], &cfg_center, None, &[aov_tree], &[None], "aov_val", true).unwrap().color[2 * 4 + 2];
    eprintln!("[w286] aov_value: {:.2}s", t_aov2.elapsed().as_secs_f32());

    // 8. ShaderNodeOutputLight (Surface passthrough)
    let out_light = run("output_light", &cfg_center, ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "em".into(), kind: K::Emission { color: [0.8, 0.4, 0.2], strength: 2.5 } },
            ShaderNode { id: "ol".into(), kind: K::OutputLight },
        ],
        links: vec![ShaderLink { from: "em".into(), to: "ol".into(), to_socket: "Surface".into() }],
        output_node: Some("ol".into()),
        ..Default::default()
    });

    // 9. ShaderNodeOutputLineStyle (MULTIPLY blend_type=2, color_fac=0.6, alpha_fac=0.4)
    let ls_case = |label: &str, mode: f32| {
        run(label, &cfg_center, emit(
            vec![
                ShaderNode { id: "bc".into(), kind: K::RgbConstant { rgb: [0.8, 0.4, 0.2] } },
                ShaderNode { id: "om".into(), kind: K::ValueFloat { value: mode } },
                ShaderNode { id: "ls".into(), kind: K::OutputLineStyle {
                    color: [0.5, 0.9, 0.3], color_fac: 0.6, alpha: 0.25, alpha_fac: 0.4,
                    blend_type: 2, use_clamp: true,
                } },
            ],
            vec![
                ShaderLink { from: "bc".into(), to: "ls".into(), to_socket: "Base Color".into() },
                ShaderLink { from: "om".into(), to: "ls".into(), to_socket: "Output".into() },
            ],
            "ls",
        ))
    };

    // 10. ShaderNodeScript (honest fail-closed BLOCKED check)
    let script_err = {
        let obj = GpuPathTraceObject { mesh: &quad, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
        let t = ShaderNodeTree {
            nodes: vec![ShaderNode { id: "sc".into(), kind: K::Script { name: "test.osl".into() } }],
            links: vec![], output_node: Some("sc".into()), ..Default::default()
        };
        render_gpu_shader_trees_hdr_black_world(&[obj], &cfg_center, None, &[t], &[None]).unwrap_err()
    };

    // 11. ShaderNodeShaderToRGB (Diffuse + Emission)
    let s2rgb_diff = run("s2rgb_diffuse", &cfg_sun, emit(
        vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.7, 0.4, 0.2] } },
            ShaderNode { id: "df".into(), kind: K::BsdfDiffuse { roughness: 0.0 } },
            ShaderNode { id: "s2".into(), kind: K::ShaderToRgb },
        ],
        vec![
            ShaderLink { from: "c".into(), to: "df".into(), to_socket: "Color".into() },
            ShaderLink { from: "df".into(), to: "s2".into(), to_socket: "Shader".into() },
        ],
        "s2",
    ));
    let s2rgb_emit = run("s2rgb_emission", &cfg_sun, emit(
        vec![
            ShaderNode { id: "em0".into(), kind: K::Emission { color: [0.9, 0.3, 0.1], strength: 1.5 } },
            ShaderNode { id: "s2".into(), kind: K::ShaderToRgb },
        ],
        vec![ShaderLink { from: "em0".into(), to: "s2".into(), to_socket: "Shader".into() }],
        "s2",
    ));

    // 12. ShaderNodeUVAlongStroke (use_tips=false -> UVMap, use_tips=true -> UVTips)
    let uv_stroke = |label: &str, use_tips: bool| {
        run(label, &cfg_off, emit(vec![ShaderNode { id: "u".into(), kind: K::UvAlongStroke { use_tips } }], vec![], "u"))
    };

    // 13. ShaderNodeVertexColor (named POINT Color/Alpha, CORNER Color/Alpha, active fallback, missing fallback)
    let vc_case = |label: &str, layer: &str, mode: f32, fallback: [f32; 3]| {
        run(label, &cfg_off, emit(
            vec![
                ShaderNode { id: "om".into(), kind: K::ValueFloat { value: mode } },
                ShaderNode { id: "vc".into(), kind: K::VertexColorAttr { layer_name: layer.into(), fallback } },
            ],
            vec![ShaderLink { from: "om".into(), to: "vc".into(), to_socket: "Output".into() }],
            "vc",
        ))
    };

    let rows: Vec<(&str, [f32; 3])> = vec![
        ("attr_float_col", attr_case("attr_float_col", "w_val", 0.0)),
        ("attr_float_fac", attr_case("attr_float_fac", "w_val", 1.0)),
        ("attr_vec3_col", attr_case("attr_vec3_col", "v_dir", 0.0)),
        ("attr_vec3_fac", attr_case("attr_vec3_fac", "v_dir", 1.0)),
        ("attr_rgba_col", attr_case("attr_rgba_col", "ColA", 0.0)),
        ("attr_rgba_alpha", attr_case("attr_rgba_alpha", "ColA", 2.0)),
        ("attr_missing_col", attr_case("attr_missing_col", "no_such_attr", 0.0)),
        ("attr_missing_alpha", attr_case("attr_missing_alpha", "no_such_attr", 2.0)),
        ("metallic_f82_multiggx", metallic_case("metallic_f82_multiggx", 0.0, 0.0, 0.0, 0.0)),
        ("metallic_f82_ggx", metallic_case("metallic_f82_ggx", 0.0, 1.0, 0.0, 0.0)),
        ("metallic_cond_multiggx", metallic_case("metallic_cond_multiggx", 1.0, 0.0, 0.0, 0.0)),
        ("metallic_cond_ggx", metallic_case("metallic_cond_ggx", 1.0, 1.0, 0.0, 0.0)),
        ("metallic_f82_aniso", metallic_case("metallic_f82_aniso", 0.0, 0.0, 0.6, 0.25)),
        ("group_nested", group_nested),
        ("custom_group", custom_group),
        ("eevee_specular", eevee_spec),
        ("lf_quad_smooth", lf_case("lf_quad_smooth", 0.0)),
        ("lf_lin_smooth", lf_case("lf_lin_smooth", 1.0)),
        ("lf_const_smooth", lf_case("lf_const_smooth", 2.0)),
        ("aov_beauty", aov_beauty),
        ("aov_color", aov_color),
        ("aov_value", aov_value),
        ("output_light", out_light),
        ("linestyle_col", ls_case("linestyle_col", 0.0)),
        ("linestyle_alpha", ls_case("linestyle_alpha", 1.0)),
        ("s2rgb_diffuse", s2rgb_diff),
        ("s2rgb_emission", s2rgb_emit),
        ("uv_stroke_body", uv_stroke("uv_stroke_body", false)),
        ("uv_stroke_tips", uv_stroke("uv_stroke_tips", true)),
        ("vc_corner_col", vc_case("vc_corner_col", "ColA", 0.0, [0.3, 0.2, 0.1])),
        ("vc_corner_alpha", vc_case("vc_corner_alpha", "ColA", 2.0, [0.3, 0.2, 0.1])),
        ("vc_point_col", vc_case("vc_point_col", "ColB", 0.0, [0.3, 0.2, 0.1])),
        ("vc_point_alpha", vc_case("vc_point_alpha", "ColB", 2.0, [0.3, 0.2, 0.1])),
        ("vc_active_fallback", vc_case("vc_active_fallback", "", 0.0, [0.3, 0.2, 0.1])),
        ("vc_missing_fallback", vc_case("vc_missing_fallback", "NoLayer", 0.0, [0.3, 0.2, 0.1])),
    ];
    let mut s = String::from("{");
    for (k, (name, v)) in rows.iter().enumerate() {
        if k > 0 { s.push(','); }
        s.push_str(&format!("\"{name}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    let esc_err = script_err.replace('\\', "\\\\").replace('"', "\\\"");
    s.push_str(&format!(",\"script_error\":\"{esc_err}\""));
    s.push('}');
    println!("{s}");
}

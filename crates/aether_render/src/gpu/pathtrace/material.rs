//! Typed color graphs compiled into the path-tracing compute shader.
//! UV images share a packed storage buffer. Indexing each image locally avoids atlas seam bleed.
use super::GpuTexture;

#[derive(Clone, Debug)]
pub enum ColorNode {
    Base,
    Rgb([f32; 3]),
    Image(usize),
    Multiply(usize, usize),
    Add(usize, usize),
    Mix { a: usize, b: usize, factor: f32 },
    Invert(usize),
    Checker { a: usize, b: usize, scale: f32 },
}
/// Nodes are in dependency order. The final node feeds the surface's base color.
#[derive(Clone, Debug, Default)]
pub struct ColorGraph(pub Vec<ColorNode>);

pub(super) fn compile(
    graphs: &[ColorGraph],
    textures: &[GpuTexture<'_>],
) -> Result<(String, Vec<u8>), String> {
    let mut atlas = vec![0; 4]; // also bound for untextured scenes
    let mut rects = Vec::new();
    for t in textures {
        let n = u64::from(t.width) * u64::from(t.height);
        if n == 0
            || n > 33_554_431
            || t.rgba8.len() != n as usize * 4
            || atlas.len() + t.rgba8.len() > 128 << 20
        {
            return Err("Invalid RGBA8 dimensions or oversized texture atlas".into());
        }
        rects.push((atlas.len() / 4, t.width, t.height));
        atlas.extend_from_slice(t.rgba8);
    }
    let mut code = String::from("switch id {\n");
    if graphs.len() > 1024 {
        return Err("Too many shader graphs".into());
    }
    for (id, g) in graphs.iter().enumerate() {
        if g.0.is_empty() {
            continue;
        }
        if g.0.len() > 128 {
            return Err("Color graph exceeds 128 nodes".into());
        }
        code.push_str(&format!("case {id}u: {{\n"));
        for (i, node) in g.0.iter().enumerate() {
            let input = |j: usize| {
                if j < i {
                    Ok(format!("n{j}"))
                } else {
                    Err("Missing or cyclic color input")
                }
            };
            let number = |x: f32| {
                if x.is_finite() {
                    Ok(format!("{x:?}f"))
                } else {
                    Err("Non-finite shader value")
                }
            };
            let expr = match *node {
                ColorNode::Base => "base".to_owned(),
                ColorNode::Rgb([r, g, b]) => {
                    format!("vec3f({},{},{})", number(r)?, number(g)?, number(b)?)
                }
                ColorNode::Image(index) => {
                    let (at, w, h) = rects.get(index).ok_or("Missing image texture")?;
                    format!("select(vec3f(1.0), sample_tex_rgb(uv,{at}u,{w}u,{h}u),has_uv)")
                }
                ColorNode::Multiply(a, b) => format!("{} * {}", input(a)?, input(b)?),
                ColorNode::Add(a, b) => format!("{} + {}", input(a)?, input(b)?),
                ColorNode::Invert(a) => format!("vec3f(1.0) - {}", input(a)?),
                ColorNode::Mix { a, b, factor } => format!(
                    "mix({},{},clamp({},0.0,1.0))",
                    input(a)?,
                    input(b)?,
                    number(factor)?
                ),
                ColorNode::Checker { a, b, scale } => format!(
                    "select({},{},(i32(floor(uv.x*{s}))+i32(floor(uv.y*{s})))%2 != 0)",
                    input(a)?,
                    input(b)?,
                    s = number(scale)?
                ),
            };
            code.push_str(&format!("let n{i} = {expr};\n"));
        }
        code.push_str(&format!(
            "return opaque(n{},defaults.x,defaults.y,defaults.z);\n}}\n",
            g.0.len() - 1
        ));
    }
    code.push_str("default: { return opaque(base,defaults.x,defaults.y,defaults.z); } }");
    Ok((code, atlas))
}
#[test]
fn rejects_bad_graphs() {
    assert!(compile(&[ColorGraph(vec![ColorNode::Invert(0)])], &[]).is_err());
    assert!(compile(&[ColorGraph(vec![ColorNode::Image(0)])], &[]).is_err());
    assert!(compile(&[ColorGraph(vec![ColorNode::Rgb([f32::NAN; 3])])], &[]).is_err());
}
#[test]
fn separate_uv_atlases_on_gpu() {
    use super::*;
    use aether_geometry::{Face, UvLayer};
    // 2x2 flat UV quad on XY plane z=0 covering [-1..1, -1..1].
    let mut quad = Mesh::new(
        "UvQuad",
        vec![
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ],
        vec![Face {
            vertices: vec![0, 1, 2, 3],
            material_index: 0,
            smooth: false,
        }],
    );
    quad.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
    });
    for v in &mut quad.vertices {
        v[0] = v[0] * 0.5 - 0.5;
    }
    let mut right = quad.clone();
    for v in &mut right.vertices {
        v[0] += 1.;
    }
    let tex = [
        GpuTexture {
            width: 1,
            height: 1,
            rgba8: &[255, 0, 0, 255],
        },
        GpuTexture {
            width: 2,
            height: 1,
            rgba8: &[0, 255, 0, 255, 0, 255, 0, 255],
        },
    ];
    let objs = [&quad, &right].map(|mesh| GpuPathTraceObject {
        mesh,
        albedo: [1.; 3],
        roughness: 1.,
        metallic: 0.,
        emission: 1.,
    });
    let graphs = [
        ColorGraph(vec![ColorNode::Image(0)]),
        ColorGraph(vec![
            ColorNode::Image(1),
            ColorNode::Rgb([0., 0., 1.]),
            ColorNode::Mix {
                a: 0,
                b: 1,
                factor: 0.25,
            },
        ]),
    ];
    let cfg = GpuPathTraceConfig {
        width: 64,
        height: 64,
        samples_per_pixel: 2,
        max_bounces: 1,
        seed: 123,
        cam_pos: [0.0, 0.0, 3.0],
        cam_target: [0.0, 0.0, 0.0],
        fov_deg: 40.0,
        aperture: 0.0,
        focus_dist: 3.0,
        sun_dir: [0.0, 0.0, 1.0],
        sun_intensity: 0.0,
        cam_pos_end: None,
        cam_target_end: None,
        fog_density: 0.0,
        fog_color: [0.5; 3],
        use_aces: false,
    };
    let buf = render_gpu_pathtrace_materials(&objs, &cfg, None, &tex, &graphs).unwrap();
    let pixel = |x: usize| &buf[(32 * 64 + x) * 4..(32 * 64 + x) * 4 + 4];
    assert_eq!(pixel(16), [255, 0, 0, 255]);
    assert_eq!(pixel(48), [0, 191, 64, 255]);
    use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
    let tree = |rgb| ShaderNodeTree {
        name: "Tint".into(),
        output_node: Some("surface".into()),
        nodes: vec![
            ShaderNode {
                id: "surface".into(),
                kind: K::PrincipledBsdf {
                    roughness: 1.,
                    metallic: 0.,
                    emission_strength: 1.,
                },
            },
            ShaderNode {
                id: "mix".into(),
                kind: K::MixColor {
                    factor: 0.,
                    a: [0.; 3],
                    b: rgb,
                },
            },
            ShaderNode {
                id: "tex".into(),
                kind: K::TexImage { tint: [1.; 3] },
            },
            ShaderNode {
                id: "value".into(),
                kind: K::ValueFloat { value: 0.25 },
            },
        ],
        links: [
            ("mix", "surface", "Base Color"),
            ("tex", "mix", "A"),
            ("value", "mix", "Factor"),
        ]
        .map(|(from, to, k)| ShaderLink {
            from: from.into(),
            to: to.into(),
            to_socket: k.into(),
        })
        .to_vec(),
    };
    let trees = [tree([1., 0., 0.]), tree([0., 0., 1.])];
    let actual = render_gpu_shader_trees(&objs, &cfg, None, &trees, &tex.map(Some)).unwrap();
    assert_eq!(actual, buf);
}

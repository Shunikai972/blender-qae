use aether_geometry::{Face, Mesh, UvLayer};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees, GpuPathTraceConfig, GpuPathTraceObject, GpuTexture,
};

fn px_rgb(buf: &[u8], w: usize, x: usize, y: usize) -> [f32; 3] {
    let i = (y * w + x) * 4;
    [
        buf[i] as f32 / 255.0,
        buf[i + 1] as f32 / 255.0,
        buf[i + 2] as f32 / 255.0,
    ]
}

fn main() {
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
        Some(GpuTexture {
            width: 1,
            height: 1,
            rgba8: &[255, 0, 0, 255],
        }),
        Some(GpuTexture {
            width: 2,
            height: 1,
            rgba8: &[0, 255, 0, 255, 255, 255, 0, 255],
        }),
    ];
    let objs = [&quad, &right].map(|mesh| GpuPathTraceObject {
        mesh,
        albedo: [1.; 3],
        roughness: 1.,
        metallic: 0.,
        emission: 0.,
    });
    let cfg = GpuPathTraceConfig {
        width: 64,
        height: 64,
        samples_per_pixel: 16,
        max_bounces: 2,
        seed: 123,
        cam_pos: [0.0, 0.0, 3.0],
        cam_target: [0.0, 0.0, 0.0],
        fov_deg: 40.0,
        aperture: 0.0,
        focus_dist: 3.0,
        sun_dir: [0.0, 0.0, 1.0],
        sun_intensity: 3.5,
        cam_pos_end: None,
        cam_target_end: None,
        fog_density: 0.0,
        fog_color: [0.5; 3],
        use_aces: false,
    };
    use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
    let tree = ShaderNodeTree {
        name: "Tint".into(),
        output_node: Some("surface".into()),
        nodes: vec![
            ShaderNode {
                id: "surface".into(),
                kind: K::Emission {
                    color: [0.; 3],
                    strength: 1.,
                },
            },
            ShaderNode {
                id: "mix".into(),
                kind: K::MixColor {
                    factor: 0.25,
                    a: [0.; 3],
                    b: [0., 0., 1.],
                },
            },
            ShaderNode {
                id: "tex".into(),
                kind: K::TexImage { tint: [1.; 3] },
            },
        ],
        links: [("mix", "surface", "Color"), ("tex", "mix", "A")]
            .map(|(from, to, k)| ShaderLink {
                from: from.into(),
                to: to.into(),
                to_socket: k.into(),
            })
            .to_vec(),
    };
    let img = render_gpu_shader_trees(&objs, &cfg, None, &[tree.clone(), tree], &tex).unwrap();
    println!("{:?}", [16, 39, 54].map(|x| px_rgb(&img, 64, x, 32)));
}

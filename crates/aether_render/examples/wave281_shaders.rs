use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject,
};

fn tilted_plane(nx: f64, ny: f64, nz: f64) -> Mesh {
    // Plane centered at origin with outward normal pointing roughly toward camera -Y.
    let len = (nx * nx + ny * ny + nz * nz).sqrt();
    let n = [nx / len, ny / len, nz / len];
    let up = [0.0, 0.0, 1.0];
    let u = [
        up[1] * n[2] - up[2] * n[1],
        up[2] * n[0] - up[0] * n[2],
        up[0] * n[1] - up[1] * n[0],
    ];
    let ul = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    let u = [u[0] / ul, u[1] / ul, u[2] / ul];
    let v = [
        n[1] * u[2] - n[2] * u[1],
        n[2] * u[0] - n[0] * u[2],
        n[0] * u[1] - n[1] * u[0],
    ];
    let h = 2.0;
    let pt = |su: f64, sv: f64| [su * h * u[0] + sv * h * v[0], su * h * u[1] + sv * h * v[1], su * h * u[2] + sv * h * v[2]];
    // Orient quad so cross(p1-p0, p2-p0) aligns with n.
    let p0 = pt(-1.0, -1.0);
    let p1 = pt(1.0, -1.0);
    let p2 = pt(1.0, 1.0);
    let p3 = pt(-1.0, 1.0);
    Mesh::new(
        "P",
        vec![p0, p1, p2, p3],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn emit(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_id: &str) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    links.push(ShaderLink { from: out_id.into(), to: "em".into(), to_socket: "Color".into() });
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn main() {
    let pl_flat = tilted_plane(0.0, -1.0, 0.0);
    let pl_tilt = tilted_plane(0.35, -0.8, 0.45);
    let cfg = GpuPathTraceConfig {
        width: 4, height: 4, samples_per_pixel: 4, max_bounces: 4, seed: 281,
        cam_pos: [0.0, -3.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 0.05,
        aperture: 0.0, focus_dist: 3.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let run = |mesh: &Mesh, t: ShaderNodeTree| -> [f32; 3] {
        let obj = GpuPathTraceObject { mesh, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
        render_gpu_shader_trees_hdr_black_world(&[obj], &cfg, None, &[t], &[None])
            .unwrap()
            .color[2 * 4 + 2]
    };

    // 1. LayerWeight Facing (0.25, 0.5, 0.8) & Fresnel (0.5) on tilted plane
    let lw_facing = |b: f32| {
        run(&pl_tilt, emit(vec![ShaderNode { id: "lw".into(), kind: K::LayerWeight { blend: b } }], vec![], "lw"))
    };
    let lw_fresnel_05 = run(&pl_tilt, emit(
        vec![
            ShaderNode { id: "m".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "lw".into(), kind: K::LayerWeight { blend: 0.5 } },
        ],
        vec![ShaderLink { from: "m".into(), to: "lw".into(), to_socket: "Output Mode".into() }],
        "lw",
    ));

    // 2. Squeeze (value=0.42, width=5.0, center=0.35)
    let squeeze = run(&pl_flat, emit(
        vec![
            ShaderNode { id: "v".into(), kind: K::ValueFloat { value: 0.42 } },
            ShaderNode { id: "sq".into(), kind: K::Squeeze { width: 5.0, center: 0.35 } },
        ],
        vec![ShaderLink { from: "v".into(), to: "sq".into(), to_socket: "Value".into() }],
        "sq",
    ));

    // 3. TexChecker (positive & negative coords)
    let checker = |c: [f32; 3], scale: f64| {
        run(&pl_flat, emit(
            vec![
                ShaderNode { id: "p".into(), kind: K::CombineXyz { x: c[0], y: c[1], z: c[2] } },
                ShaderNode { id: "ck".into(), kind: K::TexChecker { scale } },
            ],
            vec![ShaderLink { from: "p".into(), to: "ck".into(), to_socket: "Vector".into() }],
            "ck",
        ))
    };

    // 4. TexMagic (depth=2, distortion=1.5) & (depth=5, distortion=1.2)
    let magic = |c: [f32; 3], scale: f64, depth: u32, dist: f32| {
        run(&pl_flat, emit(
            vec![
                ShaderNode { id: "p".into(), kind: K::CombineXyz { x: c[0], y: c[1], z: c[2] } },
                ShaderNode { id: "d".into(), kind: K::ValueFloat { value: dist } },
                ShaderNode { id: "mg".into(), kind: K::TexMagic { scale, depth } },
            ],
            vec![
                ShaderLink { from: "p".into(), to: "mg".into(), to_socket: "Vector".into() },
                ShaderLink { from: "d".into(), to: "mg".into(), to_socket: "Distortion".into() },
            ],
            "mg",
        ))
    };

    // 5. MixRGB (MixColor factor=0.35)
    let mix_rgb = run(&pl_flat, emit(
        vec![ShaderNode { id: "mx".into(), kind: K::MixColor { factor: 0.35, a: [0.8, 0.2, 0.1], b: [0.1, 0.5, 0.9] } }],
        vec![],
        "mx",
    ));

    // 6. ValToRGB (ColorRamp linear 3 stops at fac=0.32)
    let val_to_rgb = run(&pl_flat, emit(
        vec![
            ShaderNode { id: "f".into(), kind: K::ValueFloat { value: 0.32 } },
            ShaderNode { id: "cr".into(), kind: K::ColorRamp { stops: vec![(0.0, [0.1, 0.2, 0.8]), (0.5, [0.9, 0.7, 0.1]), (1.0, [0.2, 0.9, 0.4])] } },
        ],
        vec![ShaderLink { from: "f".into(), to: "cr".into(), to_socket: "Fac".into() }],
        "cr",
    ));

    // 7. CombineXYZ + SeparateXYZ (Y channel)
    let combine_sep = run(&pl_flat, emit(
        vec![
            ShaderNode { id: "c".into(), kind: K::CombineXyz { x: 0.25, y: 0.65, z: 0.85 } },
            ShaderNode { id: "s".into(), kind: K::SeparateXyz { axis: 1 } },
        ],
        vec![ShaderLink { from: "c".into(), to: "s".into(), to_socket: "Vector".into() }],
        "s",
    ));

    // 8. VolumeInfo & ParticleInfo (default 0 on triangle mesh)
    let vol_info = run(&pl_flat, emit(vec![ShaderNode { id: "vi".into(), kind: K::VolumeInfo }], vec![], "vi"));
    let part_info = run(&pl_flat, emit(vec![ShaderNode { id: "pi".into(), kind: K::ParticleInfo }], vec![], "pi"));

    // 9. BsdfMetallic smoke / direct sun reflection check
    let metallic_cfg = GpuPathTraceConfig { sun_dir: [0.0, -1.0, 0.0], sun_intensity: 2.0, ..cfg };
    let obj_flat = GpuPathTraceObject { mesh: &pl_flat, albedo: [0.9, 0.7, 0.3], roughness: 0.2, metallic: 1.0, emission: 0.0 };
    let metal_tree = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "bm".into(), kind: K::BsdfMetallic { metallic: 1.0, roughness: 0.2 } }],
        links: vec![],
        output_node: Some("bm".into()),
        ..Default::default()
    };
    let bsdf_metallic = render_gpu_shader_trees_hdr_black_world(&[obj_flat], &metallic_cfg, None, &[metal_tree], &[None])
        .unwrap()
        .color[2 * 4 + 2];

    let rows: Vec<(&str, [f32; 3])> = vec![
        ("lw_facing_025", lw_facing(0.25)),
        ("lw_facing_050", lw_facing(0.50)),
        ("lw_facing_080", lw_facing(0.80)),
        ("lw_fresnel_050", lw_fresnel_05),
        ("squeeze", squeeze),
        ("checker_pos", checker([0.15, 0.25, 0.0], 3.0)),
        ("checker_neg", checker([-0.15, 0.4, 0.1], 3.0)),
        ("checker_one", checker([0.15, 0.25, 0.4], 3.0)),
        ("magic_d2", magic([0.12, 0.34, 0.56], 2.0, 2, 1.5)),
        ("magic_d5", magic([0.21, -0.17, 0.09], 1.5, 5, 1.2)),
        ("mix_rgb", mix_rgb),
        ("val_to_rgb", val_to_rgb),
        ("combine_sep_xyz", combine_sep),
        ("volume_info", vol_info),
        ("particle_info", part_info),
        ("bsdf_metallic_smoke", bsdf_metallic),
    ];
    let mut s = String::from("{");
    for (k, (name, v)) in rows.iter().enumerate() {
        if k > 0 { s.push(','); }
        s.push_str(&format!("\"{name}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    println!("{s}");
}

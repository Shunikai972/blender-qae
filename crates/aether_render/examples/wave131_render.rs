#![forbid(unsafe_code)]
//! Wave 131: NormalMap, Bump, Displacement, VolumeAbsorption, BSDFs, Indirect bleeding,
//! GPU Compositor, and multi-resolution/multi-seed determinism.
use aether_geometry::{Face, Mesh, UvLayer};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::displacement::apply_shader_displacement;
use aether_render::gpu::compositor::{run_gpu_comp_op, run_gpu_gaussian_blur, GpuCompOp, GpuMixMode};
use aether_render::gpu::pathtrace::{
    render_gpu_pathtrace_hdr, render_gpu_shader_trees_hdr, GpuPathTraceConfig, GpuPathTraceObject,
    GpuTexture,
};

fn uv_quad(name: &str, x0: f64, x1: f64, y0: f64, y1: f64, z: f64) -> Mesh {
    let mut m = Mesh::new(
        name,
        vec![[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]],
        vec![Face {
            vertices: vec![0, 1, 2, 3],
            material_index: 0,
            smooth: false,
        }],
    );
    m.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
    });
    m
}

fn translated_box(name: &str, dims: [f64; 3], center: [f64; 3]) -> Mesh {
    let mut m = Mesh::create_box(name, dims);
    for v in &mut m.vertices {
        v[0] += center[0];
        v[1] += center[1];
        v[2] += center[2];
    }
    m
}

fn node(id: &str, kind: K) -> ShaderNode {
    ShaderNode { id: id.into(), kind }
}
fn link(from: &str, to: &str, to_socket: &str) -> ShaderLink {
    ShaderLink {
        from: from.into(),
        to: to.into(),
        to_socket: to_socket.into(),
    }
}

fn mean_roi(color: &[[f32; 3]], w: usize, x0: usize, x1: usize, y0: usize, y1: usize) -> [f32; 3] {
    let mut acc = [0.0f64; 3];
    let mut n = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = color[y * w + x];
            acc[0] += p[0] as f64;
            acc[1] += p[1] as f64;
            acc[2] += p[2] as f64;
            n += 1;
        }
    }
    let d = n.max(1) as f64;
    [(acc[0] / d) as f32, (acc[1] / d) as f32, (acc[2] / d) as f32]
}

fn main() {
    // 1. Tangent-space NormalMap test: flat vs +X tilt (toward sun) vs -X tilt (away from sun).
    let q_flat = uv_quad("Flat", -1.5, -0.5, -0.5, 0.5, 0.0);
    let q_pos = uv_quad("PosX", -0.45, 0.45, -0.5, 0.5, 0.0);
    let q_neg = uv_quad("NegX", 0.5, 1.5, -0.5, 0.5, 0.0);
    let nm_objs = [&q_flat, &q_pos, &q_neg].map(|mesh| GpuPathTraceObject {
        mesh,
        albedo: [0.8, 0.8, 0.8],
        roughness: 1.0,
        metallic: 0.0,
        emission: 0.0,
    });
    let nm_tree = |rgb: [f32; 3]| ShaderNodeTree {
        name: "NM".into(),
        output_node: Some("d".into()),
        nodes: vec![
            node("c", K::RgbConstant { rgb }),
            node("nm", K::NormalMap { strength: 1.0 }),
            node("d", K::BsdfDiffuse { roughness: 0.0 }),
        ],
        links: vec![link("c", "nm", "Color"), link("nm", "d", "Normal")],
    };
    let nm_trees = [
        nm_tree([0.5, 0.5, 1.0]),
        nm_tree([0.9, 0.5, 0.8]),
        nm_tree([0.1, 0.5, 0.8]),
    ];
    let nm_cfg = GpuPathTraceConfig {
        width: 96,
        height: 48,
        samples_per_pixel: 32,
        max_bounces: 1,
        seed: 131,
        cam_pos: [0.0, 0.0, 4.0],
        cam_target: [0.0, 0.0, 0.0],
        fov_deg: 2.0 * (1.0f32 / 4.0).atan().to_degrees(),
        aperture: 0.0,
        focus_dist: 4.0,
        sun_dir: [0.75, 0.0, 0.66],
        sun_intensity: 3.0,
        cam_pos_end: None,
        cam_target_end: None,
        fog_density: 0.0,
        fog_color: [0.0; 3],
        use_aces: false,
    };
    let nm_hdr = render_gpu_shader_trees_hdr(&nm_objs, &nm_cfg, None, &nm_trees, &[]).unwrap();
    let nm_flat = mean_roi(&nm_hdr.color, 96, 16, 28, 18, 30);
    let nm_toward = mean_roi(&nm_hdr.color, 96, 42, 54, 18, 30);
    let nm_away = mean_roi(&nm_hdr.color, 96, 68, 80, 18, 30);

    // 2. Procedural Bump (sine wave height along X).
    let bump_quad = uv_quad("Bump", -1.5, 1.5, -0.75, 0.75, 0.0);
    let bump_tree = ShaderNodeTree {
        name: "Bump".into(),
        output_node: Some("d".into()),
        nodes: vec![
            node("tc", K::TexCoordObject),
            node("sx", K::SeparateXyz { axis: 0 }),
            node("mu", K::MathMultiply { constant: 8.0 }),
            node("sn", K::MathSine),
            node("bm", K::Bump { strength: 0.6 }),
            node("d", K::BsdfDiffuse { roughness: 0.0 }),
        ],
        links: vec![
            link("tc", "sx", "Vector"),
            link("sx", "mu", "Value"),
            link("mu", "sn", "Value"),
            link("sn", "bm", "Height"),
            link("bm", "d", "Normal"),
        ],
    };
    let flat_tree = ShaderNodeTree {
        name: "Flat".into(),
        output_node: Some("d".into()),
        nodes: vec![node("d", K::BsdfDiffuse { roughness: 0.0 })],
        links: vec![],
    };
    let b_obj = [GpuPathTraceObject {
        mesh: &bump_quad,
        albedo: [0.8, 0.8, 0.8],
        roughness: 1.0,
        metallic: 0.0,
        emission: 0.0,
    }];
    let bump_hdr = render_gpu_shader_trees_hdr(&b_obj, &nm_cfg, None, &[bump_tree], &[]).unwrap();
    let flat_hdr = render_gpu_shader_trees_hdr(&b_obj, &nm_cfg, None, &[flat_tree], &[]).unwrap();
    let lum_var = |c: &[[f32; 3]]| -> f64 {
        let vals: Vec<f64> = (18..78).map(|x| c[24 * 96 + x][0] as f64).collect();
        let mean = vals.iter().sum::<f64>() / vals.len() as f64;
        vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len() as f64
    };
    let bump_var = lum_var(&bump_hdr.color);
    let flat_var = lum_var(&flat_hdr.color);

    // 3. Geometric Displacement (5x5 grid displaced by sin(x)).
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for j in 0..5 {
        for i in 0..5 {
            verts.push([(i as f64 - 2.0) * 0.5, (j as f64 - 2.0) * 0.5, 0.0]);
        }
    }
    for j in 0..4u32 {
        for i in 0..4u32 {
            let a = j * 5 + i;
            faces.push(Face {
                vertices: vec![a, a + 1, a + 6, a + 5],
                material_index: 0,
                smooth: false,
            });
        }
    }
    let grid = Mesh::new("Grid", verts, faces);
    let disp_tree = ShaderNodeTree {
        name: "Disp".into(),
        output_node: Some("disp".into()),
        nodes: vec![
            node("tc", K::TexCoordObject),
            node("sx", K::SeparateXyz { axis: 0 }),
            node("sn", K::MathSine),
            node("disp", K::Displacement { scale: 0.5 }),
        ],
        links: vec![
            link("tc", "sx", "Vector"),
            link("sx", "sn", "Value"),
            link("sn", "disp", "Height"),
        ],
    };
    let disp_mesh = apply_shader_displacement(&grid, &disp_tree).unwrap();
    let disp_z: Vec<f64> = disp_mesh.vertices.iter().map(|v| v[2]).collect();

    // 4. VolumeAbsorption, Transparent, MixShader, AddShader vs Cycles.
    let bg_emit = uv_quad("Bg", -2.5, 2.5, -1.5, 1.5, -0.5);
    let vol_slab = translated_box("VolSlab", [0.8, 0.8, 1.0], [-1.35, 0.0, 0.25]);
    let trans_q = uv_quad("Trans", -0.8, -0.1, -0.4, 0.4, 0.2);
    let mix_q = uv_quad("Mix", 0.05, 0.75, -0.4, 0.4, 0.2);
    let add_q = uv_quad("Add", 0.9, 1.6, -0.4, 0.4, 0.2);
    let bsdf_objs = [
        GpuPathTraceObject { mesh: &bg_emit, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 1.0 },
        GpuPathTraceObject { mesh: &vol_slab, albedo: [0.2, 0.8, 1.0], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &trans_q, albedo: [0.4, 0.9, 0.5], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &mix_q, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &add_q, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
    ];
    let bsdf_trees = [
        ShaderNodeTree {
            name: "Bg".into(),
            output_node: Some("e".into()),
            nodes: vec![node("e", K::Emission { color: [1.0, 1.0, 1.0], strength: 1.0 })],
            links: vec![],
        },
        ShaderNodeTree {
            name: "Vol".into(),
            output_node: Some("v".into()),
            nodes: vec![
                node("c", K::RgbConstant { rgb: [0.2, 0.8, 1.0] }),
                node("v", K::VolumeAbsorption { density: 1.5 }),
            ],
            links: vec![link("c", "v", "Color")],
        },
        ShaderNodeTree {
            name: "Trans".into(),
            output_node: Some("t".into()),
            nodes: vec![
                node("c", K::RgbConstant { rgb: [0.4, 0.9, 0.5] }),
                node("t", K::BsdfTransparent),
            ],
            links: vec![link("c", "t", "Color")],
        },
        ShaderNodeTree {
            name: "Mix".into(),
            output_node: Some("m".into()),
            nodes: vec![
                node("r", K::Emission { color: [0.8, 0.0, 0.0], strength: 1.0 }),
                node("b", K::Emission { color: [0.0, 0.0, 0.8], strength: 1.0 }),
                node("m", K::MixShader { factor: 0.5 }),
            ],
            links: vec![link("r", "m", "A"), link("b", "m", "B")],
        },
        ShaderNodeTree {
            name: "Add".into(),
            output_node: Some("a".into()),
            nodes: vec![
                node("r", K::Emission { color: [0.6, 0.0, 0.0], strength: 1.0 }),
                node("b", K::Emission { color: [0.0, 0.4, 0.2], strength: 1.0 }),
                node("a", K::AddShader),
            ],
            links: vec![link("r", "a", "A"), link("b", "a", "B")],
        },
    ];
    let bsdf_cfg = GpuPathTraceConfig {
        width: 128,
        height: 64,
        samples_per_pixel: 64,
        max_bounces: 4,
        seed: 7,
        cam_pos: [0.0, 0.0, 4.5],
        cam_target: [0.0, 0.0, 0.0],
        fov_deg: 2.0 * (1.0f32 / 4.5).atan().to_degrees(),
        aperture: 0.0,
        focus_dist: 4.5,
        sun_dir: [0.0, 0.0, 1.0],
        sun_intensity: 0.0,
        cam_pos_end: None,
        cam_target_end: None,
        fog_density: 0.0,
        fog_color: [0.0; 3],
        use_aces: false,
    };
    let bsdf_hdr = render_gpu_shader_trees_hdr(&bsdf_objs, &bsdf_cfg, None, &bsdf_trees, &[]).unwrap();
    let sample_vol = mean_roi(&bsdf_hdr.color, 128, 16, 26, 28, 36);
    let sample_trans = mean_roi(&bsdf_hdr.color, 128, 42, 54, 28, 36);
    let sample_mix = mean_roi(&bsdf_hdr.color, 128, 70, 82, 28, 36);
    let sample_add = mean_roi(&bsdf_hdr.color, 128, 96, 108, 28, 36);

    // 5. Indirect color bleeding (red left wall bounces red onto white floor near wall).
    let cb_floor = uv_quad("Floor", -1.5, 1.5, -1.5, 1.5, 0.0);
    let cb_wall = Mesh::new(
        "RedWall",
        vec![[-1.0, -1.5, 0.0], [-1.0, 1.5, 0.0], [-1.0, 1.5, 2.0], [-1.0, -1.5, 2.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let cb_objs = [
        GpuPathTraceObject { mesh: &cb_floor, albedo: [0.85, 0.85, 0.85], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &cb_wall, albedo: [0.95, 0.05, 0.05], roughness: 1.0, metallic: 0.0, emission: 0.0 },
    ];
    let cb_cfg = GpuPathTraceConfig {
        width: 64,
        height: 48,
        samples_per_pixel: 64,
        max_bounces: 4,
        seed: 55,
        cam_pos: [0.3, -2.8, 1.8],
        cam_target: [-0.2, 0.0, 0.2],
        fov_deg: 45.0,
        aperture: 0.0,
        focus_dist: 3.0,
        sun_dir: [0.85, 0.0, 0.55],
        sun_intensity: 4.0,
        cam_pos_end: None,
        cam_target_end: None,
        fog_density: 0.0,
        fog_color: [0.0; 3],
        use_aces: false,
    };
    let cb_hdr = render_gpu_pathtrace_hdr(&cb_objs, &cb_cfg, None, None).unwrap();
    let bleed_near = mean_roi(&cb_hdr.color, 64, 14, 22, 28, 36);
    let bleed_far = mean_roi(&cb_hdr.color, 64, 46, 54, 28, 36);

    // 6. GPU Compositor (8x8 linear HDR RGBA).
    let mut comp_a = Vec::with_capacity(64);
    let mut comp_b = Vec::with_capacity(64);
    for y in 0..8 {
        for x in 0..8 {
            comp_a.push([0.1 + x as f32 * 0.1, 0.2 + y as f32 * 0.08, 0.45, 1.0]);
            comp_b.push([0.8, 0.3, 0.2, 0.5]);
        }
    }
    let inv = run_gpu_comp_op(8, 8, &comp_a, None, GpuCompOp::Invert).unwrap();
    let bw = run_gpu_comp_op(8, 8, &comp_a, None, GpuCompOp::RgbToBw).unwrap();
    let gam = run_gpu_comp_op(8, 8, &comp_a, None, GpuCompOp::Gamma(2.2)).unwrap();
    let bc = run_gpu_comp_op(8, 8, &comp_a, None, GpuCompOp::BrightContrast { bright: 0.1, contrast: 0.25 }).unwrap();
    let ao = run_gpu_comp_op(8, 8, &comp_a, Some(&comp_b), GpuCompOp::AlphaOver).unwrap();
    let mul = run_gpu_comp_op(8, 8, &comp_a, Some(&comp_b), GpuCompOp::Mix { mode: GpuMixMode::Multiply, factor: 0.6 }).unwrap();
    let add = run_gpu_comp_op(8, 8, &comp_a, Some(&comp_b), GpuCompOp::Mix { mode: GpuMixMode::Add, factor: 0.5 }).unwrap();
    let scr = run_gpu_comp_op(8, 8, &comp_a, Some(&comp_b), GpuCompOp::Mix { mode: GpuMixMode::Screen, factor: 0.5 }).unwrap();
    let mut imp = vec![[0.0, 0.0, 0.0, 1.0]; 81];
    imp[40] = [1.0, 1.0, 1.0, 1.0];
    let blur = run_gpu_gaussian_blur(9, 9, &imp, 2, 1.0).unwrap();

    // 7. Multi-res & multi-seed determinism.
    let mut det_cfg = cb_cfg.clone();
    det_cfg.samples_per_pixel = 2;
    det_cfg.seed = 10;
    let d1 = render_gpu_pathtrace_hdr(&cb_objs, &det_cfg, None, None).unwrap();
    let d1_rep = render_gpu_pathtrace_hdr(&cb_objs, &det_cfg, None, None).unwrap();
    det_cfg.seed = 20;
    let d2 = render_gpu_pathtrace_hdr(&cb_objs, &det_cfg, None, None).unwrap();
    det_cfg.width = 128;
    det_cfg.height = 96;
    let d_hi = render_gpu_pathtrace_hdr(&cb_objs, &det_cfg, None, None).unwrap();

    // Ensure unused imports don't warn; exercise multi-res textured path too.
    let _tex = GpuTexture { width: 1, height: 1, rgba8: &[255, 255, 255, 255] };

    println!(
        "{{\"normal_map\":{{\"flat\":{nm_flat:?},\"toward\":{nm_toward:?},\"away\":{nm_away:?}}},\"bump\":{{\"bump_var\":{bump_var:.8},\"flat_var\":{flat_var:.8}}},\"disp_z\":{disp_z:?},\"bsdfs\":{{\"vol\":{sample_vol:?},\"trans\":{sample_trans:?},\"mix\":{sample_mix:?},\"add\":{sample_add:?}}},\"bleed\":{{\"near\":{bleed_near:?},\"far\":{bleed_far:?}}},\"comp\":{{\"p0_inv\":{:?},\"p0_bw\":{:?},\"p0_gam\":{:?},\"p0_bc\":{:?},\"p0_ao\":{:?},\"p0_mul\":{:?},\"p0_add\":{:?},\"p0_scr\":{:?},\"blur_center\":{:.6},\"blur_adj\":{:.6}}},\"determinism\":{{\"seed_repeat_exact\":{},\"different_seed_differs\":{},\"hi_res_len\":{}}}}}",
        &inv[0][..3], &bw[0][..3], &gam[0][..3], &bc[0][..3], &ao[0][..4],
        &mul[0][..3], &add[0][..3], &scr[0][..3], blur[40][0], blur[39][0],
        d1.color == d1_rep.color,
        d1.color != d2.color,
        d_hi.color.len()
    );
}

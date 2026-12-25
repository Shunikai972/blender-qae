#![forbid(unsafe_code)]
//! Wave 130: Linear HDR RGB + guide extraction from the Vulkan path tracer connected to OIDN.
use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_pathtrace_hdr, render_gpu_shader_trees_hdr, GpuPathTraceConfig, GpuPathTraceHdrOutput,
    GpuPathTraceObject,
};
use std::path::Path;
use std::time::Instant;

fn quad(name: &str, x0: f64, x1: f64, y0: f64, y1: f64, z: f64) -> Mesh {
    Mesh::new(
        name,
        vec![[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]],
        vec![Face {
            vertices: vec![0, 1, 2, 3],
            material_index: 0,
            smooth: false,
        }],
    )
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

fn mse_vs(a: &[[f32; 3]], b: &[[f32; 3]]) -> f64 {
    assert_eq!(a.len(), b.len());
    let s: f64 = a
        .iter()
        .zip(b)
        .map(|(p, q)| {
            (0..3)
                .map(|c| {
                    let d = p[c] as f64 - q[c] as f64;
                    d * d
                })
                .sum::<f64>()
                / 3.0
        })
        .sum();
    s / a.len() as f64
}

fn max_channel(a: &[[f32; 3]]) -> f32 {
    a.iter().flatten().copied().fold(0.0f32, f32::max)
}

fn border_grad(img: &GpuPathTraceHdrOutput, y0: u32, y1: u32, x_left: u32, x_right: u32) -> f64 {
    let mut acc = 0.0f64;
    let mut count = 0usize;
    for y in y0..y1 {
        let pl = img.color[(y * img.width + x_left) as usize];
        let pr = img.color[(y * img.width + x_right) as usize];
        acc += (pl[0] as f64 - pr[0] as f64).abs() + (pl[2] as f64 - pr[2] as f64).abs();
        count += 1;
    }
    acc / count.max(1) as f64
}

fn dump_rgb_f32(path: &Path, data: &[[f32; 3]]) {
    let mut bytes = Vec::with_capacity(data.len() * 12);
    for px in data {
        for &c in px {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
    }
    std::fs::write(path, bytes).unwrap();
}

fn dump_f32(path: &Path, data: &[f32]) {
    let mut bytes = Vec::with_capacity(data.len() * 4);
    for &c in data {
        bytes.extend_from_slice(&c.to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

fn main() {
    let out_dir = std::env::args()
        .nth(1)
        .expect("usage: wave130_oidn <out_dir>");
    let out_path = Path::new(&out_dir);
    std::fs::create_dir_all(out_path).unwrap();
    let helper = Path::new("target/oidn/aether-oidn.exe");
    let w = 128u32;
    let h = 96u32;
    let px_count = (w * h) as usize;
    let hdr_bytes_per_output = px_count * (12 + 4 + 12 + 12);

    // Scene A: material border (red vs blue floor) + raised gray box (normal discontinuity).
    let left_floor = quad("RedFloor", -2.0, 0.0, -1.5, 1.5, 0.0);
    let right_floor = quad("BlueFloor", 0.0, 2.0, -1.5, 1.5, 0.0);
    let center_box = translated_box("CenterBox", [0.8, 0.8, 0.8], [0.0, 0.0, 0.4]);
    let objs_a = [
        GpuPathTraceObject {
            mesh: &left_floor,
            albedo: [0.85, 0.15, 0.15],
            roughness: 1.0,
            metallic: 0.0,
            emission: 0.0,
        },
        GpuPathTraceObject {
            mesh: &right_floor,
            albedo: [0.15, 0.35, 0.85],
            roughness: 1.0,
            metallic: 0.0,
            emission: 0.0,
        },
        GpuPathTraceObject {
            mesh: &center_box,
            albedo: [0.65, 0.65, 0.65],
            roughness: 0.9,
            metallic: 0.0,
            emission: 0.0,
        },
    ];
    let cfg_a_low = GpuPathTraceConfig {
        width: w,
        height: h,
        samples_per_pixel: 2,
        max_bounces: 3,
        seed: 130,
        cam_pos: [0.0, -3.5, 3.0],
        cam_target: [0.0, 0.0, 0.2],
        fov_deg: 42.0,
        aperture: 0.0,
        focus_dist: 4.5,
        sun_dir: [0.6, -0.5, 0.8],
        sun_intensity: 2.5,
        cam_pos_end: None,
        cam_target_end: None,
        fog_density: 0.0,
        fog_color: [0.0; 3],
        use_aces: true, // must be ignored in HDR extraction
    };
    let mut cfg_a_ref = cfg_a_low.clone();
    cfg_a_ref.samples_per_pixel = 64;

    let t0 = Instant::now();
    let a_low = render_gpu_pathtrace_hdr(&objs_a, &cfg_a_low, None, None).unwrap();
    let a_render_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let a_ref = render_gpu_pathtrace_hdr(&objs_a, &cfg_a_ref, None, None).unwrap();

    let mut a_modes = Vec::new();
    for (label, ua, un) in [
        ("none", false, false),
        ("albedo", true, false),
        ("albedo_normal", true, true),
    ] {
        let tm = Instant::now();
        let d = a_low.denoise_with_oidn(helper, ua, un).unwrap();
        let ms = tm.elapsed().as_secs_f64() * 1000.0;
        let path = out_path.join(format!("scene_a_{label}.f32"));
        dump_rgb_f32(&path, &d.color);
        a_modes.push(format!(
            "{{\"mode\":\"{label}\",\"ms\":{ms:.3},\"mse_vs_aether_ref\":{:.8},\"border_grad\":{:.6},\"alpha_preserved\":{},\"peak\":{:.6}}}",
            mse_vs(&d.color, &a_ref.color),
            border_grad(&d, 68, 84, 58, 70),
            d.alpha == a_low.alpha,
            max_channel(&d.color)
        ));
    }
    dump_rgb_f32(&out_path.join("scene_a_raw.f32"), &a_low.color);
    dump_rgb_f32(&out_path.join("scene_a_ref.f32"), &a_ref.color);
    dump_rgb_f32(&out_path.join("scene_a_guide_albedo.f32"), &a_low.albedo);
    dump_rgb_f32(&out_path.join("scene_a_guide_normal.f32"), &a_low.normal);
    dump_f32(&out_path.join("scene_a_alpha.f32"), &a_low.alpha);

    // Scene B: intense HDR light source (> 1.0) + matte gray wall + Holdout cutout (alpha = 0).
    let wall = quad("Wall", -2.2, 2.2, -1.65, 1.65, 0.0);
    let lamp = quad("Lamp", -1.1, -0.2, -0.45, 0.45, 0.02);
    let holdout = quad("Holdout", 0.25, 1.15, -0.45, 0.45, 0.02);
    let objs_b = [
        GpuPathTraceObject {
            mesh: &wall,
            albedo: [0.4, 0.4, 0.4],
            roughness: 1.0,
            metallic: 0.0,
            emission: 0.0,
        },
        GpuPathTraceObject {
            mesh: &lamp,
            albedo: [1.0, 0.9, 0.7],
            roughness: 1.0,
            metallic: 0.0,
            emission: 8.0,
        },
        GpuPathTraceObject {
            mesh: &holdout,
            albedo: [0.0, 0.0, 0.0],
            roughness: 1.0,
            metallic: 0.0,
            emission: 0.0,
        },
    ];
    let trees_b = [
        ShaderNodeTree {
            name: "Wall".into(),
            output_node: Some("d".into()),
            nodes: vec![ShaderNode {
                id: "d".into(),
                kind: K::BsdfDiffuse { roughness: 0.0 },
            }],
            links: vec![],
        },
        ShaderNodeTree {
            name: "Lamp".into(),
            output_node: Some("e".into()),
            nodes: vec![ShaderNode {
                id: "e".into(),
                kind: K::Emission {
                    color: [1.0, 0.9, 0.7],
                    strength: 8.0,
                },
            }],
            links: vec![],
        },
        ShaderNodeTree {
            name: "Holdout".into(),
            output_node: Some("h".into()),
            nodes: vec![ShaderNode {
                id: "h".into(),
                kind: K::Holdout,
            }],
            links: vec![],
        },
    ];
    let cfg_b_low = GpuPathTraceConfig {
        width: w,
        height: h,
        samples_per_pixel: 2,
        max_bounces: 2,
        seed: 230,
        cam_pos: [0.0, 0.0, 4.0],
        cam_target: [0.0, 0.0, 0.0],
        fov_deg: 2.0 * (1.25f32 / 4.0).atan().to_degrees(),
        aperture: 0.0,
        focus_dist: 4.0,
        sun_dir: [0.4, -0.3, 0.85],
        sun_intensity: 1.0,
        cam_pos_end: None,
        cam_target_end: None,
        fog_density: 0.0,
        fog_color: [0.0; 3],
        use_aces: true, // must be ignored in HDR extraction
    };
    let mut cfg_b_ref = cfg_b_low.clone();
    cfg_b_ref.samples_per_pixel = 64;

    let t1 = Instant::now();
    let b_low = render_gpu_shader_trees_hdr(&objs_b, &cfg_b_low, None, &trees_b, &[]).unwrap();
    let b_render_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let b_ref = render_gpu_shader_trees_hdr(&objs_b, &cfg_b_ref, None, &trees_b, &[]).unwrap();

    let mut b_modes = Vec::new();
    for (label, ua, un) in [
        ("none", false, false),
        ("albedo", true, false),
        ("albedo_normal", true, true),
    ] {
        let tm = Instant::now();
        let d = b_low.denoise_with_oidn(helper, ua, un).unwrap();
        let ms = tm.elapsed().as_secs_f64() * 1000.0;
        dump_rgb_f32(&out_path.join(format!("scene_b_{label}.f32")), &d.color);
        b_modes.push(format!(
            "{{\"mode\":\"{label}\",\"ms\":{ms:.3},\"mse_vs_aether_ref\":{:.8},\"alpha_preserved\":{},\"peak\":{:.6}}}",
            mse_vs(&d.color, &b_ref.color),
            d.alpha == b_low.alpha,
            max_channel(&d.color)
        ));
    }
    dump_rgb_f32(&out_path.join("scene_b_raw.f32"), &b_low.color);
    dump_rgb_f32(&out_path.join("scene_b_ref.f32"), &b_ref.color);
    dump_rgb_f32(&out_path.join("scene_b_guide_albedo.f32"), &b_low.albedo);
    dump_rgb_f32(&out_path.join("scene_b_guide_normal.f32"), &b_low.normal);
    dump_f32(&out_path.join("scene_b_alpha.f32"), &b_low.alpha);
    dump_f32(&out_path.join("scene_b_ref_alpha.f32"), &b_ref.alpha);

    // Negative / error handling checks.
    let missing_ok = b_low
        .denoise_with_oidn(Path::new("target/oidn/missing-binary.exe"), true, true)
        .is_err();
    let normal_no_albedo_ok = b_low.denoise_with_oidn(helper, false, true).is_err();
    let mut bad_dims = b_low.clone();
    bad_dims.width = w - 1;
    let mismatch_dims_ok = bad_dims.denoise_with_oidn(helper, true, true).is_err();
    let mut bad_alpha = b_low.clone();
    bad_alpha.alpha.pop();
    let mismatch_alpha_ok = bad_alpha.denoise_with_oidn(helper, false, false).is_err();
    let mut bad_alb = b_low.clone();
    bad_alb.albedo.pop();
    let mismatch_albedo_ok = bad_alb.denoise_with_oidn(helper, true, false).is_err();
    let mut bad_nrm = b_low.clone();
    bad_nrm.normal.pop();
    let mismatch_normal_ok = bad_nrm.denoise_with_oidn(helper, true, true).is_err();

    let holdout_min_alpha = b_low.alpha.iter().copied().fold(1.0f32, f32::min);
    let solid_max_alpha = b_low.alpha.iter().copied().fold(0.0f32, f32::max);

    println!(
        "{{\"width\":{w},\"height\":{h},\"hdr_planes_bytes\":{hdr_bytes_per_output},\"scene_a\":{{\"render_ms\":{a_render_ms:.3},\"raw_mse_vs_aether_ref\":{:.8},\"raw_border_grad\":{:.6},\"raw_peak\":{:.6},\"modes\":[{}]}},\"scene_b\":{{\"render_ms\":{b_render_ms:.3},\"raw_mse_vs_aether_ref\":{:.8},\"raw_peak\":{:.6},\"holdout_min_alpha\":{holdout_min_alpha:.6},\"solid_max_alpha\":{solid_max_alpha:.6},\"modes\":[{}]}},\"negatives\":{{\"missing_helper\":{missing_ok},\"normal_without_albedo\":{normal_no_albedo_ok},\"mismatch_dims\":{mismatch_dims_ok},\"mismatch_alpha\":{mismatch_alpha_ok},\"mismatch_albedo\":{mismatch_albedo_ok},\"mismatch_normal\":{mismatch_normal_ok}}}}}",
        mse_vs(&a_low.color, &a_ref.color),
        border_grad(&a_low, 68, 84, 58, 70),
        max_channel(&a_low.color),
        a_modes.join(","),
        mse_vs(&b_low.color, &b_ref.color),
        max_channel(&b_low.color),
        b_modes.join(","),
    );
}

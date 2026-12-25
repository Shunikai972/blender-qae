use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuLight, GpuPathTraceConfig, GpuPathTraceObject,
};
use std::time::Instant;

fn quad_xz(cx: f64, y: f64, cz: f64, hw: f64, hh: f64) -> Mesh {
    Mesh::new(
        "Q",
        vec![
            [cx - hw, y, cz - hh],
            [cx + hw, y, cz - hh],
            [cx + hw, y, cz + hh],
            [cx - hw, y, cz + hh],
        ],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    )
}

fn slab_at(cx: f64, y0: f64, y1: f64, cz: f64, hw: f64, hh: f64) -> Mesh {
    Mesh::create_box("S", [hw * 2.0, y1 - y0, hh * 2.0])
        .transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(cx, (y0 + y1) * 0.5, cz)))
}

fn main() {
    // 6-panel production test scene (all in one GPU dispatch vs Blender 5.2.2 LTS Cycles!):
    // Camera at (0, -6, 0) looking at (0, 0, 0), FOV horizontal spans x in [-4.5, 4.5], z in [-2.25, 2.25]
    let centers: [(f64, f64); 6] = [
        (-2.6, 1.0), (0.0, 1.0), (2.6, 1.0),
        (-2.6, -1.0), (0.0, -1.0), (2.6, -1.0),
    ];
    let hw = 0.85;
    let hh = 0.72;
    let mut meshes = Vec::new();
    let mut trees = Vec::new();

    // Panel 0: Oren-Nayar diffuse receiving Sun + Point + Spot + AreaRect + HDRI
    meshes.push(quad_xz(centers[0].0, 0.0, centers[0].1, hw, hh));
    trees.push(ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.75, 0.7, 0.65] } },
            ShaderNode { id: "dr".into(), kind: K::ValueFloat { value: 0.6 } },
            ShaderNode { id: "si".into(), kind: K::ValueFloat { value: 0.0 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.5, metallic: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "dr".into(), to: "p".into(), to_socket: "Diffuse Roughness".into() },
            ShaderLink { from: "si".into(), to: "p".into(), to_socket: "Specular IOR Level".into() },
        ],
        output_node: Some("p".into()), ..Default::default()
    });

    // Panel 1: Opaque receiver behind colored Transparent BSDF filter (x=0, y=-0.8, z=1)
    meshes.push(quad_xz(centers[1].0, 0.0, centers[1].1, hw, hh));
    trees.push(ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8, 0.8, 0.8] } },
            ShaderNode { id: "si".into(), kind: K::ValueFloat { value: 0.0 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.5, metallic: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "si".into(), to: "p".into(), to_socket: "Specular IOR Level".into() },
        ],
        output_node: Some("p".into()), ..Default::default()
    });
    meshes.push(quad_xz(centers[1].0, -0.8, centers[1].1, hw * 0.9, hh * 0.9));
    trees.push(ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.4, 0.9, 0.65] } },
            ShaderNode { id: "t".into(), kind: K::BsdfTransparent },
        ],
        links: vec![ShaderLink { from: "c".into(), to: "t".into(), to_socket: "Color".into() }],
        output_node: Some("t".into()), ..Default::default()
    });

    // Panel 2: Partial-Alpha (0.5) red card over bright white emissive card
    meshes.push(quad_xz(centers[2].0, 0.2, centers[2].1, hw, hh));
    trees.push(ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [1.5, 1.5, 1.5], strength: 1.0 } }],
        links: vec![], output_node: Some("e".into()), ..Default::default()
    });
    meshes.push(quad_xz(centers[2].0, -0.5, centers[2].1, hw * 0.9, hh * 0.9));
    trees.push(ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.85, 0.2, 0.15] } },
            ShaderNode { id: "al".into(), kind: K::ValueFloat { value: 0.5 } },
            ShaderNode { id: "si".into(), kind: K::ValueFloat { value: 0.0 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.5, metallic: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "al".into(), to: "p".into(), to_socket: "Alpha".into() },
            ShaderLink { from: "si".into(), to: "p".into(), to_socket: "Specular IOR Level".into() },
        ],
        output_node: Some("p".into()), ..Default::default()
    });

    // Panel 3: Metallic F82 + Thin Film (380 nm, IOR 1.45) reflecting HDRI + lights
    meshes.push(quad_xz(centers[3].0, 0.0, centers[3].1, hw, hh));
    trees.push(ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.95, 0.78, 0.52] } },
            ShaderNode { id: "tf".into(), kind: K::ValueFloat { value: 380.0 } },
            ShaderNode { id: "ti".into(), kind: K::ValueFloat { value: 1.45 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.25, metallic: 1.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "tf".into(), to: "p".into(), to_socket: "Thin Film Thickness".into() },
            ShaderLink { from: "ti".into(), to: "p".into(), to_socket: "Thin Film IOR".into() },
        ],
        output_node: Some("p".into()), ..Default::default()
    });

    // Panel 4: Frosted Multi-GGX Glass slab (roughness = 0.35, IOR = 1.5) over emissive blue-white card
    meshes.push(quad_xz(centers[4].0, 0.8, centers[4].1, hw, hh));
    trees.push(ShaderNodeTree {
        nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [1.4, 1.6, 1.8], strength: 1.0 } }],
        links: vec![], output_node: Some("e".into()), ..Default::default()
    });
    meshes.push(slab_at(centers[4].0, -0.3, 0.3, centers[4].1, hw * 0.9, hh * 0.9));
    trees.push(ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.9, 0.95, 0.92] } },
            ShaderNode { id: "tw".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "io".into(), kind: K::ValueFloat { value: 1.5 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.35, metallic: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "tw".into(), to: "p".into(), to_socket: "Transmission Weight".into() },
            ShaderLink { from: "io".into(), to: "p".into(), to_socket: "IOR".into() },
        ],
        output_node: Some("p".into()), ..Default::default()
    });

    // Panel 5: Thin Wall SSS (backlit by Spot + frontlit by HDRI)
    meshes.push(quad_xz(centers[5].0, 0.0, centers[5].1, hw, hh));
    trees.push(ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.9, 0.55, 0.35] } },
            ShaderNode { id: "sw".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "sa".into(), kind: K::ValueFloat { value: 0.5 } },
            ShaderNode { id: "th".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "si".into(), kind: K::ValueFloat { value: 0.0 } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { roughness: 0.5, metallic: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() },
            ShaderLink { from: "sw".into(), to: "p".into(), to_socket: "Subsurface Weight".into() },
            ShaderLink { from: "sa".into(), to: "p".into(), to_socket: "Subsurface Anisotropy".into() },
            ShaderLink { from: "th".into(), to: "p".into(), to_socket: "Thin Wall".into() },
            ShaderLink { from: "si".into(), to: "p".into(), to_socket: "Specular IOR Level".into() },
        ],
        output_node: Some("p".into()), ..Default::default()
    });

    let objs: Vec<GpuPathTraceObject<'_>> = meshes.iter().map(|m| GpuPathTraceObject {
        mesh: m, albedo: [1.0; 3], roughness: 0.5, metallic: 0.0, emission: 0.0,
    }).collect();

    let env_rgb = vec![[0.25f32, 0.32, 0.45]; 32];
    let env = GpuEnvMap { width: 8, height: 4, rgb: &env_rgb, strength: 1.0 };
    let lights = [
        GpuLight::Point { pos: [-2.6, -2.5, 1.0], color: [1.0, 0.9, 0.8], energy: 60.0 },
        GpuLight::Spot {
            pos: [2.6, 2.0, -1.0], dir: [0.0, -1.0, 0.0], color: [1.0, 0.85, 0.7],
            energy: 80.0, spot_size: 1.2, spot_blend: 0.3,
        },
        GpuLight::AreaRect {
            pos: [0.0, -2.8, 1.0], axis_u: [1.0, 0.0, 0.0], axis_v: [0.0, 0.0, -1.0],
            size_x: 1.5, size_y: 1.5, color: [0.85, 0.95, 1.0], energy: 50.0,
        },
    ];
    let cfg = GpuPathTraceConfig {
        width: 192, height: 96, samples_per_pixel: 512, max_bounces: 8, seed: 197,
        cam_pos: [0.0, -7.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 36.0,
        aperture: 0.0, focus_dist: 7.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 0.5,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let t0 = Instant::now();
    let hdr = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &trees, &[const { None }; 9], &lights, Some(&env)).unwrap();
    let render_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // Throughput benchmark at 768x432 (16 SPP, 8 bounces)
    let cfg_bench = GpuPathTraceConfig { width: 768, height: 432, samples_per_pixel: 16, ..cfg };
    let tb = Instant::now();
    let _ = render_gpu_shader_trees_hdr_env(&objs, &cfg_bench, None, &trees, &[const { None }; 9], &lights, Some(&env)).unwrap();
    let bench_ms = tb.elapsed().as_secs_f64() * 1000.0;
    let m_path_samples_per_s = (768.0 * 432.0 * 16.0) / (bench_ms * 1000.0);

    // Sample 4x4 patch at each panel center using exact perspective projection
    let fov_tan = (36.0f64.to_radians() * 0.5).tan();
    let aspect = 192.0 / 96.0;
    let sample_panel = |cx: f64, cz: f64, y_plane: f64| -> [f32; 3] {
        let dist = y_plane - (-7.0);
        let ndc_x = cx / (dist * fov_tan * aspect);
        let ndc_y = cz / (dist * fov_tan);
        let px = ((ndc_x + 1.0) * 0.5 * 192.0).round() as usize;
        let py = ((1.0 - ndc_y) * 0.5 * 96.0).round() as usize;
        let mut a = [0.0f32; 3];
        for dy in 0..4 {
            for dx in 0..4 {
                let p = hdr.color[(py - 2 + dy) * 192 + (px - 2 + dx)];
                for c in 0..3 { a[c] += p[c]; }
            }
        }
        [a[0] / 16.0, a[1] / 16.0, a[2] / 16.0]
    };
    let p0 = sample_panel(centers[0].0, centers[0].1, 0.0);
    let p1 = sample_panel(centers[1].0, centers[1].1, 0.0);
    let p2 = sample_panel(centers[2].0, centers[2].1, -0.5);
    let p3 = sample_panel(centers[3].0, centers[3].1, 0.0);
    let p4 = sample_panel(centers[4].0, centers[4].1, -0.3);
    let p5 = sample_panel(centers[5].0, centers[5].1, 0.0);

    println!(
        "{{\"panels\":{{\"oren_nayar_multi_light\":[{},{},{}],\"transparent_colored_shadow\":[{},{},{}],\"alpha_over_emitter\":[{},{},{}],\"metal_thin_film_hdri\":[{},{},{}],\"frosted_glass_over_emitter\":[{},{},{}],\"thin_wall_sss_spot\":[{},{},{}]}},\"render_192x96_512spp_ms\":{:.2},\"bench_768x432_16spp_ms\":{:.2},\"m_samples_per_s\":{:.2}}}",
        p0[0], p0[1], p0[2], p1[0], p1[1], p1[2], p2[0], p2[1], p2[2],
        p3[0], p3[1], p3[2], p4[0], p4[1], p4[2], p5[0], p5[1], p5[2],
        render_ms, bench_ms, m_path_samples_per_s
    );
}

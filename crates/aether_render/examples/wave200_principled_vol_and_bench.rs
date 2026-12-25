use aether_geometry::{Face, Mesh};
use aether_render::gpu::pathtrace::{
    render_gpu_pathtrace_aovs, render_gpu_pathtrace_motion_vectors, render_gpu_principled_volume_hdr,
    GpuPathTraceConfig, GpuPathTraceObject, GpuPrincipledVolume, GpuVolume,
};
use aether_render::gpu::ssgi::ShIrradianceProbe;
use aether_render::gpu::viewport::VulkanViewport;
use std::time::Instant;

fn avg4x4(hdr: &[[f32; 3]], w: usize, h: usize) -> [f32; 3] {
    let (cx, cy) = (w / 2, h / 2);
    let mut a = [0.0f32; 3];
    for dy in 0..4 {
        for dx in 0..4 {
            let p = hdr[(cy - 2 + dy) * w + (cx - 2 + dx)];
            for c in 0..3 { a[c] += p[c]; }
        }
    }
    [a[0] / 16.0, a[1] / 16.0, a[2] / 16.0]
}

fn subdivided_grid(n: usize) -> Mesh {
    let mut verts = Vec::with_capacity((n + 1) * (n + 1));
    for iy in 0..=n {
        for ix in 0..=n {
            let x = (ix as f64 / n as f64) * 6.0 - 3.0;
            let y = (iy as f64 / n as f64) * 6.0 - 3.0;
            let z = 0.25 * (x * 1.3).sin() * (y * 1.1).cos();
            verts.push([x, y, z]);
        }
    }
    let mut faces = Vec::with_capacity(n * n * 2);
    for iy in 0..n {
        for ix in 0..n {
            let a = (iy * (n + 1) + ix) as u32;
            let b = a + 1;
            let c = a + (n + 1) as u32 + 1;
            let d = a + (n + 1) as u32;
            faces.push(Face { vertices: vec![a, b, c], material_index: 0, smooth: true });
            faces.push(Face { vertices: vec![a, c, d], material_index: 0, smooth: true });
        }
    }
    Mesh::new("Grid100k", verts, faces)
}

fn main() {
    // 1. Differential Principled Volume tests (uniform density box [-1, 1]^3 via 2x2x2 voxel grid)
    let box_mesh = Mesh::create_box("VolBox", [2.0, 2.0, 2.0]);
    let sentinel = Mesh::create_box("Sentinel", [0.1, 0.1, 0.1])
        .transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(0.0, -20.0, 0.0)));
    let objs_empty = [GpuPathTraceObject { mesh: &sentinel, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let dens_08 = [0.8f32; 8];
    let dens_06 = [0.6f32; 8];
    let dens_00 = [0.0f32; 8];

    let cfg_base = GpuPathTraceConfig {
        width: 32, height: 32, samples_per_pixel: 1024, max_bounces: 1, seed: 200,
        cam_pos: [0.0, -5.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 28.0,
        aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, -1.0, 0.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };

    // Case 0: Combined Scatter + Absorption under Sun (no emission)
    let v0 = GpuVolume { dims: [2, 2, 2], bmin: [-1.0; 3], bmax: [1.0; 3], density_scale: 1.0, scatter_color: [0.6, 0.8, 0.5], densities: &dens_08 };
    let pv0 = GpuPrincipledVolume { anisotropy: 0.3, absorption_color: [0.2, 0.4, 0.9], ..Default::default() };
    let cfg0 = GpuPathTraceConfig { sun_intensity: 3.0, ..cfg_base.clone() };
    let r0 = avg4x4(&render_gpu_principled_volume_hdr(&objs_empty, &cfg0, &v0, pv0, &[], None, true).unwrap().color, 32, 32);

    // Case 1: Emission + Extinction (density=0.6, color=[0.7,0.7,0.7], abs=[0.2,0.2,0.2], em_str=0.45, em_col=[0.9,0.4,0.2])
    let v1 = GpuVolume { dims: [2, 2, 2], bmin: [-1.0; 3], bmax: [1.0; 3], density_scale: 1.0, scatter_color: [0.7, 0.7, 0.7], densities: &dens_06 };
    let pv1 = GpuPrincipledVolume {
        absorption_color: [0.2, 0.2, 0.2],
        emission_strength: 0.45,
        emission_color: [0.9, 0.4, 0.2],
        ..Default::default()
    };
    let r1 = avg4x4(&render_gpu_principled_volume_hdr(&objs_empty, &cfg_base, &v1, pv1, &[], None, true).unwrap().color, 32, 32);

    // Case 2: Stefan-Boltzmann Blackbody at 2500 K (density=0.0, blackbody_intensity=1.0, tint=[1.0,0.9,0.8])
    let v2 = GpuVolume { dims: [2, 2, 2], bmin: [-1.0; 3], bmax: [1.0; 3], density_scale: 1.0, scatter_color: [1.0; 3], densities: &dens_00 };
    let pv2 = GpuPrincipledVolume {
        blackbody_intensity: 1.0,
        blackbody_tint: [1.0, 0.9, 0.8],
        temperature_k: 2500.0,
        ..Default::default()
    };
    let r2 = avg4x4(&render_gpu_principled_volume_hdr(&objs_empty, &cfg_base, &v2, pv2, &[], None, true).unwrap().color, 32, 32);

    // 2. G-5 RX 6600 High-Res (1920x1080) & 100k-triangle BVH stress benchmark + 10-frame sustained EEVEE Next
    let grid = subdivided_grid(224); // 224*224*2 = 100,352 triangles!
    let tri_count = grid.faces.len();
    let objs_hi = [GpuPathTraceObject { mesh: &grid, albedo: [0.7, 0.72, 0.75], roughness: 0.4, metallic: 0.1, emission: 0.0 }];
    let cfg_1080 = GpuPathTraceConfig {
        width: 1920, height: 1080, samples_per_pixel: 1, max_bounces: 1, seed: 1,
        cam_pos: [0.0, -7.0, 3.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 45.0,
        aperture: 0.0, focus_dist: 7.0, sun_dir: [0.4, -0.6, 0.7], sun_intensity: 2.0,
        cam_pos_end: Some([0.1, -6.9, 3.0]), cam_target_end: Some([0.05, 0.0, 0.0]),
        fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let t_aov = Instant::now();
    let aov = render_gpu_pathtrace_aovs(&objs_hi, &cfg_1080).unwrap();
    let aov_1080_100k_ms = t_aov.elapsed().as_secs_f64() * 1000.0;
    let pick_center = aov.pick(960, 540).is_some();

    let t_mv = Instant::now();
    let mv = render_gpu_pathtrace_motion_vectors(&objs_hi, &cfg_1080).unwrap();
    let mv_1080_100k_ms = t_mv.elapsed().as_secs_f64() * 1000.0;
    let mv_nonzero = mv.iter().any(|m| m[0].abs() > 1e-5 || m[1].abs() > 1e-5);

    // 10-frame sustained EEVEE Next stack at 768x432
    let mut vp = VulkanViewport::new(&[box_mesh]).unwrap();
    let probe = ShIrradianceProbe::bake_from_samples(&[
        ([0.0, 0.0, 1.0], [0.4, 0.5, 0.7]),
        ([0.0, 0.0, -1.0], [0.15, 0.13, 0.11]),
    ]);
    let _ = vp.render_with_eevee_stack_live(0.4, 0.3, 1.0, [0.0, 0.0], false, [0.7, 0.7, 0.75], 0.2, 0.35, 0.6, 0.4, probe, None, None, 0.2, true).unwrap();
    let t_ee = Instant::now();
    for i in 0..10 {
        let _ = vp.render_with_eevee_stack_live(0.4 + i as f32 * 0.05, 0.3, 1.0, [0.0, 0.0], false, [0.7, 0.7, 0.75], 0.2, 0.35, 0.6, 0.4, probe, None, None, 0.2, false).unwrap();
    }
    let eevee_10f_avg_ms = t_ee.elapsed().as_secs_f64() * 1000.0 / 10.0;
    let eevee_fps = 1000.0 / eevee_10f_avg_ms;

    println!(
        "{{\"pv_scatter_absorb_sun\":[{:?},{:?},{:?}],\"pv_emission_with_extinction\":[{:?},{:?},{:?}],\"pv_blackbody_2500k\":[{:?},{:?},{:?}],\"bench\":{{\"tris\":{},\"aov_1080p_100k_ms\":{:.2},\"pick_center_hit\":{},\"mv_1080p_100k_ms\":{:.2},\"mv_nonzero\":{},\"eevee_768x432_10f_avg_ms\":{:.2},\"eevee_fps\":{:.1}}}}}",
        r0[0], r0[1], r0[2], r1[0], r1[1], r1[2], r2[0], r2[1], r2[2],
        tri_count, aov_1080_100k_ms, pick_center, mv_1080_100k_ms, mv_nonzero,
        eevee_10f_avg_ms, eevee_fps
    );
}

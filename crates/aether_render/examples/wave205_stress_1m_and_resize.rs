//! Wave 205 RX 6600 GPU stress & dynamic resize benchmark (`G-5`):
//! - Dynamic `VulkanViewport` resize (`640×360`, `768×432`, `1280×720`, `1920×1080`) with EEVEE Next + overlay.
//! - `1,003,520`-triangle (`> 1M` tris!) BVH build + GPU `AOV+pick` + `motion_vectors` + `path trace`.

use aether_geometry::{Face, Mesh};
use aether_render::gpu::pathtrace::{
    render_gpu_pathtrace, render_gpu_pathtrace_aovs, render_gpu_pathtrace_motion_vectors,
    GpuPathTraceConfig, GpuPathTraceObject,
};
use aether_render::gpu::ssgi::ShIrradianceProbe;
use aether_render::gpu::viewport::VulkanViewport;
use std::time::Instant;

fn make_grid_mesh(name: &str, nx: usize, ny: usize, z_offset: f64) -> Mesh {
    let mut verts = Vec::with_capacity((nx + 1) * (ny + 1));
    for iy in 0..=ny {
        let y = -2.0 + 4.0 * (iy as f64 / ny as f64);
        for ix in 0..=nx {
            let x = -2.0 + 4.0 * (ix as f64 / nx as f64);
            let z = z_offset + 0.15 * (x * 2.0).sin() * (y * 2.0).cos();
            verts.push([x, y, z]);
        }
    }
    let mut faces = Vec::with_capacity(nx * ny * 2);
    let stride = nx + 1;
    for iy in 0..ny {
        for ix in 0..nx {
            let a = (iy * stride + ix) as u32;
            let b = a + 1;
            let c = a + stride as u32;
            let d = c + 1;
            faces.push(Face { vertices: vec![a, b, d], material_index: 0, smooth: true });
            faces.push(Face { vertices: vec![a, d, c], material_index: 0, smooth: true });
        }
    }
    Mesh::new(name, verts, faces)
}

fn main() -> Result<(), String> {
    let probe = ShIrradianceProbe::bake_from_samples(&[([0.0, 0.0, 1.0], [0.2, 0.22, 0.28])]);
    let box_a = Mesh::create_box("Hero", [1.0, 1.0, 1.0]);
    let mut vp = VulkanViewport::new(&[box_a])?;
    let mut resize_rows = Vec::new();
    for &(w, h) in &[(640u32, 360u32), (768, 432), (1280, 720), (1920, 1080), (768, 432)] {
        vp.resize(w, h)?;
        // Warm up allocation + pipelines
        let _ = vp.render_with_eevee_stack_live_overlay(
            0.35, 0.45, 0.9, [0.0, 0.0], true, [0.6, 0.65, 0.72], 0.2, 0.35,
            0.3, 0.2, probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, true, true, Some(0),
        )?;
        let t0 = Instant::now();
        let mut bytes = 0usize;
        for _ in 0..5 {
            let img = vp.render_with_eevee_stack_live_overlay(
                0.35, 0.45, 0.9, [0.0, 0.0], true, [0.6, 0.65, 0.72], 0.2, 0.35,
                0.3, 0.2, probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 0.5, false, true, true, Some(0),
            )?;
            bytes = img.len();
        }
        let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / 5.0;
        let expected = (w as usize) * (h as usize) * 4;
        if bytes != expected {
            return Err(format!("Unexpected RGBA length {bytes} != {expected} at {w}x{h}"));
        }
        resize_rows.push(format!(
            "{{\"width\":{w},\"height\":{h},\"avg_ms\":{avg_ms:.2},\"fps\":{:.1}}}",
            1000.0 / avg_ms.max(1e-6)
        ));
    }

    // Build 1,000,000+ triangles: 710 * 705 * 2 = 1,001,100 triangles!
    let t_mesh = Instant::now();
    let mega = make_grid_mesh("Mega1M", 710, 705, 0.0);
    let tri_count = mega.faces.len();
    let mesh_ms = t_mesh.elapsed().as_secs_f64() * 1000.0;
    let objs = [GpuPathTraceObject {
        mesh: &mega,
        albedo: [0.7, 0.72, 0.75],
        roughness: 0.45,
        metallic: 0.1,
        emission: 0.0,
    }];
    let cfg = GpuPathTraceConfig {
        width: 1280,
        height: 720,
        samples_per_pixel: 1,
        max_bounces: 2,
        seed: 205,
        cam_pos: [0.0, -4.5, 3.0],
        cam_target: [0.0, 0.0, 0.0],
        fov_deg: 45.0,
        aperture: 0.0,
        focus_dist: 5.4,
        sun_dir: [0.4, -0.5, 0.8],
        sun_intensity: 3.0,
        cam_pos_end: Some([0.2, -4.5, 3.0]),
        cam_target_end: Some([0.2, 0.0, 0.0]),
        fog_density: 0.0,
        fog_color: [0.0; 3],
        use_aces: true,
    };

    let t_aov = Instant::now();
    let aov = render_gpu_pathtrace_aovs(&objs, &cfg)?;
    let aov_ms = t_aov.elapsed().as_secs_f64() * 1000.0;
    let center_pick = aov.pick(640, 360).is_some();

    let t_mv = Instant::now();
    let mv = render_gpu_pathtrace_motion_vectors(&objs, &cfg)?;
    let mv_ms = t_mv.elapsed().as_secs_f64() * 1000.0;
    let mv_nonzero = mv.iter().any(|v| v[0].abs() > 0.1);

    let mut cfg_pt = cfg.clone();
    cfg_pt.width = 640;
    cfg_pt.height = 360;
    cfg_pt.samples_per_pixel = 4;
    let t_pt = Instant::now();
    let pt = render_gpu_pathtrace(&objs, &cfg_pt)?;
    let pt_ms = t_pt.elapsed().as_secs_f64() * 1000.0;
    let pt_ok = pt.len() == 640 * 360 * 4 && pt.iter().any(|&v| v > 10 && v < 255);

    println!(
        "{{\"adapter\":{:?},\"resize\":[{}],\"mega_tris\":{tri_count},\"mesh_build_ms\":{mesh_ms:.2},\"aov_1280x720_ms\":{aov_ms:.2},\"center_pick\":{center_pick},\"mv_1280x720_ms\":{mv_ms:.2},\"mv_nonzero\":{mv_nonzero},\"pt_640x360_4spp_ms\":{pt_ms:.2},\"pt_ok\":{pt_ok}}}",
        vp.adapter_name,
        resize_rows.join(","),
    );
    Ok(())
}

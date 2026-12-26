//! Wave 214 differential harness: consumes real Blender 5.2.2 LTS Mantaflow `PointDataGrid`
//! `.vdb` frames (`particles`, `particles_velocity`) via A4's `read_point_data_grid`, packs them
//! under `GpuPointBudget`, and renders depth-composited BVH-shadowed particle spheres on Vulkan.

use aether_geometry::Mesh;
use aether_io::vdb_dense::{read_point_data_grid, PointDataBudget};
use aether_math::{Mat4, Vec3};
use aether_render::gpu::sparse_points::{
    render_sparse_points_gpu, GpuPointBudget, GpuPointCloud, SparsePointRenderConfig,
};

fn mean_lit(img: &[[f32; 4]]) -> ([f32; 3], usize) {
    let mut s = [0.0f32; 3];
    let mut n = 0usize;
    for p in img {
        if p[3] > 0.5 {
            s[0] += p[0];
            s[1] += p[1];
            s[2] += p[2];
            n += 1;
        }
    }
    if n > 0 {
        ([s[0] / n as f32, s[1] / n as f32, s[2] / n as f32], n)
    } else {
        ([0.0; 3], 0)
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err("Usage: wave214_sparse_points <frame1.vdb> <frame2.vdb>".into());
    }
    let b1 = std::fs::read(&args[1]).map_err(|e| e.to_string())?;
    let b2 = std::fs::read(&args[2]).map_err(|e| e.to_string())?;
    let g1 = read_point_data_grid(&b1, "particles", PointDataBudget::default()).map_err(|e| e.to_string())?;
    let g2 = read_point_data_grid(&b2, "particles", PointDataBudget::default()).map_err(|e| e.to_string())?;

    let budget_err_pts = GpuPointCloud::from_point_data_grid(&g1, GpuPointBudget { max_points: 1, max_gpu_bytes: 1024 * 1024 }).is_err();
    let budget_err_bytes = GpuPointCloud::from_point_data_grid(&g1, GpuPointBudget { max_points: 100_000, max_gpu_bytes: 64 }).is_err();

    let c1 = GpuPointCloud::from_point_data_grid(&g1, GpuPointBudget::default())?;
    let c2 = GpuPointCloud::from_point_data_grid(&g2, GpuPointBudget::default())?;
    let ctr = [
        0.5 * (c1.world_min[0] + c1.world_max[0]),
        0.5 * (c1.world_min[1] + c1.world_max[1]),
        0.5 * (c1.world_min[2] + c1.world_max[2]),
    ];
    let cfg = SparsePointRenderConfig {
        width: 64,
        height: 64,
        cam_pos: [ctr[0], ctr[1] - 3.0, ctr[2]],
        cam_target: ctr,
        fov_deg: 40.0,
        radius: 0.08,
        sun_dir: [0.0, -1.0, 0.25],
        sun_intensity: 1.0,
        ambient: 0.0,
        base_color: [0.0, 0.2, 1.0],
        fast_color: [1.0, 0.1, 0.0],
        speed_scale: 0.45,
    };
    let img1 = render_sparse_points_gpu(&c1, &cfg, &[], &[], &[])?;
    let (m1, hit1) = mean_lit(&img1);
    let img2 = render_sparse_points_gpu(&c2, &cfg, &[], &[], &[])?;
    let (m2, hit2) = mean_lit(&img2);

    // BVH sun shadow blocker sitting right between the sun and particle cluster.
    let blocker = Mesh::create_box("Block", [4.0, 0.2, 4.0])
        .transformed(Mat4::from_translation(Vec3::new(ctr[0] as f64, (ctr[1] - 1.2) as f64, ctr[2] as f64)));
    let img_sh = render_sparse_points_gpu(&c1, &cfg, &[&blocker], &[], &[])?;
    let (m_sh, _) = mean_lit(&img_sh);

    // Depth composite: background behind cluster leaves lit particles intact; foreground occludes completely.
    let n_px = (cfg.width * cfg.height) as usize;
    let bg_rgb = vec![[0.2f32, 0.8, 0.1]; n_px];
    let far_d = vec![100.0f32; n_px];
    let near_d = vec![0.1f32; n_px];
    let img_far = render_sparse_points_gpu(&c1, &cfg, &[], &bg_rgb, &far_d)?;
    let img_near = render_sparse_points_gpu(&c1, &cfg, &[], &bg_rgb, &near_d)?;
    let fg_err = img_near.iter().map(|p| (p[0] - 0.2).abs().max((p[1] - 0.8).abs()).max((p[2] - 0.1).abs())).fold(0.0f32, f32::max);
    let bg_pass_ok = img_far.iter().zip(img1.iter()).filter(|(_, p)| p[3] > 0.5).all(|(f, p)| (f[0] - p[0]).abs() < 1e-6 && (f[2] - p[2]).abs() < 1e-6);
    let bg_leak_err = img_far.iter().zip(img1.iter()).filter(|(_, p)| p[3] == 0.0).map(|(f, _)| (f[1] - 0.8).abs()).fold(0.0f32, f32::max);
    let bad_bg_err = render_sparse_points_gpu(&c1, &cfg, &[], &bg_rgb[..10], &far_d).is_err();

    println!(
        "{{\"count1\":{},\"count2\":{},\"gpu_bytes1\":{},\"wmin1\":[{},{},{}],\"wmax1\":[{},{},{}],\"max_speed1\":{},\"max_speed2\":{},\"hit1\":{},\"hit2\":{},\"mean1\":[{},{},{}],\"mean2\":[{},{},{}],\"shadow_mean\":[{},{},{}],\"fg_err\":{},\"bg_leak_err\":{},\"bg_pass_ok\":{},\"budget_err_pts\":{},\"budget_err_bytes\":{},\"bad_bg_err\":{}}}",
        c1.count, c2.count, c1.gpu_bytes,
        c1.world_min[0], c1.world_min[1], c1.world_min[2],
        c1.world_max[0], c1.world_max[1], c1.world_max[2],
        c1.max_speed, c2.max_speed, hit1, hit2,
        m1[0], m1[1], m1[2], m2[0], m2[1], m2[2], m_sh[0], m_sh[1], m_sh[2],
        fg_err, bg_leak_err, bg_pass_ok, budget_err_pts, budget_err_bytes, bad_bg_err
    );
    Ok(())
}

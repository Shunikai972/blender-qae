//! Wave 220 differential harness: velocity-aligned capsule splats & screen-space tile binning
//! over a real Blender 5.2.2 LTS Mantaflow liquid `PointDataGrid` (frame 2 with non-zero velocity).

use aether_geometry::{Face, Mesh};
use aether_io::vdb_dense::read_point_data_grid;
use aether_render::gpu::sparse_points::{
    render_sparse_point_capsules_gpu, render_sparse_points_gpu, GpuPointBudget, GpuPointCloud,
    GpuVelocityPointCloud, SparseCapsuleRenderConfig, SparsePointRenderConfig,
};

fn make_slab(y: f64) -> Mesh {
    Mesh::new(
        "Slab",
        vec![[-5.0, y, -5.0], [5.0, y, -5.0], [5.0, y, 5.0], [-5.0, y, 5.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave220_sparse_capsules <fluid_data_0002.vdb>".into());
    }
    let vdb_bytes = std::fs::read(&args[1]).map_err(|e| e.to_string())?;
    let grid = read_point_data_grid(&vdb_bytes, "particles", Default::default())
        .map_err(|e| format!("read_point_data_grid failed: {e}"))?;
    let budget = GpuPointBudget::default();
    let sph_cloud = GpuPointCloud::from_point_data_grid(&grid, budget)?;
    let cap_cloud = GpuVelocityPointCloud::from_point_data_grid(&grid, budget)?;
    let c = [
        0.5 * (cap_cloud.world_min[0] + cap_cloud.world_max[0]),
        0.5 * (cap_cloud.world_min[1] + cap_cloud.world_max[1]),
        0.5 * (cap_cloud.world_min[2] + cap_cloud.world_max[2]),
    ];
    let cam = [c[0], c[1] - 3.6, c[2] + 0.6];
    let (w, h) = (192u32, 108u32);
    let sph_cfg = SparsePointRenderConfig {
        width: w, height: h, cam_pos: cam, cam_target: c, fov_deg: 42.0,
        radius: 0.04, sun_dir: [0.2, -0.4, 0.9], sun_intensity: 1.4, ambient: 0.15,
        base_color: [0.1, 0.45, 0.95], fast_color: [1.0, 0.25, 0.1], speed_scale: 0.45,
    };
    let cap0_cfg = SparseCapsuleRenderConfig {
        width: w, height: h, cam_pos: cam, cam_target: c, fov_deg: 42.0,
        radius: 0.04, shutter_time: 0.0, max_capsule_len: 0.5,
        sun_dir: [0.2, -0.4, 0.9], sun_intensity: 1.4, ambient: 0.15,
        base_color: [0.1, 0.45, 0.95], fast_color: [1.0, 0.25, 0.1], speed_scale: 0.45,
        tile_size: 16, max_tile_refs: 500_000,
    };
    let sph_img = render_sparse_points_gpu(&sph_cloud, &sph_cfg, &[], &[], &[])?;
    let (cap0_img, st0) = render_sparse_point_capsules_gpu(&cap_cloud, &cap0_cfg, &[], &[], &[])?;
    let mut max_err_zero_shutter = 0.0f32;
    for (a, b) in sph_img.iter().zip(cap0_img.iter()) {
        for k in 0..4 {
            max_err_zero_shutter = max_err_zero_shutter.max((a[k] - b[k]).abs());
        }
    }
    let mut cap1_cfg = cap0_cfg.clone();
    cap1_cfg.shutter_time = 0.18;
    let (cap1_img, st1) = render_sparse_point_capsules_gpu(&cap_cloud, &cap1_cfg, &[], &[], &[])?;
    let hits0 = cap0_img.iter().filter(|p| p[3] > 0.5).count();
    let hits1 = cap1_img.iter().filter(|p| p[3] > 0.5).count();

    let bg_rgb = vec![[0.2f32, 0.8, 0.3]; (w * h) as usize];
    let bg_far = vec![100.0f32; (w * h) as usize];
    let bg_near = vec![0.1f32; (w * h) as usize];
    let (fg_img, _) = render_sparse_point_capsules_gpu(&cap_cloud, &cap1_cfg, &[], &bg_rgb, &bg_far)?;
    let (bg_img, _) = render_sparse_point_capsules_gpu(&cap_cloud, &cap1_cfg, &[], &bg_rgb, &bg_near)?;
    let mut fg_err = 0.0f32;
    let mut bg_err = 0.0f32;
    for i in 0..(w * h) as usize {
        if cap1_img[i][3] > 0.5 {
            for k in 0..3 { fg_err = fg_err.max((fg_img[i][k] - cap1_img[i][k]).abs()); }
        }
        for k in 0..3 { bg_err = bg_err.max((bg_img[i][k] - bg_rgb[i][k]).abs()); }
    }

    let roof = make_slab(c[1] as f64);
    let roof_top = Mesh::new(
        "Roof",
        vec![[-5.0, -5.0, (cap_cloud.world_max[2] + 1.0) as f64], [5.0, -5.0, (cap_cloud.world_max[2] + 1.0) as f64], [5.0, 5.0, (cap_cloud.world_max[2] + 1.0) as f64], [-5.0, 5.0, (cap_cloud.world_max[2] + 1.0) as f64]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let _ = roof;
    let mut cap_sh_cfg = cap1_cfg.clone();
    cap_sh_cfg.ambient = 0.0;
    let (sh_img, _) = render_sparse_point_capsules_gpu(&cap_cloud, &cap_sh_cfg, &[&roof_top], &[], &[])?;
    let max_shadow = sh_img.iter().filter(|p| p[3] > 0.5).fold(0.0f32, |acc, p| acc.max(p[0]).max(p[1]).max(p[2]));

    let mut over_budget = cap1_cfg;
    over_budget.max_tile_refs = 4;
    let budget_rejected = render_sparse_point_capsules_gpu(&cap_cloud, &over_budget, &[], &[], &[]).is_err();

    println!(
        "{{\"count\":{},\"max_speed\":{},\"max_err_zero_shutter\":{},\"hits0\":{},\"hits1\":{},\"fg_err\":{},\"bg_err\":{},\"max_shadow\":{},\"budget_rejected\":{},\"total_refs0\":{},\"total_refs1\":{},\"gpu_bytes1\":{},\"bin_ms1\":{},\"gpu_ms1\":{}}}",
        cap_cloud.count, cap_cloud.max_speed, max_err_zero_shutter, hits0, hits1, fg_err, bg_err, max_shadow, budget_rejected, st0.total_tile_refs, st1.total_tile_refs, st1.gpu_bytes, st1.bin_ms, st1.gpu_ms
    );
    Ok(())
}

//! Wave 211 verification harness: OpenVDB Sparse GPU V3 — mesh-shadowed & BVH-depth-composited
//! sparse volume raymarcher (`<= 7` storage buffers, zero dense `side^3` expansion).

use aether_geometry::Mesh;
use aether_io::vdb_dense::{read_sparse_grid, SparseStreamBudget};
use aether_render::gpu::pathtrace::{
    render_gpu_pathtrace_aovs, render_gpu_pathtrace_hdr, GpuPathTraceConfig, GpuPathTraceObject,
};
use aether_render::gpu::sparse_vdb::{
    render_sparse_vdb_lit_volume_gpu, render_sparse_vdb_mesh_shadowed_gpu, GpuSparseBudget,
    GpuSparseVdb, SparseLitVolumeConfig,
};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let vdb_path = args.get(1).ok_or("Usage: wave211_sparse_vdb_mesh_composite <ray_ref.vdb> <out.json>")?;
    let out_path = args.get(2).ok_or("missing out.json")?;
    let bytes = std::fs::read(vdb_path).map_err(|e| e.to_string())?;
    let grid = read_sparse_grid::<1>(&bytes, "density").ok_or("missing density grid")?;
    let stream = grid
        .affine_stream_view(SparseStreamBudget {
            max_tiles: 262_144,
            max_leaf_blocks: 8_192,
            max_source_bytes: 64 * 1024 * 1024,
        })
        .map_err(|e| format!("{e:?}"))?;
    let gpu = GpuSparseVdb::from_stream(&stream, GpuSparseBudget::default())?;

    let (w, h) = (17u32, 17u32);
    let center = (h / 2) * w + (w / 2);
    let cfg = SparseLitVolumeConfig {
        width: w,
        height: h,
        steps: 64,
        shadow_steps: 16,
        cam_pos: [4.0, -8.0, 4.0],
        cam_target: [4.0, 4.0, 4.0],
        fov_deg: 45.0,
        box_min: [0.0, 0.0, 0.0],
        box_max: [8.0, 8.0, 8.0],
        density_scale: 0.4,
        scatter_albedo: [0.9, 0.9, 0.9],
        absorption_sigma: 0.1,
        anisotropy_g: 0.0,
        sun_dir: [1.0, 0.0, 0.0],
        sun_color: [1.0, 1.0, 1.0],
        sun_intensity: 4.0,
        emission_rgb: [0.0, 0.0, 0.0],
    };

    // 1. Empty occluders must match W204 render_sparse_vdb_lit_volume_gpu bit-close.
    let v2 = render_sparse_vdb_lit_volume_gpu(&gpu, &cfg)?;
    let v3_empty = render_sparse_vdb_mesh_shadowed_gpu(&gpu, &cfg, &[], &[], &[])?;
    let empty_err = v2
        .iter()
        .zip(v3_empty.iter())
        .flat_map(|(a, b)| (0..4).map(move |k| (a[k] - b[k]).abs()))
        .fold(0.0f32, f32::max);

    // 2. Solid wall between sun (+X) and plume casts an exact BVH shadow (radiance drops to 0.0).
    let sun_wall = Mesh::create_box("SunWall", [1.0, 20.0, 20.0]).transformed(
        aether_math::Mat4::from_translation(aether_math::Vec3::new(12.0, 4.0, 4.0)),
    );
    let v3_shadowed = render_sparse_vdb_mesh_shadowed_gpu(&gpu, &cfg, &[&sun_wall], &[], &[])?;
    let lit_c = v3_empty[center as usize];
    let sh_c = v3_shadowed[center as usize];

    // 3. Solid background box rendered by GPU pathtrace HDR + AOV depth composite through sparse plume.
    let bg_box = Mesh::create_box("BgWall", [20.0, 1.0, 20.0]).transformed(
        aether_math::Mat4::from_translation(aether_math::Vec3::new(4.0, 12.0, 4.0)),
    );
    let pt_cfg = GpuPathTraceConfig {
        width: w, height: h, samples_per_pixel: 4, max_bounces: 1, seed: 211,
        cam_pos: cfg.cam_pos, cam_target: cfg.cam_target, fov_deg: cfg.fov_deg,
        aperture: 0.0, focus_dist: 12.0, sun_dir: [0.0, -1.0, 0.2], sun_intensity: 2.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let pt_objs = [GpuPathTraceObject { mesh: &bg_box, albedo: [0.8, 0.2, 0.2], roughness: 0.8, metallic: 0.0, emission: 1.0 }];
    let bg_hdr = render_gpu_pathtrace_hdr(&pt_objs, &pt_cfg, None, None)?;
    let bg_aov = render_gpu_pathtrace_aovs(&pt_objs, &pt_cfg)?;
    let comp_behind = render_sparse_vdb_mesh_shadowed_gpu(&gpu, &cfg, &[&bg_box], &bg_hdr.color, &bg_aov.depth)?;
    let ci = center as usize;
    let exp_behind = [
        v3_empty[ci][0] + v3_empty[ci][3] * bg_hdr.color[ci][0],
        v3_empty[ci][1] + v3_empty[ci][3] * bg_hdr.color[ci][1],
        v3_empty[ci][2] + v3_empty[ci][3] * bg_hdr.color[ci][2],
    ];
    let behind_err = (0..3).map(|k| (comp_behind[ci][k] - exp_behind[k]).abs()).fold(0.0f32, f32::max);

    // 4. Solid foreground box in front of plume (y = -4.0) completely blocks volume raymarch.
    let fg_box = Mesh::create_box("FgWall", [20.0, 1.0, 20.0]).transformed(
        aether_math::Mat4::from_translation(aether_math::Vec3::new(4.0, -4.0, 4.0)),
    );
    let fg_objs = [GpuPathTraceObject { mesh: &fg_box, albedo: [0.2, 0.8, 0.3], roughness: 0.8, metallic: 0.0, emission: 1.0 }];
    let fg_hdr = render_gpu_pathtrace_hdr(&fg_objs, &pt_cfg, None, None)?;
    let fg_aov = render_gpu_pathtrace_aovs(&fg_objs, &pt_cfg)?;
    let comp_front = render_sparse_vdb_mesh_shadowed_gpu(&gpu, &cfg, &[&fg_box], &fg_hdr.color, &fg_aov.depth)?;
    let front_err = (0..3)
        .map(|k| (comp_front[ci][k] - fg_hdr.color[ci][k]).abs())
        .fold(0.0f32, f32::max)
        .max((comp_front[ci][3] - 1.0).abs());

    // 5. Validation rejection on mismatched bg_rgb/bg_depth length.
    let rejected = render_sparse_vdb_mesh_shadowed_gpu(&gpu, &cfg, &[], &[[0.0; 3]; 2], &[]).is_err();

    let json = format!(
        "{{\"gpu_bytes\":{},\"empty_err\":{:.8},\"lit_rgb\":[{:.6},{:.6},{:.6}],\"lit_trans\":{:.6},\"shadow_rgb\":[{:.6},{:.6},{:.6}],\"behind_err\":{:.8},\"front_err\":{:.8},\"rejected\":{}}}",
        gpu.gpu_bytes, empty_err,
        lit_c[0], lit_c[1], lit_c[2], lit_c[3],
        sh_c[0], sh_c[1], sh_c[2],
        behind_err, front_err, rejected
    );
    std::fs::write(out_path, json).map_err(|e| e.to_string())?;
    Ok(())
}

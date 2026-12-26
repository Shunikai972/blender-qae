//! Wave 204 verification harness: OpenVDB Sparse GPU V2
//! - Exact trilinear affine world-space sampling (cross-leaf/tile/negative coords, raw inactive value preserved, active fraction).
//! - Physically-based lit sparse volume raymarching (HG anisotropy phase, self-shadow raymarch, Beer-Lambert transmittance, inactive tile ignored).

use aether_io::vdb_dense::{read_sparse_grid, SparseStreamBudget};
use aether_render::gpu::sparse_vdb::{
    render_sparse_vdb_lit_volume_gpu, sample_sparse_vdb_trilinear_world_gpu, GpuSparseBudget,
    GpuSparseVdb, SparseLitVolumeConfig,
};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(args.get(1).ok_or("expected tmp dir")?);
    let half_bytes = std::fs::read(dir.join("half_ref.vdb")).map_err(|e| e.to_string())?;
    let ray_bytes = std::fs::read(dir.join("ray_ref.vdb")).map_err(|e| e.to_string())?;

    let stream_budget = SparseStreamBudget {
        max_tiles: 262_144,
        max_leaf_blocks: 8_192,
        max_source_bytes: 64 * 1024 * 1024,
    };
    let gpu_budget = GpuSparseBudget {
        max_tiles: 262_144,
        max_leaf_blocks: 8_192,
        max_source_bytes: 64 * 1024 * 1024,
        max_gpu_bytes: 128 * 1024 * 1024,
    };

    // 1. Trilinear queries on sheared affine scalar grid (leaf + tile + negative + boundary + inactive)
    let gs = read_sparse_grid::<1>(&half_bytes, "scalar").ok_or("missing scalar grid")?;
    let ss = gs.affine_stream_view(stream_budget).map_err(|e| format!("{e:?}"))?;
    let gpu_s = GpuSparseVdb::from_stream(&ss, gpu_budget)?;
    let m = ss.index_to_world();
    let idx_pts: &[[f64; 3]] = &[
        [0.5, 0.25, 0.75],
        [7.5, 0.0, 0.0],          // leaf boundary x=7..8
        [-0.5, 0.5, 0.5],         // negative fractional crossing leaf/bg
        [16.25, 16.5, 16.75],     // inside tile
        [127.5, 127.5, 127.5],    // tile boundary
        [256.5, 256.5, 256.5],
        [-1000000.25, 12.0, -32.0],
    ];
    let world_pts: Vec<[f32; 3]> = idx_pts
        .iter()
        .map(|&[x, y, z]| {
            [
                (x * m[0][0] + y * m[1][0] + z * m[2][0] + m[3][0]) as f32,
                (x * m[0][1] + y * m[1][1] + z * m[2][1] + m[3][1]) as f32,
                (x * m[0][2] + y * m[1][2] + z * m[2][2] + m[3][2]) as f32,
            ]
        })
        .collect();
    let tri_gpu = sample_sparse_vdb_trilinear_world_gpu(&gpu_s, &world_pts)?;

    // Exact CPU reference trilinear on A4's SparseAffineStream::sample (handles f64 precision)
    let mut cpu_ref = Vec::with_capacity(idx_pts.len());
    let mut max_val_err = 0.0f32;
    let mut max_act_err = 0.0f32;
    for (i, &[x, y, z]) in idx_pts.iter().enumerate() {
        let p0 = [x.floor() as i32, y.floor() as i32, z.floor() as i32];
        let [fx, fy, fz] = [(x - p0[0] as f64) as f32, (y - p0[1] as f64) as f32, (z - p0[2] as f64) as f32];
        let sp = |dx: i32, dy: i32, dz: i32| {
            let (v, on) = ss.sample([p0[0] + dx, p0[1] + dy, p0[2] + dz]);
            (v[0], if on { 1.0f32 } else { 0.0f32 })
        };
        let lerp = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let c00 = lerp(sp(0, 0, 0), sp(1, 0, 0), fx);
        let c10 = lerp(sp(0, 1, 0), sp(1, 1, 0), fx);
        let c01 = lerp(sp(0, 0, 1), sp(1, 0, 1), fx);
        let c11 = lerp(sp(0, 1, 1), sp(1, 1, 1), fx);
        let c0 = lerp(c00, c10, fy);
        let c1 = lerp(c01, c11, fy);
        let ref_v = lerp(c0, c1, fz);
        cpu_ref.push(ref_v);
        max_val_err = max_val_err.max((tri_gpu[i].0[0] - ref_v.0).abs());
        max_act_err = max_act_err.max((tri_gpu[i].1 - ref_v.1).abs());
    }

    // 2. Lit sparse volume raymarcher (active tile [0..8) density=0.5 + inactive non-bg tile [16..24) density=5.0)
    let gr = read_sparse_grid::<1>(&ray_bytes, "density").ok_or("missing density grid")?;
    let sr = gr.affine_stream_view(stream_budget).map_err(|e| format!("{e:?}"))?;
    let gpu_r = GpuSparseVdb::from_stream(&sr, gpu_budget)?;
    let base = SparseLitVolumeConfig {
        width: 32, height: 32, steps: 256, shadow_steps: 0,
        cam_pos: [12.0, -20.0, 4.0], cam_target: [12.0, 4.0, 4.0], fov_deg: 60.0,
        box_min: [-4.0, -4.0, -4.0], box_max: [28.0, 12.0, 12.0],
        density_scale: 0.8, scatter_albedo: [0.9, 0.85, 0.8], absorption_sigma: 0.1,
        anisotropy_g: 0.6, sun_dir: [0.0, 1.0, 0.0], sun_color: [1.0, 1.0, 1.0],
        sun_intensity: 4.0, emission_rgb: [0.0, 0.0, 0.0],
    };
    let img_fwd_noshad = render_sparse_vdb_lit_volume_gpu(&gpu_r, &base)?;
    let mut cfg_back = base.clone();
    cfg_back.sun_dir = [0.0, -1.0, 0.0];
    let img_back_noshad = render_sparse_vdb_lit_volume_gpu(&gpu_r, &cfg_back)?;
    let mut cfg_shad = base.clone();
    cfg_shad.shadow_steps = 32;
    let img_fwd_shad = render_sparse_vdb_lit_volume_gpu(&gpu_r, &cfg_shad)?;

    let p_fwd = img_fwd_noshad[16 * 32 + 5];
    let p_back = img_back_noshad[16 * 32 + 5];
    let p_shad = img_fwd_shad[16 * 32 + 5];
    let p_inact = img_fwd_shad[16 * 32 + 26];

    let fmt_tri = |v: &[([f32; 3], f32)]| -> String {
        v.iter().map(|(a, w)| format!("[{:?},{:?}]", a[0], w)).collect::<Vec<_>>().join(",")
    };
    let fmt_ref = |v: &[(f32, f32)]| -> String {
        v.iter().map(|(a, w)| format!("[{:?},{:?}]", a, w)).collect::<Vec<_>>().join(",")
    };
    println!(
        "{{\"gpu_bytes\":{},\"max_val_err\":{:?},\"max_act_err\":{:?},\"tri_gpu\":[{}],\"tri_cpu\":[{}],\"lit_fwd_noshad\":[{:?},{:?},{:?},{:?}],\"lit_back_noshad\":[{:?},{:?},{:?},{:?}],\"lit_fwd_shad\":[{:?},{:?},{:?},{:?}],\"lit_inactive\":[{:?},{:?},{:?},{:?}]}}",
        gpu_s.gpu_bytes, max_val_err, max_act_err, fmt_tri(&tri_gpu), fmt_ref(&cpu_ref),
        p_fwd[0], p_fwd[1], p_fwd[2], p_fwd[3],
        p_back[0], p_back[1], p_back[2], p_back[3],
        p_shad[0], p_shad[1], p_shad[2], p_shad[3],
        p_inact[0], p_inact[1], p_inact[2], p_inact[3],
    );
    Ok(())
}

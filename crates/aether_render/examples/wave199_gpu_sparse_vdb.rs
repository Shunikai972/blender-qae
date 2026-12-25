use aether_io::vdb_dense::{read_sparse_grid, read_sparse_mapped_grid, SparseStreamBudget};
use aether_render::gpu::sparse_vdb::{
    render_sparse_vdb_volume_gpu, sample_sparse_vdb_index_gpu, sample_sparse_vdb_world_gpu,
    GpuSparseBudget, GpuSparseVdb,
};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(args.get(1).expect("expected tmp dir"));
    let half_bytes = std::fs::read(dir.join("half_ref.vdb")).expect("read half_ref.vdb");
    let frustum_bytes = std::fs::read(dir.join("frustum_ref.vdb")).expect("read frustum_ref.vdb");
    let smoke_bytes = std::fs::read(dir.join("ray_ref.vdb")).expect("read ray_ref.vdb");

    // 1. Scalar + Vector 68.7B active voxel grids (3 tiles + 2 leaves, sheared affine + x=-1,000,000)
    let gs = read_sparse_grid::<1>(&half_bytes, "scalar").expect("scalar sparse");
    let gv = read_sparse_grid::<3>(&half_bytes, "vector").expect("vector sparse");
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
    let ss = gs.affine_stream_view(stream_budget).expect("scalar stream");
    let sv = gv.affine_stream_view(stream_budget).expect("vector stream");
    let gpu_s = GpuSparseVdb::from_stream(&ss, gpu_budget).expect("gpu scalar");
    let gpu_v = GpuSparseVdb::from_stream(&sv, gpu_budget).expect("gpu vector");

    // Explicit refusals: GPU byte budget, tile budget, leaf budget, non-affine frustum
    let reject_gpu_bytes = GpuSparseVdb::from_stream(
        &ss,
        GpuSparseBudget { max_gpu_bytes: 64, ..gpu_budget },
    )
    .is_err();
    let reject_tiles = GpuSparseVdb::from_stream(
        &ss,
        GpuSparseBudget { max_tiles: 1, ..gpu_budget },
    )
    .is_err();
    let reject_leaves = GpuSparseVdb::from_stream(
        &ss,
        GpuSparseBudget { max_leaf_blocks: 1, ..gpu_budget },
    )
    .is_err();
    let gf = read_sparse_mapped_grid::<1>(&frustum_bytes, "frustum").expect("frustum mapped");
    let reject_frustum = gf.affine_stream_view(stream_budget).is_err();

    let pos: Vec<[i32; 3]> = vec![
        [-1_000_000, 12, -32],
        [0, 0, 0], [1, 0, 0], [2, 0, 0], [3, 0, 0],
        [4, 0, 0], [5, 0, 0], [6, 0, 0], [7, 0, 0],
        [17, 17, 17],
        [257, 257, 257],
        [4097, 4097, 4097],
        [-555, 999, 123], // background
    ];
    let s_res = sample_sparse_vdb_index_gpu(&gpu_s, &pos).expect("gpu scalar idx");
    let v_res = sample_sparse_vdb_index_gpu(&gpu_v, &pos).expect("gpu vector idx");
    // Exact CPU-vs-GPU parity check against A4's SparseAffineStream::sample
    let mut cpu_gpu_max_err = 0.0f32;
    for (i, &p) in pos.iter().enumerate() {
        let (cv, con) = ss.sample(p);
        assert_eq!(s_res[i].1, con, "scalar active mismatch at {p:?}");
        cpu_gpu_max_err = cpu_gpu_max_err.max((s_res[i].0[0] - cv[0]).abs());
        let (vv, von) = sv.sample(p);
        assert_eq!(v_res[i].1, von, "vector active mismatch at {p:?}");
        for c in 0..3 {
            cpu_gpu_max_err = cpu_gpu_max_err.max((v_res[i].0[c] - vv[c]).abs());
        }
    }

    // World-space sheared affine queries (computed via Blender's exact matrix on integer centers)
    let m = ss.index_to_world();
    let world_pts: Vec<[f32; 3]> = pos
        .iter()
        .take(12)
        .map(|p| {
            let [x, y, z] = [p[0] as f64, p[1] as f64, p[2] as f64];
            [
                (x * m[0][0] + y * m[1][0] + z * m[2][0] + m[3][0]) as f32,
                (x * m[0][1] + y * m[1][1] + z * m[2][1] + m[3][1]) as f32,
                (x * m[0][2] + y * m[1][2] + z * m[2][2] + m[3][2]) as f32,
            ]
        })
        .collect();
    let sw_res = sample_sparse_vdb_world_gpu(&gpu_s, &world_pts).expect("gpu scalar world");

    // 2. Sparse GPU raymarch against ray_ref.vdb (active tile [0..8) density=0.5 + inactive non-bg tile [16..24) density=5.0)
    let gr = read_sparse_grid::<1>(&smoke_bytes, "density").expect("ray density");
    let sr = gr.affine_stream_view(stream_budget).expect("ray stream");
    let gpu_r = GpuSparseVdb::from_stream(&sr, gpu_budget).expect("gpu ray");
    let img = render_sparse_vdb_volume_gpu(
        &gpu_r,
        32, 32, 256,
        [12.0, -20.0, 4.0],
        [12.0, 4.0, 4.0],
        60.0,
        [-4.0, -4.0, -4.0],
        [28.0, 12.0, 12.0],
        [0.8, 0.6, 0.4],
        0.4,
    )
    .expect("sparse raymarch");
    // Left ray (px=5) passes cleanly through active tile x in [0, 8), y in [-0.5, 7.5], z in [0, 8)
    let active_px = img[16 * 32 + 5];
    // Right ray (px=26) passes cleanly through inactive non-background tile x in [16, 24) (MUST stay transparent!)
    let inactive_px = img[16 * 32 + 26];

    let fmt_s = |v: &[([f32; 3], bool)]| -> String {
        let items: Vec<String> = v
            .iter()
            .map(|(a, b)| format!("[{:?},{}]", a[0], if *b { "true" } else { "false" }))
            .collect();
        format!("[{}]", items.join(","))
    };
    let fmt_v = |v: &[([f32; 3], bool)]| -> String {
        let items: Vec<String> = v
            .iter()
            .map(|(a, b)| format!("[[{:?},{:?},{:?}],{}]", a[0], a[1], a[2], if *b { "true" } else { "false" }))
            .collect();
        format!("[{}]", items.join(","))
    };
    println!(
        "{{\"scalar_gpu_bytes\":{},\"vector_gpu_bytes\":{},\"scalar_source_bytes\":{},\"active_voxels\":{},\"tiles\":{},\"leaves\":{},\"cpu_gpu_max_err\":{:?},\"rejects\":{{\"gpu_bytes\":{},\"tiles\":{},\"leaves\":{},\"frustum\":{}}},\"scalar_idx\":{},\"vector_idx\":{},\"scalar_world\":{},\"ray_active\":[{:?},{:?},{:?},{:?}],\"ray_inactive\":[{:?},{:?},{:?},{:?}]}}",
        gpu_s.gpu_bytes, gpu_v.gpu_bytes, gpu_s.stats.source_bytes,
        gpu_s.stats.active_voxels_in_tiles + gpu_s.stats.active_leaf_voxels,
        gpu_s.stats.tiles, gpu_s.stats.leaf_blocks, cpu_gpu_max_err,
        reject_gpu_bytes, reject_tiles, reject_leaves, reject_frustum,
        fmt_s(&s_res), fmt_v(&v_res), fmt_s(&sw_res),
        active_px[0], active_px[1], active_px[2], active_px[3],
        inactive_px[0], inactive_px[1], inactive_px[2], inactive_px[3],
    );
}

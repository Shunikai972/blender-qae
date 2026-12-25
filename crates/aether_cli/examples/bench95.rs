//! Reproducible Wave 95 performance benchmarks (real wall-clock timings, zero estimates).
use aether_bmesh::BMesh;
use aether_dna::{export_blend_scene, BlendMeshItem};
use aether_geometry::{Bvh, Mesh, TopologyGraph};
use aether_math::{Ray, Transform, Vec3};
use serde_json::json;
use std::time::Instant;

fn bench_mesh(label: &str, segs: u32, rings: u32) -> serde_json::Value {
    let t0 = Instant::now();
    let m = Mesh::create_uv_sphere(label, 2.0, segs, rings);
    let create_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let bvh = Bvh::from_mesh(&m);
    let bvh_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let t2 = Instant::now();
    let mut hits = 0usize;
    for i in 0..1000 {
        let a = (i as f64) * 0.01;
        let ray = Ray { origin: Vec3::new(a.cos() * 5.0, a.sin() * 5.0, 0.0), direction: Vec3::new(-a.cos(), -a.sin(), 0.0) };
        if bvh.raycast(ray).is_some() { hits += 1; }
    }
    let ray_1k_ms = t2.elapsed().as_secs_f64() * 1000.0;

    let t3 = Instant::now();
    let topo = TopologyGraph::from_mesh(&m);
    let topo_ms = t3.elapsed().as_secs_f64() * 1000.0;

    let t4 = Instant::now();
    let mut bm = BMesh::from_mesh(&m);
    bm.flip_normals();
    let _flipped = bm.to_mesh();
    let bmesh_roundtrip_ms = t4.elapsed().as_secs_f64() * 1000.0;

    let t5 = Instant::now();
    let blend_bytes = export_blend_scene(
        &[BlendMeshItem { name: label, mesh: &m, transform: Transform::default() }],
        24,
        true,
    )
    .map(|v| v.len())
    .unwrap_or(0);
    let blend_zstd_ms = t5.elapsed().as_secs_f64() * 1000.0;

    json!({
        "label": label,
        "verts": m.vertices.len(),
        "faces": m.faces.len(),
        "watertight": topo.is_watertight_manifold(),
        "create_ms": (create_ms * 100.0).round() / 100.0,
        "bvh_build_ms": (bvh_ms * 100.0).round() / 100.0,
        "raycast_1000_ms": (ray_1k_ms * 100.0).round() / 100.0,
        "ray_hits": hits,
        "topo_ms": (topo_ms * 100.0).round() / 100.0,
        "bmesh_roundtrip_ms": (bmesh_roundtrip_ms * 100.0).round() / 100.0,
        "blend_zstd_bytes": blend_bytes,
        "blend_zstd_ms": (blend_zstd_ms * 100.0).round() / 100.0,
    })
}

fn main() {
    let rows = vec![
        bench_mesh("S_10k", 100, 100),
        bench_mesh("S_100k", 320, 314),
    ];
    let out = json!({
        "benchmark": "wave95_aether_cpu_core",
        "profile": "dev",
        "results": rows,
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}

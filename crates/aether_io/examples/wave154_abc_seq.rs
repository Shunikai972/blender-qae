use aether_io::import_alembic_ogawa_sequences;
use std::env;
use std::fs;

fn main() {
    let path = env::args().nth(1).expect("usage: wave154_abc_seq <file.abc>");
    let data = fs::read(&path).expect("read abc");
    let seq = import_alembic_ogawa_sequences(&data).expect("parse abc sequences");
    let mut mesh_max_xs = Vec::new();
    for m in &seq.meshes {
        for f in &m.frames {
            let mx = f.vertices.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max);
            mesh_max_xs.push(mx);
        }
    }
    let first_c = seq.curves.first().and_then(|c| c.samples.first());
    let curve_pts: Vec<[f64; 3]> = first_c.map(|s| s.positions.clone()).unwrap_or_default();
    let curve_nverts: Vec<i32> = first_c.map(|s| s.n_vertices.clone()).unwrap_or_default();
    let curve_orders: Vec<u8> = first_c.map(|s| s.orders.clone()).unwrap_or_default();
    let curve_knots: Vec<f32> = first_c.map(|s| s.knots.clone()).unwrap_or_default();
    let curve_weights: Vec<f32> = first_c.map(|s| s.weights.clone()).unwrap_or_default();
    println!(
        "{{\"mesh_seqs\":{},\"mesh_frames\":{},\"mesh_max_xs\":{:?},\"curve_seqs\":{},\"curve_nverts\":{:?},\"curve_pts\":{:?},\"curve_orders\":{:?},\"curve_knots\":{:?},\"curve_weights\":{:?}}}",
        seq.meshes.len(),
        seq.meshes.first().map(|m| m.frames.len()).unwrap_or(0),
        mesh_max_xs,
        seq.curves.len(),
        curve_nverts,
        curve_pts,
        curve_orders,
        curve_knots,
        curve_weights,
    );
}

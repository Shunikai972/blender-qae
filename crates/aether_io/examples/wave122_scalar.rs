use aether_io::{parse_vdb_header, vdb_dense::read_dense_grid};
use std::{env, fs};

fn main() {
    let p = env::args().nth(1).expect("usage: wave122_scalar <vdb>");
    let bytes = fs::read(p).unwrap();
    let hdr = parse_vdb_header(&bytes).unwrap();
    let names: Vec<&str> = hdr.grids.iter().map(|g| g.name.as_str()).collect();
    let target = if names.contains(&"density") { Some("density") } else { None };
    match read_dense_grid(&bytes, target) {
        Some(g) => {
            let nz = g.values.iter().filter(|&&v| v.abs() > 1e-4).count();
            let mx = g.values.iter().copied().fold(0.0f64, f64::max);
            println!("{{\"decoded\":true,\"version\":{},\"grid\":\"{}\",\"dims\":{:?},\"nonzero\":{nz},\"max\":{mx:.5}}}", hdr.file_version, target.unwrap_or(""), g.dims);
        }
        None => println!("{{\"decoded\":false,\"version\":{},\"grids\":{:?}}}", hdr.file_version, names),
    }
}

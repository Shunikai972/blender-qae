use aether_io::{parse_vdb_header, vdb_dense::read_dense_vec3_grid};
use std::{env, fs};

fn main() {
    let p = env::args().nth(1).expect("usage: wave121_blosc <vdb>");
    let bytes = fs::read(p).unwrap();
    let hdr = parse_vdb_header(&bytes).unwrap();
    let grid_type = hdr.grids.first().map(|g| g.grid_type.as_str()).unwrap_or("");
    match read_dense_vec3_grid(&bytes, Some("velocity")) {
        Some(g) => {
            let nonzero = g.values.iter().filter(|v| v[0].abs() + v[1].abs() + v[2].abs() > 1e-4).count();
            let max_mag = g.values.iter().map(|v| (v[0]*v[0]+v[1]*v[1]+v[2]*v[2]).sqrt()).fold(0.0f32, f32::max);
            println!("{{\"decoded\":true,\"version\":{},\"grid\":\"{grid_type}\",\"dims\":{:?},\"voxel_size\":{:.6},\"nonzero\":{nonzero},\"max_mag\":{max_mag:.5}}}", hdr.file_version, g.dims, g.voxel_size);
        }
        None => println!("{{\"decoded\":false,\"version\":{},\"grid\":\"{grid_type}\"}}", hdr.file_version),
    }
}

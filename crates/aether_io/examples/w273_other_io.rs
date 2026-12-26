#![forbid(unsafe_code)]
//! W273 differential runner for `io.other` (PC2, MDD, STL binary/ASCII, PLY ASCII/binary + hardening).
use aether_io::{
    export_ply_ascii, export_ply_binary_le, export_stl_ascii, export_stl_binary,
    import_ply_ascii, import_ply_binary, import_stl_ascii, import_stl_binary,
    read_mdd_bytes, read_pc2_bytes, write_mdd_bytes, write_pc2_bytes,
};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

fn mesh_json(m: &aether_geometry::Mesh) -> Value {
    let mut vs: Vec<[f64; 3]> = m.vertices.clone();
    vs.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])).then(a[2].total_cmp(&b[2])));
    json!({
        "vert_count": m.vertices.len(),
        "face_count": m.faces.len(),
        "signed_volume": m.signed_volume(),
        "sorted_verts": vs,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let d = Path::new(&args[0]);

    // 1. Read Blender-exported STL (bin + ascii) and PLY (bin + ascii)
    let stl_bin_in = import_stl_binary(&fs::read(d.join("bl_bin.stl")).unwrap(), "bl_bin").unwrap();
    let stl_asc_in = import_stl_ascii(&fs::read_to_string(d.join("bl_asc.stl")).unwrap()).unwrap();
    let ply_bin_in = import_ply_binary(&fs::read(d.join("bl_bin.ply")).unwrap(), "bl_bin").unwrap();
    let ply_asc_in = import_ply_ascii(&fs::read_to_string(d.join("bl_asc.ply")).unwrap(), "bl_asc").unwrap();

    // 2. Re-export those imported meshes via AETHER writers for Blender re-import
    fs::write(d.join("ae_bin.stl"), export_stl_binary(&ply_bin_in)).unwrap();
    fs::write(d.join("ae_asc.stl"), export_stl_ascii(&ply_asc_in)).unwrap();
    fs::write(d.join("ae_bin.ply"), export_ply_binary_le(&ply_bin_in)).unwrap();
    fs::write(d.join("ae_asc.ply"), export_ply_ascii(&ply_asc_in)).unwrap();

    // 3. Read Blender/Python-authored PC2 & MDD, then write AETHER PC2 & MDD for Blender MeshCache modifier
    let pc2_bytes_in = fs::read(d.join("bl_cache.pc2")).unwrap();
    let (pc2_start, pc2_samp, pc2_frames) = read_pc2_bytes(&pc2_bytes_in).unwrap();
    let mdd_bytes_in = fs::read(d.join("bl_cache.mdd")).unwrap();
    let (mdd_times, mdd_frames) = read_mdd_bytes(&mdd_bytes_in).unwrap();

    fs::write(d.join("ae_cache.pc2"), write_pc2_bytes(pc2_start, pc2_samp, &pc2_frames).unwrap()).unwrap();
    fs::write(d.join("ae_cache.mdd"), write_mdd_bytes(&mdd_times, &mdd_frames).unwrap()).unwrap();

    // 4. Hardening guards (truncated, corrupt, integer overflow, non-finite, OOB indices)
    let mut overflow_pc2 = b"POINTCACHE2\0".to_vec();
    overflow_pc2.extend_from_slice(&1i32.to_le_bytes());
    overflow_pc2.extend_from_slice(&i32::MAX.to_le_bytes());
    overflow_pc2.extend_from_slice(&0f32.to_le_bytes());
    overflow_pc2.extend_from_slice(&1f32.to_le_bytes());
    overflow_pc2.extend_from_slice(&i32::MAX.to_le_bytes());

    let mut overflow_mdd = i32::MAX.to_be_bytes().to_vec();
    overflow_mdd.extend_from_slice(&i32::MAX.to_be_bytes());

    let mut overflow_stl = vec![0u8; 80];
    overflow_stl.extend_from_slice(&u32::MAX.to_le_bytes());

    let mut nan_pc2 = pc2_bytes_in.clone();
    nan_pc2[32..36].copy_from_slice(&f32::NAN.to_le_bytes());

    let mut oob_ply_bin = export_ply_binary_le(&ply_bin_in);
    let last = oob_ply_bin.len() - 4;
    oob_ply_bin[last..].copy_from_slice(&9999u32.to_le_bytes());

    let guards = json!({
        "pc2_truncated": read_pc2_bytes(&pc2_bytes_in[..pc2_bytes_in.len() - 1]).is_err(),
        "pc2_overflow": read_pc2_bytes(&overflow_pc2).is_err(),
        "pc2_nan": read_pc2_bytes(&nan_pc2).is_err(),
        "pc2_zero_sampling": write_pc2_bytes(0.0, 0.0, &pc2_frames).is_err(),
        "mdd_truncated": read_mdd_bytes(&mdd_bytes_in[..mdd_bytes_in.len() - 1]).is_err(),
        "mdd_overflow": read_mdd_bytes(&overflow_mdd).is_err(),
        "stl_bin_overflow": import_stl_binary(&overflow_stl, "x").is_err(),
        "stl_asc_truncated": import_stl_ascii("solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\n").is_err(),
        "ply_asc_truncated": import_ply_ascii("ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n", "x").is_err(),
        "ply_asc_oob": import_ply_ascii("ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 5\n", "x").is_err(),
        "ply_bin_truncated": import_ply_binary(&export_ply_binary_le(&ply_bin_in)[..60], "x").is_err(),
        "ply_bin_oob": import_ply_binary(&oob_ply_bin, "x").is_err(),
    });

    println!("{}", json!({
        "stl_bin_in": mesh_json(&stl_bin_in),
        "stl_asc_in": mesh_json(&stl_asc_in),
        "ply_bin_in": mesh_json(&ply_bin_in),
        "ply_asc_in": mesh_json(&ply_asc_in),
        "pc2_in": { "start": pc2_start, "sampling": pc2_samp, "frames": pc2_frames },
        "mdd_in": { "times": mdd_times, "frames": mdd_frames },
        "guards": guards,
    }));
}

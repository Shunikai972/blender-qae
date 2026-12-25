use aether_io::{import_fbx_scene, import_usdc_shade_and_skel, parse_vdb_header, vdb_dense::read_dense_vec3_grid};
use std::{env, fs};

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: wave118_io <fbx> <usdc> <vdb>");
        std::process::exit(2);
    }
    let fbx_bytes = fs::read(&args[1]).unwrap();
    let fbx = import_fbx_scene(&fbx_bytes).unwrap();
    let usdc_bytes = fs::read(&args[2]).unwrap();
    let usd = import_usdc_shade_and_skel(&usdc_bytes).unwrap();
    let vdb_bytes = fs::read(&args[3]).unwrap();
    let vdb_hdr = parse_vdb_header(&vdb_bytes).ok();
    let vdb_vec = read_dense_vec3_grid(&vdb_bytes, Some("velocity"));
    let vdb_nonzero = vdb_vec
        .as_ref()
        .map(|g| g.values.iter().filter(|v| v[0].abs() + v[1].abs() + v[2].abs() > 1e-4).count())
        .unwrap_or(0);
    let vdb_max_mag = vdb_vec
        .as_ref()
        .map(|g| g.values.iter().map(|v| (v[0]*v[0]+v[1]*v[1]+v[2]*v[2]).sqrt()).fold(0.0f32, f32::max))
        .unwrap_or(0.0);

    let bs_json: Vec<String> = fbx.blend_shapes.iter().map(|s| {
        format!("{{\"name\":\"{}\",\"indexes\":{:?},\"deltas\":{:?},\"deform_percent\":{:.6}}}",
            s.name, s.indexes, s.vertex_deltas, s.deform_percent)
    }).collect();
    let mat_json: Vec<String> = usd.materials.iter().map(|m| {
        format!("{{\"name\":\"{}\",\"diffuse\":[{:.5},{:.5},{:.5}],\"metallic\":{:.5},\"roughness\":{:.5},\"ior\":{:.5},\"opacity\":{:.5}}}",
            m.name, m.diffuse_color[0], m.diffuse_color[1], m.diffuse_color[2], m.metallic, m.roughness, m.ior, m.opacity)
    }).collect();
    let skel_json: Vec<String> = usd.skeletons.iter().map(|s| {
        let j: Vec<String> = s.joints.iter().map(|x| format!("\"{x}\"")).collect();
        let bind1_z = s.bind_transforms.get(1).map(|m| m[14]).unwrap_or(0.0);
        let rest1_y = s.rest_transforms.get(1).map(|m| m[13]).unwrap_or(0.0);
        format!("{{\"joints\":[{}],\"bind_count\":{},\"rest_count\":{},\"bind1_z\":{:.6},\"rest1_y\":{:.6},\"ji_len\":{},\"jw_len\":{}}}",
            j.join(","), s.bind_transforms.len(), s.rest_transforms.len(), bind1_z, rest1_y, s.joint_indices.len(), s.joint_weights.len())
    }).collect();
    let vdb_info = match (vdb_hdr, vdb_vec) {
        (Some(h), Some(g)) => format!("{{\"decoded\":true,\"version\":{},\"grid\":\"{}\",\"dims\":{:?},\"voxel_size\":{:.6},\"nonzero\":{},\"max_mag\":{:.5}}}",
            h.file_version, h.grids.first().map(|x| x.grid_type.as_str()).unwrap_or(""), g.dims, g.voxel_size, vdb_nonzero, vdb_max_mag),
        (Some(h), None) => format!("{{\"decoded\":false,\"version\":{},\"grid\":\"{}\"}}",
            h.file_version, h.grids.first().map(|x| x.grid_type.as_str()).unwrap_or("")),
        _ => "{\"decoded\":false}".into(),
    };
    println!(
        "{{\"blend_shapes\":[{}],\"usd_materials\":[{}],\"usd_skeletons\":[{}],\"vdb\":{}}}",
        bs_json.join(","), mat_json.join(","), skel_json.join(","), vdb_info
    );
}

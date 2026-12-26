use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_object_info, GpuObjectInfo, GpuPathTraceConfig, GpuPathTraceObject,
};

fn plane_uv() -> Mesh {
    let mut m = Mesh::new(
        "P",
        vec![[-2.0, 0.0, -2.0], [2.0, 0.0, -2.0], [2.0, 0.0, 2.0], [-2.0, 0.0, 2.0]],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    );
    m.uv_layers.push(aether_geometry::UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]],
    });
    m
}

fn emit_remap(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_id: &str, remap: bool) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    if remap {
        nodes.push(ShaderNode { id: "vm".into(), kind: K::ValueFloat { value: 1.0 } });
        nodes.push(ShaderNode { id: "f0".into(), kind: K::ValueFloat { value: -2.0 } });
        nodes.push(ShaderNode { id: "f1".into(), kind: K::ValueFloat { value: 2.0 } });
        nodes.push(ShaderNode { id: "t0".into(), kind: K::ValueFloat { value: 0.0 } });
        nodes.push(ShaderNode { id: "t1".into(), kind: K::ValueFloat { value: 1.0 } });
        nodes.push(ShaderNode { id: "mr".into(), kind: K::MapRange { from_min: -2.0, from_max: 2.0, to_min: 0.0, to_max: 1.0 } });
        links.push(ShaderLink { from: "vm".into(), to: "mr".into(), to_socket: "Vector Mode".into() });
        links.push(ShaderLink { from: out_id.into(), to: "mr".into(), to_socket: "Vector".into() });
        links.push(ShaderLink { from: "f0".into(), to: "mr".into(), to_socket: "From Min".into() });
        links.push(ShaderLink { from: "f1".into(), to: "mr".into(), to_socket: "From Max".into() });
        links.push(ShaderLink { from: "t0".into(), to: "mr".into(), to_socket: "To Min".into() });
        links.push(ShaderLink { from: "t1".into(), to: "mr".into(), to_socket: "To Max".into() });
        links.push(ShaderLink { from: "mr".into(), to: "em".into(), to_socket: "Color".into() });
    } else {
        links.push(ShaderLink { from: out_id.into(), to: "em".into(), to_socket: "Color".into() });
    }
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn obj_info_tree(out_mode: f32, remap: bool) -> ShaderNodeTree {
    emit_remap(
        vec![
            ShaderNode { id: "o".into(), kind: K::ValueFloat { value: out_mode } },
            ShaderNode { id: "oi".into(), kind: K::ObjectInfo },
        ],
        vec![ShaderLink { from: "o".into(), to: "oi".into(), to_socket: "Output".into() }],
        "oi", remap,
    )
}

fn main() {
    let pl = plane_uv();
    let obj = GpuPathTraceObject { mesh: &pl, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let info = [GpuObjectInfo {
        location: [0.3, -0.4, 0.8],
        color: [0.25, 0.6, 0.9, 0.7],
        object_index: 3.0,
        material_index: 2.0,
        random: 0.42,
    }];
    let cfg = GpuPathTraceConfig {
        width: 4, height: 4, samples_per_pixel: 4, max_bounces: 1, seed: 257,
        cam_pos: [0.0, -3.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 2.0,
        aperture: 0.0, focus_dist: 3.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let run = |t: ShaderNodeTree| -> [f32; 3] {
        render_gpu_shader_trees_hdr_object_info(&[obj.clone()], &cfg, None, &[t], &[None], &[], &info, true).unwrap().color[2 * 4 + 2]
    };

    let oi_location = run(obj_info_tree(0.0, true));
    let oi_color = run(obj_info_tree(1.0, false));
    let oi_alpha = run(obj_info_tree(2.0, false));
    let oi_obj_idx = run(obj_info_tree(3.0, false));
    let oi_mat_idx = run(obj_info_tree(4.0, false));
    let oi_random = run(obj_info_tree(5.0, false));

    let vdisp_tangent = run(emit_remap(
        vec![
            ShaderNode { id: "v".into(), kind: K::CombineXyz { x: 0.2, y: 0.5, z: -0.3 } },
            ShaderNode { id: "m".into(), kind: K::ValueFloat { value: 0.1 } },
            ShaderNode { id: "s".into(), kind: K::ValueFloat { value: 1.5 } },
            ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } },
            ShaderNode { id: "vd".into(), kind: K::VectorDisplacement { scale: 1.0 } },
        ],
        vec![
            ShaderLink { from: "v".into(), to: "vd".into(), to_socket: "Vector".into() },
            ShaderLink { from: "m".into(), to: "vd".into(), to_socket: "Midlevel".into() },
            ShaderLink { from: "s".into(), to: "vd".into(), to_socket: "Scale".into() },
            ShaderLink { from: "sp".into(), to: "vd".into(), to_socket: "Space".into() },
        ],
        "vd", true,
    ));
    let vdisp_world = run(emit_remap(
        vec![
            ShaderNode { id: "v".into(), kind: K::CombineXyz { x: 0.2, y: 0.5, z: -0.3 } },
            ShaderNode { id: "m".into(), kind: K::ValueFloat { value: 0.1 } },
            ShaderNode { id: "s".into(), kind: K::ValueFloat { value: 1.5 } },
            ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 2.0 } },
            ShaderNode { id: "vd".into(), kind: K::VectorDisplacement { scale: 1.0 } },
        ],
        vec![
            ShaderLink { from: "v".into(), to: "vd".into(), to_socket: "Vector".into() },
            ShaderLink { from: "m".into(), to: "vd".into(), to_socket: "Midlevel".into() },
            ShaderLink { from: "s".into(), to: "vd".into(), to_socket: "Scale".into() },
            ShaderLink { from: "sp".into(), to: "vd".into(), to_socket: "Space".into() },
        ],
        "vd", true,
    ));
    let disp_vec = run(emit_remap(
        vec![
            ShaderNode { id: "h".into(), kind: K::ValueFloat { value: 0.9 } },
            ShaderNode { id: "m".into(), kind: K::ValueFloat { value: 0.5 } },
            ShaderNode { id: "s".into(), kind: K::ValueFloat { value: 2.0 } },
            ShaderNode { id: "d".into(), kind: K::Displacement { scale: 1.0 } },
        ],
        vec![
            ShaderLink { from: "h".into(), to: "d".into(), to_socket: "Height".into() },
            ShaderLink { from: "m".into(), to: "d".into(), to_socket: "Midlevel".into() },
            ShaderLink { from: "s".into(), to: "d".into(), to_socket: "Scale".into() },
        ],
        "d", true,
    ));

    println!(
        "{{\"oi_location\":[{},{},{}],\"oi_color\":[{},{},{}],\"oi_alpha\":[{},{},{}],\"oi_obj_idx\":[{},{},{}],\"oi_mat_idx\":[{},{},{}],\"oi_random\":[{},{},{}],\"vdisp_tangent\":[{},{},{}],\"vdisp_world\":[{},{},{}],\"disp_vec\":[{},{},{}]}}",
        oi_location[0], oi_location[1], oi_location[2],
        oi_color[0], oi_color[1], oi_color[2],
        oi_alpha[0], oi_alpha[1], oi_alpha[2],
        oi_obj_idx[0], oi_obj_idx[1], oi_obj_idx[2],
        oi_mat_idx[0], oi_mat_idx[1], oi_mat_idx[2],
        oi_random[0], oi_random[1], oi_random[2],
        vdisp_tangent[0], vdisp_tangent[1], vdisp_tangent[2],
        vdisp_world[0], vdisp_world[1], vdisp_world[2],
        disp_vec[0], disp_vec[1], disp_vec[2],
    );
}

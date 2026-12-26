use aether_geometry::{Face, Mesh};
use aether_materials::{
    bake_float_curve_table, bake_rgb_curve_table, bake_vector_curve_table,
    ShaderCurvePoint as Cp, ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree,
};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_black_world, GpuPathTraceConfig, GpuPathTraceObject,
};

fn plane_uv(cx: f64, cy: f64, cz: f64, half: f64) -> Mesh {
    let mut m = Mesh::new(
        "P",
        vec![
            [cx - half, cy, cz - half],
            [cx + half, cy, cz - half],
            [cx + half, cy, cz + half],
            [cx - half, cy, cz + half],
        ],
        vec![Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }],
    );
    m.uv_layers.push(aether_geometry::UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]],
    });
    m
}

fn cube_mesh(cx: f64, cy: f64, cz: f64, h: f64) -> Mesh {
    let v = vec![
        [cx - h, cy - h, cz - h], [cx + h, cy - h, cz - h],
        [cx + h, cy + h, cz - h], [cx - h, cy + h, cz - h],
        [cx - h, cy - h, cz + h], [cx + h, cy - h, cz + h],
        [cx + h, cy + h, cz + h], [cx - h, cy + h, cz + h],
    ];
    // Outward CCW faces
    let faces = vec![
        Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false },
        Face { vertices: vec![4, 5, 6, 7], material_index: 0, smooth: false },
        Face { vertices: vec![0, 1, 5, 4], material_index: 0, smooth: false },
        Face { vertices: vec![2, 3, 7, 6], material_index: 0, smooth: false },
        Face { vertices: vec![0, 4, 7, 3], material_index: 0, smooth: false },
        Face { vertices: vec![1, 2, 6, 5], material_index: 0, smooth: false },
    ];
    Mesh::new("Box", v, faces)
}

fn emit_remap(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_id: &str, remap: Option<(f32, f32)>) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    if let Some((lo, hi)) = remap {
        nodes.push(ShaderNode { id: "vm".into(), kind: K::ValueFloat { value: 1.0 } });
        nodes.push(ShaderNode { id: "f0".into(), kind: K::ValueFloat { value: lo } });
        nodes.push(ShaderNode { id: "f1".into(), kind: K::ValueFloat { value: hi } });
        nodes.push(ShaderNode { id: "t0".into(), kind: K::ValueFloat { value: 0.0 } });
        nodes.push(ShaderNode { id: "t1".into(), kind: K::ValueFloat { value: 1.0 } });
        nodes.push(ShaderNode { id: "mr".into(), kind: K::MapRange { from_min: lo, from_max: hi, to_min: 0.0, to_max: 1.0 } });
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

fn main() {
    let pl = plane_uv(0.0, 0.0, 0.0, 2.0);
    let obj = GpuPathTraceObject { mesh: &pl, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let cfg = GpuPathTraceConfig {
        width: 4, height: 4, samples_per_pixel: 4, max_bounces: 4, seed: 275,
        cam_pos: [0.0, -3.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 2.0,
        aperture: 0.0, focus_dist: 3.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let run = |t: ShaderNodeTree| -> [f32; 3] {
        render_gpu_shader_trees_hdr_black_world(&[obj.clone()], &cfg, None, &[t], &[None])
            .unwrap()
            .color[2 * 4 + 2]
    };

    // 1. NormalVec (Normal & Dot)
    let normal_vec = run(emit_remap(
        vec![
            ShaderNode { id: "m".into(), kind: K::ValueFloat { value: 0.0 } },
            ShaderNode { id: "n".into(), kind: K::NormalVec { direction: [0.3, -0.4, 0.8] } },
        ],
        vec![ShaderLink { from: "m".into(), to: "n".into(), to_socket: "Output".into() }],
        "n", Some((-1.0, 1.0)),
    ));
    let normal_dot = run(emit_remap(
        vec![
            ShaderNode { id: "m".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "in".into(), kind: K::CombineXyz { x: -0.2, y: 0.7, z: 0.5 } },
            ShaderNode { id: "n".into(), kind: K::NormalVec { direction: [0.3, -0.4, 0.8] } },
        ],
        vec![
            ShaderLink { from: "m".into(), to: "n".into(), to_socket: "Output".into() },
            ShaderLink { from: "in".into(), to: "n".into(), to_socket: "Normal".into() },
        ],
        "n", Some((-1.0, 1.0)),
    ));

    // 2. FloatCurve (inside & extrapolated)
    let fpts = [Cp::auto(0.0, 0.05), Cp::auto(0.35, 0.65), Cp::auto(0.75, 0.25), Cp::auto(1.0, 0.92)];
    let (fmin, fmax, ftbl) = bake_float_curve_table(&fpts, true, 256);
    let float_curve_mod = run(emit_remap(
        vec![
            ShaderNode { id: "fac".into(), kind: K::ValueFloat { value: 0.8 } },
            ShaderNode { id: "v".into(), kind: K::ValueFloat { value: 0.42 } },
            ShaderNode { id: "fc".into(), kind: K::FloatCurve { min_x: fmin, max_x: fmax, extrapolate: true, table: ftbl.clone() } },
        ],
        vec![
            ShaderLink { from: "fac".into(), to: "fc".into(), to_socket: "Factor".into() },
            ShaderLink { from: "v".into(), to: "fc".into(), to_socket: "Value".into() },
        ],
        "fc", None,
    ));
    let fpts_ex = [Cp::auto(0.0, 0.05), Cp::auto(0.35, 0.65), Cp::auto(0.75, 0.25), Cp::vector(1.0, 0.92)];
    let (fmin_ex, fmax_ex, ftbl_ex) = bake_float_curve_table(&fpts_ex, true, 256);
    let float_curve_extrap = run(emit_remap(
        vec![
            ShaderNode { id: "fac".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
            ShaderNode { id: "sep".into(), kind: K::SeparateXyz { axis: 2 } },
            ShaderNode { id: "mul".into(), kind: K::MathMultiply { constant: 1e-6 } },
            ShaderNode { id: "v".into(), kind: K::MathAdd { constant: 1.25 } },
            ShaderNode { id: "fc".into(), kind: K::FloatCurve { min_x: fmin_ex, max_x: fmax_ex, extrapolate: true, table: ftbl_ex } },
        ],
        vec![
            ShaderLink { from: "tc".into(), to: "sep".into(), to_socket: "Vector".into() },
            ShaderLink { from: "sep".into(), to: "mul".into(), to_socket: "Value".into() },
            ShaderLink { from: "mul".into(), to: "v".into(), to_socket: "Value".into() },
            ShaderLink { from: "fac".into(), to: "fc".into(), to_socket: "Factor".into() },
            ShaderLink { from: "v".into(), to: "fc".into(), to_socket: "Value".into() },
        ],
        "fc", Some((0.0, 2.0)),
    ));

    // 3. RgbCurve (mapR(mapI(t)))
    let id01 = [Cp::auto(0.0, 0.0), Cp::auto(1.0, 1.0)];
    let cc = [Cp::auto(0.0, 0.05), Cp::auto(0.4, 0.25), Cp::auto(0.75, 0.88), Cp::auto(1.0, 0.98)];
    let cr = [Cp::auto(0.0, 0.0), Cp::vector(0.5, 0.72), Cp::auto(1.0, 1.0)];
    let cg = [Cp::auto(0.0, 0.0), Cp::auto(0.35, 0.55), Cp::auto(1.0, 0.9)];
    let (rmin, rmax, rtbl) = bake_rgb_curve_table(&cr, &cg, &id01, &cc, true, 256);
    let rgb_curve_mod = run(emit_remap(
        vec![
            ShaderNode { id: "fac".into(), kind: K::ValueFloat { value: 0.85 } },
            ShaderNode { id: "col".into(), kind: K::CombineXyz { x: 0.25, y: 0.55, z: 0.82 } },
            ShaderNode { id: "rc".into(), kind: K::RgbCurve { min_x: rmin, max_x: rmax, extrapolate: true, table: rtbl } },
        ],
        vec![
            ShaderLink { from: "fac".into(), to: "rc".into(), to_socket: "Fac".into() },
            ShaderLink { from: "col".into(), to: "rc".into(), to_socket: "Color".into() },
        ],
        "rc", None,
    ));

    // 4. VectorCurve (clipr = [-1, 1], non-premul)
    let id_v = [Cp::auto(-1.0, -1.0), Cp::auto(1.0, 1.0)];
    let vx = [Cp::auto(-1.0, -0.8), Cp::auto(0.0, 0.3), Cp::auto(1.0, 0.9)];
    let vy = [Cp::auto(-1.0, -1.0), Cp::vector(0.2, -0.4), Cp::auto(1.0, 0.85)];
    let (vmin, vmax, vtbl) = bake_vector_curve_table(&vx, &vy, &id_v, true, 256);
    let vector_curve_mod = run(emit_remap(
        vec![
            ShaderNode { id: "fac".into(), kind: K::ValueFloat { value: 0.9 } },
            ShaderNode { id: "vec".into(), kind: K::CombineXyz { x: -0.3, y: 0.4, z: 0.7 } },
            ShaderNode { id: "vc".into(), kind: K::VectorCurve { min_x: vmin, max_x: vmax, extrapolate: true, table: vtbl } },
        ],
        vec![
            ShaderLink { from: "fac".into(), to: "vc".into(), to_socket: "Fac".into() },
            ShaderLink { from: "vec".into(), to: "vc".into(), to_socket: "Vector".into() },
        ],
        "vc", Some((-1.0, 1.0)),
    ));

    // 5. Tangent (UVMap & Radial Z with explicit generated coord matching Blender's offset quad)
    let tangent_uv = run(emit_remap(
        vec![ShaderNode { id: "t".into(), kind: K::Tangent { radial: false, axis: 2 } }],
        vec![],
        "t", Some((-1.0, 1.0)),
    ));
    let tangent_radial_z = run(emit_remap(
        vec![
            ShaderNode { id: "g".into(), kind: K::CombineXyz { x: 0.3, y: 0.8, z: 0.5 } },
            ShaderNode { id: "t".into(), kind: K::Tangent { radial: true, axis: 2 } },
        ],
        vec![ShaderLink { from: "g".into(), to: "t".into(), to_socket: "Generated".into() }],
        "t", Some((-1.0, 1.0)),
    ));

    // 6. HairInfo & PointInfo (triangle mesh defaults = 0)
    let hair_info = run(emit_remap(vec![ShaderNode { id: "h".into(), kind: K::HairInfo }], vec![], "h", None));
    let point_info = run(emit_remap(vec![ShaderNode { id: "p".into(), kind: K::PointInfo }], vec![], "p", None));

    // 7. BsdfRayPortal teleporting to second emissive quad at (10, 0, 0)
    let target_pl = plane_uv(10.0, 0.0, 0.0, 2.0);
    let portal_objs = [
        obj.clone(),
        GpuPathTraceObject { mesh: &target_pl, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 },
    ];
    let portal_tree = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "pos".into(), kind: K::CombineXyz { x: 10.0, y: -2.0, z: 0.0 } },
            ShaderNode { id: "dir".into(), kind: K::CombineXyz { x: 0.0, y: 1.0, z: 0.0 } },
            ShaderNode { id: "rp".into(), kind: K::BsdfRayPortal { color: [0.5, 0.8, 1.0] } },
        ],
        links: vec![
            ShaderLink { from: "pos".into(), to: "rp".into(), to_socket: "Position".into() },
            ShaderLink { from: "dir".into(), to: "rp".into(), to_socket: "Direction".into() },
        ],
        output_node: Some("rp".into()),
        ..Default::default()
    };
    let target_tree = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "em".into(), kind: K::Emission { color: [2.0, 1.0, 0.5], strength: 1.0 } }],
        links: vec![],
        output_node: Some("em".into()),
        ..Default::default()
    };
    let ray_portal = render_gpu_shader_trees_hdr_black_world(
        &portal_objs, &cfg, None, &[portal_tree, target_tree.clone()], &[None, None],
    ).unwrap().color[2 * 4 + 2];

    // 8. VolumeCoefficients closed cube at (0, 1, 0), size=2 (y in [0, 2]), emissive backplane at y=2.5
    let vbox = cube_mesh(0.0, 1.0, 0.0, 1.0);
    let back_pl = plane_uv(0.0, 2.5, 0.0, 3.0);
    let vol_objs = [
        GpuPathTraceObject { mesh: &vbox, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &back_pl, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 },
    ];
    let vol_tree = ShaderNodeTree {
        nodes: vec![ShaderNode {
            id: "vc".into(),
            kind: K::VolumeCoefficients {
                scatter: [0.0, 0.0, 0.0],
                absorption: [0.4, 0.8, 1.2],
                emission: [0.5, 0.2, 0.1],
                anisotropy: 0.0,
            },
        }],
        links: vec![],
        output_node: Some("vc".into()),
        ..Default::default()
    };
    let back_tree = ShaderNodeTree {
        nodes: vec![ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0, 1.0, 1.0], strength: 1.0 } }],
        links: vec![],
        output_node: Some("em".into()),
        ..Default::default()
    };
    let volume_coefficients = render_gpu_shader_trees_hdr_black_world(
        &vol_objs, &cfg, None, &[vol_tree, back_tree], &[None, None],
    ).unwrap().color[2 * 4 + 2];

    // 9. EeveeSpecular smoke (EEVEE-only, no Cycles SVM)
    let eevee_tree = ShaderNodeTree {
        nodes: vec![ShaderNode {
            id: "es".into(),
            kind: K::EeveeSpecular { base_color: [0.6, 0.3, 0.2], specular: [0.04; 3], roughness: 0.25 },
        }],
        links: vec![],
        output_node: Some("es".into()),
        ..Default::default()
    };
    let eevee_cfg = GpuPathTraceConfig { sun_dir: [0.0, -1.0, 0.0], sun_intensity: 2.0, ..cfg };
    let eevee_specular = render_gpu_shader_trees_hdr_black_world(
        &[obj], &eevee_cfg, None, &[eevee_tree], &[None],
    ).unwrap().color[2 * 4 + 2];

    println!(
        "{{\"normal_vec\":[{},{},{}],\"normal_dot\":[{},{},{}],\"float_curve_mod\":[{},{},{}],\"float_curve_extrap\":[{},{},{}],\"rgb_curve_mod\":[{},{},{}],\"vector_curve_mod\":[{},{},{}],\"tangent_uv\":[{},{},{}],\"tangent_radial_z\":[{},{},{}],\"hair_info\":[{},{},{}],\"point_info\":[{},{},{}],\"ray_portal\":[{},{},{}],\"volume_coefficients\":[{},{},{}],\"eevee_specular\":[{},{},{}]}}",
        normal_vec[0], normal_vec[1], normal_vec[2],
        normal_dot[0], normal_dot[1], normal_dot[2],
        float_curve_mod[0], float_curve_mod[1], float_curve_mod[2],
        float_curve_extrap[0], float_curve_extrap[1], float_curve_extrap[2],
        rgb_curve_mod[0], rgb_curve_mod[1], rgb_curve_mod[2],
        vector_curve_mod[0], vector_curve_mod[1], vector_curve_mod[2],
        tangent_uv[0], tangent_uv[1], tangent_uv[2],
        tangent_radial_z[0], tangent_radial_z[1], tangent_radial_z[2],
        hair_info[0], hair_info[1], hair_info[2],
        point_info[0], point_info[1], point_info[2],
        ray_portal[0], ray_portal[1], ray_portal[2],
        volume_coefficients[0], volume_coefficients[1], volume_coefficients[2],
        eevee_specular[0], eevee_specular[1], eevee_specular[2],
    );
}

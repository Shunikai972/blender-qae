#![forbid(unsafe_code)]
//! Differential sculpt brush harness (Wave 279) covering all 13 requested brushes:
//! Clay, ClayStrips, Thumb, SurfaceSmooth, EnhanceDetails, TopologyRake,
//! TopologyRelax, SmoothMask, DisplacementSmear, Pose, Boundary, Cloth, Simplify.

use aether_geometry::{Face, Mesh};
use aether_sculpt::brushes_w262::{
    apply_displacement_smear_dab, apply_enhance_details_dab, apply_smooth_mask_dab,
    apply_surface_smooth_dab, apply_thumb_dab, apply_topology_rake_dab, apply_topology_relax_dab,
    calc_enhance_detail_directions, DisplacementSmearDab, EnhanceDetailsDab, SmearDeformType,
    SmoothMaskDab, SurfaceSmoothDab, ThumbDab, TopologyRakeDab, TopologyRelaxDab,
};
use aether_sculpt::brushes_w274::{
    apply_boundary_dab, apply_cloth_dab, apply_pose_dab, apply_simplify_dab, BoundaryDab,
    BoundaryDeformType, ClothDab, ClothDeformType, PoseDab, PoseDeformType,
};
use aether_sculpt::{
    apply_clay_strips_dab, apply_sculpt_stroke_with_hardness, BrushFalloff, SculptStrokeParams,
};
use std::fmt::Write;

fn grid_mesh(n: usize, spike: f64) -> Mesh {
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for y in 0..=n {
        for x in 0..=n {
            let px = (x as f64 / n as f64) * 2.0 - 1.0;
            let py = (y as f64 / n as f64) * 2.0 - 1.0;
            let pz = if x == n / 2 && y == n / 2 { spike } else { 0.0 };
            vertices.push([px, py, pz]);
        }
    }
    let w = n + 1;
    for y in 0..n {
        for x in 0..n {
            let a = (y * w + x) as u32;
            let b = a + 1;
            let c = b + w as u32;
            let d = a + w as u32;
            faces.push(Face { vertices: vec![a, b, c, d], material_index: 0, smooth: true });
        }
    }
    let mut m = Mesh::new("Grid", vertices, faces);
    m.recompute_normals();
    m
}

fn fmt_verts(verts: &[[f64; 3]]) -> String {
    let mut s = String::from("[");
    for (i, v) in verts.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(s, "[{:.12},{:.12},{:.12}]", v[0], v[1], v[2]);
    }
    s.push(']');
    s
}

fn fmt_f32s(vals: &[f32]) -> String {
    let mut s = String::from("[");
    for (i, v) in vals.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(s, "{:.9}", v);
    }
    s.push(']');
    s
}

fn main() {
    let mut parts: Vec<String> = Vec::new();
    let flat = grid_mesh(4, 0.0);
    let spiked = grid_mesh(4, 0.25);
    let mask0 = vec![0.0f32; flat.vertices.len()];
    let mask_left: Vec<f32> = flat.vertices.iter().map(|v| if v[0] < 0.0 { 1.0 } else { 0.0 }).collect();

    // 1. Clay (via SculptStrokeParams::clay_dab)
    let mut m_clay = flat.clone();
    let mut mk_clay = mask0.clone();
    let cp = SculptStrokeParams::clay_dab([0.0, 0.0, 0.0], 1.6, 0.8, 0.1, BrushFalloff::Smooth, [false; 3]);
    apply_sculpt_stroke_with_hardness(&mut m_clay, &mut mk_clay, &cp, 0.0);
    parts.push(format!("\"clay\":{}", fmt_verts(&m_clay.vertices)));

    // 2. ClayStrips (via apply_clay_strips_dab matching clay_strips.cc)
    let mut m_cs = flat.clone();
    for v in &mut m_cs.vertices { v[2] = -0.05; } // below plane z=0 so lz in (0,1)
    m_cs.recompute_normals();
    apply_clay_strips_dab(&mut m_cs, &mask0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.2, 0.0, 0.0], 0.8, 0.5, 0.0, 0.15, 1.0, None, BrushFalloff::Smoother);
    parts.push(format!("\"clay_strips\":{}", fmt_verts(&m_cs.vertices)));

    // 3. Thumb
    let m_thumb = apply_thumb_dab(&flat, &flat, &mask0, ThumbDab {
        center: [0.0, 0.0, 0.0], area_normal: [0.0, 0.0, 1.0], grab_delta: [0.2, 0.0, 0.5],
        radius: 0.75, bstrength: 0.8, hardness: 0.0, falloff: BrushFalloff::Smooth,
    }).unwrap();
    parts.push(format!("\"thumb\":{}", fmt_verts(&m_thumb.vertices)));

    // 4. SurfaceSmooth
    let m_ss = apply_surface_smooth_dab(&spiked, &spiked, &mask0, &[], SurfaceSmoothDab {
        center: [0.0, 0.0, 0.25], radius: 1.5, bstrength: 0.8, hardness: 0.0,
        falloff: BrushFalloff::Smooth, shape_preservation: 0.5, current_vertex: 0.5, iterations: 2,
    }).unwrap();
    parts.push(format!("\"surface_smooth\":{}", fmt_verts(&m_ss.vertices)));

    // 5. EnhanceDetails (negative strength sharpens spike)
    let dirs = calc_enhance_detail_directions(&spiked, &[]).unwrap();
    let m_ed = apply_enhance_details_dab(&spiked, &mask0, &dirs, EnhanceDetailsDab {
        center: [0.0, 0.0, 0.25], radius: 1.2, bstrength: -0.5, hardness: 0.0, falloff: BrushFalloff::Smooth,
    }).unwrap();
    parts.push(format!("\"enhance_details\":{}", fmt_verts(&m_ed.vertices)));

    // 6. TopologyRake (on slightly perturbed 4x4 grid)
    let mut m_rake_in = flat.clone();
    m_rake_in.vertices[12][0] = 0.15;
    m_rake_in.vertices[12][1] = -0.1;
    m_rake_in.recompute_normals();
    let m_rake = apply_topology_rake_dab(&m_rake_in, &mask0, &[], TopologyRakeDab {
        center: [0.0, 0.0, 0.0], area_normal: [0.0, 0.0, 1.0], grab_delta: [1.0, 0.0, 0.0],
        radius: 1.2, bstrength: 0.5, pressure: 1.0, hardness: 0.0, falloff: BrushFalloff::Smooth,
    }).unwrap();
    parts.push(format!("\"topology_rake_in\":{}", fmt_verts(&m_rake_in.vertices)));
    parts.push(format!("\"topology_rake\":{}", fmt_verts(&m_rake.vertices)));

    // 7. TopologyRelax (on same perturbed grid, non-first step)
    let m_relax = apply_topology_relax_dab(&m_rake_in, &m_rake_in, &mask0, &[], &[], TopologyRelaxDab {
        center: [0.0, 0.0, 0.0], radius: 1.2, bstrength: 0.5, hardness: 0.0,
        falloff: BrushFalloff::Smooth, filter_boundary_face_sets: false, first_step: false, iterations: 4,
    }).unwrap();
    parts.push(format!("\"topology_relax\":{}", fmt_verts(&m_relax.vertices)));

    // 8. SmoothMask
    let sm_out = apply_smooth_mask_dab(&flat, &mask_left, &[], SmoothMaskDab {
        center: [0.0, 0.0, 0.0], radius: 1.2, bstrength: 0.5, hardness: 0.0, falloff: BrushFalloff::Smooth,
    }).unwrap();
    parts.push(format!("\"smooth_mask\":{}", fmt_f32s(&sm_out)));

    // 9. DisplacementSmear (Drag mode on spiked grid over flat limit surface)
    let m_smear = apply_displacement_smear_dab(&spiked, &flat.vertices, &mask0, &[], DisplacementSmearDab {
        center: [0.2, 0.0, 0.0], last_center: [0.0, 0.0, 0.0], radius: 1.4,
        bstrength: 0.8, hardness: 0.0, falloff: BrushFalloff::Smooth, deform_type: SmearDeformType::Drag,
    }).unwrap();
    parts.push(format!("\"displacement_smear\":{}", fmt_verts(&m_smear.vertices)));

    // 10. Pose (RotateTwist + ScaleTranslate)
    let g6 = grid_mesh(6, 0.0);
    let m6 = vec![0.0f32; g6.vertices.len()];
    let m_pose_r = apply_pose_dab(&g6, &m6, PoseDab {
        pivot: [0.0, 0.0, 0.0], initial_location: [0.7, 0.0, 0.0], target_location: [0.7, 0.4, 0.0],
        radius: 0.45, smooth_iterations: 2, bstrength: 1.0, mode: PoseDeformType::RotateTwist,
    }).unwrap();
    let m_pose_s = apply_pose_dab(&g6, &m6, PoseDab {
        pivot: [0.0, 0.0, 0.0], initial_location: [0.7, 0.0, 0.0], target_location: [0.9, 0.0, 0.0],
        radius: 0.45, smooth_iterations: 2, bstrength: 1.0, mode: PoseDeformType::ScaleTranslate,
    }).unwrap();
    parts.push(format!("\"pose_rotate\":{}", fmt_verts(&m_pose_r.vertices)));
    parts.push(format!("\"pose_scale\":{}", fmt_verts(&m_pose_s.vertices)));
    parts.push(format!("\"grid6\":{}", fmt_verts(&g6.vertices)));

    // 11. Boundary (Grab + Bend)
    let m_bnd_g = apply_boundary_dab(&g6, &m6, BoundaryDab {
        center: [1.0, 0.0, 0.0], grab_delta: [0.0, 0.0, 0.3], radius: 0.8,
        bstrength: 1.0, mode: BoundaryDeformType::Grab, falloff: BrushFalloff::Smooth,
    }).unwrap();
    let m_bnd_b = apply_boundary_dab(&g6, &m6, BoundaryDab {
        center: [1.0, 0.0, 0.0], grab_delta: [0.2, 0.0, 0.2], radius: 0.8,
        bstrength: 1.0, mode: BoundaryDeformType::Bend, falloff: BrushFalloff::Smooth,
    }).unwrap();
    parts.push(format!("\"boundary_grab\":{}", fmt_verts(&m_bnd_g.vertices)));
    parts.push(format!("\"boundary_bend\":{}", fmt_verts(&m_bnd_b.vertices)));

    // 12. Cloth (Drag + Inflate)
    let m_cl_d = apply_cloth_dab(&g6, &m6, ClothDab {
        center: [0.0, 0.0, 0.0], grab_delta: [0.0, 0.0, 0.4], radius: 0.7, bstrength: 1.0,
        damping: 0.1, substeps: 4, constraint_iters: 5, mode: ClothDeformType::Drag, falloff: BrushFalloff::Smooth,
    }).unwrap();
    let m_cl_i = apply_cloth_dab(&g6, &m6, ClothDab {
        center: [0.0, 0.0, 0.0], grab_delta: [0.0, 0.0, 0.4], radius: 0.7, bstrength: 1.0,
        damping: 0.1, substeps: 4, constraint_iters: 5, mode: ClothDeformType::Inflate, falloff: BrushFalloff::Smooth,
    }).unwrap();
    parts.push(format!("\"cloth_drag\":{}", fmt_verts(&m_cl_d.vertices)));
    parts.push(format!("\"cloth_inflate\":{}", fmt_verts(&m_cl_i.vertices)));

    // 13. Simplify
    let sim = apply_simplify_dab(&g6, &m6, [0.0, 0.0, 0.0], 1.2, 0.18, 1).unwrap();
    let _ = write!(
        parts.last_mut().unwrap(),
        ""
    );
    parts.push(format!(
        "\"simplify\":{{\"verts\":{},\"faces\":{},\"splits\":{},\"collapses\":{}}}",
        sim.mesh.vertices.len(),
        sim.mesh.faces.len(),
        sim.splits,
        sim.collapses
    ));

    println!("{{{}}}", parts.join(","));
}

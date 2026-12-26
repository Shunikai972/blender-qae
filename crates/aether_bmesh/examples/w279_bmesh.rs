#![forbid(unsafe_code)]
//! Differential BMesh parity harness for Wave 279 vs Blender 5.2.2 LTS (`d13f752e3b9c`).
//! Covers `bevel` (edge + vertex, offset types, segments, profile, clamp_overlap, corner, open sheet),
//! `grid_fill_rails` (`use_interp_simple=false/true`, `span`, `offset`), and `extrude_region`
//! material/smooth inheritance (`bmo_extrude.cc:147`).

use aether_bmesh::bevel::{bevel_mesh, BevelAffect, BevelOffsetType, BevelParams};
use aether_bmesh::edit::grid_fill_rails;
use aether_bmesh::BMesh;
use aether_geometry::{derive_edges_from_faces, Face, Mesh, TopologyGraph};
use std::fmt::Write;

fn fmt_mesh(name: &str, m: &Mesh) -> String {
    let mut s = String::new();
    let topo = TopologyGraph::from_mesh(m);
    let _ = write!(s, "\"{}\":{{\"verts\":[", name);
    for (i, v) in m.vertices.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(s, "[{:.12},{:.12},{:.12}]", v[0], v[1], v[2]);
    }
    s.push_str("],\"faces\":[");
    for (i, f) in m.faces.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push('[');
        for (j, vi) in f.vertices.iter().enumerate() {
            if j > 0 { s.push(','); }
            let _ = write!(s, "{}", vi);
        }
        s.push(']');
    }
    s.push_str("],\"face_mats\":[");
    for (i, f) in m.faces.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(s, "{}", f.material_index);
    }
    s.push_str("],\"face_smooth\":[");
    for (i, f) in m.faces.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(if f.smooth { "true" } else { "false" });
    }
    s.push_str("],\"face_normals\":[");
    for (i, n) in m.face_normals.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(s, "[{:.12},{:.12},{:.12}]", n[0], n[1], n[2]);
    }
    let _ = write!(
        s,
        "],\"area\":{:.12},\"polygon_area\":{:.12},\"volume\":{:.12},\"watertight\":{},\"boundary_edges\":{},\"non_manifold_edges\":{}}}",
        m.surface_area(),
        m.polygon_area_sum(),
        m.signed_volume(),
        topo.is_watertight_manifold(),
        topo.boundary_edges.len(),
        topo.non_manifold_edges.len(),
    );
    s
}

fn cube_all_edges(m: &Mesh) -> Vec<[u32; 2]> {
    derive_edges_from_faces(&m.faces)
}

fn cube_corner_pos(m: &Mesh) -> u32 {
    m.vertices
        .iter()
        .position(|v| v[0] > 0.0 && v[1] > 0.0 && v[2] > 0.0)
        .unwrap() as u32
}

fn cube_corner_edges(m: &Mesh) -> Vec<[u32; 2]> {
    let c = cube_corner_pos(m);
    cube_all_edges(m)
        .into_iter()
        .filter(|&[a, b]| a == c || b == c)
        .collect()
}

fn open_fold_sheet() -> Mesh {
    Mesh::new(
        "Fold",
        vec![
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [2.0, 0.0, 1.0],
        ],
        vec![
            Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false },
            Face { vertices: vec![0, 4, 5, 1], material_index: 1, smooth: false },
        ],
    )
}

fn open_flat_quad() -> Mesh {
    Mesh::new(
        "Sheet",
        vec![
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 2.0, 0.0],
            [0.0, 2.0, 0.0],
        ],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn curved_grid_frame() -> (Mesh, Vec<[u32; 2]>, Vec<[u32; 2]>) {
    let verts = vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.2],
        [2.0, 0.0, 0.0],
        [0.0, 2.0, 0.0],
        [1.0, 2.0, 0.6],
        [2.0, 2.0, 0.0],
        [0.0, 1.0, 0.1],
        [2.0, 1.0, 0.3],
    ];
    let e_bot = vec![[0, 1], [1, 2]];
    let e_top = vec![[3, 4], [4, 5]];
    let mut m = Mesh::new("CurvedRails", verts, vec![]);
    m.edges = vec![[0, 1], [1, 2], [3, 4], [4, 5], [0, 6], [6, 3], [2, 7], [7, 5]];
    (m, e_bot, e_top)
}

fn main() {
    let mut parts: Vec<String> = Vec::new();
    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let all_e = cube_all_edges(&cube);
    let c_edges = cube_corner_edges(&cube);
    let c_vert = cube_corner_pos(&cube);

    // 1. Bevel offset types on cube (seg=1)
    for (label, ot, off) in [
        ("bev_cube_offset", BevelOffsetType::Offset, 0.2),
        ("bev_cube_width", BevelOffsetType::Width, 0.2),
        ("bev_cube_depth", BevelOffsetType::Depth, 0.2),
        ("bev_cube_percent", BevelOffsetType::Percent, 20.0),
    ] {
        let out = bevel_mesh(&cube, &all_e, &[], BevelParams {
            offset: off, offset_type: ot, segments: 1, profile: 0.5, affect: BevelAffect::Edges, clamp_overlap: true,
        }).unwrap();
        parts.push(fmt_mesh(label, &out));
    }

    // 2. Clamp overlap on oversized offset (1.5 on size-2 cube -> clamped to 1.0)
    let clamped = bevel_mesh(&cube, &all_e, &[], BevelParams {
        offset: 1.5, offset_type: BevelOffsetType::Offset, segments: 1, profile: 0.5, affect: BevelAffect::Edges, clamp_overlap: true,
    }).unwrap();
    parts.push(fmt_mesh("bev_cube_clamp", &clamped));

    // 3. Multi-segment & profile curves
    for (label, seg, prof) in [
        ("bev_cube_s2_p05", 2, 0.5),
        ("bev_cube_s3_p05", 3, 0.5),
        ("bev_cube_s4_p05", 4, 0.5),
        ("bev_cube_s2_p025", 2, 0.25),
        ("bev_cube_s2_p075", 2, 0.75),
    ] {
        let out = bevel_mesh(&cube, &all_e, &[], BevelParams {
            offset: 0.2, offset_type: BevelOffsetType::Offset, segments: seg, profile: prof, affect: BevelAffect::Edges, clamp_overlap: true,
        }).unwrap();
        parts.push(fmt_mesh(label, &out));
    }

    // 4. Multi-edge cube corner (3 edges meeting at (+1,+1,+1))
    for (label, seg) in [("bev_corner3_s1", 1), ("bev_corner3_s2", 2)] {
        let out = bevel_mesh(&cube, &c_edges, &[], BevelParams {
            offset: 0.3, offset_type: BevelOffsetType::Offset, segments: seg, profile: 0.5, affect: BevelAffect::Edges, clamp_overlap: true,
        }).unwrap();
        parts.push(fmt_mesh(label, &out));
    }

    // 5. Vertex bevel (single corner + all corners)
    let all_v: Vec<u32> = (0..cube.vertices.len() as u32).collect();
    for (label, vs, seg) in [
        ("bev_v1_s1", vec![c_vert], 1),
        ("bev_v1_s2", vec![c_vert], 2),
        ("bev_vall_s1", all_v, 1),
    ] {
        let out = bevel_mesh(&cube, &[], &vs, BevelParams {
            offset: 0.3, offset_type: BevelOffsetType::Offset, segments: seg, profile: 0.5, affect: BevelAffect::Vertices, clamp_overlap: true,
        }).unwrap();
        parts.push(fmt_mesh(label, &out));
    }

    // 6. Open sheet corner (folded edge bevel + flat sheet vertex bevel)
    let fold = open_fold_sheet();
    let fold_out = bevel_mesh(&fold, &[[0, 1]], &[], BevelParams {
        offset: 0.25, offset_type: BevelOffsetType::Offset, segments: 1, profile: 0.5, affect: BevelAffect::Edges, clamp_overlap: true,
    }).unwrap();
    parts.push(fmt_mesh("bev_open_fold_s1", &fold_out));

    let sheet = open_flat_quad();
    let sheet_out = bevel_mesh(&sheet, &[], &[0], BevelParams {
        offset: 0.3, offset_type: BevelOffsetType::Offset, segments: 2, profile: 0.5, affect: BevelAffect::Vertices, clamp_overlap: true,
    }).unwrap();
    parts.push(fmt_mesh("bev_open_sheet_v_s2", &sheet_out));

    // 7. 2-rail grid_fill_rails (`use_interp_simple=false` and `true`) + single closed loop with span/offset
    let (gfm, eb, et) = curved_grid_frame();
    let (gf_bary, _) = grid_fill_rails(&gfm, &eb, &et, None, 0, false).unwrap();
    parts.push(fmt_mesh("gf_rails_bary", &gf_bary));
    let (gf_simp, _) = grid_fill_rails(&gfm, &eb, &et, None, 0, true).unwrap();
    parts.push(fmt_mesh("gf_rails_simple", &gf_simp));
    let closed_ring = vec![[0, 1], [1, 2], [2, 7], [7, 5], [5, 4], [4, 3], [3, 6], [6, 0]];
    let (gf_span_off, _) = grid_fill_rails(&gfm, &closed_ring, &[], Some(2), 1, true).unwrap();
    parts.push(fmt_mesh("gf_closed_span_off", &gf_span_off));

    // 8. Extrude region material & smooth inheritance on cube with distinct per-face mat/smooth
    let mut mcube = Mesh::create_box("MatCube", [2.0, 2.0, 2.0]);
    for (fi, f) in mcube.faces.iter_mut().enumerate() {
        f.material_index = fi as u32;
        f.smooth = fi % 2 == 1;
    }
    // Select +Z face (normal z > 0.9) and give it distinct mat=9, smooth=true
    let top_idx = mcube.face_normals.iter().position(|n| n[2] > 0.9).unwrap();
    mcube.faces[top_idx].material_index = 9;
    mcube.faces[top_idx].smooth = true;
    let mut ebm = BMesh::from_mesh(&mcube);
    ebm.extrude_region(&[top_idx], 1.0);
    parts.push(fmt_mesh("extrude_region_mats", &ebm.to_mesh()));

    println!("{{{}}}", parts.join(","));
}

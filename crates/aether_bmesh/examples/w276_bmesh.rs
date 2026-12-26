#![forbid(unsafe_code)]
//! Differential BMesh parity harness for Wave 276 vs Blender 5.2.2 LTS (`d13f752e3b9c`).
//! Outputs JSON lines / object on stdout without requiring `serde_json`.

use aether_bmesh::edit::{
    bisect_plane, bridge_selected_edge_loops, dissolve_edges_selected, dissolve_verts_selected,
    extrude_faces_individual, fill_grid_loop, symmetrize,
};
use aether_bmesh::modal_w2::loop_cut;
use aether_bmesh::{BMesh, PokeCenterMode, QuadSplitMethod};
use aether_geometry::{canon_edge, Face, Mesh, MeshSelection, TopologyGraph, UvLayer};
use aether_math::Vec3;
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
    s.push_str("],\"uvs\":[");
    if let Some(uv) = m.uv_layers.first() {
        for (i, row) in uv.face_corner_uvs.iter().enumerate() {
            if i > 0 { s.push(','); }
            s.push('[');
            for (j, c) in row.iter().enumerate() {
                if j > 0 { s.push(','); }
                let _ = write!(s, "[{:.9},{:.9}]", c[0], c[1]);
            }
            s.push(']');
        }
    }
    let _ = write!(
        s,
        "],\"area\":{:.12},\"polygon_area\":{:.12},\"volume\":{:.12},\"watertight\":{},\"boundary_edges\":{},\"non_manifold_edges\":{},\"components\":{}}}",
        m.surface_area(),
        m.polygon_area_sum(),
        m.signed_volume(),
        topo.is_watertight_manifold(),
        topo.boundary_edges.len(),
        topo.non_manifold_edges.len(),
        topo.connected_components,
    );
    s
}

fn skewed_quad() -> Mesh {
    Mesh::new(
        "Skew",
        vec![
            [0.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
            [2.2, 1.5, 0.0],
            [-0.4, 1.2, 0.0],
        ],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 2, smooth: true }],
    )
}

fn concave_l() -> Mesh {
    Mesh::new(
        "L",
        vec![
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 2.0, 0.0],
            [0.0, 2.0, 0.0],
        ],
        vec![Face { vertices: (0..6).collect(), material_index: 1, smooth: true }],
    )
}

fn asymmetric_box() -> Mesh {
    let mut m = Mesh::create_box("AsymBox", [2.0, 2.0, 2.0]);
    for v in &mut m.vertices {
        if v[0] > 0.0 {
            v[0] *= 1.7;
            v[2] += 0.3;
        }
    }
    m.recompute_normals();
    m
}

fn skewed_grid_2x2() -> Mesh {
    let vs = vec![
        [-1.0, -1.0, 0.0], [0.1, -1.0, 0.0], [1.2, -1.0, 0.0],
        [-1.0,  0.0, 0.0], [0.15, 0.1, 0.0], [1.1,  0.2, 0.0],
        [-1.0,  1.0, 0.0], [-0.1, 1.0, 0.0], [1.0,  1.0, 0.0],
    ];
    let fs = vec![
        Face { vertices: vec![0, 1, 4, 3], material_index: 0, smooth: false },
        Face { vertices: vec![1, 2, 5, 4], material_index: 0, smooth: false },
        Face { vertices: vec![3, 4, 7, 6], material_index: 0, smooth: false },
        Face { vertices: vec![4, 5, 8, 7], material_index: 0, smooth: false },
    ];
    Mesh::new("Grid2x2", vs, fs)
}

fn main() {
    let mut parts: Vec<String> = Vec::new();

    // 1. Concave 8-gon triangulation
    let c8 = Mesh::new(
        "Concave8",
        vec![
            [0.0, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 1.0, 0.0], [1.0, 1.0, 0.0],
            [1.0, 2.0, 0.0], [2.5, 2.0, 0.0], [2.5, 3.0, 0.0], [0.0, 3.0, 0.0],
        ],
        vec![Face { vertices: (0..8).collect(), material_index: 0, smooth: false }],
    );
    let mut bm = BMesh::from_mesh(&c8);
    bm.triangulate(QuadSplitMethod::ShortEdge, 4);
    parts.push(fmt_mesh("triangulate_concave", &bm.to_mesh()));

    // 2. Quad split ShortEdge & LongEdge
    let sq = skewed_quad();
    let mut bm_s = BMesh::from_mesh(&sq);
    bm_s.triangulate(QuadSplitMethod::ShortEdge, 4);
    parts.push(fmt_mesh("triangulate_quad_short", &bm_s.to_mesh()));
    let mut bm_l = BMesh::from_mesh(&sq);
    bm_l.triangulate(QuadSplitMethod::LongEdge, 4);
    parts.push(fmt_mesh("triangulate_quad_long", &bm_l.to_mesh()));

    // 3. Inset individual: concave L (even=false/true) + skewed quad (even=false/true + relative)
    for (label, m, t, d, even, rel) in [
        ("inset_l_even_false", concave_l(), 0.2, 0.05, false, false),
        ("inset_l_even_true", concave_l(), 0.2, 0.05, true, false),
        ("inset_skew_even_false", skewed_quad(), 0.25, 0.0, false, false),
        ("inset_skew_even_true", skewed_quad(), 0.25, 0.0, true, false),
        ("inset_skew_relative", skewed_quad(), 0.1, 0.05, true, true),
    ] {
        let mut bm = BMesh::from_mesh(&m);
        bm.inset_faces_individual_ex(&[0], t, d, even, rel);
        parts.push(fmt_mesh(label, &bm.to_mesh()));
    }

    // 4. Poke modes on asymmetric trapezoid
    let trap = Mesh::new(
        "Trap",
        vec![[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [2.5, 1.0, 0.0], [0.5, 1.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    for (label, mode, off, rel) in [
        ("poke_median", PokeCenterMode::Median, 0.2, false),
        ("poke_weighted", PokeCenterMode::MedianWeighted, 0.2, true),
        ("poke_bounds", PokeCenterMode::Bounds, 0.15, false),
    ] {
        let mut bm = BMesh::from_mesh(&trap);
        bm.poke_faces_ex(None, mode, off, rel);
        parts.push(fmt_mesh(label, &bm.to_mesh()));
    }

    // 5. Extrude region on cube face (matches mesh.extrude_region_move on closed cube)
    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let mut ebm = BMesh::from_mesh(&cube);
    ebm.extrude_region(&[1], 1.0);
    parts.push(fmt_mesh("extrude_region_cube", &ebm.to_mesh()));

    // 6. Extrude discrete faces on open skewed quad (with UVs) + 2 adjacent cube faces
    let mut oq = skewed_quad();
    oq.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [0.8, 0.7], [0.1, 0.9]]],
    });
    let (ext_open, _, _) = extrude_faces_individual(&oq, &MeshSelection::default(), 1.0);
    parts.push(fmt_mesh("extrude_discrete_open", &ext_open));

    let fresh_cube = Mesh::create_box("CubeFresh", [2.0, 2.0, 2.0]);
    let mut csel = MeshSelection::default();
    csel.select_by_indices(&fresh_cube, &[], &[], &[1, 4], false);
    let (ext_c2, _, _) = extrude_faces_individual(&fresh_cube, &csel, 0.5);
    parts.push(fmt_mesh("extrude_discrete_cube2", &ext_c2));

    // 7. Bridge two rotated quad edge loops
    let mut bridge_src = Mesh::new(
        "BridgeSrc",
        vec![
            [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0],
            [0.2, 0.9, 2.0], [1.1, 0.8, 2.0], [1.0, -0.1, 2.0], [0.1, 0.0, 2.0],
        ],
        vec![],
    );
    bridge_src.edges = vec![
        canon_edge(0, 1), canon_edge(1, 2), canon_edge(2, 3), canon_edge(3, 0),
        canon_edge(4, 5), canon_edge(5, 6), canon_edge(6, 7), canon_edge(7, 4),
    ];
    let mut bsel = MeshSelection::default();
    bsel.select_all(&bridge_src);
    let (bridged, _) = bridge_selected_edge_loops(&bridge_src, &bsel).expect("bridge");
    parts.push(fmt_mesh("bridge_loops", &bridged));

    // 8. Loop cut on 3-quad strip with UV layer
    let mut strip = Mesh::new(
        "Strip",
        vec![
            [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.2, 0.0, 0.0], [3.5, 0.0, 0.0],
            [0.0, 1.0, 0.0], [1.0, 1.1, 0.0], [2.1, 1.0, 0.0], [3.4, 1.2, 0.0],
        ],
        vec![
            Face { vertices: vec![0, 1, 5, 4], material_index: 0, smooth: false },
            Face { vertices: vec![1, 2, 6, 5], material_index: 0, smooth: false },
            Face { vertices: vec![2, 3, 7, 6], material_index: 0, smooth: false },
        ],
    );
    strip.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![
            vec![[0.0, 0.0], [0.33, 0.0], [0.33, 1.0], [0.0, 1.0]],
            vec![[0.33, 0.0], [0.66, 0.0], [0.66, 1.0], [0.33, 1.0]],
            vec![[0.66, 0.0], [1.0, 0.0], [1.0, 1.0], [0.66, 1.0]],
        ],
    });
    let lc = loop_cut(&strip, [0, 4], &[0.3]).expect("loop_cut");
    parts.push(fmt_mesh("loopcut_strip", &lc.mesh));

    // 9. Bisect plane clear_outer on asymmetric box
    let asym = asymmetric_box();
    let (bis, _) = bisect_plane(&asym, [0.1, 0.0, 0.0], [1.0, 0.35, 0.15], 1e-4, true, false, true)
        .expect("bisect");
    parts.push(fmt_mesh("bisect_clear_outer", &bis));

    // 10. Symmetrize X & -X on asymmetric box
    let (sym_px, _) = symmetrize(&asym, "X", 1e-4).expect("sym X");
    let (sym_nx, _) = symmetrize(&asym, "-X", 1e-4).expect("sym -X");
    parts.push(fmt_mesh("symmetrize_x", &sym_px));
    parts.push(fmt_mesh("symmetrize_neg_x", &sym_nx));

    // 11. Dissolve edge & interior vertex on skewed 2x2 grid
    let g = skewed_grid_2x2();
    let mid_e = g.edges.iter().position(|&e| e == canon_edge(1, 4)).expect("mid edge") as u32;
    let mut esel = MeshSelection::default();
    esel.select_by_indices(&g, &[], &[mid_e], &[], false);
    let (de, _, _) = dissolve_edges_selected(&g, &esel);
    parts.push(fmt_mesh("dissolve_edge", &de));

    let mut vsel = MeshSelection::default();
    vsel.select_by_indices(&g, &[4], &[], &[], false);
    let (dv, _, _) = dissolve_verts_selected(&g, &vsel);
    parts.push(fmt_mesh("dissolve_vert", &dv));

    // 12. Recalc normals: closed multi-component inverted + open bowl
    let mut c1 = Mesh::create_box("C1", [1.0, 1.0, 1.0]);
    for f in &mut c1.faces { f.vertices.reverse(); }
    let mut c2 = Mesh::create_box("C2", [1.2, 0.8, 1.0]);
    for v in &mut c2.vertices { v[0] += 4.0; }
    c2.faces[0].vertices.reverse();
    let off = c1.vertices.len() as u32;
    let mut two_v = c1.vertices;
    two_v.extend(c2.vertices);
    let mut two_f = c1.faces;
    for mut f in c2.faces {
        for vi in &mut f.vertices { *vi += off; }
        two_f.push(f);
    }
    let mut rbm = BMesh::from_mesh(&Mesh::new("Two", two_v, two_f));
    rbm.recalc_normals_outside();
    parts.push(fmt_mesh("recalc_closed_two", &rbm.to_mesh()));

    let bowl = Mesh::new(
        "Bowl",
        vec![
            [-1.0, -1.0, 0.5], [1.0, -1.0, 0.5], [1.0, 1.0, 0.5], [-1.0, 1.0, 0.5],
            [-0.4, -0.4, 0.0], [0.4, -0.4, 0.0], [0.4, 0.4, 0.0], [-0.4, 0.4, 0.0],
        ],
        vec![
            Face { vertices: vec![4, 7, 6, 5], material_index: 0, smooth: false },
            Face { vertices: vec![0, 4, 5, 1], material_index: 0, smooth: false },
            Face { vertices: vec![1, 5, 6, 2], material_index: 0, smooth: false },
            Face { vertices: vec![2, 6, 7, 3], material_index: 0, smooth: false },
            Face { vertices: vec![3, 7, 4, 0], material_index: 0, smooth: false },
        ],
    );
    let mut bbm = BMesh::from_mesh(&bowl);
    bbm.recalc_normals_outside();
    parts.push(fmt_mesh("recalc_open_bowl", &bbm.to_mesh()));

    // 13. Grid fill on closed curved 8-vert loop + negative test on open 6-edge chain
    let mut gl = Mesh::new(
        "GridLoop",
        vec![
            [0.0, 0.0, 0.0], [1.0, 0.0, 0.1], [2.0, 0.0, 0.0], [2.0, 1.0, 0.2],
            [2.0, 2.0, 0.0], [1.0, 2.0, 0.3], [0.0, 2.0, 0.0], [0.0, 1.0, 0.1],
        ],
        vec![],
    );
    gl.edges = (0..8u32).map(|i| canon_edge(i, (i + 1) % 8)).collect();
    let mut gsel = MeshSelection::default();
    gsel.select_all(&gl);
    let (gf, _) = fill_grid_loop(&gl, &gsel, Some(2)).expect("grid_fill");
    parts.push(fmt_mesh("grid_fill_curved", &gf));

    let mut open_chain = Mesh::new(
        "OpenChain",
        vec![
            [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0], [2.0, 2.0, 0.0], [1.0, 2.0, 0.0], [0.0, 2.0, 0.0],
        ],
        vec![],
    );
    open_chain.edges = (0..6u32).map(|i| canon_edge(i, i + 1)).collect();
    let grid_fill_open_rejected = fill_grid_loop(&open_chain, &MeshSelection::default(), Some(2)).is_err();

    // 14. Merge by distance (remove_doubles)
    let mut mbm = BMesh::from_mesh(&Mesh::create_box("Merge", [2.0, 2.0, 2.0]));
    mbm.add_vert(Vec3::new(1.0 + 1e-5, 1.0, 1.0));
    mbm.add_vert(Vec3::new(-1.0, -1.0 + 2e-5, -1.0));
    let merged_cnt = mbm.merge_by_distance(1e-3);
    parts.push(fmt_mesh("merge_doubles", &mbm.to_mesh()));

    // 15. Diagonal knife bisect through opposite cube corners
    let mut dbm = BMesh::from_mesh(&Mesh::create_box("Diag", [2.0, 2.0, 2.0]));
    dbm.knife_bisect_edges(Vec3::ZERO, Vec3::new(1.0, -1.0, 0.0));
    parts.push(fmt_mesh("knife_diag_cube", &dbm.to_mesh()));

    println!(
        "{{{}\"grid_fill_open_rejected\":{},\"merge_doubles_removed\":{}}}",
        parts.iter().map(|p| format!("{p},")).collect::<String>(),
        grid_fill_open_rejected,
        merged_cnt
    );
}

#![forbid(unsafe_code)]
//! Wave 272 Lot A example driver: evaluates all 18 mesh topology, material,
//! smoothing, and geometry-edit nodes on JSON input from stdin and writes JSON to stdout.

use aether_geometry::{AttributeValues as A, CustomAttribute, Face, Mesh};
use aether_nodes::{eval_blender_node, w272_topo, CatalogValue as V, ListElementKind as K};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;

fn load_mesh(v: &Value) -> Mesh {
    let verts: Vec<[f64; 3]> = v["verts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            [
                p[0].as_f64().unwrap(),
                p[1].as_f64().unwrap(),
                p[2].as_f64().unwrap(),
            ]
        })
        .collect();
    let edges: Vec<[u32; 2]> = v["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| [e[0].as_u64().unwrap() as u32, e[1].as_u64().unwrap() as u32])
        .collect();
    let faces: Vec<Face> = v["faces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| Face {
            vertices: f
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i.as_u64().unwrap() as u32)
                .collect(),
            material_index: 0,
            smooth: true,
        })
        .collect();
    let mut m = Mesh::new("Input", verts, faces);
    m.edges = edges;
    if let Some(mats) = v.get("materials").and_then(|x| x.as_array()) {
        m.material_slots = mats
            .iter()
            .map(|s| s.as_str().unwrap_or("").to_string())
            .collect();
    }
    if let Some(mis) = v.get("material_indices").and_then(|x| x.as_array()) {
        let vals: Vec<i32> = mis.iter().map(|i| i.as_i64().unwrap() as i32).collect();
        for (f, &mi) in m.faces.iter_mut().zip(&vals) {
            f.material_index = mi.max(0) as u32;
        }
        m.custom_attributes.push(CustomAttribute {
            name: "material_index".into(),
            domain: "FACE".into(),
            values: A::Int(vals),
        });
    }
    if let Some(sf) = v.get("sharp_face").and_then(|x| x.as_array()) {
        let vals: Vec<bool> = sf.iter().map(|b| b.as_bool().unwrap()).collect();
        for (f, &sh) in m.faces.iter_mut().zip(&vals) {
            f.smooth = !sh;
        }
        m.custom_attributes.push(CustomAttribute {
            name: "sharp_face".into(),
            domain: "FACE".into(),
            values: A::Bool(vals),
        });
    }
    if let Some(se) = v.get("sharp_edge").and_then(|x| x.as_array()) {
        let vals: Vec<bool> = se.iter().map(|b| b.as_bool().unwrap()).collect();
        m.custom_attributes.push(CustomAttribute {
            name: "sharp_edge".into(),
            domain: "EDGE".into(),
            values: A::Bool(vals),
        });
    }
    m.recompute_normals();
    m
}

fn mesh_summary(m: &Mesh) -> Value {
    let mut sv: Vec<[f64; 3]> = m.vertices.clone();
    sv.sort_by(|a, b| {
        a[0].total_cmp(&b[0])
            .then(a[1].total_cmp(&b[1]))
            .then(a[2].total_cmp(&b[2]))
    });
    let mut arities: Vec<usize> = m.faces.iter().map(|f| f.vertices.len()).collect();
    arities.sort();
    json!({
        "vert_count": m.vertices.len(),
        "edge_count": m.edges.len(),
        "face_count": m.faces.len(),
        "corner_count": m.faces.iter().map(|f| f.vertices.len()).sum::<usize>(),
        "verts": m.vertices,
        "sorted_verts": sv,
        "face_arities": arities,
        "materials": m.material_slots,
        "material_indices": (0..m.faces.len()).map(|i| w272_topo::input_material_index(m, i as i32)).collect::<Vec<_>>(),
        "shade_smooth": (0..m.faces.len()).map(|i| w272_topo::input_shade_smooth(m, i as i32)).collect::<Vec<_>>(),
        "edge_smooth": (0..m.edges.len()).map(|i| w272_topo::input_edge_smooth(m, i as i32)).collect::<Vec<_>>(),
    })
}

fn main() {
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf).unwrap();
    let inp: Value = serde_json::from_str(&buf).unwrap();

    let m = load_mesh(&inp["mesh"]);
    let edge_weights: Vec<f32> = inp["edge_weights"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect();
    let corner_weights: Vec<f32> = inp["corner_weights"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap() as f32)
        .collect();
    let n_verts = m.vertices.len();
    let n_edges = m.edges.len();
    let n_faces = m.faces.len();
    let n_corners: usize = m.faces.iter().map(|f| f.vertices.len()).sum();

    // 1. EdgesOfVertex (default + sorted + negative sort index)
    let eov_def: Vec<i32> = (0..n_verts)
        .map(|v| w272_topo::edges_of_vertex(&m, v as i32, 0, None).0)
        .collect();
    let eov_tot: Vec<i32> = (0..n_verts)
        .map(|v| w272_topo::edges_of_vertex(&m, v as i32, 0, None).1)
        .collect();
    let eov_wt: Vec<i32> = (0..n_verts)
        .map(|v| w272_topo::edges_of_vertex(&m, v as i32, -1, Some(&edge_weights)).0)
        .collect();

    // 2. InputMeshEdgeVertices
    let ev1: Vec<i32> = (0..n_edges)
        .map(|e| w272_topo::input_mesh_edge_vertices(&m, e as i32).0)
        .collect();
    let ev2: Vec<i32> = (0..n_edges)
        .map(|e| w272_topo::input_mesh_edge_vertices(&m, e as i32).1)
        .collect();
    let ep1: Vec<[f64; 3]> = (0..n_edges)
        .map(|e| w272_topo::input_mesh_edge_vertices(&m, e as i32).2)
        .collect();
    let ep2: Vec<[f64; 3]> = (0..n_edges)
        .map(|e| w272_topo::input_mesh_edge_vertices(&m, e as i32).3)
        .collect();

    // 3. CornersOfEdge
    let coe_def: Vec<i32> = (0..n_edges)
        .map(|e| w272_topo::corners_of_edge(&m, e as i32, 0, None).0)
        .collect();
    let coe_tot: Vec<i32> = (0..n_edges)
        .map(|e| w272_topo::corners_of_edge(&m, e as i32, 0, None).1)
        .collect();
    let coe_wt: Vec<i32> = (0..n_edges)
        .map(|e| w272_topo::corners_of_edge(&m, e as i32, 1, Some(&corner_weights)).0)
        .collect();

    // 4. EdgesOfCorner
    let eoc_next: Vec<i32> = (0..n_corners)
        .map(|c| w272_topo::edges_of_corner(&m, c as i32).0)
        .collect();
    let eoc_prev: Vec<i32> = (0..n_corners)
        .map(|c| w272_topo::edges_of_corner(&m, c as i32).1)
        .collect();

    // 5. OffsetCornerInFace
    let oc_p1: Vec<i32> = (0..n_corners)
        .map(|c| w272_topo::offset_corner_in_face(&m, c as i32, 1))
        .collect();
    let oc_m2: Vec<i32> = (0..n_corners)
        .map(|c| w272_topo::offset_corner_in_face(&m, c as i32, -2))
        .collect();

    // 6-9. Smooth & Material inputs
    let edge_smooth: Vec<bool> = (0..n_edges)
        .map(|e| w272_topo::input_edge_smooth(&m, e as i32))
        .collect();
    let shade_smooth: Vec<bool> = (0..n_faces)
        .map(|f| w272_topo::input_shade_smooth(&m, f as i32))
        .collect();
    let mat_idx: Vec<i32> = (0..n_faces)
        .map(|f| w272_topo::input_material_index(&m, f as i32))
        .collect();
    let mat_sel = w272_topo::material_selection(&m, "MatB");

    // 10. SetMaterial (partial selection)
    let f_sel_vec: Vec<bool> = (0..n_faces).map(|i| i % 2 == 0).collect();
    let set_mat_m = w272_topo::set_material(&m, Some(&f_sel_vec), "MatC").unwrap();

    // 11. ReplaceMaterial
    let rep_mat_m = w272_topo::replace_material(&set_mat_m, "MatB", "MatD");

    // 12. SplitEdges (alternate edges)
    let mut sp_mesh = m.clone();
    let e_sel_vec: Vec<bool> = (0..n_edges).map(|i| i % 3 == 0).collect();
    sp_mesh.custom_attributes.push(CustomAttribute {
        name: "esel".into(),
        domain: "EDGE".into(),
        values: A::Bool(e_sel_vec.clone()),
    });
    let mut sp_args = BTreeMap::new();
    sp_args.insert("Mesh".into(), V::Geometry(sp_mesh));
    sp_args.insert("Selection".into(), V::Text("esel".into()));
    let V::Geometry(split_m) = eval_blender_node("GeometryNodeSplitEdges", &sp_args).unwrap()
    else {
        panic!("SplitEdges failed");
    };

    // 13. FlipFaces (partial selection)
    let mut fl_mesh = m.clone();
    fl_mesh.custom_attributes.push(CustomAttribute {
        name: "fsel".into(),
        domain: "FACE".into(),
        values: A::Bool(f_sel_vec.clone()),
    });
    let mut fl_args = BTreeMap::new();
    fl_args.insert("Mesh".into(), V::Geometry(fl_mesh));
    fl_args.insert("Selection".into(), V::Text("fsel".into()));
    let V::Geometry(flip_m) = eval_blender_node("GeometryNodeFlipFaces", &fl_args).unwrap() else {
        panic!("FlipFaces failed");
    };

    // 14. Triangulate (SHORTEST_DIAGONAL & FIXED)
    let mut tr_args = BTreeMap::new();
    tr_args.insert("Mesh".into(), V::Geometry(m.clone()));
    tr_args.insert("Quad Method".into(), V::Text("SHORTEST_DIAGONAL".into()));
    let V::Geometry(tri_short) = eval_blender_node("GeometryNodeTriangulate", &tr_args).unwrap()
    else {
        panic!("Triangulate failed");
    };
    tr_args.insert("Quad Method".into(), V::Text("FIXED".into()));
    let V::Geometry(tri_fixed) = eval_blender_node("GeometryNodeTriangulate", &tr_args).unwrap()
    else {
        panic!("Triangulate fixed failed");
    };

    // 15. ScaleElements (FACE UNIFORM + FACE SINGLE_AXIS + EDGE UNIFORM)
    let sc_face_sel = vec![true, false, true, false, false, false];
    let sc_face_scales = vec![0.5f32, 1.0, 2.0, 1.0, 1.0, 1.0];
    let scale_face_uni =
        w272_topo::scale_elements(&m, "FACE", "UNIFORM", Some(&sc_face_sel), &sc_face_scales, None, None)
            .unwrap();
    let sc_axes = vec![[1.0f32, 0.5, -0.25]; n_faces];
    let scale_face_ax = w272_topo::scale_elements(
        &m,
        "FACE",
        "SINGLE_AXIS",
        Some(&sc_face_sel),
        &sc_face_scales,
        None,
        Some(&sc_axes),
    )
    .unwrap();
    let sc_edge_sel: Vec<bool> = (0..n_edges).map(|i| i == 0 || i == 6).collect();
    let sc_edge_scales = vec![0.4f32; n_edges];
    let scale_edge_uni = w272_topo::scale_elements(
        &m,
        "EDGE",
        "UNIFORM",
        Some(&sc_edge_sel),
        &sc_edge_scales,
        None,
        None,
    )
    .unwrap();

    // 16. SetShadeSmooth (FACE + EDGE partial)
    let sm_face_vals: Vec<bool> = (0..n_faces).map(|i| i % 2 == 1).collect();
    let sm_edge_vals: Vec<bool> = (0..n_edges).map(|i| i % 2 == 0).collect();
    let sss_face = w272_topo::set_shade_smooth(&m, "FACE", None, &sm_face_vals).unwrap();
    let sss_edge = w272_topo::set_shade_smooth(&sss_face, "EDGE", None, &sm_edge_vals).unwrap();

    // 17. SetPosition (partial selection + offset)
    let mut sp2 = m.clone();
    let p_sel_vec: Vec<bool> = (0..n_verts).map(|i| i % 2 == 0).collect();
    sp2.custom_attributes.push(CustomAttribute {
        name: "psel".into(),
        domain: "POINT".into(),
        values: A::Bool(p_sel_vec.clone()),
    });
    let mut spos_args = BTreeMap::new();
    spos_args.insert("Geometry".into(), V::Geometry(sp2));
    spos_args.insert("Selection".into(), V::Text("psel".into()));
    spos_args.insert("Offset".into(), V::Vec3([0.25, -0.5, 1.25]));
    let V::Geometry(spos_m) = eval_blender_node("GeometryNodeSetPosition", &spos_args).unwrap()
    else {
        panic!("SetPosition failed");
    };

    // 18. DeleteGeometry (POINT ALL, EDGE EDGE_FACE, FACE ONLY_FACE, FACE ALL)
    let run_del = |domain: &str, mode: &str, sel_vals: Vec<bool>| -> Mesh {
        let mut dm = m.clone();
        dm.custom_attributes.push(CustomAttribute {
            name: "dsel".into(),
            domain: domain.into(),
            values: A::Bool(sel_vals),
        });
        let mut args = BTreeMap::new();
        args.insert("Geometry".into(), V::Geometry(dm));
        args.insert("Domain".into(), V::Text(domain.into()));
        args.insert("Mode".into(), V::Text(mode.into()));
        args.insert("Selection".into(), V::Text("dsel".into()));
        let V::Geometry(out) = eval_blender_node("GeometryNodeDeleteGeometry", &args).unwrap()
        else {
            panic!("DeleteGeometry failed");
        };
        out
    };
    let del_pt = run_del("POINT", "ALL", (0..n_verts).map(|i| i == 0 || i == 6).collect());
    let del_edge = run_del("EDGE", "EDGE_FACE", (0..n_edges).map(|i| i < 2).collect());
    let del_face_only = run_del("FACE", "ONLY_FACE", (0..n_faces).map(|i| i == 0 || i == 3).collect());
    let del_face_all = run_del("FACE", "ALL", (0..n_faces).map(|i| i == 0 || i == 3).collect());

    // Verify catalog routing works for ScaleElements + EdgesOfCorner
    let mut rt = BTreeMap::new();
    rt.insert("Geometry".into(), V::Geometry(m.clone()));
    rt.insert("Domain".into(), V::Text("FACE".into()));
    rt.insert("Scale Mode".into(), V::Text("UNIFORM".into()));
    rt.insert("Selection".into(), V::List { element: K::Bool, values: sc_face_sel.iter().map(|&b| V::Bool(b)).collect() });
    rt.insert("Scale".into(), V::List { element: K::Float, values: sc_face_scales.iter().map(|&x| V::Float(x as f64)).collect() });
    assert!(matches!(eval_blender_node("GeometryNodeScaleElements", &rt), Some(V::Geometry(_))));

    let out = json!({
        "edges_of_vertex_default": eov_def,
        "edges_of_vertex_total": eov_tot,
        "edges_of_vertex_weighted": eov_wt,
        "edge_vert_1": ev1,
        "edge_vert_2": ev2,
        "edge_pos_1": ep1,
        "edge_pos_2": ep2,
        "corners_of_edge_default": coe_def,
        "corners_of_edge_total": coe_tot,
        "corners_of_edge_weighted": coe_wt,
        "edges_of_corner_next": eoc_next,
        "edges_of_corner_prev": eoc_prev,
        "offset_corner_plus1": oc_p1,
        "offset_corner_minus2": oc_m2,
        "input_edge_smooth": edge_smooth,
        "input_shade_smooth": shade_smooth,
        "input_material_index": mat_idx,
        "material_selection_matb": mat_sel,
        "set_material": mesh_summary(&set_mat_m),
        "replace_material": mesh_summary(&rep_mat_m),
        "split_edges": mesh_summary(&split_m),
        "flip_faces": {
            "verts": flip_m.vertices,
            "faces": flip_m.faces.iter().map(|f| f.vertices.clone()).collect::<Vec<_>>(),
        },
        "triangulate_short": mesh_summary(&tri_short),
        "triangulate_fixed": {
            "face_count": tri_fixed.faces.len(),
            "faces": tri_fixed.faces.iter().map(|f| f.vertices.clone()).collect::<Vec<_>>(),
        },
        "scale_face_uniform": mesh_summary(&scale_face_uni),
        "scale_face_axis": mesh_summary(&scale_face_ax),
        "scale_edge_uniform": mesh_summary(&scale_edge_uni),
        "set_shade_smooth": {
            "shade_smooth": (0..sss_edge.faces.len()).map(|i| w272_topo::input_shade_smooth(&sss_edge, i as i32)).collect::<Vec<_>>(),
            "edge_smooth": (0..sss_edge.edges.len()).map(|i| w272_topo::input_edge_smooth(&sss_edge, i as i32)).collect::<Vec<_>>(),
        },
        "set_position": mesh_summary(&spos_m),
        "delete_point_all": mesh_summary(&del_pt),
        "delete_edge_edge_face": mesh_summary(&del_edge),
        "delete_face_only_face": mesh_summary(&del_face_only),
        "delete_face_all": mesh_summary(&del_face_all),
    });
    println!("{}", serde_json::to_string(&out).unwrap());
}

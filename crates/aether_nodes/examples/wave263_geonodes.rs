#![forbid(unsafe_code)]
//! Wave 263 differential runner for `GeometryNode*` curves, bounds, convex hull,
//! dual mesh, and mesh topology query nodes against Blender 5.2.2 LTS.
use aether_geometry::{Face, Mesh};
use aether_nodes::{eval_blender_node, CatalogValue as V};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn mesh_summary(m: &Mesh) -> Value {
    let mut sorted_verts = m.vertices.clone();
    sorted_verts.sort_by(|a, b| {
        a[0].total_cmp(&b[0])
            .then_with(|| a[1].total_cmp(&b[1]))
            .then_with(|| a[2].total_cmp(&b[2]))
    });
    let mut face_arities: Vec<usize> = m.faces.iter().map(|f| f.vertices.len()).collect();
    face_arities.sort();
    let mut f_areas: Vec<f64> = m
        .faces
        .iter()
        .map(|fc| {
            if fc.vertices.len() < 3 {
                return 0.0;
            }
            let p0 = m.vertices[fc.vertices[0] as usize];
            let mut a = 0.0;
            for w in fc.vertices[1..].windows(2) {
                let p1 = m.vertices[w[0] as usize];
                let p2 = m.vertices[w[1] as usize];
                let u = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
                let v = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
                let c = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                a += 0.5 * (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
            }
            a
        })
        .collect();
    f_areas.sort_by(|a, b| a.total_cmp(b));
    let bb = m.bounds();
    json!({
        "vert_count": m.vertices.len(),
        "edge_count": m.edges.len(),
        "face_count": m.faces.len(),
        "verts": m.vertices,
        "sorted_verts": sorted_verts,
        "face_arities": face_arities,
        "face_areas_sorted": f_areas,
        "surface_area": m.surface_area(),
        "abs_volume": m.signed_volume().abs(),
        "bounds_min": [bb.min.x, bb.min.y, bb.min.z],
        "bounds_max": [bb.max.x, bb.max.y, bb.max.z],
    })
}

fn eval_mesh(node: &str, inputs: BTreeMap<String, V>) -> Mesh {
    match eval_blender_node(node, &inputs).unwrap_or_else(|| panic!("node {node} missing")) {
        V::Geometry(m) => m,
        other => panic!("node {node} returned {other:?}"),
    }
}

fn main() {
    let input: Value = serde_json::from_reader(std::io::stdin()).unwrap();
    let mesh_in = |key: &str| -> Mesh {
        let mv = &input[key];
        let verts: Vec<[f64; 3]> = serde_json::from_value(mv["verts"].clone()).unwrap();
        let faces: Vec<Vec<u32>> = serde_json::from_value(mv["faces"].clone()).unwrap();
        let edges: Vec<[u32; 2]> = serde_json::from_value(mv["edges"].clone()).unwrap();
        let mut m = Mesh::new(
            key,
            verts,
            faces
                .into_iter()
                .map(|vs| Face {
                    vertices: vs,
                    material_index: 0,
                    smooth: false,
                })
                .collect(),
        );
        m.edges = edges;
        m.recompute_normals();
        m
    };

    let asym = mesh_in("asym_mesh");
    let two_islands = mesh_in("two_islands");
    let mut out = json!({});

    // 1. CurveQuadraticBezier
    let mut m_in = BTreeMap::new();
    m_in.insert("Resolution".into(), V::Int(12));
    m_in.insert("Start".into(), V::Vec3([-1.5, -0.25, 0.5]));
    m_in.insert("Middle".into(), V::Vec3([0.25, 2.0, -0.5]));
    m_in.insert("End".into(), V::Vec3([2.0, 0.5, 1.25]));
    let qb = eval_mesh("GeometryNodeCurveQuadraticBezier", m_in);
    let mut cl_in = BTreeMap::new();
    cl_in.insert("Curve".into(), V::Geometry(qb.clone()));
    let qb_len = match eval_blender_node("GeometryNodeCurveLength", &cl_in).unwrap() {
        V::Float(x) => x,
        other => panic!("{other:?}"),
    };
    out["curve_quadratic_bezier"] = json!({"verts": qb.vertices, "length": qb_len});

    // 2. CurveSpiral
    let mut sp_in = BTreeMap::new();
    sp_in.insert("Resolution".into(), V::Int(17));
    sp_in.insert("Rotations".into(), V::Float(1.5));
    sp_in.insert("Start Radius".into(), V::Float(0.5));
    sp_in.insert("End Radius".into(), V::Float(1.75));
    sp_in.insert("Height".into(), V::Float(2.5));
    let sp = eval_mesh("GeometryNodeCurveSpiral", sp_in);
    let mut cl_sp = BTreeMap::new();
    cl_sp.insert("Curve".into(), V::Geometry(sp.clone()));
    let sp_len = match eval_blender_node("GeometryNodeCurveLength", &cl_sp).unwrap() {
        V::Float(x) => x,
        other => panic!("{other:?}"),
    };
    out["curve_spiral"] = json!({"verts": sp.vertices, "length": sp_len});

    // 3. CurveStar
    let mut st_in = BTreeMap::new();
    st_in.insert("Points".into(), V::Int(5));
    st_in.insert("Inner Radius".into(), V::Float(0.75));
    st_in.insert("Outer Radius".into(), V::Float(2.25));
    let st = eval_mesh("GeometryNodeCurveStar", st_in);
    let mut cl_st = BTreeMap::new();
    cl_st.insert("Curve".into(), V::Geometry(st.clone()));
    let st_len = match eval_blender_node("GeometryNodeCurveLength", &cl_st).unwrap() {
        V::Float(x) => x,
        other => panic!("{other:?}"),
    };
    out["curve_star"] = json!({"verts": st.vertices, "length": st_len});

    // 4. BoundBox
    let mut bb_in = BTreeMap::new();
    bb_in.insert("Geometry".into(), V::Geometry(asym.clone()));
    out["bound_box"] = mesh_summary(&eval_mesh("GeometryNodeBoundBox", bb_in));

    // 5. ConvexHull
    let mut ch_in = BTreeMap::new();
    ch_in.insert("Geometry".into(), V::Geometry(asym.clone()));
    out["convex_hull"] = mesh_summary(&eval_mesh("GeometryNodeConvexHull", ch_in));

    // 6. DualMesh (on clean closed box)
    let box_m = mesh_in("box_mesh");
    let mut dm_in = BTreeMap::new();
    dm_in.insert("Mesh".into(), V::Geometry(box_m.clone()));
    out["dual_mesh_box"] = mesh_summary(&eval_mesh("GeometryNodeDualMesh", dm_in));

    // 7. Mesh topology queries on `asym`
    let mut vn = Vec::new();
    for vi in 0..asym.vertices.len() {
        let mut p = BTreeMap::new();
        p.insert("Mesh".into(), V::Geometry(asym.clone()));
        p.insert("Vertex Index".into(), V::Int(vi as i64));
        let V::Int(c) = eval_blender_node("GeometryNodeInputMeshVertexNeighbors", &p).unwrap() else {
            panic!()
        };
        vn.push(c);
    }
    let mut fn_cnt = Vec::new();
    let mut f_planar = Vec::new();
    let mut c_of_f = Vec::new();
    for fi in 0..asym.faces.len() {
        let mut p = BTreeMap::new();
        p.insert("Mesh".into(), V::Geometry(asym.clone()));
        p.insert("Face Index".into(), V::Int(fi as i64));
        let V::Int(c) = eval_blender_node("GeometryNodeInputMeshFaceNeighbors", &p).unwrap() else {
            panic!()
        };
        fn_cnt.push(c);
        p.insert("Threshold".into(), V::Float(1e-4));
        let V::Bool(pl) = eval_blender_node("GeometryNodeInputMeshFaceIsPlanar", &p).unwrap() else {
            panic!()
        };
        f_planar.push(pl);
        let V::Int(cf) = eval_blender_node("GeometryNodeCornersOfFace", &p).unwrap() else {
            panic!()
        };
        c_of_f.push(cf);
    }
    let mut c_of_v = Vec::new();
    for vi in 0..asym.vertices.len() {
        let mut p = BTreeMap::new();
        p.insert("Mesh".into(), V::Geometry(asym.clone()));
        p.insert("Vertex Index".into(), V::Int(vi as i64));
        let V::Int(c) = eval_blender_node("GeometryNodeCornersOfVertex", &p).unwrap() else {
            panic!()
        };
        c_of_v.push(c);
    }
    let mut face_of_corner = Vec::new();
    let mut vert_of_corner = Vec::new();
    let total_corners: usize = asym.faces.iter().map(|f| f.vertices.len()).sum();
    for ci in 0..total_corners {
        let mut p = BTreeMap::new();
        p.insert("Mesh".into(), V::Geometry(asym.clone()));
        p.insert("Corner Index".into(), V::Int(ci as i64));
        let V::Int(fi) = eval_blender_node("GeometryNodeFaceOfCorner", &p).unwrap() else {
            panic!()
        };
        let V::Int(vi) = eval_blender_node("GeometryNodeVertexOfCorner", &p).unwrap() else {
            panic!()
        };
        face_of_corner.push(fi);
        vert_of_corner.push(vi);
    }

    // Edge neighbors & edge angles sorted (order-independent)
    let mut en_cnt = Vec::new();
    let mut e_angles = Vec::new();
    let topo = aether_geometry::TopologyGraph::from_mesh(&asym);
    for ei in 0..topo.edge_keys.len() {
        let mut p = BTreeMap::new();
        p.insert("Mesh".into(), V::Geometry(asym.clone()));
        p.insert("Edge Index".into(), V::Int(ei as i64));
        let V::Int(c) = eval_blender_node("GeometryNodeInputMeshEdgeNeighbors", &p).unwrap() else {
            panic!()
        };
        let V::Float(a) = eval_blender_node("GeometryNodeInputMeshEdgeAngle", &p).unwrap() else {
            panic!()
        };
        en_cnt.push(c);
        e_angles.push(a);
    }
    en_cnt.sort();
    e_angles.sort_by(|a, b| a.total_cmp(b));

    let mut fa_p = BTreeMap::new();
    fa_p.insert("Mesh".into(), V::Geometry(asym.clone()));
    let V::Float(total_area) = eval_blender_node("GeometryNodeInputMeshFaceArea", &fa_p).unwrap()
    else {
        panic!()
    };

    let mut isl_p = BTreeMap::new();
    isl_p.insert("Mesh".into(), V::Geometry(two_islands));
    let V::Int(island_count) = eval_blender_node("GeometryNodeInputMeshIsland", &isl_p).unwrap()
    else {
        panic!()
    };

    out["topology"] = json!({
        "vertex_neighbors": vn,
        "face_neighbors": fn_cnt,
        "face_is_planar": f_planar,
        "corners_of_face": c_of_f,
        "corners_of_vertex": c_of_v,
        "face_of_corner": face_of_corner,
        "vert_of_corner": vert_of_corner,
        "edge_neighbors_sorted": en_cnt,
        "edge_angles_sorted": e_angles,
        "total_face_area": total_area,
        "island_count": island_count,
    });
    println!("{out}");
}

#![forbid(unsafe_code)]
//! Wave 272 Lot B example driver: evaluates all 18 curve nodes on JSON stdin -> JSON stdout.

use aether_geometry::{AttributeValues as A, CustomAttribute, Mesh};
use aether_nodes::{eval_blender_node, w272_curves, CatalogValue as V, ListElementKind as K};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;

fn make_curve(pts: &[[f64; 3]], cyclic: bool, res: Option<i32>) -> Mesh {
    let mut m = Mesh::new("Curve", pts.to_vec(), vec![]);
    let n = pts.len() as u32;
    m.edges = (1..n).map(|i| [i - 1, i]).collect();
    if cyclic && n >= 3 {
        m.edges.push([n - 1, 0]);
    }
    if let Some(r) = res {
        m.custom_attributes.push(CustomAttribute {
            name: "resolution".into(),
            domain: "CURVE".into(),
            values: A::Int(vec![r]),
        });
    }
    m
}

fn make_two_curves(a: &[[f64; 3]], cyc_a: bool, b: &[[f64; 3]], cyc_b: bool, res: [i32; 2]) -> Mesh {
    let mut verts = a.to_vec();
    let base = verts.len() as u32;
    verts.extend_from_slice(b);
    let mut m = Mesh::new("TwoCurves", verts, vec![]);
    for i in 1..a.len() as u32 {
        m.edges.push([i - 1, i]);
    }
    if cyc_a && a.len() >= 3 {
        m.edges.push([a.len() as u32 - 1, 0]);
    }
    for i in 1..b.len() as u32 {
        m.edges.push([base + i - 1, base + i]);
    }
    if cyc_b && b.len() >= 3 {
        m.edges.push([base + b.len() as u32 - 1, base]);
    }
    m.custom_attributes.push(CustomAttribute {
        name: "resolution".into(),
        domain: "CURVE".into(),
        values: A::Int(res.to_vec()),
    });
    m
}

fn mesh_area(m: &Mesh) -> f64 {
    let mut area = 0.0;
    for f in &m.faces {
        if f.vertices.len() < 3 { continue; }
        let mut ax = 0.0; let mut ay = 0.0; let mut az = 0.0;
        let n = f.vertices.len();
        for k in 0..n {
            let p0 = m.vertices[f.vertices[k] as usize];
            let p1 = m.vertices[f.vertices[(k + 1) % n] as usize];
            ax += p0[1] * p1[2] - p0[2] * p1[1];
            ay += p0[2] * p1[0] - p0[0] * p1[2];
            az += p0[0] * p1[1] - p0[1] * p1[0];
        }
        area += 0.5 * (ax * ax + ay * ay + az * az).sqrt();
    }
    area
}

fn pts_from(v: &Value) -> Vec<[f64; 3]> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap(), p[2].as_f64().unwrap()])
        .collect()
}

fn eval_f(id: &str, m: &Mesh, extra: &[(&str, V)]) -> f64 {
    let mut args = BTreeMap::new();
    args.insert("Curve".into(), V::Geometry(m.clone()));
    for (k, v) in extra { args.insert((*k).into(), v.clone()); }
    match eval_blender_node(id, &args) {
        Some(V::Float(x)) => x,
        other => panic!("{id} expected Float got {other:?}"),
    }
}

fn eval_i(id: &str, m: &Mesh, extra: &[(&str, V)]) -> i64 {
    let mut args = BTreeMap::new();
    args.insert("Curve".into(), V::Geometry(m.clone()));
    for (k, v) in extra { args.insert((*k).into(), v.clone()); }
    match eval_blender_node(id, &args) {
        Some(V::Int(x)) => x,
        other => panic!("{id} expected Int got {other:?}"),
    }
}

fn eval_b(id: &str, m: &Mesh, extra: &[(&str, V)]) -> bool {
    let mut args = BTreeMap::new();
    args.insert("Curve".into(), V::Geometry(m.clone()));
    for (k, v) in extra { args.insert((*k).into(), v.clone()); }
    match eval_blender_node(id, &args) {
        Some(V::Bool(x)) => x,
        other => panic!("{id} expected Bool got {other:?}"),
    }
}

fn eval_g(id: &str, m: &Mesh, extra: &[(&str, V)]) -> Mesh {
    let mut args = BTreeMap::new();
    args.insert("Curve".into(), V::Geometry(m.clone()));
    for (k, v) in extra { args.insert((*k).into(), v.clone()); }
    match eval_blender_node(id, &args) {
        Some(V::Geometry(x)) => x,
        other => panic!("{id} expected Geometry got {other:?}"),
    }
}

fn main() {
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf).unwrap();
    let inp: Value = serde_json::from_str(&buf).unwrap();

    let open_pts = pts_from(&inp["open_pts"]);
    let cyc_pts = pts_from(&inp["cyc_pts"]);
    let outer_pts = pts_from(&inp["outer_pts"]);
    let hole_pts = pts_from(&inp["hole_pts"]);

    let two = make_two_curves(&open_pts, false, &cyc_pts, true, [8, 12]);
    let n_pts = two.vertices.len();

    // 1. CurveLength
    let curve_len = w272_curves::curve_length(&two).unwrap();
    // 2. SplineLength
    let sp_len: Vec<f64> = (0..2)
        .map(|i| eval_f("GeometryNodeSplineLength", &two, &[("Context Domain", V::Text("CURVE".into())), ("Index", V::Int(i))]))
        .collect();
    let sp_cnt: Vec<i64> = (0..2)
        .map(|i| eval_i("GeometryNodeSplineLength", &two, &[("Context Domain", V::Text("CURVE".into())), ("Index", V::Int(i)), ("Output", V::Text("Point Count".into()))]))
        .collect();
    // 3. SplineParameter (Factor, Length, Index on POINT domain)
    let param_fac: Vec<f64> = (0..n_pts)
        .map(|i| eval_f("GeometryNodeSplineParameter", &two, &[("Context Domain", V::Text("POINT".into())), ("Index", V::Int(i as i64)), ("Output", V::Text("Factor".into()))]))
        .collect();
    let param_len: Vec<f64> = (0..n_pts)
        .map(|i| eval_f("GeometryNodeSplineParameter", &two, &[("Context Domain", V::Text("POINT".into())), ("Index", V::Int(i as i64)), ("Output", V::Text("Length".into()))]))
        .collect();
    let param_idx: Vec<i64> = (0..n_pts)
        .map(|i| eval_i("GeometryNodeSplineParameter", &two, &[("Context Domain", V::Text("POINT".into())), ("Index", V::Int(i as i64)), ("Output", V::Text("Index".into()))]))
        .collect();
    // 4-5. InputSplineCyclic & Resolution
    let sp_cyc: Vec<bool> = (0..2)
        .map(|i| eval_b("GeometryNodeInputSplineCyclic", &two, &[("Context Domain", V::Text("CURVE".into())), ("Index", V::Int(i))]))
        .collect();
    let sp_res: Vec<i64> = (0..2)
        .map(|i| eval_i("GeometryNodeInputSplineResolution", &two, &[("Context Domain", V::Text("CURVE".into())), ("Index", V::Int(i))]))
        .collect();
    // 6. CurveEndpointSelection (Start Size=1, End Size=2)
    let ep_sel: Vec<bool> = (0..n_pts)
        .map(|i| eval_b("GeometryNodeCurveEndpointSelection", &two, &[("Context Domain", V::Text("POINT".into())), ("Index", V::Int(i as i64)), ("Start Size", V::Int(1)), ("End Size", V::Int(2))]))
        .collect();
    // 7. CurveOfPoint
    let cop_ci: Vec<i64> = (0..n_pts)
        .map(|i| eval_i("GeometryNodeCurveOfPoint", &two, &[("Point Index", V::Int(i as i64)), ("Output", V::Text("Curve Index".into()))]))
        .collect();
    let cop_in: Vec<i64> = (0..n_pts)
        .map(|i| eval_i("GeometryNodeCurveOfPoint", &two, &[("Point Index", V::Int(i as i64)), ("Output", V::Text("Index in Curve".into()))]))
        .collect();
    // 8. PointsOfCurve
    let poc_tot: Vec<i64> = (0..2)
        .map(|i| eval_i("GeometryNodePointsOfCurve", &two, &[("Curve Index", V::Int(i)), ("Output", V::Text("Total".into()))]))
        .collect();
    let poc_idx0: Vec<i64> = (0..2)
        .map(|i| eval_i("GeometryNodePointsOfCurve", &two, &[("Curve Index", V::Int(i)), ("Sort Index", V::Int(1)), ("Output", V::Text("Point Index".into()))]))
        .collect();
    // 9. OffsetPointInCurve (Offset = 2)
    let opic_idx: Vec<i64> = (0..n_pts)
        .map(|i| eval_i("GeometryNodeOffsetPointInCurve", &two, &[("Point Index", V::Int(i as i64)), ("Offset", V::Int(2)), ("Output", V::Text("Point Index".into()))]))
        .collect();
    let opic_ok: Vec<bool> = (0..n_pts)
        .map(|i| eval_b("GeometryNodeOffsetPointInCurve", &two, &[("Point Index", V::Int(i as i64)), ("Offset", V::Int(2)), ("Output", V::Text("Is Valid Offset".into()))]))
        .collect();
    // 10. ReverseCurve (only spline 0 selected!)
    let rev_m = w272_curves::reverse_curves(&two, Some(&[true, false])).unwrap();
    // 11-12. SetCurveRadius & SetCurveTilt
    let rad_m = eval_g("GeometryNodeSetCurveRadius", &two, &[("Radius", V::Float(0.35))]);
    let tilt_m = eval_g("GeometryNodeSetCurveTilt", &rad_m, &[("Tilt", V::Float(0.75))]);
    let radii: Vec<f64> = (0..n_pts)
        .map(|i| eval_f("GeometryNodeInputRadius", &tilt_m, &[("Context Domain", V::Text("POINT".into())), ("Index", V::Int(i as i64))]))
        .collect();
    let tilts: Vec<f64> = (0..n_pts)
        .map(|i| eval_f("GeometryNodeInputCurveTilt", &tilt_m, &[("Context Domain", V::Text("POINT".into())), ("Index", V::Int(i as i64))]))
        .collect();
    // 13. ResampleCurve (COUNT=7 on open curve)
    let open_c = make_curve(&open_pts, false, Some(12));
    let res_cnt = eval_g("GeometryNodeResampleCurve", &open_c, &[("Mode", V::Text("COUNT".into())), ("Count", V::Int(7))]);
    let res_len = eval_g("GeometryNodeResampleCurve", &open_c, &[("Mode", V::Text("LENGTH".into())), ("Length", V::Float(1.2))]);
    // 14. TrimCurve (FACTOR 0.2..0.85, LENGTH 0.5..3.0)
    let trim_fac = eval_g("GeometryNodeTrimCurve", &open_c, &[("Mode", V::Text("FACTOR".into())), ("Start", V::Float(0.2)), ("End", V::Float(0.85))]);
    let trim_len = eval_g("GeometryNodeTrimCurve", &open_c, &[("Mode", V::Text("LENGTH".into())), ("Start", V::Float(0.5)), ("End", V::Float(3.0))]);
    // 15. CurveToPoints (COUNT=6)
    let mut c2p_args = BTreeMap::new();
    c2p_args.insert("Mode".into(), V::Text("COUNT".into()));
    c2p_args.insert("Count".into(), V::Int(6));
    let c2p = w272_curves::curve_to_points(&open_c, &c2p_args).unwrap();
    // 16. FillCurve (outer square with inner square hole, TRIANGLES + EVEN_ODD)
    let fill_in = make_two_curves(&outer_pts, true, &hole_pts, true, [1, 1]);
    let filled = w272_curves::fill_curve(&fill_in, "TRIANGLES", "EVEN_ODD").unwrap();
    // 17. FilletCurve (POLY count=3 radius=0.4 limit=true on open curve + cyclic curve)
    let fil_open = w272_curves::fillet_curves(
        &open_c,
        "POLY",
        &vec![0.4f32; open_pts.len()],
        &vec![3i32; open_pts.len()],
        true,
    )
    .unwrap();
    let cyc_c = make_curve(&cyc_pts, true, Some(12));
    let fil_cyc = w272_curves::fillet_curves(
        &cyc_c,
        "POLY",
        &vec![0.5f32; cyc_pts.len()],
        &vec![2i32; cyc_pts.len()],
        true,
    )
    .unwrap();
    // 18. CurveSplineType (POLY -> BEZIER -> CATMULL_ROM evaluated lengths)
    let bez_c = eval_g("GeometryNodeCurveSplineType", &open_c, &[("Type", V::Text("BEZIER".into())), ("Selection", V::List { element: K::Bool, values: vec![V::Bool(true)] })]);
    let cat_c = eval_g("GeometryNodeCurveSplineType", &open_c, &[("Type", V::Text("CATMULL_ROM".into())), ("Selection", V::List { element: K::Bool, values: vec![V::Bool(true)] })]);
    let poly_c = eval_g("GeometryNodeCurveSplineType", &cat_c, &[("Type", V::Text("POLY".into())), ("Selection", V::List { element: K::Bool, values: vec![V::Bool(true)] })]);
    let bez_eval = eval_g("GeometryNodeResampleCurve", &bez_c, &[("Mode", V::Text("EVALUATED".into()))]);
    let cat_eval = eval_g("GeometryNodeResampleCurve", &cat_c, &[("Mode", V::Text("EVALUATED".into()))]);
    let poly_eval = eval_g("GeometryNodeResampleCurve", &poly_c, &[("Mode", V::Text("EVALUATED".into()))]);

    let out = json!({
        "curve_length": curve_len,
        "spline_length": sp_len,
        "spline_point_count": sp_cnt,
        "spline_param_factor": param_fac,
        "spline_param_length": param_len,
        "spline_param_index": param_idx,
        "spline_cyclic": sp_cyc,
        "spline_resolution": sp_res,
        "endpoint_selection": ep_sel,
        "curve_of_point_curve": cop_ci,
        "curve_of_point_local": cop_in,
        "points_of_curve_total": poc_tot,
        "points_of_curve_sort1": poc_idx0,
        "offset_point_idx": opic_idx,
        "offset_point_valid": opic_ok,
        "reverse_curve_verts": rev_m.vertices,
        "set_radius": radii,
        "set_tilt": tilts,
        "resample_count_verts": res_cnt.vertices,
        "resample_len_verts": res_len.vertices,
        "trim_factor_verts": trim_fac.vertices,
        "trim_factor_len": w272_curves::curve_length(&trim_fac).unwrap(),
        "trim_length_verts": trim_len.vertices,
        "trim_length_len": w272_curves::curve_length(&trim_len).unwrap(),
        "curve_to_points_pos": c2p.positions,
        "curve_to_points_tan": c2p.tangents,
        "fill_curve_area": mesh_area(&filled),
        "fill_curve_verts": filled.vertices.len(),
        "fillet_open_verts": fil_open.vertices,
        "fillet_cyc_verts": fil_cyc.vertices,
        "spline_type_bezier_len": w272_curves::curve_length(&bez_eval).unwrap(),
        "spline_type_catmull_len": w272_curves::curve_length(&cat_eval).unwrap(),
        "spline_type_poly_len": w272_curves::curve_length(&poly_eval).unwrap(),
    });
    println!("{}", serde_json::to_string(&out).unwrap());
}

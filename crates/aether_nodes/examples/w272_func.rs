#![forbid(unsafe_code)]
//! Wave 272 Lot C example driver: evaluates all 18 FunctionNode* + 5 GeometryNode* utilities
//! against Blender 5.2.2 LTS reference inputs.

use aether_geometry::{AttributeValues as A, CustomAttribute, Face, Mesh};
use aether_nodes::{eval_blender_node, w272_func, CatalogValue as V};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;

fn col_to_row_major(cols: &[f64]) -> [f64; 16] {
    // Blender matrix[r][c] in Python is row-major; accept row-major directly.
    let mut m = [0.0; 16];
    m.copy_from_slice(&cols[..16]);
    m
}

fn ev(id: &str, args: Vec<(&str, V)>) -> V {
    let mut map = BTreeMap::new();
    for (k, v) in args { map.insert(k.into(), v); }
    eval_blender_node(id, &map).unwrap_or_else(|| panic!("{id} returned None"))
}

fn ev_f(id: &str, args: Vec<(&str, V)>) -> f64 {
    match ev(id, args) { V::Float(x) => x, other => panic!("{id} got {other:?}") }
}
fn ev_i(id: &str, args: Vec<(&str, V)>) -> i64 {
    match ev(id, args) { V::Int(x) => x, other => panic!("{id} got {other:?}") }
}
fn ev_b(id: &str, args: Vec<(&str, V)>) -> bool {
    match ev(id, args) { V::Bool(x) => x, other => panic!("{id} got {other:?}") }
}
fn ev_v(id: &str, args: Vec<(&str, V)>) -> [f64; 3] {
    match ev(id, args) { V::Vec3(x) => x, other => panic!("{id} got {other:?}") }
}
fn ev_q(id: &str, args: Vec<(&str, V)>) -> [f64; 4] {
    match ev(id, args) { V::Quat(x) => x, other => panic!("{id} got {other:?}") }
}
fn ev_m(id: &str, args: Vec<(&str, V)>) -> [f64; 16] {
    match ev(id, args) { V::Matrix4(x) => x, other => panic!("{id} got {other:?}") }
}

fn vec3(v: &Value) -> [f64; 3] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap()]
}
fn mat4(v: &Value) -> [f64; 16] {
    let arr: Vec<f64> = v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    col_to_row_major(&arr)
}

fn main() {
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf).unwrap();
    let inp: Value = serde_json::from_str(&buf).unwrap();

    let ma = mat4(&inp["mat_a"]);
    let mb = mat4(&inp["mat_b"]);
    let mp = mat4(&inp["mat_persp"]);
    let v0 = vec3(&inp["vec_0"]);
    let v1 = vec3(&inp["vec_1"]);
    let e0 = vec3(&inp["euler_0"]);
    let e1 = vec3(&inp["euler_1"]);
    let ax = vec3(&inp["axis"]);
    let q_in = [
        inp["quat"][0].as_f64().unwrap(),
        inp["quat"][1].as_f64().unwrap(),
        inp["quat"][2].as_f64().unwrap(),
        inp["quat"][3].as_f64().unwrap(),
    ];

    // 1. Compare (multiple modes)
    let cmp_results = vec![
        ev_b("FunctionNodeCompare", vec![("Data Type", V::Text("FLOAT".into())), ("Operation", V::Text("LESS_EQUAL".into())), ("A", V::Float(1.5)), ("B", V::Float(1.5))]),
        ev_b("FunctionNodeCompare", vec![("Data Type", V::Text("FLOAT".into())), ("Operation", V::Text("EQUAL".into())), ("A", V::Float(1.0)), ("B", V::Float(1.0005)), ("Epsilon", V::Float(0.001))]),
        ev_b("FunctionNodeCompare", vec![("Data Type", V::Text("INT".into())), ("Operation", V::Text("NOT_EQUAL".into())), ("A", V::Int(-3)), ("B", V::Int(4))]),
        ev_b("FunctionNodeCompare", vec![("Data Type", V::Text("VECTOR".into())), ("Mode", V::Text("DOT_PRODUCT".into())), ("Operation", V::Text("GREATER_THAN".into())), ("A", V::Vec3(v0)), ("B", V::Vec3(v1)), ("C", V::Float(0.2))]),
        ev_b("FunctionNodeCompare", vec![("Data Type", V::Text("VECTOR".into())), ("Mode", V::Text("LENGTH".into())), ("Operation", V::Text("LESS_THAN".into())), ("A", V::Vec3(v0)), ("B", V::Vec3(v1))]),
        ev_b("FunctionNodeCompare", vec![("Data Type", V::Text("STRING".into())), ("Operation", V::Text("EQUAL".into())), ("A", V::Text("aether".into())), ("B", V::Text("aether".into()))]),
    ];

    // 2. BooleanMath
    let bool_ops = ["AND", "OR", "NOT", "NAND", "NOR", "XNOR", "XOR", "IMPLY", "NIMPLY"];
    let bool_results: Vec<bool> = bool_ops
        .iter()
        .map(|op| ev_b("FunctionNodeBooleanMath", vec![("Operation", V::Text((*op).into())), ("Boolean", V::Bool(true)), ("Boolean_001", V::Bool(false))]))
        .collect();

    // 3. RandomValue
    let rand_f = ev_f("FunctionNodeRandomValue", vec![("Data Type", V::Text("FLOAT".into())), ("Min", V::Float(-2.5)), ("Max", V::Float(7.5)), ("ID", V::Int(13)), ("Seed", V::Int(42))]);
    let rand_i = ev_i("FunctionNodeRandomValue", vec![("Data Type", V::Text("INT".into())), ("Min", V::Int(-10)), ("Max", V::Int(20)), ("ID", V::Int(7)), ("Seed", V::Int(99))]);
    let rand_b = ev_b("FunctionNodeRandomValue", vec![("Data Type", V::Text("BOOLEAN".into())), ("Probability", V::Float(0.35)), ("ID", V::Int(5)), ("Seed", V::Int(11))]);
    let rand_v = ev_v("FunctionNodeRandomValue", vec![("Data Type", V::Text("FLOAT_VECTOR".into())), ("Min", V::Vec3([-1.0, 0.0, 2.0])), ("Max", V::Vec3([3.0, 5.0, 8.0])), ("ID", V::Int(3)), ("Seed", V::Int(17))]);

    // 4. HashValue
    let hash_i = ev_i("FunctionNodeHashValue", vec![("Data Type", V::Text("INT".into())), ("Value", V::Int(-12345)), ("Seed", V::Int(7))]);
    let hash_f = ev_i("FunctionNodeHashValue", vec![("Data Type", V::Text("FLOAT".into())), ("Value", V::Float(1.25)), ("Seed", V::Int(7))]);
    let hash_s = ev_i("FunctionNodeHashValue", vec![("Data Type", V::Text("STRING".into())), ("Value", V::Text("blender".into())), ("Seed", V::Int(7))]);
    let hash_v = ev_i("FunctionNodeHashValue", vec![("Data Type", V::Text("FLOAT_VECTOR".into())), ("Value", V::Vec3(v0)), ("Seed", V::Int(7))]);

    // 5. IntegerMath
    let int_ops: Vec<(&str, i64, i64, i64)> = vec![
        ("ADD", 17, -5, 0),
        ("SUBTRACT", 17, -5, 0),
        ("MULTIPLY", 17, -5, 0),
        ("MULTIPLY_ADD", 3, -7, 11),
        ("DIVIDE", -17, 5, 0),
        ("DIVIDE_FLOOR", -17, 5, 0),
        ("DIVIDE_CEIL", -17, 5, 0),
        ("DIVIDE_ROUND", -17, 5, 0),
        ("MODULO", -17, 5, 0),
        ("FLOORED_MODULO", -17, 5, 0),
        ("POWER", -3, 5, 0),
        ("GCD", -24, 36, 0),
        ("LCM", 12, -18, 0),
        ("ABSOLUTE", -42, 0, 0),
        ("NEGATE", -42, 0, 0),
        ("SIGN", -42, 0, 0),
        ("MINIMUM", -4, 9, 0),
        ("MAXIMUM", -4, 9, 0),
    ];
    let int_results: Vec<i64> = int_ops
        .iter()
        .map(|&(op, a, b, c)| ev_i("FunctionNodeIntegerMath", vec![("Operation", V::Text(op.into())), ("Value", V::Int(a)), ("Value_001", V::Int(b)), ("Value_002", V::Int(c))]))
        .collect();

    // 6. RotateEuler (OBJECT & LOCAL)
    let rot_e_obj = ev_v("FunctionNodeRotateEuler", vec![("Rotation Type", V::Text("EULER".into())), ("Space", V::Text("OBJECT".into())), ("Rotation", V::Vec3(e0)), ("Rotate By", V::Vec3(e1))]);
    let rot_e_loc = ev_v("FunctionNodeRotateEuler", vec![("Rotation Type", V::Text("EULER".into())), ("Space", V::Text("LOCAL".into())), ("Rotation", V::Vec3(e0)), ("Rotate By", V::Vec3(e1))]);
    let rot_e_aa = ev_v("FunctionNodeRotateEuler", vec![("Rotation Type", V::Text("AXIS_ANGLE".into())), ("Space", V::Text("OBJECT".into())), ("Rotation", V::Vec3(e0)), ("Axis", V::Vec3(ax)), ("Angle", V::Float(0.9))]);

    // 7-11. Rotation nodes
    let q_from_q = ev_q("FunctionNodeQuaternionToRotation", vec![("W", V::Float(q_in[0])), ("X", V::Float(q_in[1])), ("Y", V::Float(q_in[2])), ("Z", V::Float(q_in[3]))]);
    let q_from_e = ev_q("FunctionNodeEulerToRotation", vec![("Euler", V::Vec3(e0))]);
    let q_from_aa = ev_q("FunctionNodeAxisAngleToRotation", vec![("Axis", V::Vec3(ax)), ("Angle", V::Float(1.15))]);
    let rot_vec = ev_v("FunctionNodeRotateVector", vec![("Vector", V::Vec3(v0)), ("Rotation", V::Quat(q_from_aa))]);
    let align_q = ev_q("FunctionNodeAlignRotationToVector", vec![("Axis", V::Text("Z".into())), ("Pivot Axis", V::Text("AUTO".into())), ("Rotation", V::Quat(q_from_e)), ("Vector", V::Vec3(v1)), ("Factor", V::Float(0.65))]);

    // 12-18. Matrix nodes
    let m_mul = ev_m("FunctionNodeMatrixMultiply", vec![("Matrix", V::Matrix4(ma)), ("Matrix_001", V::Matrix4(mb))]);
    let m_inv = ev_m("FunctionNodeInvertMatrix", vec![("Matrix", V::Matrix4(ma)), ("Output", V::Text("Matrix".into()))]);
    let m_inv_ok = ev_b("FunctionNodeInvertMatrix", vec![("Matrix", V::Matrix4(ma)), ("Output", V::Text("Invertible".into()))]);
    let m_tp = ev_m("FunctionNodeTransposeMatrix", vec![("Matrix", V::Matrix4(ma))]);
    let m_det = ev_f("FunctionNodeMatrixDeterminant", vec![("Matrix", V::Matrix4(ma))]);
    let tf_pt = ev_v("FunctionNodeTransformPoint", vec![("Transform", V::Matrix4(ma)), ("Vector", V::Vec3(v0))]);
    let tf_dir = ev_v("FunctionNodeTransformDirection", vec![("Transform", V::Matrix4(ma)), ("Direction", V::Vec3(v0))]);
    let proj_pt = ev_v("FunctionNodeProjectPoint", vec![("Transform", V::Matrix4(mp)), ("Vector", V::Vec3(v0))]);

    // 19-23. Geometry utilities
    let pts_arr: Vec<[f64; 3]> = inp["geom_verts"].as_array().unwrap().iter().map(vec3).collect();
    let vals: Vec<f32> = inp["geom_vals"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
    let gids: Vec<i32> = inp["geom_gids"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap() as i32).collect();
    let mut gm = Mesh::new(
        "Geom",
        pts_arr.clone(),
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    gm.edges = vec![[0, 1], [1, 2], [2, 3], [3, 0]];
    gm.custom_attributes.push(CustomAttribute { name: "val".into(), domain: "POINT".into(), values: A::Float(vals) });

    let sample_vals: Vec<f64> = [2, 0, 5, -1, 9]
        .iter()
        .map(|&j| ev_f("GeometryNodeSampleIndex", vec![("Geometry", V::Geometry(gm.clone())), ("Domain", V::Text("POINT".into())), ("Value", V::Text("val".into())), ("Index", V::Int(j)), ("Clamp", V::Bool(true))]))
        .collect();
    let field_at: Vec<f64> = (0..pts_arr.len())
        .map(|i| ev_f("GeometryNodeFieldAtIndex", vec![("Geometry", V::Geometry(gm.clone())), ("Domain", V::Text("POINT".into())), ("Value", V::Text("val".into())), ("Index", V::Int((pts_arr.len() - 1 - i) as i64)), ("Context Domain", V::Text("POINT".into())), ("Context Index", V::Int(i as i64))]))
        .collect();
    let pos32: Vec<[f32; 3]> = pts_arr.iter().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    let (ion_idx, ion_has) = w272_func::index_of_nearest(&pos32, &gids).unwrap();
    let g2i = ev("GeometryNodeGeometryToInstance", vec![("Geometry", V::Geometry(gm.clone())), ("Geometry_001", V::Geometry(gm.clone()))]);
    let inst_cnt = w272_func::attribute_domain_size(&g2i, "INSTANCE", "Instance Count").unwrap();
    let dom_pt = w272_func::attribute_domain_size(&V::Geometry(gm.clone()), "MESH", "Point Count").unwrap();
    let dom_ed = w272_func::attribute_domain_size(&V::Geometry(gm.clone()), "MESH", "Edge Count").unwrap();
    let dom_fa = w272_func::attribute_domain_size(&V::Geometry(gm.clone()), "MESH", "Face Count").unwrap();
    let dom_co = w272_func::attribute_domain_size(&V::Geometry(gm.clone()), "MESH", "Face Corner Count").unwrap();

    let out = json!({
        "compare": cmp_results,
        "boolean_math": bool_results,
        "random_float": rand_f,
        "random_int": rand_i,
        "random_bool": rand_b,
        "random_vec": rand_v,
        "hash_int": hash_i,
        "hash_float": hash_f,
        "hash_string": hash_s,
        "hash_vec": hash_v,
        "integer_math": int_results,
        "rotate_euler_obj": rot_e_obj,
        "rotate_euler_loc": rot_e_loc,
        "rotate_euler_aa": rot_e_aa,
        "quat_to_rot": q_from_q,
        "euler_to_rot": q_from_e,
        "axis_angle_to_rot": q_from_aa,
        "rotate_vector": rot_vec,
        "align_rot_to_vec": align_q,
        "matrix_mul": m_mul,
        "matrix_inv": m_inv,
        "matrix_inv_ok": m_inv_ok,
        "matrix_transpose": m_tp,
        "matrix_det": m_det,
        "transform_point": tf_pt,
        "transform_direction": tf_dir,
        "project_point": proj_pt,
        "sample_index_clamped": sample_vals,
        "field_at_index": field_at,
        "index_of_nearest_idx": ion_idx,
        "index_of_nearest_has": ion_has,
        "geometry_to_instance_count": inst_cnt,
        "domain_sizes": [dom_pt, dom_ed, dom_fa, dom_co],
    });
    println!("{}", serde_json::to_string(&out).unwrap());
}

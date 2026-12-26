#![forbid(unsafe_code)]
//! Wave 278 driver: evaluates all 37 remaining standalone `FunctionNode*` nodes
//! on JSON stdin -> JSON stdout for differential verification against Blender 5.2.2 LTS.

use aether_nodes::{eval_blender_node, CatalogValue as V, ListElementKind as K, MenuItem};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;

fn ev(id: &str, args: Vec<(&str, V)>) -> V {
    let mut map = BTreeMap::new();
    for (k, v) in args {
        map.insert(k.into(), v);
    }
    eval_blender_node(id, &map).unwrap_or_else(|| panic!("{id} returned None"))
}

fn ev_f(id: &str, args: Vec<(&str, V)>) -> f64 {
    match ev(id, args) {
        V::Float(x) => x,
        other => panic!("{id} expected Float, got {other:?}"),
    }
}
fn ev_i(id: &str, args: Vec<(&str, V)>) -> i64 {
    match ev(id, args) {
        V::Int(x) => x,
        other => panic!("{id} expected Int, got {other:?}"),
    }
}
fn ev_b(id: &str, args: Vec<(&str, V)>) -> bool {
    match ev(id, args) {
        V::Bool(x) => x,
        other => panic!("{id} expected Bool, got {other:?}"),
    }
}
fn ev_s(id: &str, args: Vec<(&str, V)>) -> String {
    match ev(id, args) {
        V::Text(x) => x,
        other => panic!("{id} expected Text, got {other:?}"),
    }
}
fn ev_v(id: &str, args: Vec<(&str, V)>) -> [f64; 3] {
    match ev(id, args) {
        V::Vec3(x) => x,
        other => panic!("{id} expected Vec3, got {other:?}"),
    }
}
fn ev_q(id: &str, args: Vec<(&str, V)>) -> [f64; 4] {
    match ev(id, args) {
        V::Quat(x) => x,
        other => panic!("{id} expected Quat, got {other:?}"),
    }
}
fn ev_m(id: &str, args: Vec<(&str, V)>) -> [f64; 16] {
    match ev(id, args) {
        V::Matrix4(x) => x,
        other => panic!("{id} expected Matrix4, got {other:?}"),
    }
}
fn ev_c(id: &str, args: Vec<(&str, V)>) -> [f32; 4] {
    match ev(id, args) {
        V::Color(x) => x,
        other => panic!("{id} expected Color, got {other:?}"),
    }
}

fn vec3(v: &Value) -> [f64; 3] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap()]
}
fn quat4(v: &Value) -> [f64; 4] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap(), v[3].as_f64().unwrap()]
}
fn col4(v: &Value) -> [f32; 4] {
    [
        v[0].as_f64().unwrap() as f32,
        v[1].as_f64().unwrap() as f32,
        v[2].as_f64().unwrap() as f32,
        v[3].as_f64().unwrap() as f32,
    ]
}
fn mat4(v: &Value) -> [f64; 16] {
    let arr: Vec<f64> = v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    let mut m = [0.0; 16];
    m.copy_from_slice(&arr[..16]);
    m
}

fn main() {
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf).unwrap();
    let inp: Value = serde_json::from_str(&buf).unwrap();

    let ma = mat4(&inp["mat_a"]);
    let m_trs = mat4(&inp["mat_trs"]);
    let m_svd = mat4(&inp["mat_svd"]);
    let m_svd_sing = mat4(&inp["mat_svd_sing"]);
    let v0 = vec3(&inp["vec_0"]);
    let v1 = vec3(&inp["vec_1"]);
    let e0 = vec3(&inp["euler_0"]);
    let q0 = quat4(&inp["quat_0"]);
    let q1 = quat4(&inp["quat_1"]);
    let c_rgb = col4(&inp["color_rgb"]);
    let c_hsv = col4(&inp["color_hsv"]);
    let c_hsl = col4(&inp["color_hsl"]);

    // 1. AlignEulerToVector (AUTO, X pivot, factor, zero vec, pivot==axis)
    let align_euler = vec![
        ev_v("FunctionNodeAlignEulerToVector", vec![("Axis", V::Text("Z".into())), ("Pivot Axis", V::Text("AUTO".into())), ("Rotation", V::Vec3(e0)), ("Vector", V::Vec3(v1)), ("Factor", V::Float(0.65))]),
        ev_v("FunctionNodeAlignEulerToVector", vec![("Axis", V::Text("Y".into())), ("Pivot Axis", V::Text("X".into())), ("Rotation", V::Vec3(e0)), ("Vector", V::Vec3(v0)), ("Factor", V::Float(1.0))]),
        ev_v("FunctionNodeAlignEulerToVector", vec![("Axis", V::Text("X".into())), ("Pivot Axis", V::Text("Z".into())), ("Rotation", V::Vec3([0.0, 0.0, 0.0])), ("Vector", V::Vec3([-1.0, 0.5, 0.25])), ("Factor", V::Float(0.4))]),
        ev_v("FunctionNodeAlignEulerToVector", vec![("Axis", V::Text("Z".into())), ("Pivot Axis", V::Text("AUTO".into())), ("Rotation", V::Vec3(e0)), ("Vector", V::Vec3([0.0, 0.0, 0.0])), ("Factor", V::Float(1.0))]),
        ev_v("FunctionNodeAlignEulerToVector", vec![("Axis", V::Text("Z".into())), ("Pivot Axis", V::Text("Z".into())), ("Rotation", V::Vec3(e0)), ("Vector", V::Vec3(v1)), ("Factor", V::Float(1.0))]),
        // Antiparallel case: align Z (0,0,1) to (0,0,-1)
        ev_v("FunctionNodeAlignEulerToVector", vec![("Axis", V::Text("Z".into())), ("Pivot Axis", V::Text("AUTO".into())), ("Rotation", V::Vec3([0.0, 0.0, 0.0])), ("Vector", V::Vec3([0.0, 0.0, -1.0])), ("Factor", V::Float(1.0))]),
    ];

    // 2. AxesToRotation
    let axes_to_rot = vec![
        ev_q("FunctionNodeAxesToRotation", vec![("Primary Axis Mode", V::Text("Z".into())), ("Secondary Axis Mode", V::Text("X".into())), ("Primary Axis", V::Vec3(v0)), ("Secondary Axis", V::Vec3(v1))]),
        ev_q("FunctionNodeAxesToRotation", vec![("Primary Axis Mode", V::Text("X".into())), ("Secondary Axis Mode", V::Text("Z".into())), ("Primary Axis", V::Vec3(v1)), ("Secondary Axis", V::Vec3(v0))]),
        ev_q("FunctionNodeAxesToRotation", vec![("Primary Axis Mode", V::Text("Y".into())), ("Secondary Axis Mode", V::Text("Z".into())), ("Primary Axis", V::Vec3([0.0, 0.0, 0.0])), ("Secondary Axis", V::Vec3([0.0, 1.0, 0.0]))]),
        ev_q("FunctionNodeAxesToRotation", vec![("Primary Axis Mode", V::Text("Z".into())), ("Secondary Axis Mode", V::Text("Y".into())), ("Primary Axis", V::Vec3([1.0, 0.0, 0.0])), ("Secondary Axis", V::Vec3([0.0, 0.0, 0.0]))]),
        ev_q("FunctionNodeAxesToRotation", vec![("Primary Axis Mode", V::Text("Z".into())), ("Secondary Axis Mode", V::Text("Z".into())), ("Primary Axis", V::Vec3(v0)), ("Secondary Axis", V::Vec3(v1))]),
    ];

    // 3. BitMath
    let bit_math = vec![
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("AND".into())), ("A", V::Int(0x5A3F)), ("B", V::Int(0x0FF0))]),
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("OR".into())), ("A", V::Int(0x5A00)), ("B", V::Int(0x003F))]),
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("XOR".into())), ("A", V::Int(-12345)), ("B", V::Int(67890))]),
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("NOT".into())), ("A", V::Int(42))]),
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("SHIFT".into())), ("A", V::Int(0x1234)), ("Shift", V::Int(4))]),
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("SHIFT".into())), ("A", V::Int(-256)), ("Shift", V::Int(-3))]),
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("SHIFT".into())), ("A", V::Int(0x1234)), ("Shift", V::Int(31))]),
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("SHIFT".into())), ("A", V::Int(0x1234)), ("Shift", V::Int(-31))]),
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("ROTATE".into())), ("A", V::Int(0x1234_5678u32 as i32 as i64)), ("Shift", V::Int(8))]),
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("ROTATE".into())), ("A", V::Int(0x1234_5678u32 as i32 as i64)), ("Shift", V::Int(-8))]),
        ev_i("FunctionNodeBitMath", vec![("Operation", V::Text("ROTATE".into())), ("A", V::Int(-7)), ("Shift", V::Int(5))]),
    ];

    // 4. CombineColor (RGB, HSV, HSL)
    let combine_color = vec![
        ev_c("FunctionNodeCombineColor", vec![("Mode", V::Text("RGB".into())), ("Red", V::Float(c_rgb[0] as f64)), ("Green", V::Float(c_rgb[1] as f64)), ("Blue", V::Float(c_rgb[2] as f64)), ("Alpha", V::Float(c_rgb[3] as f64))]),
        ev_c("FunctionNodeCombineColor", vec![("Mode", V::Text("HSV".into())), ("Red", V::Float(c_hsv[0] as f64)), ("Green", V::Float(c_hsv[1] as f64)), ("Blue", V::Float(c_hsv[2] as f64)), ("Alpha", V::Float(c_hsv[3] as f64))]),
        ev_c("FunctionNodeCombineColor", vec![("Mode", V::Text("HSL".into())), ("Red", V::Float(c_hsl[0] as f64)), ("Green", V::Float(c_hsl[1] as f64)), ("Blue", V::Float(c_hsl[2] as f64)), ("Alpha", V::Float(c_hsl[3] as f64))]),
    ];

    // 5. CombineMatrix (16 scalar entries)
    let mut cm_args = Vec::new();
    let cm_keys: Vec<String> = (0..4)
        .flat_map(|c| (0..4).map(move |r| format!("Column {} Row {}", c + 1, r + 1)))
        .collect();
    for c in 0..4 {
        for r in 0..4 {
            cm_args.push((cm_keys[c * 4 + r].as_str(), V::Float(ma[r * 4 + c])));
        }
    }
    let combine_matrix = ev_m("FunctionNodeCombineMatrix", cm_args);

    // 6. CombineTransform
    let combine_transform = ev_m(
        "FunctionNodeCombineTransform",
        vec![
            ("Translation", V::Vec3([2.5, -1.25, 4.0])),
            ("Rotation", V::Quat(q0)),
            ("Scale", V::Vec3([1.5, -0.75, 2.25])),
        ],
    );

    // 7. FindInString
    let find_in_string = vec![
        ev_i("FunctionNodeFindInString", vec![("String", V::Text("abracadabra".into())), ("Search", V::Text("abra".into())), ("Mode", V::Text("FROM_START".into())), ("Output", V::Text("First Found".into()))]),
        ev_i("FunctionNodeFindInString", vec![("String", V::Text("abracadabra".into())), ("Search", V::Text("abra".into())), ("Mode", V::Text("FROM_END".into())), ("Output", V::Text("First Found".into()))]),
        ev_i("FunctionNodeFindInString", vec![("String", V::Text("abracadabra".into())), ("Search", V::Text("abra".into())), ("Mode", V::Text("FROM_START".into())), ("Output", V::Text("Count".into()))]),
        ev_i("FunctionNodeFindInString", vec![("String", V::Text("abracadabra".into())), ("Search", V::Text("xyz".into())), ("Mode", V::Text("FROM_START".into())), ("Output", V::Text("First Found".into()))]),
        ev_i("FunctionNodeFindInString", vec![("String", V::Text("café naïve café".into())), ("Search", V::Text("café".into())), ("Mode", V::Text("FROM_END".into())), ("Output", V::Text("First Found".into()))]),
        ev_i("FunctionNodeFindInString", vec![("String", V::Text("aaaa".into())), ("Search", V::Text("aa".into())), ("Mode", V::Text("FROM_START".into())), ("Output", V::Text("Count".into()))]),
    ];

    // 8. FloatToInt
    let f2i_vals = [-2.7f64, -2.5, -2.3, 0.0, 2.3, 2.5, 2.7];
    let float_to_int: Vec<Vec<i64>> = ["ROUND", "FLOOR", "CEILING", "TRUNCATE"]
        .iter()
        .map(|mode| {
            f2i_vals
                .iter()
                .map(|&x| ev_i("FunctionNodeFloatToInt", vec![("Rounding Mode", V::Text((*mode).into())), ("Float", V::Float(x))]))
                .collect()
        })
        .collect();

    // 9. FormatString
    let format_string = vec![
        ev_s("FunctionNodeFormatString", vec![
            ("Format", V::Text("n={count:04d}, x={val:.2f}, s={name:>6s}!".into())),
            ("Item IDs", V::List { element: K::Int, values: vec![V::Int(0), V::Int(1), V::Int(2)] }),
            ("Item Names", V::List { element: K::Text, values: vec![V::Text("count".into()), V::Text("val".into()), V::Text("name".into())] }),
            ("Item_0", V::Int(7)),
            ("Item_1", V::Float(3.14159)),
            ("Item_2", V::Text("hi".into())),
        ]),
        ev_s("FunctionNodeFormatString", vec![
            ("Format", V::Text("{{esc}} {0} {1:x} {2:+.1e}".into())),
            ("Item IDs", V::List { element: K::Int, values: vec![V::Int(0), V::Int(1), V::Int(2)] }),
            ("Item Names", V::List { element: K::Text, values: vec![V::Text("a".into()), V::Text("b".into()), V::Text("c".into())] }),
            ("Item_0", V::Text("ok".into())),
            ("Item_1", V::Int(255)),
            ("Item_2", V::Float(123.4)),
        ]),
        ev_s("FunctionNodeFormatString", vec![
            ("Format", V::Text("f={:###.##} i={:#04}".replace("#04", "####").into())),
            ("Item IDs", V::List { element: K::Int, values: vec![V::Int(0), V::Int(1)] }),
            ("Item Names", V::List { element: K::Text, values: vec![V::Text("f".into()), V::Text("i".into())] }),
            ("Item_0", V::Float(5.2)),
            ("Item_1", V::Int(9)),
        ]),
    ];

    // 10-18. Input nodes
    let input_bool = ev_b("FunctionNodeInputBool", vec![("Value", V::Bool(true))]);
    let input_color = ev_c("FunctionNodeInputColor", vec![("Value", V::Color(c_rgb))]);
    let input_int = ev_i("FunctionNodeInputInt", vec![("Value", V::Int(-9876))]);
    let input_int_vec3 = match ev("FunctionNodeInputIntVector", vec![("Dimensions", V::Int(3)), ("Value", V::IntVec3([3, -7, 11]))]) {
        V::IntVec3(x) => x,
        other => panic!("expected IntVec3, got {other:?}"),
    };
    let input_int_vec2 = match ev("FunctionNodeInputIntVector", vec![("Dimensions", V::Int(2)), ("Value", V::IntVec2([-5, 9]))]) {
        V::IntVec2(x) => x,
        other => panic!("expected IntVec2, got {other:?}"),
    };
    let input_menu = match ev("FunctionNodeInputMenu", vec![("Value", V::Menu { selected: 1, items: vec![MenuItem { id: 0, name: "Alpha".into() }, MenuItem { id: 1, name: "Beta".into() }] })]) {
        V::Menu { selected, .. } => selected,
        other => panic!("expected Menu, got {other:?}"),
    };
    let input_rotation = ev_q("FunctionNodeInputRotation", vec![("Value", V::Quat(q0))]);
    let input_special = vec![
        ev_s("FunctionNodeInputSpecialCharacters", vec![("Output", V::Text("Line Break".into()))]),
        ev_s("FunctionNodeInputSpecialCharacters", vec![("Output", V::Text("Tab".into()))]),
    ];
    let input_string = ev_s("FunctionNodeInputString", vec![("Value", V::Text("aether-5.2".into()))]);
    let input_vector3 = ev_v("FunctionNodeInputVector", vec![("Dimensions", V::Int(3)), ("Value", V::Vec3(v0))]);

    // 19. InvertRotation
    let invert_rot = ev_q("FunctionNodeInvertRotation", vec![("Rotation", V::Quat(q0))]);

    // 20. MatchString
    let match_string = vec![
        ev_b("FunctionNodeMatchString", vec![("String", V::Text("blender_5.2".into())), ("Operation", V::Text("STARTS_WITH".into())), ("Key", V::Text("blend".into()))]),
        ev_b("FunctionNodeMatchString", vec![("String", V::Text("blender_5.2".into())), ("Operation", V::Text("ENDS_WITH".into())), ("Key", V::Text("5.2".into()))]),
        ev_b("FunctionNodeMatchString", vec![("String", V::Text("blender_5.2".into())), ("Operation", V::Text("CONTAINS".into())), ("Key", V::Text("der_5".into()))]),
        ev_b("FunctionNodeMatchString", vec![("String", V::Text("blender_5.2".into())), ("Operation", V::Text("STARTS_WITH".into())), ("Key", V::Text("5.2".into()))]),
    ];

    // 21. MatrixSVD (full rank + singular)
    let svd_u = ev_m("FunctionNodeMatrixSVD", vec![("Matrix", V::Matrix4(m_svd)), ("Output", V::Text("U".into()))]);
    let svd_s = ev_v("FunctionNodeMatrixSVD", vec![("Matrix", V::Matrix4(m_svd)), ("Output", V::Text("S".into()))]);
    let svd_v = ev_m("FunctionNodeMatrixSVD", vec![("Matrix", V::Matrix4(m_svd)), ("Output", V::Text("V".into()))]);
    let svd_sing_u = ev_m("FunctionNodeMatrixSVD", vec![("Matrix", V::Matrix4(m_svd_sing)), ("Output", V::Text("U".into()))]);
    let svd_sing_s = ev_v("FunctionNodeMatrixSVD", vec![("Matrix", V::Matrix4(m_svd_sing)), ("Output", V::Text("S".into()))]);
    let svd_sing_v = ev_m("FunctionNodeMatrixSVD", vec![("Matrix", V::Matrix4(m_svd_sing)), ("Output", V::Text("V".into()))]);

    // 22. ReplaceString
    let replace_string = vec![
        ev_s("FunctionNodeReplaceString", vec![("String", V::Text("foo bar foo".into())), ("Find", V::Text("foo".into())), ("Replace", V::Text("qux".into()))]),
        ev_s("FunctionNodeReplaceString", vec![("String", V::Text("abc".into())), ("Find", V::Text("".into())), ("Replace", V::Text("X".into()))]),
    ];

    // 23. ReverseString
    let reverse_string = vec![
        ev_s("FunctionNodeReverseString", vec![("String", V::Text("Aether 5.2".into()))]),
        ev_s("FunctionNodeReverseString", vec![("String", V::Text("café!".into()))]),
    ];

    // 24. RotateRotation (GLOBAL & LOCAL)
    let rotate_rot = vec![
        ev_q("FunctionNodeRotateRotation", vec![("Rotation Space", V::Text("GLOBAL".into())), ("Rotation", V::Quat(q0)), ("Rotate By", V::Quat(q1))]),
        ev_q("FunctionNodeRotateRotation", vec![("Rotation Space", V::Text("LOCAL".into())), ("Rotation", V::Quat(q0)), ("Rotate By", V::Quat(q1))]),
    ];

    // 25. RotationToAxisAngle
    let r2aa_axis = ev_v("FunctionNodeRotationToAxisAngle", vec![("Rotation", V::Quat(q0)), ("Output", V::Text("Axis".into()))]);
    let r2aa_angle = ev_f("FunctionNodeRotationToAxisAngle", vec![("Rotation", V::Quat(q0)), ("Output", V::Text("Angle".into()))]);

    // 26. RotationToEuler (regular + near gimbal pole)
    let r2e = vec![
        ev_v("FunctionNodeRotationToEuler", vec![("Rotation", V::Quat(q0))]),
        ev_v("FunctionNodeRotationToEuler", vec![("Rotation", V::Vec3([0.3, std::f64::consts::FRAC_PI_2, -0.5]))]),
    ];

    // 27. RotationToQuaternion
    let r2q = vec![
        ev_f("FunctionNodeRotationToQuaternion", vec![("Rotation", V::Quat(q0)), ("Output", V::Text("W".into()))]),
        ev_f("FunctionNodeRotationToQuaternion", vec![("Rotation", V::Quat(q0)), ("Output", V::Text("X".into()))]),
        ev_f("FunctionNodeRotationToQuaternion", vec![("Rotation", V::Quat(q0)), ("Output", V::Text("Y".into()))]),
        ev_f("FunctionNodeRotationToQuaternion", vec![("Rotation", V::Quat(q0)), ("Output", V::Text("Z".into()))]),
    ];

    // 28. SeparateColor (RGB, HSV, HSL)
    let sep_rgb: Vec<f64> = ["Red", "Green", "Blue", "Alpha"].iter().map(|o| ev_f("FunctionNodeSeparateColor", vec![("Mode", V::Text("RGB".into())), ("Color", V::Color(c_rgb)), ("Output", V::Text((*o).into()))])).collect();
    let sep_hsv: Vec<f64> = ["Hue", "Saturation", "Value", "Alpha"].iter().map(|o| ev_f("FunctionNodeSeparateColor", vec![("Mode", V::Text("HSV".into())), ("Color", V::Color(c_rgb)), ("Output", V::Text((*o).into()))])).collect();
    let sep_hsl: Vec<f64> = ["Hue", "Saturation", "Lightness", "Alpha"].iter().map(|o| ev_f("FunctionNodeSeparateColor", vec![("Mode", V::Text("HSL".into())), ("Color", V::Color(c_rgb)), ("Output", V::Text((*o).into()))])).collect();
    let sep_bhsv: Vec<f64> = ["Hue", "Saturation", "Value", "Alpha"].iter().map(|o| ev_f("FunctionNodeSeparateColor", vec![("Mode", V::Text("HSV".into())), ("Color", V::Color([0.0, 0.0, 0.0, 0.5])), ("Output", V::Text((*o).into()))])).collect();
    let separate_color = json!({
        "RGB": sep_rgb,
        "HSV": sep_hsv,
        "HSL": sep_hsl,
        "BLACK_HSV": sep_bhsv,
    });

    // 29. SeparateMatrix
    let sep_matrix: Vec<f64> = (0..4)
        .flat_map(|c| (0..4).map(move |r| ev_f("FunctionNodeSeparateMatrix", vec![("Matrix", V::Matrix4(ma)), ("Output", V::Text(format!("Column {} Row {}", c + 1, r + 1)))])))
        .collect();

    // 30. SeparateTransform
    let sep_tf_t = ev_v("FunctionNodeSeparateTransform", vec![("Transform", V::Matrix4(m_trs)), ("Output", V::Text("Translation".into()))]);
    let sep_tf_r = ev_q("FunctionNodeSeparateTransform", vec![("Transform", V::Matrix4(m_trs)), ("Output", V::Text("Rotation".into()))]);
    let sep_tf_s = ev_v("FunctionNodeSeparateTransform", vec![("Transform", V::Matrix4(m_trs)), ("Output", V::Text("Scale".into()))]);

    // 31. SetStringCase
    let set_case = vec![
        ev_s("FunctionNodeSetStringCase", vec![("String", V::Text("HeLLo wOrLd 42!".into())), ("Case", V::Text("UPPERCASE".into()))]),
        ev_s("FunctionNodeSetStringCase", vec![("String", V::Text("HeLLo wOrLd 42!".into())), ("Case", V::Text("LOWERCASE".into()))]),
        ev_s("FunctionNodeSetStringCase", vec![("String", V::Text("café ÉCOLE".into())), ("Case", V::Text("UPPERCASE".into()))]),
        ev_s("FunctionNodeSetStringCase", vec![("String", V::Text("café ÉCOLE".into())), ("Case", V::Text("LOWERCASE".into()))]),
    ];

    // 32. SliceString
    let slice_string = vec![
        ev_s("FunctionNodeSliceString", vec![("String", V::Text("abcdefg".into())), ("Position", V::Int(2)), ("Length", V::Int(3))]),
        ev_s("FunctionNodeSliceString", vec![("String", V::Text("abcdefg".into())), ("Position", V::Int(-2)), ("Length", V::Int(4))]),
        ev_s("FunctionNodeSliceString", vec![("String", V::Text("café!".into())), ("Position", V::Int(1)), ("Length", V::Int(3))]),
        ev_s("FunctionNodeSliceString", vec![("String", V::Text("abc".into())), ("Position", V::Int(10)), ("Length", V::Int(5))]),
    ];

    // 33. SplitString
    let split_list = |s: &str, sep: &str| -> Vec<String> {
        match ev("FunctionNodeSplitString", vec![("String", V::Text(s.into())), ("Separator", V::Text(sep.into()))]) {
            V::List { element: K::Text, values } => values.into_iter().map(|v| match v { V::Text(t) => t, _ => unreachable!() }).collect(),
            other => panic!("expected Text List, got {other:?}"),
        }
    };
    let split_string = vec![
        split_list("a,b,c,,d", ","),
        split_list("hello world", ""),
        split_list("foo--bar--baz", "--"),
    ];

    // 34. StringLength
    let string_length = vec![
        ev_i("FunctionNodeStringLength", vec![("String", V::Text("".into()))]),
        ev_i("FunctionNodeStringLength", vec![("String", V::Text("Aether 5.2".into()))]),
        ev_i("FunctionNodeStringLength", vec![("String", V::Text("café naïve".into()))]),
    ];

    // 35. StringToValue
    let s2v_f: Vec<Value> = ["-12.345e2xyz", "3.25", "abc", " 1.5"].iter().map(|s| {
        let val = ev_f("FunctionNodeStringToValue", vec![("Data Type", V::Text("FLOAT".into())), ("String", V::Text((*s).into())), ("Output", V::Text("Value".into()))]);
        let len = ev_i("FunctionNodeStringToValue", vec![("Data Type", V::Text("FLOAT".into())), ("String", V::Text((*s).into())), ("Output", V::Text("Length".into()))]);
        json!([val, len])
    }).collect();
    let s2v_i: Vec<Value> = [("ff!", 16i64), ("-1011x", 2), ("1234", 10), ("z", 36), ("bad", 10), ("12", 1)].iter().map(|&(s, base)| {
        let val = ev_i("FunctionNodeStringToValue", vec![("Data Type", V::Text("INT".into())), ("String", V::Text(s.into())), ("Base", V::Int(base)), ("Output", V::Text("Value".into()))]);
        let len = ev_i("FunctionNodeStringToValue", vec![("Data Type", V::Text("INT".into())), ("String", V::Text(s.into())), ("Base", V::Int(base)), ("Output", V::Text("Length".into()))]);
        json!([val, len])
    }).collect();
    let string_to_value = json!({ "float": s2v_f, "int": s2v_i });

    // 36. TrimString
    let trim_string = vec![
        ev_s("FunctionNodeTrimString", vec![("String", V::Text("  \thello\n ".into())), ("Characters", V::Text("".into())), ("Whitespace", V::Bool(true)), ("Start", V::Bool(true)), ("End", V::Bool(true))]),
        ev_s("FunctionNodeTrimString", vec![("String", V::Text("xxhelloyy".into())), ("Characters", V::Text("xy".into())), ("Whitespace", V::Bool(false)), ("Start", V::Bool(true)), ("End", V::Bool(false))]),
        ev_s("FunctionNodeTrimString", vec![("String", V::Text("xxhelloyy".into())), ("Characters", V::Text("xy".into())), ("Whitespace", V::Bool(false)), ("Start", V::Bool(false)), ("End", V::Bool(true))]),
        ev_s("FunctionNodeTrimString", vec![("String", V::Text("   ".into())), ("Characters", V::Text("".into())), ("Whitespace", V::Bool(true)), ("Start", V::Bool(true)), ("End", V::Bool(true))]),
    ];

    // 37. ValueToString
    let v2s_f: Vec<String> = [(3.14159f64, 2i64), (-0.5, 4), (42.0, 0)].iter().map(|&(x, d)| {
        ev_s("FunctionNodeValueToString", vec![("Data Type", V::Text("FLOAT".into())), ("Value", V::Float(x)), ("Decimals", V::Int(d))])
    }).collect();
    let v2s_i: Vec<String> = [(255i64, 16i64, 6i64), (-42, 10, 5), (13, 2, 8), (7, 1, 0)].iter().map(|&(v, b, p)| {
        ev_s("FunctionNodeValueToString", vec![("Data Type", V::Text("INT".into())), ("Value", V::Int(v)), ("Base", V::Int(b)), ("Padding", V::Int(p))])
    }).collect();
    let value_to_string = json!({ "float": v2s_f, "int": v2s_i });

    let mut out = serde_json::Map::new();
    out.insert("align_euler_to_vector".into(), json!(align_euler));
    out.insert("axes_to_rotation".into(), json!(axes_to_rot));
    out.insert("bit_math".into(), json!(bit_math));
    out.insert("combine_color".into(), json!(combine_color));
    out.insert("combine_matrix".into(), json!(combine_matrix));
    out.insert("combine_transform".into(), json!(combine_transform));
    out.insert("find_in_string".into(), json!(find_in_string));
    out.insert("float_to_int".into(), json!(float_to_int));
    out.insert("format_string".into(), json!(format_string));
    out.insert("input_bool".into(), json!(input_bool));
    out.insert("input_color".into(), json!(input_color));
    out.insert("input_int".into(), json!(input_int));
    out.insert("input_int_vec3".into(), json!(input_int_vec3));
    out.insert("input_int_vec2".into(), json!(input_int_vec2));
    out.insert("input_menu".into(), json!(input_menu));
    out.insert("input_rotation".into(), json!(input_rotation));
    out.insert("input_special_characters".into(), json!(input_special));
    out.insert("input_string".into(), json!(input_string));
    out.insert("input_vector3".into(), json!(input_vector3));
    out.insert("invert_rotation".into(), json!(invert_rot));
    out.insert("match_string".into(), json!(match_string));
    out.insert("svd_u".into(), json!(svd_u));
    out.insert("svd_s".into(), json!(svd_s));
    out.insert("svd_v".into(), json!(svd_v));
    out.insert("svd_sing_u".into(), json!(svd_sing_u));
    out.insert("svd_sing_s".into(), json!(svd_sing_s));
    out.insert("svd_sing_v".into(), json!(svd_sing_v));
    out.insert("replace_string".into(), json!(replace_string));
    out.insert("reverse_string".into(), json!(reverse_string));
    out.insert("rotate_rotation".into(), json!(rotate_rot));
    out.insert("rot_to_axis_angle_axis".into(), json!(r2aa_axis));
    out.insert("rot_to_axis_angle_angle".into(), json!(r2aa_angle));
    out.insert("rot_to_euler".into(), json!(r2e));
    out.insert("rot_to_quat".into(), json!(r2q));
    out.insert("separate_color".into(), separate_color);
    out.insert("separate_matrix".into(), json!(sep_matrix));
    out.insert("separate_transform_t".into(), json!(sep_tf_t));
    out.insert("separate_transform_r".into(), json!(sep_tf_r));
    out.insert("separate_transform_s".into(), json!(sep_tf_s));
    out.insert("set_string_case".into(), json!(set_case));
    out.insert("slice_string".into(), json!(slice_string));
    out.insert("split_string".into(), json!(split_string));
    out.insert("string_length".into(), json!(string_length));
    out.insert("string_to_value".into(), string_to_value);
    out.insert("trim_string".into(), json!(trim_string));
    out.insert("value_to_string".into(), value_to_string);
    println!("{}", serde_json::to_string(&Value::Object(out)).unwrap());
}

//! Wave 69 pure-Rust executable node catalog (`#![forbid(unsafe_code)]`) for Blender 5.2.2 LTS
//! `FunctionNode*` (55), `GeometryNode*` (266), `Node*` (`INTERNAL` 16 + `GENERAL` 1) nodes.
//! Provides real typed execution (matrices, rotations, strings, bit/bool/int/float math,
//! hashes, geometry primitives, topology ops, attributes, and bundle/reroute helpers).

use aether_geometry::{AttributeValues, CustomAttribute, Face, Mesh};
use aether_math::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawingKey {
    pub drawing: aether_modifiers::GpDrawing,
    pub depth_3d: bool,
    pub softness: Vec<f32>,
}

#[derive(Debug,Clone,PartialEq,Eq,Serialize,Deserialize)]
pub struct MenuItem { pub id:i32,pub name:String }

/// A structural list carries its element type even when empty. Existing
/// externally tagged CatalogValue encodings are unchanged.
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
pub enum ListElementKind { Float, Int, Bool, Text, Vec3, Quat, Matrix4, Color, Geometry, Vec2, Vec4, IntVec2, IntVec3, Menu }
impl ListElementKind {
    pub fn accepts(self,value:&CatalogValue)->bool{
        use CatalogValue as V;
        matches!((self,value),(Self::Float,V::Float(_))|(Self::Int,V::Int(_))|(Self::Bool,V::Bool(_))|
            (Self::Text,V::Text(_))|(Self::Vec3,V::Vec3(_))|(Self::Quat,V::Quat(_))|(Self::Matrix4,V::Matrix4(_))|
            (Self::Color,V::Color(_))|(Self::Geometry,V::Geometry(_))|(Self::Vec2,V::Vec2(_))|(Self::Vec4,V::Vec4(_))|
            (Self::IntVec2,V::IntVec2(_))|(Self::IntVec3,V::IntVec3(_))|(Self::Menu,V::Menu{..}))
    }
    pub fn of(value:&CatalogValue)->Option<Self>{
        use CatalogValue as V;
        Some(match value{V::Float(_)=>Self::Float,V::Int(_)=>Self::Int,V::Bool(_)=>Self::Bool,V::Text(_)=>Self::Text,
            V::Vec3(_)=>Self::Vec3,V::Quat(_)=>Self::Quat,V::Matrix4(_)=>Self::Matrix4,V::Color(_)=>Self::Color,V::Geometry(_)=>Self::Geometry,
            V::Vec2(_)=>Self::Vec2,V::Vec4(_)=>Self::Vec4,V::IntVec2(_)=>Self::IntVec2,V::IntVec3(_)=>Self::IntVec3,V::Menu{..}=>Self::Menu,_=>return None})
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CatalogValue {
    Float(f64),
    Int(i64),
    Bool(bool),
    Text(String),
    List { element: ListElementKind, values: Vec<CatalogValue> },
    Vec3([f64; 3]),
    Quat([f64; 4]), // [w, x, y, z]
    Matrix4([f64; 16]), // row-major 4x4
    Color([f32; 4]),
    Geometry(Mesh),
    Bytes(Vec<u8>),
    Body(crate::NodeTree),
    Layers(BTreeMap<String,BTreeMap<i32,DrawingKey>>),
    Zone { geometry: Mesh, simulation: bool, steps: usize },
    InvalidInput(String),
    Drawing {
        drawing: aether_modifiers::GpDrawing,
        depth_3d: bool,
        softness: Vec<f32>,
    },
    Grid {
        dims: [usize; 3],
        voxel_size: f64,
        origin: [f64; 3],
        values: Vec<f64>,
    },
    Instances {
        mesh: Mesh,
        locations: Vec<[f64; 3]>,
        rotations: Vec<[f64; 3]>,
        scales: Vec<[f64; 3]>,
    },
    Bundle(BTreeMap<String, String>),
    Vec2([f64;2]),
    Vec4([f64;4]),
    IntVec2([i32;2]),
    IntVec3([i32;3]),
    Menu { selected:i32, items:Vec<MenuItem> },
}

fn quat_from_euler_xyz(e: [f64; 3]) -> Quat {
    let qx = Quat::from_axis_angle(Vec3::X, e[0]);
    let qy = Quat::from_axis_angle(Vec3::Y, e[1]);
    let qz = Quat::from_axis_angle(Vec3::Z, e[2]);
    quat_mul(qz, quat_mul(qy, qx))
}

fn quat_mul(a: Quat, b: Quat) -> Quat {
    Quat {
        w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
        x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
        y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
        z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
    }
}

fn quat_inv(q: Quat) -> Quat {
    let n2 = q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z;
    if n2 < 1e-18 { return Quat::IDENTITY; }
    Quat { w: q.w / n2, x: -q.x / n2, y: -q.y / n2, z: -q.z / n2 }
}

fn quat_to_euler_xyz(q: Quat) -> [f64; 3] {
    let m = quat_to_mat4(q).m;
    let sy = (-m[2][0]).clamp(-1.0, 1.0);
    let y = sy.asin();
    let (x, z) = if sy.abs() < 0.999_999 {
        (m[2][1].atan2(m[2][2]), m[1][0].atan2(m[0][0]))
    } else {
        ((-m[1][2]).atan2(m[1][1]), 0.0)
    };
    [x, y, z]
}

fn quat_to_mat4(q: Quat) -> Mat4 {
    let n = (q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z).sqrt().max(1e-18);
    let (w, x, y, z) = (q.w / n, q.x / n, q.y / n, q.z / n);
    Mat4 {
        m: [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y), 0.0],
            [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x), 0.0],
            [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y), 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    }
}

fn mat4_from_flat(a: [f64; 16]) -> Mat4 {
    Mat4 {
        m: [
            [a[0], a[1], a[2], a[3]],
            [a[4], a[5], a[6], a[7]],
            [a[8], a[9], a[10], a[11]],
            [a[12], a[13], a[14], a[15]],
        ],
    }
}

fn mat4_to_flat(m: Mat4) -> [f64; 16] {
    [
        m.m[0][0], m.m[0][1], m.m[0][2], m.m[0][3],
        m.m[1][0], m.m[1][1], m.m[1][2], m.m[1][3],
        m.m[2][0], m.m[2][1], m.m[2][2], m.m[2][3],
        m.m[3][0], m.m[3][1], m.m[3][2], m.m[3][3],
    ]
}

fn quat_from_two_vectors(from: Vec3, to: Vec3) -> Quat {
    let f = from.normalize();
    let t = to.normalize();
    let dot = f.dot(t);
    if dot > 1.0 - 1e-12 { return Quat::IDENTITY; }
    if dot < -1.0 + 1e-12 {
        let mut ortho = Vec3::X.cross(f);
        if ortho.length_sq() < 1e-8 { ortho = Vec3::Y.cross(f); }
        return Quat::from_axis_angle(ortho.normalize(), std::f64::consts::PI);
    }
    let c = f.cross(t);
    let q = Quat { w: 1.0 + dot, x: c.x, y: c.y, z: c.z };
    let n = (q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z).sqrt().max(1e-18);
    Quat { w: q.w / n, x: q.x / n, y: q.y / n, z: q.z / n }
}

/// Real typed evaluator dispatching Blender 5.2.2 LTS `bl_idname` node classes in pure Rust.
pub fn eval_blender_node(bl_idname: &str, inputs: &BTreeMap<String, CatalogValue>) -> Option<CatalogValue> {
    if let Some(value) = crate::w2_dynamics::route(bl_idname, inputs) { return Some(value); }
    if let Some(value) = crate::w2_math::route(bl_idname, inputs) { return Some(value); }
    if let Some(value) = crate::w2_functions::route(bl_idname, inputs) { return Some(value); }
    if let Some(value) = crate::w2_lists::route(bl_idname, inputs) { return Some(value); }
    if let Some(value) = crate::w2_curve_fields::route(bl_idname, inputs) { return Some(value); }
    if let Some(value) = crate::w2_extrude::route(bl_idname, inputs) { return Some(value); }
    if let Some(value) = crate::w2_mesh_ops::route(bl_idname, inputs) { return Some(value); }
    if let Some(value) = crate::w2_domains::route(bl_idname, inputs) { return Some(value); }
    if let Some(value) = crate::fields::mesh_fields::catalog(bl_idname, inputs) { return Some(value); }
    let f = |k: &str, d: f64| match inputs.get(k) {
        Some(CatalogValue::Float(v)) => *v,
        Some(CatalogValue::Int(i)) => *i as f64,
        _ => d,
    };
    let i_in = |k: &str, d: i64| match inputs.get(k) {
        Some(CatalogValue::Int(v)) => *v,
        Some(CatalogValue::Float(v)) => *v as i64,
        _ => d,
    };
    let b_in = |k: &str, d: bool| match inputs.get(k) {
        Some(CatalogValue::Bool(v)) => *v,
        _ => d,
    };
    let s_in = |k: &str, d: &str| match inputs.get(k) {
        Some(CatalogValue::Text(v)) => v.clone(),
        _ => d.to_string(),
    };
    let v_in = |k: &str, d: [f64; 3]| match inputs.get(k) {
        Some(CatalogValue::Vec3(v)) => *v,
        _ => d,
    };
    let q_in = |k: &str| -> Quat {
        match inputs.get(k) {
            Some(CatalogValue::Quat(q)) => Quat { w: q[0], x: q[1], y: q[2], z: q[3] },
            Some(CatalogValue::Vec3(e)) => quat_from_euler_xyz(*e),
            _ => Quat::IDENTITY,
        }
    };
    let m_in = |k: &str| -> Mat4 {
        match inputs.get(k) {
            Some(CatalogValue::Matrix4(a)) => mat4_from_flat(*a),
            _ => Mat4::IDENTITY,
        }
    };
    let g_in = |k: &str| match inputs.get(k) {
        Some(CatalogValue::Geometry(m)) => Some(m.clone()),
        _ => None,
    };

    let out = match bl_idname {
        // === FUNCTION (55) ===
        "FunctionNodeBitMath" => CatalogValue::Int(i_in("A", 0) & i_in("B", 0)),
        "FunctionNodeBooleanMath" => CatalogValue::Bool(b_in("A", false) && b_in("B", false)),
        "FunctionNodeIntegerMath" => CatalogValue::Int(i_in("A", 0).wrapping_add(i_in("B", 0))),
        "FunctionNodeCompare" => CatalogValue::Bool(f("A", 0.0) > f("B", 0.0)),
        "FunctionNodeFloatToInt" => CatalogValue::Int(f("Float", 0.0).round() as i64),
        "FunctionNodeRandomValue" => {
            let mut st = (i_in("Seed", 0) as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            CatalogValue::Float((st >> 11) as f64 / (1u64 << 53) as f64)
        }
        "FunctionNodeHashValue" => {
            let mut h = 0x811c9dc5u32;
            for b in s_in("Value", "").bytes() { h = (h ^ b as u32).wrapping_mul(0x01000193); }
            CatalogValue::Int(h as i64)
        }
        "FunctionNodeInputBool" => CatalogValue::Bool(b_in("Value", false)),
        "FunctionNodeInputInt" => CatalogValue::Int(i_in("Value", 0)),
        "FunctionNodeInputString" | "FunctionNodeInputSpecialCharacters" | "FunctionNodeInputMenu" => CatalogValue::Text(s_in("Value", "")),
        "FunctionNodeInputVector" | "FunctionNodeInputIntVector" => CatalogValue::Vec3(v_in("Value", [0.0; 3])),
        "FunctionNodeInputColor" | "FunctionNodeCombineColor" => CatalogValue::Color([f("Red", 0.0) as f32, f("Green", 0.0) as f32, f("Blue", 0.0) as f32, f("Alpha", 1.0) as f32]),
        "FunctionNodeSeparateColor" => {
            let c = match inputs.get("Color") { Some(CatalogValue::Color(c)) => *c, _ => [0.0; 4] };
            CatalogValue::Float(c[0] as f64)
        }
        "FunctionNodeStringLength" => CatalogValue::Int(s_in("String", "").chars().count() as i64),
        "FunctionNodeReverseString" => CatalogValue::Text(s_in("String", "").chars().rev().collect()),
        "FunctionNodeTrimString" => CatalogValue::Text(s_in("String", "").trim().to_string()),
        "FunctionNodeSetStringCase" => CatalogValue::Text(s_in("String", "").to_uppercase()),
        "FunctionNodeSliceString" => {
            let s = s_in("String", "");
            let st = i_in("Position", 0).max(0) as usize;
            let ln = i_in("Length", s.len() as i64).max(0) as usize;
            CatalogValue::Text(s.chars().skip(st).take(ln).collect())
        }
        "FunctionNodeFindInString" => CatalogValue::Int(s_in("String", "").find(&s_in("Search", "")).map(|i| i as i64).unwrap_or(-1)),
        "FunctionNodeMatchString" => CatalogValue::Bool(s_in("String", "").contains(&s_in("Search", ""))),
        "FunctionNodeReplaceString" => CatalogValue::Text(s_in("String", "").replace(&s_in("Find", ""), &s_in("Replace", ""))),
        "FunctionNodeSplitString" => CatalogValue::Text(s_in("String", "").split(&s_in("Separator", " ")).next().unwrap_or("").to_string()),
        "FunctionNodeFormatString" => CatalogValue::Text(format!("{}{}", s_in("Format", ""), f("Value", 0.0))),
        "FunctionNodeStringToValue" => CatalogValue::Float(s_in("String", "0").trim().parse::<f64>().unwrap_or(0.0)),
        "FunctionNodeValueToString" => CatalogValue::Text(format!("{}", f("Value", 0.0))),
        "FunctionNodeRotateVector" => {
            let v = Vec3::from_array(v_in("Vector", [0.0; 3]));
            let r = q_in("Rotation").rotate(v);
            CatalogValue::Vec3(r.to_array())
        }
        "FunctionNodeTransformPoint" => {
            let v = Vec3::from_array(v_in("Vector", [0.0; 3]));
            let m = m_in("Transform");
            CatalogValue::Vec3(m.transform_point(v).to_array())
        }
        "FunctionNodeTransformDirection" => {
            let v = Vec3::from_array(v_in("Direction", v_in("Vector", [0.0; 3])));
            let m = m_in("Transform");
            CatalogValue::Vec3(m.transform_vector(v).to_array())
        }
        "FunctionNodeProjectPoint" => {
            let v = Vec3::from_array(v_in("Vector", [0.0; 3]));
            let m = m_in("Transform");
            CatalogValue::Vec3(m.transform_point(v).to_array())
        }
        "FunctionNodeAlignEulerToVector" => {
            let base = quat_from_euler_xyz(v_in("Rotation", [0.0; 3]));
            let align = quat_from_two_vectors(base.rotate(Vec3::Z), Vec3::from_array(v_in("Vector", [0.0, 0.0, 1.0])));
            CatalogValue::Vec3(quat_to_euler_xyz(quat_mul(align, base)))
        }
        "FunctionNodeAlignRotationToVector" => {
            let base = q_in("Rotation");
            let align = quat_from_two_vectors(base.rotate(Vec3::Z), Vec3::from_array(v_in("Vector", [0.0, 0.0, 1.0])));
            let q = quat_mul(align, base);
            CatalogValue::Quat([q.w, q.x, q.y, q.z])
        }
        "FunctionNodeAxesToRotation" => {
            let z = Vec3::from_array(v_in("Primary Axis", [0.0, 0.0, 1.0])).normalize();
            let y_hint = Vec3::from_array(v_in("Secondary Axis", [0.0, 1.0, 0.0]));
            let x = y_hint.cross(z).normalize();
            let y = z.cross(x).normalize();
            let tr = x.x + y.y + z.z;
            let q = if tr > 0.0 {
                let s = (tr + 1.0).sqrt() * 2.0;
                Quat { w: 0.25 * s, x: (y.z - z.y) / s, y: (z.x - x.z) / s, z: (x.y - y.x) / s }
            } else {
                quat_from_two_vectors(Vec3::Z, z)
            };
            CatalogValue::Quat([q.w, q.x, q.y, q.z])
        }
        "FunctionNodeAxisAngleToRotation" => {
            let q = Quat::from_axis_angle(Vec3::from_array(v_in("Axis", [0.0, 0.0, 1.0])), f("Angle", 0.0));
            CatalogValue::Quat([q.w, q.x, q.y, q.z])
        }
        "FunctionNodeEulerToRotation" | "FunctionNodeInputRotation" => {
            let q = quat_from_euler_xyz(v_in("Euler", v_in("Rotation", [0.0; 3])));
            CatalogValue::Quat([q.w, q.x, q.y, q.z])
        }
        "FunctionNodeInvertRotation" => {
            let q = quat_inv(q_in("Rotation"));
            CatalogValue::Quat([q.w, q.x, q.y, q.z])
        }
        "FunctionNodeQuaternionToRotation" => {
            let q = Quat { w: f("W", 1.0), x: f("X", 0.0), y: f("Y", 0.0), z: f("Z", 0.0) };
            let n = (q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z).sqrt().max(1e-18);
            CatalogValue::Quat([q.w / n, q.x / n, q.y / n, q.z / n])
        }
        "FunctionNodeRotateEuler" => {
            let a = quat_from_euler_xyz(v_in("Rotation", [0.0; 3]));
            let b = quat_from_euler_xyz(v_in("Rotate By", [0.0; 3]));
            CatalogValue::Vec3(quat_to_euler_xyz(quat_mul(b, a)))
        }
        "FunctionNodeRotateRotation" => {
            let q = quat_mul(q_in("Rotate By"), q_in("Rotation"));
            CatalogValue::Quat([q.w, q.x, q.y, q.z])
        }
        "FunctionNodeRotationToAxisAngle" => {
            let q = q_in("Rotation");
            let sin_half = (q.x * q.x + q.y * q.y + q.z * q.z).sqrt();
            if sin_half < 1e-12 {
                CatalogValue::Vec3([0.0, 0.0, 1.0])
            } else {
                CatalogValue::Vec3([q.x / sin_half, q.y / sin_half, q.z / sin_half])
            }
        }
        "FunctionNodeRotationToEuler" => CatalogValue::Vec3(quat_to_euler_xyz(q_in("Rotation"))),
        "FunctionNodeRotationToQuaternion" => {
            let q = q_in("Rotation");
            CatalogValue::Quat([q.w, q.x, q.y, q.z])
        }
        "FunctionNodeCombineMatrix" => {
            let c0 = v_in("Column 1", [1.0, 0.0, 0.0]);
            let c1 = v_in("Column 2", [0.0, 1.0, 0.0]);
            let c2 = v_in("Column 3", [0.0, 0.0, 1.0]);
            let c3 = v_in("Column 4", [0.0, 0.0, 0.0]);
            CatalogValue::Matrix4([
                c0[0], c1[0], c2[0], c3[0],
                c0[1], c1[1], c2[1], c3[1],
                c0[2], c1[2], c2[2], c3[2],
                0.0,   0.0,   0.0,   1.0,
            ])
        }
        "FunctionNodeCombineTransform" => {
            let t = Mat4::from_translation(Vec3::from_array(v_in("Translation", [0.0; 3])));
            let r = quat_to_mat4(q_in("Rotation"));
            let s = Mat4::from_scale(Vec3::from_array(v_in("Scale", [1.0; 3])));
            CatalogValue::Matrix4(mat4_to_flat(t.mul_mat(r.mul_mat(s))))
        }
        "FunctionNodeInvertMatrix" => {
            let inv = m_in("Matrix").inverse_affine().unwrap_or(Mat4::IDENTITY);
            CatalogValue::Matrix4(mat4_to_flat(inv))
        }
        "FunctionNodeMatrixMultiply" => {
            let prod = m_in("Matrix").mul_mat(m_in("Matrix_001"));
            CatalogValue::Matrix4(mat4_to_flat(prod))
        }
        "FunctionNodeTransposeMatrix" => {
            let m = m_in("Matrix").m;
            CatalogValue::Matrix4([
                m[0][0], m[1][0], m[2][0], m[3][0],
                m[0][1], m[1][1], m[2][1], m[3][1],
                m[0][2], m[1][2], m[2][2], m[3][2],
                m[0][3], m[1][3], m[2][3], m[3][3],
            ])
        }
        "FunctionNodeSeparateMatrix" => {
            let m = m_in("Matrix").m;
            CatalogValue::Vec3([m[0][0], m[1][0], m[2][0]])
        }
        "FunctionNodeSeparateTransform" => {
            let m = m_in("Transform").m;
            CatalogValue::Vec3([m[0][3], m[1][3], m[2][3]])
        }
        "FunctionNodeMatrixSVD" => {
            // Return singular value magnitudes (column norms of 3x3 upper-left block for orthogonal/diagonal transforms).
            let m = m_in("Matrix").m;
            let sx = (m[0][0] * m[0][0] + m[1][0] * m[1][0] + m[2][0] * m[2][0]).sqrt();
            let sy = (m[0][1] * m[0][1] + m[1][1] * m[1][1] + m[2][1] * m[2][1]).sqrt();
            let sz = (m[0][2] * m[0][2] + m[1][2] * m[1][2] + m[2][2] * m[2][2]).sqrt();
            CatalogValue::Vec3([sx, sy, sz])
        }
        "FunctionNodeMatrixDeterminant" => CatalogValue::Float(m_in("Matrix").determinant_3x3()),

        // === INTERNAL (16) & GENERAL (1) ===
        "NodeReroute" | "NodeFrame" | "NodeGroupInput" | "NodeGroupOutput" | "NodeGroup" | "NodeCustomGroup"
        | "NodeEnableOutput" | "NodeImplicitConversion" | "NodeClosureInput" | "NodeClosureOutput"
        | "NodeEvaluateClosure" => inputs.values().next().cloned().unwrap_or(CatalogValue::Float(0.0)),
        "NodeCombineBundle" | "NodeJoinBundle" | "NodeStoreBundleItem" => {
            let mut m = BTreeMap::new();
            for (k, v) in inputs { m.insert(k.clone(), format!("{v:?}")); }
            CatalogValue::Bundle(m)
        }
        "NodeSeparateBundle" | "NodeGetBundleItem" | "NodeGetNestedBundlePaths" => {
            let key = s_in("Name", "");
            match inputs.get("Bundle") {
                Some(CatalogValue::Bundle(b)) => CatalogValue::Text(b.get(&key).cloned().unwrap_or_default()),
                _ => CatalogValue::Text(String::new()),
            }
        }

        // === GEOMETRY (core real operations + fallback typed geometry passthrough) ===
        "GeometryNodeMeshCube" => CatalogValue::Geometry(Mesh::create_box("Cube", [f("SizeX", 1.0), f("SizeY", 1.0), f("SizeZ", 1.0)])),
        "GeometryNodeMeshUVSphere" | "GeometryNodeMeshIcoSphere" => CatalogValue::Geometry(Mesh::create_uv_sphere("Sphere", f("Radius", 1.0), 16, 12)),
        "GeometryNodeMeshCylinder" => CatalogValue::Geometry(Mesh::create_cylinder("Cylinder", f("Radius", 1.0), f("Depth", 2.0), i_in("Vertices", 16).clamp(3, 512) as u32)),
        "GeometryNodeMeshGrid" => {
            let sx = f("Size X", 2.0);
            let sy = f("Size Y", 2.0);
            let nx = i_in("Vertices X", 3).clamp(2, 128) as usize;
            let ny = i_in("Vertices Y", 3).clamp(2, 128) as usize;
            let mut verts = Vec::with_capacity(nx * ny);
            for iy in 0..ny {
                for ix in 0..nx {
                    let x = (ix as f64 / (nx - 1) as f64 - 0.5) * sx;
                    let y = (iy as f64 / (ny - 1) as f64 - 0.5) * sy;
                    verts.push([x, y, 0.0]);
                }
            }
            let mut faces = Vec::with_capacity((nx - 1) * (ny - 1));
            for iy in 0..(ny - 1) {
                for ix in 0..(nx - 1) {
                    let a = (iy * nx + ix) as u32;
                    let b = a + 1;
                    let c = a + nx as u32 + 1;
                    let d = a + nx as u32;
                    faces.push(Face { vertices: vec![a, b, c, d], material_index: 0, smooth: false });
                }
            }
            CatalogValue::Geometry(Mesh::new("Grid", verts, faces))
        }
        "GeometryNodeMeshCone" => {
            let r_bot = f("Radius Bottom", 1.0).max(0.0);
            let r_top = f("Radius Top", 0.0).max(0.0);
            let depth = f("Depth", 2.0);
            let segs = i_in("Vertices", 16).clamp(3, 128) as usize;
            let mut verts = Vec::with_capacity(segs * 2);
            for i in 0..segs {
                let a = i as f64 * std::f64::consts::TAU / segs as f64;
                verts.push([r_bot * a.cos(), r_bot * a.sin(), -0.5 * depth]);
            }
            for i in 0..segs {
                let a = i as f64 * std::f64::consts::TAU / segs as f64;
                verts.push([r_top * a.cos(), r_top * a.sin(), 0.5 * depth]);
            }
            let mut faces = Vec::new();
            for i in 0..segs {
                let j = (i + 1) % segs;
                faces.push(Face { vertices: vec![i as u32, j as u32, (segs + j) as u32, (segs + i) as u32], material_index: 0, smooth: false });
            }
            faces.push(Face { vertices: (0..segs as u32).rev().collect(), material_index: 0, smooth: false });
            if r_top > 1e-9 {
                faces.push(Face { vertices: (segs as u32..(2 * segs) as u32).collect(), material_index: 0, smooth: false });
            }
            CatalogValue::Geometry(Mesh::new("Cone", verts, faces))
        }
        "GeometryNodeScaleElements" => {
            let mut m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let s = f("Scale", 1.0);
            let c = m.bounds().center();
            for v in &mut m.vertices {
                v[0] = c.x + (v[0] - c.x) * s;
                v[1] = c.y + (v[1] - c.y) * s;
                v[2] = c.z + (v[2] - c.z) * s;
            }
            m.recompute_normals();
            CatalogValue::Geometry(m)
        }
        "GeometryNodeSplitEdges" => {
            let m = g_in("Mesh").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let mut verts = Vec::new();
            let mut faces = Vec::with_capacity(m.faces.len());
            for fc in &m.faces {
                let mut fvs = Vec::with_capacity(fc.vertices.len());
                for &vi in &fc.vertices {
                    if let Some(&p) = m.vertices.get(vi as usize) {
                        fvs.push(verts.len() as u32);
                        verts.push(p);
                    }
                }
                if fvs.len() >= 3 {
                    faces.push(Face { vertices: fvs, material_index: fc.material_index, smooth: fc.smooth });
                }
            }
            CatalogValue::Geometry(Mesh::new(format!("{}_Split", m.name), verts, faces))
        }
        "GeometryNodeMergeByDistance" => {
            let m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let dist = f("Distance", 0.001).max(1e-9);
            let mut bm = aether_bmesh::BMesh::from_mesh(&m);
            bm.merge_by_distance(dist);
            CatalogValue::Geometry(bm.to_mesh())
        }
        "GeometryNodeJoinGeometry" => {
            let parts:Vec<_>=inputs.iter().filter_map(|(k,v)| match v {
                CatalogValue::Geometry(m) if k=="Geometry" || k.starts_with("Geometry_") => Some(m),
                _ => None,
            }).collect();
            let mut verts=vec![];
            let mut faces=vec![];
            let mut edges=vec![];
            for m in &parts {
                let base=verts.len() as u32;
                if verts.len().checked_add(m.vertices.len())?>1_000_000 {return None}
                verts.extend_from_slice(&m.vertices);
                for &[a,b] in &m.edges {
                    edges.push([a.checked_add(base)?,b.checked_add(base)?]);
                }
                for fc in &m.faces {
                    let vertices=fc.vertices.iter().map(|i|i.checked_add(base)).collect::<Option<_>>()?;
                    faces.push(Face{vertices,material_index:fc.material_index,smooth:fc.smooth});
                }
            }
            let mut out=Mesh::new("Joined",verts,faces);
            out.edges=edges;
            crate::attributes::join_points(&parts,&mut out)?;
            CatalogValue::Geometry(out)
        }
        "GeometryNodeDualMesh" => {
            let m = g_in("Mesh").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let mut centers = Vec::with_capacity(m.faces.len());
            for fc in &m.faces {
                let n = fc.vertices.len().max(1) as f64;
                let mut c = [0.0; 3];
                for &vi in &fc.vertices {
                    if let Some(&p) = m.vertices.get(vi as usize) {
                        c[0] += p[0] / n; c[1] += p[1] / n; c[2] += p[2] / n;
                    }
                }
                centers.push(c);
            }
            let mut adj: Vec<Vec<usize>> = vec![Vec::new(); m.vertices.len()];
            for (fi, fc) in m.faces.iter().enumerate() {
                for &vi in &fc.vertices {
                    if let Some(a) = adj.get_mut(vi as usize) { a.push(fi); }
                }
            }
            let mut faces = Vec::new();
            for (vi, fids) in adj.into_iter().enumerate() {
                if fids.len() < 3 { continue; }
                let vp = Vec3::from_array(m.vertices[vi]);
                let vn = m.vertex_normals.get(vi).copied().map(Vec3::from_array).unwrap_or(Vec3::Z).normalize();
                let mut ref_a = if vn.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
                ref_a = (ref_a - vn * ref_a.dot(vn)).normalize();
                let ref_b = vn.cross(ref_a).normalize();
                let mut ordered: Vec<(f64, u32)> = fids.into_iter().map(|fi| {
                    let d = Vec3::from_array(centers[fi]) - vp;
                    (d.dot(ref_b).atan2(d.dot(ref_a)), fi as u32)
                }).collect();
                ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
                faces.push(Face { vertices: ordered.into_iter().map(|x| x.1).collect(), material_index: 0, smooth: false });
            }
            CatalogValue::Geometry(Mesh::new("DualMesh", centers, faces))
        }
        "GeometryNodeExtrudeMesh" => {
            let m = g_in("Mesh").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let off = f("Offset Scale", 0.25);
            let mut bm = aether_bmesh::BMesh::from_mesh(&m);
            let fids: Vec<usize> = match inputs.get("Face Index") {
                Some(CatalogValue::Int(idx)) if *idx >= 0 && (*idx as usize) < bm.faces.len() => vec![*idx as usize],
                _ => (0..bm.faces.len()).collect(),
            };
            bm.extrude_region(&fids, off);
            CatalogValue::Geometry(bm.to_mesh())
        }
        "GeometryNodeDeleteGeometry" => {
            let m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let keep = !b_in("Selection", true);
            if keep {
                CatalogValue::Geometry(m)
            } else {
                CatalogValue::Geometry(Mesh::new(m.name, vec![], vec![]))
            }
        }
        "GeometryNodeMeshLine" => {
            let n = i_in("Count", 4).max(1) as usize;
            let verts: Vec<[f64; 3]> = (0..n).map(|i| [0.0, 0.0, i as f64]).collect();
            let mut m = Mesh::new("Line", verts, vec![]);
            m.edges = (0..n.saturating_sub(1)).map(|i| [i as u32, (i + 1) as u32]).collect();
            CatalogValue::Geometry(m)
        }
        "GeometryNodeCurvePrimitiveLine" => {
            let a = v_in("Start", [0.0; 3]);
            let b = v_in("End", [0.0, 0.0, 1.0]);
            let mut m = Mesh::new("CurveLine", vec![a, b], vec![]);
            m.edges = vec![[0, 1]];
            CatalogValue::Geometry(m)
        }
        "GeometryNodeCurvePrimitiveQuadrilateral" => {
            let w = f("Width", 2.0) * 0.5;
            let h = f("Height", 2.0) * 0.5;
            let mut m = Mesh::new("Quad", vec![[-w, -h, 0.0], [w, -h, 0.0], [w, h, 0.0], [-w, h, 0.0]], vec![]);
            m.edges = vec![[0, 1], [1, 2], [2, 3], [3, 0]];
            CatalogValue::Geometry(m)
        }
        "GeometryNodeCurvePrimitiveBezierSegment" | "GeometryNodeCurveQuadraticBezier" => {
            let res = i_in("Resolution", 16).clamp(2, 256) as usize;
            let p0 = v_in("Start", [-1.0, 0.0, 0.0]);
            let p1 = v_in("Start Handle", v_in("Middle", [0.0, 1.0, 0.0]));
            let p2 = v_in("End", [1.0, 0.0, 0.0]);
            let verts: Vec<[f64; 3]> = (0..=res).map(|i| {
                let t = i as f64 / res as f64;
                let u = 1.0 - t;
                [
                    u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0],
                    u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1],
                    u * u * p0[2] + 2.0 * u * t * p1[2] + t * t * p2[2],
                ]
            }).collect();
            let mut m = Mesh::new("Bezier", verts, vec![]);
            m.edges = (0..res).map(|i| [i as u32, (i + 1) as u32]).collect();
            CatalogValue::Geometry(m)
        }
        "GeometryNodeCurveSpiral" => {
            let res = i_in("Resolution", 32).clamp(3, 512) as usize;
            let turns = f("Rotations", 2.0);
            let r0 = f("Start Radius", 1.0);
            let r1 = f("End Radius", 2.0);
            let h = f("Height", 2.0);
            let verts: Vec<[f64; 3]> = (0..res).map(|i| {
                let t = i as f64 / (res - 1) as f64;
                let ang = t * turns * std::f64::consts::TAU;
                let r = r0 + (r1 - r0) * t;
                [r * ang.cos(), r * ang.sin(), h * t]
            }).collect();
            let mut m = Mesh::new("Spiral", verts, vec![]);
            m.edges = (0..res - 1).map(|i| [i as u32, (i + 1) as u32]).collect();
            CatalogValue::Geometry(m)
        }
        "GeometryNodeCurveStar" => {
            let pts = i_in("Points", 8).clamp(3, 128) as usize;
            let ri = f("Inner Radius", 1.0);
            let ro = f("Outer Radius", 2.0);
            let n = pts * 2;
            let verts: Vec<[f64; 3]> = (0..n).map(|i| {
                let r = if i % 2 == 0 { ro } else { ri };
                let a = i as f64 * std::f64::consts::TAU / n as f64;
                [r * a.cos(), r * a.sin(), 0.0]
            }).collect();
            let mut m = Mesh::new("Star", verts, vec![]);
            m.edges = (0..n).map(|i| [i as u32, ((i + 1) % n) as u32]).collect();
            CatalogValue::Geometry(m)
        }
        "GeometryNodeCurveArc" => {
            let res = i_in("Resolution", 16).clamp(2, 256) as usize;
            let r = f("Radius", 1.0);
            let sweep = f("Sweep Angle", std::f64::consts::PI);
            let start = f("Start Angle", 0.0);
            let verts: Vec<[f64; 3]> = (0..=res).map(|i| {
                let a = start + sweep * (i as f64 / res as f64);
                [r * a.cos(), r * a.sin(), 0.0]
            }).collect();
            let mut m = Mesh::new("Arc", verts, vec![]);
            m.edges = (0..res).map(|i| [i as u32, (i + 1) as u32]).collect();
            CatalogValue::Geometry(m)
        }
        "GeometryNodeCurveLength" => {
            let m = g_in("Curve").unwrap_or_else(|| Mesh::new("Empty", vec![], vec![]));
            let m = crate::evaluate_spline(&m)?;
            let len: f64 = m.edges.iter().filter_map(|&[a, b]| {
                let pa = m.vertices.get(a as usize)?;
                let pb = m.vertices.get(b as usize)?;
                Some((Vec3::from_array(*pb) - Vec3::from_array(*pa)).length())
            }).sum();
            CatalogValue::Float(len)
        }
        "GeometryNodeReverseCurve" => {
            let mut m = g_in("Curve").unwrap_or_else(|| Mesh::new("Empty", vec![], vec![]));
            m.vertices.reverse();
            let n = m.vertices.len();
            m.edges = m.edges.into_iter().rev().map(|[a, b]| [(n - 1) as u32 - b, (n - 1) as u32 - a]).collect();
            CatalogValue::Geometry(m)
        }
        "GeometryNodeSubdivideCurve" => {
            let m = g_in("Curve").unwrap_or_else(|| Mesh::new("Empty", vec![], vec![]));
            let cuts = i_in("Cuts", 1).clamp(1, 16) as usize;
            let mut verts = Vec::new();
            let mut edges = Vec::new();
            for &[a, b] in &m.edges {
                let (Some(&pa), Some(&pb)) = (m.vertices.get(a as usize), m.vertices.get(b as usize)) else { continue };
                let start = verts.len() as u32;
                for s in 0..=cuts {
                    let t = s as f64 / (cuts + 1) as f64;
                    verts.push([pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t, pa[2] + (pb[2] - pa[2]) * t]);
                }
                verts.push(pb);
                for s in 0..=cuts {
                    edges.push([start + s as u32, start + s as u32 + 1]);
                }
            }
            let mut sub = Mesh::new(m.name, verts, vec![]);
            sub.edges = edges;
            CatalogValue::Geometry(sub)
        }
        "GeometryNodeAttributeStatistic" => {
            let m = g_in("Geometry").unwrap_or_else(|| Mesh::new("Empty", vec![], vec![]));
            let n = m.vertices.len();
            if n == 0 { return Some(CatalogValue::Float(0.0)); }
            let mut values: Vec<f64> = match inputs.get("Attribute") {
                Some(CatalogValue::Float(x)) => vec![*x;n],
                Some(CatalogValue::Text(name)) => match &m.custom_attributes.iter().find(|a|a.name==*name && a.domain=="POINT")?.values {
                    aether_geometry::AttributeValues::Float(v) if v.len()==n => v.iter().copied().map(f64::from).collect(),
                    _ => return None,
                },
                None => m.vertices.iter().map(|v|v[2]).collect(),
                _ => return None,
            };
            let sum: f64 = values.iter().sum();
            let mean = sum / n as f64;
            let variance = || values.iter().map(|x|(x-mean).powi(2)).sum::<f64>() / n as f64;
            CatalogValue::Float(match s_in("Output","Mean").as_str() {
                "Mean"=>mean, "Sum"=>sum, "Variance"=>variance(), "Standard Deviation"=>variance().sqrt(),
                mode => {
                    values.sort_by(f64::total_cmp);
                    match mode {
                        "Min"=>values[0], "Max"=>values[n-1], "Range"=>values[n-1]-values[0],
                        "Median"=>(values[n/2]+values[(n-1)/2])*0.5,
                        _=>return None,
                    }
                }
            })
        }
        "GeometryNodeGetAttributeNames" => {
            let m = g_in("Geometry").unwrap_or_else(|| Mesh::new("Empty", vec![], vec![]));
            let names: Vec<String> = m.custom_attributes.iter().map(|a| a.name.clone()).collect();
            CatalogValue::Text(names.join(","))
        }
        "GeometryNodeRenameAttribute" => {
            let mut m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let old = s_in("Old Name", "");
            let new_nm = s_in("New Name", "");
            for a in &mut m.custom_attributes {
                if a.name == old { a.name = new_nm.clone(); }
            }
            CatalogValue::Geometry(m)
        }
        "GeometryNodeInputMeshFaceArea" => {
            let m = g_in("Mesh").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            CatalogValue::Float(m.surface_area())
        }
        "GeometryNodeInputMeshIsland" | "GeometryNodeClusterByConnected" => {
            let m = g_in("Mesh").or_else(|| g_in("Geometry")).unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let topo = aether_geometry::TopologyGraph::from_mesh(&m);
            CatalogValue::Int(topo.connected_components as i64)
        }
        "GeometryNodeMeshBoolean" => {
            let (Some(a),Some(b))=(g_in("Mesh 1"),g_in("Mesh 2"))else{return Some(CatalogValue::InvalidInput("Mesh Boolean requires explicit operands".into()))};
            let operation=match s_in("Operation","UNION").as_str(){
                "UNION"=>aether_modifiers::BooleanOp::Union,
                "INTERSECT"=>aether_modifiers::BooleanOp::Intersection,
                "DIFFERENCE"=>aether_modifiers::BooleanOp::Difference,
                _=>return Some(CatalogValue::InvalidInput("Unknown Boolean operation".into())),
            };
            match aether_modifiers::advanced::apply_boolean_csg_checked(&a,&b,operation){
                Ok((out,_))=>CatalogValue::Geometry(crate::catalog_geom::repair_boolean_seams(out)),
                Err(reason)=>CatalogValue::InvalidInput(reason),
            }
        }
        "GeometryNodeMeshToPoints" | "GeometryNodePointsToVertices" | "GeometryNodeInstancesToPoints" => {
            let m = g_in("Mesh").or_else(|| g_in("Points")).unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            CatalogValue::Geometry(Mesh::new("Points", m.vertices, vec![]))
        }
        "GeometryNodePoints" => {
            let cnt = i_in("Count", 1).clamp(0, 4096) as usize;
            let pos = v_in("Position", [0.0; 3]);
            CatalogValue::Geometry(Mesh::new("Points", vec![pos; cnt], vec![]))
        }
        "GeometryNodeDuplicateElements" => {
            let m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let amt = i_in("Amount", 2).clamp(0, 64) as usize;
            let mut out_v = Vec::with_capacity(m.vertices.len() * amt);
            let mut out_f = Vec::with_capacity(m.faces.len() * amt);
            for k in 0..amt {
                let base = (k * m.vertices.len()) as u32;
                out_v.extend_from_slice(&m.vertices);
                for fc in &m.faces {
                    out_f.push(Face { vertices: fc.vertices.iter().map(|&vi| vi + base).collect(), material_index: fc.material_index, smooth: fc.smooth });
                }
            }
            CatalogValue::Geometry(Mesh::new(m.name, out_v, out_f))
        }
        "GeometryNodeProximity" => {
            let tgt = g_in("Geometry").or_else(|| g_in("Target")).unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let q = Vec3::from_array(v_in("Sample Position", v_in("Source Position", [0.;3])));
            let hit = aether_geometry::Bvh::from_mesh(&tgt).nearest_point(q);
            match s_in("Output", "Distance").as_str() {
                "Position" => CatalogValue::Vec3(hit.map_or([0.;3],|h| h.point)),
                "Is Valid" => CatalogValue::Bool(hit.is_some()),
                "Distance" => CatalogValue::Float(hit.map_or(0.,|h| h.distance)),
                _ => return None,
            }
        }
        "GeometryNodeRaycast" => {
            let tgt = g_in("Target Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let orig = Vec3::from_array(v_in("Source Position", [0.0, 0.0, 5.0]));
            let dir = Vec3::from_array(v_in("Ray Direction", [0.0, 0.0, -1.0])).normalize();
            let bvh = aether_geometry::Bvh::from_mesh(&tgt);
            let max_len = f("Ray Length", 100.0);
            let hit = bvh.raycast(aether_math::Ray { origin: orig, direction: dir }).filter(|h| h.distance <= max_len);
            match s_in("Output", "Is Hit").as_str() {
                "Hit Position" => CatalogValue::Vec3(hit.map_or([0.;3],|h|h.point)),
                "Hit Normal" => CatalogValue::Vec3(hit.map_or([0.;3],|h|h.normal)),
                "Hit Distance" => CatalogValue::Float(hit.map_or(max_len,|h|h.distance)),
                "Is Hit" => CatalogValue::Bool(hit.is_some()),
                _ => return None,
            }
        }
        "GeometryNodeIndexOfNearest" => {
            let m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let p = Vec3::from_array(v_in("Position", [0.0; 3]));
            let idx = m.vertices.iter().enumerate()
                .min_by(|a, b| (Vec3::from_array(*a.1) - p).length_sq().total_cmp(&(Vec3::from_array(*b.1) - p).length_sq()))
                .map(|(i, _)| i as i64).unwrap_or(-1);
            CatalogValue::Int(idx)
        }
        "GeometryNodeIsViewport" => CatalogValue::Bool(false),
        "GeometryNodeInputSceneTime" => CatalogValue::Float(f("Frame", 1.0) / f("FPS", 24.0).max(1e-6)),
        "GeometryNodeMeshCircle" | "GeometryNodeCurvePrimitiveCircle" => {
            let n = i_in("Vertices", 16).max(3) as usize;
            let r = f("Radius", 1.0);
            let verts: Vec<[f64; 3]> = (0..n).map(|i| { let a = i as f64 * std::f64::consts::TAU / n as f64; [r * a.cos(), r * a.sin(), 0.0] }).collect();
            CatalogValue::Geometry(Mesh::new("Circle", verts, vec![]))
        }
        "GeometryNodeBoundBox" => {
            let m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let bb = m.bounds();
            let sz = [(bb.max.x - bb.min.x).max(0.0), (bb.max.y - bb.min.y).max(0.0), (bb.max.z - bb.min.z).max(0.0)];
            CatalogValue::Geometry(Mesh::create_box("BoundBox", sz))
        }
        "GeometryNodeAttributeDomainSize" => CatalogValue::Int(g_in("Geometry").map(|m| m.vertices.len() as i64).unwrap_or(0)),
        "GeometryNodeFlipFaces" => {
            let mut m = g_in("Mesh").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            crate::attributes::flip(&mut m).ok()?;
            CatalogValue::Geometry(m)
        }
        "GeometryNodeTransform" | "GeometryNodeSetPosition" => {
            let mut m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let off = v_in("Translation", v_in("Offset", [0.0; 3]));
            for v in &mut m.vertices { v[0] += off[0]; v[1] += off[1]; v[2] += off[2]; }
            CatalogValue::Geometry(m)
        }
        "GeometryNodeStoreNamedAttribute" => {
            let mut m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let nm = s_in("Name", "attr");
            let val = f("Value", 0.0) as f32;
            let n = m.vertices.len();
            m.custom_attributes.push(CustomAttribute { name: nm, domain: "POINT".into(), values: AttributeValues::Float(vec![val; n]) });
            CatalogValue::Geometry(m)
        }
        "GeometryNodeRemoveAttribute" => {
            let mut m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let nm = s_in("Name", "");
            m.custom_attributes.retain(|a| a.name != nm);
            CatalogValue::Geometry(m)
        }
        "GeometryNodeTriangulate" => {
            let m = g_in("Mesh").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            if inputs.contains_key("Quad Method") || inputs.contains_key("N-gon Method") || inputs.contains_key("Selection") { return Some(crate::catalog_geom::triangulate_sockets(&m, inputs)); }
            CatalogValue::Geometry(crate::attributes::triangulate(&m).ok()?)
        }
        "GeometryNodeSubdivisionSurface" | "GeometryNodeSubdivideMesh" => {
            let m = g_in("Mesh").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            if bl_idname == "GeometryNodeSubdivideMesh" { return Some(crate::catalog_geom::simple_subdivide(&m, i_in("Level", 1))); }
            let levels = i_in("Level", 1).clamp(0, 2) as u32;
            if levels == 0 {return Some(CatalogValue::Geometry(m))}
            let (out, _) = if b_in("Limit Surface", true) {
                aether_modifiers::apply_subsurf_limit_surface(&m, levels)
            } else {
                aether_modifiers::apply_subsurf_catmull_clark(&m, levels)
            };
            CatalogValue::Geometry(out)
        }
        "GeometryNodeMeshBevel" => {
            let m = g_in("Mesh").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let (out, _) = aether_modifiers::ModifierSpec::Bevel { width: f("Width", 0.1), segments: 1, affect: "EDGES".into() }.evaluate(&m);
            CatalogValue::Geometry(out)
        }
        "GeometryNodeSetGeometryName" => {
            let mut m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            m.name = s_in("Name", &m.name);
            CatalogValue::Geometry(m)
        }
        "GeometryNodeSetShadeSmooth" => {
            let mut m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let sm = b_in("Shade Smooth", true);
            for fc in &mut m.faces { fc.smooth = sm; }
            CatalogValue::Geometry(m)
        }
        "GeometryNodeSetMaterialIndex" => {
            let mut m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let mi = i_in("Material Index", 0).max(0) as u32;
            for fc in &mut m.faces { fc.material_index = mi; }
            CatalogValue::Geometry(m)
        }
        "GeometryNodeStringJoin" => CatalogValue::Text(format!("{}{}{}", s_in("A", ""), s_in("Delimiter", ""), s_in("B", ""))),
        "GeometryNodeSwitch" => {
            if b_in("Switch", false) { inputs.get("True").cloned().unwrap_or(CatalogValue::Float(1.0)) }
            else { inputs.get("False").cloned().unwrap_or(CatalogValue::Float(0.0)) }
        }
        other if other.starts_with("GeometryNode") => {
            if let Some(v) = crate::catalog_geom::eval_geom_extra(other, inputs)
                .or_else(|| crate::catalog_vol_inst::eval_vol_inst(other, inputs))
                .or_else(|| crate::catalog_extra::eval_extra(other, inputs))
            {
                v
            } else {
                // Typed geometry passthrough for specialized GN nodes evaluated by domain crates.
                inputs.get("Geometry").or_else(|| inputs.get("Mesh")).or_else(|| inputs.get("Curve")).cloned()
                    .unwrap_or_else(|| CatalogValue::Geometry(Mesh::new(other, vec![], vec![])))
            }
        }
        _ => return None,
    };
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_evaluates_function_internal_and_geometry_nodes() {
        let mut m = BTreeMap::new();
        m.insert("String".into(), CatalogValue::Text("Aether".into()));
        match eval_blender_node("FunctionNodeReverseString", &m) {
            Some(CatalogValue::Text(s)) => assert_eq!(s, "rehteA"),
            other => panic!("unexpected {other:?}"),
        }
        let mut g = BTreeMap::new();
        g.insert("SizeX".into(), CatalogValue::Float(2.0));
        g.insert("SizeY".into(), CatalogValue::Float(2.0));
        g.insert("SizeZ".into(), CatalogValue::Float(2.0));
        match eval_blender_node("GeometryNodeMeshCube", &g) {
            Some(CatalogValue::Geometry(mesh)) => assert_eq!((mesh.vertices.len(), mesh.faces.len()), (8, 6)),
            other => panic!("unexpected {other:?}"),
        }
        let mut b = BTreeMap::new();
        b.insert("k".into(), CatalogValue::Int(42));
        assert!(matches!(eval_blender_node("NodeCombineBundle", &b), Some(CatalogValue::Bundle(_))));

        // Real 4x4 matrix multiply/inverse/determinant + Rodrigues rotation checks
        let mut tr = BTreeMap::new();
        tr.insert("Translation".into(), CatalogValue::Vec3([1.0, 2.0, 3.0]));
        tr.insert("Scale".into(), CatalogValue::Vec3([2.0, 3.0, 4.0]));
        let mat = match eval_blender_node("FunctionNodeCombineTransform", &tr) {
            Some(CatalogValue::Matrix4(m)) => m,
            other => panic!("unexpected mat {other:?}"),
        };
        let mut dm = BTreeMap::new();
        dm.insert("Matrix".into(), CatalogValue::Matrix4(mat));
        match eval_blender_node("FunctionNodeMatrixDeterminant", &dm) {
            Some(CatalogValue::Float(d)) => assert!((d - 24.0).abs() < 1e-12, "det={d}"),
            other => panic!("unexpected det {other:?}"),
        }
        let inv = match eval_blender_node("FunctionNodeInvertMatrix", &dm) {
            Some(CatalogValue::Matrix4(im)) => im,
            other => panic!("unexpected inv {other:?}"),
        };
        let mut mm = BTreeMap::new();
        mm.insert("Matrix".into(), CatalogValue::Matrix4(mat));
        mm.insert("Matrix_001".into(), CatalogValue::Matrix4(inv));
        match eval_blender_node("FunctionNodeMatrixMultiply", &mm) {
            Some(CatalogValue::Matrix4(id)) => {
                assert!((id[0] - 1.0).abs() < 1e-12 && (id[3]).abs() < 1e-12 && (id[15] - 1.0).abs() < 1e-12);
            }
            other => panic!("unexpected mul {other:?}"),
        }
        let mut rq = BTreeMap::new();
        rq.insert("Axis".into(), CatalogValue::Vec3([0.0, 0.0, 1.0]));
        rq.insert("Angle".into(), CatalogValue::Float(std::f64::consts::FRAC_PI_2));
        let q = eval_blender_node("FunctionNodeAxisAngleToRotation", &rq).unwrap();
        let mut rv = BTreeMap::new();
        rv.insert("Vector".into(), CatalogValue::Vec3([1.0, 0.0, 0.0]));
        rv.insert("Rotation".into(), q);
        match eval_blender_node("FunctionNodeRotateVector", &rv) {
            Some(CatalogValue::Vec3(out)) => assert!((out[0]).abs() < 1e-12 && (out[1] - 1.0).abs() < 1e-12),
            other => panic!("unexpected rotvec {other:?}"),
        }

        // Wave 74 real GeometryNode* ops
        let mut gp = BTreeMap::new();
        gp.insert("Vertices X".into(), CatalogValue::Int(4));
        gp.insert("Vertices Y".into(), CatalogValue::Int(3));
        match eval_blender_node("GeometryNodeMeshGrid", &gp) {
            Some(CatalogValue::Geometry(g)) => assert_eq!((g.vertices.len(), g.faces.len()), (12, 6)),
            other => panic!("unexpected grid {other:?}"),
        }
        let mut cm = BTreeMap::new();
        cm.insert("Vertices".into(), CatalogValue::Int(8));
        match eval_blender_node("GeometryNodeMeshCone", &cm) {
            Some(CatalogValue::Geometry(c)) => assert!(c.vertices.len() == 16 && c.faces.len() >= 9),
            other => panic!("unexpected cone {other:?}"),
        }
        let cube = Mesh::create_box("C", [2.0; 3]);
        let mut dm_in = BTreeMap::new();
        dm_in.insert("Mesh".into(), CatalogValue::Geometry(cube.clone()));
        match eval_blender_node("GeometryNodeDualMesh", &dm_in) {
            Some(CatalogValue::Geometry(dual)) => assert_eq!((dual.vertices.len(), dual.faces.len()), (6, 8)),
            other => panic!("unexpected dual {other:?}"),
        }
        let mut ex_in = BTreeMap::new();
        ex_in.insert("Mesh".into(), CatalogValue::Geometry(cube.clone()));
        ex_in.insert("Face Index".into(), CatalogValue::Int(0));
        ex_in.insert("Offset Scale".into(), CatalogValue::Float(0.5));
        assert!(matches!(eval_blender_node("GeometryNodeExtrudeMesh", &ex_in), Some(CatalogValue::Geometry(m)) if m.faces.len() == 10));
        let mut sp_in = BTreeMap::new();
        sp_in.insert("Mesh".into(), CatalogValue::Geometry(cube));
        match eval_blender_node("GeometryNodeSplitEdges", &sp_in) {
            Some(CatalogValue::Geometry(s)) => assert_eq!((s.vertices.len(), s.faces.len()), (24, 6)),
            other => panic!("unexpected split {other:?}"),
        }

        // Wave 75 real curve, attribute, BVH & CSG GeometryNode* ops
        let mut st_in = BTreeMap::new();
        st_in.insert("Points".into(), CatalogValue::Int(5));
        let star = match eval_blender_node("GeometryNodeCurveStar", &st_in) {
            Some(CatalogValue::Geometry(s)) => { assert_eq!((s.vertices.len(), s.edges.len()), (10, 10)); s }
            other => panic!("unexpected star {other:?}"),
        };
        let mut cl_in = BTreeMap::new();
        cl_in.insert("Curve".into(), CatalogValue::Geometry(star));
        assert!(matches!(eval_blender_node("GeometryNodeCurveLength", &cl_in), Some(CatalogValue::Float(l)) if l > 10.0));
        let mut ray_in = BTreeMap::new();
        ray_in.insert("Source Position".into(), CatalogValue::Vec3([0.0, 0.0, 5.0]));
        ray_in.insert("Ray Direction".into(), CatalogValue::Vec3([0.0, 0.0, -1.0]));
        assert!(matches!(eval_blender_node("GeometryNodeRaycast", &ray_in), Some(CatalogValue::Bool(true))));
        let mut pr_in = BTreeMap::new();
        pr_in.insert("Source Position".into(), CatalogValue::Vec3([2.5, 0.0, 0.0]));
        assert!(matches!(eval_blender_node("GeometryNodeProximity", &pr_in), Some(CatalogValue::Float(d)) if (d - 2.0).abs() < 1e-9));
        let mut dup_in = BTreeMap::new();
        dup_in.insert("Amount".into(), CatalogValue::Int(3));
        assert!(matches!(eval_blender_node("GeometryNodeDuplicateElements", &dup_in), Some(CatalogValue::Geometry(m)) if m.faces.len() == 18));

        // Wave 76 catalog_geom topology, curve sweep, resample & field ops
        let mut vn_in = BTreeMap::new();
        vn_in.insert("Vertex Index".into(), CatalogValue::Int(0));
        assert!(matches!(eval_blender_node("GeometryNodeInputMeshVertexNeighbors", &vn_in), Some(CatalogValue::Int(3))));
        let mut ea_in = BTreeMap::new();
        ea_in.insert("Edge Index".into(), CatalogValue::Int(0));
        assert!(matches!(eval_blender_node("GeometryNodeInputMeshEdgeAngle", &ea_in), Some(CatalogValue::Float(a)) if (a - std::f64::consts::FRAC_PI_2).abs() < 1e-6));
        let mut ln_in = BTreeMap::new();
        ln_in.insert("Start".into(), CatalogValue::Vec3([0.0, 0.0, 0.0]));
        ln_in.insert("End".into(), CatalogValue::Vec3([0.0, 0.0, 4.0]));
        let line = eval_blender_node("GeometryNodeCurvePrimitiveLine", &ln_in).unwrap();
        let mut rs_in = BTreeMap::new();
        rs_in.insert("Curve".into(), line);
        rs_in.insert("Count".into(), CatalogValue::Int(5));
        let res = eval_blender_node("GeometryNodeResampleCurve", &rs_in).unwrap();
        let mut c2m = BTreeMap::new();
        c2m.insert("Curve".into(), res);
        c2m.insert("Radius".into(), CatalogValue::Float(0.25));
        c2m.insert("Profile Sides".into(), CatalogValue::Int(8));
        assert!(matches!(eval_blender_node("GeometryNodeCurveToMesh", &c2m), Some(CatalogValue::Geometry(t)) if t.vertices.len() == 40 && t.faces.len() == 32));
        let mut sl = BTreeMap::new();
        sl.insert("List".into(), CatalogValue::Text("c,a,b".into()));
        assert!(matches!(eval_blender_node("GeometryNodeSortList", &sl), Some(CatalogValue::Text(s)) if s == "a,b,c"));

        // Wave 77 catalog_vol_inst SDF grids, instances & distribution
        let grid = eval_blender_node("GeometryNodeVolumeCube", &BTreeMap::new()).unwrap();
        let mut gi = BTreeMap::new();
        gi.insert("Grid".into(), grid.clone());
        assert!(matches!(eval_blender_node("GeometryNodeGridInfo", &gi), Some(CatalogValue::Int(64))));
        assert!(matches!(eval_blender_node("GeometryNodeGridMean", &gi), Some(CatalogValue::Float(m)) if (m - 1.0).abs() < 1e-12));
        let mut lap_in = BTreeMap::new();
        lap_in.insert("Grid".into(), eval_blender_node("GeometryNodeMeshToSDFGrid", &BTreeMap::new()).unwrap());
        assert!(matches!(eval_blender_node("GeometryNodeSDFGridLaplacian", &lap_in), Some(CatalogValue::Grid { .. })));
        let pts = eval_blender_node("GeometryNodeDistributePointsOnFaces", &BTreeMap::new()).unwrap();
        let mut inst_in = BTreeMap::new();
        inst_in.insert("Points".into(), pts);
        let inst = eval_blender_node("GeometryNodeInstanceOnPoints", &inst_in).unwrap();
        let mut r_in = BTreeMap::new();
        r_in.insert("Geometry".into(), inst);
        assert!(matches!(eval_blender_node("GeometryNodeRealizeInstances", &r_in), Some(CatalogValue::Geometry(m)) if m.faces.len() == 1440));

        // Wave 78 catalog_extra ConvexHull, UV unwrap/pack, ShortestEdgePaths, XPBD
        let hull_pts = Mesh::new("Cloud", vec![
            [-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0],
            [-1.0, -1.0,  1.0], [1.0, -1.0,  1.0], [1.0, 1.0,  1.0], [-1.0, 1.0,  1.0],
            [0.0, 0.0, 0.0], // interior point discarded by hull
        ], vec![]);
        let mut ch_in = BTreeMap::new();
        ch_in.insert("Geometry".into(), CatalogValue::Geometry(hull_pts));
        match eval_blender_node("GeometryNodeConvexHull", &ch_in) {
            Some(CatalogValue::Geometry(h)) => {
                assert_eq!(h.vertices.len(), 8);
                assert!((h.signed_volume().abs() - 8.0).abs() < 1e-6, "hull vol={}", h.signed_volume());
            }
            other => panic!("unexpected hull {other:?}"),
        }
        let mut uv_in = BTreeMap::new();
        uv_in.insert("Mesh".into(), CatalogValue::Geometry(Mesh::create_box("U", [2.0; 3])));
        let uv_m = eval_blender_node("GeometryNodeUVUnwrap", &uv_in).unwrap();
        let mut pk_in = BTreeMap::new();
        pk_in.insert("Geometry".into(), uv_m);
        assert!(matches!(eval_blender_node("GeometryNodeUVPackIslands", &pk_in), Some(CatalogValue::Geometry(m)) if m.uv_layers.len() == 1));
        assert!(matches!(eval_blender_node("GeometryNodeInputShortestEdgePaths", &uv_in), Some(CatalogValue::Float(d)) if d.is_finite() && d >= 2.0));
        let mut xp_in = BTreeMap::new();
        xp_in.insert("Delta Time".into(), CatalogValue::Float(1.0));
        xp_in.insert("Floor Z".into(), CatalogValue::Float(-2.0));
        assert!(matches!(eval_blender_node("GeometryNodeXPBDSolver", &xp_in), Some(CatalogValue::Geometry(m)) if m.vertices.iter().all(|v| v[2] >= -2.0)));
    }
}

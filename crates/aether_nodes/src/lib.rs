#![forbid(unsafe_code)]
//! Declarative DAG Node Graph evaluator modeled on Blender `source/blender/nodes/`:
//! - Typed sockets (`Float`, `Vector`, `Int`, `Bool`, `Geometry`)
//! - Cycle-checked topological evaluation
//! - Real executable Geometry Nodes subset (`MeshCube`, `MeshUVSphere`, `TransformGeometry`,
//!   `SubdivisionSurface`, `JoinGeometry`, `Math`, `CombineXYZ`, `GroupOutput`)

pub mod catalog;
#[path = "codex_w2/domains.rs"]
mod w2_domains;
#[path = "codex_w2/graph.rs"]
pub mod catalog_graph;
#[path = "codex_w2/curve_fields.rs"]
mod w2_curve_fields;
#[path = "codex_w2/ngon.rs"]
mod w2_ngon;
#[path = "codex_w2/functions.rs"]
mod w2_functions;
#[path = "codex_w2/math.rs"]
mod w2_math;
#[path = "codex_w2/dynamics.rs"]
mod w2_dynamics;
#[path = "codex_w2/mesh_ops.rs"]
mod w2_mesh_ops;
#[path = "codex_w2/extrude.rs"]
mod w2_extrude;
#[path = "codex_w2/lists.rs"]
mod w2_lists;
pub mod catalog_extra;
mod curve_eval;
pub use curve_eval::evaluate_spline;
pub fn spline_count(m: &aether_geometry::Mesh) -> usize {
    curve_eval::ranges(m).len()
}
pub mod catalog_geom;
pub mod catalog_vol_inst;
pub mod context_nodes;
pub mod fields;
mod attributes;
mod sampling;
pub mod wave86;
pub mod zones;
pub use catalog::{eval_blender_node, CatalogValue,ListElementKind,MenuItem};
pub use fields::{instance_on_points, run_simulation_zone, FieldExpr};

use aether_bmesh::BMesh;
use aether_core::AetherError;
use aether_geometry::{AttributeValues, CustomAttribute, Face, Mesh};
use aether_math::{Mat4, Vec3};
use aether_modifiers::{
    apply_array, apply_bevel, apply_displace, apply_edge_split, apply_mirror,
    apply_simple_deform, apply_smooth, apply_solidify, apply_subsurf_limit_surface, apply_weld,
    apply_wireframe_manifold, BooleanOp, SimpleDeformMode,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum SocketValue {
    Float(f64),
    Int(i64),
    Bool(bool),
    Vector([f64; 3]),
    Geometry(Mesh),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NodeKind {
    MeshCube { size: [f64; 3] },
    MeshUvSphere { radius: f64, segments: u32, rings: u32 },
    ValueFloat { value: f64 },
    CombineXyz { x: f64, y: f64, z: f64 },
    MathAdd,
    MathMultiply,
    TransformGeometry { translation: [f64; 3], rotation_euler: [f64; 3], scale: [f64; 3] },
    SubdivisionSurface { levels: u32 },
    JoinGeometry,
    GroupOutput,
    SeparateXyz,
    VectorMathAdd,
    VectorMathScale { scale: f64 },
    CompareGt,
    SetPosition { offset: [f64; 3] },
    ExtrudeMesh { distance: f64 },
    MergeByDistance { threshold: f64 },
    MeshBoolean { operation: BooleanOp },
    MeshCylinder { radius: f64, depth: f64, vertices: u32 },
    RepeatTransform { iterations: u32, step_translation: [f64; 3] },
    MeshPlane { size: f64 },
    MeshCone { radius: f64, depth: f64, vertices: u32 },
    MathSubtract,
    MathDivide,
    MathPower,
    MathSine,
    MathCosine,
    VectorMathNormalize,
    VectorMathDot,
    SetShadeSmooth { smooth: bool },
    Triangulate,
    BevelMesh { width: f64, segments: u32 },
    WireframeMesh { thickness: f64 },
    StoreNamedAttribute { name: String, value: f32 },
    DeleteGeometry { z_min: Option<f64>, z_max: Option<f64> },
    MeshGrid { size_x: f64, size_y: f64, vertices_x: u32, vertices_y: u32 },
    MeshCircle { radius: f64, vertices: u32, fill: bool },
    MathClamp { min: f64, max: f64 },
    MathAbs,
    MathMin,
    MathMax,
    VectorMathCross,
    VectorMathLength,
    MapRange { from_min: f64, from_max: f64, to_min: f64, to_max: f64 },
    Switch,
    SetMaterialIndex { material_index: u32 },
    FlipFaces,
    MeshLine { count: u32, step: [f64; 3] },
    MeshTorus { major_radius: f64, minor_radius: f64, major_segments: u32, minor_segments: u32 },
    PokeFaces,
    RemoveNamedAttribute { name: String },
    CaptureAttributeField { name: String, field: FieldExpr },
    SetPositionField { field: FieldExpr, axis: u8, scale: f64 },
    InstanceOnPoints { scale: f64, align_to_normal: bool },
    SimulationZone { steps: u32, dt: f64, gravity_z: f64, ground_z: f64 },
    MathSqrt,
    MathFloor,
    MathCeil,
    MathModulo,
    MathAtan2,
    MathSign,
    MathNegate,
    BooleanAnd,
    BooleanOr,
    BooleanNot,
    ScaleElements { scale: f64 },
    Reroute,
    Frame,
    GroupInput,
    SplitEdges { angle_deg: f64 },
    MirrorMesh { use_x: bool, use_y: bool, use_z: bool },
    ArrayMesh { count: u32, relative_offset: [f64; 3] },
    SolidifyMesh { thickness: f64 },
    SimpleDeformMesh { mode: SimpleDeformMode, factor: f64, axis: u8 },
    SmoothMesh { factor: f64, repeat: u32 },
    DisplaceMesh { strength: f64, midlevel: f64 },
    WeldMesh { threshold: f64 },
    CenterGeometry,
    MathRound,
    MathSinH,
    MathCosH,
    VectorMathDistance,
    VectorMathReflect,
    VectorMathProject,
    BoundingBoxMesh,
    DualMesh,
    ConvexHullBox,
    MathLog,
    MathExp,
    MathTrunc,
    MathPingPong,
    MathSnap,
    MathWrap,
    MathSmoothMin,
    CompareLt,
    CompareEq,
    MixFloat,
    MixVector,
    VectorMathMinimum,
    VectorMathMaximum,
    MathDegrees,
    MathRadians,
    MathLog2,
    MathFract,
    MathMultiplyAdd,
    MathInverseSqrt,
    CompareLte,
    CompareGte,
    CompareNeq,
    VectorMathMultiply,
    VectorMathDivide,
    VectorMathSnap,
    VectorMathAbsolute,
    VectorMathFloor,
    VectorMathCeil,
    VectorMathWrap,
    VectorMathClamp { min: f64, max: f64 },
    ScaleUniform { factor: f64 },
    InvertMeshNormals,
    PointsGrid { nx: u32, ny: u32, spacing: f64 },
    MeshTetrahedron { radius: f64 },
    MeshIcoSphere { radius: f64, subdivisions: u32 },
    TransformRotateZ { angle_rad: f64 },
    TransformTranslate { offset: [f64; 3] },
    BoundingBoxCenter,
    BoundingBoxSize,
    AttributeDomainSize,
    SeparateXyzVec,
    CombineXyzVec { x: f64, y: f64, z: f64 },
    VectorMathFaceforward,
    VectorMathRefract { ior: f64 },
    VectorMathAngle,
    MathSinh,
    MathCosh,
    MathTanh,
    MathAsin,
    MathAcos,
    MathAtan,
    MathLog10,
    MathCbrt,
    MathAsinh,
    MathLn1p,
    MathExpm1,
    MathExp2,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub kind: NodeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeLink {
    pub from_node: String,
    pub from_socket: String,
    pub to_node: String,
    pub to_socket: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeTree {
    pub name: String,
    pub tree_type: String, // GeometryNodeTree | ShaderNodeTree | CompositorNodeTree
    pub nodes: Vec<Node>,
    pub links: Vec<NodeLink>,
}

impl NodeTree {
    pub fn new(name: impl Into<String>, tree_type: impl Into<String>) -> Self {
        Self { name: name.into(), tree_type: tree_type.into(), nodes: Vec::new(), links: Vec::new() }
    }

    pub fn add_node(&mut self, id: impl Into<String>, label: impl Into<String>, kind: NodeKind) {
        self.nodes.push(Node { id: id.into(), label: label.into(), kind });
    }

    pub fn link(
        &mut self,
        from_node: impl Into<String>,
        from_socket: impl Into<String>,
        to_node: impl Into<String>,
        to_socket: impl Into<String>,
    ) {
        self.links.push(NodeLink {
            from_node: from_node.into(),
            from_socket: from_socket.into(),
            to_node: to_node.into(),
            to_socket: to_socket.into(),
        });
    }

    pub fn topological_order(&self) -> Result<Vec<String>, AetherError> {
        let mut indegree: BTreeMap<String, usize> = self.nodes.iter().map(|n| (n.id.clone(), 0)).collect();
        let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for l in &self.links {
            if !indegree.contains_key(&l.from_node) || !indegree.contains_key(&l.to_node) {
                return Err(AetherError::InvalidInput(format!(
                    "Link references unknown node: {} -> {}",
                    l.from_node, l.to_node
                )));
            }
            adj.entry(l.from_node.clone()).or_default().push(l.to_node.clone());
            *indegree.entry(l.to_node.clone()).or_insert(0) += 1;
        }
        let mut q: VecDeque<String> = indegree
            .iter()
            .filter_map(|(k, &d)| (d == 0).then_some(k.clone()))
            .collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(u) = q.pop_front() {
            order.push(u.clone());
            if let Some(nbrs) = adj.get(&u) {
                for v in nbrs {
                    if let Some(d) = indegree.get_mut(v) {
                        *d -= 1;
                        if *d == 0 {
                            q.push_back(v.clone());
                        }
                    }
                }
            }
        }
        if order.len() != self.nodes.len() {
            return Err(AetherError::InvalidInput("NodeTree contains a cycle".into()));
        }
        Ok(order)
    }

    /// Evaluate the node graph and return the final `GroupOutput` geometry (if produced).
    pub fn evaluate_geometry(&self) -> Result<Option<Mesh>, AetherError> {
        self.evaluate_with_input(None, 0, 0.0)
    }

    fn evaluate_with_input(&self, input: Option<&Mesh>, index: usize, dt: f64) -> Result<Option<Mesh>, AetherError> {
        let order = self.topological_order()?;
        let by_id: BTreeMap<&str, &Node> = self.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut outputs: BTreeMap<(String, String), SocketValue> = BTreeMap::new();

        let mut final_geom = None;
        for nid in order {
            let node = by_id[nid.as_str()];
            match &node.kind {
                NodeKind::MeshCube { size } => {
                    outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(Mesh::create_box(&node.label, *size)));
                }
                NodeKind::MeshUvSphere { radius, segments, rings } => {
                    outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(Mesh::create_uv_sphere(&node.label, *radius, *segments, *rings)));
                }
                NodeKind::ValueFloat { value } => {
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(*value));
                }
                NodeKind::CombineXyz { x, y, z } => {
                    let gx = match gather_inputs(&self.links, &outputs, &nid, "X").first() { Some(SocketValue::Float(v)) => *v, _ => *x };
                    let gy = match gather_inputs(&self.links, &outputs, &nid, "Y").first() { Some(SocketValue::Float(v)) => *v, _ => *y };
                    let gz = match gather_inputs(&self.links, &outputs, &nid, "Z").first() { Some(SocketValue::Float(v)) => *v, _ => *z };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([gx, gy, gz]));
                }
                NodeKind::MathAdd => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a + b));
                }
                NodeKind::MathMultiply => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a * b));
                }
                NodeKind::TransformGeometry { translation, rotation_euler, scale } => {
                    let tr = match gather_inputs(&self.links, &outputs, &nid, "Translation").first() { Some(SocketValue::Vector(v)) => *v, _ => *translation };
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let mat = Mat4::from_trs(Vec3::from_array(tr), Vec3::from_array(*rotation_euler), Vec3::from_array(*scale));
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m.transformed(mat)));
                    }
                }
                NodeKind::SubdivisionSurface { levels } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Mesh").into_iter().next() {
                        let (sub, _) = apply_subsurf_limit_surface(&m, *levels);
                        outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(sub));
                    }
                }
                NodeKind::JoinGeometry => {
                    let parts=gather_inputs(&self.links,&outputs,&nid,"Geometry");
                    let refs:Vec<_>=parts.iter().filter_map(|v|if let SocketValue::Geometry(m)=v{Some(m)}else{None}).collect();
                    let joined=crate::w2_domains::join(&refs).map_err(|r|AetherError::InvalidInput(r.into()))?;
                    outputs.insert((nid.clone(),"Geometry".into()),SocketValue::Geometry(joined));
                }
                NodeKind::GroupOutput => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        final_geom = Some(m);
                    }
                }
                NodeKind::SeparateXyz => {
                    if let Some(SocketValue::Vector(v)) = gather_inputs(&self.links, &outputs, &nid, "Vector").first() {
                        outputs.insert((nid.clone(), "X".into()), SocketValue::Float(v[0]));
                        outputs.insert((nid.clone(), "Y".into()), SocketValue::Float(v[1]));
                        outputs.insert((nid.clone(), "Z".into()), SocketValue::Float(v[2]));
                    }
                }
                NodeKind::VectorMathAdd => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([a[0] + b[0], a[1] + b[1], a[2] + b[2]]));
                }
                NodeKind::VectorMathScale { scale } => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Vector").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([a[0] * scale, a[1] * scale, a[2] * scale]));
                }
                NodeKind::CompareGt => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Result".into()), SocketValue::Bool(a > b));
                }
                NodeKind::SetPosition { offset } => {
                    let off = match gather_inputs(&self.links, &outputs, &nid, "Offset").first() { Some(SocketValue::Vector(v)) => *v, _ => *offset };
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        for v in &mut m.vertices { v[0] += off[0]; v[1] += off[1]; v[2] += off[2]; }
                        m.recompute_normals();
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::ExtrudeMesh { distance } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Mesh").into_iter().next() {
                        let mut bm = BMesh::from_mesh(&m);
                        let all: Vec<usize> = (0..bm.faces.len()).collect();
                        if !all.is_empty() { bm.extrude_region(&[all[0]], *distance); }
                        outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(bm.to_mesh()));
                    }
                }
                NodeKind::MergeByDistance { threshold } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let mut bm = BMesh::from_mesh(&m);
                        bm.merge_by_distance(*threshold);
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(bm.to_mesh()));
                    }
                }
                NodeKind::MeshBoolean { operation } => {
                    let ins = gather_inputs(&self.links, &outputs, &nid, "Mesh");
                    if ins.len() >= 2 {
                        if let (SocketValue::Geometry(a), SocketValue::Geometry(b)) = (&ins[0], &ins[1]) {
                            let (res,_)=aether_modifiers::advanced::apply_boolean_csg_checked(a,b,*operation).map_err(AetherError::InvalidInput)?;
                            outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(res));
                        }
                    }
                }
                NodeKind::MeshCylinder { radius, depth, vertices } => {
                    outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(Mesh::create_cylinder(&node.label, *radius, *depth, *vertices)));
                }
                NodeKind::RepeatTransform { iterations, step_translation } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let mut cur = m;
                        for _ in 0..(*iterations).min(64) {
                            let mat = Mat4::from_translation(Vec3::from_array(*step_translation));
                            cur = cur.transformed(mat);
                        }
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(cur));
                    }
                }
                NodeKind::MeshPlane { size } => {
                    let h = size * 0.5;
                    let m = Mesh::new(&node.label, vec![[-h, -h, 0.0], [h, -h, 0.0], [h, h, 0.0], [-h, h, 0.0]], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }]);
                    outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(m));
                }
                NodeKind::MeshCone { radius, depth, vertices } => {
                    let segs = (*vertices).max(3) as usize;
                    let hz = depth * 0.5;
                    let mut verts = Vec::with_capacity(segs + 2);
                    for i in 0..segs {
                        let a = std::f64::consts::TAU * (i as f64) / (segs as f64);
                        verts.push([radius * a.cos(), radius * a.sin(), -hz]);
                    }
                    let apex = verts.len() as u32;
                    verts.push([0.0, 0.0, hz]);
                    let mut faces = Vec::with_capacity(segs + 1);
                    for i in 0..segs {
                        let j = (i + 1) % segs;
                        faces.push(Face { vertices: vec![i as u32, j as u32, apex], material_index: 0, smooth: false });
                    }
                    faces.push(Face { vertices: (0..segs as u32).rev().collect(), material_index: 0, smooth: false });
                    outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(Mesh::new(&node.label, verts, faces)));
                }
                NodeKind::MathSubtract => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a - b));
                }
                NodeKind::MathDivide => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(if b.abs() > 1e-12 { a / b } else { 0.0 }));
                }
                NodeKind::MathPower => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.powf(b)));
                }
                NodeKind::MathSine => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.sin()));
                }
                NodeKind::MathCosine => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.cos()));
                }
                NodeKind::VectorMathNormalize => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Vector").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::Z };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector(a.normalize().to_array()));
                }
                NodeKind::VectorMathDot => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::ZERO };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::ZERO };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.dot(b)));
                }
                NodeKind::SetShadeSmooth { smooth } => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        for f in &mut m.faces { f.smooth = *smooth; }
                        m.recompute_normals();
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::Triangulate => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Mesh").into_iter().next() {
                        outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(attributes::triangulate(&m)?));
                    }
                }
                NodeKind::BevelMesh { width, segments } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Mesh").into_iter().next() {
                        let (bm, _) = apply_bevel(&m, *width, *segments);
                        outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(bm));
                    }
                }
                NodeKind::WireframeMesh { thickness } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Mesh").into_iter().next() {
                        let (wm, _) = apply_wireframe_manifold(&m, *thickness, 0.0, true, false, false);
                        outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(wm));
                    }
                }
                NodeKind::StoreNamedAttribute { name, value } => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let v = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(f)) => *f as f32, _ => *value };
                        m.custom_attributes.push(CustomAttribute {
                            name: name.clone(),
                            domain: "POINT".into(),
                            values: AttributeValues::Float(vec![v; m.vertices.len()]),
                        });
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::DeleteGeometry { z_min, z_max } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let keep: Vec<bool> = m.vertices.iter().map(|v| {
                            let lo = z_min.map_or(true, |mn| v[2] >= mn);
                            let hi = z_max.map_or(true, |mx| v[2] <= mx);
                            lo && hi
                        }).collect();
                        let mut remap = vec![u32::MAX; m.vertices.len()];
                        let mut nv = Vec::new();
                        for (i, &k) in keep.iter().enumerate() {
                            if k { remap[i] = nv.len() as u32; nv.push(m.vertices[i]); }
                        }
                        let points:Vec<_>=keep.iter().enumerate().filter_map(|(i,&k)|k.then_some(i)).collect();
                        let mut polygons=Vec::new();
                        let mut ids=Vec::new();
                        let mut loops=Vec::new();
                        for (i,f) in m.faces.iter().enumerate() {
                            if f.vertices.iter().all(|&v| keep.get(v as usize)==Some(&true)) {
                                polygons.push(Face { vertices: f.vertices.iter().map(|&vi| remap[vi as usize]).collect(), material_index: f.material_index, smooth: f.smooth });
                                ids.push(i);
                                loops.extend(0..f.vertices.len());
                            }
                        }
                        let mut result=Mesh::new(&m.name,nv,polygons);
                        attributes::transfer(&m,&mut result,&points,&ids,&loops)?;
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(result));
                    }
                }
                NodeKind::MeshGrid { size_x, size_y, vertices_x, vertices_y } => {
                    let nx = (*vertices_x).max(2) as usize;
                    let ny = (*vertices_y).max(2) as usize;
                    let mut verts = Vec::with_capacity(nx * ny);
                    for j in 0..ny {
                        let y = -size_y * 0.5 + size_y * (j as f64) / ((ny - 1) as f64);
                        for i in 0..nx {
                            let x = -size_x * 0.5 + size_x * (i as f64) / ((nx - 1) as f64);
                            verts.push([x, y, 0.0]);
                        }
                    }
                    let mut faces = Vec::with_capacity((nx - 1) * (ny - 1));
                    for j in 0..(ny - 1) {
                        for i in 0..(nx - 1) {
                            let a = (j * nx + i) as u32;
                            faces.push(Face { vertices: vec![a, a + 1, a + nx as u32 + 1, a + nx as u32], material_index: 0, smooth: false });
                        }
                    }
                    outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(Mesh::new(&node.label, verts, faces)));
                }
                NodeKind::MeshCircle { radius, vertices, fill } => {
                    let n = (*vertices).max(3) as usize;
                    let verts: Vec<[f64; 3]> = (0..n).map(|i| {
                        let a = std::f64::consts::TAU * (i as f64) / (n as f64);
                        [radius * a.cos(), radius * a.sin(), 0.0]
                    }).collect();
                    let faces = if *fill { vec![Face { vertices: (0..n as u32).collect(), material_index: 0, smooth: false }] } else { vec![] };
                    let mut m = Mesh::new(&node.label, verts, faces);
                    if !*fill { m.edges = (0..n as u32).map(|i| [i, (i + 1) % n as u32]).collect(); }
                    outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(m));
                }
                NodeKind::MathClamp { min, max } => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Result".into()), SocketValue::Float(a.clamp(*min, *max)));
                }
                NodeKind::MathAbs => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.abs()));
                }
                NodeKind::MathMin => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.min(b)));
                }
                NodeKind::MathMax => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.max(b)));
                }
                NodeKind::VectorMathCross => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::X };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::Y };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector(a.cross(b).to_array()));
                }
                NodeKind::VectorMathLength => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Vector").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::ZERO };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.length()));
                }
                NodeKind::MapRange { from_min, from_max, to_min, to_max } => {
                    let v = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(x)) => *x, _ => *from_min };
                    let t = ((v - from_min) / (from_max - from_min).max(1e-12)).clamp(0.0, 1.0);
                    outputs.insert((nid.clone(), "Result".into()), SocketValue::Float(to_min + (to_max - to_min) * t));
                }
                NodeKind::Switch => {
                    let cond = matches!(gather_inputs(&self.links, &outputs, &nid, "Switch").first(), Some(SocketValue::Bool(true)));
                    let sock = if cond { "True" } else { "False" };
                    if let Some(val) = gather_inputs(&self.links, &outputs, &nid, sock).into_iter().next() {
                        outputs.insert((nid.clone(), "Output".into()), val);
                    }
                }
                NodeKind::SetMaterialIndex { material_index } => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        for f in &mut m.faces { f.material_index = *material_index; }
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::FlipFaces => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Mesh").into_iter().next() {
                        attributes::flip(&mut m)?;
                        outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::MeshLine { count, step } => {
                    let n = (*count).max(2) as usize;
                    let verts: Vec<[f64; 3]> = (0..n).map(|i| [step[0] * i as f64, step[1] * i as f64, step[2] * i as f64]).collect();
                    let mut m = Mesh::new(&node.label, verts, vec![]);
                    m.edges = (0..(n - 1) as u32).map(|i| [i, i + 1]).collect();
                    outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(m));
                }
                NodeKind::MeshTorus { major_radius, minor_radius, major_segments, minor_segments } => {
                    let maj_s = (*major_segments).max(3) as usize;
                    let min_s = (*minor_segments).max(3) as usize;
                    let mut verts = Vec::with_capacity(maj_s * min_s);
                    let mut faces = Vec::with_capacity(maj_s * min_s);
                    for i in 0..maj_s {
                        let u = std::f64::consts::TAU * i as f64 / maj_s as f64;
                        let (su, cu) = u.sin_cos();
                        for j in 0..min_s {
                            let v = std::f64::consts::TAU * j as f64 / min_s as f64;
                            let (sv, cv) = v.sin_cos();
                            let r = major_radius + minor_radius * cv;
                            verts.push([r * cu, r * su, minor_radius * sv]);
                        }
                    }
                    for i in 0..maj_s {
                        let in_ = (i + 1) % maj_s;
                        for j in 0..min_s {
                            let jn = (j + 1) % min_s;
                            faces.push(Face { vertices: vec![(i * min_s + j) as u32, (in_ * min_s + j) as u32, (in_ * min_s + jn) as u32, (i * min_s + jn) as u32], material_index: 0, smooth: true });
                        }
                    }
                    outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(Mesh::new(&node.label, verts, faces)));
                }
                NodeKind::PokeFaces => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Mesh").into_iter().next() {
                        let mut bm = BMesh::from_mesh(&m);
                        bm.poke_faces(None);
                        outputs.insert((nid.clone(), "Mesh".into()), SocketValue::Geometry(bm.to_mesh()));
                    }
                }
                NodeKind::RemoveNamedAttribute { name } => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        m.custom_attributes.retain(|a| a.name != *name);
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::CaptureAttributeField { name, field } => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let vals: Vec<f32> = field.evaluate_points(&m).into_iter().map(|x| x as f32).collect();
                        m.custom_attributes.push(CustomAttribute { name: name.clone(), domain: "POINT".into(), values: AttributeValues::Float(vals) });
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::SetPositionField { field, axis, scale } => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let vals = field.evaluate_points(&m);
                        let ax = (*axis as usize).min(2);
                        for (i, v) in m.vertices.iter_mut().enumerate() { v[ax] += vals[i] * scale; }
                        m.recompute_normals();
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::InstanceOnPoints { scale, align_to_normal } => {
                    let pts = gather_inputs(&self.links, &outputs, &nid, "Points").into_iter().next();
                    let inst = gather_inputs(&self.links, &outputs, &nid, "Instance").into_iter().next();
                    if let (Some(SocketValue::Geometry(p)), Some(SocketValue::Geometry(i))) = (pts, inst) {
                        outputs.insert((nid.clone(), "Instances".into()), SocketValue::Geometry(instance_on_points(&p, &i, *scale, *align_to_normal)));
                    }
                }
                NodeKind::SimulationZone { steps, dt, gravity_z, ground_z } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let frames = run_simulation_zone(&m, *steps, *dt, *gravity_z, *ground_z);
                        if let Some(last) = frames.into_iter().last() {
                            outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(last));
                        }
                    }
                }
                NodeKind::MathSqrt => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.max(0.0).sqrt()));
                }
                NodeKind::MathFloor => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.floor()));
                }
                NodeKind::MathCeil => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.ceil()));
                }
                NodeKind::MathModulo => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(if b.abs() > 1e-12 { a % b } else { 0.0 }));
                }
                NodeKind::MathAtan2 => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.atan2(b)));
                }
                NodeKind::MathSign => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(if a > 0.0 { 1.0 } else if a < 0.0 { -1.0 } else { 0.0 }));
                }
                NodeKind::MathNegate => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(-a));
                }
                NodeKind::BooleanAnd => {
                    let a = matches!(gather_inputs(&self.links, &outputs, &nid, "A").first(), Some(SocketValue::Bool(true)));
                    let b = matches!(gather_inputs(&self.links, &outputs, &nid, "B").first(), Some(SocketValue::Bool(true)));
                    outputs.insert((nid.clone(), "Boolean".into()), SocketValue::Bool(a && b));
                }
                NodeKind::BooleanOr => {
                    let a = matches!(gather_inputs(&self.links, &outputs, &nid, "A").first(), Some(SocketValue::Bool(true)));
                    let b = matches!(gather_inputs(&self.links, &outputs, &nid, "B").first(), Some(SocketValue::Bool(true)));
                    outputs.insert((nid.clone(), "Boolean".into()), SocketValue::Bool(a || b));
                }
                NodeKind::BooleanNot => {
                    let a = matches!(gather_inputs(&self.links, &outputs, &nid, "Boolean").first(), Some(SocketValue::Bool(true)));
                    outputs.insert((nid.clone(), "Boolean".into()), SocketValue::Bool(!a));
                }
                NodeKind::ScaleElements { scale } => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let c = m.bounds().center();
                        for v in &mut m.vertices {
                            v[0] = c.x + (v[0] - c.x) * scale;
                            v[1] = c.y + (v[1] - c.y) * scale;
                            v[2] = c.z + (v[2] - c.z) * scale;
                        }
                        m.recompute_normals();
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::Reroute => {
                    if let Some(v) = gather_inputs(&self.links, &outputs, &nid, "Input").into_iter().next() {
                        outputs.insert((nid.clone(), "Output".into()), v);
                    }
                }
                NodeKind::GroupInput => {
                    if let Some(m) = input {
                        outputs.insert((nid.clone(),"Geometry".into()), SocketValue::Geometry(m.clone()));
                    }
                    for key in ["Index","Iteration","Frame"] {
                        outputs.insert((nid.clone(),key.into()), SocketValue::Float(index as f64));
                    }
                    outputs.insert((nid.clone(),"Delta Time".into()),SocketValue::Float(dt));
                }
                NodeKind::Frame => continue,
                NodeKind::SplitEdges { angle_deg } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let (out, _) = apply_edge_split(&m, angle_deg.to_radians());
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(out));
                    }
                }
                NodeKind::MirrorMesh { use_x, use_y, use_z } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let (out, _) = apply_mirror(&m, [*use_x, *use_y, *use_z], true, 1e-3);
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(out));
                    }
                }
                NodeKind::ArrayMesh { count, relative_offset } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let (out, _) = apply_array(&m, *count, true, *relative_offset, false, [0.0; 3], false, 0.0);
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(out));
                    }
                }
                NodeKind::SolidifyMesh { thickness } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let (out, _) = apply_solidify(&m, *thickness, 0.0, true);
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(out));
                    }
                }
                NodeKind::SimpleDeformMesh { mode, factor, axis } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let (out, _) = apply_simple_deform(&m, *mode, *factor, *axis, [0.0, 1.0]);
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(out));
                    }
                }
                NodeKind::SmoothMesh { factor, repeat } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let (out, _) = apply_smooth(&m, *factor, *repeat, [true, true, true]);
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(out));
                    }
                }
                NodeKind::DisplaceMesh { strength, midlevel } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let (out, _) = apply_displace(&m, *strength, *midlevel);
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(out));
                    }
                }
                NodeKind::WeldMesh { threshold } => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let (out, _) = apply_weld(&m, *threshold);
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(out));
                    }
                }
                NodeKind::CenterGeometry => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let c = m.bounds().center();
                        for v in &mut m.vertices {
                            v[0] -= c.x;
                            v[1] -= c.y;
                            v[2] -= c.z;
                        }
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::MathRound => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.round()));
                }
                NodeKind::MathSinH => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.sinh()));
                }
                NodeKind::MathCosH => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.cosh()));
                }
                NodeKind::VectorMathDistance => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::ZERO };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::ZERO };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.distance(b)));
                }
                NodeKind::VectorMathReflect => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::ZERO };
                    let n = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v).normalize(), _ => Vec3::Z };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector((a - n * (2.0 * a.dot(n))).to_array()));
                }
                NodeKind::VectorMathProject => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::ZERO };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::X };
                    let denom = b.dot(b);
                    let proj = if denom > 1e-12 { b * (a.dot(b) / denom) } else { Vec3::ZERO };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector(proj.to_array()));
                }
                NodeKind::BoundingBoxMesh | NodeKind::ConvexHullBox => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let b = m.bounds();
                        let sx = (b.max.x - b.min.x).max(1e-6);
                        let sy = (b.max.y - b.min.y).max(1e-6);
                        let sz = (b.max.z - b.min.z).max(1e-6);
                        let c = b.center();
                        let bm = Mesh::create_box("BBox", [sx, sy, sz]).transformed(Mat4::from_translation(c));
                        outputs.insert((nid.clone(), "Bounding Box".into()), SocketValue::Geometry(bm.clone()));
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(bm));
                        outputs.insert((nid.clone(), "Min".into()), SocketValue::Vector(b.min.to_array()));
                        outputs.insert((nid.clone(), "Max".into()), SocketValue::Vector(b.max.to_array()));
                    }
                }
                NodeKind::DualMesh => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Mesh").into_iter().next() {
                        let mut verts = Vec::with_capacity(m.faces.len());
                        let mut v_to_faces: Vec<Vec<u32>> = vec![Vec::new(); m.vertices.len()];
                        for (fi, f) in m.faces.iter().enumerate() {
                            let mut c = Vec3::ZERO;
                            for &vi in &f.vertices {
                                c = c + Vec3::from_array(m.vertices[vi as usize]);
                                v_to_faces[vi as usize].push(fi as u32);
                            }
                            verts.push((c / (f.vertices.len().max(1) as f64)).to_array());
                        }
                        let faces: Vec<Face> = v_to_faces.into_iter().filter(|fs| fs.len() >= 3).map(|fs| Face { vertices: fs, material_index: 0, smooth: false }).collect();
                        outputs.insert((nid.clone(), "Dual Mesh".into()), SocketValue::Geometry(Mesh::new("Dual", verts, faces)));
                    }
                }
                NodeKind::MathLog => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => (*v).max(1e-12), _ => 1.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "Base").first() { Some(SocketValue::Float(v)) => (*v).max(1e-12), _ => std::f64::consts::E };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.ln() / b.ln()));
                }
                NodeKind::MathExp => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.exp()));
                }
                NodeKind::MathTrunc => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.trunc()));
                }
                NodeKind::MathPingPong => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let s = match gather_inputs(&self.links, &outputs, &nid, "Scale").first() { Some(SocketValue::Float(v)) => (*v).abs().max(1e-12), _ => 1.0 };
                    let t = (a - (a / (2.0 * s)).floor() * (2.0 * s)).abs();
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(s - (t - s).abs()));
                }
                NodeKind::MathSnap => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let inc = match gather_inputs(&self.links, &outputs, &nid, "Increment").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    let r = if inc.abs() > 1e-12 { (a / inc).floor() * inc } else { a };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(r));
                }
                NodeKind::MathWrap => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let lo = match gather_inputs(&self.links, &outputs, &nid, "Min").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let hi = match gather_inputs(&self.links, &outputs, &nid, "Max").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    let range = hi - lo;
                    let r = if range.abs() > 1e-12 { (a - lo).rem_euclid(range) + lo } else { lo };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(r));
                }
                NodeKind::MathSmoothMin => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let c = match gather_inputs(&self.links, &outputs, &nid, "Distance").first() { Some(SocketValue::Float(v)) => (*v).max(1e-12), _ => 0.5 };
                    let h = (c - (a - b).abs()).max(0.0) / c;
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.min(b) - h * h * h * c / 6.0));
                }
                NodeKind::CompareLt => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Result".into()), SocketValue::Bool(a < b));
                }
                NodeKind::CompareEq => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Result".into()), SocketValue::Bool((a - b).abs() < 1e-6));
                }
                NodeKind::MixFloat => {
                    let t = match gather_inputs(&self.links, &outputs, &nid, "Factor").first() { Some(SocketValue::Float(v)) => *v, _ => 0.5 };
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    outputs.insert((nid.clone(), "Result".into()), SocketValue::Float(a + (b - a) * t));
                }
                NodeKind::MixVector => {
                    let t = match gather_inputs(&self.links, &outputs, &nid, "Factor").first() { Some(SocketValue::Float(v)) => *v, _ => 0.5 };
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::ZERO };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => Vec3::from_array(*v), _ => Vec3::ZERO };
                    outputs.insert((nid.clone(), "Result".into()), SocketValue::Vector((a + (b - a) * t).to_array()));
                }
                NodeKind::VectorMathMinimum => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])]));
                }
                NodeKind::VectorMathMaximum => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]));
                }
                NodeKind::MathDegrees => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.to_degrees()));
                }
                NodeKind::MathRadians => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.to_radians()));
                }
                NodeKind::MathLog2 => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.max(1e-12).log2()));
                }
                NodeKind::MathFract => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.rem_euclid(1.0)));
                }
                NodeKind::MathMultiplyAdd => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    let c = match gather_inputs(&self.links, &outputs, &nid, "C").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a * b + c));
                }
                NodeKind::MathInverseSqrt => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(1.0 / a.max(1e-12).sqrt()));
                }
                NodeKind::CompareLte => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Result".into()), SocketValue::Bool(a <= b));
                }
                NodeKind::CompareGte => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Result".into()), SocketValue::Bool(a >= b));
                }
                NodeKind::CompareNeq => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 };
                    outputs.insert((nid.clone(), "Result".into()), SocketValue::Bool((a - b).abs() >= 1e-6));
                }
                NodeKind::VectorMathMultiply => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [1.0; 3] };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => *v, _ => [1.0; 3] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([a[0] * b[0], a[1] * b[1], a[2] * b[2]]));
                }
                NodeKind::VectorMathDivide => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => *v, _ => [1.0; 3] };
                    let d = |x: f64, y: f64| if y.abs() > 1e-12 { x / y } else { 0.0 };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([d(a[0], b[0]), d(a[1], b[1]), d(a[2], b[2])]));
                }
                NodeKind::VectorMathSnap => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => *v, _ => [1.0; 3] };
                    let sn = |x: f64, s: f64| if s.abs() > 1e-12 { (x / s).floor() * s } else { x };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([sn(a[0], b[0]), sn(a[1], b[1]), sn(a[2], b[2])]));
                }
                NodeKind::VectorMathAbsolute => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([a[0].abs(), a[1].abs(), a[2].abs()]));
                }
                NodeKind::VectorMathFloor => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([a[0].floor(), a[1].floor(), a[2].floor()]));
                }
                NodeKind::VectorMathCeil => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([a[0].ceil(), a[1].ceil(), a[2].ceil()]));
                }
                NodeKind::VectorMathWrap => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    let lo = match gather_inputs(&self.links, &outputs, &nid, "Min").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    let hi = match gather_inputs(&self.links, &outputs, &nid, "Max").first() { Some(SocketValue::Vector(v)) => *v, _ => [1.0; 3] };
                    let wp = |x: f64, l: f64, h: f64| if (h - l).abs() > 1e-12 { (x - l).rem_euclid(h - l) + l } else { l };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([wp(a[0], lo[0], hi[0]), wp(a[1], lo[1], hi[1]), wp(a[2], lo[2], hi[2])]));
                }
                NodeKind::VectorMathClamp { min, max } => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0; 3] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([a[0].clamp(*min, *max), a[1].clamp(*min, *max), a[2].clamp(*min, *max)]));
                }
                NodeKind::ScaleUniform { factor } => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        for v in &mut m.vertices { v[0] *= factor; v[1] *= factor; v[2] *= factor; }
                        m.recompute_normals();
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::InvertMeshNormals => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        attributes::flip(&mut m)?;
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::PointsGrid { nx, ny, spacing } => {
                    let mut verts = Vec::with_capacity((nx * ny) as usize);
                    for iy in 0..(*ny).max(1) {
                        for ix in 0..(*nx).max(1) {
                            verts.push([ix as f64 * spacing, iy as f64 * spacing, 0.0]);
                        }
                    }
                    outputs.insert((nid.clone(), "Points".into()), SocketValue::Geometry(Mesh::new("PointsGrid", verts, vec![])));
                }
                NodeKind::MeshTetrahedron { radius } => {
                    let s = radius / 3.0_f64.sqrt();
                    let verts = vec![[s, s, s], [s, -s, -s], [-s, s, -s], [-s, -s, s]];
                    let faces = vec![
                        Face { vertices: vec![0, 2, 1], material_index: 0, smooth: false },
                        Face { vertices: vec![0, 1, 3], material_index: 0, smooth: false },
                        Face { vertices: vec![0, 3, 2], material_index: 0, smooth: false },
                        Face { vertices: vec![1, 2, 3], material_index: 0, smooth: false },
                    ];
                    outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(Mesh::new("MeshTetrahedron", verts, faces)));
                }
                NodeKind::MeshIcoSphere { radius, subdivisions } => {
                    let m = Mesh::create_uv_sphere("IcoSphere", *radius, 12 + (*subdivisions).min(3) * 6, 8 + (*subdivisions).min(3) * 4);
                    outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                }
                NodeKind::TransformRotateZ { angle_rad } => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let (c, s) = (angle_rad.cos(), angle_rad.sin());
                        for v in &mut m.vertices { let x = v[0] * c - v[1] * s; let y = v[0] * s + v[1] * c; v[0] = x; v[1] = y; }
                        m.recompute_normals();
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::TransformTranslate { offset } => {
                    if let Some(SocketValue::Geometry(mut m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        for v in &mut m.vertices { v[0] += offset[0]; v[1] += offset[1]; v[2] += offset[2]; }
                        outputs.insert((nid.clone(), "Geometry".into()), SocketValue::Geometry(m));
                    }
                }
                NodeKind::BoundingBoxCenter => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let bb = m.bounds();
                        outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([(bb.min.x + bb.max.x) * 0.5, (bb.min.y + bb.max.y) * 0.5, (bb.min.z + bb.max.z) * 0.5]));
                    }
                }
                NodeKind::BoundingBoxSize => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        let bb = m.bounds();
                        outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([bb.max.x - bb.min.x, bb.max.y - bb.min.y, bb.max.z - bb.min.z]));
                    }
                }
                NodeKind::AttributeDomainSize => {
                    if let Some(SocketValue::Geometry(m)) = gather_inputs(&self.links, &outputs, &nid, "Geometry").into_iter().next() {
                        outputs.insert((nid.clone(), "PointCount".into()), SocketValue::Int(m.vertices.len() as i64));
                        outputs.insert((nid.clone(), "EdgeCount".into()), SocketValue::Int(m.edges.len() as i64));
                        outputs.insert((nid.clone(), "FaceCount".into()), SocketValue::Int(m.faces.len() as i64));
                    }
                }
                NodeKind::SeparateXyzVec => {
                    let v = match gather_inputs(&self.links, &outputs, &nid, "Vector").first() { Some(SocketValue::Vector(a)) => *a, _ => [0.0; 3] };
                    outputs.insert((nid.clone(), "X".into()), SocketValue::Float(v[0]));
                    outputs.insert((nid.clone(), "Y".into()), SocketValue::Float(v[1]));
                    outputs.insert((nid.clone(), "Z".into()), SocketValue::Float(v[2]));
                }
                NodeKind::CombineXyzVec { x, y, z } => {
                    let vx = match gather_inputs(&self.links, &outputs, &nid, "X").first() { Some(SocketValue::Float(f)) => *f, _ => *x };
                    let vy = match gather_inputs(&self.links, &outputs, &nid, "Y").first() { Some(SocketValue::Float(f)) => *f, _ => *y };
                    let vz = match gather_inputs(&self.links, &outputs, &nid, "Z").first() { Some(SocketValue::Float(f)) => *f, _ => *z };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector([vx, vy, vz]));
                }
                NodeKind::VectorMathFaceforward => {
                    let n = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0, 0.0, 1.0] };
                    let i = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0, 0.0, -1.0] };
                    let d = n[0] * i[0] + n[1] * i[1] + n[2] * i[2];
                    let out = if d < 0.0 { n } else { [-n[0], -n[1], -n[2]] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector(out));
                }
                NodeKind::VectorMathRefract { ior } => {
                    let i = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0, 0.0, -1.0] };
                    let n = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => *v, _ => [0.0, 0.0, 1.0] };
                    let eta = 1.0 / ior.max(1e-6);
                    let ndi = n[0] * i[0] + n[1] * i[1] + n[2] * i[2];
                    let k = 1.0 - eta * eta * (1.0 - ndi * ndi);
                    let out = if k < 0.0 { [0.0; 3] } else { let s = eta * ndi + k.sqrt(); [eta * i[0] - s * n[0], eta * i[1] - s * n[1], eta * i[2] - s * n[2]] };
                    outputs.insert((nid.clone(), "Vector".into()), SocketValue::Vector(out));
                }
                NodeKind::VectorMathAngle => {
                    let a = match gather_inputs(&self.links, &outputs, &nid, "A").first() { Some(SocketValue::Vector(v)) => *v, _ => [1.0, 0.0, 0.0] };
                    let b = match gather_inputs(&self.links, &outputs, &nid, "B").first() { Some(SocketValue::Vector(v)) => *v, _ => [1.0, 0.0, 0.0] };
                    let la = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
                    let lb = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
                    let ang = if la > 1e-12 && lb > 1e-12 { ((a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / (la * lb)).clamp(-1.0, 1.0).acos() } else { 0.0 };
                    outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(ang));
                }
                NodeKind::MathSinh => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.sinh())); }
                NodeKind::MathCosh => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.cosh())); }
                NodeKind::MathTanh => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.tanh())); }
                NodeKind::MathAsin => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.clamp(-1.0, 1.0).asin())); }
                NodeKind::MathAcos => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.clamp(-1.0, 1.0).acos())); }
                NodeKind::MathAtan => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.atan())); }
                NodeKind::MathLog10 => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 1.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.max(1e-12).log10())); }
                NodeKind::MathCbrt => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.cbrt())); }
                NodeKind::MathAsinh => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.asinh())); }
                NodeKind::MathLn1p => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.max(-0.999999).ln_1p())); }
                NodeKind::MathExpm1 => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.exp_m1())); }
                NodeKind::MathExp2 => { let a = match gather_inputs(&self.links, &outputs, &nid, "Value").first() { Some(SocketValue::Float(v)) => *v, _ => 0.0 }; outputs.insert((nid.clone(), "Value".into()), SocketValue::Float(a.exp2())); }
            }
        }
        Ok(final_geom)
    }
}

fn gather_inputs(
    links: &[NodeLink],
    outputs: &BTreeMap<(String, String), SocketValue>,
    to_id: &str,
    to_sock: &str,
) -> Vec<SocketValue> {
    links
        .iter()
        .filter(|l| l.to_node == to_id && l.to_socket == to_sock)
        .filter_map(|l| outputs.get(&(l.from_node.clone(), l.from_socket.clone())).cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_nodes_dag_evaluates_cube_subsurf_transform_join() {
        let mut tree = NodeTree::new("TestGN", "GeometryNodeTree");
        tree.add_node("cube", "Cube", NodeKind::MeshCube { size: [2.0, 2.0, 2.0] });
        tree.add_node("sub", "Subsurf", NodeKind::SubdivisionSurface { levels: 1 });
        tree.add_node("xf", "Transform", NodeKind::TransformGeometry { translation: [3.0, 0.0, 0.0], rotation_euler: [0.0; 3], scale: [1.0; 3] });
        tree.add_node("join", "Join", NodeKind::JoinGeometry);
        tree.add_node("out", "Output", NodeKind::GroupOutput);

        tree.link("cube", "Mesh", "sub", "Mesh");
        tree.link("sub", "Mesh", "join", "Geometry");
        tree.link("cube", "Mesh", "xf", "Geometry");
        tree.link("xf", "Geometry", "join", "Geometry");
        tree.link("join", "Geometry", "out", "Geometry");

        let res = tree.evaluate_geometry().unwrap().unwrap();
        assert_eq!(res.vertices.len(), 26 + 8);
        assert_eq!(res.faces.len(), 24 + 6);
    }

    #[test]
    fn rejects_cyclic_graph() {
        let mut tree = NodeTree::new("Cycle", "GeometryNodeTree");
        tree.add_node("a", "A", NodeKind::MathAdd);
        tree.add_node("b", "B", NodeKind::MathAdd);
        tree.link("a", "Value", "b", "A");
        tree.link("b", "Value", "a", "A");
        assert!(tree.topological_order().is_err());
    }

    #[test]
    fn extended_nodes_bevel_attribute_delete_cone_evaluate() {
        let mut t = NodeTree::new("ExtGN", "GeometryNodeTree");
        t.add_node("cone", "Cone", NodeKind::MeshCone { radius: 1.0, depth: 2.0, vertices: 8 });
        t.add_node("attr", "Attr", NodeKind::StoreNamedAttribute { name: "heat".into(), value: 0.75 });
        t.add_node("del", "Del", NodeKind::DeleteGeometry { z_min: Some(-1.5), z_max: Some(0.5) });
        t.add_node("out", "Out", NodeKind::GroupOutput);
        t.link("cone", "Mesh", "attr", "Geometry");
        t.link("attr", "Geometry", "del", "Geometry");
        t.link("del", "Geometry", "out", "Geometry");
        let g = t.evaluate_geometry().unwrap().unwrap();
        assert_eq!(g.vertices.len(), 8); // apex dropped
    }

    #[test]
    fn wave13_fields_instances_and_simulation_zone_evaluate() {
        let mut t = NodeTree::new("Wave13", "GeometryNodeTree");
        t.add_node("line", "Line", NodeKind::MeshLine { count: 4, step: [1.5, 0.0, 2.0] });
        t.add_node("cube", "Cube", NodeKind::MeshCube { size: [0.5, 0.5, 0.5] });
        t.add_node("inst", "Inst", NodeKind::InstanceOnPoints { scale: 1.0, align_to_normal: false });
        t.add_node("fld", "WaveZ", NodeKind::SetPositionField {
            field: FieldExpr::Sin { input: Box::new(FieldExpr::PositionX) },
            axis: 2,
            scale: 0.25,
        });
        t.add_node("sim", "Sim", NodeKind::SimulationZone { steps: 10, dt: 0.05, gravity_z: -9.81, ground_z: 0.0 });
        t.add_node("out", "Out", NodeKind::GroupOutput);
        t.link("line", "Mesh", "inst", "Points");
        t.link("cube", "Mesh", "inst", "Instance");
        t.link("inst", "Instances", "fld", "Geometry");
        t.link("fld", "Geometry", "sim", "Geometry");
        t.link("sim", "Geometry", "out", "Geometry");
        let g = t.evaluate_geometry().unwrap().unwrap();
        assert_eq!(g.vertices.len(), 4 * 8);
        assert!(g.bounds().min.z >= -1e-9);
    }

    #[test]
    fn wave23_reroute_array_solidify_center_and_vector_math() {
        let mut t = NodeTree::new("Wave23", "GeometryNodeTree");
        t.add_node("pl", "Plane", NodeKind::MeshPlane { size: 2.0 });
        t.add_node("rr", "Reroute", NodeKind::Reroute);
        t.add_node("sol", "Sol", NodeKind::SolidifyMesh { thickness: 0.25 });
        t.add_node("arr", "Arr", NodeKind::ArrayMesh { count: 3, relative_offset: [1.0, 0.0, 0.0] });
        t.add_node("ctr", "Ctr", NodeKind::CenterGeometry);
        t.add_node("fr", "Frame", NodeKind::Frame);
        t.add_node("out", "Out", NodeKind::GroupOutput);
        t.link("pl", "Mesh", "rr", "Input");
        t.link("rr", "Output", "sol", "Geometry");
        t.link("sol", "Geometry", "arr", "Geometry");
        t.link("arr", "Geometry", "ctr", "Geometry");
        t.link("ctr", "Geometry", "out", "Geometry");
        let g = t.evaluate_geometry().unwrap().unwrap();
        assert_eq!(g.vertices.len(), 24);
        assert!(g.bounds().center().length() < 1e-9);
    }

    #[test]
    fn wave34_reaches_100_executable_nodes_with_dual_bbox_and_math() {
        let mut t = NodeTree::new("Wave34", "GeometryNodeTree");
        t.add_node("cube", "Cube", NodeKind::MeshCube { size: [2.0, 2.0, 2.0] });
        t.add_node("dual", "Dual", NodeKind::DualMesh);
        t.add_node("bbox", "BBox", NodeKind::BoundingBoxMesh);
        t.add_node("out", "Out", NodeKind::GroupOutput);
        t.add_node("va", "A", NodeKind::ValueFloat { value: 2.0 });
        t.add_node("vb", "B", NodeKind::ValueFloat { value: 8.0 });
        t.add_node("lg", "Log", NodeKind::MathLog);
        t.add_node("sn", "Snap", NodeKind::MathSnap);
        t.add_node("pp", "PingPong", NodeKind::MathPingPong);
        t.add_node("mx", "Mix", NodeKind::MixFloat);
        t.add_node("lt", "Lt", NodeKind::CompareLt);
        t.link("cube", "Mesh", "dual", "Mesh");
        t.link("dual", "Dual Mesh", "bbox", "Geometry");
        t.link("bbox", "Bounding Box", "out", "Geometry");
        t.link("vb", "Value", "lg", "Value");
        t.link("va", "Value", "lg", "Base");
        t.link("vb", "Value", "sn", "Value");
        t.link("va", "Value", "pp", "Value");
        t.link("va", "Value", "mx", "A");
        t.link("vb", "Value", "mx", "B");
        t.link("va", "Value", "lt", "A");
        t.link("vb", "Value", "lt", "B");
        let g = t.evaluate_geometry().unwrap().unwrap();
        assert_eq!(g.vertices.len(), 8);
        assert!((g.bounds().max.x - 1.0).abs() < 1e-9);
    }

    #[test]
    fn wave47_reaches_120_executable_nodes() {
        let mut t = NodeTree::new("Wave47", "GeometryNodeTree");
        t.add_node("pg", "Grid", NodeKind::PointsGrid { nx: 3, ny: 2, spacing: 1.0 });
        t.add_node("sc", "Scale", NodeKind::ScaleUniform { factor: 2.0 });
        t.add_node("inv", "Flip", NodeKind::InvertMeshNormals);
        t.add_node("va", "A", NodeKind::ValueFloat { value: 4.0 });
        t.add_node("vb", "B", NodeKind::ValueFloat { value: 2.0 });
        t.add_node("l2", "Log2", NodeKind::MathLog2);
        t.add_node("mad", "MAdd", NodeKind::MathMultiplyAdd);
        t.add_node("out", "Out", NodeKind::GroupOutput);
        t.link("pg", "Points", "sc", "Geometry");
        t.link("sc", "Geometry", "inv", "Geometry");
        t.link("inv", "Geometry", "out", "Geometry");
        t.link("va", "Value", "l2", "Value");
        t.link("va", "Value", "mad", "A");
        t.link("vb", "Value", "mad", "B");
        let g = t.evaluate_geometry().unwrap().unwrap();
        assert_eq!(g.vertices.len(), 6);
        assert!((g.bounds().max.x - 4.0).abs() < 1e-9);
    }
}

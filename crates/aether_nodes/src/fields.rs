//! Vectorized per-vertex / per-face **Field** evaluation & **Simulation/Repeat Zone** runtime
//! modeled on Blender `source/blender/functions/FN_field.hh` and `source/blender/nodes/geometry/`.
//!
//! Zero `unsafe`. Deterministic seeded evaluation.

use aether_geometry::{AttributeValues, Face, Mesh};
use aether_math::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

/// Pure functional Geometry Nodes Field expression evaluated at every domain element (`vertex` or `face`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FieldExpr {
    Constant(f64),
    Index,
    PositionX,
    PositionY,
    PositionZ,
    NormalX,
    NormalY,
    NormalZ,
    NamedAttribute { name: String },
    Sin { input: Box<FieldExpr> },
    Cos { input: Box<FieldExpr> },
    Abs { input: Box<FieldExpr> },
    Add { a: Box<FieldExpr>, b: Box<FieldExpr> },
    Mul { a: Box<FieldExpr>, b: Box<FieldExpr> },
    Sub { a: Box<FieldExpr>, b: Box<FieldExpr> },
    MapRange { input: Box<FieldExpr>, from_min: f64, from_max: f64, to_min: f64, to_max: f64 },
    Noise3D { scale: f64 },
}

impl FieldExpr {
    /// Evaluate scalar field over all vertices of `mesh`.
    pub fn evaluate_points(&self, mesh: &Mesh) -> Vec<f64> {
        let nv = mesh.vertices.len();
        (0..nv).map(|i| self.eval_at(mesh, i)).collect()
    }

    fn eval_at(&self, mesh: &Mesh, vi: usize) -> f64 {
        let p = mesh.vertices[vi];
        let n = mesh.vertex_normals.get(vi).copied().unwrap_or([0.0, 0.0, 1.0]);
        match self {
            FieldExpr::Constant(c) => *c,
            FieldExpr::Index => vi as f64,
            FieldExpr::PositionX => p[0],
            FieldExpr::PositionY => p[1],
            FieldExpr::PositionZ => p[2],
            FieldExpr::NormalX => n[0],
            FieldExpr::NormalY => n[1],
            FieldExpr::NormalZ => n[2],
            FieldExpr::NamedAttribute { name } => mesh
                .custom_attributes
                .iter()
                .find(|a| a.name == *name)
                .and_then(|a| match &a.values {
                    AttributeValues::Float(vs) => vs.get(vi).map(|&x| x as f64),
                    AttributeValues::Int(vs) => vs.get(vi).map(|&x| x as f64),
                    AttributeValues::Bool(vs) => vs.get(vi).map(|&x| if x { 1.0 } else { 0.0 }),
                    AttributeValues::Vec3(vs) => vs.get(vi).map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() as f64),
                })
                .unwrap_or(0.0),
            FieldExpr::Sin { input } => input.eval_at(mesh, vi).sin(),
            FieldExpr::Cos { input } => input.eval_at(mesh, vi).cos(),
            FieldExpr::Abs { input } => input.eval_at(mesh, vi).abs(),
            FieldExpr::Add { a, b } => a.eval_at(mesh, vi) + b.eval_at(mesh, vi),
            FieldExpr::Mul { a, b } => a.eval_at(mesh, vi) * b.eval_at(mesh, vi),
            FieldExpr::Sub { a, b } => a.eval_at(mesh, vi) - b.eval_at(mesh, vi),
            FieldExpr::MapRange { input, from_min, from_max, to_min, to_max } => {
                let v = input.eval_at(mesh, vi);
                let t = ((v - from_min) / (from_max - from_min).max(1e-12)).clamp(0.0, 1.0);
                to_min + (to_max - to_min) * t
            }
            FieldExpr::Noise3D { scale } => {
                let qx = p[0] * scale;
                let qy = p[1] * scale;
                let qz = p[2] * scale;
                // Deterministic trigonometric value hash in [0, 1]
                let h = ((qx * 12.9898 + qy * 78.233 + qz * 37.719).sin() * 43758.5453).fract().abs();
                h
            }
        }
    }
}

/// Realize `instance` mesh copied at every vertex of `points` (`InstanceOnPoints` + `RealizeInstances`).
pub fn instance_on_points(points: &Mesh, instance: &Mesh, scale: f64, align_to_normal: bool) -> Mesh {
    let mut verts = Vec::with_capacity(points.vertices.len() * instance.vertices.len());
    let mut faces = Vec::with_capacity(points.vertices.len() * instance.faces.len());
    for (pi, &pt) in points.vertices.iter().enumerate() {
        let base = verts.len() as u32;
        let rot = if align_to_normal {
            let n = Vec3::from_array(points.vertex_normals.get(pi).copied().unwrap_or([0.0, 0.0, 1.0])).normalize();
            let z = Vec3::Z;
            let dot = z.dot(n).clamp(-1.0, 1.0);
            if dot > 1.0 - 1e-9 {
                Mat4::IDENTITY
            } else {
                let ax = z.cross(n).try_normalize().unwrap_or(Vec3::X);
                let ang = dot.acos();
                let (s, c) = ang.sin_cos();
                let t = 1.0 - c;
                Mat4 {
                    m: [
                        [t * ax.x * ax.x + c, t * ax.x * ax.y - s * ax.z, t * ax.x * ax.z + s * ax.y, 0.0],
                        [t * ax.x * ax.y + s * ax.z, t * ax.y * ax.y + c, t * ax.y * ax.z - s * ax.x, 0.0],
                        [t * ax.x * ax.z - s * ax.y, t * ax.y * ax.z + s * ax.x, t * ax.z * ax.z + c, 0.0],
                        [0.0, 0.0, 0.0, 1.0],
                    ],
                }
            }
        } else {
            Mat4::IDENTITY
        };
        let t_mat = Mat4::from_translation(Vec3::from_array(pt))
            .mul_mat(rot)
            .mul_mat(Mat4::from_scale(Vec3::new(scale, scale, scale)));
        for &iv in &instance.vertices {
            verts.push(t_mat.transform_point(Vec3::from_array(iv)).to_array());
        }
        for f in &instance.faces {
            faces.push(Face {
                vertices: f.vertices.iter().map(|&vi| vi + base).collect(),
                material_index: f.material_index,
                smooth: f.smooth,
            });
        }
    }
    Mesh::new(format!("{}_Instances", points.name), verts, faces)
}

/// Evaluate a procedural **Simulation Zone** over `frames` steps with velocity accumulation & ground clamp.
pub fn run_simulation_zone(initial: &Mesh, steps: u32, dt: f64, gravity_z: f64, ground_z: f64) -> Vec<Mesh> {
    let mut cur = initial.clone();
    let mut vel = vec![[0.0_f64; 3]; cur.vertices.len()];
    let mut cache = Vec::with_capacity(steps as usize + 1);
    cache.push(cur.clone());
    for _ in 0..steps {
        for (i, v) in cur.vertices.iter_mut().enumerate() {
            vel[i][2] += gravity_z * dt;
            v[0] += vel[i][0] * dt;
            v[1] += vel[i][1] * dt;
            v[2] += vel[i][2] * dt;
            if v[2] < ground_z {
                v[2] = ground_z;
                vel[i][2] *= -0.3;
            }
        }
        cur.recompute_normals();
        cache.push(cur.clone());
    }
    cache
}

// Checked mesh field evaluator and catalog bindings.
#[path = "codex_fields/mod.rs"]
pub mod mesh_fields;

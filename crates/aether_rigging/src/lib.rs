#![forbid(unsafe_code)]
//! Character rigging, skinning, shape keys, IK solver, and deformation diagnostics
//! modeled on Blender `source/blender/blenkernel/intern/armature.cc`, `armature_deform.cc`,
//! and `source/blender/ikplugin/`.
//!
//! Supports arbitrary skeletons (humanoids, quadrupeds, wings, tails, extra limbs, fantasy creatures).

pub mod constraints;
pub mod constraints_w283;
pub mod constraints_w287;
pub mod task_ik;
pub use constraints::{apply_constraint, eval_driver_expr, ConstraintSpec};

use aether_core::AetherError;
use aether_geometry::Mesh;
use aether_math::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bone {
    pub name: String,
    pub parent: Option<String>,
    pub head_rest: [f64; 3],
    pub tail_rest: [f64; 3],
    pub roll: f64,
    pub rest_matrix: Mat4,
    pub rest_inverse: Mat4,
}

impl Bone {
    pub fn new(name: impl Into<String>, parent: Option<String>, head: [f64; 3], tail: [f64; 3]) -> Self {
        let h = Vec3::from_array(head);
        let t = Vec3::from_array(tail);
        let y_axis = (t - h).try_normalize().unwrap_or(Vec3::Y);
        let ref_v = if y_axis.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
        let x_axis = y_axis.cross(ref_v).normalize();
        let z_axis = x_axis.cross(y_axis).normalize();
        let rest_matrix = Mat4 {
            m: [
                [x_axis.x, y_axis.x, z_axis.x, h.x],
                [x_axis.y, y_axis.y, z_axis.y, h.y],
                [x_axis.z, y_axis.z, z_axis.z, h.z],
                [0.0, 0.0, 0.0, 1.0],
            ],
        };
        let rest_inverse = rest_matrix.inverse_affine().unwrap_or(Mat4::IDENTITY);
        Self {
            name: name.into(),
            parent,
            head_rest: head,
            tail_rest: tail,
            roll: 0.0,
            rest_matrix,
            rest_inverse,
        }
    }

    pub fn length(&self) -> f64 {
        Vec3::from_array(self.head_rest).distance(Vec3::from_array(self.tail_rest))
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PoseTransform {
    pub location: [f64; 3],
    pub rotation_euler: [f64; 3],
    pub scale: [f64; 3],
}

impl Default for PoseTransform {
    fn default() -> Self {
        Self { location: [0.0; 3], rotation_euler: [0.0; 3], scale: [1.0; 3] }
    }
}

impl PoseTransform {
    pub fn to_matrix(self) -> Mat4 {
        Mat4::from_trs(
            Vec3::from_array(self.location),
            Vec3::from_array(self.rotation_euler),
            Vec3::from_array(self.scale),
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Armature {
    pub name: String,
    pub bones: Vec<Bone>,
    pub pose: BTreeMap<String, PoseTransform>,
    #[serde(default)]
    pub collections: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub selected_bones: BTreeSet<String>,
    #[serde(default)]
    pub hidden_bones: BTreeSet<String>,
    #[serde(default)]
    pub constraints: BTreeMap<String, Vec<ConstraintSpec>>,
    #[serde(default)]
    pub rotation_modes: BTreeMap<String, String>,
    #[serde(default)]
    pub motion_paths: BTreeMap<String, Vec<[f64; 3]>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SkinningMethod {
    LinearBlend,
    DualQuaternion,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkinWeights {
    /// Per-vertex list of `(bone_index, weight)` pairs.
    pub vertex_influences: Vec<Vec<(usize, f32)>>,
}

impl SkinWeights {
    pub fn normalize(&mut self) {
        for infs in &mut self.vertex_influences {
            let sum: f32 = infs.iter().map(|(_, w)| (*w).max(0.0)).sum();
            if sum > 1e-8 {
                for (_, w) in infs.iter_mut() {
                    *w = (*w).max(0.0) / sum;
                }
            }
        }
    }

    pub fn unnormalized_vertex_count(&self, tol: f32) -> usize {
        self.vertex_influences
            .iter()
            .filter(|infs| {
                if infs.is_empty() {
                    return false;
                }
                let s: f32 = infs.iter().map(|(_, w)| *w).sum();
                (s - 1.0).abs() > tol
            })
            .count()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeformationDiagnostics {
    pub rest_volume_m3: Option<f64>,
    pub posed_volume_m3: Option<f64>,
    pub volume_preservation_ratio: Option<f64>,
    pub max_edge_stretch_ratio: f64,
    pub min_edge_stretch_ratio: f64,
    pub mean_edge_stretch_ratio: f64,
    pub unnormalized_weight_vertices: usize,
    pub extreme_stretch_edges: usize,
}

impl Armature {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            bones: Vec::new(),
            pose: BTreeMap::new(),
            collections: BTreeMap::new(),
            selected_bones: BTreeSet::new(),
            hidden_bones: BTreeSet::new(),
            constraints: BTreeMap::new(),
            rotation_modes: BTreeMap::new(),
            motion_paths: BTreeMap::new(),
        }
    }

    pub fn add_bone(&mut self, bone: Bone) -> usize {
        let idx = self.bones.len();
        self.pose.entry(bone.name.clone()).or_default();
        self.bones.push(bone);
        idx
    }

    pub fn bone_index(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }

    pub fn set_pose(&mut self, bone_name: &str, pt: PoseTransform) -> Result<(), AetherError> {
        if self.bone_index(bone_name).is_none() {
            return Err(AetherError::NotFound(format!("Bone '{bone_name}'")));
        }
        self.pose.insert(bone_name.to_string(), pt);
        Ok(())
    }

    /// Evaluate world pose matrices for every bone (parent-before-child ordering via recursion cache).
    pub fn evaluate_world_pose_matrices(&self) -> Vec<Mat4> {
        let n = self.bones.len();
        let mut cache: Vec<Option<Mat4>> = vec![None; n];
        fn eval_idx(arm: &Armature, i: usize, cache: &mut [Option<Mat4>]) -> Mat4 {
            if let Some(m) = cache[i] {
                return m;
            }
            let bone = &arm.bones[i];
            let pose_local = arm.pose.get(&bone.name).copied().unwrap_or_default().to_matrix();
            let world = if let Some(ref pname) = bone.parent {
                if let Some(pi) = arm.bone_index(pname) {
                    let parent_world = eval_idx(arm, pi, cache);
                    let rest_rel = arm.bones[pi].rest_inverse.mul_mat(bone.rest_matrix);
                    parent_world.mul_mat(rest_rel).mul_mat(pose_local)
                } else {
                    bone.rest_matrix.mul_mat(pose_local)
                }
            } else {
                bone.rest_matrix.mul_mat(pose_local)
            };
            cache[i] = Some(world);
            world
        }
        for i in 0..n {
            eval_idx(self, i, &mut cache);
        }
        cache.into_iter().map(|m| m.unwrap_or(Mat4::IDENTITY)).collect()
    }

    /// Skinning matrices `M_world_pose * M_rest^-1`.
    pub fn skinning_matrices(&self) -> Vec<Mat4> {
        let worlds = self.evaluate_world_pose_matrices();
        self.bones
            .iter()
            .zip(worlds)
            .map(|(b, w)| w.mul_mat(b.rest_inverse))
            .collect()
    }

    /// Deform a mesh using either Linear Blend Skinning (LBS) or Dual Quaternion Skinning (DQS).
    pub fn deform_mesh(&self, rest_mesh: &Mesh, weights: &SkinWeights, method: SkinningMethod) -> Mesh {
        let mats = self.skinning_matrices();
        let dqs: Vec<DualQuat> = if method == SkinningMethod::DualQuaternion {
            mats.iter().map(|&m| DualQuat::from_rigid_mat4(m)).collect()
        } else {
            Vec::new()
        };

        let mut out = rest_mesh.clone();
        for (vi, v_out) in out.vertices.iter_mut().enumerate() {
            let p = Vec3::from_array(rest_mesh.vertices[vi]);
            let Some(infs) = weights.vertex_influences.get(vi) else { continue };
            if infs.is_empty() {
                continue;
            }
            let deformed = match method {
                SkinningMethod::LinearBlend => {
                    let mut acc = Vec3::ZERO;
                    let mut wsum = 0.0_f64;
                    for &(bi, w) in infs {
                        if let Some(&m) = mats.get(bi) {
                            let wf = w as f64;
                            acc = acc + m.transform_point(p) * wf;
                            wsum += wf;
                        }
                    }
                    if wsum > 1e-8 { acc / wsum } else { p }
                }
                SkinningMethod::DualQuaternion => {
                    let mut q0_ref = None;
                    let mut blend = DualQuat::ZERO;
                    for &(bi, w) in infs {
                        if let Some(&dq) = dqs.get(bi) {
                            let mut wf = w as f64;
                            if let Some(rq) = q0_ref {
                                if dq.real.dot(rq) < 0.0 {
                                    wf = -wf; // shortest-arc antipodal alignment
                                }
                            } else {
                                q0_ref = Some(dq.real);
                            }
                            blend = blend.add_scaled(dq, wf);
                        }
                    }
                    blend.normalized().transform_point(p)
                }
            };
            *v_out = deformed.to_array();
        }
        out.recompute_normals();
        out.analytical_source = None;
        out
    }

    /// Solve IK chain using FABRIK (Forward And Backward Reaching Inverse Kinematics).
    /// Returns final world joint positions and residual distance error in meters.
    pub fn solve_ik_fabrik(&self, chain_bones: &[&str], target: [f64; 3], max_iters: usize, tol: f64) -> Result<(Vec<[f64; 3]>, f64), AetherError> {
        if chain_bones.is_empty() {
            return Err(AetherError::InvalidInput("IK chain cannot be empty".into()));
        }
        let worlds = self.evaluate_world_pose_matrices();
        let mut pts: Vec<Vec3> = Vec::with_capacity(chain_bones.len() + 1);
        let mut lens: Vec<f64> = Vec::with_capacity(chain_bones.len());
        let mut first_root = Vec3::ZERO;

        for (k, &bname) in chain_bones.iter().enumerate() {
            let bi = self.bone_index(bname).ok_or_else(|| AetherError::NotFound(format!("Bone '{bname}'")))?;
            let h = worlds[bi].transform_point(Vec3::ZERO);
            if k == 0 {
                first_root = h;
                pts.push(h);
            }
            let len = self.bones[bi].length();
            lens.push(len);
            let t = worlds[bi].transform_point(Vec3::new(0.0, len, 0.0));
            pts.push(t);
        }

        let tgt = Vec3::from_array(target);
        let total_len: f64 = lens.iter().sum();
        if first_root.distance(tgt) >= total_len {
            let dir = (tgt - first_root).try_normalize().unwrap_or(Vec3::Y);
            for i in 0..lens.len() {
                pts[i + 1] = pts[i] + dir * lens[i];
            }
        } else {
            let n = pts.len();
            for _ in 0..max_iters.max(1) {
                if pts[n - 1].distance(tgt) <= tol {
                    break;
                }
                // Backward reaching
                pts[n - 1] = tgt;
                for i in (0..n - 1).rev() {
                    let dir = (pts[i] - pts[i + 1]).try_normalize().unwrap_or(Vec3::Y);
                    pts[i] = pts[i + 1] + dir * lens[i];
                }
                // Forward reaching
                pts[0] = first_root;
                for i in 0..n - 1 {
                    let dir = (pts[i + 1] - pts[i]).try_normalize().unwrap_or(Vec3::Y);
                    pts[i + 1] = pts[i] + dir * lens[i];
                }
            }
        }
        let err = pts.last().unwrap().distance(tgt);
        Ok((pts.into_iter().map(|p| p.to_array()).collect(), err))
    }

    /// Generate automatic inverse-distance bone weights for arbitrary creature skeletons.
    pub fn auto_weights(&self, mesh: &Mesh) -> SkinWeights {
        let mut vertex_influences = Vec::with_capacity(mesh.vertices.len());
        for &v in &mesh.vertices {
            let p = Vec3::from_array(v);
            let mut dists: Vec<(usize, f32)> = self
                .bones
                .iter()
                .enumerate()
                .map(|(bi, b)| {
                    let h = Vec3::from_array(b.head_rest);
                    let t = Vec3::from_array(b.tail_rest);
                    let d = point_segment_dist(p, h, t).max(1e-4);
                    (bi, (1.0 / (d * d)) as f32)
                })
                .collect();
            dists.sort_by(|a, b| b.1.total_cmp(&a.1));
            dists.truncate(4);
            vertex_influences.push(dists);
        }
        let mut sw = SkinWeights { vertex_influences };
        sw.normalize();
        sw
    }
}

/// Evaluate relative shape keys stored directly on `aether_geometry::Mesh`.
pub fn evaluate_shape_keys(mesh: &Mesh) -> Mesh {
    let mut out = mesh.clone();
    for sk in &mesh.shape_keys {
        let w = sk.value as f64;
        if w.abs() < 1e-9 {
            continue;
        }
        for (vi, off) in sk.offsets.iter().enumerate() {
            if let Some(v) = out.vertices.get_mut(vi) {
                v[0] += off[0] * w;
                v[1] += off[1] * w;
                v[2] += off[2] * w;
            }
        }
    }
    out.recompute_normals();
    out
}

pub fn diagnose_deformation(rest: &Mesh, posed: &Mesh, weights: &SkinWeights) -> DeformationDiagnostics {
    let rest_topo = aether_geometry::TopologyGraph::from_mesh(rest);
    let posed_topo = aether_geometry::TopologyGraph::from_mesh(posed);
    let rest_vol = rest_topo.is_watertight_manifold().then(|| rest.signed_volume());
    let posed_vol = posed_topo.is_watertight_manifold().then(|| posed.signed_volume());
    let ratio = match (rest_vol, posed_vol) {
        (Some(rv), Some(pv)) if rv.abs() > 1e-12 => Some(pv / rv),
        _ => None,
    };

    let mut min_r = f64::INFINITY;
    let mut max_r = 0.0_f64;
    let mut sum_r = 0.0_f64;
    let mut count = 0usize;
    let mut extreme = 0usize;
    for &[a, b] in &rest.edges {
        let lr = Vec3::from_array(rest.vertices[a as usize]).distance(Vec3::from_array(rest.vertices[b as usize]));
        let lp = Vec3::from_array(posed.vertices[a as usize]).distance(Vec3::from_array(posed.vertices[b as usize]));
        if lr > 1e-9 {
            let r = lp / lr;
            min_r = min_r.min(r);
            max_r = max_r.max(r);
            sum_r += r;
            count += 1;
            if r > 1.5 || r < 0.5 {
                extreme += 1;
            }
        }
    }
    if count == 0 {
        min_r = 1.0;
        max_r = 1.0;
    }
    DeformationDiagnostics {
        rest_volume_m3: rest_vol,
        posed_volume_m3: posed_vol,
        volume_preservation_ratio: ratio,
        max_edge_stretch_ratio: max_r,
        min_edge_stretch_ratio: min_r,
        mean_edge_stretch_ratio: if count > 0 { sum_r / count as f64 } else { 1.0 },
        unnormalized_weight_vertices: weights.unnormalized_vertex_count(1e-3),
        extreme_stretch_edges: extreme,
    }
}

fn point_segment_dist(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let ab = b - a;
    let l2 = ab.length_sq();
    if l2 < 1e-12 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

#[derive(Debug, Clone, Copy)]
struct Q4 { w: f64, x: f64, y: f64, z: f64 }

impl Q4 {
    const ZERO: Self = Self { w: 0.0, x: 0.0, y: 0.0, z: 0.0 };
    fn dot(self, o: Self) -> f64 { self.w * o.w + self.x * o.x + self.y * o.y + self.z * o.z }
    fn norm(self) -> f64 { self.dot(self).sqrt() }
    fn from_mat3(m: [[f64; 4]; 4]) -> Self {
        let trace = m[0][0] + m[1][1] + m[2][2];
        if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            Self { w: 0.25 * s, x: (m[2][1] - m[1][2]) / s, y: (m[0][2] - m[2][0]) / s, z: (m[1][0] - m[0][1]) / s }
        } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
            let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
            Self { w: (m[2][1] - m[1][2]) / s, x: 0.25 * s, y: (m[0][1] + m[1][0]) / s, z: (m[0][2] + m[2][0]) / s }
        } else if m[1][1] > m[2][2] {
            let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
            Self { w: (m[0][2] - m[2][0]) / s, x: (m[0][1] + m[1][0]) / s, y: 0.25 * s, z: (m[1][2] + m[2][1]) / s }
        } else {
            let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
            Self { w: (m[1][0] - m[0][1]) / s, x: (m[0][2] + m[2][0]) / s, y: (m[1][2] + m[2][1]) / s, z: 0.25 * s }
        }
    }
    fn to_quat(self) -> Quat { Quat { w: self.w, x: self.x, y: self.y, z: self.z } }
    fn mul(self, o: Self) -> Self {
        Self {
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            z: self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
        }
    }
    fn conj(self) -> Self { Self { w: self.w, x: -self.x, y: -self.y, z: -self.z } }
}

#[derive(Debug, Clone, Copy)]
struct DualQuat { real: Q4, dual: Q4 }

impl DualQuat {
    const ZERO: Self = Self { real: Q4::ZERO, dual: Q4::ZERO };
    fn from_rigid_mat4(m: Mat4) -> Self {
        let r = Q4::from_mat3(m.m);
        let rn = r.norm().max(1e-12);
        let r = Q4 { w: r.w / rn, x: r.x / rn, y: r.y / rn, z: r.z / rn };
        let t = Q4 { w: 0.0, x: m.m[0][3], y: m.m[1][3], z: m.m[2][3] };
        let prod = t.mul(r);
        let dual = Q4 { w: 0.5 * prod.w, x: 0.5 * prod.x, y: 0.5 * prod.y, z: 0.5 * prod.z };
        Self { real: r, dual }
    }
    fn add_scaled(self, o: Self, s: f64) -> Self {
        Self {
            real: Q4 { w: self.real.w + o.real.w * s, x: self.real.x + o.real.x * s, y: self.real.y + o.real.y * s, z: self.real.z + o.real.z * s },
            dual: Q4 { w: self.dual.w + o.dual.w * s, x: self.dual.x + o.dual.x * s, y: self.dual.y + o.dual.y * s, z: self.dual.z + o.dual.z * s },
        }
    }
    fn normalized(self) -> Self {
        let len = self.real.norm().max(1e-12);
        let inv = 1.0 / len;
        Self {
            real: Q4 { w: self.real.w * inv, x: self.real.x * inv, y: self.real.y * inv, z: self.real.z * inv },
            dual: Q4 { w: self.dual.w * inv, x: self.dual.x * inv, y: self.dual.y * inv, z: self.dual.z * inv },
        }
    }
    fn transform_point(self, p: Vec3) -> Vec3 {
        let tq = self.dual.mul(self.real.conj());
        let t = Vec3::new(2.0 * tq.x, 2.0 * tq.y, 2.0 * tq.z);
        self.real.to_quat().rotate(p) + t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armature_hierarchy_lbs_dqs_and_fabrik_ik() {
        let mut arm = Armature::new("CreatureRig");
        arm.add_bone(Bone::new("Upper", None, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
        arm.add_bone(Bone::new("Lower", Some("Upper".into()), [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]));
        let (pts, err) = arm.solve_ik_fabrik(&["Upper", "Lower"], [1.0, 1.0, 0.0], 24, 1e-4).unwrap();
        assert_eq!(pts.len(), 3);
        assert!(err < 1e-3, "ik err={err}");

        let mesh = Mesh::create_cylinder("Arm", 0.2, 2.0, 12);
        let weights = arm.auto_weights(&mesh);
        assert_eq!(weights.unnormalized_vertex_count(1e-3), 0);

        arm.set_pose("Lower", PoseTransform { rotation_euler: [0.0, 0.0, 0.8], ..PoseTransform::default() }).unwrap();
        let lbs = arm.deform_mesh(&mesh, &weights, SkinningMethod::LinearBlend);
        let dqs = arm.deform_mesh(&mesh, &weights, SkinningMethod::DualQuaternion);
        assert_eq!(lbs.vertices.len(), mesh.vertices.len());
        assert_eq!(dqs.vertices.len(), mesh.vertices.len());
        let diag = diagnose_deformation(&mesh, &dqs, &weights);
        assert!(diag.volume_preservation_ratio.unwrap() > 0.5);

        let mut vars = BTreeMap::new();
        vars.insert("frame".to_string(), 10.0);
        let dv = eval_driver_expr("sin(frame * 0.1) * 2.0 + 1.0", &vars).unwrap();
        assert!((dv - (1.0_f64.sin() * 2.0 + 1.0)).abs() < 1e-12);

        let tr = apply_constraint(aether_math::Transform { location: [0.0, 0.0, -2.0], ..Default::default() }, &ConstraintSpec::Floor { height_z: 0.0, offset: 0.1, influence: 1.0 });
        assert!((tr.location[2] - 0.1).abs() < 1e-12);
    }
}

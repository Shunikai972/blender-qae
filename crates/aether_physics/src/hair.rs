//! Deterministic PBD/XPBD hair strand dynamics solver modeled on Blender `physics/hair.cc`.
//! Supports root pinning, inextensible segment length constraints, rest-tangent bending
//! stiffness, exponential drag, force fields, and ground / BVH mesh collision.
#[path = "hair_path.rs"]
mod path;
pub use path::sample_parent_hair;
use super::ForceField;
use aether_core::AetherError;
use aether_geometry::{Bvh, Mesh, TopologyGraph};
use aether_math::Vec3;
use serde::{Deserialize, Serialize};

fn bad(msg: &str) -> AetherError {
    AetherError::InvalidInput(format!("hair: {msg}"))
}

fn finite3(v: [f64; 3]) -> bool {
    v.iter().all(|x| x.is_finite())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HairStrand {
    /// Vertex positions in world meters; index `0` is the pinned root.
    pub positions: Vec<[f64; 3]>,
    pub prev_positions: Vec<[f64; 3]>,
    /// Rest segment lengths between vertex `i` and `i + 1`.
    pub rest_lengths: Vec<f64>,
    /// Unit rest direction of each segment (used for angular bending recovery).
    pub rest_dirs: Vec<[f64; 3]>,
}

impl HairStrand {
    pub fn from_points(points: Vec<[f64; 3]>) -> Result<Self, AetherError> {
        if points.len() < 2 || points.len() > 4096 {
            return Err(bad("strand vertex count must be in 2..=4096"));
        }
        if points.iter().copied().any(|p| !finite3(p)) {
            return Err(bad("non-finite vertex position"));
        }
        let mut rest_lengths = Vec::with_capacity(points.len() - 1);
        let mut rest_dirs = Vec::with_capacity(points.len() - 1);
        for w in points.windows(2) {
            let d = Vec3::from_array(w[1]) - Vec3::from_array(w[0]);
            let len = d.length();
            if !len.is_finite() || len <= 1e-9 {
                return Err(bad("degenerate zero-length hair segment"));
            }
            rest_lengths.push(len);
            rest_dirs.push((d * (1.0 / len)).to_array());
        }
        Ok(Self {
            prev_positions: points.clone(),
            positions: points,
            rest_lengths,
            rest_dirs,
        })
    }

    pub fn max_stretch_error(&self) -> f64 {
        self.positions
            .windows(2)
            .zip(&self.rest_lengths)
            .map(|(w, &rest)| {
                let len = (Vec3::from_array(w[1]) - Vec3::from_array(w[0])).length();
                (len - rest).abs()
            })
            .fold(0.0_f64, f64::max)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct HairSettings {
    pub dt: f64,
    pub gravity: [f64; 3],
    pub drag: f64,
    pub bending_stiffness: f64,
    pub radius: f64,
    pub ground_z: f64,
    pub substeps: usize,
    pub iterations: usize,
}

impl Default for HairSettings {
    fn default() -> Self {
        Self {
            dt: 1.0 / 24.0,
            gravity: [0.0, 0.0, -9.81],
            drag: 0.4,
            bending_stiffness: 0.05,
            radius: 0.002,
            ground_z: -1e6,
            substeps: 4,
            iterations: 16,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HairSystem {
    pub strands: Vec<HairStrand>,
}

impl HairSystem {
    pub fn step(
        &mut self,
        s: HairSettings,
        forces: &[ForceField],
        collider: Option<&Mesh>,
    ) -> Result<usize, AetherError> {
        if !s.dt.is_finite()
            || s.dt <= 0.0
            || !finite3(s.gravity)
            || !s.drag.is_finite()
            || s.drag < 0.0
            || !s.bending_stiffness.is_finite()
            || !(0.0..=1.0).contains(&s.bending_stiffness)
            || !s.radius.is_finite()
            || s.radius <= 0.0
            || !s.ground_z.is_finite()
            || !(1..=64).contains(&s.substeps)
            || !(1..=256).contains(&s.iterations)
            || self.strands.len() > 65_536
        {
            return Err(bad("invalid hair settings"));
        }
        let col = collider.map(|m| {
            (
                m,
                Bvh::from_mesh(m),
                TopologyGraph::from_mesh(m).is_watertight_manifold(),
            )
        });
        let g = Vec3::from_array(s.gravity);
        let h = s.dt / s.substeps as f64;
        let damp = (-s.drag * h).exp();
        let mut stage = self.clone();
        let mut contacts = 0usize;

        for strand in &mut stage.strands {
            let n = strand.positions.len();
            if n < 2 || strand.prev_positions.len() != n || strand.rest_lengths.len() != n - 1 || strand.rest_dirs.len() != n - 1 {
                return Err(bad("inconsistent strand buffers"));
            }
            for _ in 0..s.substeps {
                let root = strand.positions[0];
                let old_pos = strand.positions.clone();
                // Predict positions using Verlet + damping + external force fields.
                for i in 1..n {
                    let cur = Vec3::from_array(strand.positions[i]);
                    let prev = Vec3::from_array(strand.prev_positions[i]);
                    let vel = (cur - prev) * (damp / h);
                    let accel = forces.iter().fold(g, |acc, f| acc + f.evaluate_accel(cur));
                    let next = cur + (vel + accel * h) * h;
                    if !finite3(next.to_array()) {
                        return Err(bad("non-finite hair integration"));
                    }
                    strand.positions[i] = next.to_array();
                }
                strand.positions[0] = root;

                // Constraint projection (iteration-invariant bending + stretch + ground/BVH contacts).
                let bend_k = 1.0 - (1.0 - s.bending_stiffness).powf(1.0 / s.iterations as f64);
                for _ in 0..s.iterations {
                    if bend_k > 0.0 {
                        for i in 0..(n - 1) {
                            let a = Vec3::from_array(strand.positions[i]);
                            let b = Vec3::from_array(strand.positions[i + 1]);
                            let target = a + Vec3::from_array(strand.rest_dirs[i]) * strand.rest_lengths[i];
                            let corr = (target - b) * bend_k;
                            strand.positions[i + 1] = (b + corr).to_array();
                        }
                    }
                    for i in 0..(n - 1) {
                        let a = Vec3::from_array(strand.positions[i]);
                        let b = Vec3::from_array(strand.positions[i + 1]);
                        let delta = b - a;
                        let dist = delta.length();
                        if dist <= 1e-12 {
                            continue;
                        }
                        let diff = (dist - strand.rest_lengths[i]) / dist;
                        if i == 0 {
                            strand.positions[i + 1] = (b - delta * diff).to_array();
                        } else {
                            let half = delta * (0.5 * diff);
                            strand.positions[i] = (a + half).to_array();
                            strand.positions[i + 1] = (b - half).to_array();
                        }
                    }
                    let floor_z = s.ground_z + s.radius;
                    for i in 1..n {
                        if strand.positions[i][2] < floor_z {
                            strand.positions[i][2] = floor_z;
                            contacts += 1;
                        }
                        if let Some((m, bvh, closed)) = &col {
                            if let Some((q, _)) = super::xpbd::surface_contact(
                                bvh,
                                m,
                                Vec3::from_array(old_pos[i]),
                                Vec3::from_array(strand.positions[i]),
                                s.radius,
                                *closed,
                            ) {
                                strand.positions[i] = q.to_array();
                                contacts += 1;
                            }
                        }
                    }
                    strand.positions[0] = root;
                }
                strand.prev_positions = old_pos;
            }
        }
        *self = stage;
        Ok(contacts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::Face;

    fn test_box(hx: f64, hy: f64, hz: f64) -> Mesh {
        Mesh::new(
            "Box",
            vec![
                [-hx, -hy, -hz], [hx, -hy, -hz], [hx, hy, -hz], [-hx, hy, -hz],
                [-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz],
            ],
            vec![
                Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false },
                Face { vertices: vec![4, 5, 6, 7], material_index: 0, smooth: false },
                Face { vertices: vec![0, 1, 5, 4], material_index: 0, smooth: false },
                Face { vertices: vec![2, 3, 7, 6], material_index: 0, smooth: false },
                Face { vertices: vec![0, 4, 7, 3], material_index: 0, smooth: false },
                Face { vertices: vec![1, 2, 6, 5], material_index: 0, smooth: false },
            ],
        )
    }

    #[test]
    fn hair_root_pinned_inextensible_and_responds_to_gravity_and_wind() {
        let pts: Vec<[f64; 3]> = (0..6).map(|i| [i as f64 * 0.1, 0.0, 2.0]).collect();
        let mut sys = HairSystem { strands: vec![HairStrand::from_points(pts).unwrap()] };
        let s = HairSettings { bending_stiffness: 0.02, ..Default::default() };
        for _ in 0..24 {
            sys.step(s, &[], None).unwrap();
        }
        let st = &sys.strands[0];
        assert_eq!(st.positions[0], [0.0, 0.0, 2.0]);
        assert!(st.positions[5][2] < 1.85, "expected gravity sag, got {}", st.positions[5][2]);
        assert!(st.max_stretch_error() < 1e-4, "stretch err {}", st.max_stretch_error());

        let y_before = st.positions[5][1];
        let wind = [ForceField::Wind { direction: [0.0, 1.0, 0.0], strength: 30.0 }];
        for _ in 0..12 {
            sys.step(s, &wind, None).unwrap();
        }
        assert!(sys.strands[0].positions[5][1] > y_before + 0.05);
    }

    #[test]
    fn hair_collides_with_ground_and_bvh_mesh_and_rejects_bad_inputs() {
        let pts: Vec<[f64; 3]> = (0..5).map(|i| [0.0, 0.0, 0.5 - i as f64 * 0.1]).collect();
        let mut sys = HairSystem { strands: vec![HairStrand::from_points(pts).unwrap()] };
        let s = HairSettings { ground_z: 0.2, radius: 0.01, bending_stiffness: 0.0, ..Default::default() };
        let mut hits = 0;
        for _ in 0..10 {
            hits += sys.step(s, &[], None).unwrap();
        }
        assert!(hits > 0);
        assert!(sys.strands[0].positions.iter().all(|p| p[2] >= 0.21 - 1e-9));

        // BVH cube collider sits under a horizontal strand.
        let cube = test_box(0.5, 0.5, 0.2); // z in [-0.2, 0.2]
        let mut sys2 = HairSystem {
            strands: vec![HairStrand::from_points(vec![[0.0, 0.0, 0.3], [0.2, 0.0, 0.3], [0.4, 0.0, 0.3]]).unwrap()],
        };
        let s2 = HairSettings { radius: 0.01, ground_z: -10.0, bending_stiffness: 0.0, ..Default::default() };
        let mut c_hits = 0;
        for _ in 0..15 {
            c_hits += sys2.step(s2, &[], Some(&cube)).unwrap();
        }
        assert!(c_hits > 0 || sys2.strands[0].positions[2][2] >= 0.205);
        assert!(HairStrand::from_points(vec![[0.0; 3], [0.0; 3]]).is_err());
        assert!(HairStrand::from_points(vec![[0.0; 3]]).is_err());
    }
}

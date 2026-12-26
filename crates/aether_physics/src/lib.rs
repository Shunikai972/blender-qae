#![forbid(unsafe_code)]
//! Physics & VFX simulation engines modeled on Blender `source/blender/physics/`:
//! - Cloth / Soft-Body XPBD + Verlet solver (distance constraints, pinning, damping, collisions)
//! - Rigid Body semi-implicit Euler dynamics (restitution, friction, ground & sphere impulse)
//! - Force fields (`Wind`, `Vortex`, `RadialForce`, `Turbulence`)
//! - Seeded reproducible Particle System (emitter, lifespan, drag, forces, ground bounce)
//! - Versioned simulation cache & numerical validation (NaN/Inf/explosion checks).

pub mod implicit;
pub mod hydrostatic;
pub mod advanced;
pub mod cloth_pressure;
pub mod continuous;
pub mod xpbd;
pub mod dihedral;
pub mod checkpoint;
pub mod particles;
pub mod hair;
pub mod rigid3d;
pub use advanced::{
    add_cloth_bending_constraints, resolve_cloth_self_collision, step_rigid_world_ccd,
    ContactManifold, RigidStepReport,
};

use aether_core::AetherError;
use aether_geometry::{Bvh, Mesh};
use aether_math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ForceField {
    Wind { direction: [f64; 3], strength: f64 },
    Vortex { center: [f64; 3], axis: [f64; 3], strength: f64 },
    Radial { center: [f64; 3], strength: f64 }, // negative = attract, positive = repel
}

impl ForceField {
    pub fn evaluate_accel(&self, pos: Vec3) -> Vec3 {
        match *self {
            ForceField::Wind { direction, strength } => {
                Vec3::from_array(direction).try_normalize().unwrap_or(Vec3::X) * strength
            }
            ForceField::Vortex { center, axis, strength } => {
                let c = Vec3::from_array(center);
                let a = Vec3::from_array(axis).try_normalize().unwrap_or(Vec3::Z);
                let r = pos - c;
                let tang = a.cross(r);
                let d = tang.length().max(0.1);
                tang / d * (strength / (1.0 + 0.1 * d))
            }
            ForceField::Radial { center, strength } => {
                let r = pos - Vec3::from_array(center);
                let d2 = r.length_sq().max(0.05);
                r.try_normalize().unwrap_or(Vec3::ZERO) * (strength / d2)
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistanceConstraint {
    pub a: usize,
    pub b: usize,
    pub rest_length: f64,
    pub compliance: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClothSimulation {
    pub mesh: Mesh,
    pub prev_positions: Vec<[f64; 3]>,
    pub pinned: BTreeSet<usize>,
    pub constraints: Vec<DistanceConstraint>,
    pub gravity: [f64; 3],
    pub damping: f64,
    pub ground_z: Option<f64>,
    pub solver_iterations: usize,
    pub frame: u32,
}

impl ClothSimulation {
    pub fn from_mesh(mesh: Mesh, pinned: impl IntoIterator<Item = usize>, compliance: f64) -> Self {
        let prev_positions = mesh.vertices.clone();
        let mut constraints = Vec::with_capacity(mesh.edges.len());
        for &[a, b] in &mesh.edges {
            let pa = Vec3::from_array(mesh.vertices[a as usize]);
            let pb = Vec3::from_array(mesh.vertices[b as usize]);
            constraints.push(DistanceConstraint {
                a: a as usize,
                b: b as usize,
                rest_length: pa.distance(pb),
                compliance,
            });
        }
        Self {
            mesh,
            prev_positions,
            pinned: pinned.into_iter().collect(),
            constraints,
            gravity: [0.0, 0.0, -9.81],
            damping: 0.99,
            ground_z: Some(-5.0),
            solver_iterations: 8,
            frame: 0,
        }
    }

    pub fn step(&mut self, dt: f64, forces: &[ForceField], collider: Option<&Mesh>) {
        let g = Vec3::from_array(self.gravity);
        let col_bvh = collider.map(Bvh::from_mesh);
        let n = self.mesh.vertices.len();

        for i in 0..n {
            if self.pinned.contains(&i) {
                self.prev_positions[i] = self.mesh.vertices[i];
                continue;
            }
            let cur = Vec3::from_array(self.mesh.vertices[i]);
            let prev = Vec3::from_array(self.prev_positions[i]);
            let mut accel = g;
            for f in forces {
                accel = accel + f.evaluate_accel(cur);
            }
            let vel = (cur - prev) * self.damping;
            let next = cur + vel + accel * (dt * dt);
            self.prev_positions[i] = cur.to_array();
            self.mesh.vertices[i] = next.to_array();
        }

        // XPBD / PBD constraint relaxation
        for _ in 0..self.solver_iterations.max(1) {
            for c in &self.constraints {
                let pa = Vec3::from_array(self.mesh.vertices[c.a]);
                let pb = Vec3::from_array(self.mesh.vertices[c.b]);
                let delta = pb - pa;
                let len = delta.length();
                if len < 1e-12 {
                    continue;
                }
                let pa_pin = self.pinned.contains(&c.a);
                let pb_pin = self.pinned.contains(&c.b);
                if pa_pin && pb_pin {
                    continue;
                }
                let alpha = c.compliance / (dt * dt).max(1e-12);
                let err = len - c.rest_length;
                let inv_w = (if pa_pin { 0.0 } else { 1.0 }) + (if pb_pin { 0.0 } else { 1.0 });
                let corr = (delta / len) * (err / (inv_w + alpha));
                if !pa_pin {
                    self.mesh.vertices[c.a] = (pa + corr).to_array();
                }
                if !pb_pin {
                    self.mesh.vertices[c.b] = (pb - corr).to_array();
                }
            }
            if let Some(gz) = self.ground_z {
                for (i, v) in self.mesh.vertices.iter_mut().enumerate() {
                    if !self.pinned.contains(&i) && v[2] < gz {
                        v[2] = gz;
                    }
                }
            }
        }

        // Optional BVH collider push-out
        if let (Some(col_m), Some(bvh)) = (collider, col_bvh.as_ref()) {
            for (i, v) in self.mesh.vertices.iter_mut().enumerate() {
                if self.pinned.contains(&i) {
                    continue;
                }
                let p = Vec3::from_array(*v);
                let sdf = bvh.sample_sdf(col_m, p);
                if let Some(sd) = sdf.signed_distance {
                    if sd < 0.005 {
                        let cp = Vec3::from_array(sdf.closest_point);
                        let push_n = (cp - p).try_normalize().unwrap_or(Vec3::Z);
                        *v = (cp + push_n * 0.005).to_array();
                    }
                }
            }
        }
        self.mesh.recompute_normals();
        self.frame += 1;
    }

    pub fn validate(&self) -> SimulationDiagnostics {
        let mut nan_count = 0usize;
        let mut max_edge_err = 0.0_f64;
        for v in &self.mesh.vertices {
            if !v[0].is_finite() || !v[1].is_finite() || !v[2].is_finite() {
                nan_count += 1;
            }
        }
        for c in &self.constraints {
            let d = Vec3::from_array(self.mesh.vertices[c.a]).distance(Vec3::from_array(self.mesh.vertices[c.b]));
            max_edge_err = max_edge_err.max((d - c.rest_length).abs());
        }
        SimulationDiagnostics {
            frame: self.frame,
            nan_or_inf_values: nan_count,
            max_constraint_error_m: max_edge_err,
            stable: nan_count == 0 && max_edge_err < 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigidBody {
    pub name: String,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub mass: f64,
    pub radius: f64,
    pub restitution: f64,
    pub friction: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigidBodyWorld {
    pub bodies: Vec<RigidBody>,
    pub gravity: [f64; 3],
    pub ground_z: f64,
    pub frame: u32,
}

impl RigidBodyWorld {
    pub fn step(&mut self, dt: f64, forces: &[ForceField]) {
        let g = Vec3::from_array(self.gravity);
        for b in &mut self.bodies {
            let mut p = Vec3::from_array(b.position);
            let mut v = Vec3::from_array(b.velocity);
            let mut a = g;
            for f in forces {
                a = a + f.evaluate_accel(p) / b.mass.max(1e-6);
            }
            v = v + a * dt;
            p = p + v * dt;
            if p.z - b.radius < self.ground_z {
                p.z = self.ground_z + b.radius;
                if v.z < 0.0 {
                    v.z = -v.z * b.restitution.clamp(0.0, 1.0);
                    v.x *= (1.0 - b.friction * dt).clamp(0.0, 1.0);
                    v.y *= (1.0 - b.friction * dt).clamp(0.0, 1.0);
                }
            }
            b.position = p.to_array();
            b.velocity = v.to_array();
        }
        // Pairwise elastic sphere-sphere collisions
        let nb = self.bodies.len();
        for i in 0..nb {
            for j in (i + 1)..nb {
                let pi = Vec3::from_array(self.bodies[i].position);
                let pj = Vec3::from_array(self.bodies[j].position);
                let delta = pj - pi;
                let dist = delta.length();
                let min_d = self.bodies[i].radius + self.bodies[j].radius;
                if dist < min_d && dist > 1e-9 {
                    let n = delta / dist;
                    let pen = min_d - dist;
                    let mi = self.bodies[i].mass.max(1e-6);
                    let mj = self.bodies[j].mass.max(1e-6);
                    let inv_sum = 1.0 / (1.0 / mi + 1.0 / mj);
                    self.bodies[i].position = (pi - n * (pen * (1.0 / mi) * inv_sum)).to_array();
                    self.bodies[j].position = (pj + n * (pen * (1.0 / mj) * inv_sum)).to_array();

                    let vi = Vec3::from_array(self.bodies[i].velocity);
                    let vj = Vec3::from_array(self.bodies[j].velocity);
                    let rel_v = (vj - vi).dot(n);
                    if rel_v < 0.0 {
                        let e = self.bodies[i].restitution.min(self.bodies[j].restitution);
                        let impulse = -(1.0 + e) * rel_v * inv_sum;
                        self.bodies[i].velocity = (vi - n * (impulse / mi)).to_array();
                        self.bodies[j].velocity = (vj + n * (impulse / mj)).to_array();
                    }
                }
            }
        }
        self.frame += 1;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Particle {
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub age: f64,
    pub lifetime: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticleSystem {
    pub seed: u64,
    pub rng_state: u64,
    pub emitter_origin: [f64; 3],
    pub particles: Vec<Particle>,
    pub drag: f64,
    pub gravity: [f64; 3],
    pub ground_z: f64,
}

impl ParticleSystem {
    pub fn new(seed: u64, origin: [f64; 3]) -> Self {
        Self {
            seed,
            rng_state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15),
            emitter_origin: origin,
            particles: Vec::new(),
            drag: 0.05,
            gravity: [0.0, 0.0, -9.81],
            ground_z: 0.0,
        }
    }

    fn next_f64(&mut self) -> f64 {
        // SplitMix64 deterministic PRNG
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 11) as f64) / ((1u64 << 53) as f64)
    }

    pub fn emit(&mut self, count: usize, speed: f64, lifetime: f64) {
        for _ in 0..count {
            let theta = self.next_f64() * std::f64::consts::TAU;
            let z = self.next_f64() * 2.0 - 1.0;
            let r = (1.0 - z * z).max(0.0).sqrt();
            let dir = Vec3::new(r * theta.cos(), r * theta.sin(), z.abs());
            let sp = speed * (0.5 + 0.5 * self.next_f64());
            let lt = lifetime * (0.8 + 0.4 * self.next_f64());
            let origin = self.emitter_origin;
            self.particles.push(Particle {
                position: origin,
                velocity: (dir * sp).to_array(),
                age: 0.0,
                lifetime: lt,
            });
        }
    }

    pub fn step(&mut self, dt: f64, forces: &[ForceField]) {
        let g = Vec3::from_array(self.gravity);
        for p in &mut self.particles {
            let mut pos = Vec3::from_array(p.position);
            let mut vel = Vec3::from_array(p.velocity);
            let mut acc = g;
            for f in forces {
                acc = acc + f.evaluate_accel(pos);
            }
            vel = (vel + acc * dt) * (1.0 - self.drag * dt).max(0.0);
            pos = pos + vel * dt;
            if pos.z < self.ground_z {
                pos.z = self.ground_z;
                vel.z = -vel.z * 0.4;
            }
            p.position = pos.to_array();
            p.velocity = vel.to_array();
            p.age += dt;
        }
        self.particles.retain(|p| p.age < p.lifetime);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationDiagnostics {
    pub frame: u32,
    pub nan_or_inf_values: usize,
    pub max_constraint_error_m: f64,
    pub stable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationCache {
    pub schema_version: String,
    pub seed: u64,
    pub frame: u32,
    pub payload_json: String,
}

impl SimulationCache {
    pub fn save(&self, path: &Path) -> Result<(), AetherError> {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).map_err(|e| AetherError::IoError(e.to_string()))?;
        }
        let s = serde_json::to_string_pretty(self).map_err(|e| AetherError::IoError(e.to_string()))?;
        fs::write(path, s).map_err(|e| AetherError::IoError(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::Face;

    #[test]
    fn cloth_sim_stays_finite_and_falls_under_gravity() {
        let quad = Mesh::new(
            "Cloth",
            vec![[0.0, 0.0, 2.0], [1.0, 0.0, 2.0], [1.0, 1.0, 2.0], [0.0, 1.0, 2.0]],
            vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
        );
        let mut sim = ClothSimulation::from_mesh(quad, [0, 1], 0.0);
        for _ in 0..20 {
            sim.step(1.0 / 60.0, &[ForceField::Wind { direction: [0.0, 1.0, 0.0], strength: 2.0 }], None);
        }
        let diag = sim.validate();
        assert!(diag.stable, "diag={diag:?}");
        assert!(sim.mesh.vertices[2][2] < 2.0);
        assert_eq!(sim.mesh.vertices[0][2], 2.0);
    }

    #[test]
    fn particles_are_deterministic_for_same_seed() {
        let mut p1 = ParticleSystem::new(12345, [0.0, 0.0, 1.0]);
        let mut p2 = ParticleSystem::new(12345, [0.0, 0.0, 1.0]);
        p1.emit(16, 4.0, 2.0);
        p2.emit(16, 4.0, 2.0);
        p1.step(0.05, &[]);
        p2.step(0.05, &[]);
        assert_eq!(p1.particles[0].position, p2.particles[0].position);
    }

    #[test]
    fn rigid_body_ground_bounce() {
        let mut world = RigidBodyWorld {
            bodies: vec![RigidBody { name: "Ball".into(), position: [0.0, 0.0, 0.6], velocity: [0.0, 0.0, -5.0], mass: 1.0, radius: 0.5, restitution: 0.8, friction: 0.2 }],
            gravity: [0.0, 0.0, -9.81],
            ground_z: 0.0,
            frame: 0,
        };
        for _ in 0..10 {
            world.step(1.0 / 60.0, &[]);
        }
        assert!(world.bodies[0].position[2] >= 0.5);
    }

    #[test]
    fn ccd_anti_tunneling_manifolds_and_cloth_bending_self_collision() {
        // High-speed drop must never tunnel below ground_z + radius = 0.5
        let mut world = RigidBodyWorld {
            bodies: vec![RigidBody { name: "Fast".into(), position: [0.0, 0.0, 2.0], velocity: [3.0, 0.0, -500.0], mass: 2.0, radius: 0.5, restitution: 0.5, friction: 0.4 }],
            gravity: [0.0, 0.0, -9.81],
            ground_z: 0.0,
            frame: 0,
        };
        let rep = step_rigid_world_ccd(&mut world, 1.0 / 60.0, &[]);
        assert_eq!(rep.ccd_clamps, 1);
        assert_eq!(rep.contacts.len(), 1);
        assert!((world.bodies[0].position[2] - 0.5).abs() < 1e-12);
        assert!(world.bodies[0].velocity[0] < 3.0); // Coulomb friction slowed tangential velocity
        assert!(rep.total_energy_j > 0.0);

        // Two-triangle quad gains 1 bending constraint across shared diagonal; overlapping vertex gets separated.
        let mut mesh = Mesh::new(
            "Bend",
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.02]],
            vec![
                Face { vertices: vec![0, 1, 2], material_index: 0, smooth: false },
                Face { vertices: vec![0, 2, 3], material_index: 0, smooth: false },
            ],
        );
        mesh.edges = vec![[0, 1], [1, 2], [2, 0], [2, 3], [3, 0]];
        let mut sim = ClothSimulation::from_mesh(mesh, [0], 0.0);
        assert_eq!(add_cloth_bending_constraints(&mut sim, 0.01), 1);
        let fixes = resolve_cloth_self_collision(&mut sim, 0.1);
        assert!(fixes >= 1);
        assert!(sim.mesh.vertices[4][2] >= 0.09);
    }
}

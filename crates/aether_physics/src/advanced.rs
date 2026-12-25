//! Wave 102 advanced physics solvers:
//! - Cloth **bending constraints** (opposite vertices across shared interior edges)
//! - Spatial-hash **cloth self-collision** repulsion (`thickness` clearance)
//! - Rigid-body **swept CCD ground/plane collision**, **contact manifolds**, and
//!   **mechanical energy** (`KE + PE`) diagnostics.

use super::{ClothSimulation, DistanceConstraint, ForceField, RigidBodyWorld};
use aether_geometry::build_edge_to_faces;
use aether_math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactManifold {
    pub body_a: String,
    pub body_b: String,
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub penetration: f64,
    pub normal_impulse: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigidStepReport {
    pub contacts: Vec<ContactManifold>,
    pub total_kinetic_j: f64,
    pub total_potential_j: f64,
    pub total_energy_j: f64,
    pub ccd_clamps: usize,
}

/// Add diagonal bending constraints between opposite vertices of every pair of adjacent faces.
pub fn add_cloth_bending_constraints(sim: &mut ClothSimulation, compliance: f64) -> usize {
    let e2f = build_edge_to_faces(&sim.mesh);
    let mut added = 0usize;
    for (&[ea, eb], faces) in &e2f {
        if faces.len() != 2 { continue; }
        let f0 = &sim.mesh.faces[faces[0] as usize].vertices;
        let f1 = &sim.mesh.faces[faces[1] as usize].vertices;
        let Some(&opp0) = f0.iter().find(|&&v| v != ea && v != eb) else { continue };
        let Some(&opp1) = f1.iter().find(|&&v| v != ea && v != eb) else { continue };
        if opp0 == opp1 { continue; }
        let p0 = Vec3::from_array(sim.mesh.vertices[opp0 as usize]);
        let p1 = Vec3::from_array(sim.mesh.vertices[opp1 as usize]);
        sim.constraints.push(DistanceConstraint {
            a: opp0 as usize,
            b: opp1 as usize,
            rest_length: p0.distance(p1),
            compliance,
        });
        added += 1;
    }
    added
}

/// Spatial-hash cloth self-collision pass separating non-adjacent vertices closer than `thickness`.
pub fn resolve_cloth_self_collision(sim: &mut ClothSimulation, thickness: f64) -> usize {
    let cell = thickness.max(1e-4);
    let inv = 1.0 / cell;
    let key_of = |p: [f64; 3]| -> (i64, i64, i64) {
        ((p[0] * inv).floor() as i64, (p[1] * inv).floor() as i64, (p[2] * inv).floor() as i64)
    };
    // Build vertex adjacency set so structural neighbors never repel each other.
    let n = sim.mesh.vertices.len();
    let mut adj = vec![Vec::<usize>::new(); n];
    for c in &sim.constraints {
        if c.a < n && c.b < n { adj[c.a].push(c.b); adj[c.b].push(c.a); }
    }
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for (i, &p) in sim.mesh.vertices.iter().enumerate() {
        grid.entry(key_of(p)).or_default().push(i);
    }
    let mut fixes = 0usize;
    for i in 0..n {
        let pi = Vec3::from_array(sim.mesh.vertices[i]);
        let (cx, cy, cz) = key_of(sim.mesh.vertices[i]);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(bucket) = grid.get(&(cx + dx, cy + dy, cz + dz)) else { continue };
                    for &j in bucket {
                        if j <= i || adj[i].contains(&j) { continue; }
                        let pj = Vec3::from_array(sim.mesh.vertices[j]);
                        let dvec = pj - pi;
                        let dist = dvec.length();
                        if dist < thickness && dist > 1e-9 {
                            let pin_i = sim.pinned.contains(&i);
                            let pin_j = sim.pinned.contains(&j);
                            if pin_i && pin_j { continue; }
                            let push = (dvec / dist) * (thickness - dist);
                            if pin_i {
                                sim.mesh.vertices[j] = (pj + push).to_array();
                            } else if pin_j {
                                sim.mesh.vertices[i] = (pi - push).to_array();
                            } else {
                                sim.mesh.vertices[i] = (pi - push * 0.5).to_array();
                                sim.mesh.vertices[j] = (pj + push * 0.5).to_array();
                            }
                            fixes += 1;
                        }
                    }
                }
            }
        }
    }
    fixes
}

/// Step `RigidBodyWorld` with swept CCD ground anti-tunneling, Coulomb friction,
/// contact manifold emission, and kinetic/potential energy accounting.
pub fn step_rigid_world_ccd(world: &mut RigidBodyWorld, dt: f64, forces: &[ForceField]) -> RigidStepReport {
    let g = Vec3::from_array(world.gravity);
    let mut contacts = Vec::new();
    let mut ccd_clamps = 0usize;

    for b in &mut world.bodies {
        let p0 = Vec3::from_array(b.position);
        let mut v = Vec3::from_array(b.velocity);
        let mut a = g;
        for f in forces {
            a = a + f.evaluate_accel(p0) / b.mass.max(1e-6);
        }
        v = v + a * dt;
        let mut p1 = p0 + v * dt;
        let target_z = world.ground_z + b.radius;
        // Swept CCD check: even a high-speed downward step cannot tunnel past `ground_z + radius`.
        if p1.z < target_z || (p0.z >= target_z && p1.z <= target_z) {
            let pen = (target_z - p1.z).max(0.0);
            if p0.z - p1.z > b.radius * 2.0 { ccd_clamps += 1; }
            p1.z = target_z;
            let mut jn = 0.0_f64;
            if v.z < 0.0 {
                let e = b.restitution.clamp(0.0, 1.0);
                jn = -(1.0 + e) * v.z * b.mass.max(1e-6);
                v.z = -v.z * e;
                // Coulomb tangential friction impulse clamped to `mu * jn`
                let vt = Vec3::new(v.x, v.y, 0.0);
                let vt_len = vt.length();
                if vt_len > 1e-12 {
                    let max_jt = b.friction.max(0.0) * jn;
                    let jt = (vt_len * b.mass.max(1e-6)).min(max_jt);
                    let dv = vt / vt_len * (jt / b.mass.max(1e-6));
                    v.x -= dv.x;
                    v.y -= dv.y;
                }
            }
            contacts.push(ContactManifold {
                body_a: b.name.clone(),
                body_b: "Ground".into(),
                point: [p1.x, p1.y, world.ground_z],
                normal: [0.0, 0.0, 1.0],
                penetration: pen,
                normal_impulse: jn,
            });
        }
        b.position = p1.to_array();
        b.velocity = v.to_array();
    }

    // Sphere-sphere manifold resolution
    let nb = world.bodies.len();
    for i in 0..nb {
        for j in (i + 1)..nb {
            let pi = Vec3::from_array(world.bodies[i].position);
            let pj = Vec3::from_array(world.bodies[j].position);
            let delta = pj - pi;
            let dist = delta.length();
            let min_d = world.bodies[i].radius + world.bodies[j].radius;
            if dist < min_d && dist > 1e-9 {
                let n = delta / dist;
                let pen = min_d - dist;
                let mi = world.bodies[i].mass.max(1e-6);
                let mj = world.bodies[j].mass.max(1e-6);
                let inv_sum = 1.0 / (1.0 / mi + 1.0 / mj);
                world.bodies[i].position = (pi - n * (pen * (1.0 / mi) * inv_sum)).to_array();
                world.bodies[j].position = (pj + n * (pen * (1.0 / mj) * inv_sum)).to_array();
                let vi = Vec3::from_array(world.bodies[i].velocity);
                let vj = Vec3::from_array(world.bodies[j].velocity);
                let rel_v = (vj - vi).dot(n);
                let mut impulse = 0.0;
                if rel_v < 0.0 {
                    let e = world.bodies[i].restitution.min(world.bodies[j].restitution);
                    impulse = -(1.0 + e) * rel_v * inv_sum;
                    world.bodies[i].velocity = (vi - n * (impulse / mi)).to_array();
                    world.bodies[j].velocity = (vj + n * (impulse / mj)).to_array();
                }
                contacts.push(ContactManifold {
                    body_a: world.bodies[i].name.clone(),
                    body_b: world.bodies[j].name.clone(),
                    point: (pi + n * world.bodies[i].radius).to_array(),
                    normal: n.to_array(),
                    penetration: pen,
                    normal_impulse: impulse,
                });
            }
        }
    }
    world.frame += 1;

    let g_mag = (-g.z).max(0.0);
    let mut ke = 0.0;
    let mut pe = 0.0;
    for b in &world.bodies {
        let v2 = b.velocity[0] * b.velocity[0] + b.velocity[1] * b.velocity[1] + b.velocity[2] * b.velocity[2];
        ke += 0.5 * b.mass * v2;
        pe += b.mass * g_mag * (b.position[2] - world.ground_z - b.radius).max(0.0);
    }
    RigidStepReport { contacts, total_kinetic_j: ke, total_potential_j: pe, total_energy_j: ke + pe, ccd_clamps }
}

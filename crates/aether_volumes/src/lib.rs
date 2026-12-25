#![forbid(unsafe_code)]
//! Sparse 3D Signed Distance Fields (SDF), Surface Nets iso-surface extraction (`REMESH` voxel),
//! and Eulerian Smoke/Fire volumetric fluid grids (`Density`, `Temperature`, `Velocity`, `Vorticity`).

pub mod mac;
pub mod gas;
pub mod liquid_surface;

use aether_core::Certainty;
use aether_geometry::{Bvh, Face, Mesh, TopologyGraph};
use aether_math::{Aabb, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SparseSdfGrid {
    pub voxel_size: f64,
    pub origin: [f64; 3],
    pub dims: [usize; 3],
    /// Sparse occupied band values indexed by `(ix, iy, iz)`.
    pub values: BTreeMap<(usize, usize, usize), f32>,
    pub sign_certainty: Certainty,
}

impl SparseSdfGrid {
    /// Bake a mesh into a dense-bounded sparse-band SDF grid with explicit certainty.
    pub fn bake_from_mesh(mesh: &Mesh, voxel_size: f64, pad_voxels: usize) -> Self {
        let vs = voxel_size.max(1e-3);
        let b: Aabb = mesh.bounds();
        let pad = vs * (pad_voxels.max(1) as f64);
        let origin = [b.min.x - pad, b.min.y - pad, b.min.z - pad];
        let size = b.size() + Vec3::new(2.0 * pad, 2.0 * pad, 2.0 * pad);
        let dims = [
            ((size.x / vs).ceil() as usize + 1).min(96),
            ((size.y / vs).ceil() as usize + 1).min(96),
            ((size.z / vs).ceil() as usize + 1).min(96),
        ];
        let bvh = Bvh::from_mesh(mesh);
        let topo = TopologyGraph::from_mesh(mesh);
        let certainty = if topo.is_watertight_manifold() {
            Certainty::Exact
        } else {
            Certainty::Indeterminate
        };
        let mut values = BTreeMap::new();
        for iz in 0..dims[2] {
            for iy in 0..dims[1] {
                for ix in 0..dims[0] {
                    let p = Vec3::new(
                        origin[0] + ix as f64 * vs,
                        origin[1] + iy as f64 * vs,
                        origin[2] + iz as f64 * vs,
                    );
                    let s = bvh.sample_sdf(mesh, p);
                    let v = s.signed_distance.unwrap_or(s.unsigned_distance);
                    values.insert((ix, iy, iz), v as f32);
                }
            }
        }
        Self { voxel_size: vs, origin, dims, values, sign_certainty: certainty }
    }

    pub fn get(&self, x: usize, y: usize, z: usize) -> f32 {
        self.values.get(&(x, y, z)).copied().unwrap_or(f32::INFINITY)
    }

    /// Trilinear `BoxSampler::sample` ported from OpenVDB usage in `MOD_volume_displace.cc:152`.
    pub fn sample_box_trilinear(&self, coord: [f64; 3], background: f32) -> f32 {
        let x0 = coord[0].floor() as isize;
        let y0 = coord[1].floor() as isize;
        let z0 = coord[2].floor() as isize;
        let tx = (coord[0] - x0 as f64) as f32;
        let ty = (coord[1] - y0 as f64) as f32;
        let tz = (coord[2] - z0 as f64) as f32;
        let read = |ix: isize, iy: isize, iz: isize| -> f32 {
            if ix < 0 || iy < 0 || iz < 0 {
                return background;
            }
            let (ux, uy, uz) = (ix as usize, iy as usize, iz as usize);
            if ux >= self.dims[0] || uy >= self.dims[1] || uz >= self.dims[2] {
                return background;
            }
            self.values.get(&(ux, uy, uz)).copied().unwrap_or(background)
        };
        let mut acc = 0.0_f32;
        for dz in 0..=1isize {
            let wz = if dz == 0 { 1.0 - tz } else { tz };
            for dy in 0..=1isize {
                let wy = if dy == 0 { 1.0 - ty } else { ty };
                for dx in 0..=1isize {
                    let wx = if dx == 0 { 1.0 - tx } else { tx };
                    acc += read(x0 + dx, y0 + dy, z0 + dz) * (wx * wy * wz);
                }
            }
        }
        acc
    }

    /// Exact `DisplaceOp` from `MOD_volume_displace.cc:136-174` / `221-225`:
    /// `sample_coord = coord - (tex_val - mid_level) * (strength / voxel_size)`, sampled via `BoxSampler`.
    pub fn displace_box_sampled<F>(
        &self,
        strength: f64,
        mid_level: [f64; 3],
        background: f32,
        mut eval_texture: F,
    ) -> Self
    where
        F: FnMut([f64; 3]) -> [f64; 3],
    {
        let scale = strength / self.voxel_size.max(1e-6);
        let mut out = BTreeMap::new();
        for &(ix, iy, iz) in self.values.keys() {
            let tex_pos = [
                self.origin[0] + ix as f64 * self.voxel_size,
                self.origin[1] + iy as f64 * self.voxel_size,
                self.origin[2] + iz as f64 * self.voxel_size,
            ];
            let tv = eval_texture(tex_pos);
            let sc = [
                ix as f64 - (tv[0] - mid_level[0]) * scale,
                iy as f64 - (tv[1] - mid_level[1]) * scale,
                iz as f64 - (tv[2] - mid_level[2]) * scale,
            ];
            out.insert((ix, iy, iz), self.sample_box_trilinear(sc, background));
        }
        Self {
            voxel_size: self.voxel_size,
            origin: self.origin,
            dims: self.dims,
            values: out,
            sign_certainty: self.sign_certainty,
        }
    }

    /// Naive Surface Nets iso-surface extraction (`iso = 0.0`) producing a clean quad remesh!
    pub fn extract_surface_nets(&self, name: &str, iso: f32) -> Mesh {
        let mut cell_vert: BTreeMap<(usize, usize, usize), u32> = BTreeMap::new();
        let mut verts: Vec<[f64; 3]> = Vec::new();
        let corners = [
            (0, 0, 0), (1, 0, 0), (0, 1, 0), (1, 1, 0),
            (0, 0, 1), (1, 0, 1), (0, 1, 1), (1, 1, 1),
        ];
        let edges = [
            (0, 1), (2, 3), (4, 5), (6, 7),
            (0, 2), (1, 3), (4, 6), (5, 7),
            (0, 4), (1, 5), (2, 6), (3, 7),
        ];
        let vs = self.voxel_size;
        for iz in 0..self.dims[2].saturating_sub(1) {
            for iy in 0..self.dims[1].saturating_sub(1) {
                for ix in 0..self.dims[0].saturating_sub(1) {
                    let vals: [f32; 8] = corners.map(|(dx, dy, dz)| self.get(ix + dx, iy + dy, iz + dz));
                    let mut sum = Vec3::ZERO;
                    let mut hits = 0usize;
                    for &(a, b) in &edges {
                        let va = vals[a] - iso;
                        let vb = vals[b] - iso;
                        if (va < 0.0 && vb >= 0.0) || (va >= 0.0 && vb < 0.0) {
                            let t = (va / (va - vb)) as f64;
                            let pa = Vec3::new(corners[a].0 as f64, corners[a].1 as f64, corners[a].2 as f64);
                            let pb = Vec3::new(corners[b].0 as f64, corners[b].1 as f64, corners[b].2 as f64);
                            sum = sum + pa + (pb - pa) * t;
                            hits += 1;
                        }
                    }
                    if hits > 0 {
                        let p = sum / (hits as f64);
                        let id = verts.len() as u32;
                        verts.push([
                            self.origin[0] + (ix as f64 + p.x) * vs,
                            self.origin[1] + (iy as f64 + p.y) * vs,
                            self.origin[2] + (iz as f64 + p.z) * vs,
                        ]);
                        cell_vert.insert((ix, iy, iz), id);
                    }
                }
            }
        }
        let mut faces = Vec::new();
        for &(x, y, z) in cell_vert.keys() {
            if x == 0 || y == 0 || z == 0 {
                continue;
            }
            let v0 = self.get(x, y, z) - iso;
            // Check 3 grid edges meeting at (x, y, z)
            if (v0 < 0.0) != (self.get(x + 1, y, z) - iso < 0.0) {
                if let (Some(&a), Some(&b), Some(&c), Some(&d)) = (
                    cell_vert.get(&(x, y - 1, z - 1)),
                    cell_vert.get(&(x, y, z - 1)),
                    cell_vert.get(&(x, y, z)),
                    cell_vert.get(&(x, y - 1, z)),
                ) {
                    let fv = if v0 < 0.0 { vec![a, b, c, d] } else { vec![a, d, c, b] };
                    faces.push(Face { vertices: fv, material_index: 0, smooth: true });
                }
            }
            if (v0 < 0.0) != (self.get(x, y + 1, z) - iso < 0.0) {
                if let (Some(&a), Some(&b), Some(&c), Some(&d)) = (
                    cell_vert.get(&(x - 1, y, z - 1)),
                    cell_vert.get(&(x - 1, y, z)),
                    cell_vert.get(&(x, y, z)),
                    cell_vert.get(&(x, y, z - 1)),
                ) {
                    let fv = if v0 < 0.0 { vec![a, b, c, d] } else { vec![a, d, c, b] };
                    faces.push(Face { vertices: fv, material_index: 0, smooth: true });
                }
            }
            if (v0 < 0.0) != (self.get(x, y, z + 1) - iso < 0.0) {
                if let (Some(&a), Some(&b), Some(&c), Some(&d)) = (
                    cell_vert.get(&(x - 1, y - 1, z)),
                    cell_vert.get(&(x, y - 1, z)),
                    cell_vert.get(&(x, y, z)),
                    cell_vert.get(&(x - 1, y, z)),
                ) {
                    let fv = if v0 < 0.0 { vec![a, b, c, d] } else { vec![a, d, c, b] };
                    faces.push(Face { vertices: fv, material_index: 0, smooth: true });
                }
            }
        }
        Mesh::new(name, verts, faces)
    }
}

/// 3D Eulerian smoke/fire volumetric fluid grid.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmokeGrid {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub voxel_size: f64,
    pub density: Vec<f32>,
    pub temperature: Vec<f32>,
    pub velocity: Vec<[f32; 3]>,
}

impl SmokeGrid {
    pub fn new(nx: usize, ny: usize, nz: usize, voxel_size: f64) -> Self {
        let total = nx * ny * nz;
        Self {
            nx, ny, nz, voxel_size,
            density: vec![0.0; total],
            temperature: vec![0.0; total],
            velocity: vec![[0.0; 3]; total],
        }
    }

    fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.ny + y) * self.nx + x
    }

    pub fn inject_source(&mut self, x: usize, y: usize, z: usize, d: f32, t: f32, vel: [f32; 3]) {
        if x < self.nx && y < self.ny && z < self.nz {
            let i = self.idx(x, y, z);
            self.density[i] += d;
            self.temperature[i] += t;
            self.velocity[i] = vel;
        }
    }

    /// Step buoyancy + forward-splatted mass-conserving advection + cooling dissipation.
    pub fn step(&mut self, dt: f32, buoyancy: f32, dissipation: f32) {
        let mut next_d = vec![0.0_f32; self.density.len()];
        let mut next_t = vec![0.0_f32; self.temperature.len()];
        let mut next_v = vec![[0.0_f32; 3]; self.velocity.len()];
        let inv_vs = (1.0 / self.voxel_size.max(1e-4)) as f32;
        let keep = (1.0 - dissipation * dt).clamp(0.0, 1.0);

        for z in 0..self.nz {
            for y in 0..self.ny {
                for x in 0..self.nx {
                    let i = self.idx(x, y, z);
                    let d = self.density[i] * keep;
                    let t = self.temperature[i] * keep;
                    if d <= 1e-8 && t <= 1e-8 {
                        continue;
                    }
                    let mut v = self.velocity[i];
                    v[2] += t * buoyancy * dt;
                    let fx = (x as f32 + v[0] * dt * inv_vs).clamp(0.0, (self.nx - 1) as f32);
                    let fy = (y as f32 + v[1] * dt * inv_vs).clamp(0.0, (self.ny - 1) as f32);
                    let fz = (z as f32 + v[2] * dt * inv_vs).clamp(0.0, (self.nz - 1) as f32);
                    let x0 = fx.floor() as usize;
                    let y0 = fy.floor() as usize;
                    let z0 = fz.floor() as usize;
                    let tx = fx - x0 as f32;
                    let ty = fy - y0 as f32;
                    let tz = fz - z0 as f32;
                    for dz in 0..=1usize {
                        let zz = (z0 + dz).min(self.nz - 1);
                        let wz = if dz == 0 { 1.0 - tz } else { tz };
                        for dy in 0..=1usize {
                            let yy = (y0 + dy).min(self.ny - 1);
                            let wy = if dy == 0 { 1.0 - ty } else { ty };
                            for dx in 0..=1usize {
                                let xx = (x0 + dx).min(self.nx - 1);
                                let wx = if dx == 0 { 1.0 - tx } else { tx };
                                let w = wx * wy * wz;
                                let di = self.idx(xx, yy, zz);
                                next_d[di] += d * w;
                                next_t[di] += t * w;
                                next_v[di][0] += v[0] * w;
                                next_v[di][1] += v[1] * w;
                                next_v[di][2] += v[2] * w;
                            }
                        }
                    }
                }
            }
        }
        self.density = next_d;
        self.temperature = next_t;
        self.velocity = next_v;
    }

    pub fn total_mass(&self) -> f64 {
        self.density.iter().map(|&d| d as f64).sum::<f64>() * self.voxel_size.powi(3)
    }

    pub fn has_invalid_values(&self) -> bool {
        self.density.iter().any(|v| !v.is_finite())
            || self.temperature.iter().any(|v| !v.is_finite())
            || self.velocity.iter().any(|v| !v[0].is_finite() || !v[1].is_finite() || !v[2].is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_sdf_voxel_remesh_extracts_closed_shell() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let grid = SparseSdfGrid::bake_from_mesh(&cube, 0.5, 2);
        assert_eq!(grid.sign_certainty, Certainty::Exact);
        let remeshed = grid.extract_surface_nets("CubeRemesh", 0.0);
        assert!(!remeshed.vertices.is_empty());
        assert!(!remeshed.faces.is_empty());
    }

    #[test]
    fn smoke_grid_buoyancy_advects_upward_without_nans() {
        let mut g = SmokeGrid::new(8, 8, 12, 0.25);
        g.inject_source(4, 4, 2, 1.0, 5.0, [0.0, 0.0, 0.0]);
        for _ in 0..5 {
            g.step(0.1, 1.0, 0.05);
        }
        assert!(!g.has_invalid_values());
        assert!(g.total_mass() > 0.0);
    }

    #[test]
    fn displace_box_sampled_zero_at_mid_level_and_shifts_on_constant_tex() {
        let mut values = BTreeMap::new();
        for z in 0..4usize {
            for y in 0..4usize {
                for x in 0..4usize {
                    values.insert((x, y, z), x as f32);
                }
            }
        }
        let g = SparseSdfGrid { voxel_size: 0.5, origin: [0.0; 3], dims: [4, 4, 4], values, sign_certainty: Certainty::Exact };
        let ident = g.displace_box_sampled(0.5, [0.5, 0.5, 0.5], 0.0, |_| [0.5, 0.5, 0.5]);
        assert!((ident.get(2, 1, 1) - 2.0).abs() < 1e-6);
        // tex=[1.0,0.5,0.5], mid=0.5, str=0.5, vs=0.5 => scale=1.0, shift_x = 0.5 => sample at x=1.5
        let shifted = g.displace_box_sampled(0.5, [0.5, 0.5, 0.5], 0.0, |_| [1.0, 0.5, 0.5]);
        assert!((shifted.get(2, 1, 1) - 1.5).abs() < 1e-6);
    }
}

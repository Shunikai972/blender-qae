#![forbid(unsafe_code)]
//! Mutable topological mesh editing inspired by Blender `source/blender/bmesh/`
//! (`BMesh`, `BMVert`, `BMEdge`, `BMFace`), implemented safely in Rust with zero `unsafe`.
//!
//! Provides exact conversions `from_mesh` / `to_mesh` and real modeling operations:
//! - `triangulate` (ShortEdge / LongEdge / Fixed / FixedAlternate)
//! - `merge_by_distance` (`mesh.remove_doubles`)
//! - `flip_normals` (`mesh.flip_normals`)
//! - `recalc_normals_outside` (`mesh.normals_make_consistent`)
//! - `poke_faces` (`mesh.poke`)
//! - `inset_faces` (`mesh.inset`)
//! - `extrude_faces` (`mesh.extrude_region`)
//! - `dissolve_degenerate` (`mesh.dissolve_degenerate`)

pub mod edit;
pub mod modal_w2;

use aether_geometry::{Face, Mesh};
use aether_math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum QuadSplitMethod {
    Fixed,
    FixedAlternate,
    ShortEdge,
    LongEdge,
}

#[derive(Debug, Clone)]
pub struct BMVert {
    pub co: Vec3,
    pub alive: bool,
}

#[derive(Debug, Clone)]
pub struct BMFace {
    pub verts: Vec<u32>,
    pub material_index: u32,
    pub smooth: bool,
    pub alive: bool,
}

#[derive(Debug, Clone)]
pub struct BMesh {
    pub name: String,
    pub verts: Vec<BMVert>,
    pub faces: Vec<BMFace>,
}

impl BMesh {
    pub fn from_mesh(mesh: &Mesh) -> Self {
        let verts = mesh
            .vertices
            .iter()
            .map(|&v| BMVert { co: Vec3::from_array(v), alive: true })
            .collect();
        let faces = mesh
            .faces
            .iter()
            .map(|f| BMFace {
                verts: f.vertices.clone(),
                material_index: f.material_index,
                smooth: f.smooth,
                alive: f.vertices.len() >= 3,
            })
            .collect();
        Self { name: mesh.name.clone(), verts, faces }
    }

    pub fn to_mesh(&self) -> Mesh {
        let mut remap = vec![u32::MAX; self.verts.len()];
        let mut out_verts = Vec::new();
        for (i, v) in self.verts.iter().enumerate() {
            if v.alive {
                remap[i] = out_verts.len() as u32;
                out_verts.push(v.co.to_array());
            }
        }
        let mut out_faces = Vec::new();
        for f in &self.faces {
            if !f.alive || f.verts.len() < 3 {
                continue;
            }
            let mapped: Vec<u32> = f
                .verts
                .iter()
                .filter_map(|&vi| {
                    let r = *remap.get(vi as usize)?;
                    (r != u32::MAX).then_some(r)
                })
                .collect();
            if mapped.len() >= 3 {
                out_faces.push(Face {
                    vertices: mapped,
                    material_index: f.material_index,
                    smooth: f.smooth,
                });
            }
        }
        Mesh::new(&self.name, out_verts, out_faces)
    }

    pub fn add_vert(&mut self, co: Vec3) -> u32 {
        let id = self.verts.len() as u32;
        self.verts.push(BMVert { co, alive: true });
        id
    }

    pub fn add_face(&mut self, verts: Vec<u32>, material_index: u32, smooth: bool) -> u32 {
        let id = self.faces.len() as u32;
        self.faces.push(BMFace { verts, material_index, smooth, alive: true });
        id
    }

    pub fn face_normal(&self, fi: usize) -> Vec3 {
        let f = &self.faces[fi];
        let mut acc = Vec3::ZERO;
        let n = f.verts.len();
        if n < 3 {
            return Vec3::ZERO;
        }
        for i in 0..n {
            let cur = self.verts[f.verts[i] as usize].co;
            let nxt = self.verts[f.verts[(i + 1) % n] as usize].co;
            acc.x += (cur.y - nxt.y) * (cur.z + nxt.z);
            acc.y += (cur.z - nxt.z) * (cur.x + nxt.x);
            acc.z += (cur.x - nxt.x) * (cur.y + nxt.y);
        }
        acc.normalize()
    }

    pub fn flip_normals(&mut self) {
        for f in &mut self.faces {
            if f.alive {
                f.verts.reverse();
            }
        }
    }

    /// Remove duplicate-vertex references inside faces and drop degenerate zero-area faces.
    pub fn dissolve_degenerate(&mut self, area_eps: f64) -> usize {
        let mut removed = 0usize;
        for f in &mut self.faces {
            if !f.alive {
                continue;
            }
            let mut dedup: Vec<u32> = Vec::with_capacity(f.verts.len());
            for &v in &f.verts {
                if dedup.last().copied() != Some(v) {
                    dedup.push(v);
                }
            }
            if dedup.len() > 1 && dedup.first() == dedup.last() {
                dedup.pop();
            }
            if dedup.len() < 3 {
                f.alive = false;
                removed += 1;
                continue;
            }
            let mut area2 = Vec3::ZERO;
            let p0 = self.verts[dedup[0] as usize].co;
            for i in 1..(dedup.len() - 1) {
                let p1 = self.verts[dedup[i] as usize].co;
                let p2 = self.verts[dedup[i + 1] as usize].co;
                area2 = area2 + (p1 - p0).cross(p2 - p0);
            }
            if area2.length() * 0.5 <= area_eps {
                f.alive = false;
                removed += 1;
            } else {
                f.verts = dedup;
            }
        }
        removed
    }

    /// Spatial-grid vertex weld matching Blender `mesh.remove_doubles` / `GEO_mesh_merge_verts`.
    /// Returns number of merged vertices.
    pub fn merge_by_distance(&mut self, threshold: f64) -> usize {
        if threshold <= 0.0 || self.verts.is_empty() {
            return 0;
        }
        let cell = threshold.max(1e-9);
        let thresh2 = threshold * threshold;
        let mut grid: BTreeMap<(i64, i64, i64), Vec<usize>> = BTreeMap::new();
        let mut remap: Vec<u32> = (0..self.verts.len() as u32).collect();
        let mut merged = 0usize;

        for i in 0..self.verts.len() {
            if !self.verts[i].alive {
                continue;
            }
            let p = self.verts[i].co;
            let gx = (p.x / cell).floor() as i64;
            let gy = (p.y / cell).floor() as i64;
            let gz = (p.z / cell).floor() as i64;
            let mut target = None;
            'search: for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(bucket) = grid.get(&(gx + dx, gy + dy, gz + dz)) {
                            for &cand in bucket {
                                if self.verts[cand].co.distance_sq(p) <= thresh2 {
                                    target = Some(cand);
                                    break 'search;
                                }
                            }
                        }
                    }
                }
            }
            if let Some(t) = target {
                remap[i] = t as u32;
                self.verts[i].alive = false;
                merged += 1;
            } else {
                grid.entry((gx, gy, gz)).or_default().push(i);
            }
        }

        if merged > 0 {
            for f in &mut self.faces {
                if !f.alive {
                    continue;
                }
                for v in &mut f.verts {
                    *v = remap[*v as usize];
                }
            }
            self.dissolve_degenerate(1e-14);
            // Deduplicate faces that collapse onto the exact same vertex set (matching Blender GEO_mesh_merge_verts)
            let mut seen_faces: BTreeSet<Vec<u32>> = BTreeSet::new();
            for f in &mut self.faces {
                if !f.alive {
                    continue;
                }
                let mut key = f.verts.clone();
                key.sort_unstable();
                if !seen_faces.insert(key) {
                    f.alive = false;
                }
            }
        }
        merged
    }

    /// Triangulate faces with at least `min_vertices` vertices using quad split mode.
    pub fn triangulate(&mut self, quad_method: QuadSplitMethod, min_vertices: usize) {
        let min_v = min_vertices.max(4);
        let old_faces = std::mem::take(&mut self.faces);
        for f in old_faces {
            if !f.alive {
                continue;
            }
            if f.verts.len() < min_v {
                self.faces.push(f);
                continue;
            }
            if f.verts.len() == 4 {
                let [v0, v1, v2, v3] = [f.verts[0], f.verts[1], f.verts[2], f.verts[3]];
                let split_02 = match quad_method {
                    QuadSplitMethod::Fixed => true,
                    QuadSplitMethod::FixedAlternate => false,
                    QuadSplitMethod::ShortEdge => {
                        self.verts[v0 as usize].co.distance_sq(self.verts[v2 as usize].co)
                            <= self.verts[v1 as usize].co.distance_sq(self.verts[v3 as usize].co)
                    }
                    QuadSplitMethod::LongEdge => {
                        self.verts[v0 as usize].co.distance_sq(self.verts[v2 as usize].co)
                            >= self.verts[v1 as usize].co.distance_sq(self.verts[v3 as usize].co)
                    }
                };
                if split_02 {
                    self.add_face(vec![v0, v1, v2], f.material_index, f.smooth);
                    self.add_face(vec![v0, v2, v3], f.material_index, f.smooth);
                } else {
                    self.add_face(vec![v0, v1, v3], f.material_index, f.smooth);
                    self.add_face(vec![v1, v2, v3], f.material_index, f.smooth);
                }
            } else {
                let v0 = f.verts[0];
                for i in 1..(f.verts.len() - 1) {
                    self.add_face(vec![v0, f.verts[i], f.verts[i + 1]], f.material_index, f.smooth);
                }
            }
        }
    }

    /// Poke selected faces (or all faces if `face_indices` is `None`): insert centroid vertex & fan.
    pub fn poke_faces(&mut self, face_indices: Option<&[usize]>) {
        let targets: BTreeSet<usize> = match face_indices {
            Some(list) => list.iter().copied().collect(),
            None => (0..self.faces.len()).collect(),
        };
        let old_len = self.faces.len();
        for fi in 0..old_len {
            if !self.faces[fi].alive || !targets.contains(&fi) {
                continue;
            }
            let f = self.faces[fi].clone();
            let mut c = Vec3::ZERO;
            for &vi in &f.verts {
                c = c + self.verts[vi as usize].co;
            }
            c = c / (f.verts.len() as f64);
            let cv = self.add_vert(c);
            self.faces[fi].alive = false;
            let n = f.verts.len();
            for i in 0..n {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % n];
                self.add_face(vec![a, b, cv], f.material_index, f.smooth);
            }
        }
    }

    /// Inset faces individually toward their centroid by `thickness` (0.0..1.0 fraction or distance).
    pub fn inset_faces(&mut self, face_indices: &[usize], fraction: f64) {
        let t = fraction.clamp(0.01, 0.99);
        for &fi in face_indices {
            if fi >= self.faces.len() || !self.faces[fi].alive {
                continue;
            }
            let f = self.faces[fi].clone();
            let n = f.verts.len();
            let mut c = Vec3::ZERO;
            for &vi in &f.verts {
                c = c + self.verts[vi as usize].co;
            }
            c = c / (n as f64);
            let mut inner = Vec::with_capacity(n);
            for &vi in &f.verts {
                let p = self.verts[vi as usize].co;
                inner.push(self.add_vert(p + (c - p) * t));
            }
            self.faces[fi].alive = false;
            for i in 0..n {
                let j = (i + 1) % n;
                self.add_face(
                    vec![f.verts[i], f.verts[j], inner[j], inner[i]],
                    f.material_index,
                    f.smooth,
                );
            }
            self.add_face(inner, f.material_index, f.smooth);
        }
    }

    /// Inset faces individually by `thickness` in meters (`bmesh.ops.inset_individual`, default `use_even_offset=false`).
    pub fn inset_faces_distance(&mut self, face_indices: &[usize], thickness: f64) {
        if thickness <= 0.0 { return; }
        for &fi in face_indices {
            if fi >= self.faces.len() || !self.faces[fi].alive { continue; }
            let f = self.faces[fi].clone();
            let n = f.verts.len();
            let fnrm = self.face_normal(fi);
            let mut inner = Vec::with_capacity(n);
            for i in 0..n {
                let v_prev = self.verts[f.verts[(i + n - 1) % n] as usize].co;
                let v_cur = self.verts[f.verts[i] as usize].co;
                let v_next = self.verts[f.verts[(i + 1) % n] as usize].co;
                let e_prev = (v_prev - v_cur).normalize();
                let e_next = (v_next - v_cur).normalize();
                let t_prev = fnrm.cross(e_prev).normalize();
                let t_next = e_next.cross(fnrm).normalize();
                let mut tang = (t_prev + t_next).try_normalize().unwrap_or((e_prev + e_next).normalize());
                if tang.dot(e_prev) + tang.dot(e_next) < 0.0 { tang = -tang; }
                inner.push(self.add_vert(v_cur + tang * thickness));
            }
            self.faces[fi].alive = false;
            for i in 0..n {
                let j = (i + 1) % n;
                self.add_face(vec![f.verts[i], f.verts[j], inner[j], inner[i]], f.material_index, f.smooth);
            }
            self.add_face(inner, f.material_index, f.smooth);
        }
    }

    /// Extrude a region of faces along their averaged normal by `distance`, creating boundary side quads.
    /// Keeps original base faces (reversed winding) when extruding an open boundary sheet (matching Blender).
    pub fn extrude_region(&mut self, face_indices: &[usize], distance: f64) {
        let sel: BTreeSet<usize> = face_indices
            .iter()
            .copied()
            .filter(|&i| i < self.faces.len() && self.faces[i].alive)
            .collect();
        if sel.is_empty() {
            return;
        }
        // Compute averaged normal of selected region
        let mut avg_n = Vec3::ZERO;
        for &fi in &sel {
            avg_n = avg_n + self.face_normal(fi);
        }
        let dir = avg_n.try_normalize().unwrap_or(Vec3::Z) * distance;

        // Collect directed edge counts inside selection to identify region boundary edges
        let mut all_dir_edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for f in &self.faces {
            if !f.alive { continue; }
            let n = f.verts.len();
            for i in 0..n {
                *all_dir_edges.entry((f.verts[i], f.verts[(i + 1) % n])).or_insert(0) += 1;
            }
        }
        let mut dir_edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        let mut used_verts = BTreeSet::new();
        for &fi in &sel {
            let fv = &self.faces[fi].verts;
            let n = fv.len();
            for i in 0..n {
                used_verts.insert(fv[i]);
                *dir_edges.entry((fv[i], fv[(i + 1) % n])).or_insert(0) += 1;
            }
        }
        let mut dup_map: BTreeMap<u32, u32> = BTreeMap::new();
        for v in used_verts {
            let p = self.verts[v as usize].co + dir;
            dup_map.insert(v, self.add_vert(p));
        }
        // Keep base cap (reversed) if region is an open boundary sheet (no unselected opposite faces)
        let is_open_sheet = dir_edges.keys().all(|&(a, b)| !all_dir_edges.contains_key(&(b, a)));
        let base_caps: Vec<BMFace> = if is_open_sheet {
            sel.iter().map(|&fi| {
                let mut f = self.faces[fi].clone();
                f.verts.reverse();
                f
            }).collect()
        } else {
            Vec::new()
        };
        // Create side quads along boundary directed edges (those whose reverse isn't in `sel`)
        for (&(a, b), _) in &dir_edges {
            if !dir_edges.contains_key(&(b, a)) {
                let da = dup_map[&a];
                let db = dup_map[&b];
                self.add_face(vec![a, b, db, da], 0, false);
            }
        }
        // Shift selected faces onto duplicated vertices
        for &fi in &sel {
            for v in &mut self.faces[fi].verts {
                *v = dup_map[v];
            }
        }
        for cap in base_caps {
            self.faces.push(cap);
        }
    }

    /// Make face winding consistent across connected components and flip closed shells outward.
    pub fn recalc_normals_outside(&mut self) {
        let mut edge_uses: BTreeMap<[u32; 2], Vec<(usize, u32, u32)>> = BTreeMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            if !f.alive {
                continue;
            }
            let n = f.verts.len();
            for i in 0..n {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % n];
                let key = if a < b { [a, b] } else { [b, a] };
                edge_uses.entry(key).or_default().push((fi, a, b));
            }
        }
        let mut visited = vec![false; self.faces.len()];
        for start in 0..self.faces.len() {
            if !self.faces[start].alive || visited[start] {
                continue;
            }
            let mut comp = Vec::new();
            let mut q = VecDeque::new();
            visited[start] = true;
            q.push_back(start);
            while let Some(fi) = q.pop_front() {
                comp.push(fi);
                let fv = self.faces[fi].verts.clone();
                let n = fv.len();
                for i in 0..n {
                    let a = fv[i];
                    let b = fv[(i + 1) % n];
                    let key = if a < b { [a, b] } else { [b, a] };
                    if let Some(uses) = edge_uses.get(&key) {
                        if uses.len() == 2 {
                            let (other_fi, oa, ob) = if uses[0].0 == fi { uses[1] } else { uses[0] };
                            if !visited[other_fi] {
                                // Neighbor must traverse shared edge in opposite direction (oa==b && ob==a)
                                if oa == a && ob == b {
                                    self.faces[other_fi].verts.reverse();
                                }
                                visited[other_fi] = true;
                                q.push_back(other_fi);
                            }
                        }
                    }
                }
            }
            // Check signed volume of component; flip if negative
            let mut vol6 = 0.0;
            for &fi in &comp {
                let fv = &self.faces[fi].verts;
                let p0 = self.verts[fv[0] as usize].co;
                for i in 1..(fv.len() - 1) {
                    let p1 = self.verts[fv[i] as usize].co;
                    let p2 = self.verts[fv[i + 1] as usize].co;
                    vol6 += p0.dot(p1.cross(p2));
                }
            }
            if vol6 < -1e-12 {
                for &fi in &comp {
                    self.faces[fi].verts.reverse();
                }
            }
        }
    }

    /// Bridge two equal-length edge loops with quads (`BMO_bridge_loops` concept).
    pub fn bridge_edge_loops(&mut self, loop_a: &[u32], loop_b: &[u32], closed: bool) -> usize {
        let n = loop_a.len().min(loop_b.len());
        if n < 2 { return 0; }
        let segs = if closed { n } else { n - 1 };
        let mut added = 0usize;
        for i in 0..segs {
            let j = (i + 1) % n;
            self.add_face(vec![loop_a[i], loop_a[j], loop_b[j], loop_b[i]], 0, false);
            added += 1;
        }
        added
    }

    /// Split a quad (or n-gon) face by connecting two opposite edge slots at interpolation `factor`.
    pub fn loop_cut_face(&mut self, face_index: usize, edge_slot: usize, factor: f64) -> Option<usize> {
        let f = self.faces.get(face_index)?;
        if !f.alive || f.verts.len() != 4 { return None; }
        let t = factor.clamp(0.01, 0.99);
        let fv = f.verts.clone();
        let mat = f.material_index;
        let sm = f.smooth;
        let e0 = edge_slot % 4;
        let a = fv[e0];
        let b = fv[(e0 + 1) % 4];
        let c = fv[(e0 + 2) % 4];
        let d = fv[(e0 + 3) % 4];
        let p_ab = self.verts[a as usize].co + (self.verts[b as usize].co - self.verts[a as usize].co) * t;
        let p_dc = self.verts[d as usize].co + (self.verts[c as usize].co - self.verts[d as usize].co) * t;
        let v_ab = self.add_vert(p_ab);
        let v_dc = self.add_vert(p_dc);
        self.faces[face_index].verts = vec![a, v_ab, v_dc, d];
        self.add_face(vec![v_ab, b, c, v_dc], mat, sm);
        Some(self.faces.len() - 1)
    }

    /// Merge two adjacent faces sharing a single directed edge into one dissolved n-gon (`BM_faces_join_pair`).
    pub fn dissolve_face_pair(&mut self, fa: usize, fb: usize) -> bool {
        if fa == fb || fa >= self.faces.len() || fb >= self.faces.len() { return false; }
        if !self.faces[fa].alive || !self.faces[fb].alive { return false; }
        let va = self.faces[fa].verts.clone();
        let vb = self.faces[fb].verts.clone();
        let mut shared = None;
        for i in 0..va.len() {
            let a0 = va[i];
            let a1 = va[(i + 1) % va.len()];
            for j in 0..vb.len() {
                let b0 = vb[j];
                let b1 = vb[(j + 1) % vb.len()];
                if a0 == b1 && a1 == b0 {
                    shared = Some((i, j));
                    break;
                }
            }
            if shared.is_some() { break; }
        }
        let Some((ia, ib)) = shared else { return false };
        let mut merged = Vec::with_capacity(va.len() + vb.len() - 2);
        for k in 1..va.len() {
            merged.push(va[(ia + k) % va.len()]);
        }
        for k in 1..vb.len() {
            merged.push(vb[(ib + k) % vb.len()]);
        }
        // Remove the endpoint duplicates only at splice seams (already excluded by starting at k=1)
        merged.dedup();
        if merged.len() > 1 && merged.first() == merged.last() { merged.pop(); }
        if merged.len() < 3 { return false; }
        self.faces[fa].verts = merged;
        self.faces[fb].alive = false;
        true
    }

    /// Knife-style planar cut: bisect every edge straddling `plane_point`/`plane_normal` and split intersected faces along the cut chord, returning cut vertex count.
    pub fn knife_bisect_edges(&mut self, plane_point: Vec3, plane_normal: Vec3) -> usize {
        let n = plane_normal.normalize();
        let mut split_map: BTreeMap<[u32; 2], u32> = BTreeMap::new();
        let orig_faces = self.faces.len();
        for fi in 0..orig_faces {
            if !self.faces[fi].alive { continue; }
            let fv = self.faces[fi].verts.clone();
            let mat = self.faces[fi].material_index;
            let sm = self.faces[fi].smooth;
            let mut new_verts = Vec::with_capacity(fv.len() + 2);
            let mut cut_positions = Vec::new();
            for i in 0..fv.len() {
                let a = fv[i];
                let b = fv[(i + 1) % fv.len()];
                new_verts.push(a);
                let pa = self.verts[a as usize].co;
                let pb = self.verts[b as usize].co;
                let da = (pa - plane_point).dot(n);
                let db = (pb - plane_point).dot(n);
                if (da > 1e-9 && db < -1e-9) || (da < -1e-9 && db > 1e-9) {
                    let key = if a < b { [a, b] } else { [b, a] };
                    let nv = *split_map.entry(key).or_insert_with(|| {
                        let t = da / (da - db);
                        self.add_vert(pa + (pb - pa) * t)
                    });
                    cut_positions.push(new_verts.len());
                    new_verts.push(nv);
                }
            }
            if cut_positions.len() == 2 {
                let c0 = cut_positions[0];
                let c1 = cut_positions[1];
                let f_a = new_verts[c0..=c1].to_vec();
                let mut f_b = new_verts[c1..].to_vec();
                f_b.extend_from_slice(&new_verts[..=c0]);
                self.faces[fi].verts = f_a;
                if f_b.len() >= 3 {
                    self.add_face(f_b, mat, sm);
                }
            } else {
                self.faces[fi].verts = new_verts;
            }
        }
        split_map.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::TopologyGraph;

    #[test]
    fn extrude_and_inset_preserve_watertight_cube() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let mut bm = BMesh::from_mesh(&cube);
        bm.extrude_region(&[1], 1.0); // +Z face
        let out = bm.to_mesh();
        assert!(TopologyGraph::from_mesh(&out).is_watertight_manifold());
        assert!((out.signed_volume() - 12.0).abs() < 1e-10, "vol={}", out.signed_volume());

        let mut bm2 = BMesh::from_mesh(&cube);
        bm2.inset_faces(&[1], 0.3);
        let out2 = bm2.to_mesh();
        assert!(TopologyGraph::from_mesh(&out2).is_watertight_manifold());
        assert!((out2.signed_volume() - 8.0).abs() < 1e-10);
    }

    #[test]
    fn merge_by_distance_and_recalc_normals_work() {
        let mut cube = Mesh::create_box("Cube", [1.0, 1.0, 1.0]);
        cube.faces[0].vertices.reverse(); // invert one face intentionally
        let mut bm = BMesh::from_mesh(&cube);
        bm.recalc_normals_outside();
        let fixed = bm.to_mesh();
        assert!(TopologyGraph::from_mesh(&fixed).is_watertight_manifold());
        assert!(fixed.signed_volume() > 0.99);

        let mut bm3 = BMesh::from_mesh(&cube);
        bm3.add_vert(Vec3::new(0.5, 0.5, 0.5)); // duplicate corner
        assert_eq!(bm3.merge_by_distance(1e-4), 1);
    }

    #[test]
    fn bridge_loop_cut_dissolve_and_knife_bisect_work() {
        let mut bm = BMesh::from_mesh(&Mesh::new("Empty", vec![], vec![]));
        let a0 = bm.add_vert(Vec3::new(0.0, 0.0, 0.0));
        let a1 = bm.add_vert(Vec3::new(1.0, 0.0, 0.0));
        let a2 = bm.add_vert(Vec3::new(1.0, 1.0, 0.0));
        let a3 = bm.add_vert(Vec3::new(0.0, 1.0, 0.0));
        let b0 = bm.add_vert(Vec3::new(0.0, 0.0, 2.0));
        let b1 = bm.add_vert(Vec3::new(1.0, 0.0, 2.0));
        let b2 = bm.add_vert(Vec3::new(1.0, 1.0, 2.0));
        let b3 = bm.add_vert(Vec3::new(0.0, 1.0, 2.0));
        assert_eq!(bm.bridge_edge_loops(&[a0, a1, a2, a3], &[b0, b1, b2, b3], true), 4);

        let f2 = bm.loop_cut_face(0, 0, 0.5).expect("quad cut");
        assert!(bm.dissolve_face_pair(0, f2));
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let mut kbm = BMesh::from_mesh(&cube);
        assert_eq!(kbm.knife_bisect_edges(Vec3::ZERO, Vec3::Z), 4);
    }
}

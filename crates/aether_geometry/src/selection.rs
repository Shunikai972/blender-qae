//! Edit-Mode geometric selection, visibility (hide/reveal), and query selection helpers
//! mirroring Blender `source/blender/bmesh/intern/bmesh_marking.cc` and `editors/mesh/editmesh_select.cc`.

use crate::{AttributeValues, Mesh, TopologyGraph};
use aether_math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SelectMode {
    Vert,
    Edge,
    #[default]
    Face,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MeshSelection {
    pub mode: SelectMode,
    pub verts: BTreeSet<u32>,
    /// Indices into `mesh.edges` (canonical `[min, max]` sorted order).
    pub edges: BTreeSet<u32>,
    pub faces: BTreeSet<u32>,
    pub hidden_verts: BTreeSet<u32>,
    pub hidden_edges: BTreeSet<u32>,
    pub hidden_faces: BTreeSet<u32>,
    pub active_vert: Option<u32>,
    pub active_face: Option<u32>,
}

impl MeshSelection {
    pub fn is_empty(&self) -> bool {
        self.verts.is_empty() && self.edges.is_empty() && self.faces.is_empty()
    }

    pub fn prune_to_mesh(&mut self, mesh: &Mesh) {
        let nv = mesh.vertices.len() as u32;
        let ne = mesh.edges.len() as u32;
        let nf = mesh.faces.len() as u32;
        self.verts.retain(|&v| v < nv);
        self.edges.retain(|&e| e < ne);
        self.faces.retain(|&f| f < nf);
        self.hidden_verts.retain(|&v| v < nv);
        self.hidden_edges.retain(|&e| e < ne);
        self.hidden_faces.retain(|&f| f < nf);
        if self.active_vert.is_some_and(|v| v >= nv) {
            self.active_vert = None;
        }
        if self.active_face.is_some_and(|f| f >= nf) {
            self.active_face = None;
        }
    }

    pub fn deselect_all(&mut self) {
        self.verts.clear();
        self.edges.clear();
        self.faces.clear();
        self.active_vert = None;
        self.active_face = None;
    }

    pub fn select_all(&mut self, mesh: &Mesh) {
        self.verts = (0..mesh.vertices.len() as u32)
            .filter(|v| !self.hidden_verts.contains(v))
            .collect();
        self.edges = (0..mesh.edges.len() as u32)
            .filter(|e| !self.hidden_edges.contains(e))
            .collect();
        self.faces = (0..mesh.faces.len() as u32)
            .filter(|f| !self.hidden_faces.contains(f))
            .collect();
        self.active_face = self.faces.iter().next_back().copied();
        self.active_vert = self.verts.iter().next_back().copied();
    }

    pub fn invert(&mut self, mesh: &Mesh) {
        match self.mode {
            SelectMode::Vert => {
                let prev = std::mem::take(&mut self.verts);
                self.verts = (0..mesh.vertices.len() as u32)
                    .filter(|v| !self.hidden_verts.contains(v) && !prev.contains(v))
                    .collect();
                self.sync_edges_and_faces_from_verts(mesh);
            }
            SelectMode::Edge => {
                let prev = std::mem::take(&mut self.edges);
                self.edges = (0..mesh.edges.len() as u32)
                    .filter(|e| !self.hidden_edges.contains(e) && !prev.contains(e))
                    .collect();
                self.verts.clear();
                for &ei in &self.edges {
                    if let Some(&[a, b]) = mesh.edges.get(ei as usize) {
                        self.verts.insert(a);
                        self.verts.insert(b);
                    }
                }
                self.faces.clear();
                self.sync_faces_from_verts(mesh);
            }
            SelectMode::Face => {
                let prev = std::mem::take(&mut self.faces);
                self.faces = (0..mesh.faces.len() as u32)
                    .filter(|f| !self.hidden_faces.contains(f) && !prev.contains(f))
                    .collect();
                self.sync_from_faces(mesh);
            }
        }
    }

    pub fn select_by_indices(
        &mut self,
        mesh: &Mesh,
        verts: &[u32],
        edges: &[u32],
        faces: &[u32],
        extend: bool,
    ) {
        if !extend {
            self.deselect_all();
        }
        let nv = mesh.vertices.len() as u32;
        let ne = mesh.edges.len() as u32;
        let nf = mesh.faces.len() as u32;
        if !faces.is_empty() {
            self.mode = SelectMode::Face;
            for &fi in faces {
                if fi < nf && !self.hidden_faces.contains(&fi) {
                    self.faces.insert(fi);
                    self.active_face = Some(fi);
                }
            }
            self.sync_from_faces(mesh);
        }
        if !edges.is_empty() {
            if faces.is_empty() {
                self.mode = SelectMode::Edge;
            }
            for &ei in edges {
                if ei < ne && !self.hidden_edges.contains(&ei) {
                    self.edges.insert(ei);
                    if let Some(&[a, b]) = mesh.edges.get(ei as usize) {
                        self.verts.insert(a);
                        self.verts.insert(b);
                    }
                }
            }
        }
        if !verts.is_empty() {
            if faces.is_empty() && edges.is_empty() {
                self.mode = SelectMode::Vert;
            }
            for &vi in verts {
                if vi < nv && !self.hidden_verts.contains(&vi) {
                    self.verts.insert(vi);
                    self.active_vert = Some(vi);
                }
            }
            if faces.is_empty() && edges.is_empty() {
                self.sync_edges_and_faces_from_verts(mesh);
            }
        }
    }

    pub fn sync_from_faces(&mut self, mesh: &Mesh) {
        let edge_map = build_edge_index(mesh);
        for &fi in &self.faces {
            if let Some(f) = mesh.faces.get(fi as usize) {
                let n = f.vertices.len();
                for i in 0..n {
                    let a = f.vertices[i];
                    let b = f.vertices[(i + 1) % n];
                    self.verts.insert(a);
                    if let Some(&ei) = edge_map.get(&canon_edge(a, b)) {
                        self.edges.insert(ei);
                    }
                }
            }
        }
    }

    pub fn sync_edges_and_faces_from_verts(&mut self, mesh: &Mesh) {
        self.edges.clear();
        for (ei, &[a, b]) in mesh.edges.iter().enumerate() {
            if !self.hidden_edges.contains(&(ei as u32))
                && self.verts.contains(&a)
                && self.verts.contains(&b)
            {
                self.edges.insert(ei as u32);
            }
        }
        self.sync_faces_from_verts(mesh);
    }

    pub fn sync_faces_from_verts(&mut self, mesh: &Mesh) {
        self.faces.clear();
        for (fi, f) in mesh.faces.iter().enumerate() {
            if !self.hidden_faces.contains(&(fi as u32))
                && !f.vertices.is_empty()
                && f.vertices.iter().all(|v| self.verts.contains(v))
            {
                self.faces.insert(fi as u32);
            }
        }
    }

    pub fn select_by_bounds(&mut self, mesh: &Mesh, min: [f64; 3], max: [f64; 3], extend: bool) {
        if !extend {
            self.deselect_all();
        }
        for (vi, &p) in mesh.vertices.iter().enumerate() {
            let vi32 = vi as u32;
            if self.hidden_verts.contains(&vi32) {
                continue;
            }
            if p[0] >= min[0]
                && p[0] <= max[0]
                && p[1] >= min[1]
                && p[1] <= max[1]
                && p[2] >= min[2]
                && p[2] <= max[2]
            {
                self.verts.insert(vi32);
            }
        }
        self.sync_edges_and_faces_from_verts(mesh);
    }

    pub fn select_by_normal(
        &mut self,
        mesh: &Mesh,
        dir: [f64; 3],
        max_angle_rad: f64,
        extend: bool,
    ) {
        if !extend {
            self.deselect_all();
        }
        let target = Vec3::from_array(dir).try_normalize().unwrap_or(Vec3::Z);
        let min_dot = max_angle_rad.clamp(0.0, std::f64::consts::PI).cos();
        self.mode = SelectMode::Face;
        for (fi, &n) in mesh.face_normals.iter().enumerate() {
            let fi32 = fi as u32;
            if self.hidden_faces.contains(&fi32) {
                continue;
            }
            if Vec3::from_array(n).dot(target) + 1e-12 >= min_dot {
                self.faces.insert(fi32);
                self.active_face = Some(fi32);
            }
        }
        self.sync_from_faces(mesh);
    }

    pub fn select_by_attribute(
        &mut self,
        mesh: &Mesh,
        name: &str,
        min_val: f64,
        max_val: f64,
        extend: bool,
    ) -> bool {
        let Some(attr) = mesh.custom_attributes.iter().find(|a| a.name == name) else {
            return false;
        };
        if !extend {
            self.deselect_all();
        }
        let hit = |idx: u32, v: f64| -> bool { v >= min_val && v <= max_val && idx < u32::MAX };
        let matches: Vec<u32> = match &attr.values {
            AttributeValues::Float(vs) => vs
                .iter()
                .enumerate()
                .filter_map(|(i, &v)| hit(i as u32, v as f64).then_some(i as u32))
                .collect(),
            AttributeValues::Int(vs) => vs
                .iter()
                .enumerate()
                .filter_map(|(i, &v)| hit(i as u32, v as f64).then_some(i as u32))
                .collect(),
            AttributeValues::Bool(vs) => vs
                .iter()
                .enumerate()
                .filter_map(|(i, &v)| hit(i as u32, if v { 1.0 } else { 0.0 }).then_some(i as u32))
                .collect(),
            AttributeValues::Vec3(vs) => vs
                .iter()
                .enumerate()
                .filter_map(|(i, &v)| {
                    let mag = Vec3::from_array([v[0] as f64, v[1] as f64, v[2] as f64]).length();
                    hit(i as u32, mag).then_some(i as u32)
                })
                .collect(),
        };
        match attr.domain.as_str() {
            "FACE" => {
                self.mode = SelectMode::Face;
                for fi in matches {
                    if (fi as usize) < mesh.faces.len() && !self.hidden_faces.contains(&fi) {
                        self.faces.insert(fi);
                    }
                }
                self.sync_from_faces(mesh);
            }
            "EDGE" => {
                self.mode = SelectMode::Edge;
                for ei in matches {
                    if (ei as usize) < mesh.edges.len() && !self.hidden_edges.contains(&ei) {
                        self.edges.insert(ei);
                        let [a, b] = mesh.edges[ei as usize];
                        self.verts.insert(a);
                        self.verts.insert(b);
                    }
                }
            }
            _ => {
                self.mode = SelectMode::Vert;
                for vi in matches {
                    if (vi as usize) < mesh.vertices.len() && !self.hidden_verts.contains(&vi) {
                        self.verts.insert(vi);
                    }
                }
                self.sync_edges_and_faces_from_verts(mesh);
            }
        }
        true
    }

    /// Flood-select connected faces from seeds; when `sharpness_rad` is `Some`,
    /// stop crossing edges whose dihedral angle exceeds `sharpness_rad`
    /// (matches `mesh.faces_select_linked_flat`).
    pub fn select_linked_faces(
        &mut self,
        mesh: &Mesh,
        seeds: &[u32],
        sharpness_rad: Option<f64>,
        extend: bool,
    ) {
        let seed_list: Vec<u32> = if !seeds.is_empty() {
            seeds.to_vec()
        } else if let Some(af) = self.active_face {
            vec![af]
        } else {
            self.faces.iter().copied().collect()
        };
        if !extend {
            self.deselect_all();
        }
        let min_cos = sharpness_rad.map(|a| a.clamp(0.0, std::f64::consts::PI).cos());
        let adj = build_edge_to_faces(mesh);
        let mut q = VecDeque::new();
        let mut visited = BTreeSet::new();
        for s in seed_list {
            if (s as usize) < mesh.faces.len() && !self.hidden_faces.contains(&s) && visited.insert(s) {
                q.push_back(s);
            }
        }
        while let Some(fi) = q.pop_front() {
            self.faces.insert(fi);
            let f = &mesh.faces[fi as usize];
            let n0 = Vec3::from_array(mesh.face_normals.get(fi as usize).copied().unwrap_or([0.0; 3]));
            let len = f.vertices.len();
            for i in 0..len {
                let key = canon_edge(f.vertices[i], f.vertices[(i + 1) % len]);
                if let Some(nbrs) = adj.get(&key) {
                    for &nf in nbrs {
                        if nf == fi || self.hidden_faces.contains(&nf) || visited.contains(&nf) {
                            continue;
                        }
                        if let Some(mc) = min_cos {
                            let n1 = Vec3::from_array(
                                mesh.face_normals.get(nf as usize).copied().unwrap_or([0.0; 3]),
                            );
                            if n0.dot(n1) + 1e-12 < mc {
                                continue;
                            }
                        }
                        visited.insert(nf);
                        q.push_back(nf);
                    }
                }
            }
        }
        self.mode = SelectMode::Face;
        self.sync_from_faces(mesh);
    }

    /// Select edges whose incident faces meet at angle >= `sharpness_rad` (matches `mesh.edges_select_sharp`).
    pub fn select_sharp_edges(&mut self, mesh: &Mesh, sharpness_rad: f64, extend: bool) {
        if !extend {
            self.deselect_all();
        }
        let max_cos = sharpness_rad.clamp(0.0, std::f64::consts::PI).cos();
        let adj = build_edge_to_faces(mesh);
        self.mode = SelectMode::Edge;
        for (ei, &[a, b]) in mesh.edges.iter().enumerate() {
            let ei32 = ei as u32;
            if self.hidden_edges.contains(&ei32) {
                continue;
            }
            if let Some(fs) = adj.get(&canon_edge(a, b)) {
                let sharp = if fs.len() == 2 {
                    let n0 = Vec3::from_array(mesh.face_normals[fs[0] as usize]);
                    let n1 = Vec3::from_array(mesh.face_normals[fs[1] as usize]);
                    n0.dot(n1) <= max_cos + 1e-12
                } else {
                    fs.len() != 2
                };
                if sharp {
                    self.edges.insert(ei32);
                    self.verts.insert(a);
                    self.verts.insert(b);
                }
            }
        }
    }

    /// Walk parallel opposite edges across adjacent quads (`mesh.edgering_select`).
    pub fn select_edge_ring(&mut self, mesh: &Mesh, seed_edge: u32, extend: bool) {
        if (seed_edge as usize) >= mesh.edges.len() {
            return;
        }
        if !extend {
            self.deselect_all();
        }
        let edge_idx = build_edge_index(mesh);
        let adj = build_edge_to_faces(mesh);
        let mut q = VecDeque::new();
        let mut seen = BTreeSet::new();
        seen.insert(seed_edge);
        q.push_back(seed_edge);
        while let Some(ei) = q.pop_front() {
            if self.hidden_edges.contains(&ei) {
                continue;
            }
            let [a, b] = mesh.edges[ei as usize];
            self.edges.insert(ei);
            self.verts.insert(a);
            self.verts.insert(b);
            if let Some(fs) = adj.get(&canon_edge(a, b)) {
                for &fi in fs {
                    let fv = &mesh.faces[fi as usize].vertices;
                    if fv.len() != 4 {
                        continue;
                    }
                    for s in 0..4 {
                        let e0 = fv[s];
                        let e1 = fv[(s + 1) % 4];
                        if canon_edge(e0, e1) == canon_edge(a, b) {
                            let opp = canon_edge(fv[(s + 2) % 4], fv[(s + 3) % 4]);
                            if let Some(&oe) = edge_idx.get(&opp) {
                                if seen.insert(oe) {
                                    q.push_back(oe);
                                }
                            }
                        }
                    }
                }
            }
        }
        self.mode = SelectMode::Edge;
    }

    pub fn select_non_manifold(&mut self, mesh: &Mesh) {
        self.deselect_all();
        let topo = TopologyGraph::from_mesh(mesh);
        let edge_idx = build_edge_index(mesh);
        self.mode = SelectMode::Edge;
        for (key, fs) in topo.edge_keys.iter().zip(&topo.edge_to_faces) {
            if fs.len() != 2 {
                if let Some(&ei) = edge_idx.get(key) {
                    self.edges.insert(ei);
                    self.verts.insert(key[0]);
                    self.verts.insert(key[1]);
                }
            }
        }
    }

    pub fn hide_selected(&mut self, mesh: &Mesh, unselected: bool) {
        if unselected {
            for vi in 0..mesh.vertices.len() as u32 {
                if !self.verts.contains(&vi) {
                    self.hidden_verts.insert(vi);
                }
            }
            for ei in 0..mesh.edges.len() as u32 {
                if !self.edges.contains(&ei) {
                    self.hidden_edges.insert(ei);
                }
            }
            for fi in 0..mesh.faces.len() as u32 {
                if !self.faces.contains(&fi) {
                    self.hidden_faces.insert(fi);
                }
            }
        } else {
            self.hidden_verts.extend(self.verts.iter().copied());
            self.hidden_edges.extend(self.edges.iter().copied());
            self.hidden_faces.extend(self.faces.iter().copied());
            self.deselect_all();
        }
    }

    pub fn reveal_all(&mut self, _mesh: &Mesh, select: bool) {
        if select {
            self.verts.extend(self.hidden_verts.iter().copied());
            self.edges.extend(self.hidden_edges.iter().copied());
            self.faces.extend(self.hidden_faces.iter().copied());
        }
        self.hidden_verts.clear();
        self.hidden_edges.clear();
        self.hidden_faces.clear();
    }

    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "mode": self.mode,
            "verts": self.verts.len(),
            "edges": self.edges.len(),
            "faces": self.faces.len(),
            "hidden_verts": self.hidden_verts.len(),
            "hidden_edges": self.hidden_edges.len(),
            "hidden_faces": self.hidden_faces.len(),
            "active_vert": self.active_vert,
            "active_face": self.active_face,
        })
    }
}

pub fn canon_edge(a: u32, b: u32) -> [u32; 2] {
    if a < b { [a, b] } else { [b, a] }
}

pub fn build_edge_index(mesh: &Mesh) -> BTreeMap<[u32; 2], u32> {
    mesh.edges
        .iter()
        .enumerate()
        .map(|(i, &[a, b])| (canon_edge(a, b), i as u32))
        .collect()
}

pub fn build_edge_to_faces(mesh: &Mesh) -> BTreeMap<[u32; 2], Vec<u32>> {
    let mut map: BTreeMap<[u32; 2], Vec<u32>> = BTreeMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let n = f.vertices.len();
        for i in 0..n {
            map.entry(canon_edge(f.vertices[i], f.vertices[(i + 1) % n]))
                .or_default()
                .push(fi as u32);
        }
    }
    map
}

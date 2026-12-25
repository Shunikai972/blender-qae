//! Read-only topology graph analysis for exact meshes.

use crate::Mesh;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopologySummary {
    pub vertex_count: usize,
    pub edge_count: usize,
    pub face_count: usize,
    pub connected_components: usize,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub isolated_vertices: usize,
    pub is_closed: bool,
    pub is_manifold: bool,
    pub is_orientable_consistent: bool,
    pub euler_characteristic: i64,
    pub genus: Option<i64>,
    pub valence_min: usize,
    pub valence_max: usize,
    pub valence_avg: f64,
    pub edge_loops_detected: usize,
}

#[derive(Debug, Clone)]
pub struct TopologyGraph {
    pub vertex_to_edges: Vec<Vec<usize>>,
    pub edge_to_faces: Vec<Vec<usize>>,
    pub face_neighbors: Vec<Vec<usize>>,
    pub edge_keys: Vec<[u32; 2]>,
    pub connected_components: usize,
    pub boundary_edges: Vec<usize>,
    pub non_manifold_edges: Vec<usize>,
    pub isolated_vertices: Vec<usize>,
    pub is_orientable_consistent: bool,
    pub euler_characteristic: i64,
    pub edge_loops_detected: usize,
}

impl TopologyGraph {
    pub fn from_mesh(mesh: &Mesh) -> Self {
        let nv = mesh.vertices.len();
        let mut edge_map: BTreeMap<[u32; 2], usize> = BTreeMap::new();
        let mut edge_keys: Vec<[u32; 2]> = Vec::new();
        let mut edge_to_faces: Vec<Vec<usize>> = Vec::new();
        let mut directed_count: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        let mut vertex_to_edges: Vec<Vec<usize>> = vec![Vec::new(); nv];
        let mut face_neighbors: Vec<Vec<usize>> = vec![Vec::new(); mesh.faces.len()];

        for (fi, f) in mesh.faces.iter().enumerate() {
            let len = f.vertices.len();
            if len < 2 {
                continue;
            }
            for i in 0..len {
                let a = f.vertices[i];
                let b = f.vertices[(i + 1) % len];
                *directed_count.entry((a, b)).or_insert(0) += 1;
                let key = if a < b { [a, b] } else { [b, a] };
                let ei = *edge_map.entry(key).or_insert_with(|| {
                    let id = edge_keys.len();
                    edge_keys.push(key);
                    edge_to_faces.push(Vec::new());
                    if (key[0] as usize) < nv {
                        vertex_to_edges[key[0] as usize].push(id);
                    }
                    if (key[1] as usize) < nv {
                        vertex_to_edges[key[1] as usize].push(id);
                    }
                    id
                });
                edge_to_faces[ei].push(fi);
            }
        }

        // Face adjacency via shared edges
        for ef in &edge_to_faces {
            if ef.len() >= 2 {
                for i in 0..ef.len() {
                    for j in (i + 1)..ef.len() {
                        let a = ef[i];
                        let b = ef[j];
                        if !face_neighbors[a].contains(&b) {
                            face_neighbors[a].push(b);
                        }
                        if !face_neighbors[b].contains(&a) {
                            face_neighbors[b].push(a);
                        }
                    }
                }
            }
        }

        let boundary_edges: Vec<usize> = edge_to_faces
            .iter()
            .enumerate()
            .filter_map(|(i, fs)| if fs.len() == 1 { Some(i) } else { None })
            .collect();
        let non_manifold_edges: Vec<usize> = edge_to_faces
            .iter()
            .enumerate()
            .filter_map(|(i, fs)| if fs.len() > 2 { Some(i) } else { None })
            .collect();
        let isolated_vertices: Vec<usize> = vertex_to_edges
            .iter()
            .enumerate()
            .filter_map(|(i, es)| if es.is_empty() { Some(i) } else { None })
            .collect();

        // Consistent winding check: no directed edge appears twice
        let is_orientable_consistent = directed_count.values().all(|&c| c <= 1)
            && non_manifold_edges.is_empty();

        // Connected components over vertices connected by edges
        let mut visited = vec![false; nv];
        let mut components = 0;
        for v in 0..nv {
            if visited[v] || vertex_to_edges[v].is_empty() {
                continue;
            }
            components += 1;
            let mut q = VecDeque::new();
            visited[v] = true;
            q.push_back(v);
            while let Some(u) = q.pop_front() {
                for &ei in &vertex_to_edges[u] {
                    let [a, b] = edge_keys[ei];
                    let nxt = if a as usize == u { b as usize } else { a as usize };
                    if nxt < nv && !visited[nxt] {
                        visited[nxt] = true;
                        q.push_back(nxt);
                    }
                }
            }
        }

        // Count boundary loops as a fast loop metric
        let mut edge_loops_detected = 0;
        if !boundary_edges.is_empty() {
            let mut b_vis = vec![false; edge_keys.len()];
            let mut v_b_edges: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
            for &ei in &boundary_edges {
                v_b_edges.entry(edge_keys[ei][0]).or_default().push(ei);
                v_b_edges.entry(edge_keys[ei][1]).or_default().push(ei);
            }
            for &start in &boundary_edges {
                if b_vis[start] {
                    continue;
                }
                edge_loops_detected += 1;
                let mut q = VecDeque::new();
                b_vis[start] = true;
                q.push_back(start);
                while let Some(cur) = q.pop_front() {
                    for v in edge_keys[cur] {
                        if let Some(adj) = v_b_edges.get(&v) {
                            for &ne in adj {
                                if !b_vis[ne] {
                                    b_vis[ne] = true;
                                    q.push_back(ne);
                                }
                            }
                        }
                    }
                }
            }
        }

        let euler = (nv as i64) - (edge_keys.len() as i64) + (mesh.faces.len() as i64);

        Self {
            vertex_to_edges,
            edge_to_faces,
            face_neighbors,
            edge_keys,
            connected_components: components,
            boundary_edges,
            non_manifold_edges,
            isolated_vertices,
            is_orientable_consistent,
            euler_characteristic: euler,
            edge_loops_detected,
        }
    }

    pub fn is_closed(&self) -> bool {
        self.boundary_edges.is_empty() && !self.edge_keys.is_empty()
    }

    pub fn is_manifold(&self) -> bool {
        self.non_manifold_edges.is_empty() && self.isolated_vertices.is_empty()
    }

    pub fn is_watertight_manifold(&self) -> bool {
        self.is_closed() && self.is_manifold() && self.is_orientable_consistent
    }

    pub fn summary(&self) -> TopologySummary {
        let mut vmin = usize::MAX;
        let mut vmax = 0;
        let mut vsum = 0;
        for es in &self.vertex_to_edges {
            let d = es.len();
            vmin = vmin.min(d);
            vmax = vmax.max(d);
            vsum += d;
        }
        if self.vertex_to_edges.is_empty() {
            vmin = 0;
        }
        let vavg = if self.vertex_to_edges.is_empty() {
            0.0
        } else {
            (vsum as f64) / (self.vertex_to_edges.len() as f64)
        };
        let genus = if self.is_watertight_manifold() && self.connected_components == 1 {
            Some((2 - self.euler_characteristic) / 2)
        } else {
            None
        };
        TopologySummary {
            vertex_count: self.vertex_to_edges.len(),
            edge_count: self.edge_keys.len(),
            face_count: self.face_neighbors.len(),
            connected_components: self.connected_components,
            boundary_edges: self.boundary_edges.len(),
            non_manifold_edges: self.non_manifold_edges.len(),
            isolated_vertices: self.isolated_vertices.len(),
            is_closed: self.is_closed(),
            is_manifold: self.is_manifold(),
            is_orientable_consistent: self.is_orientable_consistent,
            euler_characteristic: self.euler_characteristic,
            genus,
            valence_min: vmin,
            valence_max: vmax,
            valence_avg: vavg,
            edge_loops_detected: self.edge_loops_detected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Face, Mesh};

    #[test]
    fn cube_is_watertight_genus_zero() {
        let cube = Mesh::create_box("Cube", [1.0, 1.0, 1.0]);
        let topo = TopologyGraph::from_mesh(&cube);
        let s = topo.summary();
        assert!(topo.is_watertight_manifold());
        assert_eq!(s.euler_characteristic, 2);
        assert_eq!(s.genus, Some(0));
        assert_eq!(s.boundary_edges, 0);
        assert_eq!(s.non_manifold_edges, 0);
    }

    #[test]
    fn open_quad_detects_boundary_loop() {
        let quad = Mesh::new(
            "Quad",
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
        );
        let topo = TopologyGraph::from_mesh(&quad);
        assert!(!topo.is_closed());
        assert!(!topo.is_watertight_manifold());
        assert_eq!(topo.boundary_edges.len(), 4);
        assert_eq!(topo.edge_loops_detected, 1);
    }
}

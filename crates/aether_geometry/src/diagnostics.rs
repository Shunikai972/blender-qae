use crate::Mesh;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Issue {
    pub code: String, pub domain: String, pub index: usize,
    pub related_indices: Vec<u32>, pub expected: String, pub actual: String,
    pub position: Option<[f64; 3]>,
}
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Report {
    pub total: usize, pub offset: usize, pub issues: Vec<Issue>,
}
struct Collector { total: usize, offset: usize, limit: usize, issues: Vec<Issue> }
impl Collector {
    fn new(offset: usize, limit: usize) -> Self {
        Self { total: 0, offset, limit: limit.min(256), issues: Vec::new() }
    }
    fn push(&mut self, issue: Issue) {
        let current = self.total;
        self.total = self.total.saturating_add(1);
        if current >= self.offset && current - self.offset < self.limit { self.issues.push(issue); }
    }
    fn finish(self) -> Report {
        Report { total: self.total, offset: self.offset, issues: self.issues }
    }
}
fn position(mesh: &Mesh, index: usize) -> Option<[f64; 3]> {
    let p = *mesh.vertices.get(index)?;
    if p.iter().all(|v| v.is_finite()) { Some(p) } else { None }
}
pub fn diagnose(mesh: &Mesh, offset: usize, limit: usize) -> Report {
    let mut out = Collector::new(offset, limit);
    for (index, vertex) in mesh.vertices.iter().enumerate() {
        if vertex.iter().any(|v| !v.is_finite()) {
            out.push(Issue {
                code: "nonfinite_vertex".into(), domain: "vertex".into(), index,
                related_indices: vec![], expected: "finite coordinates".into(),
                actual: "non-finite coordinate".into(), position: None,
            });
        }
    }
    for (index, face) in mesh.faces.iter().enumerate() {
        let pos = face.vertices.first().and_then(|&i| position(mesh, i as usize));
        if face.vertices.len() < 3 {
            out.push(Issue {
                code: "short_face".into(), domain: "face".into(), index,
                related_indices: face.vertices.iter().copied().take(16).collect(),
                expected: "at least 3 vertices".into(),
                actual: format!("{} vertices", face.vertices.len()), position: pos,
            });
        }
        let mut seen = BTreeSet::new();
        let (mut invalid, mut repeated) = (Vec::new(), Vec::new());
        let (mut invalid_count, mut repeated_count) = (0, 0);
        for &v in &face.vertices {
            if v as usize >= mesh.vertices.len() {
                invalid_count += 1;
                if invalid.len() < 16 { invalid.push(v); }
            }
            if !seen.insert(v) {
                repeated_count += 1;
                if repeated.len() < 16 { repeated.push(v); }
            }
        }
        if invalid_count > 0 {
            out.push(Issue {
                code: "invalid_face_index".into(), domain: "face".into(), index,
                related_indices: invalid, expected: format!("vertex indices < {}", mesh.vertices.len()),
                actual: format!("{invalid_count} invalid index occurrence(s)"), position: pos,
            });
        }
        if repeated_count > 0 {
            out.push(Issue {
                code: "repeated_face_vertex".into(), domain: "face".into(), index,
                related_indices: repeated, expected: "unique face vertices".into(),
                actual: format!("{repeated_count} repeated occurrence(s)"), position: pos,
            });
        }
        if face.material_index as usize >= mesh.material_slots.len().max(1) {
            out.push(Issue {
                code: "invalid_material_slot".into(), domain: "face".into(), index,
                related_indices: Vec::new(),
                expected: if mesh.material_slots.is_empty() { "material index 0".into() }
                    else { format!("material index < {}", mesh.material_slots.len()) },
                actual: format!("material index {}", face.material_index), position: pos,
            });
        }
    }
    for (index, edge) in mesh.edges.iter().enumerate() {
        let invalid: Vec<u32> = edge.iter().copied().filter(|v| *v as usize >= mesh.vertices.len()).collect();
        if !invalid.is_empty() {
            out.push(Issue {
                code: "invalid_edge_endpoint".into(), domain: "edge".into(), index,
                related_indices: invalid, expected: format!("vertex indices < {}", mesh.vertices.len()),
                actual: format!("endpoints {:?}", edge), position: position(mesh, edge[0] as usize),
            });
        }
        if edge[0] == edge[1] {
            let v = edge[0];
            out.push(Issue {
                code: "repeated_edge_endpoint".into(), domain: "edge".into(), index,
                related_indices: vec![v], expected: "distinct endpoints".into(),
                actual: format!("endpoint {v} repeated"), position: position(mesh, v as usize),
            });
        }
    }
    out.finish()
}
#[cfg(test)]
mod tests {
    use super::*; use crate::Face;
    #[test]
    fn clean_invalid_and_paginated() {
        let mut mesh = Mesh::new("Input", vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]], vec![Face {
            vertices: vec![0,1,2], material_index: 0, smooth: false }]);
        assert_eq!(diagnose(&mesh, 0, 256).total, 0);
        mesh.faces[0].vertices = vec![0,0,9]; mesh.faces[0].material_index = 1;
        let report = diagnose(&mesh, 0, 256);
        assert_eq!((report.total, report.issues.len()), (3, 3));
        let page = diagnose(&mesh, 1, 1);
        assert_eq!((page.total, page.offset, page.issues.len()), (3, 1, 1));
        assert_eq!(page.issues[0].code, "repeated_face_vertex");
        mesh.edges.push([100,100]);
        assert_eq!(diagnose(&mesh,0,0).total,5);
        assert!(diagnose(&mesh,0,0).issues.is_empty());
    }
}

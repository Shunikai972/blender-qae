use crate::Mesh;
use serde::Serialize;
#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub kind: String, pub face_id: Option<usize>, pub edge_id: Option<usize>, pub vertex_ids: Vec<u32>,
    pub centroid: [f64; 3], pub area: Option<f64>, pub edge_length: Option<f64>,
    pub area_epsilon: f64, pub edge_epsilon: f64,
}
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub issues: Vec<Issue>, pub total_issues: usize, pub offset: usize, pub limit: usize,
    pub scanned_edges: usize, pub scanned_faces: usize, pub area_measure: String,
}
fn centroid(points: &[[f64; 3]]) -> [f64; 3] {
    let mut c = [0.0; 3];
    for p in points { for k in 0..3 { c[k] += p[k] / points.len() as f64; } }
    c
}
pub fn measure_face_quality(mesh: &Mesh, offset: usize, limit: usize, area_epsilon: f64, edge_epsilon: f64) -> Result<Report, String> {
    if mesh.vertices.len()>1_000_000 || mesh.edges.len()>2_000_000 || mesh.faces.len()>500_000 { return Err("shape quality budget exceeded".into()); }
    if !area_epsilon.is_finite() || area_epsilon < 0.0 || !edge_epsilon.is_finite() || edge_epsilon < 0.0 {
        return Err("epsilons must be finite and nonnegative".into());
    }
    if mesh.vertices.iter().flatten().any(|x| !x.is_finite()) {
        return Err("non-finite vertex coordinate".into());
    }
    let page_limit = limit.min(256);
    let mut report = Report {
        issues: vec![], total_issues: 0, offset, limit: page_limit,
        scanned_edges: mesh.edges.len(), scanned_faces: mesh.faces.len(),
        area_measure: "Newell projected area".into(),
    };
    let mut emit = |issue: Issue| {
        let index = report.total_issues;
        report.total_issues += 1;
        if index >= offset && index - offset < page_limit { report.issues.push(issue); }
    };
    for (edge_id, edge) in mesh.edges.iter().enumerate() {
        let (a, b) = (edge[0] as usize, edge[1] as usize);
        let (pa, pb) = match (mesh.vertices.get(a), mesh.vertices.get(b)) {
            (Some(pa), Some(pb)) => (pa, pb),
            _ => return Err(format!("invalid reference in edge {edge_id}")),
        };
        let d = [pa[0] - pb[0], pa[1] - pb[1], pa[2] - pb[2]];
        let length = d.iter().map(|x| x * x).sum::<f64>().sqrt();
        if !length.is_finite() { return Err(format!("non-finite length in edge {edge_id}")); }
        if length <= edge_epsilon {
            emit(Issue { kind: "zero_or_near_zero_edge".into(), face_id: None, edge_id:Some(edge_id), vertex_ids: edge.to_vec(), centroid: centroid(&[*pa, *pb]), area: None, edge_length: Some(length), area_epsilon, edge_epsilon });
        }
    }
    for (face_id, face) in mesh.faces.iter().enumerate() {
        let ids = &face.vertices;
        if ids.is_empty() { return Err(format!("face {face_id} has no vertices")); }
        if ids.len()>100_000 {return Err(format!("face {face_id} exceeds corner budget"));}
        let mut points = Vec::with_capacity(ids.len());
        for &id in ids {
            let p = mesh.vertices.get(id as usize).ok_or_else(|| format!("invalid reference in face {face_id}"))?;
            points.push(*p);
        }
        let mut normal = [0.0; 3];
        for i in 0..points.len() {
            let (p, q) = (points[i], points[(i + 1) % points.len()]);
            normal[0] += (p[1] - q[1]) * (p[2] + q[2]);
            normal[1] += (p[2] - q[2]) * (p[0] + q[0]);
            normal[2] += (p[0] - q[0]) * (p[1] + q[1]);
        }
        let area = 0.5 * normal.iter().map(|x| x * x).sum::<f64>().sqrt();
        if !area.is_finite() { return Err(format!("non-finite Newell area in face {face_id}")); }
        if area <= area_epsilon {
            emit(Issue { kind: "degenerate_newell_projected_area".into(), face_id: Some(face_id), edge_id:None, vertex_ids: ids.iter().take(16).copied().collect(), centroid: centroid(&points), area: Some(area), edge_length: None, area_epsilon, edge_epsilon });
        }
    }
    drop(emit);
    Ok(report)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Face;
    fn mesh(vertices: Vec<[f64; 3]>, edges: Vec<[u32; 2]>, faces: Vec<Vec<u32>>) -> Mesh {
        {let mut mesh=Mesh::new("Input", vertices, faces.into_iter().map(|indices| Face { vertices:indices,material_index:0,smooth:false }).collect());mesh.edges=edges;mesh}
    }
    #[test]
    fn zero_edge_with_distinct_vertices() {
        let m = mesh(vec![[0.0; 3], [0.0; 3], [1.0, 0.0, 0.0]], vec![[0, 1]], vec![]);
        let r = measure_face_quality(&m, 0, 256, 0.0, 0.0).unwrap();
        assert_eq!(r.total_issues, 1);
        assert_eq!(r.issues[0].vertex_ids, vec![0, 1]);
    }
    #[test]
    fn collinear_face_and_good_triangle() {
        let mut m = mesh(vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], vec![], vec![vec![0, 1, 2], vec![3, 4, 5]]);
        m.vertices[4] = [2.0, 0.0, 0.0];
        m.vertices[5] = [3.0, 0.0, 0.0];
        let r = measure_face_quality(&m, 0, 256, 0.0, 0.0).unwrap();
        assert_eq!(r.total_issues, 1);
        assert_eq!(r.issues[0].face_id, Some(1));
        assert!(r.issues[0].kind.contains("newell"));
    }
}

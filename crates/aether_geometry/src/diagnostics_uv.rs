use crate::Mesh;

#[derive(serde::Serialize)]
pub struct UvIssue {
    pub kind: String,
    pub layer_name: String,
    pub layer_index: usize,
    pub face_index: Option<usize>,
    pub corner_index: Option<usize>,
    pub expected: String,
    pub actual: String,
}

#[derive(serde::Serialize)]
pub struct UvReport {
    pub total_issues: usize,
    pub issues: Vec<UvIssue>,
    pub offset: usize,
    pub limit: usize,
}

pub fn validate_uvs(mesh: &Mesh, offset: usize, limit: usize) -> UvReport {
    let limit = limit.min(256);
    let (mut total, mut issues) = (0, Vec::new());
    let mut add = |kind: &str, name: &str, layer_index: usize, face_index: Option<usize>, corner_index: Option<usize>, expected: String, actual: String| {
        if total >= offset && issues.len() < limit {
            issues.push(UvIssue { kind: kind.into(), layer_name: name.into(), layer_index, face_index, corner_index, expected, actual });
        }
        total += 1;
    };
    for (layer_index, layer) in mesh.uv_layers.iter().enumerate() {
        if layer.face_corner_uvs.len() != mesh.faces.len() {
            add("layer_face_count", &layer.name, layer_index, None, None, mesh.faces.len().to_string(), layer.face_corner_uvs.len().to_string());
        }
        for (face_index, corners) in layer.face_corner_uvs.iter().enumerate() {
            if let Some(face) = mesh.faces.get(face_index) {
                if corners.len() != face.vertices.len() {
                    add("face_corner_count", &layer.name, layer_index, Some(face_index), None, face.vertices.len().to_string(), corners.len().to_string());
                }
            }
            for (corner_index, uv) in corners.iter().enumerate() {
                if uv.iter().any(|v| !v.is_finite()) {
                    add("nonfinite_uv", &layer.name, layer_index, Some(face_index), Some(corner_index), "finite UV".into(), format!("{:?}", uv));
                }
            }
        }
    }
    drop(add);
    UvReport { total_issues: total, issues, offset, limit }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Face, UvLayer};

    fn mesh() -> Mesh {
        Mesh::new("Input", vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            vec![Face { vertices: vec![0, 1, 2], material_index: 0, smooth: false }])
    }

    #[test]
    fn validates_uvs_and_ignores_udim() {
        let mut mesh = mesh();
        mesh.uv_layers = vec![
            UvLayer { name: "bad".into(), face_corner_uvs: vec![vec![[0., 0.], [f32::NAN, 0.]]] },
            UvLayer { name: "missing".into(), face_corner_uvs: vec![] },
            UvLayer { name: "udim".into(), face_corner_uvs: vec![vec![[1., 0.], [2., 0.], [1., 1.]]] },
        ];
        let report = validate_uvs(&mesh, 0, 256);
        assert_eq!(report.total_issues, 3);
        assert_eq!(report.issues.len(), 3);
        assert!(report.issues.iter().any(|i| i.kind == "face_corner_count"));
        assert!(report.issues.iter().any(|i| i.kind == "nonfinite_uv"));
        assert!(report.issues.iter().any(|i| i.kind == "layer_face_count"));
    }

    #[test]
    fn paginates_and_caps_issues() {
        let mut mesh = mesh();
        mesh.uv_layers = (0..300).map(|i| UvLayer { name: i.to_string(), face_corner_uvs: vec![] }).collect();
        let page = validate_uvs(&mesh, 10, 2);
        assert_eq!(page.total_issues, 300);
        assert_eq!(page.issues.len(), 2);
        assert_eq!(page.issues[0].layer_index, 10);
        assert_eq!(validate_uvs(&mesh, 0, 1000).issues.len(), 256);
    }
}

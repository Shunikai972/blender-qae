//! Pure-Rust SVG vector line-art exporter & 3D silhouette/crease extractor modeled on
//! `source/blender/freestyle/` / Grease Pencil SVG output.

use aether_geometry::{canon_edge, Mesh};
use aether_math::Vec3;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Extract projected 2D silhouette, boundary, and crease edges from a 3D mesh for a pinhole camera.
/// When `include_backfaces` is `false`, crease edges where both incident faces point away from the camera are omitted.
pub fn extract_silhouette_and_crease_segments(
    mesh: &Mesh,
    cam_pos: [f64; 3],
    cam_target: [f64; 3],
    fov_y_deg: f64,
    width: u32,
    height: u32,
    crease_angle_rad: f64,
    include_backfaces: bool,
) -> Vec<([f64; 2], [f64; 2])> {
    let cp = Vec3::from_array(cam_pos);
    let tgt = Vec3::from_array(cam_target);
    let fwd = (tgt - cp).try_normalize().unwrap_or(Vec3::new(0.0, 1.0, 0.0));
    let up_hint = if fwd.z.abs() > 0.98 { Vec3::Y } else { Vec3::Z };
    let right = fwd.cross(up_hint).try_normalize().unwrap_or(Vec3::X);
    let up = right.cross(fwd).try_normalize().unwrap_or(Vec3::Z);
    let tan_h = (fov_y_deg.to_radians() * 0.5).tan().max(1e-6);
    let aspect = width.max(1) as f64 / height.max(1) as f64;
    let cos_crease = crease_angle_rad.cos();

    let mut face_normals = Vec::with_capacity(mesh.faces.len());
    let mut face_front = Vec::with_capacity(mesh.faces.len());
    let mut edge_faces: BTreeMap<[u32; 2], Vec<usize>> = BTreeMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let (n, center) = if f.vertices.len() >= 3 {
            let p0 = Vec3::from_array(mesh.vertices[f.vertices[0] as usize]);
            let p1 = Vec3::from_array(mesh.vertices[f.vertices[1] as usize]);
            let p2 = Vec3::from_array(mesh.vertices[f.vertices[2] as usize]);
            let mut c = Vec3::new(0.0, 0.0, 0.0);
            for &vi in &f.vertices {
                let p = Vec3::from_array(mesh.vertices[vi as usize]);
                c = c + p;
            }
            c = c * (1.0 / f.vertices.len() as f64);
            ((p1 - p0).cross(p2 - p0).try_normalize().unwrap_or(Vec3::Z), c)
        } else {
            (Vec3::Z, Vec3::new(0.0, 0.0, 0.0))
        };
        face_normals.push(n);
        face_front.push(n.dot(cp - center) > 0.0);
        for k in 0..f.vertices.len() {
            let a = f.vertices[k];
            let b = f.vertices[(k + 1) % f.vertices.len()];
            edge_faces.entry(canon_edge(a, b)).or_default().push(fi);
        }
    }

    let project = |p: [f64; 3]| -> Option<[f64; 2]> {
        let d = Vec3::from_array(p) - cp;
        let z = d.dot(fwd);
        if z <= 1e-4 {
            return None;
        }
        let ndc_x = d.dot(right) / (z * tan_h * aspect);
        let ndc_y = d.dot(up) / (z * tan_h);
        Some([
            (ndc_x * 0.5 + 0.5) * width as f64,
            (0.5 - ndc_y * 0.5) * height as f64,
        ])
    };

    let mut segs = Vec::new();
    for ([a, b], adj) in edge_faces {
        let keep = match adj.as_slice() {
            [_only] => true,
            [f0, f1] => {
                let is_sil = face_front[*f0] != face_front[*f1];
                let is_crease = face_normals[*f0].dot(face_normals[*f1]) < cos_crease;
                let any_front = face_front[*f0] || face_front[*f1];
                is_sil || (is_crease && (include_backfaces || any_front))
            }
            _ => true,
        };
        if keep {
            if let (Some(pa), Some(pb)) = (project(mesh.vertices[a as usize]), project(mesh.vertices[b as usize])) {
                segs.push((pa, pb));
            }
        }
    }
    segs
}

/// Export projected 2D polyline segments (`[[x0, y0], [x1, y1]]`) as a valid SVG 1.1 document.
pub fn export_svg_lines(width: u32, height: u32, segments: &[([f64; 2], [f64; 2])], stroke_color: &str, stroke_width: f64) -> String {
    let mut s = String::with_capacity(256 + segments.len() * 64);
    let _ = writeln!(s, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#
    );
    let _ = writeln!(s, r#"  <g fill="none" stroke="{stroke_color}" stroke-width="{stroke_width:.2}" stroke-linecap="round">"#);
    for &(a, b) in segments {
        let _ = writeln!(s, r#"    <line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}"/>"#, a[0], a[1], b[0], b[1]);
    }
    let _ = writeln!(s, "  </g>");
    let _ = writeln!(s, "</svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_silhouette_and_crease_edges_extracted() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let visible = extract_silhouette_and_crease_segments(&cube, [3.2, -3.2, 2.2], [0.0, 0.0, 0.0], 45.0, 640, 480, 60.0_f64.to_radians(), false);
        assert_eq!(visible.len(), 9, "3-face view of cube must emit 6 silhouette + 3 front crease edges");
        let all = extract_silhouette_and_crease_segments(&cube, [3.2, -3.2, 2.2], [0.0, 0.0, 0.0], 45.0, 640, 480, 60.0_f64.to_radians(), true);
        assert_eq!(all.len(), 12);
        let svg = export_svg_lines(640, 480, &visible, "#111111", 1.5);
        assert_eq!(svg.matches("<line ").count(), 9);
    }
}

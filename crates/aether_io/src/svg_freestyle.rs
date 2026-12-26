//! Pure-Rust SVG vector line-art exporter & 3D silhouette/crease extractor modeled on
//! `source/blender/freestyle/` / Grease Pencil SVG output.

use aether_geometry::{canon_edge, Bvh, Mesh};
use aether_math::{Ray, Vec3};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Classification of a Freestyle feature edge (`FEdgeXDetector` parity subset).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreestyleEdgeKind {
    Silhouette,
    Crease,
    Border,
    NonManifold,
}

impl FreestyleEdgeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Silhouette => "silhouette",
            Self::Crease => "crease",
            Self::Border => "border",
            Self::NonManifold => "non_manifold",
        }
    }
}

/// SVG stroke style applied to one projected Freestyle segment.
#[derive(Debug, Clone)]
pub struct FreestyleStyle {
    pub stroke_color: String,
    pub stroke_width: f64,
    pub opacity: f64,
    pub dash_array: Option<String>,
}

impl FreestyleStyle {
    pub fn default_for(seg: &FreestyleSegment) -> Self {
        if !seg.visible {
            return Self {
                stroke_color: "#888888".into(),
                stroke_width: 0.85,
                opacity: 0.45,
                dash_array: Some("4 3".into()),
            };
        }
        match seg.kind {
            FreestyleEdgeKind::Silhouette => Self {
                stroke_color: "#111111".into(),
                stroke_width: 2.0,
                opacity: 1.0,
                dash_array: None,
            },
            FreestyleEdgeKind::Crease => Self {
                stroke_color: "#333333".into(),
                stroke_width: 1.15,
                opacity: 0.9,
                dash_array: None,
            },
            FreestyleEdgeKind::Border => Self {
                stroke_color: "#0055aa".into(),
                stroke_width: 1.6,
                opacity: 1.0,
                dash_array: None,
            },
            FreestyleEdgeKind::NonManifold => Self {
                stroke_color: "#aa2200".into(),
                stroke_width: 1.3,
                opacity: 0.95,
                dash_array: Some("2 2".into()),
            },
        }
    }
}

/// Projected 2D Freestyle segment carrying camera depth, edge classification, and BVH visibility.
#[derive(Debug, Clone)]
pub struct FreestyleSegment {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub depth: f64,
    pub kind: FreestyleEdgeKind,
    pub visible: bool,
    pub mesh_index: usize,
    pub edge: [u32; 2],
}

/// Camera and feature-extraction settings for [`build_view_map`].
#[derive(Debug, Clone)]
pub struct FreestyleViewMapOptions {
    pub cam_pos: [f64; 3],
    pub cam_target: [f64; 3],
    pub fov_y_deg: f64,
    pub width: u32,
    pub height: u32,
    pub crease_angle_rad: f64,
    pub include_hidden: bool,
    /// Number of BVH visibility samples per feature edge (`1` = midpoint only, `>= 2` splits partially occluded edges).
    pub samples_per_edge: usize,
}

/// Build an occlusion-aware Freestyle view map across one or more meshes using `aether_geometry::Bvh`.
/// Classifies silhouettes, dihedral creases, boundaries, and non-manifold edges, clips visibility
/// via multi-sample BVH raycasts (merging adjacent sub-segments of matching visibility), and sorts
/// output back-to-front by camera depth for painter's-order SVG composition.
pub fn build_view_map(meshes: &[&Mesh], opts: &FreestyleViewMapOptions) -> Vec<FreestyleSegment> {
    let cp = Vec3::from_array(opts.cam_pos);
    let tgt = Vec3::from_array(opts.cam_target);
    let fwd = (tgt - cp).try_normalize().unwrap_or(Vec3::new(0.0, 1.0, 0.0));
    let up_hint = if fwd.z.abs() > 0.98 { Vec3::Y } else { Vec3::Z };
    let right = fwd.cross(up_hint).try_normalize().unwrap_or(Vec3::X);
    let up = right.cross(fwd).try_normalize().unwrap_or(Vec3::Z);
    let tan_h = (opts.fov_y_deg.to_radians() * 0.5).tan().max(1e-6);
    let aspect = opts.width.max(1) as f64 / opts.height.max(1) as f64;
    let cos_crease = opts.crease_angle_rad.cos();
    let samples = opts.samples_per_edge.max(1);

    let bvhs: Vec<Bvh> = meshes.iter().map(|m| Bvh::from_mesh(m)).collect();
    let is_point_visible = |p: Vec3, owner_mesh: usize, owner_faces: &[usize]| -> bool {
        let to_p = p - cp;
        let dist = to_p.length();
        if dist <= 1e-6 {
            return true;
        }
        let dir = to_p / dist;
        let ray = Ray { origin: cp, direction: dir };
        let bias = 1e-4 * dist.max(1.0);
        for (mi, bvh) in bvhs.iter().enumerate() {
            if let Some(hit) = bvh.raycast(ray) {
                if hit.distance + bias < dist {
                    if mi != owner_mesh || !owner_faces.contains(&(hit.face_index as usize)) {
                        return false;
                    }
                }
            }
        }
        true
    };

    let project = |p: Vec3| -> Option<([f64; 2], f64)> {
        let d = p - cp;
        let z = d.dot(fwd);
        if z <= 1e-4 {
            return None;
        }
        let ndc_x = d.dot(right) / (z * tan_h * aspect);
        let ndc_y = d.dot(up) / (z * tan_h);
        Some((
            [
                (ndc_x * 0.5 + 0.5) * opts.width as f64,
                (0.5 - ndc_y * 0.5) * opts.height as f64,
            ],
            z,
        ))
    };

    let mut out = Vec::new();
    for (mi, mesh) in meshes.iter().enumerate() {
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
                    c = c + Vec3::from_array(mesh.vertices[vi as usize]);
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

        for ([ea, eb], adj) in edge_faces {
            let kind = match adj.as_slice() {
                [_] => FreestyleEdgeKind::Border,
                [f0, f1] => {
                    if face_front[*f0] != face_front[*f1] {
                        FreestyleEdgeKind::Silhouette
                    } else if face_normals[*f0].dot(face_normals[*f1]) < cos_crease {
                        FreestyleEdgeKind::Crease
                    } else {
                        continue;
                    }
                }
                _ => FreestyleEdgeKind::NonManifold,
            };
            let pa = Vec3::from_array(mesh.vertices[ea as usize]);
            let pb = Vec3::from_array(mesh.vertices[eb as usize]);
            // Group contiguous sub-segments sharing the same visibility flag.
            let mut run_start = 0usize;
            let mut run_vis: Option<bool> = None;
            let flush = |s0: usize, s1: usize, vis: bool, out: &mut Vec<FreestyleSegment>| {
                if !vis && !opts.include_hidden {
                    return;
                }
                let t0 = s0 as f64 / samples as f64;
                let t1 = s1 as f64 / samples as f64;
                let p0 = pa + (pb - pa) * t0;
                let p1 = pa + (pb - pa) * t1;
                if let (Some((q0, z0)), Some((q1, z1))) = (project(p0), project(p1)) {
                    out.push(FreestyleSegment {
                        a: q0,
                        b: q1,
                        depth: 0.5 * (z0 + z1),
                        kind,
                        visible: vis,
                        mesh_index: mi,
                        edge: [ea, eb],
                    });
                }
            };
            for s in 0..samples {
                let tm = (s as f64 + 0.5) / samples as f64;
                let pm = pa + (pb - pa) * tm;
                let vis = is_point_visible(pm, mi, &adj);
                match run_vis {
                    None => {
                        run_start = s;
                        run_vis = Some(vis);
                    }
                    Some(prev) if prev != vis => {
                        flush(run_start, s, prev, &mut out);
                        run_start = s;
                        run_vis = Some(vis);
                    }
                    Some(_) => {}
                }
            }
            if let Some(prev) = run_vis {
                flush(run_start, samples, prev, &mut out);
            }
        }
    }
    // Painter's order: farthest depth first, deterministic tie-breaker on (mesh, edge, visible).
    out.sort_by(|x, y| {
        y.depth
            .total_cmp(&x.depth)
            .then(x.mesh_index.cmp(&y.mesh_index))
            .then(x.edge.cmp(&y.edge))
            .then(x.visible.cmp(&y.visible))
    });
    out
}

/// Export a depth-sorted, styled SVG 1.1 document from [`FreestyleSegment`]s.
pub fn export_svg_view_map(
    width: u32,
    height: u32,
    segments: &[FreestyleSegment],
    style_fn: &dyn Fn(&FreestyleSegment) -> FreestyleStyle,
) -> String {
    let mut s = String::with_capacity(256 + segments.len() * 128);
    let _ = writeln!(s, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#
    );
    for seg in segments {
        let st = style_fn(seg);
        let dash = match &st.dash_array {
            Some(d) => format!(r#" stroke-dasharray="{d}""#),
            None => String::new(),
        };
        let _ = writeln!(
            s,
            r#"  <line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{}" stroke-width="{:.2}" stroke-opacity="{:.2}" stroke-linecap="round"{dash} data-kind="{}" data-visible="{}" data-depth="{:.4}"/>"#,
            seg.a[0],
            seg.a[1],
            seg.b[0],
            seg.b[1],
            st.stroke_color,
            st.stroke_width,
            st.opacity.clamp(0.0, 1.0),
            seg.kind.as_str(),
            seg.visible,
            seg.depth,
        );
    }
    let _ = writeln!(s, "</svg>");
    s
}

/// Export a Freestyle view map using [`FreestyleStyle::default_for`].
pub fn export_svg_styled(width: u32, height: u32, segments: &[FreestyleSegment]) -> String {
    export_svg_view_map(width, height, segments, &FreestyleStyle::default_for)
}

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

    #[test]
    fn bvh_occlusion_splits_partially_occluded_edge_and_styles_svg() {
        use aether_geometry::Face;
        let front = Mesh::create_box("Front", [1.0, 1.0, 1.0]);
        let back = Mesh::new(
            "Back",
            vec![[-2.0, 2.0, -0.25], [2.0, 2.0, -0.25], [2.0, 2.0, 0.25], [-2.0, 2.0, 0.25]],
            vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
        );
        let opts = FreestyleViewMapOptions {
            cam_pos: [0.0, -5.0, 0.0],
            cam_target: [0.0, 0.0, 0.0],
            fov_y_deg: 45.0,
            width: 640,
            height: 480,
            crease_angle_rad: 60.0_f64.to_radians(),
            include_hidden: true,
            samples_per_edge: 16,
        };
        let segs = build_view_map(&[&front, &back], &opts);
        assert!(segs.windows(2).all(|w| w[0].depth >= w[1].depth), "must sort back-to-front");
        let top_edge: Vec<_> = segs.iter().filter(|s| s.mesh_index == 1 && s.edge == [2, 3]).collect();
        assert_eq!(top_edge.len(), 3, "top edge behind unit cube must split vis|hid|vis");
        assert!(top_edge.iter().any(|s| s.visible) && top_edge.iter().any(|s| !s.visible));
        let svg = export_svg_styled(640, 480, &segs);
        assert!(svg.contains("stroke-dasharray=\"4 3\""));
        assert!(svg.contains("stroke-opacity=\"0.45\""));
        assert!(svg.contains(r#"data-kind="border""#));
        assert!(svg.contains(r#"data-kind="silhouette""#));
        // Single cube: 9 visible (6 silhouette + 3 front crease) + 3 hidden back creases
        let cube_segs = build_view_map(&[&front], &FreestyleViewMapOptions {
            cam_pos: [3.2, -3.2, 2.2],
            samples_per_edge: 4,
            ..opts
        });
        assert_eq!(cube_segs.iter().filter(|s| s.visible).count(), 9);
        assert_eq!(cube_segs.iter().filter(|s| !s.visible).count(), 3);
    }
}

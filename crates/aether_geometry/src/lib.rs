#![forbid(unsafe_code)]
//! Multi-representation 3D geometry engine for AI-native perception:
//! - Exact lossless mesh storage (vertices, edges, n-gon faces, UVs, normals, attributes, shape keys)
//! - Analytical primitives preserved separately from polygonal discretizations
//! - Read-only topology graph (adjacencies, connected components, manifoldness, Euler, curvature)
//! - BVH spatial queries (raycast, nearest surface, intersections, clearance, SDF, cross-section, symmetry)
//! - Multi-resolution LOD 0..=5 progressive summaries
//! - Aether Geometry IR & safe declarative query language (zero arbitrary code execution)

pub mod analytical;
pub mod diagnostics;
pub mod diagnostics_topology;
pub mod diagnostics_uv;
pub mod diagnostics_shape_quality;
pub mod edit_provenance;
pub mod ir;
pub mod isurface;
pub mod quad_remesh;
pub use quad_remesh::{quad_remesh, QuadOptions};
pub mod selection;
pub mod spatial;
pub mod topology;

use aether_core::{NumericPrecision, RegionId};
use aether_math::{Aabb, Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use analytical::AnalyticalPrimitive;
pub use ir::{IrConstraint, IrNode, IrQuery, QueryCommand};
pub use selection::{build_edge_index, build_edge_to_faces, canon_edge, MeshSelection, SelectMode};
pub use spatial::{
    check_symmetry, cross_section_plane, Bvh, ClearanceResult, CrossSectionResult,
    IntersectionReport, NearestPointResult, RaycastHit, SdfSample, SymmetryReport,
};
pub use topology::TopologyGraph;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Face {
    pub vertices: Vec<u32>,
    pub material_index: u32,
    pub smooth: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AttributeValues {
    Float(Vec<f32>),
    Int(Vec<i32>),
    Bool(Vec<bool>),
    Vec3(Vec<[f32; 3]>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomAttribute {
    pub name: String,
    pub domain: String, // POINT, EDGE, FACE, CORNER
    pub values: AttributeValues,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VertexGroup {
    pub name: String,
    pub weights: Vec<(u32, f32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShapeKey {
    pub name: String,
    pub value: f32,
    pub offsets: Vec<[f64; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UvLayer {
    pub name: String,
    /// Per-face per-corner UVs mirroring `mesh.faces`.
    pub face_corner_uvs: Vec<Vec<[f32; 2]>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedRegion {
    pub id: RegionId,
    pub name: String,
    pub semantic_role: Option<String>,
    pub face_indices: Vec<u32>,
}

/// Exact mesh representation preserving native precision and full topology.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mesh {
    pub name: String,
    pub source_precision: NumericPrecision,
    pub vertices: Vec<[f64; 3]>,
    pub edges: Vec<[u32; 2]>,
    pub faces: Vec<Face>,
    pub vertex_normals: Vec<[f64; 3]>,
    pub face_normals: Vec<[f64; 3]>,
    pub uv_layers: Vec<UvLayer>,
    pub vertex_colors: BTreeMap<String, Vec<[f32; 4]>>,
    pub vertex_groups: Vec<VertexGroup>,
    pub custom_attributes: Vec<CustomAttribute>,
    pub shape_keys: Vec<ShapeKey>,
    pub material_slots: Vec<String>,
    pub regions: Vec<NamedRegion>,
    pub analytical_source: Option<AnalyticalPrimitive>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriangulatedMesh {
    pub triangles: Vec<[u32; 3]>,
    /// Original polygon face index for each triangle.
    pub source_face: Vec<u32>,
}

impl Mesh {
    pub fn new(name: impl Into<String>, vertices: Vec<[f64; 3]>, faces: Vec<Face>) -> Self {
        let edges = derive_edges_from_faces(&faces);
        let mut mesh = Self {
            name: name.into(),
            source_precision: NumericPrecision::F64,
            vertices,
            edges,
            faces,
            vertex_normals: Vec::new(),
            face_normals: Vec::new(),
            uv_layers: Vec::new(),
            vertex_colors: BTreeMap::new(),
            vertex_groups: Vec::new(),
            custom_attributes: Vec::new(),
            shape_keys: Vec::new(),
            material_slots: Vec::new(),
            regions: Vec::new(),
            analytical_source: None,
        };
        mesh.recompute_normals();
        mesh
    }

    /// Create an exact unit-centered box matching Blender `primitive_cube_add(size=...)`.
    pub fn create_box(name: impl Into<String>, size: [f64; 3]) -> Self {
        let hx = size[0] * 0.5;
        let hy = size[1] * 0.5;
        let hz = size[2] * 0.5;
        let vertices = vec![
            [-hx, -hy, -hz],
            [hx, -hy, -hz],
            [hx, hy, -hz],
            [-hx, hy, -hz],
            [-hx, -hy, hz],
            [hx, -hy, hz],
            [hx, hy, hz],
            [-hx, hy, hz],
        ];
        // Outward-facing CCW winding
        let faces = vec![
            Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }, // -Z
            Face { vertices: vec![4, 5, 6, 7], material_index: 0, smooth: false }, // +Z
            Face { vertices: vec![0, 1, 5, 4], material_index: 0, smooth: false }, // -Y
            Face { vertices: vec![2, 3, 7, 6], material_index: 0, smooth: false }, // +Y
            Face { vertices: vec![1, 2, 6, 5], material_index: 0, smooth: false }, // +X
            Face { vertices: vec![3, 0, 4, 7], material_index: 0, smooth: false }, // -X
        ];
        let mut m = Self::new(name, vertices, faces);
        m.analytical_source = Some(AnalyticalPrimitive::Box { size });
        m
    }

    pub fn create_uv_sphere(name: impl Into<String>, radius: f64, segments: u32, rings: u32) -> Self {
        let segs = segments.max(3);
        let rgs = rings.max(2);
        let mut vertices = Vec::new();
        let mut faces = Vec::new();

        vertices.push([0.0, 0.0, radius]); // north pole 0
        for r in 1..rgs {
            let theta = std::f64::consts::PI * (r as f64) / (rgs as f64);
            let (st, ct) = theta.sin_cos();
            for s in 0..segs {
                let phi = 2.0 * std::f64::consts::PI * (s as f64) / (segs as f64);
                let (sp, cp) = phi.sin_cos();
                vertices.push([radius * st * cp, radius * st * sp, radius * ct]);
            }
        }
        let south_idx = vertices.len() as u32;
        vertices.push([0.0, 0.0, -radius]);

        // Top cap
        for s in 0..segs {
            let a = 1 + s;
            let b = 1 + (s + 1) % segs;
            faces.push(Face { vertices: vec![0, a, b], material_index: 0, smooth: true });
        }
        // Middle quads
        for r in 0..(rgs - 2) {
            let row0 = 1 + r * segs;
            let row1 = row0 + segs;
            for s in 0..segs {
                let sn = (s + 1) % segs;
                faces.push(Face {
                    vertices: vec![row0 + s, row1 + s, row1 + sn, row0 + sn],
                    material_index: 0,
                    smooth: true,
                });
            }
        }
        // Bottom cap
        let last_row = 1 + (rgs - 2) * segs;
        for s in 0..segs {
            let sn = (s + 1) % segs;
            faces.push(Face {
                vertices: vec![last_row + s, south_idx, last_row + sn],
                material_index: 0,
                smooth: true,
            });
        }

        let mut m = Self::new(name, vertices, faces);
        m.analytical_source = Some(AnalyticalPrimitive::Sphere { radius });
        m
    }

    pub fn create_cylinder(name: impl Into<String>, radius: f64, depth: f64, vertices_count: u32) -> Self {
        let n = vertices_count.max(3);
        let hz = depth * 0.5;
        let mut verts = Vec::with_capacity((n * 2) as usize);
        for i in 0..n {
            let phi = 2.0 * std::f64::consts::PI * (i as f64) / (n as f64);
            let (s, c) = phi.sin_cos();
            verts.push([radius * c, radius * s, -hz]);
        }
        for i in 0..n {
            let phi = 2.0 * std::f64::consts::PI * (i as f64) / (n as f64);
            let (s, c) = phi.sin_cos();
            verts.push([radius * c, radius * s, hz]);
        }
        let mut faces = Vec::with_capacity((n + 2) as usize);
        for i in 0..n {
            let j = (i + 1) % n;
            faces.push(Face { vertices: vec![i, j, n + j, n + i], material_index: 0, smooth: false });
        }
        faces.push(Face { vertices: (0..n).rev().collect(), material_index: 0, smooth: false });
        faces.push(Face { vertices: (n..2 * n).collect(), material_index: 0, smooth: false });
        let mut m = Self::new(name, verts, faces);
        m.analytical_source = Some(AnalyticalPrimitive::Cylinder { radius, depth });
        m
    }

    pub fn recompute_normals(&mut self) {
        self.face_normals.clear();
        let mut v_acc = vec![Vec3::ZERO; self.vertices.len()];
        for f in &self.faces {
            let n = if f.vertices.len() >= 3 {
                // Newell's method for planar and slightly non-planar n-gons
                let mut acc = Vec3::ZERO;
                for i in 0..f.vertices.len() {
                    let cur = Vec3::from_array(self.vertices[f.vertices[i] as usize]);
                    let nxt = Vec3::from_array(self.vertices[f.vertices[(i + 1) % f.vertices.len()] as usize]);
                    acc.x += (cur.y - nxt.y) * (cur.z + nxt.z);
                    acc.y += (cur.z - nxt.z) * (cur.x + nxt.x);
                    acc.z += (cur.x - nxt.x) * (cur.y + nxt.y);
                }
                acc.normalize()
            } else {
                Vec3::ZERO
            };
            self.face_normals.push(n.to_array());
            for &vi in &f.vertices {
                v_acc[vi as usize] = v_acc[vi as usize] + n;
            }
        }
        self.vertex_normals = v_acc.into_iter().map(|v| v.normalize().to_array()).collect();
    }

    pub fn transformed(&self, mat: Mat4) -> Self {
        let mut out = self.clone();
        out.vertices = self
            .vertices
            .iter()
            .map(|&v| mat.transform_point(Vec3::from_array(v)).to_array())
            .collect();
        out.recompute_normals();
        out
    }

    pub fn bounds(&self) -> Aabb {
        Aabb::from_points(self.vertices.iter().copied().map(Vec3::from_array))
    }

    pub fn triangulate(&self) -> TriangulatedMesh {
        let mut triangles = Vec::new();
        let mut source_face = Vec::new();
        for (fi, f) in self.faces.iter().enumerate() {
            let n = f.vertices.len();
            if n < 3 {
                continue;
            }
            if n == 3 {
                triangles.push([f.vertices[0], f.vertices[1], f.vertices[2]]);
                source_face.push(fi as u32);
            } else {
                let pts: Vec<[f64; 3]> = f
                    .vertices
                    .iter()
                    .map(|&vi| self.vertices[vi as usize])
                    .collect();
                for [a, b, c] in ear_clip_polygon(&pts) {
                    triangles.push([f.vertices[a], f.vertices[b], f.vertices[c]]);
                    source_face.push(fi as u32);
                }
            }
        }
        TriangulatedMesh { triangles, source_face }
    }

    /// Sum of polygon areas using the magnitude of the Newell vector, as in
    /// Blender MeshPolygon.area. For non-planar quads this differs from the
    /// area of an arbitrary pair of triangles spanning the same boundary.
    pub fn polygon_area_sum(&self) -> f64 {
        (0..self.faces.len()).map(|i| self.polygon_area(i)).sum()
    }

    pub fn polygon_area(&self, index: usize) -> f64 {
        let f = &self.faces[index];
        if f.vertices.len() < 3 { return 0.; }
        let origin = Vec3::from_array(self.vertices[f.vertices[0] as usize]);
        let mut twice_area = Vec3::ZERO;
        for pair in f.vertices[1..].windows(2) {
            let a = Vec3::from_array(self.vertices[pair[0] as usize]) - origin;
            let b = Vec3::from_array(self.vertices[pair[1] as usize]) - origin;
            twice_area = twice_area + a.cross(b);
        }
        0.5 * twice_area.length()
    }

    pub fn surface_area(&self) -> f64 {
        let tri = self.triangulate();
        let mut area = 0.0;
        for &[i0, i1, i2] in &tri.triangles {
            let a = Vec3::from_array(self.vertices[i0 as usize]);
            let b = Vec3::from_array(self.vertices[i1 as usize]);
            let c = Vec3::from_array(self.vertices[i2 as usize]);
            area += 0.5 * (b - a).cross(c - a).length();
        }
        area
    }

    /// Signed tetrahedral volume (meaningful only for closed consistently oriented manifolds).
    pub fn signed_volume(&self) -> f64 {
        let tri = self.triangulate();
        let mut vol6 = 0.0;
        for &[i0, i1, i2] in &tri.triangles {
            let a = Vec3::from_array(self.vertices[i0 as usize]);
            let b = Vec3::from_array(self.vertices[i1 as usize]);
            let c = Vec3::from_array(self.vertices[i2 as usize]);
            vol6 += a.dot(b.cross(c));
        }
        vol6 / 6.0
    }

    pub fn triangle_positions(&self, tri: [u32; 3]) -> [Vec3; 3] {
        [
            Vec3::from_array(self.vertices[tri[0] as usize]),
            Vec3::from_array(self.vertices[tri[1] as usize]),
            Vec3::from_array(self.vertices[tri[2] as usize]),
        ]
    }

    pub fn face_centroid(&self, fi: usize) -> Vec3 {
        let f = &self.faces[fi];
        if f.vertices.is_empty() {
            return Vec3::ZERO;
        }
        let mut sum = Vec3::ZERO;
        for &vi in &f.vertices {
            sum = sum + Vec3::from_array(self.vertices[vi as usize]);
        }
        sum / (f.vertices.len() as f64)
    }

    /// Discrete angle-defect curvature per vertex (2*PI - sum interior angles).
    pub fn vertex_curvatures(&self) -> Vec<f64> {
        let mut angle_sum = vec![0.0_f64; self.vertices.len()];
        let tri = self.triangulate();
        for &[i0, i1, i2] in &tri.triangles {
            let p = [
                Vec3::from_array(self.vertices[i0 as usize]),
                Vec3::from_array(self.vertices[i1 as usize]),
                Vec3::from_array(self.vertices[i2 as usize]),
            ];
            let idx = [i0 as usize, i1 as usize, i2 as usize];
            for k in 0..3 {
                let u = (p[(k + 1) % 3] - p[k]).normalize();
                let v = (p[(k + 2) % 3] - p[k]).normalize();
                let cos_a = u.dot(v).clamp(-1.0, 1.0);
                angle_sum[idx[k]] += cos_a.acos();
            }
        }
        angle_sum
            .into_iter()
            .map(|s| 2.0 * std::f64::consts::PI - s)
            .collect()
    }

    /// Build progressive LOD summary (0 = semantic, 1 = structure, 2 = bounds/volume,
    /// 3 = geometric regions, 4 = local topology, 5 = exact numeric reference/preview).
    pub fn lod_summary(&self, lod: u8, object_id_ref: &str) -> serde_json::Value {
        let b = self.bounds();
        let topo = TopologyGraph::from_mesh(self);
        let size = b.size();
        match lod {
            0 => serde_json::json!({
                "lod": 0,
                "name": self.name,
                "analytical_source": self.analytical_source,
                "vertex_count": self.vertices.len(),
                "face_count": self.faces.len(),
                "watertight_manifold": topo.is_watertight_manifold(),
                "regions": self.regions.iter().map(|r| &r.name).collect::<Vec<_>>(),
                "full_data_ref": object_id_ref,
            }),
            1 => serde_json::json!({
                "lod": 1,
                "name": self.name,
                "counts": {
                    "vertices": self.vertices.len(),
                    "edges": self.edges.len(),
                    "faces": self.faces.len(),
                    "materials": self.material_slots.len(),
                    "uv_layers": self.uv_layers.len(),
                    "vertex_groups": self.vertex_groups.len(),
                    "custom_attributes": self.custom_attributes.len(),
                    "shape_keys": self.shape_keys.len(),
                },
                "connected_components": topo.connected_components,
                "analytical_source": self.analytical_source,
            }),
            2 => serde_json::json!({
                "lod": 2,
                "bounds_min": b.min.to_array(),
                "bounds_max": b.max.to_array(),
                "dimensions": size.to_array(),
                "center": b.center().to_array(),
                "surface_area": self.surface_area(),
                "signed_volume": if topo.is_watertight_manifold() { Some(self.signed_volume()) } else { None },
                "volume_certainty": if topo.is_watertight_manifold() { "Exact" } else { "Indeterminate" },
            }),
            3 => {
                let curv = self.vertex_curvatures();
                let max_curv = curv.iter().copied().fold(0.0_f64, f64::max);
                let min_curv = curv.iter().copied().fold(f64::INFINITY, f64::min);
                serde_json::json!({
                    "lod": 3,
                    "regions": self.regions,
                    "curvature_stats": { "min": min_curv, "max": max_curv, "method": "angle_defect_rad" },
                    "material_slots": self.material_slots,
                })
            }
            4 => serde_json::json!({
                "lod": 4,
                "topology": topo.summary(),
            }),
            _ => serde_json::json!({
                "lod": 5,
                "note": "Exact lossless geometry is served via paginated geometry.get_vertices / get_edges / get_faces to respect AI context budgets.",
                "source_precision": self.source_precision,
                "vertex_count": self.vertices.len(),
                "edge_count": self.edges.len(),
                "face_count": self.faces.len(),
                "full_data_ref": object_id_ref,
                "vertices_preview_first_8": self.vertices.iter().take(8).collect::<Vec<_>>(),
            }),
        }
    }
}

/// Ear-clipping triangulation of a simple (possibly concave) 3D polygon into
/// local vertex-index triples `(a, b, c)` preserving input winding.
/// Falls back to a triangle fan only for degenerate/self-intersecting inputs.
pub fn ear_clip_polygon(pts: &[[f64; 3]]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return vec![[0, 1, 2]];
    }
    // Newell normal gives robust orientation even for concave polygons.
    let mut nrm = Vec3::ZERO;
    for i in 0..n {
        let cur = Vec3::from_array(pts[i]);
        let nxt = Vec3::from_array(pts[(i + 1) % n]);
        nrm.x += (cur.y - nxt.y) * (cur.z + nxt.z);
        nrm.y += (cur.z - nxt.z) * (cur.x + nxt.x);
        nrm.z += (cur.x - nxt.x) * (cur.y + nxt.y);
    }
    let Some(normal) = nrm.try_normalize() else {
        return (1..n - 1).map(|k| [0, k, k + 1]).collect();
    };
    let helper = if normal.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let u_axis = helper.cross(normal).normalize();
    let v_axis = normal.cross(u_axis).normalize();
    let origin = Vec3::from_array(pts[0]);
    let p2: Vec<[f64; 2]> = pts
        .iter()
        .map(|&p| {
            let d = Vec3::from_array(p) - origin;
            [d.dot(u_axis), d.dot(v_axis)]
        })
        .collect();
    let area2: f64 = (0..n)
        .map(|i| {
            let a = p2[i];
            let b = p2[(i + 1) % n];
            a[0] * b[1] - a[1] * b[0]
        })
        .sum();
    if area2.abs() < 1e-18 {
        return (1..n - 1).map(|k| [0, k, k + 1]).collect();
    }
    let orient = if area2 >= 0.0 { 1.0 } else { -1.0 };
    let cross2 = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> f64 {
        ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) * orient
    };
    let pt_in_tri = |p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> bool {
        let eps = -1e-12;
        cross2(a, b, p) >= eps && cross2(b, c, p) >= eps && cross2(c, a, p) >= eps
    };

    let mut ring: Vec<usize> = (0..n).collect();
    let mut tris = Vec::with_capacity(n - 2);
    let max_steps = n * n + 8;
    let mut steps = 0usize;
    while ring.len() > 3 && steps < max_steps {
        steps += 1;
        let m = ring.len();
        let mut clipped = false;
        // Prefer strictly convex ears (cross > eps); allow collinear fallback pass.
        for min_cross in [1e-12, 0.0] {
            for i in 0..m {
                let ia = ring[(i + m - 1) % m];
                let ib = ring[i];
                let ic = ring[(i + 1) % m];
                if cross2(p2[ia], p2[ib], p2[ic]) <= min_cross {
                    continue;
                }
                let blocked = ring.iter().any(|&id| {
                    id != ia && id != ib && id != ic && pt_in_tri(p2[id], p2[ia], p2[ib], p2[ic])
                });
                if !blocked {
                    tris.push([ia, ib, ic]);
                    ring.remove(i);
                    clipped = true;
                    break;
                }
            }
            if clipped {
                break;
            }
        }
        if !clipped {
            // Degenerate/self-intersecting fallback for remaining ring.
            for k in 1..(ring.len() - 1) {
                tris.push([ring[0], ring[k], ring[k + 1]]);
            }
            return tris;
        }
    }
    if ring.len() == 3 {
        tris.push([ring[0], ring[1], ring[2]]);
    }
    tris
}

pub fn derive_edges_from_faces(faces: &[Face]) -> Vec<[u32; 2]> {
    let mut set = std::collections::BTreeSet::new();
    for f in faces {
        let n = f.vertices.len();
        if n < 2 {
            continue;
        }
        for i in 0..n {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % n];
            let key = if a < b { [a, b] } else { [b, a] };
            set.insert(key);
        }
    }
    set.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_volume_and_area_are_exact() {
        let cube = Mesh::create_box("Cube", [2.0, 3.0, 4.0]);
        assert_eq!(cube.vertices.len(), 8);
        assert_eq!(cube.faces.len(), 6);
        assert_eq!(cube.edges.len(), 12);
        assert!((cube.surface_area() - 52.0).abs() < 1e-11);
        assert!((cube.signed_volume() - 24.0).abs() < 1e-11);
    }

    #[test]
    fn sphere_volume_approximates_analytical() {
        let s = Mesh::create_uv_sphere("Sphere", 1.0, 32, 16);
        let analytical = s.analytical_source.as_ref().unwrap().exact_volume().unwrap();
        let diff = (s.signed_volume() - analytical).abs();
        assert!(diff < 0.08, "diff={diff}");
    }

    #[test]
    fn concave_ngon_triangulation_matches_exact_area() {
        // Concave U/L-like 8-gon with exact area = 6.5 (3x3 minus (2x1 + 0.5x1)).
        let verts = vec![
            [0.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
            [3.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 2.0, 0.0],
            [2.5, 2.0, 0.0],
            [2.5, 3.0, 0.0],
            [0.0, 3.0, 0.0],
        ];
        let m = Mesh::new("Concave", verts, vec![Face {
            vertices: (0..8).collect(),
            material_index: 0,
            smooth: false,
        }]);
        let tri = m.triangulate();
        assert_eq!(tri.triangles.len(), 6);
        assert!((m.surface_area() - 6.5).abs() < 1e-12, "area={}", m.surface_area());
        assert!((m.polygon_area_sum() - 6.5).abs() < 1e-12);
    }
}

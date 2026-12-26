//! BVH spatial acceleration structure and exact/toleranced geometric perception queries.

use crate::{Mesh, TopologyGraph, TriangulatedMesh};
use aether_core::Certainty;
use aether_math::{
    closest_point_on_triangle, ray_triangle_intersect, triangle_triangle_closest,
    triangle_triangle_intersect, Aabb, Plane, Ray, Vec3,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
struct BvhNode {
    bounds: Aabb,
    left: Option<usize>,
    right: Option<usize>,
    prim_start: usize,
    prim_count: usize,
}

#[derive(Debug, Clone)]
pub struct TriPrim {
    pub verts: [Vec3; 3],
    pub bounds: Aabb,
    pub centroid: Vec3,
    pub source_face: u32,
    pub tri_index: u32,
}

#[derive(Debug, Clone)]
pub struct Bvh {
    nodes: Vec<BvhNode>,
    prims: Vec<TriPrim>,
    root: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaycastHit {
    pub distance: f64,
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub face_index: u32,
    pub tri_index: u32,
    pub barycentric: [f64; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NearestPointResult {
    pub point: [f64; 3],
    pub distance: f64,
    pub face_index: u32,
    pub tri_index: u32,
    pub certainty: Certainty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SdfSample {
    pub query_point: [f64; 3],
    pub closest_point: [f64; 3],
    pub unsigned_distance: f64,
    /// Present only when the mesh is a watertight orientable manifold; otherwise None + Indeterminate.
    pub signed_distance: Option<f64>,
    pub inside: Option<bool>,
    pub certainty: Certainty,
    pub method: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntersectionPair {
    pub face_a: u32,
    pub face_b: u32,
    pub tri_a: u32,
    pub tri_b: u32,
    pub approximate_contact: [f64; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntersectionReport {
    pub intersecting: bool,
    pub intersecting_pair_count: usize,
    pub affected_faces_a: Vec<u32>,
    pub affected_faces_b: Vec<u32>,
    pub region_bounds: Option<[[f64; 3]; 2]>,
    pub pairs_sample: Vec<IntersectionPair>,
    pub tolerance: f64,
    pub certainty: Certainty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearanceResult {
    pub minimum_distance_m: f64,
    pub intersecting: bool,
    pub point_a: [f64; 3],
    pub point_b: [f64; 3],
    pub face_a: u32,
    pub face_b: u32,
    pub separation_vector_a_to_b: [f64; 3],
    pub certainty: Certainty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrossSectionResult {
    pub segment_count: usize,
    pub bounds_min: Option<[f64; 3]>,
    pub bounds_max: Option<[f64; 3]>,
    pub segments_sample: Vec<[[f64; 3]; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymmetryReport {
    pub axis: String,
    pub symmetric: bool,
    pub max_error_m: f64,
    pub mean_error_m: f64,
    pub offending_vertex_count: usize,
    pub offending_vertices_sample: Vec<(u32, f64)>,
    pub tolerance_m: f64,
}

impl Bvh {
    pub fn from_mesh(mesh: &Mesh) -> Self {
        let tri_mesh: TriangulatedMesh = mesh.triangulate();
        let mut prims = Vec::with_capacity(tri_mesh.triangles.len());
        for (ti, &t) in tri_mesh.triangles.iter().enumerate() {
            let verts = mesh.triangle_positions(t);
            let mut b = Aabb::empty();
            for &v in &verts {
                b.expand_point(v);
            }
            prims.push(TriPrim {
                verts,
                bounds: b,
                centroid: (verts[0] + verts[1] + verts[2]) / 3.0,
                source_face: tri_mesh.source_face[ti],
                tri_index: ti as u32,
            });
        }
        let mut nodes = Vec::new();
        let root = if prims.is_empty() {
            None
        } else {
            let len = prims.len();
            Some(Self::build_node(&mut nodes, &mut prims, 0, len))
        };
        Self { nodes, prims, root }
    }

    fn build_node(nodes: &mut Vec<BvhNode>, prims: &mut [TriPrim], start: usize, end: usize) -> usize {
        let mut bounds = Aabb::empty();
        let mut centroid_bounds = Aabb::empty();
        for p in &prims[start..end] {
            bounds = bounds.union(p.bounds);
            centroid_bounds.expand_point(p.centroid);
        }
        let count = end - start;
        let idx = nodes.len();
        nodes.push(BvhNode {
            bounds,
            left: None,
            right: None,
            prim_start: start,
            prim_count: count,
        });
        if count <= 4 {
            return idx;
        }
        let axis = centroid_bounds.longest_axis();
        let mid = start + count / 2;
        prims[start..end].select_nth_unstable_by(mid - start, |a, b| {
            a.centroid
                .component(axis)
                .total_cmp(&b.centroid.component(axis))
        });
        let left = Self::build_node(nodes, prims, start, mid);
        let right = Self::build_node(nodes, prims, mid, end);
        nodes[idx].left = Some(left);
        nodes[idx].right = Some(right);
        nodes[idx].prim_count = 0;
        idx
    }

    pub fn raycast(&self, ray: Ray) -> Option<RaycastHit> {
        let root = self.root?;
        let mut best: Option<RaycastHit> = None;
        let mut stack = vec![root];
        while let Some(ni) = stack.pop() {
            let node = &self.nodes[ni];
            let Some(t_box) = node.bounds.ray_intersect_dist(ray) else { continue };
            if let Some(ref b) = best {
                if t_box > b.distance {
                    continue;
                }
            }
            if node.prim_count > 0 {
                for p in &self.prims[node.prim_start..node.prim_start + node.prim_count] {
                    if let Some((t, u, v)) = ray_triangle_intersect(ray, p.verts[0], p.verts[1], p.verts[2]) {
                        if best.as_ref().map_or(true, |b| t < b.distance) {
                            let n = (p.verts[1] - p.verts[0])
                                .cross(p.verts[2] - p.verts[0])
                                .normalize();
                            best = Some(RaycastHit {
                                distance: t,
                                point: (ray.origin + ray.direction * t).to_array(),
                                normal: n.to_array(),
                                face_index: p.source_face,
                                tri_index: p.tri_index,
                                barycentric: [u, v],
                            });
                        }
                    }
                }
            } else {
                if let Some(l) = node.left {
                    stack.push(l);
                }
                if let Some(r) = node.right {
                    stack.push(r);
                }
            }
        }
        best
    }

    pub fn raycast_all_count(&self, ray: Ray) -> usize {
        let Some(root) = self.root else { return 0 };
        let mut count = 0;
        let mut stack = vec![root];
        while let Some(ni) = stack.pop() {
            let node = &self.nodes[ni];
            if node.bounds.ray_intersect_dist(ray).is_none() {
                continue;
            }
            if node.prim_count > 0 {
                for p in &self.prims[node.prim_start..node.prim_start + node.prim_count] {
                    if ray_triangle_intersect(ray, p.verts[0], p.verts[1], p.verts[2]).is_some() {
                        count += 1;
                    }
                }
            } else {
                if let Some(l) = node.left {
                    stack.push(l);
                }
                if let Some(r) = node.right {
                    stack.push(r);
                }
            }
        }
        count
    }

    pub fn nearest_point(&self, query: Vec3) -> Option<NearestPointResult> {
        let root = self.root?;
        let mut best_d2 = f64::INFINITY;
        let mut best_res: Option<NearestPointResult> = None;
        let mut stack = vec![root];
        while let Some(ni) = stack.pop() {
            let node = &self.nodes[ni];
            if node.bounds.distance_sq_to_point(query) > best_d2 {
                continue;
            }
            if node.prim_count > 0 {
                for p in &self.prims[node.prim_start..node.prim_start + node.prim_count] {
                    let cp = closest_point_on_triangle(query, p.verts[0], p.verts[1], p.verts[2]);
                    let d2 = query.distance_sq(cp);
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best_res = Some(NearestPointResult {
                            point: cp.to_array(),
                            distance: d2.sqrt(),
                            face_index: p.source_face,
                            tri_index: p.tri_index,
                            certainty: Certainty::Exact,
                        });
                    }
                }
            } else {
                // Visit closer child first for tighter pruning
                let l = node.left;
                let r = node.right;
                match (l, r) {
                    (Some(li), Some(ri)) => {
                        let dl = self.nodes[li].bounds.distance_sq_to_point(query);
                        let dr = self.nodes[ri].bounds.distance_sq_to_point(query);
                        if dl < dr {
                            stack.push(ri);
                            stack.push(li);
                        } else {
                            stack.push(li);
                            stack.push(ri);
                        }
                    }
                    (Some(li), None) => stack.push(li),
                    (None, Some(ri)) => stack.push(ri),
                    (None, None) => {}
                }
            }
        }
        best_res
    }

    /// Return inside/outside parity only when every candidate crossing is reliable.
    fn ray_parity(&self, ray: Ray) -> Option<bool> {
        let origin = ray.origin.to_array();
        let direction_array = ray.direction.to_array();
        if !origin.iter().all(|x| x.is_finite())
            || !direction_array.iter().all(|x| x.is_finite())
        {
            return None;
        }
        let direction_length = direction_array
            .iter()
            .map(|x| x * x)
            .sum::<f64>()
            .sqrt();
        if !direction_length.is_finite() || direction_length <= 0.0 {
            return None;
        }
        let direction = ray.direction / direction_length;
        let d = direction.to_array();
        let normalized_ray = Ray { origin: ray.origin, direction };

        let root = self.root?;
        let bounds_min = self.nodes[root].bounds.min.to_array();
        let bounds_max = self.nodes[root].bounds.max.to_array();
        let geometry_scale = (0..3).fold(0.0_f64, |scale, i| {
            scale.max((bounds_max[i] - bounds_min[i]).abs())
        });
        // In particular, do not claim an outside result for geometry below the ray origin cutoff.
        if !geometry_scale.is_finite() || geometry_scale <= 1e-9 {
            return None;
        }

        let coordinate_scale = origin
            .iter()
            .fold(1.0_f64, |scale, x| scale.max(x.abs()));
        let origin_epsilon = (coordinate_scale * 64.0 * f64::EPSILON).max(1e-9);
        if !origin_epsilon.is_finite() {
            return None;
        }

        let mut hits = Vec::new();
        let mut stack = vec![root];
        while let Some(ni) = stack.pop() {
            let node = &self.nodes[ni];
            if node.bounds.ray_intersect_dist(normalized_ray).is_none() {
                continue;
            }
            if node.prim_count > 0 {
                for p in &self.prims[node.prim_start..node.prim_start + node.prim_count] {
                    if p.bounds.ray_intersect_dist(normalized_ray).is_none() {
                        continue;
                    }
                    let e1 = p.verts[1] - p.verts[0];
                    let e2 = p.verts[2] - p.verts[0];
                    let edge_scale = p.verts[0]
                        .distance(p.verts[1])
                        .max(p.verts[1].distance(p.verts[2]))
                        .max(p.verts[2].distance(p.verts[0]));
                    if !edge_scale.is_finite() || edge_scale <= 1e-9 {
                        return None;
                    }
                    let normal = e1.cross(e2);
                    let n = normal.to_array();
                    let normal_length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    if !normal_length.is_finite() || normal_length <= 1e-18 {
                        return None;
                    }
                    let determinant = d[0] * n[0] + d[1] * n[1] + d[2] * n[2];
                    if !determinant.is_finite()
                        || determinant.abs() <= aether_math::EPS.max(1e-8 * normal_length)
                    {
                        return None;
                    }

                    if let Some((t, u, v)) = ray_triangle_intersect(
                        normalized_ray,
                        p.verts[0],
                        p.verts[1],
                        p.verts[2],
                    ) {
                        let w = 1.0 - u - v;
                        if !t.is_finite()
                            || !u.is_finite()
                            || !v.is_finite()
                            || !w.is_finite()
                            || t <= origin_epsilon
                        {
                            return None;
                        }
                        let hit_point = normalized_ray.origin + normalized_ray.direction * t;
                        if !hit_point.to_array().iter().all(|x| x.is_finite()) {
                            return None;
                        }
                        // A shared edge or vertex can be counted once per adjacent triangle.
                        if u <= 1e-8 || v <= 1e-8 || w <= 1e-8 {
                            return None;
                        }
                        hits.push(t);
                    }
                }
            } else {
                if let Some(l) = node.left {
                    stack.push(l);
                }
                if let Some(r) = node.right {
                    stack.push(r);
                }
            }
        }

        // Coincident crossings are not a reliable parity count either.
        hits.sort_by(|a, b| a.total_cmp(b));
        for pair in hits.windows(2) {
            let scale = pair[0].abs().max(pair[1].abs()).max(1.0);
            if (pair[1] - pair[0]).abs() <= 1e-10 * scale {
                return None;
            }
        }
        Some(hits.len() % 2 == 1)
    }

    /// Evaluate point SDF against a mesh. Returns `Indeterminate` sign for open or non-manifold meshes.
    pub fn sample_sdf(&self, mesh: &Mesh, query: Vec3) -> SdfSample {
        let query_array = query.to_array();
        if !query_array.iter().all(|x| x.is_finite()) {
            return SdfSample {
                query_point: query_array,
                closest_point: query_array,
                unsigned_distance: f64::INFINITY,
                signed_distance: None,
                inside: None,
                certainty: Certainty::Indeterminate,
                method: "bvh_nearest_triangle".into(),
                notes: "Non-finite query point; no reliable nearest distance or sign.".into(),
            };
        }
        let Some(nearest) = self.nearest_point(query) else {
            return SdfSample {
                query_point: query_array,
                closest_point: query_array,
                unsigned_distance: f64::INFINITY,
                signed_distance: None,
                inside: None,
                certainty: Certainty::Indeterminate,
                method: "bvh_nearest_triangle".into(),
                notes: "Empty mesh".into(),
            };
        };
        if !nearest.point.iter().all(|x| x.is_finite())
            || !nearest.distance.is_finite()
            || nearest.distance < 0.0
        {
            return SdfSample {
                query_point: query_array,
                closest_point: nearest.point,
                unsigned_distance: if nearest.distance.is_finite() && nearest.distance >= 0.0 {
                    nearest.distance
                } else {
                    f64::INFINITY
                },
                signed_distance: None,
                inside: None,
                certainty: Certainty::Indeterminate,
                method: "bvh_nearest_triangle".into(),
                notes: "Invalid nearest-point result; inside/outside cannot be established reliably.".into(),
            };
        }

        let coordinate_scale = query_array
            .iter()
            .chain(nearest.point.iter())
            .fold(1.0_f64, |scale, x| scale.max(x.abs()));
        let surface_epsilon = (coordinate_scale * 64.0 * f64::EPSILON).max(1e-9);
        if !surface_epsilon.is_finite() || nearest.distance <= surface_epsilon {
            return SdfSample {
                query_point: query_array,
                closest_point: nearest.point,
                unsigned_distance: nearest.distance,
                signed_distance: None,
                inside: None,
                certainty: Certainty::Indeterminate,
                method: "bvh_nearest_triangle".into(),
                notes: if surface_epsilon.is_finite() {
                    String::from("Query is on or within the scale-aware surface epsilon; signed distance and inside/outside are indeterminate. Unsigned distance is retained.")
                } else {
                    String::from("Non-finite surface epsilon; signed distance and inside/outside are indeterminate.")
                },
            };
        }

        let topo = TopologyGraph::from_mesh(mesh);
        if !topo.is_watertight_manifold() {
            return SdfSample {
                query_point: query_array,
                closest_point: nearest.point,
                unsigned_distance: nearest.distance,
                signed_distance: None,
                inside: None,
                certainty: Certainty::Indeterminate,
                method: "bvh_unsigned_distance_only".into(),
                notes: "Open or non-manifold surface: inside/outside cannot be established reliably.".into(),
            };
        }

        // Ambiguous directions are discarded; never turn disagreement into a majority vote.
        let dirs = [
            Vec3::new(0.9173, 0.2731, 0.2896).normalize(),
            Vec3::new(-0.3127, 0.8845, 0.3461).normalize(),
            Vec3::new(0.2419, -0.3712, 0.8965).normalize(),
            Vec3::new(-0.6731, -0.5123, 0.5237).normalize(),
            Vec3::new(0.5819, 0.6473, -0.4927).normalize(),
            Vec3::new(-0.7341, 0.2917, -0.6183).normalize(),
            Vec3::new(0.3371, -0.8129, -0.4753).normalize(),
        ];
        let mut votes = Vec::with_capacity(dirs.len());
        let mut ambiguous_rays = 0;
        for d in dirs {
            match self.ray_parity(Ray { origin: query, direction: d }) {
                Some(inside) => votes.push(inside),
                None => ambiguous_rays += 1,
            }
        }
        let consistent = votes.len() >= 3 && votes.iter().all(|&vote| vote == votes[0]);
        if !consistent {
            return SdfSample {
                query_point: query_array,
                closest_point: nearest.point,
                unsigned_distance: nearest.distance,
                signed_distance: None,
                inside: None,
                certainty: Certainty::Indeterminate,
                method: "bvh_nearest_triangle_plus_ray_parity".into(),
                notes: format!(
                    "Ray parity was ambiguous or disagreed ({} usable votes, {} ambiguous directions); inside/outside cannot be established reliably.",
                    votes.len(), ambiguous_rays
                ),
            };
        }

        let inside = votes[0];
        let signed = if inside { -nearest.distance } else { nearest.distance };
        SdfSample {
            query_point: query_array,
            closest_point: nearest.point,
            unsigned_distance: nearest.distance,
            signed_distance: Some(signed),
            inside: Some(inside),
            certainty: Certainty::Exact,
            method: "bvh_nearest_triangle_plus_ray_parity".into(),
            notes: "Watertight manifold verified; at least three consistent non-grazing ray parity votes establish the sign for the closed orientable mesh contract. No independent self-intersection proof; distance is exact relative to polygonal surface.".into(),
        }
    }

    pub fn intersections_with(&self, other: &Bvh, tol: f64, max_sample: usize) -> IntersectionReport {
        let mut faces_a = BTreeSet::new();
        let mut faces_b = BTreeSet::new();
        let mut pairs_sample = Vec::new();
        let mut total_pairs = 0;
        let mut region = Aabb::empty();

        if let (Some(ra), Some(rb)) = (self.root, other.root) {
            let mut stack = vec![(ra, rb)];
            while let Some((na, nb)) = stack.pop() {
                let node_a = &self.nodes[na];
                let node_b = &other.nodes[nb];
                if !node_a.bounds.intersects(node_b.bounds, tol) {
                    continue;
                }
                let leaf_a = node_a.prim_count > 0;
                let leaf_b = node_b.prim_count > 0;
                if leaf_a && leaf_b {
                    for pa in &self.prims[node_a.prim_start..node_a.prim_start + node_a.prim_count] {
                        for pb in &other.prims[node_b.prim_start..node_b.prim_start + node_b.prim_count] {
                            if !pa.bounds.intersects(pb.bounds, tol) {
                                continue;
                            }
                            if triangle_triangle_intersect(pa.verts, pb.verts, tol) {
                                total_pairs += 1;
                                faces_a.insert(pa.source_face);
                                faces_b.insert(pb.source_face);
                                let contact = (pa.centroid + pb.centroid) * 0.5;
                                region.expand_point(contact);
                                if pairs_sample.len() < max_sample {
                                    pairs_sample.push(IntersectionPair {
                                        face_a: pa.source_face,
                                        face_b: pb.source_face,
                                        tri_a: pa.tri_index,
                                        tri_b: pb.tri_index,
                                        approximate_contact: contact.to_array(),
                                    });
                                }
                            }
                        }
                    }
                } else if leaf_a || (!leaf_b && node_b.bounds.volume() > node_a.bounds.volume()) {
                    if let Some(l) = node_b.left {
                        stack.push((na, l));
                    }
                    if let Some(r) = node_b.right {
                        stack.push((na, r));
                    }
                } else {
                    if let Some(l) = node_a.left {
                        stack.push((l, nb));
                    }
                    if let Some(r) = node_a.right {
                        stack.push((r, nb));
                    }
                }
            }
        }

        IntersectionReport {
            intersecting: total_pairs > 0,
            intersecting_pair_count: total_pairs,
            affected_faces_a: faces_a.into_iter().collect(),
            affected_faces_b: faces_b.into_iter().collect(),
            region_bounds: if region.is_valid() {
                Some([region.min.to_array(), region.max.to_array()])
            } else {
                None
            },
            pairs_sample,
            tolerance: tol,
            certainty: Certainty::Exact,
        }
    }

    /// Exact minimum surface-to-surface distance and closest points between two meshes.
    pub fn clearance_to(&self, other: &Bvh) -> Option<ClearanceResult> {
        let (ra, rb) = (self.root?, other.root?);
        let mut best_d = f64::INFINITY;
        let mut best_a = Vec3::ZERO;
        let mut best_b = Vec3::ZERO;
        let mut best_fa = 0;
        let mut best_fb = 0;
        let mut hit = false;

        // Priority-ordered stack (pop smallest AABB distance first via sort/vec for zero extra crate dep)
        let mut stack = vec![(self.nodes[ra].bounds.distance_sq_to_aabb(other.nodes[rb].bounds), ra, rb)];
        while let Some((box_d2, na, nb)) = stack.pop() {
            if box_d2 > best_d * best_d {
                continue;
            }
            let node_a = &self.nodes[na];
            let node_b = &other.nodes[nb];
            let leaf_a = node_a.prim_count > 0;
            let leaf_b = node_b.prim_count > 0;
            if leaf_a && leaf_b {
                for pa in &self.prims[node_a.prim_start..node_a.prim_start + node_a.prim_count] {
                    for pb in &other.prims[node_b.prim_start..node_b.prim_start + node_b.prim_count] {
                        if pa.bounds.distance_sq_to_aabb(pb.bounds) > best_d * best_d {
                            continue;
                        }
                        let (ca, cb, d, is_hit) = triangle_triangle_closest(pa.verts, pb.verts);
                        if d < best_d || is_hit {
                            best_d = d;
                            best_a = ca;
                            best_b = cb;
                            best_fa = pa.source_face;
                            best_fb = pb.source_face;
                            hit = is_hit;
                            if hit {
                                return Some(ClearanceResult {
                                    minimum_distance_m: 0.0,
                                    intersecting: true,
                                    point_a: best_a.to_array(),
                                    point_b: best_b.to_array(),
                                    face_a: best_fa,
                                    face_b: best_fb,
                                    separation_vector_a_to_b: [0.0, 0.0, 0.0],
                                    certainty: Certainty::Exact,
                                });
                            }
                        }
                    }
                }
            } else if leaf_a || (!leaf_b && node_b.bounds.volume() > node_a.bounds.volume()) {
                for child in [node_b.left, node_b.right].into_iter().flatten() {
                    let d2 = node_a.bounds.distance_sq_to_aabb(other.nodes[child].bounds);
                    if d2 <= best_d * best_d {
                        stack.push((d2, na, child));
                    }
                }
            } else {
                for child in [node_a.left, node_a.right].into_iter().flatten() {
                    let d2 = self.nodes[child].bounds.distance_sq_to_aabb(node_b.bounds);
                    if d2 <= best_d * best_d {
                        stack.push((d2, child, nb));
                    }
                }
            }
            if stack.len() > 16 {
                // Keep closest box pairs at back of vec (popped first)
                stack.sort_by(|x, y| y.0.total_cmp(&x.0));
            }
        }

        Some(ClearanceResult {
            minimum_distance_m: best_d,
            intersecting: hit,
            point_a: best_a.to_array(),
            point_b: best_b.to_array(),
            face_a: best_fa,
            face_b: best_fb,
            separation_vector_a_to_b: (best_b - best_a).to_array(),
            certainty: Certainty::Exact,
        })
    }
}

pub fn cross_section_plane(mesh: &Mesh, plane: Plane, max_sample: usize) -> CrossSectionResult {
    let tri = mesh.triangulate();
    let mut segs = Vec::new();
    let mut bounds = Aabb::empty();
    for &[i0, i1, i2] in &tri.triangles {
        let pts = [
            Vec3::from_array(mesh.vertices[i0 as usize]),
            Vec3::from_array(mesh.vertices[i1 as usize]),
            Vec3::from_array(mesh.vertices[i2 as usize]),
        ];
        let d = [
            plane.signed_distance(pts[0]),
            plane.signed_distance(pts[1]),
            plane.signed_distance(pts[2]),
        ];
        let mut hits = Vec::with_capacity(2);
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            if (d[a] > 0.0 && d[b] < 0.0) || (d[a] < 0.0 && d[b] > 0.0) {
                let t = d[a] / (d[a] - d[b]);
                hits.push(pts[a] + (pts[b] - pts[a]) * t);
            } else if d[a].abs() < 1e-12 {
                hits.push(pts[a]);
            }
        }
        if hits.len() >= 2 && hits[0].distance(hits[1]) > 1e-12 {
            bounds.expand_point(hits[0]);
            bounds.expand_point(hits[1]);
            segs.push([hits[0].to_array(), hits[1].to_array()]);
        }
    }
    let count = segs.len();
    segs.truncate(max_sample);
    CrossSectionResult {
        segment_count: count,
        bounds_min: if bounds.is_valid() { Some(bounds.min.to_array()) } else { None },
        bounds_max: if bounds.is_valid() { Some(bounds.max.to_array()) } else { None },
        segments_sample: segs,
    }
}

pub fn check_symmetry(mesh: &Mesh, axis: &str, tolerance_m: f64) -> SymmetryReport {
    let bvh = Bvh::from_mesh(mesh);
    let mut max_err = 0.0_f64;
    let mut sum_err = 0.0_f64;
    let mut offending = Vec::new();
    for (vi, &v) in mesh.vertices.iter().enumerate() {
        let m = match axis.to_ascii_uppercase().as_str() {
            "X" => Vec3::new(-v[0], v[1], v[2]),
            "Y" => Vec3::new(v[0], -v[1], v[2]),
            _ => Vec3::new(v[0], v[1], -v[2]),
        };
        let err = bvh.nearest_point(m).map_or(f64::INFINITY, |n| n.distance);
        max_err = max_err.max(err);
        sum_err += err;
        if err > tolerance_m {
            offending.push((vi as u32, err));
        }
    }
    let mean_err = if mesh.vertices.is_empty() { 0.0 } else { sum_err / (mesh.vertices.len() as f64) };
    let off_count = offending.len();
    offending.truncate(64);
    SymmetryReport {
        axis: axis.to_ascii_uppercase(),
        symmetric: off_count == 0,
        max_error_m: max_err,
        mean_error_m: mean_err,
        offending_vertex_count: off_count,
        offending_vertices_sample: offending,
        tolerance_m,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Face;
    use aether_math::Mat4;

    #[test]
    fn bvh_detects_box_intersection_and_clearance() {
        let a = Mesh::create_box("A", [2.0, 2.0, 2.0]);
        let b_hit = Mesh::create_box("B", [2.0, 2.0, 2.0]).transformed(Mat4::from_translation(Vec3::new(1.5, 0.0, 0.0)));
        let b_clear = Mesh::create_box("B2", [2.0, 2.0, 2.0]).transformed(Mat4::from_translation(Vec3::new(2.05, 0.0, 0.0)));

        let ba = Bvh::from_mesh(&a);
        let bb_hit = Bvh::from_mesh(&b_hit);
        let bb_clear = Bvh::from_mesh(&b_clear);

        let irep = ba.intersections_with(&bb_hit, 0.0, 16);
        assert!(irep.intersecting);
        assert!(!irep.affected_faces_a.is_empty());

        let irep2 = ba.intersections_with(&bb_clear, 0.0, 16);
        assert!(!irep2.intersecting);

        let clr = ba.clearance_to(&bb_clear).unwrap();
        assert!(!clr.intersecting);
        assert!((clr.minimum_distance_m - 0.05).abs() < 1e-11, "got {}", clr.minimum_distance_m);
    }

    #[test]
    fn sdf_returns_indeterminate_for_open_surface() {
        let quad = Mesh::new(
            "OpenQuad",
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
        );
        let bvh = Bvh::from_mesh(&quad);
        let s = bvh.sample_sdf(&quad, Vec3::new(0.5, 0.5, 1.0));
        assert_eq!(s.certainty, Certainty::Indeterminate);
        assert!(s.signed_distance.is_none());
        assert!((s.unsigned_distance - 1.0).abs() < 1e-11);
    }

    #[test]
    fn sdf_distinguishes_inside_and_outside_for_closed_cube() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let bvh = Bvh::from_mesh(&cube);
        let inside = bvh.sample_sdf(&cube, Vec3::new(0.0, 0.0, 0.0));
        assert_eq!(inside.certainty, Certainty::Exact);
        assert_eq!(inside.inside, Some(true));
        assert!((inside.signed_distance.unwrap() + 1.0).abs() < 1e-11);

        let outside = bvh.sample_sdf(&cube, Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(outside.inside, Some(false));
        assert!((outside.signed_distance.unwrap() - 1.0).abs() < 1e-11);
    }

    #[test]
    fn sdf_surface_and_near_surface_are_indeterminate() {
        let cube = Mesh::create_box("SurfaceCube", [2.0, 2.0, 2.0]);
        let bvh = Bvh::from_mesh(&cube);
        let queries = [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(1.0 + 5e-10, 0.0, 0.0),
        ];
        for query in queries {
            let sample = bvh.sample_sdf(&cube, query);
            assert_eq!(sample.certainty, Certainty::Indeterminate);
            assert!(sample.inside.is_none());
            assert!(sample.signed_distance.is_none());
        }
        let near = bvh.sample_sdf(&cube, Vec3::new(1.0 + 5e-10, 0.0, 0.0));
        assert!(near.unsigned_distance > 0.0);
        assert!((near.unsigned_distance - 5e-10).abs() < 1e-15);
    }

    #[test]
    fn ray_parity_rejects_direct_diagonal_grazing() {
        let quad = Mesh::new(
            "GrazingQuad",
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
        );
        let bvh = Bvh::from_mesh(&quad);
        let ray = Ray {
            origin: Vec3::new(0.5, 0.5, 1.0),
            direction: Vec3::new(0.0, 0.0, -1.0),
        };
        assert_eq!(bvh.ray_parity(ray), None);
    }

    #[test]
    fn sdf_tiny_closed_cube_and_nonfinite_query_do_not_claim_sign() {
        let tiny = Mesh::create_box("TinyCube", [1e-12, 1e-12, 1e-12]);
        let tiny_bvh = Bvh::from_mesh(&tiny);
        let outside = tiny_bvh.sample_sdf(&tiny, Vec3::new(1.0, 0.0, 0.0));
        assert_eq!(outside.certainty, Certainty::Indeterminate);
        assert!(outside.inside.is_none());
        assert!(outside.signed_distance.is_none());

        let medium_small = Mesh::create_box("MediumSmallCube", [1e-6; 3]);
        let medium_small_bvh = Bvh::from_mesh(&medium_small);
        let center = medium_small_bvh.sample_sdf(&medium_small, Vec3::new(0.0, 0.0, 0.0));
        assert_ne!(center.inside, Some(false));
        if center.certainty == Certainty::Indeterminate {
            assert!(center.signed_distance.is_none());
        }

        let cube = Mesh::create_box("NonfiniteCube", [2.0, 2.0, 2.0]);
        let bvh = Bvh::from_mesh(&cube);
        let nonfinite = bvh.sample_sdf(&cube, Vec3::new(f64::NAN, 0.0, 0.0));
        assert_eq!(nonfinite.certainty, Certainty::Indeterminate);
        assert!(nonfinite.inside.is_none());
        assert!(nonfinite.signed_distance.is_none());
    }

    #[test]
    fn cube_symmetry_passes_x_axis() {
        let cube = Mesh::create_box("SymCube", [2.0, 2.0, 2.0]);
        let rep = check_symmetry(&cube, "X", 1e-6);
        assert!(rep.symmetric);
        assert!(rep.max_error_m < 1e-12);
    }
}

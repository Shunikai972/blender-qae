#![forbid(unsafe_code)]
//! Scene semantic graph with explicit relation provenance and confidence scores.
//! Estimated semantic classifications are strictly separated from mathematically proven facts.

use aether_core::ObjectId;
use aether_geometry::{Bvh, Mesh, TopologyGraph};
use aether_math::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SemanticRelationKind {
    ParentOf,
    AttachedTo,
    ConnectedTo,
    Inside,
    Outside,
    Above,
    Below,
    Touching,
    Intersecting,
    SymmetricTo,
    ConstrainedTo,
    AnimatedBy,
    DeformedBy,
    GeneratedBy,
    DependsOn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationProvenance {
    UserDeclared,
    AgentDeclared,
    MathematicallyInferred,
    ModelEstimated,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticRelation {
    pub from: ObjectId,
    pub from_name: String,
    pub relation: SemanticRelationKind,
    pub to: ObjectId,
    pub to_name: String,
    pub provenance: RelationProvenance,
    /// Confidence in [0.0, 1.0]. Mathematically proven facts use 1.0; estimates must be < 1.0 or explicitly noted.
    pub confidence: f32,
    pub evidence: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SemanticGraph {
    pub roles: std::collections::BTreeMap<ObjectId, (String, RelationProvenance, f32)>,
    pub relations: Vec<SemanticRelation>,
}

fn normalized_confidence(source: RelationProvenance, value: f32) -> f32 {
    if !value.is_finite() {return 0.}
    let ceiling = if source == RelationProvenance::ModelEstimated {1.0-f32::EPSILON} else {1.0};
    value.clamp(0.,ceiling)
}

const MAX_CONTAINMENT_FACE_VERTEX_PRODUCT: usize = 1_000_000;

fn valid_mesh(mesh: &Mesh) -> bool {
    if mesh.vertices.is_empty() {
        return false;
    }
    if mesh.vertices.iter().any(|v| v.iter().any(|x| !x.is_finite())) {
        return false;
    }
    for face in &mesh.faces {
        if face.vertices.len() < 3 {
            return false;
        }
        let mut seen = std::collections::BTreeSet::new();
        for &index in &face.vertices {
            let index = index as usize;
            if index >= mesh.vertices.len() || !seen.insert(index) {
                return false;
            }
        }
    }
    for edge in &mesh.edges {
        if edge[0] == edge[1]
            || edge[0] as usize >= mesh.vertices.len()
            || edge[1] as usize >= mesh.vertices.len()
        {
            return false;
        }
    }
    true
}

fn mesh_scale(mesh: &Mesh) -> f64 {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for vertex in &mesh.vertices {
        for axis in 0..3 {
            min[axis] = min[axis].min(vertex[axis]);
            max[axis] = max[axis].max(vertex[axis]);
        }
    }
    let mut scale = 1.0_f64;
    for axis in 0..3 {
        scale = scale
            .max(max[axis] - min[axis])
            .max(max[axis].abs())
            .max(min[axis].abs());
    }
    scale
}

fn numeric_epsilon(mesh: &Mesh) -> Option<f64> {
    let epsilon = 128.0 * f64::EPSILON * mesh_scale(mesh);
    if epsilon.is_finite() && epsilon > 0.0 {
        Some(epsilon)
    } else {
        None
    }
}

fn containment_budget_ok(container: &Mesh, inner: &Mesh) -> bool {
    let Some(container_product) = container.faces.len().checked_mul(container.vertices.len()) else {
        return false;
    };
    let Some(inner_product) = inner.vertices.len().checked_mul(container.faces.len()) else {
        return false;
    };
    let mut face_len_squared_sum = 0_usize;
    for face in &container.faces {
        let Some(square) = face.vertices.len().checked_mul(face.vertices.len()) else {
            return false;
        };
        let Some(sum) = face_len_squared_sum.checked_add(square) else {
            return false;
        };
        if sum > MAX_CONTAINMENT_FACE_VERTEX_PRODUCT {
            return false;
        }
        face_len_squared_sum = sum;
    }
    container_product <= MAX_CONTAINMENT_FACE_VERTEX_PRODUCT
        && inner_product <= MAX_CONTAINMENT_FACE_VERTEX_PRODUCT
}

fn signed_distance(point: [f64; 3], vertex: [f64; 3], normal: [f64; 3]) -> f64 {
    let delta = [
        vertex[0] - point[0],
        vertex[1] - point[1],
        vertex[2] - point[2],
    ];
    Vec3::from_array(normal).dot(Vec3::from_array(delta))
}

/// Prove that every inner vertex is strictly inside every supporting half-space
/// of a closed convex container. No AABB or ray-parity approximation is used.
fn strict_convex_inside(inner: &Mesh, container: &Mesh, touch_tol_m: f64) -> Option<String> {
    if container.faces.len() < 4 || container.vertices.len() < 4 {
        return None;
    }
    let container_bounds = container.bounds();
    let inner_bounds = inner.bounds();
    if !container_bounds.is_valid()
        || !inner_bounds.is_valid()
        || inner_bounds.min.x <= container_bounds.min.x
        || inner_bounds.min.y <= container_bounds.min.y
        || inner_bounds.min.z <= container_bounds.min.z
        || inner_bounds.max.x >= container_bounds.max.x
        || inner_bounds.max.y >= container_bounds.max.y
        || inner_bounds.max.z >= container_bounds.max.z
    {
        return None;
    }
    if !containment_budget_ok(container, inner) {
        return None;
    }
    let topology = TopologyGraph::from_mesh(container);
    if !topology.is_watertight_manifold()
        || topology.connected_components != 1
        || topology.euler_characteristic != 2
        || !topology.isolated_vertices.is_empty()
    {
        return None;
    }

    let plane_epsilon = numeric_epsilon(container)?;
    let required_clearance = touch_tol_m.max(plane_epsilon).max(numeric_epsilon(inner)?);
    let mut planes: Vec<([f64; 3], [f64; 3])> = Vec::new();

    for face in &container.faces {
        let origin = container.vertices[face.vertices[0] as usize];
        // Sum cross products relative to a local origin to avoid cancellation
        // when the mesh is far from the world origin.
        let mut newell = [0.0_f64; 3];
        for i in 0..face.vertices.len() {
            let p = container.vertices[face.vertices[i] as usize];
            let q = container.vertices[face.vertices[(i + 1) % face.vertices.len()] as usize];
            let cross = Vec3::new(p[0] - origin[0], p[1] - origin[1], p[2] - origin[2])
                .cross(Vec3::new(q[0] - origin[0], q[1] - origin[1], q[2] - origin[2]))
                .to_array();
            for axis in 0..3 {
                newell[axis] += cross[axis];
            }
        }
        if newell.iter().any(|x| !x.is_finite()) {
            return None;
        }
        let raw_normal = Vec3::new(newell[0], newell[1], newell[2]);
        let normal_length = raw_normal.length();
        if !normal_length.is_finite() || normal_length <= 0.0 {
            return None;
        }
        let mut normal = raw_normal.try_normalize()?.to_array();
        let point = origin;
        let mut distances: Vec<f64> = container
            .vertices
            .iter()
            .map(|vertex| signed_distance(point, *vertex, normal))
            .collect();
        if distances.iter().any(|d| !d.is_finite()) {
            return None;
        }

        // Orient the fresh face normal using all container vertices. Mixed
        // sides reject concavity or an inconsistent/non-supporting face.
        let has_positive = distances.iter().any(|d| *d > plane_epsilon);
        let has_negative = distances.iter().any(|d| *d < -plane_epsilon);
        if has_positive && has_negative {
            return None;
        }
        if has_positive {
            for component in &mut normal {
                *component = -*component;
            }
            for distance in &mut distances {
                *distance = -*distance;
            }
        }
        if distances.iter().any(|d| *d > plane_epsilon)
            || !distances.iter().any(|d| *d < -plane_epsilon)
        {
            return None;
        }
        for &index in &face.vertices {
            let index = index as usize;
            if distances[index].abs() > plane_epsilon {
                return None;
            }
        }
        let face_normal = Vec3::from_array(normal);
        let mut edge_sign = 0_i8;
        for i in 0..face.vertices.len() {
            let next = (i + 1) % face.vertices.len();
            let p = container.vertices[face.vertices[i] as usize];
            let q = container.vertices[face.vertices[next] as usize];
            let edge = Vec3::new(q[0] - p[0], q[1] - p[1], q[2] - p[2]);
            let edge_length = edge.length();
            if !edge_length.is_finite() || edge_length <= plane_epsilon {
                return None;
            }
            let mut positive = false;
            let mut negative = false;
            for j in 0..face.vertices.len() {
                if j == i || j == next {
                    continue;
                }
                let r = container.vertices[face.vertices[j] as usize];
                let delta = Vec3::new(r[0] - p[0], r[1] - p[1], r[2] - p[2]);
                let side = edge.cross(delta).dot(face_normal) / edge_length;
                if !side.is_finite() {
                    return None;
                }
                positive |= side > plane_epsilon;
                negative |= side < -plane_epsilon;
            }
            if (positive && negative) || (!positive && !negative) {
                return None;
            }
            let sign = if positive { 1 } else { -1 };
            if edge_sign != 0 && edge_sign != sign {
                return None;
            }
            edge_sign = sign;
        }
        planes.push((point, normal));
    }

    let mut minimum_clearance = f64::INFINITY;
    for vertex in &inner.vertices {
        for (point, normal) in &planes {
            let signed = signed_distance(*point, *vertex, *normal);
            if !signed.is_finite() || signed >= -required_clearance {
                return None;
            }
            minimum_clearance = minimum_clearance.min(-signed);
        }
    }
    if !minimum_clearance.is_finite() {
        return None;
    }
    Some(format!(
        "strict convex half-space proof: {} supporting planes; minimum inner-vertex clearance {:.9} m > required {:.9} m",
        planes.len(), minimum_clearance, required_clearance
    ))
}

impl SemanticGraph {
    pub fn set_role(
        &mut self,
        id: ObjectId,
        role: impl Into<String>,
        provenance: RelationProvenance,
        confidence: f32,
    ) {
        self.roles.insert(id, (role.into(), provenance, normalized_confidence(provenance, confidence)));
    }

    pub fn add_relation(&mut self, mut rel: SemanticRelation) {
        rel.confidence = normalized_confidence(rel.provenance, rel.confidence);
        if rel.provenance == RelationProvenance::MathematicallyInferred &&
            (rel.evidence.trim().is_empty() || rel.confidence != 1.) {
            rel.provenance = RelationProvenance::ModelEstimated;
            rel.confidence = normalized_confidence(rel.provenance, rel.confidence);
        }
        self.relations.push(rel);
    }

    pub fn clear_inferred(&mut self) {
        self.relations
            .retain(|r| r.provenance != RelationProvenance::MathematicallyInferred);
    }

    /// Mathematically infer spatial relations (`above`, `below`, `touching`, `intersecting`)
    /// from evaluated world-space meshes.
    pub fn infer_spatial_pair(
        &mut self,
        id_a: ObjectId,
        name_a: &str,
        mesh_a: &Mesh,
        id_b: ObjectId,
        name_b: &str,
        mesh_b: &Mesh,
        touch_tol_m: f64,
    ) {
        if id_a == id_b
            || !touch_tol_m.is_finite()
            || touch_tol_m < 0.0
            || !valid_mesh(mesh_a)
            || !valid_mesh(mesh_b)
        {
            return;
        }
        let ba = mesh_a.bounds();
        let bb = mesh_b.bounds();
        if !ba.is_valid() || !bb.is_valid() {
            return;
        }
        let bvh_a = Bvh::from_mesh(mesh_a);
        let bvh_b = Bvh::from_mesh(mesh_b);
        let irep = bvh_a.intersections_with(&bvh_b, 0.0, 4);
        let clearance = if irep.intersecting {
            None
        } else {
            bvh_a.clearance_to(&bvh_b)
        };
        if irep.intersecting {
            self.add_relation(SemanticRelation {
                from: id_a,
                from_name: name_a.to_string(),
                relation: SemanticRelationKind::Intersecting,
                to: id_b,
                to_name: name_b.to_string(),
                provenance: RelationProvenance::MathematicallyInferred,
                confidence: 1.0,
                evidence: format!("BVH tri-tri intersection: {} pairs", irep.intersecting_pair_count),
            });
        } else if let Some(clr) = &clearance {
            if clr.minimum_distance_m <= touch_tol_m {
                self.add_relation(SemanticRelation {
                    from: id_a,
                    from_name: name_a.to_string(),
                    relation: SemanticRelationKind::Touching,
                    to: id_b,
                    to_name: name_b.to_string(),
                    provenance: RelationProvenance::MathematicallyInferred,
                    confidence: 1.0,
                    evidence: format!("Clearance {:.6} m <= tol {:.6} m", clr.minimum_distance_m, touch_tol_m),
                });
            }
        }

        if ba.min.z >= bb.max.z - touch_tol_m {
            self.add_relation(SemanticRelation {
                from: id_a,
                from_name: name_a.to_string(),
                relation: SemanticRelationKind::Above,
                to: id_b,
                to_name: name_b.to_string(),
                provenance: RelationProvenance::MathematicallyInferred,
                confidence: 1.0,
                evidence: format!("min_z({:.4}) >= max_z({:.4})", ba.min.z, bb.max.z),
            });
        } else if ba.max.z <= bb.min.z + touch_tol_m {
            self.add_relation(SemanticRelation {
                from: id_a,
                from_name: name_a.to_string(),
                relation: SemanticRelationKind::Below,
                to: id_b,
                to_name: name_b.to_string(),
                provenance: RelationProvenance::MathematicallyInferred,
                confidence: 1.0,
                evidence: format!("max_z({:.4}) <= min_z({:.4})", ba.max.z, bb.min.z),
            });
        }

        let containment_clear = !irep.intersecting
            && clearance.as_ref().map_or(false, |clr| {
                clr.minimum_distance_m > touch_tol_m
            });
        if !containment_clear {
            return;
        }

        if let Some(evidence) = strict_convex_inside(mesh_a, mesh_b, touch_tol_m) {
            self.add_relation(SemanticRelation {
                from: id_a,
                from_name: name_a.to_string(),
                relation: SemanticRelationKind::Inside,
                to: id_b,
                to_name: name_b.to_string(),
                provenance: RelationProvenance::MathematicallyInferred,
                confidence: 1.0,
                evidence,
            });
        } else if let Some(evidence) = strict_convex_inside(mesh_b, mesh_a, touch_tol_m) {
            self.add_relation(SemanticRelation {
                from: id_b,
                from_name: name_b.to_string(),
                relation: SemanticRelationKind::Inside,
                to: id_a,
                to_name: name_a.to_string(),
                provenance: RelationProvenance::MathematicallyInferred,
                confidence: 1.0,
                evidence,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_math::{Mat4, Vec3};

    #[test]
    fn estimated_roles_never_reach_certainty() {
        let mut graph=SemanticGraph::default();
        for v in [f32::NAN,f32::INFINITY,1.,2.,-1.] {
            graph.set_role(ObjectId(1),"surface",RelationProvenance::ModelEstimated,v);
            assert!((0.0..1.).contains(&graph.roles[&ObjectId(1)].2));
        }
    }

    #[test]
    fn infers_intersecting_and_above_with_provenance() {
        let mut g = SemanticGraph::default();
        let a = Mesh::create_box("A", [1.0, 1.0, 1.0]);
        let b_hit = Mesh::create_box("B", [1.0, 1.0, 1.0]).transformed(Mat4::from_translation(Vec3::new(0.4, 0.0, 0.0)));
        g.infer_spatial_pair(ObjectId(1), "A", &a, ObjectId(2), "B", &b_hit, 1e-4);
        assert!(g.relations.iter().any(|r| r.relation == SemanticRelationKind::Intersecting && r.provenance == RelationProvenance::MathematicallyInferred));

        g.clear_inferred();
        let b_above = Mesh::create_box("Top", [1.0, 1.0, 1.0]).transformed(Mat4::from_translation(Vec3::new(0.0, 0.0, 2.0)));
        g.infer_spatial_pair(ObjectId(2), "Top", &b_above, ObjectId(1), "A", &a, 1e-4);
        assert!(g.relations.iter().any(|r| r.relation == SemanticRelationKind::Above));
    }

    fn tetrahedron() -> Mesh {
        let face = |vertices: Vec<u32>| aether_geometry::Face {
            vertices,
            material_index: 0,
            smooth: false,
        };
        Mesh::new(
            "Tetra",
            vec![
                [0.0, 0.0, 0.0],
                [4.0, 0.0, 0.0],
                [0.0, 4.0, 0.0],
                [0.0, 0.0, 4.0],
            ],
            vec![
                face(vec![0, 2, 1]),
                face(vec![0, 1, 3]),
                face(vec![0, 3, 2]),
                face(vec![1, 2, 3]),
            ],
        )
    }

    fn assert_ignored(mesh_a: &Mesh, mesh_b: &Mesh, id_a: ObjectId, id_b: ObjectId, tol: f64) {
        let mut g = SemanticGraph::default();
        g.infer_spatial_pair(id_a, "A", mesh_a, id_b, "B", mesh_b, tol);
        assert!(g.relations.is_empty());
    }

    #[test]
    fn infers_strict_inside_in_both_pair_orders() {
        let outer = Mesh::create_box("Outer", [4.0, 4.0, 4.0]);
        let inner = Mesh::create_box("Inner", [1.0, 1.0, 1.0]);
        for reverse in [false, true] {
            let mut g = SemanticGraph::default();
            if reverse {
                g.infer_spatial_pair(ObjectId(2), "Inner", &inner, ObjectId(1), "Outer", &outer, 1e-6);
            } else {
                g.infer_spatial_pair(ObjectId(1), "Outer", &outer, ObjectId(2), "Inner", &inner, 1e-6);
            }
            let inside: Vec<_> = g
                .relations
                .iter()
                .filter(|r| r.relation == SemanticRelationKind::Inside)
                .collect();
            assert_eq!(inside.len(), 1);
            assert_eq!(inside[0].from, ObjectId(2));
            assert_eq!(inside[0].to, ObjectId(1));
            assert_eq!(inside[0].provenance, RelationProvenance::MathematicallyInferred);
            assert_eq!(inside[0].confidence, 1.0);
            assert!(inside[0].evidence.contains("half-space"));
        }
    }

    #[test]
    fn non_axis_container_requires_actual_halfspaces() {
        let container = tetrahedron();
        let inner = Mesh::create_box("Inner", [0.2, 0.2, 0.2])
            .transformed(Mat4::from_translation(Vec3::new(0.5, 0.5, 0.5)));
        let mut g = SemanticGraph::default();
        g.infer_spatial_pair(ObjectId(1), "Inner", &inner, ObjectId(2), "Tetra", &container, 1e-6);
        assert!(g.relations.iter().any(|r| {
            r.relation == SemanticRelationKind::Inside && r.from == ObjectId(1) && r.to == ObjectId(2)
        }));

        // This box is inside the tetrahedron's AABB but outside its sloped face.
        let outside = Mesh::create_box("Outside", [0.2, 0.2, 0.2])
            .transformed(Mat4::from_translation(Vec3::new(3.5, 0.5, 0.5)));
        let mut g = SemanticGraph::default();
        g.infer_spatial_pair(ObjectId(1), "Outside", &outside, ObjectId(2), "Tetra", &container, 1e-6);
        assert!(!g.relations.iter().any(|r| r.relation == SemanticRelationKind::Inside));
    }

    #[test]
    fn touching_overlap_and_open_shell_do_not_infer_inside() {
        let outer = Mesh::create_box("Outer", [4.0, 4.0, 4.0]);
        for x in [1.5, 2.0] {
            let inner = Mesh::create_box("Inner", [1.0, 1.0, 1.0])
                .transformed(Mat4::from_translation(Vec3::new(x, 0.0, 0.0)));
            let mut g = SemanticGraph::default();
            g.infer_spatial_pair(ObjectId(1), "Inner", &inner, ObjectId(2), "Outer", &outer, 1e-6);
            assert!(!g.relations.iter().any(|r| r.relation == SemanticRelationKind::Inside));
        }

        let mut open = Mesh::create_box("Open", [4.0, 4.0, 4.0]);
        open.faces.pop();
        let inner = Mesh::create_box("Inner", [1.0, 1.0, 1.0]);
        let mut g = SemanticGraph::default();
        g.infer_spatial_pair(ObjectId(1), "Inner", &inner, ObjectId(2), "Open", &open, 1e-6);
        assert!(!g.relations.iter().any(|r| r.relation == SemanticRelationKind::Inside));
    }

    #[test]
    fn concave_container_is_not_a_convex_proof() {
        let mut concave = Mesh::create_box("Concave", [4.0, 4.0, 4.0]);
        concave.vertices[0] = [0.0, 0.0, 0.0];
        concave.recompute_normals();
        let inner = Mesh::create_box("Inner", [0.2, 0.2, 0.2])
            .transformed(Mat4::from_translation(Vec3::new(1.0, 1.0, 1.0)));
        assert!(strict_convex_inside(&inner, &concave, 1e-6).is_none());
    }

    #[test]
    fn invalid_meshes_ids_and_tolerances_are_ignored() {
        let outer = Mesh::create_box("Outer", [4.0, 4.0, 4.0]);
        let inner = Mesh::create_box("Inner", [1.0, 1.0, 1.0]);
        assert_ignored(&outer, &inner, ObjectId(1), ObjectId(1), 1e-6);
        for tol in [f64::NAN, f64::INFINITY, -1.0] {
            assert_ignored(&outer, &inner, ObjectId(1), ObjectId(2), tol);
        }

        let mut nonfinite = Mesh::create_box("Nonfinite", [1.0, 1.0, 1.0]);
        nonfinite.vertices[0][0] = f64::NAN;
        assert_ignored(&outer, &nonfinite, ObjectId(1), ObjectId(2), 1e-6);

        let mut malformed = Mesh::create_box("Malformed", [1.0, 1.0, 1.0]);
        malformed.faces[0].vertices = vec![0, 0, 1];
        assert_ignored(&outer, &malformed, ObjectId(1), ObjectId(2), 1e-6);

        let mut bad_edge = Mesh::create_box("BadEdge", [1.0, 1.0, 1.0]);
        bad_edge.edges.push([0, 0]);
        assert_ignored(&outer, &bad_edge, ObjectId(1), ObjectId(2), 1e-6);
    }
}

#![forbid(unsafe_code)]
//! Scene semantic graph with explicit relation provenance and confidence scores.
//! Estimated semantic classifications are strictly separated from mathematically proven facts.

use aether_core::ObjectId;
use aether_geometry::{Bvh, Mesh};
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
        let ba = mesh_a.bounds();
        let bb = mesh_b.bounds();
        if !ba.is_valid() || !bb.is_valid() {
            return;
        }
        let bvh_a = Bvh::from_mesh(mesh_a);
        let bvh_b = Bvh::from_mesh(mesh_b);
        let irep = bvh_a.intersections_with(&bvh_b, 0.0, 4);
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
        } else if let Some(clr) = bvh_a.clearance_to(&bvh_b) {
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
}

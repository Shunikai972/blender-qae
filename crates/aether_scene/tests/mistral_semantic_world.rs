#![forbid(unsafe_code)]

use aether_geometry::Mesh;
use aether_math::Transform;
use aether_scene::Scene;
use aether_semantics::{RelationProvenance, SemanticRelation, SemanticRelationKind};

fn inside(scene: &Scene) -> Vec<&SemanticRelation> {
    scene.semantics.relations.iter()
        .filter(|r| r.relation == SemanticRelationKind::Inside)
        .collect()
}

#[test]
fn spatial_refresh_rename_and_user_relation_preservation() {
    let mut scene = Scene::new("semantic_world");
    let parent = scene.add_object("Parent", Mesh::create_box("Parent", [2.0; 3]),
        Transform { location: [100.0, 0.0, 0.0], ..Transform::default() });
    let outer = scene.add_object("Outer", Mesh::create_box("Outer", [4.0; 3]),
        Transform { location: [10.0, 0.0, 0.0], ..Transform::default() });
    let inner = scene.add_object("Inner", Mesh::create_box("Inner", [0.2; 3]), Transform::default());
    scene.set_parent(inner, Some(parent)).unwrap();
    scene.set_location("Inner", [-90.0, 0.0, 0.0]).unwrap();
    scene.refresh_spatial_semantics_checked(0.01).unwrap();

    let relations = inside(&scene);
    assert_eq!(relations.len(), 1);
    let rel = relations[0];
    assert_eq!(rel.from, inner);
    assert_eq!(rel.to, outer);
    assert_eq!(rel.from_name, "Inner");
    assert_eq!(rel.to_name, "Outer");
    assert_eq!(rel.confidence, 1.0);
    assert_eq!(rel.provenance, RelationProvenance::MathematicallyInferred);
    assert!(rel.evidence.contains("strict convex half-space proof"));
    assert_eq!(serde_json::to_value(rel).unwrap()["relation"], "inside");

    scene.refresh_spatial_semantics_checked(0.01).unwrap();
    assert_eq!(inside(&scene).len(), 1);

    scene.objects.get_mut(&outer).unwrap().name = "OuterRenamed".into();
    scene.refresh_spatial_semantics_checked(0.01).unwrap();
    let renamed = inside(&scene);
    assert_eq!(renamed.len(), 1);
    assert_eq!(renamed[0].to_name, "OuterRenamed");

    scene.semantics.add_relation(SemanticRelation {
        from: inner,
        from_name: "Inner".into(),
        relation: SemanticRelationKind::ConnectedTo,
        to: outer,
        to_name: "OuterRenamed".into(),
        provenance: RelationProvenance::UserDeclared,
        confidence: 0.75,
        evidence: "test".into(),
    });
    scene.set_location("Parent", [200.0, 0.0, 0.0]).unwrap();
    scene.refresh_spatial_semantics_checked(0.01).unwrap();
    assert!(inside(&scene).is_empty());
    let connected: Vec<_> = scene.semantics.relations.iter()
        .filter(|r| r.relation == SemanticRelationKind::ConnectedTo).collect();
    assert_eq!(connected.len(), 1);
    assert_eq!(connected[0].provenance, RelationProvenance::UserDeclared);
    assert_eq!(connected[0].confidence, 0.75);
    assert_eq!(connected[0].evidence, "test");

    let before = serde_json::to_value(&scene.semantics.relations).unwrap();
    assert!(scene.refresh_spatial_semantics_checked(-1.0).is_err());
    assert_eq!(before, serde_json::to_value(&scene.semantics.relations).unwrap());
}

#[test]
fn rotated_nonuniform_outer_contains_child_at_world_center() {
    let mut scene = Scene::new("rotated_nonuniform");
    let parent = scene.add_object("Parent", Mesh::create_box("Parent", [2.0; 3]),
        Transform { location: [100.0, 0.0, 0.0], ..Transform::default() });
    let outer = scene.add_object("Outer", Mesh::create_box("Outer", [4.0; 3]), Transform {
        location: [3.0, -2.0, 4.0],
        rotation_euler: [0.2, 0.3, 0.4],
        scale: [2.0, 0.5, 1.5],
        ..Transform::default()
    });
    let inner = scene.add_object("Inner", Mesh::create_box("Inner", [0.2; 3]), Transform::default());
    scene.set_parent(inner, Some(parent)).unwrap();
    scene.set_location("Inner", [-97.0, -2.0, 4.0]).unwrap();
    scene.refresh_spatial_semantics_checked(0.01).unwrap();

    let relations = inside(&scene);
    assert_eq!(relations.len(), 1);
    assert_eq!(relations[0].from, inner);
    assert_eq!(relations[0].to, outer);
    assert_eq!(relations[0].from_name, "Inner");
    assert_eq!(relations[0].to_name, "Outer");
}

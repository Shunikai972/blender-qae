# Contrat A2 R10 pour le pont de rendu

Signature stable du périmètre statique, relue au checkpoint R11 dans crates/aether_scene/src/object_constraints.rs.

`Scene::evaluated_object_world_matrix(&self, id: ObjectId) -> Result<Mat4, AetherError>`

La matrice comprend la hiérarchie. Transformer une seule fois les coordonnées locales. Une géométrie issue de evaluated_object_world_mesh est déjà en espace monde. Propager les erreurs sur identifiant absent ou matrice introuvable. Une cible absente de Copy Location laisse la contrainte sans effet.

Sans contraintes, le calcul délègue à object_world_matrix. En présence de contraintes, la méthode instancie un FrameRuntime avec options et demande par défaut, un worker. Le périmètre validé concerne COPY_LOCATION monde. Les 19 contrôles de contraintes persistantes et les 29 contrôles ponctuels restent distincts. Ces derniers ne garantissent pas la persistance des autres types.

Pour une animation, des déformations ou plusieurs objets, partager le FrameRuntime du document. Après evaluate_demand ou evaluate_with_deformations avec le contexte effectif, consommer matrix(id). Une erreur doit rester visible.

Références de validation dans docs/VALIDATION_CODEX_W2_CORE.md et docs/VALIDATION_CODEX_W2_OPERATORS.md. L’intégration du consommateur dans aether_render appartient à Antigravity et reste à tester.

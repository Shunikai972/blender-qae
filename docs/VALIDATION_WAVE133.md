# AETHER · Validation de la vague 133

## Remplacement des 20 derniers relais/nœuds de contexte dans `aether_nodes`

- **Code ajouté** : `crates/aether_nodes/src/context_nodes.rs`, branché depuis `crates/aether_nodes/src/catalog_extra.rs` et exporté dans `crates/aether_nodes/src/lib.rs`.
- **Tests Cargo** : `cargo test -p aether_nodes --quiet` → **`27/27 PASS`** (dont tests unitaires dédiés `context_and_reference_nodes_compute_and_validate`).
- **Audit statique (`tools/audit_nodes.py`)** : `544` `real_compute` + **`20` `explicit_context_compute`** = **`564 / 564`** (`0` relais aveugle `typed_relay`, `0` `context_dependent` muet, `0` non dispatché).

## Comportements réels implémentés

- **10 nœuds de référence externe** (`SelfObject`, `InputObject`, `InputCollection`, `CollectionChildren`, `InputMaterial`, `InputFont`, `InputImage`, `ImageTexture` avec échantillonnage RGBA8 `REPEAT`/`EXTEND`/`CLIP`, `InputActiveCamera`, `SampleSoundFrequencies` avec DFT fenêtrée de Hann réelle sur bande `[lo, hi]` Hz).
- **10 nœuds UI/viewport/gizmo/outils** (`ViewportTransform`, `GizmoDial`, `GizmoLinear`, `GizmoTransform`, `Tool3DCursor`, `ToolMousePosition`, `ToolActiveElement` avec validation d'index/domaine, `ToolFaceSet`, `ToolSetFaceSet` écrivant `.sculpt_face_set` `FACE/INT`, `ToolSetSelection` écrivant `.select_vert` `POINT/BOOL`).
- **Rejet explicite** (`CatalogValue::InvalidInput`) en l'absence d'entrée de contexte requise ou en cas de dépassement de bornes/non-finitude. Aucun accès disque ambiant ni état graphique fictif.

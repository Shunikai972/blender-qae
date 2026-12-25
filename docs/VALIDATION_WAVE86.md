# AETHER · Validation de la vague 86

Référence Blender 5.2.2 LTS, tag `v5.2.2`, révision `d13f752e3b9c`. Les [mesures](../mapping/wave86_parity_report.json) et la [matrice comportementale des nœuds](../mapping/node_behavior_matrix.json) détaillent le périmètre.

## Évolutions livrées (pur Rust, `#![forbid(unsafe_code)]`)

- **`crates/aether_nodes/src/wave86.rs`** : remplacement de 14 relais typés dans `catalog_extra.rs` par du calcul réel : `GeometryNodeGroup`/`CustomGroup` (évaluation récursive de `NodeTree` plafonnée à `MAX_GROUP_DEPTH = 8`), `GeometryNodeBake` (empreinte déterministe FNV-1a 64 bits stockée en attribut `FACE`), `GeometryNodeViewer` (bundle d’inspection structuré : effectifs, bornes, aire, attributs), `GeometryNodeWarning` (propagation `InvalidInput` sur `ERROR`), `GeometryNodeGetGeometryBundle` / `SetGeometryBundle` / `GetGeometryComponent`, `GeometryNodeObjectInfo` / `CollectionInfo` / `CameraInfo` / `BoneInfo` / `ImageInfo`, `GeometryNodeImportText` (UTF-8 borné ≤ 16 Mio) et `parallel_transport_frames` (repères de Bishop orthonormés).
- **`crates/aether_nodes/src/zones.rs`** : cache borné (`256` snapshots) dans `zones::Timeline` pour reprise O(1) lors d’un retour arrière, plus `invalidate_cache()` et `cached_frames()`.
- **`tools/audit_nodes.py`** → `mapping/node_behavior_matrix.json` : **`544` `real_compute`**, `10` `typed_relay`, `10` `context_dependent` (sur `564` nœuds).
- **`crates/aether_nodes/tests/wave86_nodes.rs`**, **`crates/aether_cli/examples/wave86.rs`**, **`tests/differential/verify_wave86.py`**.

## Tests différentiels Blender 5.2.2 LTS (`7 / 7 PASS — 0 FAIL`)

| Contrôle | Résultat | Erreur max |
|---|---|---:|
| `bezier_open_eval` | `9` points évalués | `0.0` |
| `nurbs_rational_order4` | `9` points De Boor rationnels | `1.061e-7` |
| `camera_info_fov_x` | `0.9500215` rad vs Blender `angle_x` | `5.243e-8` |
| `bone_info_length` | `5.0` vs Blender `bone.length` | `0.0` |
| `timeline_cache_seek` | `f6=[3,-1.5,6]`, `f3=[1.5,-0.75,3]`, `cached=7` | — |
| `bishop_frame_orthonormal` | orthonormalité tangente/normale/binormale | `1.776e-15` |
| `gp_multilayer_hold_merge` | `2` traits maintenus à l’image 5 | exact (`2`) |

## Limites connues

- Les 10 nœuds `typed_relay` et 10 `context_dependent` (`Gizmo*`, `Tool*`, `ViewportTransform`, références scène externes) requièrent un contexte applicatif complet.
- L’évaluation des nœuds `GeometryNodeGroup` imbriqués utilise un plafond explicite de profondeur `8`.

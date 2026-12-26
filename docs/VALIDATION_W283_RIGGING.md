# Validation — Vague 283 (`aether_rigging` — Contraintes monde Blender 5.2.2 LTS)

- Date : 2026-12-25
- Référence : **Blender 5.2.2 LTS** (`v5.2.2`, hash `d13f752e3b9c`, évaluation `evaluated_get(depsgraph).matrix_world`)
- Module Rust : [`constraints_w283.rs`](../crates/aether_rigging/src/constraints_w283.rs) (`#![forbid(unsafe_code)]`, 0 dépendance ajoutée, 0 avertissement)
- Pilote : [`w283_rig.rs`](../crates/aether_rigging/examples/w283_rig.rs)
- Vérificateur : [`verify_w283_rig.py`](../tests/differential/verify_w283_rig.py)
- Rapport : [`w283_rig_parity_report.json`](../mapping/w283_rig_parity_report.json)

## Résultats

- Cargo : `cargo test --offline --target-dir target/sub_io_rig -p aether_rigging --lib --quiet` → **`2/2 PASS, 0 avertissement`**.
- Différentiel Blender 5.2.2 LTS : **`12/12 PASS, 0 FAIL`**, `tol = 1e-5`, erreur max matrice 4×4 **`3.897e-7`**.

| Contrainte | Cas | `max_abs_error` | Statut |
|---|---|---:|---|
| `DAMPED_TRACK` | `TRACK_Y`, `influence=1.0` | `1.468e-7` | PASS |
| `DAMPED_TRACK` | `TRACK_NEGATIVE_Z`, `influence=0.6` | `2.231e-7` | PASS |
| `LOCKED_TRACK` | `TRACK_Y`, `LOCK_X` | `1.103e-7` | PASS |
| `LOCKED_TRACK` | `TRACK_NEGATIVE_Z`, `LOCK_Y` | `2.018e-7` | PASS |
| `STRETCH_TO` | `VOLUME_XZX`, `SWING_Y`, `influence=1.0` | `2.384e-7` | PASS |
| `STRETCH_TO` | `VOLUME_X`, `PLANE_X`, `bulge_min`/`bulge_max`/`bulge_smooth=0.5` | `9.131e-8` | PASS |
| `STRETCH_TO` | `NO_VOLUME`, `PLANE_Z`, `influence=0.75` | `2.175e-7` | PASS |
| `COPY_TRANSFORMS` | `REPLACE` | `5.505e-8` | PASS |
| `COPY_TRANSFORMS` | `BEFORE_FULL` | `2.643e-7` | PASS |
| `COPY_TRANSFORMS` | `AFTER_FULL` | `3.897e-7` | PASS |
| `CHILD_OF` | matrice complète + `inverse_matrix` | `3.500e-7` | PASS |
| `LIMIT_ROTATION` | XYZ, bornes min/max cycliques (`clamp_angle`) | `1.424e-7` | PASS |

## Limites honnêtes

- `COPY_TRANSFORMS` modes `BEFORE`/`AFTER` (aligned scale) et `BEFORE_SPLIT`/`AFTER_SPLIT` restent hors de `constraints_w283.rs`.
- `CHILD_OF` filtrage par canal individuel (`CHILDOF_LOCX`..`CHILDOF_SIZEZ`) et `LIMIT_ROTATION` ordres Euler non-XYZ restent hors de cette vague.
- Toutes les contraintes ici sont en espace monde (`WORLD`).

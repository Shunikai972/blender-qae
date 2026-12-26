# Validation — Vague 245 : `VectorTransform` (`WORLD ↔ CAMERA`) et `RadialTiling` fractionnaire arrondi

- **Référence Blender** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Matériel GPU** : AMD Radeon RX 6600 (`Vulkan`, `wgpu 24.0.5`)
- **Rapport JSON** : [`mapping/wave245_parity_report.json`](../mapping/wave245_parity_report.json)
- **Harnais** : [`crates/aether_render/examples/wave245_vtransform_rt_frac.rs`](../crates/aether_render/examples/wave245_vtransform_rt_frac.rs), [`tests/differential/verify_wave245.py`](../tests/differential/verify_wave245.py)

## Implémentations vérifiées

1. **`VectorTransform`** (`crates/aether_render/src/gpu/pathtrace/tree.rs` `VECTOR_TRANSFORM_WGSL`) :
   - Port exact de `svm_node_vector_transform` (`svm/vector_transform.h:15-120`) : `POINT`/`VECTOR`/`NORMAL` entre `WORLD`, `OBJECT` (pré-transformé) et `CAMERA` via `(p.cam_right, p.cam_up, p.cam_fwd)` (note : `cz = +p.cam_fwd.xyz`, convention raster Cycles `worldtocamera`).
2. **`RadialTiling` fractionnaire arrondi** (`tree.rs` `RADIAL_TILING_WGSL` `radial_tiling_irreg_circ`) :
   - Port intégral de `calculate_out_variables_irregular_circular` (`radial_tiling_shared.h:322-791`) : parties régulières droite/arrondie, parties irrégulières droite/arrondie interne/arrondie externe, `roundness = 0.4` et `1.0`. Couverture intégrale de `radial_tiling_shared.h`.

## Résultats (`14/14 PASS`)

| Cas | AETHER | Blender 5.2.2 LTS | `max_abs` | Tolérance | Statut |
|---|---|---|---:|---:|---|
| `vt_pt_w2c` | `[0.54, 0.72125, 4.53963]` | `[0.54, 0.72125, 4.53963]` | `6.45e-7` | `5e-4` | PASS |
| `vt_pt_c2w` | `[5.52132, -6.52843, 7.12132]` | `[5.52132, -6.52843, 7.12132]` | `8.20e-7` | `5e-4` | PASS |
| `vt_vec_w2c` | `[2.0, 0.35355, 1.06066]` | `[2.0, 0.35355, 1.06066]` | `5.86e-7` | `5e-4` | PASS |
| `vt_vec_c2w` | `[0.40971, -0.04627, 1.41421]` | `[0.40971, -0.04627, 1.41421]` | `5.38e-7` | `5e-4` | PASS |
| `vt_nrm_w2c` | `[0.6, 0.56568, 0.56568]` | `[0.6, 0.56569, 0.56569]` | `3.91e-7` | `5e-4` | PASS |
| `vt_nrm_c2w` | `[0.08485, -0.11314, 0.98995]` | `[0.08485, -0.11314, 0.98995]` | `1.09e-6` | `5e-4` | PASS |
| `rt_fr_reg_str_raw` | `[0.22654, -0.25255, 0.0]` | `[0.22654, -0.25255, 0.0]` | `6.62e-7` | `5e-4` | PASS |
| `rt_fr_reg_str_norm` | `[0.73341, 0.74745, 0.0]` | `[0.73341, 0.74745, 0.0]` | `1.02e-6` | `5e-4` | PASS |
| `rt_fr_reg_rnd_norm` | `[0.94936, 0.80222, 0.0]` | `[0.94936, 0.80221, 0.0]` | `1.14e-6` | `5e-4` | PASS |
| `rt_fr_irr_str_norm` | `[0.51093, 0.83728, 0.0]` | `[0.51093, 0.83728, 0.0]` | `6.38e-7` | `5e-4` | PASS |
| `rt_fr_irr_in_norm` | `[0.88325, 0.80646, 0.0]` | `[0.88325, 0.80646, 0.0]` | `6.86e-7` | `5e-4` | PASS |
| `rt_fr_irr_out_norm` | `[0.04403, 0.82329, 0.0]` | `[0.04403, 0.82329, 0.0]` | `8.05e-7` | `5e-4` | PASS |
| `rt_fr_irr_in_width` | `[0.22461, 0.22461, 0.22461]` | `[0.22461, 0.22461, 0.22461]` | `6.76e-7` | `5e-4` | PASS |
| `rt_fr_full_rnd` | `[0.51105, 0.83730, 0.0]` | `[0.51105, 0.83730, 0.0]` | `2.76e-7` | `5e-4` | PASS |

- Tests unitaires `cargo test --offline -p aether_render --all-features --lib --quiet` : **`36/36 PASS`**, `0` avertissement (`8.77s`).

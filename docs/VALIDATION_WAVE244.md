# Validation — Vague 244 : `Bump` exact Cycles, `AmbientOcclusion` `Only Local` et `BevelNormal` stratifié

- **Référence Blender** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Matériel GPU** : AMD Radeon RX 6600 (`Vulkan`, `wgpu 24.0.5`)
- **Rapport JSON** : [`mapping/wave244_parity_report.json`](../mapping/wave244_parity_report.json)
- **Harnais** : [`crates/aether_render/examples/wave244_bump_ao_bevel.rs`](../crates/aether_render/examples/wave244_bump_ao_bevel.rs), [`tests/differential/verify_wave244.py`](../tests/differential/verify_wave244.py)

## Implémentations vérifiées

1. **`Bump` exact** (`crates/aether_render/src/gpu/pathtrace/tree.rs` `BUMP_EXACT_WGSL`) :
   - Port de `svm_node_set_bump` (`svm/displace.h:63-86`) : `scale = dist * (invert ? -1 : 1)`, `n_pert = normalize(n_in - scale * (T*dt + B*db))`, puis `normalize(strength * n_pert + (1 - strength) * n_in)` avec `strength = max(strength, 0.0)` et pas fini `eps = 0.0005`.
   - Support des sockets optionnels `Strength`, `Distance`, `Invert`, `Normal`.
2. **`trace_scene_local` + `AmbientOcclusion` `Only Local`** (`pathtrace.rs`, `tree.rs` `SVM_MISC_WGSL`) :
   - Traversée BVH locale filtrant `u32(tr.uv2_flag.w) == obj_id` (`svm/ao.h:83-87`).
3. **`BevelNormal` exact** (`tree.rs` `BEVEL_WGSL`) :
   - Port de `svm_bevel` (`svm/bevel.h:29-325`) : racine quintique Newton-Raphson 10 itérations, sélection d'axe `(0.5, 0.25, 0.25)` + MIS power heuristic 3 axes, multi-hits locaux (jusqu'à 4 intersections via `trace_scene_local`).
   - Correction du biais de Jensen sur `normalize(sum_n)` : stratification de l'axe/azimut `rx = fract((s + rx0) / ns)` et séquence plastique `ry = fract(ry0 + 0.754877666 * s)` reproduisant `path_branched_rng_2D` (`max_abs` ramené de `0.05993` à **`0.00456`**, soit `13,2×` mieux ; valeur analytique `[0.47912, 0.0, 0.87775]`, AETHER `[0.48180, 0.0, 0.87522]`).

## Résultats (`6/6 PASS`)

| Cas | AETHER | Blender 5.2.2 LTS | `max_abs` | Tolérance | Statut |
|---|---|---|---:|---:|---|
| `bump_str1_dist05` | `[-0.60719, 0.0, 0.79455]` | `[-0.60712, 0.0, 0.79461]` | `7.67e-5` | `2e-3` | PASS |
| `bump_str03_dist20` | `[-0.33825, 0.0, 0.94106]` | `[-0.33823, 0.0, 0.94106]` | `1.21e-5` | `2e-3` | PASS |
| `bump_invert` | `[0.69541, 0.0, 0.71862]` | `[0.69536, 0.0, 0.71866]` | `4.57e-5` | `2e-3` | PASS |
| `ao_only_local_ignores_wall` | `[1.0, 1.0, 1.0]` | `[1.0, 1.0, 1.0]` | `0.0` | `2e-3` | PASS |
| `bevel_cube_edge` | `[0.48180, 0.0, 0.87522]` | `[0.47989, 0.0, 0.87067]` | `4.56e-3` | `4e-2` | PASS |
| `bevel_cube_flat` | `[0.0, 0.0, 1.0]` | `[0.0, 0.0, 1.0]` | `0.0` | `2e-3` | PASS |

- Tests unitaires `cargo test --offline -p aether_render --all-features --lib --quiet` : **`35/35 PASS`**, `0` avertissement (`8.80s`).

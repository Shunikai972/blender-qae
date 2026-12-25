# AETHER · Validation de la vague 130

## Extraction HDR linéaire et guides OIDN depuis le path tracer Vulkan

- **Référence Blender** : Blender `5.2.2 LTS`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c` (hash `d13f752e3b9c`).
- **GPU** : AMD Radeon RX 6600 (`wgpu 24.0.5`, Vulkan).
- **Débruiteur** : `target/oidn/aether-oidn.exe` (CPU, `numThreads=4`, protocole HDR linéaire + guides).
- **Rapport JSON** : [mapping/wave130_parity_report.json](../mapping/wave130_parity_report.json).
- **Tests** : `cargo test -p aether_render --all-features --quiet` → **`11/11 PASS`**, `python tests/differential/verify_wave130.py` → **`5/5 PASS`**.

## Modifications réalisées

- `crates/aether_render/src/gpu/pathtrace.rs` :
  - Ajout du mode `tex_dims.z = 1u` dans `PATHTRACE_WGSL` désactivant ACES et l'écrêtage à `1.0` (protection `NaN`/négatif uniquement), avec buffer `@group(0) @binding(6) out_guides`.
  - Extraction sur premier impact non transparent/non volumique (`surface.kind != 2u` et hors `12..=14`) de l'albédo `[0, 1]` et de la normale monde `[-1, 1]` ; zéro pour le ciel et `Holdout`.
  - Struct publique `GpuPathTraceHdrOutput` (`color`, `alpha`, `albedo`, `normal`), méthode `denoise_with_oidn(helper, use_albedo, use_normal)` (conservation stricte de `alpha` et des luminances `> 1.0`, validation stricte des dimensions/longueurs et refus de `normal` sans `albedo` ou exécutable absent) et `to_rgba8(use_aces)`.
  - Entrées publiques `render_gpu_pathtrace_hdr`, `render_gpu_pathtrace_materials_hdr` et `render_gpu_shader_trees_hdr` (réexportée depuis `tree.rs`).
- `crates/aether_render/examples/wave130_oidn.rs` et `tests/differential/verify_wave130.py` :
  - Scène A (frontière matériau rouge/bleu + cube gris surélevé, rupture de normale), Scène B (émetteur HDR intensité `8.0`, mur diffus gris, découpe `Holdout` `alpha = 0`), plus 6 cas négatifs.

## Mesures (`128 × 96`, `hdr_planes_bytes = 491 520` o soit `40` o/px)

| Contrôle | Statut | Mesures |
| --- | --- | --- |
| `scene_a_oidn_reduces_mse_vs_aether_ref` | PASS | Rendu GPU `167.47 ms` ; MSE vs réf AETHER 64 SPP : brut `0.00304437` → OIDN `none` `0.00043002` (`37.04 ms`), `albedo` `0.00044966` (`35.08 ms`), `albedo+normal` `0.00052701` (`36.12 ms`) ; `alpha_preserved = true` |
| `scene_a_border_sharpness_and_cycles_chroma` | PASS | MSE vs Cycles 64 SPP : brut `0.03188` → `none` `0.02926`, `albedo` `0.02905`, `albedo+normal` `0.02936` ; gradient frontière `1.4488 → 1.4920` ; erreur chroma rouge `0.06677`, bleu `0.03328` |
| `scene_b_hdr_intensity_gt1_preserved` | PASS | Rendu GPU `71.47 ms` ; pic Cycles `8.0`, brut AETHER `8.0`, OIDN `albedo+normal` `8.0858` (pics globaux modes `8.944`–`9.523`, aucune saturation à `1.0`) |
| `scene_b_alpha_holdout_preserved_vs_cycles` | PASS | `holdout_min = 0.0`, `solid_max = 1.0`, `alpha_preserved = true` ; `interior_exterior_mismatch_px = 0`, 64 SPP vs Cycles 64 SPP : `8` px de bordure `> 0.12`, erreur max `0.1719` |
| `negative_cases_missing_helper_and_bad_planes` | PASS | `6/6` rejets (`missing_helper`, `normal_without_albedo`, `mismatch_dims`, `mismatch_alpha`, `mismatch_albedo`, `mismatch_normal`) |

## Régressions rejouées après modification

- `verify_wave117.py` : **`4/4 PASS`** (`error = 0.07616`, inchangé).
- `verify_wave123.py` : **`4/4 PASS`** (`0.0608`, `0.0658`, `0.0918`, `0.0103`, inchangés).
- `verify_wave127.py` : **`3/3 PASS`** (`error = 0.0009804`, inchangé).

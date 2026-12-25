# AETHER · Validation de la vague 137

## Portage exact des nœuds SVM Cycles 5.2.2 LTS (`12/12 PASS` en `.exr` float32 sans perte)

- **Sources amont portées** :
  - `rgb_to_hsv`, `hsv_to_rgb`, `apply_hsv` (`upstream/blender/intern/cycles/util/color.h:79-183`, `svm/hsv.h:14-45`)
  - `fresnel_dielectric_cos` (`closure/bsdf_util.h:111-124`) & `layer_weight_facing` (`svm/fresnel.h:50-59`)
  - `cie_entry` (81 entrées CIE 1931 5 nm en `switch`, compatible AMD Vulkan sans tableau pile) + matrice XYZ→Linear Rec.709 D65 exacte `config.ocio:529`
  - `blackbody` (7 bandes `blackbody_table_{r,g,b}` de `kernel/tables.h:11-39`, `svm/math_util.h:211-243`)
- **Fichiers** : `crates/aether_render/src/gpu/pathtrace/procedural.wgsl`, `tree.rs`, `examples/wave137_shaders.rs`, `tests/differential/verify_wave137.py`, `mapping/wave137_parity_report.json`.
- **Correctif pilote AMD Vulkan** : conversion des tables locales `array<vec3f, 81>` en `switch` pour éviter le crash `STATUS_ACCESS_VIOLATION` dans le compilateur SPIR-V (`aether_render --all-features --lib` **`13/13 PASS`**).

## Résultats différentiels (`mapping/wave137_parity_report.json` — `12/12 PASS`)

| Cas | Erreur max vs Cycles `.exr` f32 | Tolérance | Statut |
|---|---:|---:|---|
| `cycles_exact_bb_2500` | `5.26e-8` | `1e-4` | PASS |
| `cycles_exact_bb_6500` | `2.54e-8` | `1e-4` | PASS |
| `cycles_exact_wl_550` | `2.08e-7` | `1e-4` | PASS |
| `cycles_exact_wl_620` | `5.00e-8` | `1e-4` | PASS |
| `cycles_exact_hsv` | `4.70e-9` | `1e-4` | PASS |
| `cycles_exact_mix` | `3.31e-8` | `1e-4` | PASS |
| `cycles_exact_ramp` | `4.29e-8` | `1e-4` | PASS |
| `cycles_exact_sep` | `2.38e-8` | `1e-4` | PASS |
| `cycles_exact_comb` | `2.38e-8` | `1e-4` | PASS |
| `cycles_exact_fresnel` | `5.77e-7` | `1e-4` | PASS |
| `cycles_exact_layer_weight` | `9.64e-4` | `2e-3` | PASS |
| `extended_bsdf_8_closures_finite_non_negative` | 8 closures finies ≥ 0 | strict | PASS |

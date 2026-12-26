# Validation — Vague 237 : Correctifs SVM Cycles (`Invert`, `Gamma`, `BrightContrast`, `LightFalloff`, `Blackbody`, `Wavelength`, `HueSaturation`)

- **Date** : 2026-12-25
- **Moteur de référence** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`), Cycles CPU, `samples=1`, `use_adaptive_sampling=False`, `view_transform='Raw'`, `OPEN_EXR 32-bit`.
- **Rapport JSON** : [wave237_parity_report.json](../mapping/wave237_parity_report.json)
- **Test différentiel** : [verify_wave237.py](../tests/differential/verify_wave237.py)
- **Exemple Rust** : [wave237_svm_misc.rs](../crates/aether_render/examples/wave237_svm_misc.rs)
- **Fichiers modifiés** :
  - [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) (`SVM_MISC_WGSL` : `svm_gamma_c` + `svm_light_falloff`, support socket optionnel `"Fac"` sur `Invert`, `"Gamma"` sur `Gamma`, `"Bright"`/`"Contrast"` sur `BrightContrast`, `"Strength"`/`"Smooth"`/`"Ray Length"`/`"Falloff Type"` sur `LightFalloff`)
  - [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) (garde à la demande `extra_sm`)

## Correctifs de parité
- `Invert` (`svm/invert.h:12-29`) : `mix(c, 1 - c, fac)` au lieu de `1 - c` fixe.
- `Gamma` (`svm/math_util.h:245-262`) : retourne `vec3f(1.0)` si `gamma == 0.0`, et préserve les canaux négatifs (`if c.x > 0.0 { pow(c.x, g) }`) au lieu d'écraser à `0.0`.
- `BrightContrast` (`svm/color_util.h:369-381`) : `max(0, (1 + c) * col + b - 0.5 * c)` avec sockets dynamiques optionnels.
- `LightFalloff` (`svm/light_path.h:110-139`) : modes `QUADRATIC`/`LINEAR`/`CONSTANT` + facteur `sq / (smooth + sq)` (vérifiés analytiquement contre la formule exacte de `light_path.h`).

## Résultats

- **Unit tests** : `cargo test --offline -p aether_render --all-features --lib --quiet` → **`35/35 PASS`** (`11.66s`, `0` warning).
- **Parité différentielle** : **`12/12 PASS`** (`tol = 5e-4`, erreur maximale observée : **`6.36e-6`**).

| Cas | AETHER (RGB) | Référence (RGB) | `max_abs` | Statut |
|---|---|---|---:|:---:|
| `invert_fac` | `[0.41, 0.56, 0.62]` | `[0.41, 0.56, 0.62]` | `2.62e-8` | PASS |
| `gamma_pos` | `[0.02899, 0.21764, 0.61207]` | `[0.02899, 0.21764, 0.61207]` | `3.87e-7` | PASS |
| `gamma_zero` | `[1.0, 1.0, 1.0]` | `[1.0, 1.0, 1.0]` | `0.0` | PASS |
| `gamma_neg` | `[-0.3, 0.25, 0.0]` | `[-0.3, 0.25, 0.0]` | `1.19e-8` | PASS |
| `bc_pos` | `[0.3, 0.72, 1.14]` | `[0.3, 0.72, 1.14]` | `1.95e-7` | PASS |
| `bc_neg` | `[0.225, 0.435, 0.645]` | `[0.225, 0.435, 0.645]` | `4.05e-8` | PASS |
| `falloff_quad` *(analytique `light_path.h`)* | `[8.18182, 8.18182, 8.18182]` | `[8.18182, 8.18182, 8.18182]` | `8.18e-7` | PASS |
| `falloff_lin` *(analytique `light_path.h`)* | `[24.54546, 24.54546, 24.54546]` | `[24.54545, 24.54545, 24.54545]` | `1.45e-6` | PASS |
| `falloff_const` *(analytique `light_path.h`)* | `[73.63637, 73.63637, 73.63637]` | `[73.63636, 73.63636, 73.63636]` | `6.36e-6` | PASS |
| `blackbody_6500k` | `[1.04255, 0.98405, 1.03527]` | `[1.04255, 0.98405, 1.03527]` | `1.61e-7` | PASS |
| `wavelength_470nm` | `[0.0, 0.01382, 0.53701]` | `[0.0, 0.01382, 0.53701]` | `1.06e-7` | PASS |
| `hsv_shift` | `[0.17, 0.68, 0.425]` | `[0.17, 0.68, 0.425]` | `5.50e-7` | PASS |

## Note de transparence
- Les 9 cas `invert_fac`, `gamma_*`, `bc_*`, `blackbody_6500k`, `wavelength_470nm` et `hsv_shift` sont vérifiés directement par rendu OpenEXR 32 bits contre Blender 5.2.2 LTS Cycles.
- Les 3 cas `falloff_*` sont vérifiés contre la formule exacte `upstream/blender/intern/cycles/kernel/svm/light_path.h:110-139` (la liaison géométrique `sd->ray_length` vers un nœud `Light` dédié reste hors périmètre d'un plan émetteur caméra ortho).

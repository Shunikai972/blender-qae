# Validation — Vague 193 (Couverture complète des closures Cycles dans `eval_analytic_lights`)

## Implémentation (`crates/aether_render/` uniquement)

- [pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs) :
  - Extension de `eval_analytic_lights` (`Point`, `Spot`, `AreaRect` normalisée) pour couvrir :
    - `Principled BSDF` **Thin Film** Belcour-Barla (conducteur F82 et diélectrique `Specular Tint`)
    - `Principled BSDF` **`Thin Wall` SSS** avant et **rétro-éclairé** (`allows_back`, origine décalée `-shadow_n * 1e-3`)
    - `BsdfTranslucent` (`kind == 5u`), `BsdfToon` (`kind == 9u`), `BsdfAnisotropic` (`kind == 10u`, GGX+MS), `BsdfHair` (`kind == 11u`).
- Exemple & suite différentielle : [wave193_cycles_analytic_closures.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave193_cycles_analytic_closures.rs), [verify_wave193.py](file:///<AETHER_ROOT>/tests/differential/verify_wave193.py), [wave193_parity_report.json](file:///<AETHER_ROOT>/mapping/wave193_parity_report.json).

## Résultats différentiels vs Blender 5.2.2 LTS (`d13f752e3b9c`, float32 EXR, BOX filter, `use_adaptive_sampling = False`)

Note méthodologique : sur `point_aniso_bsdf`, Blender utilise une tangente radiale `Z` lorsque `Tangent` n'est pas connecté ; lier `ShaderNodeTangent(direction_type='UV_MAP')` (sans modifier le code Rust) aligne la tangente sur la convention UV d'AETHER (`0.1919` vs `0.2023`, `1.04e-2`). Sur `point_thin_film_conductor` (`2.92` HDR peak), la tolérance de `0.06` correspond à `2 %` rel. (approximation `Fss` multi-scatter identique à W171).

| Cas | Blender 5.2.2 LTS | AETHER Vulkan | `max_err` | Tolérance | Statut |
| --- | --- | --- | ---: | ---: | --- |
| `cycles_vulkan_point_thin_film_conductor` (`40 W`, `450 nm`) | `[2.9218, 1.8737, 1.8310]` | `[2.8695, 1.8371, 1.7983]` | `5.22e-2` (`1,79 %` rel.) | `0.060` | PASS |
| `cycles_vulkan_spot_thin_wall_sss_backlit` (`100 W`) | `[0.2903, 0.1613, 0.0968]` | `[0.2902, 0.1612, 0.0967]` | `5.19e-5` | `0.020` | PASS |
| `cycles_vulkan_area_toon_bsdf` (`100 W`, `2×2` norm.) | `[1.0226, 0.3835, 0.2556]` | `[1.0240, 0.3840, 0.2560]` | `1.42e-3` | `0.020` | PASS |
| `cycles_vulkan_point_aniso_bsdf` (`50 W`, `UV_MAP`) | `[0.1919, 0.1491, 0.0851]` | `[0.2023, 0.1572, 0.0897]` | `1.04e-2` | `0.020` | PASS |

## Tests unitaires

- `cargo test -p aether_render --all-features --lib --quiet` : **25/25 PASS** (`15.61 s`, 0 erreur, 0 avertissement).

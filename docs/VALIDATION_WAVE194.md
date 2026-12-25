# Validation — Vague 194 (Compensation d'énergie Multi-GGX exacte sur verre rugueux via `shader.tables` Apache-2.0)

## Implémentation (`crates/aether_render/` uniquement)

- [cycles_tables.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace/cycles_tables.rs) : ajout des 4 tables exactes Apache-2.0 extraites de `upstream/blender/intern/cycles/scene/shader.tables` (`table_ggx_glass_E[4096]`, `table_ggx_glass_Eavg[256]`, `table_ggx_glass_inv_E[4096]`, `table_ggx_glass_inv_Eavg[256]`, total `15 904` floats).
- [pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs) :
  - Ajout de `cycles_lut_3d` (`kernel/util/lookup_table.h:49-72`) et `ggx_glass_energy_comp` (`kernel/closure/bsdf_microfacet.h:448-484`).
  - Câblage sur `BsdfGlass` (`kind == 3u`), `Principled BSDF` Transmission volumique (`fss = sqrt(base_color)`), et `Principled BSDF Thin Wall` rugueux (`ggx_multiscatter_boost`).
- Exemple & suite différentielle : [wave194_cycles_multiggx_glass.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave194_cycles_multiggx_glass.rs), [verify_wave194.py](file:///<AETHER_ROOT>/tests/differential/verify_wave194.py), [wave194_parity_report.json](file:///<AETHER_ROOT>/mapping/wave194_parity_report.json).

## Résultats différentiels vs Blender 5.2.2 LTS (`d13f752e3b9c`, float32 EXR, BOX filter, `use_adaptive_sampling = False`, 2048 SPP)

| Cas | Blender 5.2.2 LTS | AETHER Vulkan | `max_err` | Tolérance | Statut |
| --- | --- | --- | ---: | ---: | --- |
| `cycles_vulkan_frosted_principled_07` (`r = 0.7`) | `[0.5275, 0.6171, 0.9366]` | `[0.5114, 0.5982, 0.9082]` | `2.84e-2` (`3,0 %` rel.) | `0.030` | PASS |
| `cycles_vulkan_frosted_bsdf_glass_075` (`r = 0.75`) | `[0.2477, 0.5704, 0.5671]` | `[0.2404, 0.5534, 0.5503]` | `1.70e-2` (`3,0 %` rel.) | `0.030` | PASS |
| `cycles_vulkan_frosted_thin_wall_07` (`r = 0.7`) | `[0.5110, 0.6759, 0.9509]` | `[0.5152, 0.6815, 0.9588]` | `7.91e-3` (`0,83 %` rel.) | `0.030` | PASS |

## Tests unitaires et régressions

- `cargo test -p aether_render --all-features --lib --quiet` : **25/25 PASS** (`14.45 s`, 0 erreur, 0 avertissement).
- Régression `verify_wave186.py` : **4/4 PASS**.
- Régression `verify_wave188.py` : **4/4 PASS** (`thin_glass_rough` amélioré `3.46e-3 → 1.25e-3`).

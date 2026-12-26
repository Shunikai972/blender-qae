# Validation — Vague 249 : Rectangles sphériques Urena 2013 et `AreaRectSpread` (grille soft-box Cycles)

- **Référence Blender** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Matériel GPU** : AMD Radeon RX 6600 (`Vulkan`, `wgpu 24.0.5`)
- **Rapport JSON** : [`mapping/wave249_parity_report.json`](../mapping/wave249_parity_report.json)
- **Harnais** : [`crates/aether_render/examples/wave249_area_spread_urena.rs`](../crates/aether_render/examples/wave249_area_spread_urena.rs), [`tests/differential/verify_wave249.py`](../tests/differential/verify_wave249.py)

## Implémentations vérifiées (`crates/aether_render/src/gpu/pathtrace.rs`)

- **Échantillonnage en angle solide par rectangles sphériques (Urena 2013)** (`light/area.h:19-102`) pour `AreaRect` (`kind == 2u`) et `AreaRectSpread` (`kind == 7u`) dans `eval_analytic_lights` (avec repli planaire exact si `solid_a < 1e-5` ou rasant `min_nz2 > 0.99999`).
- **`GpuLight::AreaRectSpread { pos, axis_u, axis_v, size_x, size_y, color, energy, spread_rad }`** (`kind == 7u`) : atténuation par grille `max((tan_half_spread - tan_a) * normalize_spread, 0.0)` et développement de Taylor d'ordre 3 pour petits angles (`scene/light.cpp:258-268`), surface et volume. Les longueurs `size_x`/`size_y` sont encodées dans la norme des axes `axis_u`/`axis_v` (zéro octet supplémentaire dans `EmTri`).

## Résultats (`5/5 PASS`)

| Cas | AETHER | Blender 5.2.2 LTS | `max_rel` | Tolérance | Statut |
|---|---|---|---:|---:|---|
| `urena_close_rect_16spp` | `[1.31874, 1.18687, 1.05500]` | `[1.31265, 1.18139, 1.05012]` | `0.464%` | `3.0%` | PASS |
| `area_spread40_center` | `[14.03952, 13.33755, 12.63557]` | `[14.05372, 13.35103, 12.64834]` | `0.101%` | `3.0%` | PASS |
| `area_spread60_offaxis` | `[3.83243, 4.31148, 4.79053]` | `[3.82634, 4.30464, 4.78293]` | `0.159%` | `3.0%` | PASS |
| `area_spread180_full` | `[1.23850, 1.37611, 1.16969]` | `[1.23852, 1.37613, 1.16971]` | `0.002%` | `3.0%` | PASS |
| `area_spread50_volume` | `[1.98132, 1.38693, 0.79253]` | `[1.97775, 1.38442, 0.79110]` | `0.181%` | `3.0%` | PASS |

- Tests unitaires `cargo test --offline -p aether_render --all-features --lib --quiet` : **`36/36 PASS`**, `0` avertissement (`21.57s`).

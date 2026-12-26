# Validation — Vague 241 : `RadialTiling` chanfreiné/fractionnaire et `Wireframe` métrique exact

- **Référence Blender** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Matériel GPU** : AMD Radeon RX 6600 (`Vulkan`, `wgpu 24.0.5`)
- **Rapport JSON** : [`mapping/wave241_parity_report.json`](../mapping/wave241_parity_report.json)
- **Harnais** : [`crates/aether_render/examples/wave241_radial_wire.rs`](../crates/aether_render/examples/wave241_radial_wire.rs), [`tests/differential/verify_wave241.py`](../tests/differential/verify_wave241.py)

## Implémentations vérifiées

1. **`RadialTiling`** (`crates/aether_render/src/gpu/pathtrace/tree.rs` `RADIAL_TILING_WGSL`) :
   - Branches régulières chanfreinées (`0 < roundness < 1`, parties arrondie et droite, normalisation `mix(nb_bis, nb_co, ...)` per `radial_tiling_shared.h:866-987`).
   - Branches fractionnaires (`fract(sides) != 0`, `roundness = 0`, segments réguliers et dernier segment irrégulier per `radial_tiling_shared.h:990-1064`).
2. **`Wireframe`** (`crates/aether_render/src/gpu/pathtrace.rs`, `tree.rs`) :
   - Remplacement de la coordonnée barycentrique par la vraie distance euclidienne métrique `edge_m` aux 3 arêtes du triangle (`svm/wireframe.h:65-78`) et comparaison exacte avec la demi-largeur `0.5 * size`.

## Résultats (`15/15 PASS`)

| Cas | AETHER | Blender 5.2.2 LTS | `max_abs` | Tolérance | Statut |
|---|---|---|---:|---:|---|
| `rt_bev_round_raw` | `[-0.38899, -0.16752, 0.0]` | `[-0.38899, -0.16752, 0.0]` | `1.56e-7` | `5e-4` | PASS |
| `rt_bev_round_norm` | `[0.08927, 0.83248, 0.0]` | `[0.08927, 0.83248, 0.0]` | `1.61e-7` | `5e-4` | PASS |
| `rt_bev_str_raw` | `[0.03971, -0.16878, 0.0]` | `[0.03971, -0.16878, 0.0]` | `9.54e-8` | `5e-4` | PASS |
| `rt_bev_str_norm` | `[0.54239, 0.83122, 0.0]` | `[0.54239, 0.83122, 0.0]` | `2.34e-7` | `5e-4` | PASS |
| `rt_bev_width` | `[0.53654, 0.53654, 0.53654]` | `[0.53654, 0.53654, 0.53654]` | `3.99e-8` | `5e-4` | PASS |
| `rt_frac_reg_raw` | `[0.22654, -0.25255, 0.0]` | `[0.22654, -0.25255, 0.0]` | `2.26e-7` | `5e-4` | PASS |
| `rt_frac_reg_norm` | `[0.73041, 0.74745, 0.0]` | `[0.73041, 0.74745, 0.0]` | `9.84e-8` | `5e-4` | PASS |
| `rt_frac_irr_raw` | `[0.02102, -0.16668, 0.0]` | `[0.02102, -0.16668, 0.0]` | `3.28e-7` | `5e-4` | PASS |
| `rt_frac_irr_norm` | `[0.55321, 0.83332, 0.0]` | `[0.55321, 0.83332, 0.0]` | `9.67e-7` | `5e-4` | PASS |
| `rt_frac_irr_id` | `[5.0, 5.0, 5.0]` | `[5.0, 5.0, 5.0]` | `0.0` | `5e-4` | PASS |
| `rt_frac_irr_width` | `[0.23700, 0.23700, 0.23700]` | `[0.23700, 0.23700, 0.23700]` | `2.48e-7` | `5e-4` | PASS |
| `rt_frac_irr_rot` | `[6.05048, 6.05048, 6.05048]` | `[6.05047, 6.05047, 6.05047]` | `3.56e-7` | `5e-4` | PASS |
| `wire_edge_hit` | `[1.0, 1.0, 1.0]` | `[1.0, 1.0, 1.0]` | `0.0` | `5e-4` | PASS |
| `wire_edge_near_miss` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | `0.0` | `5e-4` | PASS |
| `wire_center_miss` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | `0.0` | `5e-4` | PASS |

- Note : les branches fractionnaires arrondies (`roundness > 0` avec `fract(sides) != 0`) et l'option `use_pixel_size = true` de `Wireframe` restent hors périmètre de cette vague.

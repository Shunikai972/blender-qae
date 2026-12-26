# Validation — Vague 247 : Intégration héro simultanée (7 modules W239–W246 en un seul pipeline Vulkan)

- **Référence Blender** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Matériel GPU** : AMD Radeon RX 6600 (`Vulkan`, `wgpu 24.0.5`)
- **Rapport JSON** : [`mapping/wave247_parity_report.json`](../mapping/wave247_parity_report.json)
- **Harnais** : [`crates/aether_render/examples/wave247_cycles_hero_suite.rs`](../crates/aether_render/examples/wave247_cycles_hero_suite.rs), [`tests/differential/verify_wave247.py`](../tests/differential/verify_wave247.py)

## Architecture validée

Compilation et exécution **simultanées** dans un **unique compute shader WGSL AMDVLK** (zéro OOM, zéro collision de noms, zéro binding supplémentaire) de :
- `RadialTiling` fractionnaire arrondi (`sides=5.4, roundness=0.4`) éclairé par `Nishita MS` guidé solaire
- `Bump` exact Cycles (`svm/displace.h:63-86`, `Strength=0.3, Distance=2.0, Invert=1`) éclairé par `Nishita MS` guidé solaire
- `BevelNormal` stratifié (`svm/bevel.h:29-325`, `radius=0.3, samples=16`) sur arête de cube via `trace_scene_local` (ignore les 5 objets voisins)
- `NormalMap` (`TANGENT`, `Strength=1.2`)
- `VectorTransform` (`WORLD → CAMERA`, `POINT`)
- `TexIes` LM-63 bicubique (`@binding(5) tex_rgba`, zéro extra binding)

## Résultats (`6/6 PASS`)

| Panneau | AETHER | Blender 5.2.2 LTS | `max_abs` | `max_rel` | Statut |
|---|---|---|---:|---:|---|
| `hero_radial_nishita_lit` | `[11.84159, 11.49533, 0.0]` | `[11.96185, 11.65404, 0.0]` | `0.15871` | `1.362%` | PASS |
| `hero_bump_nishita_lit` | `[9.07235, 9.45456, 10.26304]` | `[8.98972, 9.41570, 10.34314]` | `0.08263` | `0.919%` | PASS |
| `hero_bevel_cube_edge` | `[0.48565, 0.0, 0.87291]` | `[0.47977, 0.0, 0.87073]` | `0.00588` | `1.225%` | PASS |
| `hero_normal_map_tangent` | `[-0.49226, 0.49226, 0.71788]` | `[-0.49226, 0.49226, 0.71788]` | `2.33e-7` | `0.000%` | PASS |
| `hero_vector_transform_cam` | `[-15.0, -0.5, 3.0]` | `[-15.0, -0.5, 3.0]` | `0.0` | `0.000%` | PASS |
| `hero_ies_emitter` | `[6.72375, 6.72375, 6.72375]` | `[6.72374, 6.72374, 6.72374]` | `3.31e-6` | `0.000%` | PASS |

- **Débit RX 6600 (`768×432, 8 SPP`, 6 shaders + `BevelNormal 16` + `Nishita MS` guidé solaire)** : **`1470.09 ms` (`1.81 M samples/s`)**.

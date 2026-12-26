# Validation — Vague 248 : Éclairages analytiques complets (`PointSphere`, `SpotSphere`, `AreaDisk`, `AreaEllipse`)

- **Référence Blender** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Matériel GPU** : AMD Radeon RX 6600 (`Vulkan`, `wgpu 24.0.5`)
- **Rapport JSON** : [`mapping/wave248_parity_report.json`](../mapping/wave248_parity_report.json)
- **Harnais** : [`crates/aether_render/examples/wave248_lights_full.rs`](../crates/aether_render/examples/wave248_lights_full.rs), [`tests/differential/verify_wave248.py`](../tests/differential/verify_wave248.py)

## Implémentations vérifiées (`crates/aether_render/src/gpu/pathtrace.rs`)

- **`GpuLight::PointSphere { pos, color, energy, radius }`** (`kind == 4u`) : échantillonnage uniforme de cône en angle solide (`kernel/light/point.h:34-63`), facteur `omc / (2π * r²)` exact (surface et volume).
- **`GpuLight::SpotSphere { pos, dir, color, energy, spot_size, spot_blend, radius }`** (`kind == 6u`) : cône sphérique doux combiné à l'atténuation `spot_blend`, sans octet supplémentaire dans `EmTri`.
- **`GpuLight::AreaDisk { pos, axis_u, axis_v, size_x, size_y, color, energy }`** (`kind == 5u`) : échantillonnage uniforme disque (`size_x == size_y`) et ellipse (`size_x != size_y`), normalisation `normalize = true` (`energy * cos_em / (π * d²)`).

## Résultats (`5/5 PASS`)

| Cas | AETHER | Blender 5.2.2 LTS | `max_rel` | Tolérance | Statut |
|---|---|---|---:|---:|---|
| `point_sphere_lit` | `[0.64831, 0.58348, 0.51865]` | `[0.64840, 0.58356, 0.51872]` | `0.014%` | `3.0%` | PASS |
| `point_sphere_penumbra` | `[0.17236, 0.17236, 0.17236]` | `[0.17252, 0.17252, 0.17252]` | `0.091%` | `3.0%` | PASS |
| `spot_sphere_penumbra` | `[0.15407, 0.17119, 0.14551]` | `[0.15398, 0.17109, 0.14542]` | `0.059%` | `3.0%` | PASS |
| `area_disk_lit` | `[1.76371, 1.49915, 1.23459]` | `[1.76452, 1.49984, 1.23516]` | `0.046%` | `3.0%` | PASS |
| `area_ellipse_lit` | `[1.30691, 1.47027, 1.63364]` | `[1.30848, 1.47204, 1.63560]` | `0.120%` | `3.0%` | PASS |

- Tests unitaires `cargo test --offline -p aether_render --all-features --lib --quiet` : **`36/36 PASS`**, `0` avertissement (`20.88s`).
- Couverture complète des primitives lumineuses analytiques Cycles : `Point`, `PointSphere`, `Spot`, `SpotSphere`, `AreaRect`, `AreaDisk`, `AreaEllipse`, `Sun` (dur/doux/volumique).

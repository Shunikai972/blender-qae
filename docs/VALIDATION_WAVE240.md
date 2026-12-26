# Validation — Vague 240 : `NormalMap` multi-espaces, `RadialTiling` et `AmbientOcclusion` multi-échantillons

- **Référence Blender** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Matériel GPU** : AMD Radeon RX 6600 (`Vulkan`, `wgpu 24.0.5`)
- **Rapport JSON** : [`mapping/wave240_parity_report.json`](../mapping/wave240_parity_report.json)
- **Harnais** : [`crates/aether_render/examples/wave240_normal_ao_radial.rs`](../crates/aether_render/examples/wave240_normal_ao_radial.rs), [`tests/differential/verify_wave240.py`](../tests/differential/verify_wave240.py)

## Implémentations vérifiées

1. **`NormalMap`** (`crates/aether_render/src/gpu/pathtrace/procedural.wgsl`, `tree.rs` `NORMAL_MAP_EXT_WGSL`) :
   - Correction de `apply_normal_map` pour `strength` non borné sur `x, y` et mix borné sur `z` (`svm/tex_coord.h:287-289`).
   - Support complet `TANGENT`, `OBJECT`, `WORLD`, `BLENDER_OBJECT`, `BLENDER_WORLD` et `Invert Green`.
   - Fix du harnais : attache d'une couche `UVMap` (`[(0,0),(1,0),(1,1),(0,1)]`) alignée sur `(+X, +Y, +Z)` pour le repère tangent Cycles.
2. **`RadialTiling`** (`tree.rs` `RADIAL_TILING_WGSL`) :
   - Port des post-traitements exacts de `radial_tiling_shared.h:1082-1094` (`(0,0) -> rp = 0`, normalisation `0.5*rp + 0.5`, décalage brut `l_out - 1.0`).
   - Validation de `Segment ID`, `Segment Coordinates` (`roundness = 0/1`, brut/normalisé), `Segment Width` et `Segment Rotation`.
3. **`AmbientOcclusion`** (`tree.rs` `SVM_MISC_WGSL` `ambient_ms`) :
   - Multi-échantillons `Samples` et drapeau `Inside`.
   - Note Blender 5.2.2 LTS : dans `svm/ao.h:73`, Cycles lance les rayons AO avec `tmin = 0.0`, provoquant une auto-intersection sur la couture diagonale exacte `(4, 4)` de `primitive_plane_add` à `SPP=1` (`center=0.0, avg=0.875` à `SPP=1`, `0.75/0.9375/0.96875` à `SPP=4/16/32`). La sonde `ao_unoccluded` décale donc la caméra à `(0.25, -0.25, 5.0)` hors couture pour vérifier la vraie valeur `AO = 1.0`.

## Résultats (`13/13 PASS`)

| Cas | AETHER | Blender 5.2.2 LTS | `max_abs` | Tolérance | Statut |
|---|---|---|---:|---:|---|
| `nm_tangent_str08` | `[-0.36177, 0.36177, 0.85921]` | `[-0.36177, 0.36177, 0.85921]` | `2.16e-7` | `5e-4` | PASS |
| `nm_tangent_str18` | `[-0.58270, 0.58270, 0.56651]` | `[-0.58270, 0.58270, 0.56651]` | `1.27e-7` | `5e-4` | PASS |
| `nm_world_str07` | `[-0.42362, 0.21181, 0.88073]` | `[-0.42362, 0.21181, 0.88073]` | `3.34e-8` | `5e-4` | PASS |
| `nm_blender_world` | `[-0.38411, -0.51215, -0.76822]` | `[-0.38411, -0.51215, -0.76822]` | `8.62e-8` | `5e-4` | PASS |
| `rt_seg_id` | `[1.0, 1.0, 1.0]` | `[1.0, 1.0, 1.0]` | `0.0` | `5e-4` | PASS |
| `rt_straight_raw` | `[-0.4, -0.25, 0.0]` | `[-0.4, -0.25, 0.0]` | `1.36e-7` | `5e-4` | PASS |
| `rt_straight_norm` | `[0.03812, 0.75, 0.0]` | `[0.03812, 0.75, 0.0]` | `2.67e-7` | `5e-4` | PASS |
| `rt_round_raw` | `[-0.48996, -0.15, 0.0]` | `[-0.48996, -0.15, 0.0]` | `3.26e-8` | `5e-4` | PASS |
| `rt_round_norm` | `[0.03212, 0.85, 0.0]` | `[0.03213, 0.85, 0.0]` | `2.35e-7` | `5e-4` | PASS |
| `rt_max_unit` | `[0.57735, 0.57735, 0.57735]` | `[0.57735, 0.57735, 0.57735]` | `2.59e-7` | `5e-4` | PASS |
| `rt_bisector` | `[1.57080, 1.57080, 1.57080]` | `[1.57080, 1.57080, 1.57080]` | `3.71e-7` | `5e-4` | PASS |
| `ao_unoccluded` | `[1.0, 1.0, 1.0]` | `[1.0, 1.0, 1.0]` | `0.0` | `5e-4` | PASS |
| `ao_wall_occluded` | `[0.65823, 0.65823, 0.65823]` | `[0.65506, 0.65506, 0.65506]` | `3.17e-3` | `3e-2` | PASS |

- Tests unitaires `cargo test --offline -p aether_render --all-features --lib --quiet` : **`35/35 PASS`**, `0` avertissement (`25.69s`).

# Validation — Vague 246 : Profils photométriques LM-63 `.ies` pur Rust et échantillonnage bicubique GPU

- **Référence Blender** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Matériel GPU** : AMD Radeon RX 6600 (`Vulkan`, `wgpu 24.0.5`)
- **Rapport JSON** : [`mapping/wave246_parity_report.json`](../mapping/wave246_parity_report.json)
- **Harnais** : [`crates/aether_render/examples/wave246_ies.rs`](../crates/aether_render/examples/wave246_ies.rs), [`tests/differential/verify_wave246.py`](../tests/differential/verify_wave246.py)

## Implémentations vérifiées

1. **Parseur & évaluateur LM-63 `.ies` pur Rust** ([`crates/aether_render/src/ies.rs`](../crates/aether_render/src/ies.rs), `#![forbid(unsafe_code)]`, 0 dépendance) :
   - Port de `util/ies.cpp` (`TILT=INCLUDE`, symétries Types A/B/C, facteur radiométrique exact `CD_TO_WATT = 0.0706650768394 = 4π/177.83`) et `kernel/util/ies.h` + `kernel/svm/ies.h` (interpolation bicubique Catmull-Rom, bouclage polaire/azimutal, clamp `>= 0.0`).
2. **Échantillonneur GPU zéro binding supplémentaire** (`tree.rs` `IES_WGSL`) :
   - Empaquetage IEEE-754 little-endian (`pack_as_rgba8_bytes`) dans le buffer `@binding(5) tex_rgba` existant (`bitcast<f32>`), gardé contre les dépassements de tableau.
   - Correction AMDVLK : `atan2(0.0, 0.0)` étant indéfini en SPIR-V/WGSL (AMDVLK renvoie `-π/2`), ajout de `select(atan2(v.x, v.y), 0.0, v.x == 0.0 && v.y == 0.0)` pour aligner le nadir sur `0.0` (ligne `h = 180°`).

## Résultats (`6/6 PASS`)

| Cas | AETHER GPU | AETHER CPU | Blender 5.2.2 LTS | `max_abs` | `cpu_gpu` | Statut |
|---|---:|---:|---:|---:|---:|---|
| `ies_nadir` | `8.39148` | `8.39148` | `8.39148` | `6.31e-7` | `0.0` | PASS |
| `ies_mid_h0` | `6.41030` | `6.41030` | `6.41030` | `7.92e-7` | `3e-7` | PASS |
| `ies_mid_asym` | `8.40469` | `8.40468` | `8.40468` | `3.79e-6` | `4e-6` | PASS |
| `ies_quadrant3` | `3.62337` | `3.62337` | `3.62337` | `8.33e-7` | `8e-7` | PASS |
| `ies_interp_bicubic` | `3.34039` | `3.34039` | `3.34039` | `1.92e-6` | `1.4e-6` | PASS |
| `ies_above_horizon_zero` | `0.00000` | `0.00000` | `0.00000` | `0.0` | `0.0` | PASS |

- Tests unitaires `cargo test --offline -p aether_render --all-features --lib --quiet` : **`36/36 PASS`**, `0` avertissement (`9.42s`).

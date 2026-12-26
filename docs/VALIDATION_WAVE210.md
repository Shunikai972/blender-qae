# Validation — Wave 210 (10 modes procéduraux Cycles exacts + optimisation AMDVLK)

> **Date** : 2026-12-25 · **Référence** : Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) · **GPU** : AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`) · `#![forbid(unsafe_code)]`.

## 1. Livrables

- [procedural.wgsl](../crates/aether_render/src/gpu/pathtrace/procedural.wgsl) & [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) (sockets optionnels 100 % rétrocompatibles, zéro modification de `aether_materials`) :
  - `TexGradient` (`svm/gradient.h:14-65`) : 7 modes via `"Gradient Type"` (`LINEAR`, `QUADRATIC`, `EASING`, `DIAGONAL`, `RADIAL`, `QUADRATIC_SPHERE`, `SPHERICAL`).
  - `TexVoronoi` (`svm/voronoi.h:480-643, 1088`) : `F2`, `DISTANCE_TO_EDGE`, `SMOOTH_F1` dans `VORONOI_EXTRA_WGSL` **injecté à la demande** avec boucles plates `loop { if (idx >= N) ... }` (évite le déroulage AMDVLK sur les shaders ordinaires) et `params.smoothness = clamp(smoothness * 0.5, 0.0, 0.5)`.
  - `TexWave` (`svm/wave.h:15-77`) : `BANDS`/`RINGS`, directions `X`/`Y`/`Z`/`DIAGONAL`/`SPHERICAL`, profils `SIN`/`SAW`/`TRI`, `"Phase"`.
  - `ColorRamp` (`ramp_blend`) : `LINEAR`, `CONSTANT`, `EASE` via `"Interpolation"`.
- [wave210_procedural_modes.rs](../crates/aether_render/examples/wave210_procedural_modes.rs), [verify_wave210.py](../tests/differential/verify_wave210.py), [wave210_parity_report.json](../mapping/wave210_parity_report.json).

## 2. Résultats vérifiés (`tol = 5e-4`, OpenEXR 32 bits `17×17`, `fov = 0.02°`)

`python tests/differential/verify_wave210.py` : **`10/10 PASS`** (cumul W206+W207+W210 : **`24/24`** nœuds/modes Cycles vérifiés) :

| Cas | Aether | Blender 5.2.2 LTS | `max_err` |
| --- | --- | --- | ---: |
| `ramp_constant` | `[0.1, 0.2, 0.8]` | `[0.1, 0.2, 0.8]` | **`0.0`** |
| `ramp_ease` | `[0.7272, 0.2784, 0.2512]` | `[0.7272, 0.2784, 0.2512]` | **`0.0`** |
| `grad_radial` | `0.657314` | `0.657315` | **`1e-6`** |
| `grad_easing` | `0.179341` | `0.179329` | `1.2e-5` |
| `grad_spherical` | `0.509079` | `0.509092` | `1.3e-5` |
| `voronoi_f2` | `0.785906` | `0.785954` | `4.8e-5` |
| `voronoi_dte` | `0.033496` | `0.03349` | `6e-6` |
| `voronoi_smooth_f1` (`smooth=0.35`) | `0.702882` | `0.702891` | **`9e-6`** |
| `wave_rings_saw` (`phase=0.7`) | `0.455383` | `0.455319` | `6.4e-5` |
| `wave_bands_tri` (`dist=2.5`) | `0.581905` | `0.581829` | `7.6e-5` |

*(Correctif : `voronoi_smooth_f1` est passé de `0.075271` à `9e-6` après application du facteur exact `smoothness / 2.0` de `svm/voronoi.h:1088`.)*

# Validation — Vague 185 (Cycles GPU `VolumeScatter` anisotrope HG, `VolumeAbsorption`, et éclairage analytique `Point`/`Spot`/`AreaRect` en volume 3D)

## Implémentation (`crates/aether_render/` uniquement)

- [pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs) :
  - Ajout de `GpuVolumeMode` (`Scatter = 0`, `Absorption = 1`) et `GpuVolumeOptions { anisotropy, mode }` sans casser l'API `GpuVolume` existante.
  - Généralisation de `vol_sun_tau` en `vol_tau_segment(orig, dir, max_t)` (16 pas Beer-Lambert bornés à `min(t_exit, max_t)`).
  - Alignement exact de `vol_phase_hg` sur `upstream/blender/intern/cycles/kernel/closure/volume_util.h:29-33` et `volume_henyey_greenstein.h:27` (clamp `[-0.999, 0.999]`, `1 / (4π)` pour `|g| < 1e-3`).
  - Ajout de `vol_eval_analytic_lights(wp, rd, sigma_col, g, rng)` prenant en charge `Point`, `Spot` et `AreaRect` normalisés avec visibilité `shadow_visibility`, auto-ombrage Beer-Lambert `vol_tau_segment` et phase HG.
  - Support exact de `ShaderNodeVolumeAbsorption` (`upstream/blender/intern/cycles/kernel/svm/closure.h:1236-1249`) via `p.tex_dims.w == 1u` : `sigma_t = density * (1 - color)`, `sigma_s = 0`.
- [tree.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace/tree.rs) : export de `render_gpu_shader_trees_hdr_volume_ex(...)`.
- Exemple & suite différentielle : [wave185_cycles_vol_ex.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave185_cycles_vol_ex.rs), [verify_wave185.py](file:///<AETHER_ROOT>/tests/differential/verify_wave185.py), [wave185_parity_report.json](file:///<AETHER_ROOT>/mapping/wave185_parity_report.json).

## Résultats différentiels vs Blender 5.2.2 LTS (`d13f752e3b9c`, float32 EXR, BOX filter)

Note méthodologique : le premier run à `512` SPP présentait `0,0275` sur `vol_aniso_fwd` (tolérance `0,025`), mais l'intégrale analytique exacte au centre du pixel `(8,8)` donnait `[2.0260, 2.3654, 2.5363]` contre `[2.0288, 2.3678, 2.5381]` pour AETHER (`0,11 %` d'écart) et `[2.0050, 2.3412, 2.5106]` pour Blender (variance MC de free-flight RGB). Porter les références Blender à `4096` SPP (`2048` SPP pour `vol_point_light`), sans modifier aucune tolérance, donne **4/4 PASS** :

| Cas | Blender 5.2.2 LTS | AETHER Vulkan | `max_err` | Tolérance | Statut |
| --- | --- | --- | ---: | ---: | --- |
| `cycles_vulkan_vol_aniso_fwd` (`g = +0,6`) | `[2.0267, 2.3662, 2.5371]` | `[2.0288, 2.3678, 2.5381]` | `2.10e-3` | `0.025` | PASS |
| `cycles_vulkan_vol_aniso_back` (`g = -0,5`) | `[0.0675, 0.0788, 0.0845]` | `[0.0660, 0.0770, 0.0826]` | `1.94e-3` | `0.020` | PASS |
| `cycles_vulkan_vol_absorption_bg` | `[1.3403, 0.6019, 0.4034]` | `[1.3403, 0.6019, 0.4034]` | `1.07e-5` | `0.010` | PASS |
| `cycles_vulkan_vol_point_light` (`200 W`, `g = +0,35`) | `[0.0298, 0.0306, 0.0287]` | `[0.0296, 0.0305, 0.0287]` | `1.52e-4` | `0.025` | PASS |

## Tests unitaires

- `cargo test -p aether_render --all-features --lib --quiet` : **24/24 PASS** (`15.53 s`, 0 erreur, 0 avertissement).

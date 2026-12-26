# Validation — Vague 235 : Ciel physique Nishita pur Rust (`MULTIPLE_SCATTERING` + `SINGLE_SCATTERING` + disque solaire)

- **Date** : 2026-12-25
- **Moteur de référence** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`), Cycles CPU, `samples=1`, `use_adaptive_sampling=False`, `view_transform='Raw'`, `OPEN_EXR 32-bit`.
- **Rapport JSON** : [wave235_parity_report.json](../mapping/wave235_parity_report.json)
- **Test différentiel** : [verify_wave235.py](../tests/differential/verify_wave235.py)
- **Exemple Rust** : [wave235_sky_nishita.rs](../crates/aether_render/examples/wave235_sky_nishita.rs)
- **Modules ajoutés/modifiés** :
  - [sky_nishita.rs](../crates/aether_render/src/sky_nishita.rs) (`#![forbid(unsafe_code)]`, provenance SPDX `MIT AND Apache-2.0` depuis `upstream/blender/intern/sky/source/sky_multiple_scattering.cpp`, `sky_single_scattering.cpp`, `kernel/svm/sky.h:133-183` et `scene/shader_nodes.cpp:805-975`)
  - [lib.rs](../crates/aether_render/src/lib.rs) (`pub mod sky_nishita;`)

## Détails d'implémentation
- **Multiple scattering (`sky_multiple_scattering.cpp`, MIT)** : rendu spectral 4 longueurs d'onde (`630, 560, 490, 430 nm`), LUT de transmittance `256×64`, intégration analytique conservatrice de Hillaire, albédo sol `0.3`, rebond multiple atmosphérique, ozone/aérosols/air, texture ciel `512×256` avec échantillonnage non linéaire près de l'horizon.
- **Single scattering (`sky_single_scattering.cpp`, Apache-2.0)** : rendu spectral 21 longueurs d'onde (`380–780 nm`), quadrature Gauss-Laguerre 8 nœuds pour la profondeur optique, fondu sous l'horizon, texture ciel `512×256`.
- **Évaluation SVM & disque solaire (`svm/sky.h:133-183`)** : simplification des angles (`shader_nodes.cpp:942-975`), assombrissement centre-bord `0.6`, angle d'intersection terrestre `-SKY_earth_intersection_angle(altitude)`, `sun_size.max(0.0005)`, filtrage bilinéaire `EXTENSION_EXTEND` centré au demi-texel, `xyz_to_rgb_clamped` Rec.709 D65, et `bake_equirect()` prêt pour `GpuEnvMap` CDF MIS.
- **Note protocole** : Blender 5.2.2 désactive le socket `Vector` de `ShaderNodeTexSky` lorsque `sun_disc=True` (`node_shader_tex_sky.cc:327`). Les 8 cas sans disque utilisent un plan émetteur `Material`; les 2 cas avec disque solaire sont sondés au centre exact du soleil via une caméra monde téléobjectif `500 mm` `15×15` (`pixel (7, 7)`).

## Résultats

- **Unit tests** : `cargo test -p aether_render --all-features --lib --quiet` → **`35/35 PASS`** (`8.15s`, `0` warning).
- **Parité différentielle** : **`10/10 PASS`** (tolérance `abs <= 1e-4` ou `rel <= 2e-3` sur OpenEXR f32 ; erreur relative maximale observée : **`8.82e-6`**).

| Cas | AETHER (RGB) | Blender 5.2.2 (RGB) | `max_abs` | `max_rel` | Statut |
|---|---|---|---:|---:|:---:|
| `ms_zenith` | `[0.68213, 1.49017, 3.28460]` | `[0.68213, 1.49017, 3.28459]` | `3.70e-6` | `5.42e-6` | PASS |
| `ms_horizon` | `[5.48757, 8.63584, 11.55597]` | `[5.48755, 8.63583, 11.55597]` | `2.19e-5` | `4.00e-6` | PASS |
| `ms_near_sun` | `[6.69507, 9.21672, 13.47677]` | `[6.69505, 9.21671, 13.47676]` | `1.62e-5` | `2.42e-6` | PASS |
| `ms_below_horizon` | `[1.25657, 2.14370, 3.76443]` | `[1.25657, 2.14370, 3.76443]` | `4.53e-6` | `3.60e-6` | PASS |
| `ms_sun_disc` | `[262919.31, 214952.13, 155010.73]` | `[262919.28, 214952.38, 155011.22]` | `0.484` | `3.12e-6` | PASS |
| `ms_high_alt_sunset` | `[0.59438, 1.82377, 5.51427]` | `[0.59438, 1.82377, 5.51427]` | `5.24e-6` | `8.82e-6` | PASS |
| `ss_zenith` | `[0.62530, 1.00750, 1.81424]` | `[0.62529, 1.00750, 1.81424]` | `2.03e-6` | `3.24e-6` | PASS |
| `ss_horizon` | `[4.70432, 5.97959, 6.44771]` | `[4.70431, 5.97959, 6.44771]` | `1.10e-5` | `2.33e-6` | PASS |
| `ss_below_horizon` | `[1.07401, 0.81144, 0.46784]` | `[1.07401, 0.81144, 0.46784]` | `9.53e-7` | `8.88e-7` | PASS |
| `ss_sun_disc` | `[120609.11, 99972.04, 79686.56]` | `[120608.98, 99971.98, 79686.64]` | `0.125` | `1.04e-6` | PASS |

## Limites connues
- `sky_nishita` est actuellement une bibliothèque CPU pure Rust prête à cuire des textures `GpuEnvMap` ; son intégration directe comme nœud GPU `ShaderNodeTexSky` / cuisson automatique de monde path-tracé fera l'objet d'une vague suivante.
- `use_sun_guiding` (séparation lumière solaire distante + background) n'est pas encore câblé dans le path tracer.

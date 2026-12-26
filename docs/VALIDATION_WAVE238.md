# Validation — Jalon Vague 238 (`W233–W238`)

- **Date** : 2026-12-25
- **Moteur de référence** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).
- **Tests unitaires** : `cargo test --offline -p aether_render --all-features --lib --quiet` → **`35/35 PASS`** (`11.66s`, `0` warning).
- **Recomptage exact sur disque** (`mapping/*parity_report*.json`, hors `codex_*`) : **`133` rapports, `838/838 PASS`, `0` échec**.
- **Cumul Cycles procéduraux / SVM / ciels physiques (`W206–W237`)** : **`247/247 PASS`**.

## Vagues intégrées depuis W232
- **W233** (`NOISE_1D2D_TYPES_WGSL` + `TEX_IMAGE_PROJ_WGSL`) : **`13/13 PASS`** (`12/13` `0.0`, `n1d_ridged` `1e-6`) — [VALIDATION_WAVE233.md](VALIDATION_WAVE233.md)
- **W234** (`sky_hosek.rs` + `sky_hosek_data.rs`, BSD-3-Clause) : **`6/6 PASS`** (`6/6` à `0.0`) — [VALIDATION_WAVE234.md](VALIDATION_WAVE234.md)
- **W235** (`sky_nishita.rs`, `MIT AND Apache-2.0`, `MULTIPLE_SCATTERING` + `SINGLE_SCATTERING` + disques solaires) : **`10/10 PASS`** (erreur rel. max `8.82e-6`) — [VALIDATION_WAVE235.md](VALIDATION_WAVE235.md)
- **W236** (`TEX_ENV_PROJ_WGSL` `EQUIRECTANGULAR`/`MIRROR_BALL`, `VORONOI_SMOOTH_FRAC_{12,3}_WGSL`, `NOISE_COLOR_TYPES_{12,3,4}_WGSL`) : **`16/16 PASS`** (`1.13e-7` à `6.69e-5`) — [VALIDATION_WAVE236.md](VALIDATION_WAVE236.md)
- **W237** (`SVM_MISC_WGSL` : `Invert` `Fac`, `Gamma` `0`/négatifs, `BrightContrast`, `LightFalloff` analytique `light_path.h`, `Blackbody`, `Wavelength`, `HueSaturation`) : **`12/12 PASS`** (max `6.36e-6`) — [VALIDATION_WAVE237.md](VALIDATION_WAVE237.md)

## Régressions du jalon W238 (`EXIT 0`)
- **`verify_wave197.py`** : **`6/6 PASS`** (`scene_metal_thin_film_hdri = 0.000189`, `scene_frosted_glass_over_emitter = 0.010008`, `4.06 M path samples/s`).
- **`verify_wave200.py`** : **`4/4 PASS`** (**`eevee_768x432_10f_avg_ms = 3.35 ms` / `298.6 FPS`**, `aov_1080p_100k_ms = 1239.67 ms`, `mv_1080p_100k_ms = 1273.67 ms`).
- **`verify_wave208.py`** : **`6/6 PASS`** (`rgb 4.19e-7`, `depth+mv 4.99e-7`, `CryptomatteV2` matte **`0.0`**, manifeste **`0.0`**).

## Snapshot immuable
- **`target/codex_verify/gemini_validated_snapshot_w238/manifest.json`** (`0444`, distinct de `w200`, `w205`, `w218`, `w224` et `w232`).

## Prochaine étape
- Câblage GPU direct de `sky_hosek` / `sky_nishita` vers `GpuEnvMap` (avec CDF MIS) et mode `TexSky` path-tracé sur une scène complète Blender 5.2.2 LTS (`W239`).

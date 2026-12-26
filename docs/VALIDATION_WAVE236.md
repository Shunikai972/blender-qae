# Validation — Vague 236 : `TexEnvironment` (`EQUIRECTANGULAR`/`MIRROR_BALL`), `TexVoronoi` fractal `SMOOTH_F1` (`1D`–`3D`), `TexNoise` `Color`+`Distortion` 5 `noise_type` (`1D`–`4D`)

- **Date** : 2026-12-25
- **Moteur de référence** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`), Cycles CPU, `samples=1`, `use_adaptive_sampling=False`, `view_transform='Raw'`, `OPEN_EXR 32-bit`.
- **Rapport JSON** : [wave236_parity_report.json](../mapping/wave236_parity_report.json)
- **Test différentiel** : [verify_wave236.py](../tests/differential/verify_wave236.py)
- **Exemple Rust** : [wave236_env_noise_voronoi.rs](../crates/aether_render/examples/wave236_env_noise_voronoi.rs)
- **Fichiers modifiés** :
  - [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) (`TEX_ENV_PROJ_WGSL`, `NOISE_COLOR_TYPES_12_WGSL`, `NOISE_COLOR_TYPES_3_WGSL`, `NOISE_COLOR_TYPES_4_WGSL` avec boucle 3 canaux unique, `VORONOI_SMOOTH_FRAC_12_WGSL`, `VORONOI_SMOOTH_FRAC_3_WGSL` avec boucles `loop`)
  - [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) (gardes par dimension `has_nct12`, `has_nct3`, `has_nct4`, `has_vsf12`, `has_vsf3`, `extra_tev`, `extra_wn` affiné)

## Correctifs et enseignements GPU AMDVLK
- **Unrolling AMDVLK** : l'appel direct 3× de `noise_type_*d` par dimension provoquait un OOM (`Not enough memory left`) dans `create_compute_pipeline`. Le passage à une boucle `loop` unique de 3 canaux + découpage par dimension (`12`, `3`, `4`) réduit la taille IR de `3×` ; sur cache chaud, les 7 lots tournent en **`~9–12s`** au total.
- **`EnvironmentTextureNode`** (`shader_nodes.cpp:592`) impose `EXTENSION_REPEAT` (aucun attribut Python `extension` sur `ShaderNodeTexEnvironment`). Le passage de `env_mirrorball_cubic` à `ext=0.0` (`REPEAT`) réduit l'erreur de `0.02075` à **`1.79e-7`**.
- **Ordre PNG** : les textures `GpuTexture` sont stockées top-down (`verify_wave230.py:19`).

## Résultats

- **Unit tests** : `cargo test --offline -p aether_render --all-features --lib --quiet` → **`35/35 PASS`** (`11.66s`, `0` warning).
- **Parité différentielle** : **`16/16 PASS`** (`tol = 5e-4`, erreur maximale observée : **`6.69e-5`**).

| Cas | AETHER (RGB) | Blender 5.2.2 (RGB) | `max_abs` | Statut |
|---|---|---|---:|:---:|
| `env_equirect_linear` | `[0.70861, 0.55530, 0.86597]` | `[0.70861, 0.55530, 0.86597]` | `2.76e-7` | PASS |
| `env_equirect_srgb` | `[0.11116, 0.39320, 0.45990]` | `[0.11116, 0.39320, 0.45990]` | `3.74e-7` | PASS |
| `env_mirrorball_linear` | `[0.74271, 0.61324, 0.90736]` | `[0.74271, 0.61324, 0.90736]` | `2.25e-7` | PASS |
| `env_mirrorball_cubic` | `[0.09572, 0.08065, 0.23439]` | `[0.09572, 0.08065, 0.23439]` | `1.79e-7` | PASS |
| `vfrac_smooth_1d` | `[0.27279, 0.27279, 0.27279]` | `[0.27279, 0.27279, 0.27279]` | `1.13e-7` | PASS |
| `vfrac_smooth_2d` | `[0.41559, 0.41559, 0.41559]` | `[0.41559, 0.41559, 0.41559]` | `2.44e-7` | PASS |
| `vfrac_smooth_3d_norm` | `[0.25515, 0.25515, 0.25515]` | `[0.25515, 0.25515, 0.25515]` | `2.03e-7` | PASS |
| `vfrac_smooth_3d_raw` | `[0.77768, 0.77768, 0.77768]` | `[0.77768, 0.77768, 0.77768]` | `2.32e-7` | PASS |
| `nct_1d_multi` | `[0.62521, 0.95516, 0.91713]` | `[0.62521, 0.95516, 0.91713]` | `2.82e-7` | PASS |
| `nct_1d_ridged` | `[0.74389, 1.40826, 1.41002]` | `[0.74389, 1.40826, 1.41002]` | `5.00e-7` | PASS |
| `nct_2d_hybrid` | `[0.18790, 1.62812, 1.08727]` | `[0.18790, 1.62812, 1.08727]` | `1.90e-7` | PASS |
| `nct_2d_hetero` | `[0.04314, 0.82697, 0.81960]` | `[0.04314, 0.82697, 0.81960]` | `2.23e-7` | PASS |
| `nct_3d_multi` | `[1.26107, 0.55069, 0.65704]` | `[1.26107, 0.55067, 0.65703]` | `1.73e-5` | PASS |
| `nct_3d_ridged` | `[1.02752, 1.03190, 0.71969]` | `[1.02752, 1.03197, 0.71970]` | `6.69e-5` | PASS |
| `nct_4d_hybrid` | `[0.84378, 0.96980, 1.28081]` | `[0.84378, 0.96978, 1.28082]` | `2.31e-5` | PASS |
| `nct_4d_hetero` | `[0.21994, 0.53863, 0.99156]` | `[0.21994, 0.53863, 0.99156]` | `2.68e-7` | PASS |

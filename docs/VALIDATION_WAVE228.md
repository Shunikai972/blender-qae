# Validation Wave 228 — `TexVoronoi` fractal 3D & `TexNoise` 1D/2D `Color` + `Distortion`

> Date : **2026-12-25** · Référence : **Blender 5.2.2 LTS** (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).
> Code source de référence : `upstream/blender/intern/cycles/kernel/svm/voronoi.h:930-1037` (`fractal_voronoi_x_fx`, `fractal_voronoi_distance_to_edge`) et `svm/noisetex.h:21-30, 80-159` (`noise_texture_1d`, `noise_texture_2d`).

## 1. Implémentation

- [crates/aether_render/src/gpu/pathtrace/tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) :
  - `VORONOI_FRACTAL_WGSL` (`voronoi_frac_3d_eval`) : octaves fractales `F1`, `F2` et `Distance to Edge` avec `detail`, `roughness`, `lacunarity`, `randomness` et `normalize` exacts (`max_distance` 3D Euclidien et `0.5 + 0.5 * randomness` pour `DTE`), câblé à la demande via le socket optionnel `"Detail"` sur `K::TexVoronoi`.
  - `NOISE_1D2D_COLOR_WGSL` (`noise_color_1d`, `noise_color_2d`, `rand_f2_off`) : sortie RGB `Color` et distorsion domaine exactes pour `TexNoise` `1D` et `2D`, câblées à la demande lorsque `"Dimension"` est combiné avec `"Output Mode"` ou `"Distortion"`.
- [crates/aether_render/src/gpu/pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) :
  - Injection conditionnelle de `extra_vf` et `extra_n12c` avec gardes de dépendances mises à jour (`extra_v`, `extra_nd`, `extra_nt`, `extra_vr`, `extra_ndm`, `extra_wn`).
- Exemple & banc différentiel : [crates/aether_render/examples/wave228_voronoi_fractal_n12c.rs](../crates/aether_render/examples/wave228_voronoi_fractal_n12c.rs) et [tests/differential/verify_wave228.py](../tests/differential/verify_wave228.py).
- Rapport JSON : [mapping/wave228_parity_report.json](../mapping/wave228_parity_report.json).

## 2. Résultats différentiels vs Blender 5.2.2 LTS (OpenEXR 32 bits, `tol = 5e-4`)

| Cas | AETHER | Blender 5.2.2 LTS | Erreur max | Statut |
| --- | --- | --- | --- | --- |
| `voronoi_frac_f1_norm` | `[0.34921, 0.34921, 0.34921]` | `[0.349209, 0.349209, 0.349209]` | `2e-6` | PASS |
| `voronoi_frac_f2_raw` | `[1.521487, 1.521487, 1.521487]` | `[1.521496, 1.521496, 1.521496]` | `9e-6` | PASS |
| `voronoi_frac_dte_norm` | `[0.257349, 0.257349, 0.257349]` | `[0.257354, 0.257354, 0.257354]` | `4e-6` | PASS |
| `noise_1d_color_dist` | `[0.462734, 0.510212, 0.582716]` | `[0.462734, 0.510212, 0.582716]` | **`0.0`** | PASS |
| `noise_2d_color_dist` | `[0.407995, 0.526706, 0.459303]` | `[0.408002, 0.526705, 0.459312]` | `9e-6` | PASS |

**Total W228 : `5/5 PASS`, `0` échec** (`EXIT 0`).

## 3. Suite unitaire & recomptage disque

- `cargo test -p aether_render --all-features --lib --quiet` : **`34/34 PASS`, `0` avertissement** (`8,01 s`).
- Recomptage exact sur disque (`mapping/*parity_report*.json`, hors `codex_*`) : **`124` rapports, `719/719 PASS`, `0` échec**.
- Cumul des nœuds/modes procéduraux & SVM exacts Cycles vérifiés (`W206–W228`) : **`128/128 PASS`**.

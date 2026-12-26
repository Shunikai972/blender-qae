# Validation Wave 229 — `TexVoronoi` fractal `1D`/`2D`/`4D` & `3D` `Color`/`Position`

> Date : **2026-12-25** · Référence : **Blender 5.2.2 LTS** (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).
> Code source de référence : `upstream/blender/intern/cycles/kernel/svm/voronoi.h:939-1037, 1094-1199`.

## 1. Implémentation

- [crates/aether_render/src/gpu/pathtrace/tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) :
  - `VORONOI_FRACTAL_DIMS_WGSL` (`voronoi_frac_1d_eval`, `voronoi_frac_2d_eval`, `voronoi_frac_4d_eval`, `voronoi_frac_3d_ext`) : octaves fractales `F1`, `F2` et `Distance to Edge` avec `detail`, `roughness`, `lacunarity`, `randomness` et `normalize` exacts (`max_distance` propre à chaque dimension `1D`/`2D`/`3D`/`4D`), plus sorties `Color` et `Position` fractales `3D`.
- [crates/aether_render/src/gpu/pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) :
  - Garde `has_vfd` regroupant les dépendances `VORONOI_1D_WGSL`, `VORONOI_2D_WGSL`, `VORONOI_4D_WGSL`, `NOISE_DIMS_WGSL` et `NOISE_TYPES_WGSL` (correctif de l'erreur `unknown identifier: voronoi_2d_mode`).
- Exemple & banc différentiel : [crates/aether_render/examples/wave229_voronoi_fractal_dims.rs](../crates/aether_render/examples/wave229_voronoi_fractal_dims.rs) et [tests/differential/verify_wave229.py](../tests/differential/verify_wave229.py).
- Rapport JSON : [mapping/wave229_parity_report.json](../mapping/wave229_parity_report.json).

## 2. Résultats différentiels vs Blender 5.2.2 LTS (OpenEXR 32 bits, `tol = 5e-4`)

| Cas | AETHER | Blender 5.2.2 LTS | Erreur max | Statut |
| --- | --- | --- | --- | --- |
| `vfrac_1d_f1_norm` | `[0.347111, 0.347111, 0.347111]` | `[0.347111, 0.347111, 0.347111]` | **`0.0`** | PASS |
| `vfrac_1d_dte_norm` | `[0.108099, 0.108099, 0.108099]` | `[0.1081, 0.1081, 0.1081]` | **`0.0`** | PASS |
| `vfrac_2d_f1_norm` | `[0.33603, 0.33603, 0.33603]` | `[0.336031, 0.336031, 0.336031]` | `1e-6` | PASS |
| `vfrac_2d_f2_raw` | `[1.409803, 1.409803, 1.409803]` | `[1.409835, 1.409835, 1.409835]` | `3.2e-5` | PASS |
| `vfrac_2d_dte_norm` | `[0.215174, 0.215174, 0.215174]` | `[0.215201, 0.215201, 0.215201]` | `2.6e-5` | PASS |
| `vfrac_4d_f1_norm` | `[0.320431, 0.320431, 0.320431]` | `[0.320413, 0.320413, 0.320413]` | `1.7e-5` | PASS |
| `vfrac_4d_dte_norm` | `[0.089007, 0.089007, 0.089007]` | `[0.089028, 0.089028, 0.089028]` | `2.1e-5` | PASS |
| `vfrac_3d_color_norm` | `[0.418553, 0.591647, 0.54151]` | `[0.418553, 0.591648, 0.54151]` | **`0.0`** | PASS |
| `vfrac_3d_pos_f2` | `[1.52612, 1.772437, 1.332403]` | `[1.52612, 1.772437, 1.332403]` | **`0.0`** | PASS |

**Total W229 : `9/9 PASS`, `0` échec** (`EXIT 0`). Cumul des nœuds/modes Cycles (`W206–W229`) : **`137/137 PASS`**.

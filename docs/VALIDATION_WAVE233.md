# Validation Wave 233 — `TexNoise` `1D`/`2D` types fractals & `TexImage` projections (`SPHERE`/`TUBE`/`BOX`)

> Date : **2026-12-25** · Référence : **Blender 5.2.2 LTS** (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).
> Code source de référence : `upstream/blender/intern/cycles/kernel/svm/fractal_noise.h:88-548`, `svm/image.h:41-175`, `util/math_float3.h:801-835`.

## 1. Implémentation

- [crates/aether_render/src/gpu/pathtrace/tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) :
  - `NOISE_1D2D_TYPES_WGSL` (`noise_type_1d`, `noise_type_2d`) : `MULTIFRACTAL`, `RIDGED_MULTIFRACTAL`, `HYBRID_MULTIFRACTAL`, `HETERO_TERRAIN`.
  - `TEX_IMAGE_PROJ_WGSL` (`map_to_tube_c`, `map_to_sphere_c`, `sample_tex_proj`) : `SPHERE`, `TUBE` et `BOX` triplanar 7 zones avec boucle unique 3 axes (`1` site d'appel `sample_tex_mode`).
  - Boucle cubique `4×4` aplatie (`0..16`) dans `sample_tex_mode` pour éviter l'explosion de compilation AMDVLK.
- [crates/aether_render/src/gpu/pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) : gardes `has_n12t`, `extra_tip`, `extra_tim`.
- Banc différentiel : [wave233_noise12t_texproj.rs](../crates/aether_render/examples/wave233_noise12t_texproj.rs), [verify_wave233.py](../tests/differential/verify_wave233.py), [wave233_parity_report.json](../mapping/wave233_parity_report.json) (2 batches GPU).

## 2. Résultats différentiels vs Blender 5.2.2 LTS (OpenEXR 32 bits, `tol = 5e-4`)

| Catégorie | Cas | Erreur max | Statut |
| --- | --- | --- | --- |
| `TexNoise` `1D` (4) | `n1d_multifractal` (`0.0`), `n1d_ridged` (`1e-6`), `n1d_hybrid` (`0.0`), `n1d_hetero` (`0.0`) | `1e-6` | PASS |
| `TexNoise` `2D` (4) | `n2d_multifractal`, `n2d_ridged`, `n2d_hybrid`, `n2d_hetero` | **`0.0`** (4/4) | PASS |
| `TexImage` projections (5) | `tip_sphere`, `tip_tube`, `tip_box_1way_z`, `tip_box_2way_xz`, `tip_box_3way_xyz` | **`0.0`** (5/5) | PASS |

**Total W233 : `13/13 PASS`, `0` échec** (`EXIT 0`). Cumul des nœuds/modes Cycles (`W206–W233`) : **`203/203 PASS`**.

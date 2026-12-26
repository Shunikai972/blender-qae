# Validation Wave 232 — `VectorRotate`, `Combine/SeparateColor` (`HSV`/`HSL`), `MapRange` Vector + jalon & snapshot W232

> Date : **2026-12-25** · Référence : **Blender 5.2.2 LTS** (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).
> Code source de référence : `upstream/blender/intern/cycles/kernel/svm/vector_rotate.h:14-63`, `svm/sepcomb_color.h:13-46`, `svm/map_range.h:63-115`.

## 1. Implémentation

- [crates/aether_render/src/gpu/pathtrace/tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) :
  - `ROT_COLOR_RANGE_WGSL` (`rotate_axis_c`, `vector_rotate_eval`, `combine_color_mode`, `separate_color_mode`, `map_range_vec_eval`) :
    - `VectorRotate` (`AXIS_ANGLE`, `X_AXIS`, `Y_AXIS`, `Z_AXIS`, `EULER_XYZ` + `Center` + `Invert` y compris transposée Euler).
    - `CombineColor` / `SeparateColor` (`RGB`, `HSV`, `HSL` réutilisant `RAMP_HSV_WGSL`).
    - `MapRange` `FLOAT_VECTOR` (`LINEAR`, `STEPPED`, `SMOOTHSTEP`, `SMOOTHERSTEP` + `Clamp`).
- [crates/aether_render/src/gpu/pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) : garde `has_rcr` câblant `extra_mr`, `extra_rh` et `extra_rcr`.
- Exemple & banc différentiel : [crates/aether_render/examples/wave232_rot_color_range.rs](../crates/aether_render/examples/wave232_rot_color_range.rs) et [tests/differential/verify_wave232.py](../tests/differential/verify_wave232.py) (16 graphes en 1 seul dispatch Vulkan, décalage `+4.0`).
- Rapport JSON : [mapping/wave232_parity_report.json](../mapping/wave232_parity_report.json).

## 2. Résultats différentiels vs Blender 5.2.2 LTS (OpenEXR 32 bits, `tol = 5e-4`)

| Catégorie | Cas vérifiés | Erreur max | Statut |
| --- | --- | --- | --- |
| `VectorRotate` (7) | `vrot_axis_angle` (`1e-6`), `vrot_axis_inv` (`0.0`), `vrot_x` (`0.0`), `vrot_y` (`0.0`), `vrot_z` (`1e-6`), `vrot_euler` (`0.0`), `vrot_euler_inv` (`1e-6`) | `1e-6` | PASS |
| `CombineColor`/`SeparateColor` (4) | `comb_hsv`, `comb_hsl`, `sep_hsv`, `sep_hsl` | **`0.0`** (tous `4/4`) | PASS |
| `MapRange` `FLOAT_VECTOR` (5) | `mrv_linear_noclamp`, `mrv_linear_clamp`, `mrv_stepped`, `mrv_smoothstep`, `mrv_smootherstep` | **`0.0`** (tous `5/5`) | PASS |

**Total W232 : `16/16 PASS`, `0` échec** (`EXIT 0`). Cumul des nœuds/modes Cycles (`W206–W232`) : **`190/190 PASS`**.

## 3. Régressions jalon, suite unitaire & recomptage disque

- `verify_wave197.py` : **`6/6 PASS`** (`EXIT 0`).
- `verify_wave200.py` : **`4/4 PASS`** (`EXIT 0`, **`eevee_768x432_10f_avg_ms = 3,23 ms` / `309,1 FPS`**, `aov_1080p_100k_ms = 1 204,81 ms`, `mv_1080p_100k_ms = 1 268,38 ms`).
- `verify_wave208.py` : **`6/6 PASS`** (`EXIT 0`).
- `aether_cli --features vulkan` + `tests/verify_viewport.py` (`W230`) : **`EXIT 0`**.
- `cargo test -p aether_render --all-features --lib --quiet` : **`34/34 PASS`, `0` avertissement** (`7,92 s`).
- Recomptage exact sur disque (`mapping/*parity_report*.json`, hors `codex_*`) : **`128` rapports, `781/781 PASS`, `0` échec**.
- Snapshot immuable créé : **`target/codex_verify/gemini_validated_snapshot_w232/manifest.json`** (`0444`, W200/W205/W218/W224 intacts).

# Validation Vague 256 — Couverture différentielle complète des nœuds `Math`/`Vector`/`Mix`/`XYZ`/`UV`/`VertexColor`

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Backend** : `wgpu 24.0.5` Vulkan (AMD Radeon RX 6600)
- **Rapport JSON** : `mapping/wave256_parity_report.json` (`25/25 PASS`, `0` échec)
- **Exemple / Test** : `crates/aether_render/examples/wave256_math_vec_uv.rs`, `tests/differential/verify_wave256.py`

## Correctifs Cycles appliqués (`crates/aether_render/src/gpu/pathtrace/tree.rs`)

D'après `upstream/blender/intern/cycles/kernel/svm/math_util.h` et `util/math_base.h` :

1. **`K::MathRound`** : `sign(a)*floor(abs(a)+0.5)` → **`floor(a + 0.5)`** (`math_util.h:155`, corrige `-0.5 → 0.0`).
2. **`K::MathLog`** : `log(max(1e-6, a))` → **`select(safe_div(log(max(a, 1e-30)), log(max(base, 1e-30))), 0.0, a <= 0.0 || base <= 0.0)`** (`math_base.h:599-606`, socket optionnel `"Value2"` par défaut `e`).
3. **`K::MathPingPong`** : aligné sur `pingpongf(a, b)` (`math_base.h:455-458`, préserve le signe de `scale` et retourne `0.0` si `scale == 0.0`).

## Résultats différentiels (`25/25 PASS`)

- **12 cas exacts `0.0`** : `math_floor_neg`, `math_ceil`, `math_round_neg_half`, `math_round_pos_half`, `math_log_base2`, `math_log_neg`, `math_sign_neg`, `math_sign_zero`, `math_sign_pos`, `math_snap`, `math_degrees`, `vec_length`.
- **12 cas `≤ 8.53e-8`** (`tol = 1e-4`) : `math_pingpong_pos` (`2.32e-9`), `math_pingpong_neg` (`2.32e-9`), `mix_float` (`3.84e-9`), `math_fract_neg` (`1.19e-8`), `math_negate` (`1.19e-8`), `comb_sep_xyz` (`1.19e-8`), `vertex_color` (`1.19e-8`), `math_smoothstep` (`1.98e-8`), `vec_normalize` (`2.38e-8`), `math_radians` (`2.95e-8`), `math_tan` (`5.74e-8`), `math_atan2` (`8.53e-8`).
- **`uv_map`** : `0.001121` (`tol = 0.005`, échantillonnage pixel `4×4`).

## Limites documentées

- `VectorDisplacement` partage encore le repli scalaire de `Displacement` dans `tree.rs:3517`.
- `ShaderNodeKind` : les 104 variantes (`101` + `CameraData`, `NewGeometry`, `LightPath`) sont toutes compilées dans `all_shader_node_variants_compile_wgsl` (`tree.rs`).

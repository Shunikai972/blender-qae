# Validation Wave 219 — `TexVoronoi` `Position`/`N-Sphere Radius`, `ColorRamp` `B_SPLINE`/`CARDINAL` & `TexNoise` `4D`/types fractals

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, OpenEXR 32 bits, `BOX`, `use_adaptive_sampling = False`).
- **Implémentation** : helpers WGSL à la demande hors `procedural.wgsl` (`VORONOI_EXT_WGSL`, `NOISE_TYPES_WGSL`, `RAMP_SPLINE_WGSL`) dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) et [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) — zéro régression de signature ni du cache AMDVLK. Correction exacte `svm/voronoi.h:989` : `output.position = safe_divide(output.position, params.scale)`.
- **Vérification différentielle** : [wave219_advanced_procedural.rs](../crates/aether_render/examples/wave219_advanced_procedural.rs) + [verify_wave219.py](../tests/differential/verify_wave219.py) → [wave219_parity_report.json](../mapping/wave219_parity_report.json) (**`10/10 PASS`, `EXIT 0`**) :
  - `voronoi_position_f1` (décalé `+0.5` pour couvrir `z < 0`) : **`0.0`** (`[0.676909, 0.812713, 0.357187]` vs `[0.676909, 0.812714, 0.357187]`).
  - `voronoi_n_sphere_radius` : **`0.0`** bit-exact (`0.339053`).
  - `ramp_bspline_mid` / `ramp_cardinal_mid` / `ramp_bspline_edge` : **`0.0`** bit-exact (`tol = 2e-3`).
  - `noise_4d_fbm` : **`3.4e-5`** · `noise_multifractal` : **`1.5e-4`** · `noise_ridged_multifractal` : **`4.4e-5`** · `noise_hybrid_multifractal` : **`1.18e-4`** · `noise_hetero_terrain` : **`2e-5`** (`tol = 5e-4`).
- **Cumul nœuds/modes procéduraux Cycles (`W206 + W207 + W210 + W215 + W216 + W218 + W219`)** : **`53/53 PASS`**.
- **Suite lib** : `cargo test -p aether_render --all-features --lib --quiet` → **`32/32 PASS` (`7,93 s`, `0` avertissement)**.

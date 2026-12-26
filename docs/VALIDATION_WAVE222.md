# Validation Wave 222 — `MixColor` (19 modes), `MapRange` modes, `TexVoronoi` `Randomness` & `ColorRamp` `HSV`/`HSL`

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, OpenEXR 32 bits, `BOX`, `use_adaptive_sampling = False`).
- **Implémentation** : helpers WGSL à la demande hors `procedural.wgsl` (`MIX_BLEND_WGSL`, `MAP_RANGE_EXTRA_WGSL`, `VORONOI_RAND_WGSL`, `RAMP_HSV_WGSL`) dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) et [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) — zéro régression de signature ni du cache AMDVLK. Correction exacte `blenkernel/intern/colorband.cc:475-547` : évaluation droite→gauche de `colorband_hue_interp` (`CW`/`CCW`).
- **Vérification différentielle** : [wave222_mix_ramp_voronoi.rs](../crates/aether_render/examples/wave222_mix_ramp_voronoi.rs) + [verify_wave222.py](../tests/differential/verify_wave222.py) → [wave222_parity_report.json](../mapping/wave222_parity_report.json) (**`15/15 PASS`, `EXIT 0`**) :
  - `mix_multiply`, `mix_screen`, `mix_overlay`, `mix_soft_light`, `mix_difference`, `mix_color_dodge`, `mix_hue` : **tous `0.0` bit-exact** (`tol = 5e-4`).
  - `map_stepped`, `map_smoothstep`, `map_smootherstep` : **tous `0.0` bit-exact** (`tol = 5e-4`).
  - `voronoi_randomness_035` : **`3.1e-5`** (`0.528717` vs `0.528748`).
  - `ramp_hsv_near`, `ramp_hsv_far`, `ramp_hsl_cw`, `ramp_hsl_ccw` : **tous `0.0` bit-exact** (`tol = 2e-3`).
- **Cumul nœuds/modes procéduraux Cycles (`W206 + W207 + W210 + W215 + W216 + W218 + W219 + W222`)** : **`68/68 PASS`**.
- **Suite lib** : `cargo test -p aether_render --all-features --lib --quiet` → **`34/34 PASS` (`7,92 s`, `0` avertissement)**.

# Validation Wave 223 — `TexNoise` `1D`/`2D`/`unnormalized`, `TexVoronoi` `2D` & `TexGradient` complets

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, OpenEXR 32 bits, `BOX`, `use_adaptive_sampling = False`).
- **Implémentation** : helpers WGSL à la demande hors `procedural.wgsl` (`NOISE_DIMS_WGSL`, `VORONOI_2D_WGSL`) dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) et [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) — zéro régression de signature ni du cache AMDVLK.
- **Vérification différentielle** : [wave223_dims_and_gradients.rs](../crates/aether_render/examples/wave223_dims_and_gradients.rs) + [verify_wave223.py](../tests/differential/verify_wave223.py) → [wave223_parity_report.json](../mapping/wave223_parity_report.json) (**`8/8 PASS`, `tol = 5e-4`, `EXIT 0`**) :
  - `noise_1d_fbm` : **`0.0` bit-exact** (`0.456937`) · `noise_2d_fbm` : **`1e-5`** · `noise_3d_unnormalized` : **`1.15e-4`**.
  - `voronoi_2d_f1` (`Randomness=0.7`) : **`5e-6`** · `voronoi_2d_f2` : **`1.4e-5`**.
  - `gradient_quadratic` : **`0.0` bit-exact** · `gradient_diagonal` : **`1.2e-5`** · `gradient_quadratic_sphere` : **`2e-5`**.
- **Cumul nœuds/modes procéduraux Cycles (`W206 + W207 + W210 + W215 + W216 + W218 + W219 + W222 + W223`)** : **`76/76 PASS`**.
- **Suite lib** : `cargo test -p aether_render --all-features --lib --quiet` → **`34/34 PASS` (`7,89 s`, `0` avertissement)**.
- **Recomptage disque exact post-W223** : **`119` rapports non-Codex, `667/667 PASS`, `0` échec**.

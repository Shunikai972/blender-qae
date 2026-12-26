# Validation Wave 226 — `TexWhiteNoise` `1D`–`4D` `Color`, `TexVoronoi` `1D` complet & `TexNoise` `4D` `Color`+`Distortion`

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, OpenEXR 32 bits, `BOX`, `use_adaptive_sampling = False`).
- **Implémentation** : helpers WGSL à la demande hors `procedural.wgsl` (`WHITE_NOISE_EXT_WGSL`, `VORONOI_1D_WGSL`, `NOISE_4D_COLOR_WGSL`) dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) et [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs).
- **Vérification différentielle** : [wave226_whitenoise_v1d_n4dc.rs](../crates/aether_render/examples/wave226_whitenoise_v1d_n4dc.rs) + [verify_wave226.py](../tests/differential/verify_wave226.py) → [wave226_parity_report.json](../mapping/wave226_parity_report.json) (**`10/10 PASS`, `tol = 5e-4`, `EXIT 0`**) :
  - `wn_1d_color`, `wn_2d_color`, `wn_3d_color`, `wn_4d_color` (sur coordonnée binaire exacte `(0.25, 0.5, 0.75)`) : **tous `0.0` bit-exact**.
  - `voronoi_1d_f1`, `voronoi_1d_f2`, `voronoi_1d_dte`, `voronoi_1d_smooth`, `voronoi_1d_nsphere` : **tous `0.0` bit-exact**.
  - `noise_4d_color_dist` : **`5.4e-5`** (`[0.494124, 0.361316, 0.425747]` vs `[0.49407, 0.361314, 0.425757]`).
- **Cumul nœuds/modes procéduraux Cycles (`W206–W226`)** : **`116/116 PASS`**.
- **Suite lib** : `cargo test -p aether_render --all-features --lib --quiet` → **`34/34 PASS` (`8,03 s`, `0` avertissement)**.
- **Recomptage disque exact post-W226** : **`122` rapports non-Codex, `707/707 PASS`, `0` échec**.

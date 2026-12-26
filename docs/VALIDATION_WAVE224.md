# Validation Wave 224 — `MixColor` (`19/19`), `TexVoronoi` `2D` complet, `TexNoise` `4D` (5 types) & `TexBrick` `Fac`

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, OpenEXR 32 bits, `BOX`, `use_adaptive_sampling = False`).
- **Implémentation** : extension sur place des helpers WGSL à la demande hors `procedural.wgsl` (`NOISE_TYPES_WGSL`, `VORONOI_2D_WGSL` sans récursion WGSL, `TexBrick` prise optionnelle `"Output Mode"` pour `Fac`) dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs).
- **Vérification différentielle** : [wave224_complete_mix_v2d_n4d.rs](../crates/aether_render/examples/wave224_complete_mix_v2d_n4d.rs) + [verify_wave224.py](../tests/differential/verify_wave224.py) → [wave224_parity_report.json](../mapping/wave224_parity_report.json) (**`19/19 PASS`, `tol = 5e-4`, `EXIT 0`**) :
  - `12` derniers modes `MixColor` (`MIX`, `DARKEN`, `BURN`, `LIGHTEN`, `ADD`, `LINEAR_LIGHT`, `EXCLUSION`, `SUBTRACT`, `DIVIDE`, `SATURATION`, `COLOR`, `VALUE`) : **tous `0.0` bit-exact** (**`19/19` `MixColor` vérifiés `0.0`**).
  - `voronoi_2d_dte` : **`6.5e-5`** · `voronoi_2d_smooth_f1` : **`7e-6`** · `voronoi_2d_nsphere` : **`0.0`**.
  - `noise_4d_ridged` : **`6.6e-5`** · `noise_4d_hybrid` (décalé `+1.0` pour vérifier `-0.01594`) : **`1.4e-5`** · `noise_4d_hetero` : **`5.3e-5`**.
  - `brick_fac_mortar` : **`0.0`**.
- **Cumul nœuds/modes procéduraux Cycles (`W206–W224`)** : **`95/95 PASS`**.
- **Régression & suite lib** : `verify_wave223.py` **`8/8 PASS` (`EXIT 0`)** · `cargo test -p aether_render --all-features --lib --quiet` → **`34/34 PASS` (`7,89 s`, `0` avertissement)**.
- **Recomptage disque exact post-W224** : **`120` rapports non-Codex, `686/686 PASS`, `0` échec**.

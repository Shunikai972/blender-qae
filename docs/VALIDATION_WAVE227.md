# Validation Wave 227 — `TexVoronoi` `4D` complet (`F1`/`F2`/`DTE`/`SMOOTH_F1`/`N_SPHERE_RADIUS`/`Color`/`Position`)

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, OpenEXR 32 bits, `BOX`, `use_adaptive_sampling = False`).
- **Implémentation** : helper WGSL à la demande hors `procedural.wgsl` (`VORONOI_4D_WGSL`, boucles aplaties `81`/`625` sans tableau dynamique, `hash_pcg4d_i` de `util/hash.h:63-76`, division `pos / scale` de `svm/voronoi.h:989`) dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) et [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs).
- **Vérification différentielle** : [wave227_voronoi_4d.rs](../crates/aether_render/examples/wave227_voronoi_4d.rs) + [verify_wave227.py](../tests/differential/verify_wave227.py) → [wave227_parity_report.json](../mapping/wave227_parity_report.json) (**`7/7 PASS`, `tol = 5e-4`, `EXIT 0`**) :
  - `voronoi_4d_f1` (`Randomness=0.8`) : **`8e-6`** · `voronoi_4d_f2` : **`6e-6`** · `voronoi_4d_dte` : **`1.7e-5`** · `voronoi_4d_smooth` : **`4e-6`**.
  - `voronoi_4d_nsphere` : **`0.0` bit-exact** · `voronoi_4d_color` : **`0.0` bit-exact** · `voronoi_4d_position` (décalé `+0.5`) : **`0.0` bit-exact**.
- **Couverture `TexVoronoi` cumulée** : **`1D`, `2D`, `3D` et `4D` × les 5 features + `Color` + `Position` + `Randomness` + 4 métriques vérifiés (`0.0`–`7.2e-5`)**.
- **Cumul nœuds/modes procéduraux Cycles (`W206–W227`)** : **`123/123 PASS`**.
- **Suite lib** : `cargo test -p aether_render --all-features --lib --quiet` → **`34/34 PASS` (`7,99 s`, `0` avertissement)**.
- **Recomptage disque exact post-W227** : **`123` rapports non-Codex, `714/714 PASS`, `0` échec**.

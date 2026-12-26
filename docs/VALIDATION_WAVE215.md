# Validation Wave 215 — 8 modes SVM/procéduraux Cycles supplémentaires (`tree.rs`)

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, OpenEXR 32 bits, `BOX`, `use_adaptive_sampling = False`).
- **Implémentation** : helpers WGSL à la demande hors `procedural.wgsl` (`MAPPING_EXTRA_WGSL`, `VORONOI_METRIC_WGSL`) dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) et [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) — préservation du cache disque AMDVLK et des signatures existantes (sockets optionnels `Rotation`, `Detail`/`Roughness`/`Lacunarity`, `Metric`/`Exponent`, `Vector2`).
- **Vérification différentielle** : [wave215_cycles_modes.rs](../crates/aether_render/examples/wave215_cycles_modes.rs) + [verify_wave215.py](../tests/differential/verify_wave215.py) → [wave215_parity_report.json](../mapping/wave215_parity_report.json) (**`8/8 PASS`, `tol = 5e-4`, `EXIT 0`**) :
  - `mapping_point_rot` : **`1.6e-5`** (`euler_to_transform`, `util/transform.h:236-260`).
  - `noise_fbm_custom` : **`4.1e-5`** (`Detail=4.5, Roughness=0.65, Lacunarity=2.3`).
  - `voronoi_manhattan_f1` : **`7.2e-5`** · `voronoi_chebychev_f1` : **`2.2e-5`**.
  - `voronoi_minkowski_f2` : **`5.1e-5`** (`Exponent=1.5`) · `voronoi_manhattan_f2` : **`7.2e-5`**.
  - `vector_math_dot` : **`0.0`** (`0.86`) · `vector_math_cross` : **`0.0`** (`[0.24, 0.02, 0.0]`).
- **Cumul nœuds/modes procéduraux Cycles (`W206 + W207 + W210 + W215`)** : **`32/32 PASS`**.
- **Suite lib** : `cargo test -p aether_render --all-features --lib --quiet` → **`31/31 PASS` (`7,93 s`, `0` avertissement)**.

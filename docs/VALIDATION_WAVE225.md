# Validation Wave 225 — `TexGabor` `3D` (`Value`/`Phase`/`Intensity`), `TexVoronoi` `2D` `Color`/`Position` & `TexWave` axes

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, OpenEXR 32 bits, `BOX`, `use_adaptive_sampling = False`).
- **Implémentation** : helper WGSL à la demande hors `procedural.wgsl` (`GABOR_EXT_WGSL`, réutilisant `hash_uint4` de `NOISE_TYPES_WGSL`) + `voronoi_2d_out` dans `VORONOI_2D_WGSL` ([tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs), [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs)).
- **Vérification différentielle** : [wave225_gabor3d_v2d_wave.rs](../crates/aether_render/examples/wave225_gabor3d_v2d_wave.rs) + [verify_wave225.py](../tests/differential/verify_wave225.py) → [wave225_parity_report.json](../mapping/wave225_parity_report.json) (**`11/11 PASS`, `tol = 5e-4`, `EXIT 0`**) :
  - `gabor_2d_phase` : **`3.1e-5`** · `gabor_2d_intensity` : **`9e-6`**.
  - `gabor_3d_value` : **`9e-6`** · `gabor_3d_phase` : **`2e-5`** · `gabor_3d_intensity` : **`1.8e-5`**.
  - `voronoi_2d_color` : **`0.0` bit-exact** · `voronoi_2d_position` : **`0.0` bit-exact**.
  - `wave_bands_y` : **`2.6e-5`** · `wave_bands_diagonal` : **`2e-5`** · `wave_rings_z` : **`2.6e-5`** · `wave_rings_spherical` : **`3.5e-5`**.
- **Cumul nœuds/modes procéduraux Cycles (`W206–W225`)** : **`106/106 PASS`**.
- **Suite lib** : `cargo test -p aether_render --all-features --lib --quiet` → **`34/34 PASS` (`8,00 s`, `0` avertissement)**.
- **Recomptage disque exact post-W225** : **`121` rapports non-Codex, `697/697 PASS`, `0` échec**.

# Validation Wave 220 — Capsules vélocité analytiques & binning spatial écran (`sparse_points.rs`)

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, archive liquide Mantaflow `OPENVDB` `PointDataGrid` réelle 2 frames lue par `aether_io::vdb_dense::read_point_data_grid` d'A4).
- **Implémentation** : [sparse_points.rs](../crates/aether_render/src/gpu/sparse_points.rs) (`#![forbid(unsafe_code)]`, 100 % rétrocompatible avec `W214`) :
  - `GpuVelocityPointCloud` (`32 o/pt` : position, norme vitesse, vecteur vitesse) — aucune expansion dense `side³`.
  - `render_sparse_point_capsules_gpu` : intersection analytique rayon-capsule (corps cylindrique + calottes hémisphériques, repli sphère exact lorsque `|seg| < 1e-5`), binning spatial écran `16×16` borné par `max_tile_refs`, ombres solaires BVH et composition profondeur `Rgba32Float`, verrou `vulkan_submit_lock()`.
- **Vérification unitaire + benchmark RX 6600** :
  - `wave220_capsules_tile_binning_matches_spheres_and_streaks` : **`PASS` (`0,25 s`)**, `max_err_vs_sph = 0.00e0`, étirement `261 → 754` pixels touchés.
  - Stress **`16 384` capsules** @ `512×288` sur AMD Radeon RX 6600 : **`gpu = 3,67 ms`** (`bin = 14,22 ms` debug, `27 411` références de tuiles, `max_tile = 172`, `638 540` o VRAM, `54 663` pixels touchés) + rejet budget validé.
  - `cargo test -p aether_render --all-features --lib --quiet` : **`33/33 PASS` (`7,92 s`, `0` avertissement)**.
- **Vérification différentielle Mantaflow** : [wave220_sparse_capsules.rs](../crates/aether_render/examples/wave220_sparse_capsules.rs) + [verify_wave220.py](../tests/differential/verify_wave220.py) → [wave220_parity_report.json](../mapping/wave220_parity_report.json) (**`5/5 PASS`, `EXIT 0`**) :
  - `capsules_zero_shutter_match_spheres` : **`0.0`** bit-exact (`tol = 1e-5`).
  - `mantaflow_velocity_streak_elongation` : **`1 149 → 1 651` pixels** (`max_speed = 1,7457`).
  - `capsules_bvh_sun_shadow_occluded` : **`0.0`** bit-exact.
  - `capsules_depth_composite_fg_and_bg` : **`0.0` / `0.0`** bit-exact.
  - `capsules_tile_ref_budget_rejected` : **`true`** (`26 992` o VRAM, `bin = 0,61 ms`, `gpu = 2,08 ms`).

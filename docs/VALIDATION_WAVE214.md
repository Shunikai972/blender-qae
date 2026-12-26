# Validation Wave 214 — Rendu GPU OpenVDB `PointDataGrid` (`sparse_points.rs`)

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, bake Mantaflow liquide `OPENVDB` 2 frames + binding `openvdb`).
- **Implémentation** : [sparse_points.rs](../crates/aether_render/src/gpu/sparse_points.rs) (`#![forbid(unsafe_code)]`, `pub mod sparse_points;` dans `gpu.rs`), consommant directement `aether_io::vdb_dense::read_point_data_grid` d'A4 (`iter_points()` + colonne `particles_velocity`/`velocity`, **zéro expansion `side³`**, packing LE `16 o/particule`, budget séparé `GpuPointBudget`, intersection analytique rayon-sphère, ombres solaires BVH via `build_occ_bvh` partagé avec `sparse_vdb.rs`, composition profondeur `Rgba32Float`, `vulkan_submit_lock()`).
- **Vérification différentielle** : [wave214_sparse_points.rs](../crates/aether_render/examples/wave214_sparse_points.rs) + [verify_wave214.py](../tests/differential/verify_wave214.py) → [wave214_parity_report.json](../mapping/wave214_parity_report.json) (**`6/6 PASS`, `EXIT 0`**) :
  - `pointdata_count_and_bounds_match_blender` : **`644`** particules, **`10 304 o`** GPU, `bmin_err = 0.04995`, `bmax_err = 0.05567` (sous le demi-voxel).
  - `pointdata_gpu_spheres_visible` : **`835`** pixels, `mean1 = [0.3049, 0.1248, 0.4714]` (bleu dominant à `speed_scale = 0.45`).
  - `pointdata_frame2_velocity_color_ramp` : `max_speed1 = 0.8728` → `max_speed2 = 1.7457`, décalage rouge **`+0.3051`**.
  - `pointdata_bvh_sun_shadow_blocks_light` : `shadow_mean = [0.0, 0.0, 0.0]`.
  - `pointdata_depth_composite_fg_and_bg` : `fg_err = 0.0`, `bg_leak_err = 0.0`.
  - `pointdata_budget_and_buffer_rejects` : refus propres (`max_points`, `max_gpu_bytes`, `bg` incohérents).

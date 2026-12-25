# Validation Wave 155 — Cuisson `IrradianceVolume`, pistes `Xform` animées Alembic Ogawa & parité Cycles Vulkan (`Emission` + `VolumeAbsorption`)

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Composants livrés (pur Rust, `#![forbid(unsafe_code)]`)** :
  1. **Cuisson de grille 3D de sondes L1 SH depuis la géométrie de scène** (`IrradianceVolume::bake_from_scene_tris` dans [irradiance_volume.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/irradiance_volume.rs)) : lancer de rayons sphère de Fibonacci (`aether_math::ray_triangle_intersect`), projection SH L1, envoi direct vers le compute shader Vulkan (`aether_render --all-features` **`18/18 PASS`** sur **AMD Radeon RX 6600**).
  2. **Lecteur pur Rust des pistes `Xform` `.vals` `4×4` `f64` animées Alembic Ogawa** (`import_alembic_ogawa_xforms` dans [alembic_seq.rs](file:///<AETHER_ROOT>/crates/aether_io/src/alembic_seq.rs), [wave155_abc_xform.rs](file:///<AETHER_ROOT>/crates/aether_io/examples/wave155_abc_xform.rs)).
  3. **Comparaison numérique live Cycles EXR float32 vs Vulkan GPU `render_gpu_shader_trees_hdr`** ([wave155_cycles_cmp.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave155_cycles_cmp.rs)).
- **Tests différentiels live** ([verify_wave155.py](file:///<AETHER_ROOT>/tests/differential/verify_wave155.py), [wave155_parity_report.json](file:///<AETHER_ROOT>/mapping/wave155_parity_report.json)) : **`3/3 PASS`** :
  - `alembic_ogawa_xform_5frame_track` : **`max_err = 0.0`** (IEEE-754 exact sur les 5 images exportées par `wm.alembic_export`).
  - `cycles_vulkan_emission_linear_radiance` : `[0.5, 1.0, 2.0]` vs `[0.5, 1.0, 2.0]`, **`max_err = 0.0`**.
  - `cycles_vulkan_volume_absorption_beer_lambert` : `[0.325981, 0.496301, 0.755611]` vs `[0.326216, 0.496525, 0.755747]`, **`max_err = 2.35e-4`**.
- **Tests Cargo ciblés** : `aether_render --all-features` **`18/18 PASS`**, `aether_io` **`48/48 PASS`**, `0` avertissement.

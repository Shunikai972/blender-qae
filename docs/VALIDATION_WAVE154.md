# Validation Wave 154 — Volume d'irradiance L1 SH multi-sondes Vulkan & lecteur séquences/courbes Alembic Ogawa

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Composants livrés (pur Rust, `#![forbid(unsafe_code)]`)** :
  1. **Volume d'irradiance 3D multi-sondes L1 SH + accumulation temporelle sensible à la profondeur** ([irradiance_volume.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/irradiance_volume.rs), [gpu.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu.rs)) :
     - Grille 3D `(nx, ny, nz)` de `ShIrradianceProbe` avec interpolation trilinéaire en WGSL compute et mélange temporel avec rejet automatique sur discontinuité de profondeur.
     - Validé en direct sur **AMD Radeon RX 6600 Vulkan** (`gpu_irradiance_volume_trilinear_and_temporal_reject`) : `aether_render --all-features` **`17/17 PASS`** (`0` avertissement).
  2. **Lecteur pur Rust multi-images `PolyMesh`, `Curves` et `Points` Alembic Ogawa** ([alembic_seq.rs](file:///<AETHER_ROOT>/crates/aether_io/src/alembic_seq.rs), [wave154_abc_seq.rs](file:///<AETHER_ROOT>/crates/aether_io/examples/wave154_abc_seq.rs)) :
     - Test différentiel [verify_wave154.py](file:///<AETHER_ROOT>/tests/differential/verify_wave154.py) ([wave154_parity_report.json](file:///<AETHER_ROOT>/mapping/wave154_parity_report.json)) contre `bpy.ops.wm.alembic_export` de Blender 5.2.2 LTS : **`2/2 PASS`** :
       - `alembic_ogawa_polymesh_5frame_shapekey_sequence` : `5` images lues, `max_x = [1.0, 1.3125, 2.0, 2.6875, 3.0]`.
       - `alembic_ogawa_3d_poly_curve_decode` : `curve_seqs = 1`, `nVertices = [3]`, `[[0,0,0],[1,2,3],[4,5,6]]`, **`max_err = 0.0`**.
- **Tests** : `aether_render --all-features` **`17/17 PASS`**, `aether_io` **`48/48 PASS`**, `0` avertissement.

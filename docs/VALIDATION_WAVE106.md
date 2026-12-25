# VALIDATION_WAVE106 — OpenVDB `Tree_half_5_4_3` (binary16) et tuiles de fond non nulles

- **Date** : 2026-12-24
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_io/src/exr.rs` : exposition `pub fn f16_bits_to_f32`.
  - `crates/aether_io/src/vdb_dense.rs` : support de `Tree_half_5_4_3` (2 octets/voxel) en plus de `Tree_float_5_4_3` (4 octets/voxel), détection et propagation des valeurs uniformes de fond non nulles (`DenseGrid::background`), test unitaire `half_scalar_and_nonzero_background_decode`.
- **Non-régression** : `verify_wave84.py` (`openvdb_signed_roots` + `volume_surface`) rejoué.

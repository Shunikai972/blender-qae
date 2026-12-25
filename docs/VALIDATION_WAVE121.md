# VALIDATION_WAVE121

## Objectif
Implémenter un décodeur **Blosc1 (`BLOSC_MEMCPYED`, `BLOSC_DOSHUFFLE`, `BLOSC_DO_LZ4`)** en pur Rust (`#![forbid(unsafe_code)]`, réutilisant `usdc::lz4_decompress_block`) pour lire les caches **OpenVDB v225 Mantaflow `BLOSC` par défaut** de Blender 5.2.2 LTS sans aucune bibliothèque externe.

## Fichiers modifiés / créés
- `crates/aether_io/src/usdc.rs` (`lz4_decompress_block` → `pub(crate)`)
- `crates/aether_io/src/blosc.rs` (nouveau : `blosc_decompress`, unshuffle par `typesize`, flux simple et multi-split)
- `crates/aether_io/src/vdb_dense.rs` (`comp=0..=7`, `blosc_on = (comp & 4) != 0`)
- `crates/aether_io/src/lib.rs` (`pub mod blosc; pub use blosc::blosc_decompress;`, ré-export `alembic` préservé)
- `crates/aether_io/examples/wave121_blosc.rs` (nouveau)
- `tests/differential/verify_wave121.py` (nouveau)
- `mapping/wave121_parity_report.json` (nouveau)

## Résultats (`python tests/differential/verify_wave121.py` — **2/2 PASS**, `EXIT=0`)
- `openvdb_v225_blosc_lz4_shuffle_f32_matches_zip` : `dims = [16, 16, 16]`, `voxel_size = 0.125`, `nonzero = 501`, **`max_mag = 8.77392`** === `zip32` (`8.77392`, **écart `0.0`**).
- `openvdb_v225_blosc_lz4_shuffle_f16_matches_zip` : `dims = [16, 16, 16]`, `voxel_size = 0.125`, `nonzero = 501`, **`max_mag = 8.77318`** vs `zip32` (`8.77392`, écart `7.4e-4` exact binary16).

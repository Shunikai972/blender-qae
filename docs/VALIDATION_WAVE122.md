# VALIDATION_WAVE122

## Objectif
1. Étendre le décodeur **Blosc1 pure-Rust** (`crates/aether_io/src/blosc.rs`) à `read_dense_grid` (`Tree_float_5_4_3` / `Tree_half_5_4_3`, `v224`/`v225`, `comp=0..=7`) pour décoder les grilles scalaires **`density`** par défaut des caches Mantaflow Blender 5.2.2 LTS.
2. Ajouter un lecteur **OpenEXR v2 tiled** (`0x200`) et inspecteur `deep` (`0x800`) en pur Rust (`crates/aether_io/src/exr_tiled.rs`).
3. Ajouter le **ray-marching volumétrique hétérogène 3D sur GPU Vulkan** (`GpuVolume`, `render_gpu_pathtrace_with_volume`, `@binding(4) vol_data`) dans `crates/aether_render/src/gpu/pathtrace.rs` (24 pas avec jitter PCG32, transmittance Beer–Lambert et diffusion simple ombrée).

## Fichiers modifiés / créés
- `crates/aether_io/src/vdb_dense.rs` (`read_dense_grid` : `v224`/`v225`, `comp=0..=7`, `BLOSC` + `ZIP + ACTIVE_VALUES`)
- `crates/aether_io/src/exr_tiled.rs` (nouveau + test unitaire `decodes_synthetic_tiled_uncompressed_rgba_f32_exr`)
- `crates/aether_io/src/lib.rs` (ré-exports `exr_tiled` + `exr_rle` préservé)
- `crates/aether_io/examples/wave122_scalar.rs` (nouveau)
- `crates/aether_render/src/gpu/pathtrace.rs` (`GpuVolume`, `render_gpu_pathtrace_with_volume`, test GPU volume hétérogène)
- `tests/differential/verify_wave122.py` (nouveau)
- `mapping/wave122_parity_report.json` (nouveau)

## Résultats
- `cargo test -p aether_io --quiet` : **`41/41 PASS`** (`0` erreur, `0` avertissement).
- `cargo test -p aether_render --features vulkan --quiet` : **`5/5 PASS`** (`0` erreur, `0` avertissement, AMD Radeon RX 6600).
- `python tests/differential/verify_wave122.py` : **`1/1 PASS`** (`EXIT=0`) — `density` Mantaflow `BLOSC` (`dims=[16,16,16], nonzero=524, max=0.99682`) === `ZIP` (`nonzero=524, max=0.99682`, écart **`0.0`**).

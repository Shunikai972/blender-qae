# AETHER · Validation de la vague 138

## Liaison différentielle des 7 derniers sous-systèmes (`34/34` liés, `7/7 PASS`)

- **Nouveaux fichiers** : `crates/aether_io/src/svg_freestyle.rs` (`extract_silhouette_and_crease_segments`), `crates/aether_mcp/examples/wave138_subsystems.rs`, `crates/aether_ui/examples/wave138_font.rs`, `tests/differential/verify_wave138.py`, `mapping/wave138_parity_report.json`.
- **Tests Cargo** : `aether_io` **`47/47 PASS`** (`45+2`).
- **Sous-systèmes décomposés (`tools/decompose_subsystems.py`)** : **`34 / 34`** avec rapport différentiel lié.

## Résultats (`mapping/wave138_parity_report.json` — `7/7 PASS`)

- `asset_system_real_blender_cats_txt` : **PASS** — `blender_assets.cats.txt` officiel Blender 5.2.2 LTS (`63/63` entrées, `31` `Brushes`).
- `blendthumb_test_block_roundtrip` : **PASS** — bloc `TEST` `4×4` RGBA8 décodé et réencodé bit-exact.
- `blenfont_real_sfnt_ttf_metrics` : **PASS** — `consola.ttf` (`units_per_em=2048`, `ascender=1521`, `descender=-527`, `line_gap=350`, `advances=2638` exacts vs parser SFNT Python + `wrap_lines`).
- `cpucheck_host_simd_detection` : **PASS** (`x86_64`, `avx2=true`, `12` cœurs, `simd_w=8`).
- `freestyle_3d_cube_silhouette_crease_edges` : **PASS** (`9` arêtes visibles / `12` totales).
- `ikplugin_2bone_fabrik_vs_blender_ik` : **PASS** (`max_err = 3.84e-5` vs contrainte `IK` live Blender 5.2.2 LTS).
- `shader_fx_blur_glow_colorize_exact` : **PASS** (`max_err = 4.96e-8` + `Pixelate` exact).

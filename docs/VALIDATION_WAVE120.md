# VALIDATION_WAVE120

## Objectif
Accélérer le **Path Tracer compute Vulkan** (`crates/aether_render/src/gpu/pathtrace.rs`) avec un **BVH binaire itératif GPU** (`32`-byte `BvhNode`, pile `32`, séparation médiane sur l'axe le plus long, traversée avant-arrière, `occluded_scene` sortie anticipée pour les rayons d'ombre) — pur Rust `#![forbid(unsafe_code)]`.

## Fichiers modifiés / créés
- `crates/aether_render/src/gpu/pathtrace.rs` (`build_gpu_bvh`, `@binding(3) bvh`, `hit_aabb`, `trace_scene` BVH, `occluded_scene`)
- `crates/aether_render/Cargo.toml` (`[[example]] wave120_bvh`)
- `crates/aether_render/examples/wave120_bvh.rs` (nouveau benchmark 200 cubes + sol = `2 412` triangles)

## Résultats (AMD Radeon RX 6600, Vulkan `wgpu 24.0.5`)
- `cargo test -p aether_render --features vulkan --quiet` : **5/5 PASS** (`0` erreur, `0` avertissement).
- `wave120_bvh` (`2 412` triangles, `256×192`, `16` SPP, `4` rebonds, DOF actif) : **`298.92 ms`**, `49 152 / 49 152` pixels non noirs.
- Replay `python tests/differential/verify_wave117.py` (BVH vs Cycles CPU) : **`4/4 PASS`**, valeurs identiques au bit près à la vague 117 (`cube_rgb=[0.33694,0.12925,0.1611]`, `floor_lit=[0.47251,0.56423,0.7527]`, `floor_shadow=[0.26416,0.35388,0.5371]`, `noise1=0.07427`, `noise32=0.02175`).

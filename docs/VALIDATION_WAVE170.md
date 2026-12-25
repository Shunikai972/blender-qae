# VALIDATION — Wave 170

## Scope
EEVEE Next-style **multi-pass participating-media volumetrics** and **depth/normal-guided temporal accumulation + 3×3 joint bilateral spatial denoise** running on Vulkan GPU (`wgpu 24.0.5`, `#![forbid(unsafe_code)]`), integrated into `VulkanViewport::render_with_eevee_stack_full`.

## Files Created / Modified
- Created `crates/aether_render/src/gpu/volumetrics.rs`:
  - `VOLUMETRICS_WGSL` (`run_gpu_volumetrics`): analytic Beer-Lambert transmittance + exponential height-fog density falloff + Henyey-Greenstein phase scattering (`phase_hg`).
  - `TEMPORAL_BILATERAL_WGSL` (`run_gpu_temporal_bilateral_denoise`): 3×3 joint bilateral edge-preserving spatial denoise (depth, normal⁴, and color weights) + depth- and normal-guided temporal EMA accumulation rejecting disocclusions cleanly.
- Modified `crates/aether_render/src/gpu.rs` (exported `pub mod volumetrics;`).
- Modified `crates/aether_render/src/gpu/viewport.rs` (added `VulkanViewport::render_with_eevee_stack_full` chaining `SSGI → IrradianceVolume → SSR → Volumetrics → Temporal+Bilateral Denoise`, plus end-to-end test in `orbit_depth_modes_perspective_and_picking`).

## Tests & Build Results
- `cargo test -p aether_render --all-features --quiet`: **21/21 PASS** (up from 19):
  - `gpu::volumetrics::tests::beer_lambert_and_hg_forward_scattering_match_analytic`: PASS (transmittance `exp(-0.5 * 2.0)` within `< 1e-3`; HG `g=0.7` forward scatter strictly brightens over isotropic `g=0.0`).
  - `gpu::volumetrics::tests::temporal_accumulation_blends_and_rejects_disocclusion`: PASS (EMA `0.25 * 1.0 + 0.75 * 0.2 = 0.4` within `< 1e-3`; depth jump `2.0 -> 5.0` rejects stale history to `1.0`).
  - `gpu::viewport::tests::orbit_depth_modes_perspective_and_picking`: PASS (full multi-pass stack executes end-to-end on AMD Radeon RX 6600 Vulkan and matches frame 1/2 deterministically).
- `cargo build --quiet -p aether_cli --features vulkan --bin aether`: EXIT `0`.
- `python tests/verify_viewport.py`: `Vulkan OK, UV/HDRI/shadows/FaceId/WorldPos/pick_face/interactive/EEVEE-SSGI-SSR OK, deterministic reset, rejected requests`.

## Known Limitations
- Analytic height-fog volumetric pass does not yet cast per-froxel volumetric shadow maps from scene geometry; offline/heterogeneous 3D voxel ray-marching with shadow rays remains in `gpu::pathtrace`.

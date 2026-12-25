# VALIDATION — Wave 174

## Scope
Pure-GPU **Edge-Avoiding À-Trous Wavelet Denoiser** (Dammertz et al. 2010, WGSL compute, `#![forbid(unsafe_code)]`) operating directly on linear HDR `GpuPathTraceHdrOutput` color, alpha, albedo, and normal guide planes with zero external executable dependency.

## Files Created / Modified
- Created `crates/aether_render/src/gpu/denoise.rs` (`AtrousConfig`, `denoise_hdr_atrous_gpu`, multi-octave ping-pong B3-spline 5×5 kernel with Dammertz `sigma_color / 2^iter` schedule, alpha preservation, and albedo/normal edge stopping).
- Modified `crates/aether_render/src/gpu.rs` (exported `pub mod denoise;`).

## Test Results
- `cargo test -p aether_render --all-features --quiet`: **22/22 PASS** (`gpu::denoise::tests::atrous_reduces_hdr_noise_and_preserves_edges` verifies `>85%` variance reduction on HDR `2.0 ± 0.25` signal while preserving sharp albedo/normal boundary across `x=7`/`x=8` and exact alpha `0.75`).
- Verified on AMD Radeon RX 6600 Vulkan (`wgpu 24.0.5`).

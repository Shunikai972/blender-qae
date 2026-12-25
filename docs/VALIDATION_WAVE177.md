# Validation — Wave 177 (EEVEE Next GPU Pipeline Caching, G-buffer Dedup, Contact Shadows & Shadowed Volumetrics)

- **GPU**: AMD Radeon RX 6600 (DiscreteGpu, Vulkan, `wgpu 24.0.5`, `#![forbid(unsafe_code)]`).
- **Verification**:
  - `cargo test -p aether_render --all-features --lib --quiet` → **24/24 PASS** (`3.30s`)
  - `cargo run -p aether_render --all-features --example wave177_eevee_perf --quiet` → EXIT `0`
  - `cargo build --quiet -p aether_cli --features vulkan --bin aether` → EXIT `0`
  - `python tests/verify_viewport.py` → `Vulkan OK, UV/HDRI/shadows/FaceId/WorldPos/pick_face/interactive/EEVEE-SSGI-SSR OK, deterministic reset, rejected requests`

## Implemented (`crates/aether_render/src/gpu/`)

- Added shared `cached_compute_pipeline` (`OnceLock<wgpu::ComputePipeline>`) in `gpu.rs` and wired it across all 7 compute modules: `ssgi.rs`, `ssr.rs`, `irradiance_volume.rs`, `denoise.rs`, `env_ibl.rs`, `volumetrics.rs` (both passes + 2 new passes), and `compositor.rs`.
- Deduplicated G-buffer rasterization inside `viewport.rs::render_with_eevee_stack_full` from **13** render passes down to **5** shared passes while preserving exact 8-bit SSGI→SSR quantization boundaries.
- Added `CONTACT_SHADOW_WGSL` (`run_gpu_contact_shadows`) and `VOLUMETRICS_SHADOWED_WGSL` (`run_gpu_volumetrics_shadowed`) in `volumetrics.rs`, validated by unit test `contact_shadows_and_volumetric_occlusion_respond_to_depth` (analytic volumetric delta `0.3555 - 0.3170 = 0.0385` exact).

## Real RX 6600 Benchmarks (`wave177_eevee_perf`)

| Metric | Value | Notes |
|---|---|---|
| `cold_eevee_ms` (`768×432`) | `1312.35 ms` | First full stack incl. shader compilation |
| `warm_eevee_ms` (`768×432`) | `1213.94 ms` | Dominant cost is per-pass CPU↔GPU `map_async` readback/re-upload (queued for GPU-resident chaining) |
| `contact_shadows_ms` (`256×144`) | `17.24 ms` | Cached pipeline |
| `shadowed_vol_ms` (`256×144`) | `17.93 ms` | Cached pipeline |

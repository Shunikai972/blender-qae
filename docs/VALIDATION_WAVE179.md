# Validation — Wave 179 (Zero-Readback GPU-Resident EEVEE Next Compute Chain)

- **GPU**: AMD Radeon RX 6600 (DiscreteGpu, Vulkan, `wgpu 24.0.5`, `#![forbid(unsafe_code)]`).
- **Verification**:
  - `cargo test -p aether_render --all-features --lib --quiet` → **24/24 PASS** (`2.81s`)
  - `cargo run -p aether_render --all-features --example wave177_eevee_perf --quiet` → EXIT `0`
  - `cargo build --quiet -p aether_cli --features vulkan --bin aether` → EXIT `0`
  - `python tests/verify_viewport.py` → `Vulkan OK, UV/HDRI/shadows/FaceId/WorldPos/pick_face/interactive/EEVEE-SSGI-SSR OK, deterministic reset, rejected requests`

## Implemented (`crates/aether_render/src/gpu/`)

- Extracted zero-readback `pub(crate) fn encode_*` pass builders in `ssgi.rs`, `irradiance_volume.rs`, `ssr.rs`, and `volumetrics.rs` (both `encode_volumetrics_pass` and `encode_temporal_bilateral_pass`).
- Rewrote `viewport.rs::render_with_eevee_stack_full` to run the entire compute chain (`SSGI → IrradianceVolume → COMBINE_QUANT_WGSL → SSR → Volumetrics → TemporalBilateral`) inside a **single `wgpu::CommandEncoder`**, **single `queue.submit`**, and **single `device.poll(Wait)`**, eliminating 4 intermediate `5.3 MB` GPU→CPU→GPU round-trips while preserving exact 8-bit SSGI→SSR quantization parity (`full1 == full2` deterministic test green).

## Real RX 6600 Before/After Benchmarks (`768×432`, `wave177_eevee_perf`)

| Metric | Wave 177 (per-pass readback) | Wave 179 (GPU-resident chain) | Speedup |
|---|---|---|---|
| `cold_eevee_ms` | `1312.35 ms` | **`536.19 ms`** | **2.45×** |
| `warm_eevee_ms` | `1213.94 ms` | **`612.20 ms`** | **1.98×** |
| `contact_shadows_ms` (`256×144`) | `17.24 ms` | `19.77 ms` | — |
| `shadowed_vol_ms` (`256×144`) | `17.93 ms` | `18.35 ms` | — |

Remaining frame time in `render_with_eevee_stack_full` is dominated by the 5 separate `render_ex` G-buffer readbacks (`Shaded`, `Normals`, `Depth`, `ObjectId`, `WorldPos`) and CPU packing into `21 MB` of upload buffers.

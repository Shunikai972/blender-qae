# Validation — Wave 183 (EEVEE Next Single-Pass `4×Rgba16Float` MRT G-Buffer + GPU `unpack2x16float`)

- **GPU**: AMD Radeon RX 6600 (DiscreteGpu, Vulkan, `wgpu 24.0.5`, `#![forbid(unsafe_code)]`).
- **Verification**:
  - `cargo test -p aether_render --all-features --lib --quiet` → **24/24 PASS** (`3.54s`).
  - `cargo run -p aether_render --all-features --example wave177_eevee_perf --quiet` → EXIT `0`.
  - Note: `cargo build -p aether_cli --features vulkan` hit a transient parallel Codex syntax edit in `crates/aether_animation/src/lib.rs:258` (outside Antigravity's perimeter; left untouched for Codex to finish).

## Implemented (`crates/aether_render/src/gpu/viewport.rs`)

- Added `mrt_pipeline` (`fragment_mrt` emitting `direct`, `normal+depth`, `world_pos+depth`, `albedo` simultaneously into **`4 × Rgba16Float`**, exact `32 B/sample` WebGPU limit — halved VRAM bandwidth vs `Rgba32Float`).
- Replaced all 5 `render_ex` G-buffer calls and `21 MB` CPU byte-packing loop inside `render_with_eevee_stack_full` with **1 shadow pass + 1 MRT pass + device-local copies (`768×8 = 6144 = 24×256` exact alignment) + `UNPACK_MRT_WGSL` (`unpack2x16float`)** inside the single `CommandEncoder` / `submit` / `poll`.

## Real RX 6600 Progression (`768×432`, `wave177_eevee_perf`)

| Wave | Architecture | `cold_eevee_ms` | `warm_eevee_ms` | Speedup vs W177 |
|---|---|---|---|---|
| W177 | 13 raster passes, per-pass readback | `1312.35 ms` | `1213.94 ms` | `1.00×` |
| W179 | 5 raster passes, GPU compute chain | `536.19 ms` | `612.20 ms` | `2.45× / 1.98×` |
| **W183** | **1 shadow + 1 `4×Rgba16Float` MRT + GPU unpack** | **`272.25 ms`** | **`377.25 ms`** | **`4.82× / 3.22×`** |

Remaining warm cost (`377.25 ms`) comes from reallocating `~80 MB` of textures/buffers per frame and transferring `21 MB` of `TemporalHistory` across PCIe (next: persistent VRAM `EeveeScratch` pool in Wave 184).

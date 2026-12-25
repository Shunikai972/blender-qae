# VALIDATION — Wave 175

## Scope
1. **2D Equirectangular HDRI Environment Importance Sampling CDF** (`crates/aether_render/src/gpu/env_ibl.rs`): sine-weighted luminance marginal/conditional CDF builder + Vulkan GPU importance-sampling integrator verified against exact hemisphere solid-angle integral.
2. **Multi-bounce GI, hard shadow occlusion, and specular highlight differential parity** for `GpuLight` (`POINT` / `SPOT` / `AREA`) in `crates/aether_render/examples/wave175_cycles_gi.rs` and `tests/differential/verify_wave175.py` against Blender 5.2.2 LTS Cycles (`float32` EXR, `BOX` filter).

## Files Created / Modified
- Created `crates/aether_render/src/gpu/env_ibl.rs` (`EnvIblCdf`, `integrate_env_irradiance_gpu`, unit test `hdri_cdf_matches_exact_irradiance_on_vulkan`).
- Modified `crates/aether_render/src/gpu.rs` (exported `pub mod env_ibl;`).
- Modified `crates/aether_render/Cargo.toml` (added `wave175_cycles_gi` example with `required-features = ["vulkan"]`).
- Created `crates/aether_render/examples/wave175_cycles_gi.rs`.
- Created `tests/differential/verify_wave175.py`.
- Created `mapping/wave175_parity_report.json`.

## Test & Parity Results
- `cargo test -p aether_render --all-features --quiet`: **23/23 PASS** (`hdri_cdf_matches_exact_irradiance_on_vulkan`: `pdf_sum = 1.0`, all 3 channels `< 2%` rel err vs exact hemisphere integral on RX 6600 Vulkan).
- `mapping/wave175_parity_report.json` (**3/3 PASS**):

| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Err / Rel Err | Tol |
|---|---|---|---:|---:|
| `cycles_vulkan_point_hard_shadow` | `[0.002992, 0.002693, 0.002394]` | `[0.001558, 0.001402, 0.001246]` | `0.00143` abs | `0.005` abs |
| `cycles_vulkan_point_metal_ggx_highlight` | `[4.581824, 3.556463, 1.550959]` | `[4.623112, 3.587648, 1.563831]` | `0.0413` (`0.90%` rel) | `2.0%` rel |
| `cycles_vulkan_cornell_red_color_bleed` | `[0.132709, 0.007252, 0.007252]` | `[0.123056, 0.006844, 0.006844]` | `0.00965` abs | `0.04` abs |

Note: `point_hard_shadow` is non-zero (`~0.002`) in both engines because indirect bounce light reflects off the underside of the `0.2`-albedo occluder back onto the floor.

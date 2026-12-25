# Validation — Wave 181 (Cycles GPU 2D HDRI CDF Importance Sampling + Veach MIS)

- **Reference**: Blender **5.2.2 LTS** (`v5.2.2`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `C:\Program Files\Blender Foundation\Blender 5.2\blender.exe`).
- **GPU**: AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`, `#![forbid(unsafe_code)]`).
- **Reports**: `mapping/wave181_parity_report.json` — **2/2 PASS** (`aether_render --all-features --lib`: **24/24 PASS**).

## Implemented (`crates/aether_render/src/gpu/pathtrace.rs`)

- Reused `env_ibl.rs::EnvIblCdf::build` (2D sine-weighted luminance marginal/conditional CDF + solid-angle PDF) packed into a single `Rgba32Float` texture **`@group(0) @binding(10) var env_cdf_tex: texture_2d<f32>`** (`.r = cond_cdf`, `.g = pdf`, `.b = marginal_cdf`, **0 extra storage buffers**, well within WebGPU's 8-SSBO limit).
- Added `env_dir_to_xy` and `sample_env_mis` (binary search over marginal & conditional CDF, uniform jitter inside texel, exact continuous solid-angle Jacobian `sin(theta_c) / max(sin_t, 1e-6)`, BVH `shadow_visibility`, Veach balance-heuristic MIS weight on both NEE and BSDF miss branches).
- Kept camera primary rays and mirror/glossy reflections (`prev_did_env_nee == false`) using bilinear `sample_env_equirect` (zero regression on `W178`/`W180`).
- Root-caused initial `1.1107×` offset (`sin(π/4) / (2/π)`) to the missing continuous solid-angle Jacobian inside `sample_env_mis` and BSDF miss MIS.

## Results (`8192 SPP` on RX 6600, `11s`)

| Check | Blender 5.2.2 LTS | Analytic | AETHER Vulkan | Max Abs Err | Tolerance | Status |
|---|---|---|---|---|---|---|
| `cycles_vulkan_env_uniform_mis` | `[0.47785, 0.31857, 0.19911]` | `[0.4800, 0.3200, 0.2000]` | `[0.47761, 0.31841, 0.19901]` | **`2.42e-4`** | `0.025` | PASS |
| `cycles_vulkan_env_hotspot_mis` | `[1.24047, 0.96230, 0.59140]` | `[1.2375, 0.9600, 0.5900]` | `[1.25131, 0.97010, 0.59515]` | **`1.08e-2`** (`0.87%` rel) | `0.08` | PASS |

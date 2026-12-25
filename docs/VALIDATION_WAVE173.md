# VALIDATION — Wave 173

## Scope
Cycles 5.2.2 LTS analytic **`POINT`**, **`SPOT`**, and **`AREA` (rectangle, `normalize=True`)** lights in `crates/aether_render/src/gpu/pathtrace.rs` and `tree.rs` (`GpuLight`, `render_gpu_shader_trees_hdr_lights`), staying within WebGPU's default `max_storage_buffers_per_shader_stage = 8` limit by packing analytic light records immediately after `em_tris` in `@group(0) @binding(8)` (starting at `p.counts.z`).

## Sources Ported
- `upstream/blender/intern/cycles/scene/light.cpp:145,177-190` (`POINT` radiant intensity `energy / (4π)`, `SPOT` `spot_smooth = 1 / ((1 - cos(spot_size/2)) * spot_blend)`, normalized `AREA` radiance `energy / (π * area)`).
- `upstream/blender/intern/cycles/kernel/light/spot.h:28-31` (`smoothstepf((cos_ang - cos_half) * spot_smooth)`).

## Files Created / Modified
- Modified `crates/aether_render/src/gpu/pathtrace.rs` (added `GpuLight`, `eval_analytic_lights`, packed light upload in `@binding(8)`, `p.counts.w = light_count`).
- Modified `crates/aether_render/src/gpu/pathtrace/tree.rs` (added `render_gpu_shader_trees_hdr_lights`).
- Modified `crates/aether_render/Cargo.toml` (added `wave173_cycles_lights` example with `required-features = ["vulkan"]`).
- Created `crates/aether_render/examples/wave173_cycles_lights.rs`.
- Created `tests/differential/verify_wave173.py`.
- Created `mapping/wave173_parity_report.json`.

## Results (`mapping/wave173_parity_report.json` — **3/3 PASS**)
| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Err | Tol |
|---|---|---|---:|---:|
| `cycles_vulkan_point_light_inverse_sq` | `[0.197667, 0.133425, 0.079067]` | `[0.197647, 0.133411, 0.079059]` | `2.03e-5` | `0.005` |
| `cycles_vulkan_spot_light_cone_blend` | `[0.270073, 0.227874, 0.168795]` | `[0.270053, 0.227857, 0.168783]` | `1.98e-5` | `0.005` |
| `cycles_vulkan_area_rect_normalized` | `[1.178411, 0.751237, 0.412444]` | `[1.179966, 0.752228, 0.412988]` | `1.55e-3` | `0.03` |

## Regressions
- `cargo test -p aether_render --all-features --quiet`: **22/22 PASS** (including Wave 174 GPU À-Trous denoiser).
- `verify_wave172.py` (`3/3`), `verify_wave169.py` (`3/3`), `verify_wave168.py` (`4/4`): all PASS.

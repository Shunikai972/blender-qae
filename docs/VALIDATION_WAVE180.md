# Validation — Wave 180 (Cycles GPU Transparent/Alpha Shadows, Secondary HDRI Reflection & `RANDOM_WALK` SSS Fresnel Fix)

- **Reference**: Blender **5.2.2 LTS** (`v5.2.2`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `C:\Program Files\Blender Foundation\Blender 5.2\blender.exe`).
- **GPU**: AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`, `#![forbid(unsafe_code)]`).
- **Reports**: `mapping/wave180_parity_report.json` — **4/4 PASS** (`aether_render --all-features --lib`: **24/24 PASS**).

## Implemented (`crates/aether_render/src/gpu/pathtrace.rs`)

- Replaced binary opaque shadow rays in `eval_analytic_lights` and sun NEE with BVH-accelerated **`shadow_visibility(orig, dir, max_t, rng) -> vec3f`** (up to 4 surfaces):
  - Deterministic `(1 - alpha * mix_w)` transmittance for `Principled BSDF` partial `Alpha` / `Weight`.
  - Colored RGB transmittance for `Transparent BSDF` (`kind == 2u`).
- Fixed double Fresnel attenuation in `trace_rw_sss` / `trace_rw_sss_rgb` when called from `Principled BSDF` (which already applies entry Fresnel via `att_spec`, matching Blender 5.2.2 LTS `subsurface_random_walk.h:117-120` and `svm/closure.h:501-503` where `RANDOM_WALK` ignores `Subsurface IOR`).
- Verified **secondary-bounce HDRI reflection** on smooth metal (`Metallic = 1.0`, `Roughness = 0.0`) against Cycles 5.2.2 LTS.
- Remaining SSS note: `RANDOM_WALK_SKIN` (`bssrdf.h:73-87`, `fourthirdA` + `sqrt(3*(1-alpha'))` radius scaling + 50% diffuse entry bounce in `subsurface.h:29-36`) requires adding `subsurface_method` to `aether_materials::ShaderNodeKind::PrincipledBsdf` (deferred until Codex finishes its parallel tracks to avoid cross-crate schema edits).

## Results

| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Abs Err | Tolerance | Status |
|---|---|---|---|---|---|
| `cycles_vulkan_hdri_metal_refl` | `[1.02382, 0.32317, 0.66314]` | `[1.02021, 0.32328, 0.66523]` | `3.61e-3` | `0.015` | PASS |
| `cycles_vulkan_sss_ior_18` | `[0.71979, 0.29701, 0.20758]` | `[0.73042, 0.27365, 0.18577]` | `2.34e-2` | `0.08` | PASS |
| `cycles_vulkan_alpha_shadow_transmit` | `[0.48000, 0.48000, 0.48000]` | `[0.48000, 0.48000, 0.48000]` | `1.53e-6` | `0.005` | PASS |
| `cycles_vulkan_transparent_colored_shadow` | `[0.16000, 0.64000, 0.40000]` | `[0.16000, 0.64000, 0.40000]` | `1.22e-6` | `0.005` | PASS |

Replayed regressions (`task-7525`, EXIT `0`): `W176 3/3`, `W171 3/3` (`sss_rgb_radius` improved `0.0703 → 0.0521`), `W166 3/3`, `W164 2/2`.

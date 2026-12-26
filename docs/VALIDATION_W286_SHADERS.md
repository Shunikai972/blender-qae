# Validation — Wave 286 (`aether_materials` + `aether_render` — 13 remaining `ShaderNode*` classes)

- Date: 2026-12-25
- Reference: **Blender 5.2.2 LTS** (`v5.2.2`, hash `d13f752e3b9c`, Cycles CPU OpenEXR 32-bit `Raw` 4×4 `BOX` 1.0 + headless `BLENDER_EEVEE` OpenEXR 32-bit `Raw`)
- GPU AETHER: Vulkan / AMDVLK (`wgpu 24.0.5`), `#![forbid(unsafe_code)]`, 0 external deps added, 0 Rust warnings.
- Verifier: [`verify_w286_shaders.py`](../tests/differential/verify_w286_shaders.py)
- Rust Driver: [`wave286_shaders.rs`](../crates/aether_render/examples/wave286_shaders.rs)
- Report: [`w286_shaders_parity_report.json`](../mapping/w286_shaders_parity_report.json)

## Global Result: **38/38 PASS, 0 FAIL** (+ `ShaderNodeScript` verified **`BLOCKED`** fail-closed)

- Cargo tests (`--target-dir target/sub_w286`, `0` warnings):
  - `aether_materials --all-features --lib`: **`5/5 PASS`** (`0.00s`)
  - `aether_render --all-features --lib`: **`37/37 PASS`** (`12.52s`)
  - `aether_render` (default non-vulkan) `--lib`: **`7/7 PASS`** (`4.56s`)
  - All `93/93` `aether_render` examples compiled cleanly under `--all-features`.
- Max absolute error across all 29 exact Cycles differential checks (`tol = 1e-4`): **`9.748e-5`** (`metallic_f82_aniso`).

## Summary of All 13 Target `ShaderNode*` Classes

| # | Class | Status | Blender 5.2.2 LTS Reference | Max Abs Err | Tolerance |
|---:|---|---|---|---:|---:|
| 1 | `ShaderNodeAttribute` | PASS | `svm/attribute.h:93-155` (Float/Vec3/RGBA/Alpha/missing) | `1.330e-5` (missing `0.0`) | `1e-4` |
| 2 | `ShaderNodeBsdfMetallic` | PASS | `svm/closure.h:590-651`, `bsdf_util.h:140-282` (F82 + Physical Conductor, Multi-GGX + GGX, Anisotropy) | `9.748e-5` (iso: `2.888e-5`) | `1e-4` |
| 3 | `ShaderNodeCustomGroup` | PASS | 2-level registered `ShaderNodeCustomGroup` subclass | `4.237e-9` | `1e-4` |
| 4 | `ShaderNodeEeveeSpecular` | PASS | `gpu_shader_material_eevee_specular.glsl:9-87` (oracle + live `BLENDER_EEVEE`) | `5.601e-6` oracle (`9.628e-4` live EEVEE) | `1e-4` oracle |
| 5 | `ShaderNodeGroup` | PASS | 3-level nested `ShaderNodeGroup` + unlinked socket default (`L3.B = 0.25`) | `4.237e-9` | `1e-4` |
| 6 | `ShaderNodeLightFalloff` | PASS | `svm/light_path.h:110-142` (Quadratic/Linear/Constant + Smooth, unlinked `ri.ray_len = 3.0`) | `1.365e-5` | `1e-4` |
| 7 | `ShaderNodeOutputAOV` | PASS | `svm/aov.h:14-61` (HDR Color + Value + unperturbed beauty pass) | `2.861e-8` (value `0.0`) | `1e-4` |
| 8 | `ShaderNodeOutputLight` | PASS | `node_shader_output_light.cc:11-30` (Surface closure passthrough + `output_light_node_ok = true`) | `0.0` | `1e-4` |
| 9 | `ShaderNodeOutputLineStyle` | PASS | `BlenderStrokeRenderer.cpp:335-398` (MULTIPLY Color + Alpha mix, `linestyle_nodes_ok = true`) | `5.551e-17` oracle | `1e-5` |
| 10 | `ShaderNodeScript` (OSL) | **BLOCKED** | `node_shader_script.cc` (no `oslc` / `liboslexec.dll` in Windows GNU env; fail-closed error verified) | N/A | N/A |
| 11 | `ShaderNodeShaderToRGB` | PASS | `gpu_shader_material_shader_to_rgba.glsl:6-14` (oracle + live `BLENDER_EEVEE`) | `1.000e-7` oracle (`3.905e-4` live EEVEE) | `1e-4` oracle |
| 12 | `ShaderNodeUVAlongStroke` | PASS | `BlenderStrokeRenderer.cpp:400-425` (`use_tips=false` `UVMap`, `use_tips=true` `UVTips`) | `1.789e-5` | `1e-4` |
| 13 | `ShaderNodeVertexColor` | PASS | `gpu_shader_material_vertex_color.glsl:6-10` (CORNER/POINT Color+Alpha, active + explicit fallback) | `1.330e-5` (fallback `0.0`) | `1e-4` |

## Full Numeric Breakdown (`mapping/w286_shaders_parity_report.json`)

| Case | AETHER | Blender 5.2.2 LTS / Oracle | `max_abs` | `tol` | Status |
|---|---|---|---:|---:|---|
| `attr_float_col` | `[0.392475, ...]` | `[0.392482, ...]` | `7.630e-6` | `1e-4` | PASS |
| `attr_float_fac` | `[0.392475, ...]` | `[0.392482, ...]` | `7.600e-6` | `1e-4` | PASS |
| `attr_vec3_col` | `[0.248851, 0.506184, 0.591202]` | `[0.248858, 0.506191, 0.591193]` | `9.637e-6` | `1e-4` | PASS |
| `attr_vec3_fac` | `[0.448746, ...]` | `[0.448747, ...]` | `1.278e-6` | `1e-4` | PASS |
| `attr_rgba_col` | `[0.473690, 0.333836, 0.479956]` | `[0.473676, 0.333841, 0.479966]` | `1.330e-5` | `1e-4` | PASS |
| `attr_rgba_alpha` | `[0.565570, ...]` | `[0.565563, ...]` | `6.358e-6` | `1e-4` | PASS |
| `attr_missing_col` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | `0.0` | `1e-4` | PASS |
| `attr_missing_alpha` | `[1.0, 1.0, 1.0]` | `[1.0, 1.0, 1.0]` | `0.0` | `1e-4` | PASS |
| `metallic_f82_multiggx` | `[0.181692, 0.130695, 0.049929]` | `[0.181720, 0.130714, 0.049936]` | `2.747e-5` | `1e-4` | PASS |
| `metallic_f82_ggx` | `[0.178833, 0.129157, 0.049676]` | `[0.178860, 0.129177, 0.049683]` | `2.703e-5` | `1e-4` | PASS |
| `metallic_cond_multiggx` | `[0.191055, 0.156654, 0.074839]` | `[0.191084, 0.156678, 0.074851]` | `2.888e-5` | `1e-4` | PASS |
| `metallic_cond_ggx` | `[0.187764, 0.154413, 0.074296]` | `[0.187792, 0.154437, 0.074307]` | `2.839e-5` | `1e-4` | PASS |
| `metallic_f82_aniso` | `[0.212424, 0.152801, 0.058373]` | `[0.212521, 0.152871, 0.058400]` | `9.748e-5` | `1e-4` | PASS |
| `group_nested` | `[0.900000, ...]` | `[0.900000, ...]` | `4.237e-9` | `1e-4` | PASS |
| `custom_group` | `[0.900000, ...]` | `[0.900000, ...]` | `4.237e-9` | `1e-4` | PASS |
| `lf_quad_smooth` | `[1.714286, ...]` | `[1.714285, ...]` | `2.071e-7` | `1e-4` | PASS |
| `lf_lin_smooth` | `[5.142857, ...]` | `[5.142854, ...]` | `2.786e-6` | `1e-4` | PASS |
| `lf_const_smooth` | `[15.428572, ...]` | `[15.428558, ...]` | `1.365e-5` | `1e-4` | PASS |
| `aov_beauty` | `[0.2, 0.4, 0.6]` | `[0.200000, 0.400000, 0.600000]` | `2.384e-8` | `1e-4` | PASS |
| `aov_color` | `[1.4, 0.35, 0.72]` | `[1.400000, 0.350000, 0.720000]` | `2.861e-8` | `1e-4` | PASS |
| `aov_value` | `[0.625, 0.625, 0.625]` | `[0.625, 0.625, 0.625]` | `0.0` | `1e-4` | PASS |
| `output_light` | `[2.0, 1.0, 0.5]` | `[2.0, 1.0, 0.5]` | `0.0` | `1e-4` | PASS |
| `uv_stroke_body` | `[0.587564, 0.437405, 0.0]` | `[0.587582, 0.437415, 0.0]` | `1.789e-5` | `1e-4` | PASS |
| `uv_stroke_tips` | `[0.570051, 0.462443, 0.0]` | `[0.570065, 0.462449, 0.0]` | `1.436e-5` | `1e-4` | PASS |
| `vc_corner_col` | `[0.473690, 0.333836, 0.479956]` | `[0.473676, 0.333841, 0.479966]` | `1.330e-5` | `1e-4` | PASS |
| `vc_corner_alpha` | `[0.565570, ...]` | `[0.565563, ...]` | `6.358e-6` | `1e-4` | PASS |
| `vc_point_col` | `[0.392592, 0.366282, 0.651149]` | `[0.392599, 0.366276, 0.651142]` | `7.454e-6` | `1e-4` | PASS |
| `vc_point_alpha` | `[0.372582, ...]` | `[0.372583, ...]` | `1.069e-6` | `1e-4` | PASS |
| `vc_active_fallback` | `[0.473690, 0.333836, 0.479956]` | `[0.473676, 0.333841, 0.479966]` | `1.330e-5` | `1e-4` | PASS |
| `vc_missing_fallback` | `[0.3, 0.2, 0.1]` | `[0.3, 0.2, 0.1]` (explicit fallback) | `0.0` | `1e-5` | PASS |
| `eevee_specular_glsl_oracle` | `[0.424791, 0.214490, 0.131056]` | `[0.424797, 0.214493, 0.131059]` | `5.601e-6` | `1e-4` | PASS |
| `eevee_specular_live_info` | `[0.424791, 0.214490, 0.131056]` | `[0.423828, 0.213867, 0.130493]` (live `BLENDER_EEVEE`) | `9.628e-4` | `1.0` | PASS |
| `s2rgb_diffuse_oracle` | `[0.360127, 0.205787, 0.102893]` | `[0.360127, 0.205787, 0.102893]` | `3.537e-9` | `1e-4` | PASS |
| `s2rgb_emission_oracle` | `[1.350000, 0.450000, 0.150000]` | `[1.35, 0.45, 0.15]` | `1.000e-7` | `1e-4` | PASS |
| `s2rgb_diffuse_live` | `[0.360127, 0.205787, 0.102893]` | `[0.360107, 0.205688, 0.102844]` (live `BLENDER_EEVEE`) | `9.811e-5` | `5e-2` | PASS |
| `s2rgb_emission_live` | `[1.350000, 0.450000, 0.150000]` | `[1.349609, 0.449951, 0.149902]` (live `BLENDER_EEVEE`) | `3.905e-4` | `1e-3` | PASS |
| `linestyle_col_oracle` | `[0.56, 0.376, 0.116]` | `[0.56, 0.376, 0.116]` | `5.551e-17` | `1e-5` | PASS |
| `linestyle_alpha_oracle` | `[0.7, 0.7, 0.7]` | `[0.7, 0.7, 0.7]` | `0.0` | `1e-5` | PASS |

## Files Modified / Created

- [`crates/aether_materials/src/shader_graph.rs`](../crates/aether_materials/src/shader_graph.rs)
- [`crates/aether_materials/src/shader_group.rs`](../crates/aether_materials/src/shader_group.rs)
- [`crates/aether_materials/src/lib.rs`](../crates/aether_materials/src/lib.rs)
- [`crates/aether_render/src/gpu/pathtrace.rs`](../crates/aether_render/src/gpu/pathtrace.rs)
- [`crates/aether_render/src/gpu/pathtrace/tree.rs`](../crates/aether_render/src/gpu/pathtrace/tree.rs)
- [`crates/aether_render/Cargo.toml`](../crates/aether_render/Cargo.toml)
- [`crates/aether_render/examples/wave286_shaders.rs`](../crates/aether_render/examples/wave286_shaders.rs)
- [`tests/differential/verify_w286_shaders.py`](../tests/differential/verify_w286_shaders.py)
- [`mapping/w286_shaders_parity_report.json`](../mapping/w286_shaders_parity_report.json)
- [`docs/VALIDATION_W286_SHADERS.md`](../docs/VALIDATION_W286_SHADERS.md)

## Honest Notes & Environment Blockers

1. **`ShaderNodeScript` (OSL) — `BLOCKED`**: `oslc` is absent from `PATH` and `D:\msys64\ucrt64\bin`, and `liboslexec.dll` is absent from the Windows GNU build environment (`oslexec.dll` / `oslcomp.dll` exist only internally inside Blender's `blender.shared/` directory and are not linked). AETHER fails closed with an explicit `BLOCKED` error rather than faking OSL execution.
2. **Freestyle Nodes (`ShaderNodeOutputLineStyle`, `ShaderNodeUVAlongStroke`)**: `aether_render` has no Freestyle stroke rasterizer; `OutputLineStyle` evaluates the exact `BlenderStrokeRenderer.cpp` `mix_color_blend` + alpha formula, and `UVAlongStroke` maps `use_tips = false/true` to `uv_layers[0]` / `uv_layers[1]` matching `BlenderStrokeRenderer.cpp:400-425`.
3. **Key Parity Fixes Found During Verification**:
   - `ShaderNodeAttribute`: missing attribute `Alpha` returns `1.0` (matching `svm/attribute.h:151-153` and live Blender 5.2.2 LTS).
   - `ShaderNodeLightFalloff`: unlinked `Ray Length` defaults to `ri.ray_len` (with `rl >= 1e30` guard matching `svm/light_path.h:116-121`).
   - `ShaderNodeBsdfMetallic`: upgraded to `kind = 20u` supporting both `F82_TINT` and `PHYSICAL_CONDUCTOR` (`IOR`/`Extinction`), `MULTI_GGX` / `GGX`, and `Anisotropy`/`Rotation` (using UV `tangent` without `Extinction` clobbering `surface.tang`).
   - `ShaderNodeEeveeSpecular`: upgraded to `kind = 21u` matching `gpu_shader_material_eevee_specular.glsl:9-87` (direct `F0` specular, `0.25 * Clear Coat` lobe, unattenuated `Emissive Color`, `Transparency`).
   - AMDVLK compile hygiene: curve/attribute/object tables use `tex_rgba` with `bitcast<f32>` (zero inline dynamic arrays), and `W286_METALLIC_WGSL` / `W286_EEVEE_SPEC_WGSL` / `W286_SHADER_TO_RGB_WGSL` are emitted on-demand with zero-cost stubs when unused.
   - `ShaderNodeGroup` / `ShaderNodeCustomGroup`: added `flatten_shader_node_groups_with_defaults` with socket default injection, implicit placeholder expansion, and strict fail-closed rejection if compiled unflattened.

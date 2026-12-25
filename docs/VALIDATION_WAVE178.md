# Validation — Wave 178 (Cycles GPU `Principled BSDF` 32/32 Sockets + Equirectangular HDRI World Environment)

- **Reference**: Blender **5.2.2 LTS** (`v5.2.2`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `C:\Program Files\Blender Foundation\Blender 5.2\blender.exe`).
- **GPU**: AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`, `#![forbid(unsafe_code)]`).
- **Reports**: `mapping/wave178_parity_report.json` — **3/3 PASS** (`aether_render --all-features --lib`: **24/24 PASS**).

## Implemented (`crates/aether_render/src/gpu/pathtrace.rs`, `crates/aether_render/src/gpu/pathtrace/tree.rs`)

- Wired the final 3 Blender 5.2.2 LTS `Principled BSDF` sockets (`Subsurface IOR`, `Coat Normal`, `Tangent`) — **32/32 sockets wired** natively on Vulkan GPU:
  - `Coat Normal` drives clearcoat Fresnel, GGX specular lobe, Beer's law `Coat Tint` optical depth (`svm/closure.h:147-202`), and coat bounce reflection in both sun NEE and `eval_analytic_lights`.
  - `Tangent` (projected orthogonal to shading normal) drives anisotropic GGX in both sun NEE and `eval_analytic_lights`.
  - `Subsurface IOR` (default `1.4`) feeds `trace_rw_sss` and `trace_rw_sss_rgb`.
- Added equirectangular HDRI World Environment (`GpuEnvMap`, `render_gpu_shader_trees_hdr_env`) bound as `@group(0) @binding(9) var env_tex: texture_2d<f32>` (`Rgba32Float`, `textureLoad` + manual bilinear interpolation, **0 extra storage buffers**, well within WebGPU's 8-SSBO limit) using exact Blender `direction_to_equirectangular` (`camera/projection.h:25-26, 52-55`) and half-texel linear filtering (`device/cpu/image.h:170-220`).
- Note on Blender 5.2.2 LTS test fixture: `bpy.data.images.load(env.exr)` tagged loaded EXR as `sRGB` (and changing `colorspace_settings.name` afterward clears the pixel buffer), so `verify_wave178.py` builds the linear float32 `4×2` image via `bpy.data.images.new(..., float_buffer=True)` (`Linear Rec.709`).

## Results

| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Abs Err | Tolerance | Status |
|---|---|---|---|---|---|
| `cycles_vulkan_hdri_bg` | `[0.56510, 1.08311, 0.43070]` | `[0.56590, 1.08274, 0.43061]` | `8.00e-4` | `0.01` | PASS |
| `cycles_vulkan_coat_normal` | `[2.24937, 2.24937, 2.24937]` | `[2.25159, 2.25159, 2.25159]` | `2.22e-3` | `0.03` | PASS |
| `cycles_vulkan_aniso_tangent` | `[1.14760, 1.01676, 0.88679]` | `[1.15049, 1.01916, 0.88874]` | `2.89e-3` | `0.08` | PASS |

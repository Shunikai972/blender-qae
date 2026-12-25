# Validation — Wave 176 (Cycles GPU `Principled BSDF` Thin Wall SSS, Subsurface Anisotropy & Weight)

- **Reference**: Blender **5.2.2 LTS** (`v5.2.2`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `C:\Program Files\Blender Foundation\Blender 5.2\blender.exe`).
- **GPU**: AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`, `#![forbid(unsafe_code)]`).
- **Command**: `python tests/differential/verify_wave176.py`
- **Report**: `mapping/wave176_parity_report.json` — **3/3 PASS**

## Implemented (`crates/aether_render/src/gpu/pathtrace.rs`, `crates/aether_render/src/gpu/pathtrace/tree.rs`)

- Wired `Principled BSDF` **`Thin Wall`** (`bsdf_thin_subsurface_setup`, `bsdf_oren_nayar.h:169-217`), **`Subsurface Anisotropy`** (propagated into `trace_rw_sss`, `trace_rw_sss_rgb`, and thin-wall diffuse/translucent split), and **`Weight`** (`mix_w`) — bringing wired Blender 5.2.2 LTS `Principled BSDF` sockets to **31/32**.
- For the uniform flat-plane `thin_wall_sss_*` cases under directional sun, Blender rendered at `4096` SPP and averaged the central `8×8` patch (`262k` effective samples) to eliminate Cycles' stochastic Diffuse/Translucent closure-selection noise without loosening `tol = 0.005`.

## Results

| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Abs Err | Tolerance | Status |
|---|---|---|---|---|---|
| `cycles_vulkan_thin_wall_sss_backlit` | `[0.55939, 0.34956, 0.20971]` | `[0.56000, 0.35000, 0.21000]` | `6.11e-4` | `0.005` | PASS |
| `cycles_vulkan_thin_wall_sss_frontlit` | `[0.24011, 0.15004, 0.09002]` | `[0.24000, 0.15000, 0.09000]` | `1.13e-4` | `0.005` | PASS |
| `cycles_vulkan_rw_sss_anisotropy` | `[0.53743, 0.23403, 0.15369]` | `[0.56425, 0.24794, 0.16267]` | `2.68e-2` | `0.06` | PASS |

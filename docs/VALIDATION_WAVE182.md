# Validation — Wave 182 (Cycles GPU Multi-Bounce Chromatic 3D Volume Raymarch)

- **Reference**: Blender **5.2.2 LTS** (`v5.2.2`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `C:\Program Files\Blender Foundation\Blender 5.2\blender.exe`).
- **GPU**: AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`, `#![forbid(unsafe_code)]`).
- **Reports**: `mapping/wave182_parity_report.json` — **3/3 PASS** (`aether_render --all-features --lib`: **24/24 PASS**).

## Implemented (`crates/aether_render/src/gpu/pathtrace.rs`)

- Upgraded heterogeneous 3D volume raymarch (`p.vol_dims.x > 0u`) from primary-ray-only ad-hoc formula to **all-bounce** physical Cycles single-scattering:
  - Exact chromatic `VolumeScatter` extinction **`sigma_s = sigma_t = density * color`** (`svm/closure.h:1249`, `volume_extinction_setup`).
  - `vol_density_at`, `vol_sun_tau` (16-step Beer-Lambert self-shadowing through the 3D density grid), `vol_phase_hg` (Henyey-Greenstein phase function using `Params.vol_col.w`, default isotropic `0.0`), and `shadow_visibility` for alpha/transparent occluders.
- Note on `vol_attenuates_bg`: Blender's `bo.visible_volume_scatter = False` isolates direct Beer-Lambert extinction + Sun single-scattering from emissive-plane area-to-volume NEE (not yet wired in `pathtrace.rs`).

## Results

| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Abs Err | Tolerance | Status |
|---|---|---|---|---|---|
| `cycles_vulkan_vol_single_scatter` | `[0.31948, 0.35315, 0.36280]` | `[0.31426, 0.35207, 0.36687]` | `5.22e-3` | `0.02` | PASS |
| `cycles_vulkan_vol_attenuates_bg` | `[0.63298, 0.83260, 1.08822]` | `[0.64442, 0.84476, 1.10210]` | `1.39e-2` | `0.02` | PASS |
| `cycles_vulkan_vol_mirror_bounce` | `[0.36325, 0.43474, 0.49644]` | `[0.36052, 0.43189, 0.49432]` | `2.85e-3` | `0.04` | PASS |

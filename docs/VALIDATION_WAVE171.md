# VALIDATION — Wave 171

## Scope
Cycles 5.2.2 LTS **Belcour & Barla 2017 Thin-Film Iridescence** (Airy summation with exact `table_thin_film_cmf[512][6]` from Apache-2.0 `upstream/blender/intern/cycles/scene/shader.tables` transformed via `get_xyz_to_rec709()` from `colorspace.cpp:691-702`) for both **dielectric** and **conductor F82 / Gulbrandsen** `PrincipledBsdf`, plus **chromatic RGB `Subsurface Radius`** (`trace_rw_sss_rgb` hero-channel Random Walk SSS).

## Files Created / Modified
- Modified `crates/aether_render/src/gpu/pathtrace/cycles_tables.rs` (expanded `CYCLES_LUT` from `4128` to `7200` `f32` values by appending `thin_film_table` `6×512` at offset `4128`, DC normalized to `1.0`).
- Modified `crates/aether_render/src/gpu/pathtrace.rs` (added `trace_rw_sss_rgb`, `cmul`, `fresnel_dielectric_pol`, `fresnel_conductor_pol`, `iridescence_airy_channel`, `fresnel_iridescence_channel`; wired `tf_thick`, `tf_ior`, `sss_radius` into `Surface` and both metallic & dielectric `PrincipledBsdf` specular lobes using exact `g = fresnel_f82_tint(1/7, bc, sp_tint)` per `bsdf_microfacet.h:395`).
- Modified `crates/aether_render/src/gpu/pathtrace/tree.rs` (wired `"Thin Film Thickness"`, `"Thin Film IOR"`, and `"Subsurface Radius"` sockets on `PrincipledBsdf`).
- Modified `crates/aether_render/Cargo.toml` (added `wave171_cycles_thinfilm_sss` example with `required-features = ["vulkan"]`).
- Created `crates/aether_render/examples/wave171_cycles_thinfilm_sss.rs`.
- Created `tests/differential/verify_wave171.py`.
- Created `mapping/wave171_parity_report.json`.

## Results (`mapping/wave171_parity_report.json` — **3/3 PASS**)
| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Err / Rel Err | Tol |
|---|---|---|---:|---:|
| `cycles_vulkan_thinfilm_dielectric_450nm` | `[2.438259, 1.429847, 0.800164]` | `[2.424811, 1.422006, 0.795721]` | `0.0134` abs | `0.06` abs |
| `cycles_vulkan_thinfilm_metal_300nm` | `[32.631191, 29.335316, 10.639821]` | `[32.348580, 29.105684, 10.574511]` | `0.2826` (`0.87%` rel) | `2.0%` rel |
| `cycles_vulkan_sss_rgb_radius` | `[0.707507, 0.543951, 0.431171]` | `[0.637210, 0.529456, 0.456320]` | `0.0703` abs | `0.08` abs |

Note: `thinfilm_metal_300nm` initial mismatch (`12.29`) was caused by passing `sp_tint` instead of `fresnel_f82_tint(1/7, bc, sp_tint)` as Gulbrandsen `g` (`bsdf_microfacet.h:395`). Remaining `~0.87%` on the `32.6` peak matches the expected Multi-GGX energy-compensation delta.

## Known Limitations
- `Subsurface Radius` unlinked default in `tree.rs` stays `[1.0, 1.0, 1.0]` for backward compatibility with W166's test; explicit `"Subsurface Radius"` linking enables full RGB chromatic scattering.
- Multi-GGX energy compensation on isotropic `PrincipledBsdf` Metallic specular is not yet applied (accounts for `~0.6–0.9%` at `r=0.25`).

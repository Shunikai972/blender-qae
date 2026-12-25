# VALIDATION — Wave 172

## Scope
Cycles 5.2.2 LTS **Multi-GGX Kulla-Conty energy compensation** (`table_ggx_E` + `table_ggx_Eavg` from `CYCLES_LUT[3072..4128]`) and **`Anisotropic` / `Anisotropic Rotation`** (`svm/closure.h:306-318`) on `PrincipledBsdf` Metallic and Dielectric Specular lobes in `crates/aether_render/src/gpu/pathtrace.rs` and `tree.rs`.

## Files Created / Modified
- Modified `crates/aether_render/src/gpu/pathtrace.rs` (added `ggx_eval_aniso`, `ggx_multiscatter_boost`, extended `Surface` with `aniso`, `aniso_rot`; wired into Metallic & Dielectric Specular on `PrincipledBsdf`).
- Modified `crates/aether_render/src/gpu/pathtrace/tree.rs` (wired `"Anisotropic"` and `"Anisotropic Rotation"` sockets on `PrincipledBsdf`).
- Modified `crates/aether_render/Cargo.toml` (added `wave172_cycles_multiggx_aniso` example with `required-features = ["vulkan"]`).
- Created `crates/aether_render/examples/wave172_cycles_multiggx_aniso.rs`.
- Created `tests/differential/verify_wave172.py`.
- Created `mapping/wave172_parity_report.json`.

## Results (`mapping/wave172_parity_report.json` — **3/3 PASS**)
| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Err | Rel Err | Tol |
|---|---|---|---:|---:|---:|
| `cycles_vulkan_principled_metal_multiggx_rough08` | `[0.773526, 0.530391, 0.255877]` | `[0.770878, 0.525581, 0.251823]` | `0.00481` | `1.58%` | `0.05` |
| `cycles_vulkan_principled_metal_aniso_rot` | `[2.727843, 2.727843, 2.727843]` | `[2.725766, 2.725766, 2.725766]` | `0.00208` | `0.076%` | `0.08` |
| `cycles_vulkan_principled_dielectric_multiggx_rough08` | `[0.043808, 0.043808, 0.043808]` | `[0.042638, 0.042638, 0.042638]` | `0.00117` | `2.67%` | `0.03` |

## Cross-Wave Improvements from Multi-GGX
- `W168` `principled_metallic_f82`: `0.001082 → 8.55e-5` (**12.6× tighter**).
- `W168` `principled_dielectric_spec_tint`: `0.003310 → 0.002216`.
- `W171` `thinfilm_metal_300nm`: `0.2826 (0.87%) → 0.1982 (0.61%)`.
- `W171` `thinfilm_dielectric_450nm`: `0.01345 → 0.01298`.

## Regressions & Tests
- `cargo test -p aether_render --all-features --quiet`: **21/21 PASS**
- Replayed `W172` (`3/3`), `W171` (`3/3`), `W169` (`3/3`), `W168` (`4/4`), `W167` (`4/4`), `W166` (`3/3`), `W165` (`3/3`): **23/23 PASS**.

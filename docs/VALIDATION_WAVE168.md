# VALIDATION — Wave 168

## Scope
Cycles 5.2.2 LTS `PrincipledBsdf` full surface layer stack in `crates/aether_render/src/gpu/pathtrace.rs` and `tree.rs`:
- **Alpha** stochastic transparency (`svm/closure.h:109-113`), evaluated before Sheen/Coat/Emission.
- **Emission Color** socket evaluated **after** Sheen & Coat Beer's-law attenuation (`svm/closure.h:206-210`). When `"Emission Color"` is unlinked, `vec3f(-1.0)` preserves legacy `opaque()` behavior required by `gpu::pathtrace::material::separate_uv_atlases_on_gpu`.
- **Metallic GGX + F82 `Specular Tint`** (`svm/closure.h:321-352`, `closure/bsdf_util.h:154-184`).
- **Dielectric Specular GGX + `Specular Tint`** with `interpolate_fresnel_color` (`svm/closure.h:426-472`, `closure/bsdf_util.h:303-317`) and `cycles_lut` `table_ggx_E` lower-layer attenuation.
- Shared `fn ggx_iso_eval(n, wi, wo, rough)` reused by Clearcoat, Metallic, and Dielectric Specular.
- **Deterministic Clearcoat attenuation fix**: fixed a double-attenuation bug where `if (pcg(&rng) < cw * f_coat) { continue; }` skipped lower layers AND `throughput *= (1 - cw * f_coat) * coat_att` also multiplied them by `1 - cw * f_coat`. Direct Emission/Metallic/Specular/Diffuse/SSS are now evaluated with deterministic `(1 - cw * f_coat) * coat_att` before the coat reflection bounce restores `coat_orig_thru`.

## Files Created / Modified
- Modified `crates/aether_render/src/gpu/pathtrace.rs`
- Modified `crates/aether_render/src/gpu/pathtrace/tree.rs`
- Modified `crates/aether_render/Cargo.toml` (added `wave168_cycles_principled_full` example with `required-features = ["vulkan"]`)
- Created `crates/aether_render/examples/wave168_cycles_principled_full.rs`
- Created `tests/differential/verify_wave168.py`
- Created `mapping/wave168_parity_report.json`

## Results (`mapping/wave168_parity_report.json` — **4/4 PASS**)
| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Err | Tol |
|---|---|---|---:|---:|
| `cycles_vulkan_principled_alpha_blend` | `[0.400000, 1.199999, 0.000000]` | `[0.399902, 1.200195, 0.000000]` | `1.96e-4` | `0.08` |
| `cycles_vulkan_principled_emission_coat_tint` | `[0.614357, 0.383839, 0.959797]` | `[0.614361, 0.383842, 0.959803]` | `5.40e-6` | `0.01` |
| `cycles_vulkan_principled_metallic_f82` | `[0.014010, 0.010331, 0.003322]` | `[0.012928, 0.009696, 0.003232]` | `1.08e-3` | `0.03` |
| `cycles_vulkan_principled_dielectric_spec_tint` | `[2.015436, 0.922794, 1.114597]` | `[2.012126, 0.922085, 1.114247]` | `3.31e-3` | `0.03` |

## Regressions & Tests
- `cargo test -p aether_render --all-features --quiet`: **19/19 PASS**
- All 10 Cycles differential suites PASS (**35/35**): `W168` (`4/4`), `W167` (`4/4`), `W166` (`3/3`), `W165` (`3/3`), `W164` (`2/2`), `W161` (`6/6`), `W155` (`3/3`), `W156` (`4/4`), `W159` (`3/3`), `W160` (`3/3`).

## Known Limitations
- Partial-alpha shadow ray attenuation inside `occluded_scene` is not yet evaluated.
- Multi-bounce area-emitter MIS (Veach balance heuristic) is queued for Wave 169.

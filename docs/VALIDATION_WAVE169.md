# VALIDATION — Wave 169

## Scope
Cycles 5.2.2 LTS **Multi-Bounce Area-Emitter MIS** (Veach balance heuristic) in `crates/aether_render/src/gpu/pathtrace.rs` and `tree.rs`:
- Added `@group(0) @binding(8) var<storage, read> em_tris: array<EmTri>;` built **after** `build_gpu_bvh(&mut tris)` using CPU-side `TriRec.obj_idx` so every emissive triangle index matches the final BVH layout.
- Stored `em_id = k + 1` in unused `tr.e2.w` for **O(1)** MIS lookup when BSDF rays hit emissive geometry.
- Implemented `sample_area_emitter_mis` (power-weighted binary search CDF sampling, uniform triangle sampling, exact shadow triangle visibility check, two-sided `abs(dot(em_n, -wi_l))` matching Cycles `ShaderNodeEmission`, and Veach balance heuristic `w_nee = pdf_nee / (pdf_nee + pdf_bsdf)`, paired with `w_bsdf = prev_bsdf_pdf / (prev_bsdf_pdf + pdf_nee_hit)` on hits after diffuse bounces).
- Added `extract_emissive_radiances` in `tree.rs` (only pure unattenuated `ShaderNodeEmission` trees are entered into `em_tris`, preventing attenuated `Coat Tint` or `MixShader(Emission, Transparent)` objects from being sampled as full opaque lights).
- **Two real BSDF bugs uncovered and fixed during differential verification**:
  1. **Oren-Nayar bounce throughput**: diffuse cosine bounces previously multiplied `throughput` by `base_col` (Lambertian) instead of `eval_oren_nayar(base_col, n, wi_in, diff_dir, diff_r) / pdf_bsdf`.
  2. **Zero-`f0` phantom Fresnel**: `f0 + (1 - f0) * (1 - cos_t)^5` evaluated to `(1 - cos_t)^5` even when `Specular IOR Level = 0.0` and `Metallic = 0.0` (`f0 = 0`), reflecting white emitter energy at grazing angles. Fixed to `select(f0 + (1 - f0) * pow(1 - cos_t, 5), 0.0, f0 <= 1e-6)`.

## Files Created / Modified
- Modified `crates/aether_render/src/gpu/pathtrace.rs`
- Modified `crates/aether_render/src/gpu/pathtrace/tree.rs`
- Modified `crates/aether_render/Cargo.toml` (added `wave169_cycles_mis` example with `required-features = ["vulkan"]`)
- Created `crates/aether_render/examples/wave169_cycles_mis.rs`
- Created `tests/differential/verify_wave169.py`
- Created `mapping/wave169_parity_report.json`

## Results (`mapping/wave169_parity_report.json` — **3/3 PASS**)
| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Err | Tol |
|---|---|---|---:|---:|
| `cycles_vulkan_mis_small_area_emitter` | `[0.177386, 0.101364, 0.038011]` | `[0.177496, 0.101426, 0.038035]` | `1.10e-4` | `0.03` |
| `cycles_vulkan_mis_large_panel_balance` | `[0.924444, 1.039999, 1.155554]` | `[0.908917, 1.022532, 1.136146]` | `1.94e-2` | `0.08` |
| `cycles_vulkan_mis_oren_nayar_area_light` | `[0.886767, 0.444365, 0.213266]` | `[0.890414, 0.446281, 0.214202]` | `3.65e-3` | `0.06` |

## Regressions & Tests
- `cargo test -p aether_render --all-features --quiet`: **19/19 PASS**
- All 11 Cycles differential suites PASS (**38/38**): `W169` (`3/3`), `W168` (`4/4`), `W167` (`4/4`), `W166` (`3/3`), `W165` (`3/3`), `W164` (`2/2`), `W161` (`6/6`), `W155` (`3/3`), `W156` (`4/4`), `W159` (`3/3`), `W160` (`3/3`).

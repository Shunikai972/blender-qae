# VALIDATION — Wave 167

## Scope
Cycles 5.2.2 LTS `PrincipledBsdf` **Sheen** first layer (Zeltner 2022 LTC + `closure_layering_weight`) and **Fujii Oren-Nayar + OpenPBR multi-scatter** (`Diffuse Roughness` on `PrincipledBsdf` and `Roughness` on standalone `ShaderNodeBsdfDiffuse`), plus `fn surf(...)` WGSL boilerplate refactor in `crates/aether_render/src/gpu/pathtrace.rs` and `tree.rs`.

- **Reference**: Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`), Cycles CPU `float32` OpenEXR, `BOX` filter width `1.0`, `Raw` view transform.
- **Sources ported**:
  - `upstream/blender/intern/cycles/kernel/svm/closure.h:119-144` (`PrincipledBsdf` Sheen layer)
  - `upstream/blender/intern/cycles/kernel/closure/bsdf_sheen.h:33-75` (shared `eval_sheen_ltc` reusing `@binding(7)` `cycles_lut[0..3072]`)
  - `upstream/blender/intern/cycles/kernel/closure/bsdf_util.h:440-444` (`closure_layering_weight`)
  - `upstream/blender/intern/cycles/kernel/closure/bsdf_oren_nayar.h:40-96` (`oren_nayar_g`, `eval_oren_nayar`)

## Files Created / Modified
- Modified `crates/aether_render/src/gpu/pathtrace.rs` (added `fn surf`, `eval_sheen_ltc`, `oren_nayar_g`, `eval_oren_nayar`, extended `Surface` with `sheen_w, sheen_r, sheen_tint, diff_r`, wired Sheen first layer before Coat on `PrincipledBsdf` and Oren-Nayar on `kind == 6u` and `PrincipledBsdf`).
- Modified `crates/aether_render/src/gpu/pathtrace/tree.rs` (switched 11 non-`PrincipledBsdf` literals to `surf(...)`; wired `Sheen Weight`, `Sheen Roughness`, `Sheen Tint`, `Diffuse Roughness` on `PrincipledBsdf`).
- Modified `crates/aether_render/Cargo.toml` (added `wave167_cycles_sheen` example with `required-features = ["vulkan"]`).
- Created `crates/aether_render/examples/wave167_cycles_sheen.rs`.
- Created `tests/differential/verify_wave167.py`.
- Created `mapping/wave167_parity_report.json`.

## Differential Coordinate Fix
On a 20° X-tilted plane, comparing `y=8` in AETHER (top-down row 8, `jy = -0.5/8`) against `y=8` in Blender EXR (bottom-up row 8, `jy = +0.5/8`) diverged by ~5%. Analytic evaluation confirmed both engines matched their own ray to 5 digits (`0.64021` vs `0.63907` and `0.67484` vs `0.67478`). Aligning `wave167_cycles_sheen.rs` to read row `7` (`15 - 8`, identical ray `jy = +0.5/8`) dropped all errors to `<= 2e-4`.

## Results (`mapping/wave167_parity_report.json` — **4/4 PASS**)
| Check | Blender 5.2.2 LTS | AETHER Vulkan | Max Err | Tol |
|---|---|---|---:|---:|
| `cycles_vulkan_principled_sheen_grazing` | `[0.097835, 0.060845, 0.046048]` | `[0.097962, 0.060898, 0.046072]` | `1.27e-4` | `0.002` |
| `cycles_vulkan_principled_sheen_layering` | `[0.247787, 0.356990, 0.466194]` | `[0.247780, 0.357087, 0.466393]` | `1.99e-4` | `0.002` |
| `cycles_vulkan_principled_oren_nayar_grazing` | `[0.674779, 0.480077, 0.287324]` | `[0.674814, 0.480103, 0.287340]` | `3.53e-5` | `0.001` |
| `cycles_vulkan_bsdf_diffuse_oren_nayar` | `[0.692003, 0.343422, 0.171411]` | `[0.692035, 0.343440, 0.171420]` | `3.22e-5` | `0.001` |

## Regressions & Tests
- `cargo test -p aether_render --all-features --quiet`: **19/19 PASS**
- `verify_wave166.py` (**3/3**), `verify_wave165.py` (**3/3**), `verify_wave164.py` (**2/2**), `verify_wave161.py` (**6/6**), `verify_wave155.py` (**3/3**), `verify_wave156.py` (**4/4**), `verify_wave159.py` (**3/3**), `verify_wave160.py` (**3/3**): all PASS.

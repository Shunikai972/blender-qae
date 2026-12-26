# Wave 287 Validation — `aether_animation`, `aether_sequencer`, `aether_audio` & `aether_rigging` Parity

**Reference:** Blender `5.2.2 LTS` (hash `d13f752e3b9c`)  
**Safety & Dependencies:** `#![forbid(unsafe_code)]`, **0** Rust compiler warnings, **0** new external dependencies (`Cargo.toml` / `Cargo.lock` untouched).  
**Cargo Target:** `target/sub_w287` (`--offline`)

## Summary

| Suite | Kind | Pass / Total | Max Abs Error | Report |
| --- | --- | --- | --- | --- |
| `cargo test --offline -p aether_animation -p aether_sequencer -p aether_audio -p aether_rigging` | Unit + integration tests (9 binaries) | **41 / 41** (`0` warnings) | — | — |
| `verify_w287_anim.py` | Live Blender 5.2.2 LTS `FCurve.evaluate(frame)` | **55 / 55** | `4.905e-11` (`0.0` on `CYCLES`) | [w287_anim_parity_report.json](../mapping/w287_anim_parity_report.json) |
| `verify_w287_vse.py` | Live Blender 5.2.2 LTS VSE `bpy.ops.render.render` | **88 / 88** | `3.333e-06` float (`1 LSB` byte) | [w287_vse_parity_report.json](../mapping/w287_vse_parity_report.json) |
| `verify_w287_audio.py` | Audaspace source formulas + live Blender `aud.Sound` | **24 / 24** | `1.161e-03` (lin sine) / `3.046e-05` (PCM16) | [w287_audio_parity_report.json](../mapping/w287_audio_parity_report.json) |
| `verify_w287_rig.py` | Live Blender 5.2.2 LTS `PoseBone.matrix` (`evaluated_get`) | **27 / 27** | `9.671e-07` | [w287_rig_parity_report.json](../mapping/w287_rig_parity_report.json) |

Total Wave 287 verification checks: **235 / 235 PASS** (`41` Rust tests + `194` differential/oracle checks, `0` FAIL).

Zero backwards-breaking changes to existing cross-crate struct literals or enums (`Keyframe`, `Strip`, `Interpolation`, `CopyTransformsMix`, `constraints_w283.rs` untouched); all new Wave 287 APIs live in dedicated additive submodules re-exported from each crate's `lib.rs`.

---

## 1. `aether_animation` (`easing_w287.rs`)

**Blender 5.2.2 LTS sources:** `source/blender/blenlib/intern/easing.cc` (`BLI_easing_*`, lines 1–365), `source/blender/blenkernel/intern/fcurve.cc` (`fcurve_eval_keyframes_interpolate`, lines 2036–2297), `source/blender/blenkernel/intern/fmodifier.cc` (`fcm_cycles_time` / `fcm_cycles_evaluate`, lines 620–778).

| Section | Pass / Total | Max Abs Error | Tolerance |
| --- | --- | --- | --- |
| `easings` (10 interpolations × 4 modes + 9 custom `back`/`elastic` incl. `elastic_blend`) | **49 / 49** | `4.905e-11` | `1.000e-05` |
| `cycles` (`REPEAT`, `REPEAT_OFFSET`, `MIRROR`, `NONE`, finite counts, negative frames) | **6 / 6** | `0.000e+00` | `1.000e-05` |

- All 10 easing interpolations (`SINE`, `QUAD`, `CUBIC`, `QUART`, `QUINT`, `EXPO`, `CIRC`, `BACK` with `back` overshoot, `BOUNCE`, `ELASTIC` with `amplitude`/`period` and `amplitude < |change|` `elastic_blend`) × 4 easing modes (`AUTO`, `EASE_IN`, `EASE_OUT`, `EASE_IN_OUT`), resolving `AUTO` per `fcurve.cc:2152-2290` (`BACK`/`BOUNCE`/`ELASTIC` → `EASE_OUT`, all others → `EASE_IN`).
- `fcm_cycles_time` computes `cycle` in `f64` (Blender #119360 fix), honors `cycles_before`/`cycles_after` (`0` = infinite), negative frames, exact boundary `cyct == 0.0` mirroring, and `REPEAT_OFFSET` cumulative Y offset.

---

## 2. `aether_sequencer` (`compositor_w287.rs`)

**Blender 5.2.2 LTS sources:** `source/blender/sequencer/intern/effects/{effect_blend,effect_cross,effect_add_sub_mul,effect_speed}.cc`, `source/blender/sequencer/intern/render.cc` (`calc_strip_transform_matrix`, `seq_must_swap_input_in_blend_mode`, lines 360–513), `source/blender/blenlib/intern/math_color_blend_inline.cc`, `source/blender/imbuf/intern/transform.cc` (`edge_aa`, lines 370–455).

| Section | Pass / Total | Max Abs Error | Tolerance |
| --- | --- | --- | --- |
| `blends_f32` (18 live modes × `blend_alpha ∈ {0.65, 1.0}`, premul OpenEXR 32-bit) | **36 / 36** | `6.364e-08` | `1.000e-04` |
| `blends_u8` (18 live modes × `blend_alpha ∈ {0.65, 1.0}`, straight PNG 8-bit) | **36 / 36** | `1 LSB` | `1 LSB` |
| `opacity` (`ALPHA_OVER` & `CROSS` sweep `{0.0, 0.25, 0.5, 0.75, 1.0}`) | **10 / 10** | `5.624e-08` | `1.000e-04` |
| `transform` (`tr_near` offset, `tr_rot` offset + anisotropic scale + rotation + bilinear + `edge_aa`) | **2 / 2** | `3.333e-06` | `5.000e-03` |
| `speed` (`MULTIPLY` w/ `use_frame_interpolate`, negative `MULTIPLY`, `FRAME_NUMBER`, `STRETCH`) | **4 / 4** | `9.537e-07` | `1.000e-03` |

### Real bugs caught and fixed by live Blender 5.2.2 LTS rendering
1. **`REPLACE` alpha scaling:** Initially scaled RGBA by `blend_alpha`. Blender `render.cc:360-361` scales RGB only (preserving alpha unless `SEQ_MULTIPLY_ALPHA` is set); fixed for both float and byte paths (and truncated byte RGB).
2. **`IMB_transform` border AA & clamping:** Rotated bilinear transform initially faded outer border taps to `[0; 4]` without `edge_aa`, causing `0.334` / `0.192` alpha mismatch on edge pixels `(10, 7)` and `(14, 11)`. Ported Blender `transform.cc:370-455` DDA `edge_aa` and border tap clamping (`max_err` dropped from `0.334` to `3.333e-06`).

---

## 3. `aether_audio` (`dsp_w287.rs`)

**Blender 5.2.2 LTS / Audaspace sources:** `extern/audaspace/src/respec/ChannelMapperReader.cpp` (lines 164–177), `extern/audaspace/src/devices/SoftwareDevice.cpp` (line 254), `extern/audaspace/src/respec/LinearResampleReader.cpp` (lines 44, 118–158), `extern/audaspace/src/fx/FaderReader.cpp` (lines 61–71), `extern/audaspace/src/respec/Mixer.cpp`.

| Section | Pass / Total | Max Abs Error | Tolerance |
| --- | --- | --- | --- |
| `panning` (mono constant-power law, energy conservation, stereo balance taper) | **3 / 3** | `5.755e-08` | `1.000e-06` |
| `resampling` (linear formula oracles, `aud.Sound.resample` length checks, linear/cubic/sinc sine accuracy) | **8 / 8** | `1.161e-03` (`lin_48k`), `8.472e-06` (`cub_48k`), `4.360e-05` (`sinc_48k`), `1.628e-05` (`sinc_32k`) | `5.0e-3` / `5.0e-4` / `1.0e-3` |
| `mixing` (`FaderReader` envelope + live `aud` fade-in midpoint, multi-strip `None`/`Clamp`/`SoftTanh`) | **8 / 8** | `1.413e-07` (`3.494e-08` vs live `aud` fade-in) | `1.0e-5` / `2.0e-2` |
| `wav` (PCM16 roundtrip, exact IEEE F32 roundtrip, live `aud` F32/S16 interop) | **5 / 5** | `3.046e-05` (`0.0` F32 exact) | `4.052e-05` / `3.5e-5` / `0.0` |

### Real bug caught in unit test bound
- `dsp_w287::tests::resample_mix_and_wav_roundtrips` initially asserted `err16 < 3.5e-5` on a full-scale clamped `±1.0` mix (`err16 = 4.339e-05`). Because `AudioBuffer::to_wav_pcm16` multiplies by `32767.0` while `pcm_w2::decode_wav` divides by `32768.0`, the true analytical worst-case bound at full scale is `1/32768 + 0.5/32768 = 4.578e-05`; updated test assertion to `<= 1.5 / 32768.0 + 1e-6`.

---

## 4. `aether_rigging` (`constraints_w287.rs`)

**Blender 5.2.2 LTS sources:** `source/blender/blenkernel/intern/constraint.cc` (`BKE_constraint_mat_convertspace` lines 263–389, `childof_evaluate` lines 1037–1156, `clamp_angle` lines 1732–1769, `rotlimit_evaluate` lines 1771–1843, `translike_evaluate` lines 2366–2421, evaluation loop lines 6765–6832), `source/blender/blenlib/intern/math_matrix_c.cc` (`mul_m4_m4m4_aligned_scale`, `mul_m4_m4m4_split_channels`, `interp_m3_m3m3`, `interp_m4_m4m4`), `source/blender/blenlib/intern/math_rotation_c.cc` (`eulO_to_mat3`, `mat3_normalized_to_eulO`, `EULER_HYPOT_EPSILON = 0.0000375`).

| Constraint | Cases Tested | Pass / Total | Max Abs Error |
| --- | --- | --- | --- |
| `CHILD_OF` | `ALL` (`1.0`, `0.45`), `loc_xz`, `rot_yz`, `scale_xy`, `mixed` (`0.7`), `owner_space='POSE'` default | **7 / 7** | `< 9.671e-07` |
| `COPY_TRANSFORMS` | `REPLACE`, `BEFORE`, `AFTER`, `ALIGNED`, `BEFORE_FULL`, `AFTER_FULL`, `BEFORE_SPLIT` (`1.0`, `0.6`), `AFTER_SPLIT` | **9 / 9** | `< 9.671e-07` |
| `LIMIT_ROTATION` | `XYZ`, `XZY`, `YXZ`, `YZX`, `ZXY`, `ZYX` (`WORLD`), `YXZ` (`POSE`/`LOCAL`), `ZXY` (`LOCAL`, `0.65`), cyclic wrap, legacy clamp | **11 / 11** | `9.671e-07` |

### Real bugs caught and fixed by live Blender 5.2.2 LTS pose-bone evaluation
1. **`orthogonalize_y_stable` sign flip:** `z = y.cross(x0); x = y.cross(z)` negated both `X` and `Z` (180° flip around `Y`, leaving determinant positive so the handedness check missed it). Fixed to `z = x0.cross(y); x = y.cross(z)`.
2. **Sheared matrix interpolation (`interp_m4_m4m4`):** Simple column normalization + quaternion slerp diverged up to `0.159` on `CHILD_OF` partial-influence sheared matrices (`child_of_all_045`, `child_of_mixed_07`). Replaced `blend_trs` with exact Higham polar decomposition (`M = U * P`, `#77154` positive-det fix, quat slerp on `U`, linear lerp on `P` and location), matching `constraint.cc:6830` to `< 1e-6`.
3. **`LIMIT_ROTATION` blend space:** Moved `influence` blending to `WORLD` space after converting back from `owner_space`, matching `constraint.cc:6816-6831`.

---

## Honest Limitations

1. **`OVER_DROP` removed in Blender 5.2.2 LTS:** `rna_sequencer.cc:2443-2474` and live `bpy.types.Strip.bl_rna.properties['blend_type']` no longer include `OVER_DROP` (`blender_has_over_drop: false` in `w287_vse_parity_report.json`). `VseBlendMode::OverDrop` is implemented using premultiplied `AlphaOver` semantics, while the other 18 blend modes are differentially verified against live Blender 5.2.2 LTS.
2. **Blender 5.2.2 LTS PNG byte write colorspace quirk:** When rendering 8-bit PNGs with `view_transform='Raw'` and `display_device='sRGB'`, Blender 5.2.2 LTS applies `sRGB -> linear` encoding on composited non-early-out byte paths (while `REPLACE` and `fac=1.0` early-out `CROSS`/`GAMMA_CROSS` emit raw `Non-Color` bytes). `verify_w287_vse.py` documents and inverts that transfer (`lin_to_srgb_u8`) on the composited paths, achieving `<= 1 LSB` across all 36 byte cases.
3. **VSE remaining scope:** Only 2D `Nearest` / `Bilinear` strip filters (with `edge_aa`) are implemented in `compositor_w287.rs` (cubic Mitchell/BSpline/box filters, crop rects, flip X/Y, and the extra HSV/Pin/Linear/Vivid/Dodge modes remain outside W287 scope).
4. **Audio headless constraints & quirks:**
   - `bpy.ops.sound.mixdown` runs asynchronously in `--background` mode, so live Blender checks use synchronous `aud.Sound.resample`, `aud.Sound.fadein`/`fadeout`, and `aud.Sound.write`.
   - `aud.Sound.resample(48000, False)` reports `.length == 2400` (exact match to `resample`), while `.data()` returns `2399` samples because `LinearResampleReader` initializes `m_cache_pos = 1 - 1/factor` with one zero pad sample.
   - `aud.Sound.write` in Blender 5.2.2 LTS emits `2 * frames` for stereo WAV exports; `verify_w287_audio.py` validates the exact `960`-frame prefix against `aud.Sound(wav_f32).data()` (`0.0` F32 error, `3.046e-05` S16 error).
   - `to_wav_pcm16` keeps `32767` encode / `32768` decode normalization (`pcm_w2::validate` guarantees `[-1.0, 1.0]`).
5. **Rigging `COPY_TRANSFORMS` `"ALIGNED"` name:** Blender 5.2.2 LTS `rna_constraint.cc:1718-1767` has 7 `mix_mode` identifiers (`REPLACE`, `BEFORE_FULL`, `BEFORE`, `BEFORE_SPLIT`, `AFTER_FULL`, `AFTER`, `AFTER_SPLIT`); `"BEFORE"` corresponds to `"Before Original (Aligned)"`. `CopyTransformsMixMode::Aligned` aliases `Before`.
6. **Rigging `owner_space` & `CHILD_OF`:** `PoseBoneSpaceContext` implements full-inherit parent bone space conversion (`WORLD`/`POSE`/`LOCAL`); non-full `inherit_scale` bone modes and `CONSTRAINT_SPACE_CUSTOM` / `PARLOCAL` / `OWNLOCAL` are outside W287 scope. `use_transform_limit` is stored/accepted (it affects inverse user interaction transforms, not depsgraph evaluation).

---

## Files Created / Modified

**Created:**
- `crates/aether_animation/src/easing_w287.rs`
- `crates/aether_animation/examples/w287_anim.rs`
- `crates/aether_sequencer/src/compositor_w287.rs`
- `crates/aether_sequencer/examples/w287_vse.rs`
- `crates/aether_audio/src/dsp_w287.rs`
- `crates/aether_audio/examples/w287_audio.rs`
- `crates/aether_rigging/src/constraints_w287.rs`
- `crates/aether_rigging/examples/w287_rig.rs`
- `tests/differential/verify_w287_anim.py`
- `tests/differential/verify_w287_vse.py`
- `tests/differential/verify_w287_audio.py`
- `tests/differential/verify_w287_rig.py`
- `mapping/w287_anim_parity_report.json`
- `mapping/w287_vse_parity_report.json`
- `mapping/w287_audio_parity_report.json`
- `mapping/w287_rig_parity_report.json`
- `docs/VALIDATION_W287_ANIM_VSE_AUDIO_RIG.md`

**Modified (additive `pub mod` export lines only):**
- `crates/aether_animation/src/lib.rs`
- `crates/aether_sequencer/src/lib.rs`
- `crates/aether_audio/src/lib.rs`
- `crates/aether_rigging/src/lib.rs`

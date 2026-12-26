# Wave 282 Validation — `aether_animation`, `aether_sequencer` & `aether_audio` Differential Parity

**Reference:** Blender `5.2.2 LTS` (hash `d13f752e3b9c`)  
**Safety & Dependencies:** `#![forbid(unsafe_code)]`, zero Rust compiler warnings, zero new external crates (`Cargo.toml` / `Cargo.lock` untouched).  
**Cargo Target:** `target/sub_io_dna` (`--offline`)

## Summary

| Suite | Kind | Pass / Total | Max Abs Error | Report |
| --- | --- | --- | --- | --- |
| `cargo test --lib -p aether_animation` | Unit tests (`+ 7` integration tests in `--tests`) | **3 / 3** (`10 / 10` incl. integration) | — | — |
| `cargo test --lib -p aether_sequencer` | Unit tests | **6 / 6** | — | — |
| `cargo test --lib -p aether_audio` | Unit tests | **3 / 3** | — | — |
| `verify_w282_anim.py` | Live Blender 5.2.2 LTS (30 diff) + guard (1) + analytic (2) | **33 / 33** | `1.933e-06` | [w282_anim_parity_report.json](../mapping/w282_anim_parity_report.json) |
| `verify_w282_vse.py` | Live Blender 5.2.2 LTS (25 diff) + guards (2) | **27 / 27** | `7.410e-08` | [w282_vse_parity_report.json](../mapping/w282_vse_parity_report.json) |
| `verify_w282_audio.py` | Live Blender 5.2.2 LTS `aud` (11 diff) + analytic (4) + guard (1) | **16 / 16** | `1.330e-03` | [w282_audio_parity_report.json](../mapping/w282_audio_parity_report.json) |

`cargo check --offline --target-dir target/sub_io_dna -p aether_animation --example w282_anim -p aether_sequencer --example w282_vse -p aether_audio --example w282_audio --message-format=short` completed with **0 warnings** (exit 0).  
`cargo test --offline --target-dir target/sub_io_dna --lib -p aether_animation -p aether_sequencer -p aether_audio --quiet` passed **12 / 12** (exit 0).  
Total Wave 282 verification checks: **76 / 76 PASS**.

---

## 1. `aether_animation` (`crates/aether_animation/examples/w282_anim.rs`)

Verified against live Blender 5.2.2 LTS `fcurve.evaluate(frame)`, `evaluated_get(depsgraph)` NLA evaluation, and Blender 5.2 slotted actions (`layers` / `strips` / `slots` / `channelbags`):

- **F-Curve interpolation & extrapolation**: `CONSTANT` (incl. `±5e-5` near-key hits, err `0.0`), `LINEAR` (`CONSTANT`/`LINEAR` extrap, err `0.0`), `BEZIER` asymmetric overshoot (`1.051e-06`), `BKE_fcurve_correct_bezpart` symmetric (`1.933e-06`) & asymmetric (`2.048e-07`), flat-handle shortcut (`0.0`), reversed/non-monotonic handles (`1.764e-07`), single-keyframe `BEZIER` linear extrap (`0.0`) & constant extrap (`0.0`), `Extrapolation::Cycle` vs `CYCLES` `REPEAT` (`7.248e-08`), and `CONSTANT` endpoints with `LINEAR` extrap (`0.0`).
- **NLA evaluation (`lib.rs` & `codex_w2_nla.rs`)**: `evaluate_nla_vec3` (`1.510e-07`), forward/reverse `scale=1.5` & `repeat=2.0` (`3.179e-07` / `1.589e-07`), fractional `repeat=2.5` (`0.0`), `Hold::Both` (`0.0`), muted track (`0.0`), `blend_in`/`blend_out` (`0.0`), all 5 blend modes (`REPLACE`, `ADD`, `SUBTRACT`, `MULTIPLY`, `COMBINE`, max `4.393e-07`), multiplicative `COMBINE` on `scale` (`2.002e-07`), sign-preserving quaternion `COMBINE` (`5.153e-08` / `2.074e-08`), and analytic overlapping `blend_in` precedence (`0.0`).
- **Slotted actions (`codex_w2_slots.rs`)**: slot identifiers & duplicate-name `.001` collision suffix (`0.0`), per-slot channelbag evaluation (`0.0`), single-layer/single-strip/target-kind mismatch guards and `copy_curve_from` non-overwrite semantics (`0.0`).
- **Trajectory diagnostics**: analytic check on distance, velocity, acceleration, ground penetration, and teleport detection (`0.0`).

### Real bugs fixed (vs `upstream/blender/source/blender/blenkernel/intern/`)
1. **`FCurve::evaluate_with_extrapolation` (`crates/aether_animation/src/lib.rs`)**: Single-keyframe `BEZIER` curves returned `keyframes[0].value` unconditionally; updated to extrapolate linearly along `handle_left`/`handle_right` matching `fcurve.cc::fcurve_eval_keyframes_extrapolate`.
2. **`FCurve::evaluate_with_extrapolation` (`crates/aether_animation/src/lib.rs`)**: `Extrapolation::Cycle` wrapped exact positive period multiples past `last.frame` to `first.value`; updated to map exact boundaries past `last.frame` to `last.value` matching `fmodifier.cc::fcm_cycles_time`.
3. **`eval_bezier_segment` (`crates/aether_animation/src/lib.rs`)**: Added Blender's flat-handle shortcut (`fcurve.cc:2120-2127`), eliminating `8.882e-16` float drift on flat Bézier spans (`-> 0.0`).
4. **`eval_bezier_segment` (`crates/aether_animation/src/lib.rs`)**: Replaced Newton-Raphson/bisection with Blender's analytic `solve_cubic_unit` + `berekeny` (`fcurve.cc::solve_cubic` / `findzero`) for exact root-selection parity on non-monotonic segments.
5. **`Clip::influence_at` (`crates/aether_animation/src/codex_w2_nla.rs`)**: Used `fade_in.min(fade_out)` instead of Blender's `blend_in`-first precedence; updated to match `anim_sys.cc::nlastrip_get_influence`.

Added regression unit tests in `crates/aether_animation/src/lib.rs` (`single_bezier_linear_extrap_and_cycles_endpoints_match_blender`) and `crates/aether_animation/tests/codex_w2_animation.rs` (`overlapping_blend_in_takes_precedence_like_blender`).

---

## 2. `aether_sequencer` (`crates/aether_sequencer/examples/w282_vse.rs`)

Verified against live Blender 5.2.2 LTS VSE (`sc.sequence_editor.strips`, `workspace.sequencer_scene = sc` context override):

- **Timeline queries (`lib.rs`)**: `active_strips_at` (ascending channel order, half-open `[start, end)` matching `frame_final_start..frame_final_end`), `total_duration_frames`, and `cut_frames` — exact match (`0.0`).
- **Modal editing (`modal_w2.rs`)**: `duplicate_move` on Color strips (`.001`→`.002` suffix increment, opacity/bounds/channel/frame deltas — `0.0`), guards (overlap, locked, non-Color media — `0.0`), all 6 `select_handles` modes (`LEFT`, `RIGHT`, `BOTH`, `LEFT_NEIGHBOR`, `RIGHT_NEIGHBOR`, `BOTH_NEIGHBORS` — `0.0`), and all `select_all` modes (`SELECT`, `DESELECT`, `INVERT`, `TOGGLE` empty/non-empty — `0.0`).
- **AVI decode & `filter_y_rgb24` (`avi_w2.rs`)**: Tested `aligned_8x8.avi` (3 frames), `padded_5x6.avi` (non-4-byte row stride, 2 frames), and `single_row_7x1.avi` (height=1, 2 frames):
  - Metadata (`width`, `height`, `fps`, `frames`): exact (`0.0`).
  - Undithered `Non-Color` `Raw` 8-bit PNG RGB render (`use_deinterlace = False` and `True`): **bit-for-bit exact (`0.0`)** on all 3 AVIs.
  - `Non-Color` `Raw` 32-bit float RGBA OpenEXR render (`use_deinterlace = False`; Blender clamps render height to `min 4 px`, centered row extracted for `7×1`): `max_abs_error = 7.410e-08` (float32 `u8/255.0` rounding).
  - Bad container reject guards (truncated, 32-bit `strf`, 2 streams, audio chunk `01wb`): all rejected (`0.0`).
- **Reference-only Blender color strip EXR probe:** `color=(0.25, 0.5, 0.75), blend_alpha=0.5` rendered pixel `[0.02573547, 0.10835136, 0.26151446, 0.50196081]` (recorded in report for future compositor work).

No bugs were found in the currently implemented `aether_sequencer` surface.

---

## 3. `aether_audio` (`crates/aether_audio/examples/w282_audio.rs`)

Live Blender 5.2.2 LTS `aud` differential checks are strictly separated from analytic PCM/DSP invariants:

- **Live Blender `aud.Sound` differential (11 / 11 PASS)**:
  - Nonzero `PCM8` mono & stereo odd-length (`0.0`), `PCM24` bounds (`2.093e-10`), `PCM32` bounds (`0.0`), `IEEE F32` bounds (`0.0`), `WAVE_FORMAT_EXTENSIBLE` `F32` stereo (`0.0`).
  - Nonzero `PCM16` bounds (`3.052e-05`), `WAVE_FORMAT_EXTENSIBLE` `PCM16` stereo (`3.052e-05`), AETHER `to_wav_pcm16` 440 Hz sine → Blender `aud` (`1.526e-05`), and synchronous Blender `aud.Sound.write` round-trips: `S16` with `LIST` chunk (`1.526e-05`) and `F32` with 18-byte `fmt` + `fact` + `LIST` chunks (`4.706e-10`).
- **Analytic PCM/DSP invariants & guards (5 / 5 PASS)**:
  - `duration_seconds()` (`0.0`), `to_wav_pcm16 → decode_wav` round-trip bound (`3.049e-05` ≤ `1/32768 + 1e-5`), mono 440 Hz RMS + silent tail (`1.330e-03`, finite 2000-sample non-integer cycle count), stereo exact-period 480 Hz RMS (`3.429e-08`), and malformed WAV guards (truncation, budget, block align, `u32::MAX` data size, partial frame, `NaN`, `>1.0` float32 — `0.0`).

No bugs were found in the currently implemented `aether_audio` surface.

---

## Remaining Honest Gaps

- **`aether_animation`:**
  - Easing interpolation modes (`BACK`, `BOUNCE`, `CIRC`, `CUBIC`, `ELASTIC`, `EXPO`, `QUAD`, `QUART`, `QUINT`, `SINE`) are not implemented.
  - F-Curve `CYCLES` `REPEAT_OFFSET`, `MIRROR`, and cycle-count limits are not implemented.
  - Multi-layer Actions, NLA transition/meta strips, animated `strip_time`, and driver evaluation are not implemented.
- **`aether_sequencer`:**
  - VSE pixel compositing and blend modes (`ALPHA_OVER`, `ADD`, `SUBTRACT`, `MULTIPLY`, `CROSS`, `OVER_DROP`, etc.) are not implemented.
  - Strip trims/offsets/cuts, transform/crop, speed control, and opacity fade curves are not implemented.
  - `SequenceTimeline::active_strips_at` does not filter muted strips, and `total_duration_frames` returns max `frame_end` index rather than span.
  - `duplicate_move` supports Color strips only (media/scene/effect ownership and overlap shuffling unimplemented).
  - `AviMovie` supports uncompressed silent bottom-up 24-bit `BI_RGB` AVI only (no audio stream, OpenDML, or compressed codecs).
- **`aether_audio`:**
  - Resampling, panning, and multi-strip mixing/volume envelopes are not implemented inside `aether_audio`.
  - `pcm_w2::decode_wav` normalizes `PCM16` by `32768.0` (strictly preserving `[-1.0, 1.0]` for `validate()`) whereas Blender `aud`/FFmpeg divides by `32767.0` (`3.052e-05` max diff at `-32768`).
  - `bpy.ops.sound.mixdown` runs asynchronously in `--background` mode (returning `['FINISHED']` before output file flush), so synchronous `aud.Sound.write` was used for Blender WAV export verification.
  - Compressed audio codecs (MP3/AAC/FLAC/OGG/OPUS) and `>1.0` float32 headroom are unsupported.

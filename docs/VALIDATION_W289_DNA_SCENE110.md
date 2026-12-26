# VALIDATION_W289_DNA_SCENE110 — `scene110` (driver `SUM` + Geometry Nodes) root-cause audit & verification

- **Date**: 2026-12-26
- **Blender reference**: Blender `5.2.2 LTS` (`d13f752e3b9c`)
- **Crate**: `aether_dna` (`#![forbid(unsafe_code)]`, zero new Cargo dependencies, built in `--target-dir target/sub_w289`)

## Root Cause & Code Status

In the Codex Block A baseline (`docs/VALIDATION_CODEX_FULL_ADVANCED.md`, `mapping/codex_summary.json`, prior `scene_ext110.rs` SHA-256 `1b2af6f32a6c205952d36281df6892471fb5f06a3ce49ec924a20966b36d675a`), `scene110` failed during Blender 5.2.2 LTS native save with 3×:

> `Same identifier (old address) used several times for a same ID, skipping this block to avoid critical corruption of the Blender file.`

and crashed with exit code `3221225477` (`0xC0000005`).

- **Exact upstream trigger**: `upstream/blender/source/blender/blenloader/intern/writefile.cc:746-753` rejects duplicate `BLO_CODE_DATA` `old` addresses within a single ID's `per_id_addresses_set`. `upstream/blender/source/blender/blenkernel/intern/node_tree_interface.cc:715-718,754-758,784-788,893-897` duplicates, frees, writes, and reads each `bNodeTreeInterfaceSocket` string field (`name`, `description`, `socket_type`, `default_attribute_name`, `identifier`) as an independent owned allocation.
- **Root cause in prior writer**: `description` and `default_attribute_name` across both interface sockets (`Socket_0`, `Socket_1`) previously shared one empty-string allocation (`7/10` distinct pointers → 3 duplicate references). Captured regression log `target/mistral_supervisor/scene110_baseline.log` confirms `left: 7, right: 10`.
- **Current workspace status**: The fix in [scene_ext110.rs](../crates/aether_dna/src/writer/scene_ext110.rs) (`emit_geometry_node_tree`, lines 206–217, SHA-256 `70f5f6e59636bc38e733241a7b5ed2551ad1e203fdca150ea5daea509be8bd41`, timestamp `2026-12-26 01:45:37`) is **already applied** in this workspace (from the prior Mistral fix documented in `docs/VALIDATION_MISTRAL_SCENE110.md`). Each of the 10 `bNodeTreeInterfaceSocket` string fields receives its own `emit_cstr_block(..., alloc)` block directly after `"NT"`. No additional Rust production edits were required.
- **Pointer/ListBase audit**: Audited all `write_large_bhead8` and `alloc()` sites across `scene_ext110.rs`, `scene_full.rs`, `scene_rig_anim.rs`, `scene_ext101.rs`, `scene_ext141.rs`, `codex_deform.rs`, `standalone.rs`, and `writer.rs` / `writer_anim.rs` / `writer_combined.rs` / `writer_rig.rs`. `scene_full.rs` uses a monotonic bump allocator (`addr += 0x10000` from `0x10000`), and no remaining shared `old_ptr` or broken `ListBase` linkage was found.

## Before / After

| Check | Before fix (Codex Block A / baseline log) | After fix (W289 verified) |
| --- | --- | --- |
| `bNodeTreeInterfaceSocket` string allocations | `7 / 10` distinct (`mistral_scene110_owned_strings` FAIL) | `10 / 10` distinct (`PASS`, raw & Zstd) |
| Raw `.blend` `LargeBHead8` audit | 3 duplicate refs in `NT` interface strings | `117` blocks, `116` unique nonzero `old_ptr` (`ENDB=0`), `0` global dups, `0` per-ID `DATA` dups |
| Blender save duplicate old-address warnings | `3` | `0` across all 6 runs |
| Blender process exit code | `3221225477` (`0xC0000005`) | `0` across all 6 runs |

## Verification Results

1. **Cargo tests (`--offline -p aether_dna --target-dir target/sub_w289 --quiet`)**: exit `0`, **`13 / 13 PASS`** (`11` lib + `1` `mistral_scene110_owned_strings` + `1` `wave84_scene`, `0` doc tests, `0` warnings).
2. **Differential verification ([verify_w289_dna_scene110.py](../tests/differential/verify_w289_dna_scene110.py) → [w289_dna_parity_report.json](../mapping/w289_dna_parity_report.json))**: exit `0`, **`PASS`**:
   - `ext110_raw.blend`:
     - `original_ext110_raw.blend` (`load_ui=False --threads 1`): exit `0`, `0` dup warnings, `1` benign `Library file, loading empty scene` warning (`FileGlobal.curscreen` is null for headless scene files; `blendfile.cc:956`), `max_abs_error = 0.0`, `save_result = ["FINISHED"]`.
     - `resaved_ext110_raw.blend` (`load_ui=False --threads 1`, re-saved a second time): exit `0`, `0` dup warnings, `0` empty-scene warnings, `max_abs_error = 0.0`, `save_result = ["FINISHED"]`.
     - `original_load_ui_ext110_raw.blend` (`load_ui=True`, default threads): exit `0`, `0` dup warnings, `1` empty-scene warning, `max_abs_error = 0.0`, `save_result = ["FINISHED"]`.
     - Rust `scene110.exe` re-read of `resaved1_ext110_raw.blend`: exit `0`.
   - `ext110_zstd.blend`:
     - Identical results on all 3 Blender phases (`exit_code = 0`, `0` dup warnings, `0` empty-scene warnings on re-saved file, `max_abs_error = 0.0`) and Rust `scene110.exe` re-read exit `0`.
   - Evaluated values verified exact on every phase: driver `SUM` valid (`TRANSFORMS` → `DriverSrc` `LOC_X`), frame `1` → `2.25`, frame `25` → `4.0`, `GeoNodes` `NODES` / `GeometryNodeTree` (`NodeGroupInput → GeometryNodeTransform → NodeGroupOutput`, 2 links), `8` vertices, `z_min = 1.0`, `z_max = 2.0`, 2 interface sockets (`Socket_0` INPUT, `Socket_1` OUTPUT, empty `description` / `default_attribute_name`).
   - Empty `stderr` across all 6 Blender invocations; temp files removed (`temp_removed = true`).
3. **Non-regression (`verify_codex_full_advanced.py --bin-dir target/sub_w289/debug/examples`, report redirected to temp dir so `mapping/codex_*` were not touched)**: exit `0`, **`44/44 exact`** (`failures = 0`).

## Binary & Source SHA-256

- `crates/aether_dna/src/writer/scene_ext110.rs`: `70f5f6e59636bc38e733241a7b5ed2551ad1e203fdca150ea5daea509be8bd41`
- `target/sub_w289/debug/examples/scene110.exe`: `52f6dce12d99e7c27f47c432b549f48e9cb4737324e62fe3da740b592d77f63a`
- `target/sub_w289/debug/examples/scene101.exe`: `9695e91c32b3a6c6f57155893f4aacd5431c331ad16c9369c2fb4f4ed4255bcf`
- `target/sub_w289/debug/examples/scene116.exe`: `af429bf1b338d6ecd5b0cb994c609e587c75a2c786c68a834681edeef4174fb1`

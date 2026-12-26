# W288 Validation Report: `aether_mcp` (21 Ledger Operators + Bridge Autonomy Audit)

- **Date:** 2026-12-25
- **Target dir:** `target/sub_w288`
- **Driver:** `target/sub_w288/debug/examples/w288_mcp_driver.exe` (MCP JSON-RPC 2.0 over stdio, `--no-bridge`)
- **Report JSON:** [w288_mcp_parity_report.json](../mapping/w288_mcp_parity_report.json)
- **Verification script:** [verify_w288_mcp.py](../tests/differential/verify_w288_mcp.py)

## 1. Summary

| Check | Result |
| --- | --- |
| 21 `PARTIAL` operators in `mapping/codex_w2_operators_ledger.json` | **21/21 PASS** (real state mutations, error paths, bounds checks, undo/redo) |
| Rust `aether_mcp` tests (`--target-dir target/sub_w288`, `0` warnings) | **79 passed, 0 failed** (lib 25 + codex_w2_operators 27 + w288_blender_free_and_security 3 + wave83_routes 2 + codex_operators 11 + codex_w2_context_guards 4 + wave84_session 2 + wave85_edit_mode 2 + wave96 1 + wave97 1 + wave98 1) |
| Blender-free headless MCP autonomy (`initialize`, `tools/list`, `mesh.create`, `modifier.add`/`apply`, `scene.inspect`, `animation.*`, `render.passes`) | **PASS** (no Blender executable or `blender_adapter/aether_bridge.py`; `HeroCube`/`Cube` rendered with `rust_native`, visibility `0.3698`) |
| Security refusals (`console.execute`, `text.run_script`, `script.python_file_run`) | **PASS** (8/8 stdio payloads + 18 Rust assertions rejected) |
| `mapping/wave84_operator_audit.json` missing 60 IDs | **PASS** (60/60 GUI/OS/network/extension/viewport; 0 core headless 3D modeling/animation/render ops) |

## 2. Changes Made (Strict Ownership)

- **Modified** `crates/aether_mcp/src/ops_codex_w2_socket_items.rs`:
  - Added optional `from_index` / `to_index` reordering across all 11 `node.*_item_move` operators backed directly by `aether_nodes::codex_w2::graph::SocketItemCollection::move_index(from, to)`.
  - Enforces mutual exclusion with `direction`, requires both integer indices, rejects out-of-bounds indices without mutation, treats `from_index == to_index` as `changed: false`, preserves active item ID tracking and stable wire identifiers, and records undo/redo steps in `SOCKET_ITEMS` history.
  - Preserves existing Blender 5.2.2 `direction: "UP" | "DOWN"` path unchanged.
- **Modified** `crates/aether_mcp/src/lib.rs` (line 3315):
  - Removed 3 unreachable duplicate literals (`sequencer.duplicate_move`, `sequencer.duplicate_move_linked`, `sequencer.movie_strip_add`) from the fallback match arm; `operator.execute` already routes them to `ops_codex_w2_timeline::execute` at line 1506.
- **Added** `crates/aether_mcp/examples/w288_mcp_driver.rs` (`#![forbid(unsafe_code)]`) for stdio JSON-RPC 2.0 verification with `--no-bridge`.
- **Added** `crates/aether_mcp/tests/w288_blender_free_and_security.rs` (`#![forbid(unsafe_code)]`).
- **Added** `tests/differential/verify_w288_mcp.py` and generated `mapping/w288_mcp_parity_report.json`.
- Did **not** modify `blender_adapter/aether_bridge.py`, `mapping/codex_w2_operators_ledger.json`, `upstream/blender`, any other crate, or global docs.

## 3. Status of All 21 Remaining Ledger Operators

All 21 `PARTIAL` entries in `mapping/codex_w2_operators_ledger.json` are implemented in pure Rust inside `crates/aether_mcp/src/ops_codex_w2_*.rs` and passed live stdio JSON-RPC 2.0 verification with zero Blender dependency. Their bounded scopes remain honest (ledger file itself was kept read-only):

| Operator | Handler | Classification | W288 Checks | Known Scope / Limits |
| --- | --- | --- | --- | --- |
| `anim.version_bone_hide_property` | `ops_codex_w2_slots.rs` | `PURE_RUST_HEADLESS` | **PASS** (`no_context_err`, `copy_curve`, `idempotent_noop`, `undo_redo`) | Typed native `SlottedAction` registry (first layer / keyframe strip, scalar unique bone names); no legacy flat-action collision or `.blend` writeback. |
| `clip.open` | `ops_codex_w2_clip.rs` + `ops_codex_w2_clip_media.rs` | `PURE_RUST_HEADLESS_VALIDATED_PATH` | **PASS** (`missing_path_err`, `traversal_err`, `missing_file_err`, `open_avi_decode`, `reopen_same_source`) | Explicit workspace-relative single uncompressed bottom-up BGR24 AVI; refuses missing path / traversal / escape. No GUI dialog, image sequences, or compressed codecs. |
| `clip.reload` | `ops_codex_w2_clip.rs` + `ops_codex_w2_clip_media.rs` | `PURE_RUST_HEADLESS_VALIDATED_PATH` | **PASS** (`no_loaded_clip_err`, `corrupt_reload_atomic_err`, `reload_updated_bytes_preserves_tracks`, `undo_redo`) | Atomic decode before replacing active clip source; preserves markers/tracks; never writes source media. |
| `clip.track_settings_to_track` | `ops_codex_w2_clip.rs` | `PURE_RUST_HEADLESS` | **PASS** (`no_context_err`, `missing_active_err`, `copy_settings_and_window`, `idempotent_noop`, `undo_redo`) | Point-marker `TrackSettings` and `MarkerWindow` copy via binary search clamping; requires active tracking context. |
| `grease_pencil.duplicate_move` | `ops_codex_w2_gp.rs` | `PURE_RUST_HEADLESS` | **PASS** (`no_context_err`, `duplicate_translate_attrs`, `selection_updated`, `undo_redo`) | One visible unlocked `POLY` layer, whole strokes, preserves all stroke attrs (`radii`, `opacities`, `colors`, `uvs`, `weights`, `cyclic`, `material_index`) + `[dx, dy, dz]` translate. |
| `node.closure_input_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks incl. `from_index`/`to_index`, OOB err, mixed err, no-op, undo/redo, `direction`) | Ordered `NodeClosureOutput.input_items` (paired `NodeClosureInput`, `Item_`). |
| `node.closure_output_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks) | Ordered `NodeClosureOutput.output_items` (`Item_`). |
| `node.closure_to_list_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks) | Ordered `GeometryNodeClosureToList.list_items` (`List_`). |
| `node.evaluate_closure_input_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks) | Ordered `NodeEvaluateClosure.input_items` (`Item_`). |
| `node.evaluate_closure_output_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks) | Ordered `NodeEvaluateClosure.output_items` (`Item_`). |
| `node.field_to_grid_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks) | Ordered `GeometryNodeFieldToGrid.grid_items` (`Field_` / `Grid_`). |
| `node.field_to_list_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks) | Ordered `GeometryNodeFieldToList.list_items` (`Field_` / `List_`). |
| `node.foreach_geometry_element_zone_generation_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks) | Ordered `GeometryNodeForeachGeometryElementOutput.generation_items` (`Generation_`). |
| `node.foreach_geometry_element_zone_input_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks) | Ordered `GeometryNodeForeachGeometryElementOutput.input_items` (paired input node, `Input_`). |
| `node.foreach_geometry_element_zone_main_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks) | Ordered `GeometryNodeForeachGeometryElementOutput.main_items` (`Main_`). |
| `node.sample_attribute_items_item_move` | `ops_codex_w2_socket_items.rs` | `PURE_RUST_HEADLESS` | **PASS** (7 checks) | Ordered `ShaderNodeRaycast.sample_attribute_items` (`Value_` / `Attribute_`). |
| `sequencer.deinterlace_selected_movies` | `ops_codex_w2_timeline.rs` + `ops_codex_w2_movie.rs` | `PURE_RUST_HEADLESS_VALIDATED_PATH` | **PASS** (`empty_timeline_err`, `deinterlace_pixel_mutation`, `idempotent_noop`, `undo_redo`) | Uncompressed bottom-up BGR24 AVI; toggles `deinterlace` and alters decoded `sequencer.movie_frame` RGB output (`000000ffffff000000ffffff` -> `004040ff7f7f008080ffbfbf`). |
| `sequencer.duplicate_move` | `ops_codex_w2_timeline.rs` | `PURE_RUST_HEADLESS` | **PASS** (`no_slide_err`, `overlap_err`, `duplicate_offset`, `undo_redo`) | Collision-free integer `[frames, channels]` delta on `StripKind::Color` strips without advanced metadata. Refuses non-Color strips / missing slide value / overlaps. |
| `sequencer.duplicate_move_linked` | `ops_codex_w2_timeline.rs` | `PURE_RUST_HEADLESS` | **PASS** (`no_slide_err`, `linked_flag_conflict_err`, `duplicate_linked_offset`, `undo`) | Same bounded Color-strip scope as `duplicate_move`; rejects conflicting `SEQUENCER_OT_duplicate.linked=false`. |
| `sequencer.select_handles` | `ops_codex_w2_timeline.rs` | `PURE_RUST_HEADLESS` | **PASS** (`empty_timeline_err`, `invalid_side_err`, `left_handles_selected`, `undo_redo`) | Supports all 6 modes (`LEFT`, `RIGHT`, `BOTH`, `LEFT_NEIGHBOR`, `RIGHT_NEIGHBOR`, `BOTH_NEIGHBORS`) on flat timelines; refuses nested/retiming context. |
| `wm.drop_import_file` | `ops_codex_w2_drop.rs` | `PURE_RUST_HEADLESS_VALIDATED_PATH` | **PASS** (`no_path_err`, `escape_err`, `atomic_batch_rollback`, `stl_import_weld`, `undo_redo`) | Bounded canonical workspace-confined binary STL import with vertex welding, degenerate/duplicate filtering, and all-or-nothing batch rollback. No GUI file drop or external handlers. |

## 4. `bridge.rs` and `blender_adapter/aether_bridge.py` Autonomy Audit

Grep across all `crates/**/*.rs` for `run_bridge_command|BlenderBridgeConfig|aether_bridge\.py` produced 16 matches (full list in `mapping/w288_mcp_parity_report.json`):

- **Production MCP callers (`crates/aether_mcp/src/lib.rs`):**
  1. Struct field & discovery: `pub bridge: bridge::BlenderBridgeConfig` (line 126), `BlenderBridgeConfig::discover(&root)` (line 158) — lazy config only; does **not** spawn Blender or require `aether_bridge.py` on boot.
  2. `blender.inspect_blend` (line 3403) — **pure-Rust `aether_dna` by default** (`use_blender_bridge` defaults to `false`). Invokes `bridge::run_bridge_command(..., "inspect_scene", ...)` only when the caller explicitly passes `use_blender_bridge: true`.
  3. `blender.compare_cube_bevel` (line 3427) — opt-in legacy differential comparison tool (`blender_bridge_temporary`), invoking `run_bridge_command(..., "create_demo_cube_bevel", ...)`.
- **Bridge module itself:** `crates/aether_mcp/src/bridge.rs` (lines 1, 13, 18, 28, 82, 83) — returns explicit `AetherError::BridgeError("Adapter script missing: ...")` when `aether_bridge.py` is absent.
- **Non-server example caller:** `crates/aether_cli/examples/wave129.rs` (lines 4, 156, 162) — standalone CLI differential verification example only.
- **W288 test/driver comments & negative fixtures:** `crates/aether_mcp/examples/w288_mcp_driver.rs` (line 9), `crates/aether_mcp/tests/w288_blender_free_and_security.rs` (lines 7, 329).

`blender_adapter/aether_bridge.py` remains untouched and strictly typed (`create_demo_cube_bevel`, `inspect_scene`). Headless MCP boots, inspects, models, animates, and renders with zero dependency on Blender or `aether_bridge.py`.

## 5. Security Note (`script.*`, `console.*`, `text.run_script`)

- Arbitrary host Python execution, OS/shell commands, `eval`/`exec`, imports other than `import bpy`, semicolons/backslashes, recursive `bpy.ops.script.*` / `bpy.ops.console.*` / `bpy.ops.text.run_script` calls, and workspace-escaping paths are **strictly rejected** by `aether_python::parse_safe_bpy_script` and `ops_wave147.rs`.
- **Honest nuance:** Existing `ops_wave147.rs` (covered by existing unit test `wave147_console_and_safe_bpy_scripts_work_and_block_os`) accepts declarative `bpy.ops.<mod>.<op>(...)` lines via the pure-Rust sandboxed parser rather than refusing all calls unconditionally. `ops_wave147.rs` was left intact to avoid breaking existing behavior and tests.

## 6. Audit of the 60 Missing IDs in `mapping/wave84_operator_audit.json`

`mapping/wave84_operator_audit.json` reports `runtime=2499`, `routed=2439`, `described_native=2225`, `refused=214`, `missing=60`:

| Module | Count | Category |
| --- | --- | --- |
| `ui` | 15 | Buttons, drag-drop, eyedroppers, UI source jumps |
| `extensions` | 9 | Extension package install/uninstall/upgrade, online repo sync, drop/popup |
| `preferences` | 7 | Addon/theme/studiolight/app-template install, OS `.blend` file association, URL drop |
| `asset` | 6 | Asset download, bundle install, containing `.blend` open/browse, UI screenshot preview |
| `screen` | 6 | Action zones, region merge/blend/context menu, GUI window/area screenshots |
| `file` | 4 | External OS file ops, filepath drop, mouse execute, box select |
| `buttons` | 3 | Context menu, OS directory/file browse dialogs |
| `view2d` | 3 | 2D edge pan, NDOF, scrollbar drag |
| `gizmogroup` | 2 | Interactive gizmo select/tweak |
| `paintcurve` | 2 | Interactive 2D stroke curve draw/slide |
| `text` | 2 | Jump to file at pointer, scrollbar |
| `info` | 1 | Info log box select |

Zero missing IDs belong to headless 3D modeling, sculpting, rigging, animation, node graph, shader, material, modifier, geometry, or offscreen render modules.

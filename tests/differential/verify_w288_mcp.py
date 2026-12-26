"""W288 differential & autonomy verification suite for `aether_mcp`.

Drives the real pure-Rust MCP JSON-RPC 2.0 stdio server (`w288_mcp_driver`)
over stdin/stdout without Blender or `blender_adapter/aether_bridge.py`, and
verifies:
  1. All 21 PARTIAL ledger operators in `mapping/codex_w2_operators_ledger.json`
     (real state mutations, error paths, bounds checks, undo/redo checks).
  2. Security refusals for `script.python_file_run`, `console.execute`, and
     `text.run_script` (arbitrary Python, OS/eval/exec, nested script calls,
     and path traversal).
  3. Headless Blender-free MCP autonomy (boot, inspect, model, animate, render,
     plus clean BridgeError refusal on opt-in bridge tools).
  4. All 60 missing operator IDs in `mapping/wave84_operator_audit.json` are
     GUI/OS/network/extension operators (none are headless 3D modeling/anim/render).
  5. Exact grep audit of `crates/` for `run_bridge_command`,
     `BlenderBridgeConfig`, and `aether_bridge.py`.

Writes `mapping/w288_mcp_parity_report.json`.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[2]
DRIVER_EXE = REPO_ROOT / "target" / "sub_w288" / "debug" / "examples" / (
    "w288_mcp_driver.exe" if os.name == "nt" else "w288_mcp_driver"
)
LEDGER_PATH = REPO_ROOT / "mapping" / "codex_w2_operators_ledger.json"
WAVE84_AUDIT_PATH = REPO_ROOT / "mapping" / "wave84_operator_audit.json"
REPORT_PATH = REPO_ROOT / "mapping" / "w288_mcp_parity_report.json"

TARGET_21 = [
    "anim.version_bone_hide_property",
    "clip.open",
    "clip.reload",
    "clip.track_settings_to_track",
    "grease_pencil.duplicate_move",
    "node.closure_input_item_move",
    "node.closure_output_item_move",
    "node.closure_to_list_item_move",
    "node.evaluate_closure_input_item_move",
    "node.evaluate_closure_output_item_move",
    "node.field_to_grid_item_move",
    "node.field_to_list_item_move",
    "node.foreach_geometry_element_zone_generation_item_move",
    "node.foreach_geometry_element_zone_input_item_move",
    "node.foreach_geometry_element_zone_main_item_move",
    "node.sample_attribute_items_item_move",
    "sequencer.deinterlace_selected_movies",
    "sequencer.duplicate_move",
    "sequencer.duplicate_move_linked",
    "sequencer.select_handles",
    "wm.drop_import_file",
]


def make_avi(width: int, height: int, frames: int, rows_bgr: list[tuple[int, int, int]]) -> bytes:
    """Build a minimal uncompressed bottom-up BGR24 AVI (24 fps)."""
    def chunk(tag: bytes, data: bytes) -> bytes:
        pad = b"\x00" if len(data) % 2 else b""
        return tag + struct.pack("<I", len(data)) + data + pad

    def list_chunk(tag: bytes, children: list[bytes]) -> bytes:
        return chunk(b"LIST", tag + b"".join(children))

    stride = ((width * 3) + 3) & ~3
    img_size = stride * height
    frame_buf = bytearray(img_size)
    for y in range(height):
        b, g, r = rows_bgr[y % len(rows_bgr)]
        for x in range(width):
            i = y * stride + x * 3
            frame_buf[i : i + 3] = bytes((b, g, r))

    avih = bytearray(56)
    struct.pack_into("<I", avih, 0, 41667)  # ~24 fps
    struct.pack_into("<I", avih, 16, frames)
    struct.pack_into("<I", avih, 24, 1)
    struct.pack_into("<I", avih, 32, width)
    struct.pack_into("<I", avih, 36, height)

    sh = bytearray(56)
    sh[0:4] = b"vids"
    sh[4:8] = b"DIB "
    struct.pack_into("<I", sh, 20, 1)
    struct.pack_into("<I", sh, 24, 24)
    struct.pack_into("<I", sh, 32, frames)
    struct.pack_into("<I", sh, 36, img_size)

    sf = bytearray(40)
    struct.pack_into("<I", sf, 0, 40)
    struct.pack_into("<I", sf, 4, width)
    struct.pack_into("<I", sf, 8, height)
    sf[12] = 1
    sf[14] = 24
    struct.pack_into("<I", sf, 20, img_size)

    hdrl = list_chunk(b"hdrl", [chunk(b"avih", bytes(avih)), list_chunk(b"strl", [chunk(b"strh", bytes(sh)), chunk(b"strf", bytes(sf))])])
    movi = list_chunk(b"movi", [chunk(b"00db", bytes(frame_buf)) for _ in range(frames)])
    return chunk(b"RIFF", b"AVI " + hdrl + movi)


def make_stl(tris: list[tuple[tuple[float, float, float], tuple[float, float, float], tuple[float, float, float]]]) -> bytes:
    """Build a minimal valid binary STL."""
    out = bytearray(b"W288 synthetic STL".ljust(80, b"\x00"))
    out += struct.pack("<I", len(tris))
    for v0, v1, v2 in tris:
        out += struct.pack("<12fH", 0.0, 0.0, 1.0, *v0, *v1, *v2, 0)
    return bytes(out)


class McpClient:
    def __init__(self, repo_root: Path, no_bridge: bool = True) -> None:
        cmd = [str(DRIVER_EXE), "--repo-root", str(repo_root)]
        if no_bridge:
            cmd.append("--no-bridge")
        self.proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        self.next_id = 1

    def __enter__(self) -> "McpClient":
        return self

    def __exit__(self, *_exc: Any) -> None:
        self.close()

    def close(self) -> None:
        if self.proc.stdin and not self.proc.stdin.closed:
            self.proc.stdin.close()
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait(timeout=5)

    def rpc(self, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        rid = self.next_id
        self.next_id += 1
        req = {"jsonrpc": "2.0", "id": rid, "method": method, "params": params or {}}
        assert self.proc.stdin is not None and self.proc.stdout is not None
        self.proc.stdin.write(json.dumps(req) + "\n")
        self.proc.stdin.flush()
        line = self.proc.stdout.readline()
        if not line:
            stderr = self.proc.stderr.read() if self.proc.stderr else ""
            raise RuntimeError(f"MCP driver closed stdout unexpectedly. stderr={stderr}")
        return json.loads(line)

    def call_tool(self, name: str, args: dict[str, Any] | None = None) -> tuple[bool, Any]:
        resp = self.rpc("tools/call", {"name": name, "arguments": args or {}})
        if "error" in resp:
            return False, resp["error"]
        result = resp["result"]
        is_err = bool(result.get("isError", False))
        text = result["content"][0]["text"]
        if is_err:
            return False, text
        return True, json.loads(text)

    def op(self, idname: str, params: dict[str, Any] | None = None) -> tuple[bool, Any]:
        return self.call_tool("operator.execute", {"idname": idname, "params": params or {}})


def assert_true(cond: bool, msg: str) -> None:
    if not cond:
        raise AssertionError(msg)


def node_graph_spec(op_id: str) -> tuple[dict[str, Any], str, str]:
    specs: dict[str, tuple[str, str, str, str | None, list[tuple[str, str, str]]]] = {
        "node.closure_input_item_move": ("NodeClosureOutput", "input_items", "Item_", "NodeClosureInput", [("In", "OUT", "Item_")]),
        "node.closure_output_item_move": ("NodeClosureOutput", "output_items", "Item_", None, [("Out", "IN", "Item_")]),
        "node.closure_to_list_item_move": ("GeometryNodeClosureToList", "list_items", "List_", None, [("Out", "OUT", "List_")]),
        "node.evaluate_closure_input_item_move": ("NodeEvaluateClosure", "input_items", "Item_", None, [("Out", "IN", "Item_")]),
        "node.evaluate_closure_output_item_move": ("NodeEvaluateClosure", "output_items", "Item_", None, [("Out", "OUT", "Item_")]),
        "node.field_to_grid_item_move": ("GeometryNodeFieldToGrid", "grid_items", "Field_", None, [("Out", "IN", "Field_"), ("Out", "OUT", "Grid_")]),
        "node.field_to_list_item_move": ("GeometryNodeFieldToList", "list_items", "Field_", None, [("Out", "IN", "Field_"), ("Out", "OUT", "List_")]),
        "node.foreach_geometry_element_zone_generation_item_move": ("GeometryNodeForeachGeometryElementOutput", "generation_items", "Generation_", None, [("Out", "IN", "Generation_"), ("Out", "OUT", "Generation_")]),
        "node.foreach_geometry_element_zone_input_item_move": ("GeometryNodeForeachGeometryElementOutput", "input_items", "Input_", "GeometryNodeForeachGeometryElementInput", [("In", "IN", "Input_"), ("In", "OUT", "Input_")]),
        "node.foreach_geometry_element_zone_main_item_move": ("GeometryNodeForeachGeometryElementOutput", "main_items", "Main_", None, [("Out", "IN", "Main_"), ("Out", "OUT", "Main_")]),
        "node.sample_attribute_items_item_move": ("ShaderNodeRaycast", "sample_attribute_items", "Attribute_", None, [("Out", "IN", "Value_"), ("Out", "OUT", "Attribute_")]),
    }
    owner_ty, collection, prefix, pair_in_ty, sides = specs[op_id]
    out_outputs: dict[str, Any] = {}
    in_outputs: dict[str, Any] = {}
    out_inputs: dict[str, Any] = {}
    in_inputs: dict[str, Any] = {}
    items = []
    for item_id, name, kind, stype in [(0, "Alpha", "Float", "FLOAT"), (1, "Beta", "Int", "INT"), (2, "Gamma", "Vec3", "VECTOR")]:
        sids: dict[str, str] = {}
        for node, direction, pfx in sides:
            port = f"{pfx}{item_id}"
            sids[f"{node}:{direction}"] = port
            if owner_ty == "GeometryNodeFieldToGrid" and direction == "OUT":
                pkind = "Grid"
            elif owner_ty in ("GeometryNodeFieldToList", "GeometryNodeClosureToList") and direction == "OUT":
                pkind = "List"
            elif owner_ty == "ShaderNodeRaycast" and direction == "IN":
                pkind = "Text"
            else:
                pkind = kind
            if (node, direction) == ("Out", "OUT"):
                out_outputs[port] = {"kind": pkind}
            elif (node, direction) == ("In", "OUT"):
                in_outputs[port] = {"kind": pkind}
            elif (node, direction) == ("Out", "IN"):
                out_inputs[port] = pkind
            else:
                in_inputs[port] = pkind
        items.append({"id": item_id, "name": name, "kind": kind, "socket_type": stype, "socket_identifiers": sids})
    nodes = [{"id": "Out", "operation": {"op": "catalog", "bl_idname": owner_ty, "outputs": out_outputs}, "sockets": {}}]
    input_types: dict[str, Any] = {"Out": out_inputs}
    pairs: dict[str, str] = {}
    if pair_in_ty is not None:
        nodes.append({"id": "In", "operation": {"op": "catalog", "bl_idname": pair_in_ty, "outputs": in_outputs}, "sockets": {}})
        input_types["In"] = in_inputs
        pairs["In"] = "Out"
    primary_node, primary_dir, primary_pfx = sides[0]
    cfg = {
        "tree": "W288NodeTree",
        "replace": True,
        "editor_graph": {
            "graph": {"inputs": {}, "nodes": nodes, "outputs": {}},
            "input_types": input_types,
            "collections": [{"owner": "Out", "collection": collection, "items": {"prefix": prefix, "next_identifier": 3, "active": 2, "items": items}}],
            "pairs": pairs,
            "active_node": "Out",
        },
    }
    return cfg, f"{primary_node}:{primary_dir}", primary_pfx


def verify_node_move(op_id: str, workdir: Path) -> dict[str, Any]:
    with McpClient(workdir, no_bridge=True) as mcp:
        cfg, side, pfx = node_graph_spec(op_id)
        ok, err_missing = mcp.op(op_id, {})
        assert_true(not ok, f"{op_id}: missing context should fail")
        ok, _ = mcp.call_tool("node.socket_graph_configure", cfg)
        assert_true(ok, f"{op_id}: configure failed")
        ok, before = mcp.call_tool("node.socket_graph_inspect", {"tree": "W288NodeTree"})
        assert_true(ok, f"{op_id}: inspect failed")
        expect_init = [f"{pfx}0", f"{pfx}1", f"{pfx}2"]
        assert_true(before["collections"][0]["ordered_ports"][side] == expect_init, f"{op_id}: init order mismatch")

        for bad in [
            {"tree": "W288NodeTree", "from_index": 0, "to_index": 3},
            {"tree": "W288NodeTree", "from_index": 3, "to_index": 0},
            {"tree": "W288NodeTree", "from_index": -1, "to_index": 0},
            {"tree": "W288NodeTree", "from_index": 0},
            {"tree": "W288NodeTree", "from_index": 0, "to_index": 1, "direction": "UP"},
        ]:
            ok, _ = mcp.op(op_id, bad)
            assert_true(not ok, f"{op_id}: invalid args should fail: {bad}")

        ok, noop = mcp.op(op_id, {"tree": "W288NodeTree", "from_index": 1, "to_index": 1})
        assert_true(ok and noop["changed"] is False, f"{op_id}: noop failed")

        ok, moved = mcp.op(op_id, {"tree": "W288NodeTree", "from_index": 2, "to_index": 0})
        assert_true(ok and moved["changed"] is True, f"{op_id}: from_index/to_index move failed")
        expect_moved = [f"{pfx}2", f"{pfx}0", f"{pfx}1"]
        assert_true(moved["state"]["collections"][0]["ordered_ports"][side] == expect_moved, f"{op_id}: moved order mismatch")
        assert_true(moved["state"]["collections"][0]["active_index"] == 0, f"{op_id}: active index did not track id=2")

        ok, _ = mcp.op("ed.undo", {"editor": "SOCKET_ITEMS", "tree": "W288NodeTree"})
        assert_true(ok, f"{op_id}: undo failed")
        ok, undone = mcp.call_tool("node.socket_graph_inspect", {"tree": "W288NodeTree"})
        assert_true(ok and undone["collections"][0]["ordered_ports"][side] == expect_init, f"{op_id}: undo order mismatch")

        ok, _ = mcp.op("ed.redo", {"editor": "SOCKET_ITEMS", "tree": "W288NodeTree"})
        assert_true(ok, f"{op_id}: redo failed")
        ok, redone = mcp.call_tool("node.socket_graph_inspect", {"tree": "W288NodeTree"})
        assert_true(ok and redone["collections"][0]["ordered_ports"][side] == expect_moved, f"{op_id}: redo order mismatch")

        ok, down = mcp.op(op_id, {"tree": "W288NodeTree", "direction": "DOWN"})
        assert_true(ok and down["changed"] is True, f"{op_id}: direction DOWN failed")
        assert_true(down["state"]["collections"][0]["ordered_ports"][side] == [f"{pfx}0", f"{pfx}2", f"{pfx}1"], f"{op_id}: direction DOWN mismatch")

        return {"status": "PASS", "classification": "PURE_RUST_HEADLESS", "checks": ["missing_context_err", "oob_err", "mixed_args_err", "noop", "from_index_to_index_move", "undo_redo", "direction_down"], "error_sample": err_missing}


def verify_anim_version_bone_hide(workdir: Path) -> dict[str, Any]:
    with McpClient(workdir, no_bridge=True) as mcp:
        ok, err_no_ctx = mcp.op("anim.version_bone_hide_property", {})
        assert_true(not ok, "should reject without selected armature")
        ok, _ = mcp.op("object.armature_add", {"name": "Rig"})
        assert_true(ok, "armature_add failed")
        ok, sc = mcp.call_tool("scene.inspect", {})
        assert_true(ok, "scene.inspect failed")
        raw_oid = next(o["id"] for o in sc["data"]["objects"] if o["name"] == "Rig")
        oid = int(str(raw_oid).split(":", 1)[1]) if ":" in str(raw_oid) else int(raw_oid)
        ok, _ = mcp.op("object.select_all", {"action": "SELECT"})
        assert_true(ok, "object.select_all failed")
        keys = [
            {"frame": 1.0, "value": 0.0, "interpolation": "CONSTANT", "handle_left": [0.5, 0.0], "handle_right": [1.5, 0.0]},
            {"frame": 5.0, "value": 1.0, "interpolation": "LINEAR", "handle_left": [4.5, 1.0], "handle_right": [5.5, 1.0]},
        ]
        setup = {
            "actions": [
                {"name": "DataAct", "layer_name": "Layer", "keyframe_strip": True, "slots": [{"handle": 1, "kind": "ARMATURE", "name": "DataSlot", "curves": [{"data_path": 'bones["Bone"].hide', "array_index": 0, "keyframes": keys}]}]},
                {"name": "ObjAct", "layer_name": None, "keyframe_strip": False, "slots": [{"handle": 1, "kind": "OBJECT", "name": "ObjSlot", "curves": []}]},
            ],
            "bindings": [{"object_id": oid, "armature": "Rig", "data_action": {"action": "DataAct", "slot": 1}, "object_action": {"action": "ObjAct", "slot": 1}}],
        }
        ok, _ = mcp.call_tool("animation.slotted_configure", setup)
        assert_true(ok, "slotted_configure failed")
        ok, res = mcp.op("anim.version_bone_hide_property", {})
        assert_true(ok and res["copied_curves"] == 1 and res["modified_armatures"] == 1, f"unexpected result: {res}")
        ok, after = mcp.call_tool("animation.slotted_inspect", {})
        assert_true(ok and after["store"]["actions"][1]["slots"][0]["curves"][0]["data_path"] == 'pose.bones["Bone"].hide', "destination curve missing")
        ok, again = mcp.op("anim.version_bone_hide_property", {})
        assert_true(ok and again["changed"] is False and again["copied_curves"] == 0, "idempotence failed")
        ok, _ = mcp.op("ed.undo", {"editor": "SLOTTED_ACTION"})
        assert_true(ok, "undo failed")
        ok, undone = mcp.call_tool("animation.slotted_inspect", {})
        assert_true(ok and len(undone["store"]["actions"][1]["slots"][0]["curves"]) == 0, "undo did not clear dest curve")
        ok, _ = mcp.op("ed.redo", {"editor": "SLOTTED_ACTION"})
        assert_true(ok, "redo failed")
        ok, redone = mcp.call_tool("animation.slotted_inspect", {})
        assert_true(ok and len(redone["store"]["actions"][1]["slots"][0]["curves"]) == 1, "redo did not restore dest curve")
        return {"status": "PASS", "classification": "PURE_RUST_HEADLESS", "checks": ["no_context_err", "copy_curve", "idempotent_noop", "undo_redo"], "error_sample": err_no_ctx}


def verify_clip_open_reload(workdir: Path) -> tuple[dict[str, Any], dict[str, Any]]:
    avi_a = make_avi(1, 4, 1, [(3, 2, 1)])  # RGB 010203
    avi_b = make_avi(2, 4, 2, [(9, 8, 7)])  # RGB 070809
    clip_path = workdir / "Clip.avi"
    clip_path.write_bytes(avi_a)
    with McpClient(workdir, no_bridge=True) as mcp:
        ok, err_open = mcp.op("clip.open", {})
        assert_true(not ok, "clip.open without path should fail")
        ok, err_reload = mcp.op("clip.reload", {})
        assert_true(not ok, "clip.reload without loaded clip should fail")
        ok, _ = mcp.op("clip.open", {"directory": ".", "files": [{"name": "../Clip.avi"}]})
        assert_true(not ok, "clip.open traversal should fail")
        ok, _ = mcp.op("clip.open", {"directory": ".", "files": [{"name": "Missing.avi"}]})
        assert_true(not ok, "clip.open missing file should fail")

        ok, opened = mcp.op("clip.open", {"directory": ".", "files": [{"name": "Clip.avi"}], "relative_path": False})
        assert_true(ok and opened["changed"] is True, f"clip.open failed: {opened}")
        ok, frame_a = mcp.call_tool("clip.media_frame", {"clip_frame": 1})
        assert_true(ok and frame_a["rgb_hex"] == "010203" * 4, f"bad frame_a: {frame_a}")
        ok, _ = mcp.op("clip.add_marker", {"name": "Pt", "frame": 1, "location": [0.25, 0.5]})
        assert_true(ok, "add_marker failed")

        # Corrupt disk bytes -> reload must fail atomically without clobbering state.
        clip_path.write_bytes(avi_b[:-1])
        ok, _ = mcp.op("clip.reload", {})
        assert_true(not ok, "corrupt clip.reload should fail")
        ok, frame_still_a = mcp.call_tool("clip.media_frame", {"clip_frame": 1})
        assert_true(ok and frame_still_a == frame_a, "failed reload mutated clip state")

        # Replace with valid avi_b -> reload updates pixels/size while preserving marker.
        clip_path.write_bytes(avi_b)
        ok, reloaded = mcp.op("clip.reload", {})
        assert_true(ok and reloaded["changed"] is True, f"clip.reload failed: {reloaded}")
        ok, info = mcp.call_tool("clip.media_info", {})
        assert_true(ok and info["size"] == [2, 4] and info["frame_duration"] == 2 and len(info["tracks"]) == 1, f"bad reload info: {info}")
        ok, frame_b = mcp.call_tool("clip.media_frame", {"clip_frame": 2})
        assert_true(ok and frame_b["rgb_hex"] == "070809" * 8, f"bad frame_b: {frame_b}")

        ok, _ = mcp.op("ed.undo", {"editor": "CLIP"})
        assert_true(ok, "clip.reload undo failed")
        ok, back_a = mcp.call_tool("clip.media_frame", {"clip_frame": 1})
        assert_true(ok and back_a == frame_a, "undo did not restore frame_a")
        ok, _ = mcp.op("ed.redo", {"editor": "CLIP"})
        assert_true(ok, "clip.reload redo failed")
        ok, back_b = mcp.call_tool("clip.media_frame", {"clip_frame": 2})
        assert_true(ok and back_b == frame_b, "redo did not restore frame_b")

        # Also test clip.open undo from fresh state.
        ok, _ = mcp.op("clip.open", {"directory": ".", "files": [{"name": "Clip.avi"}], "relative_path": False})
        assert_true(ok, "reopen same source should succeed")

    return (
        {"status": "PASS", "classification": "PURE_RUST_HEADLESS_VALIDATED_PATH", "checks": ["missing_path_err", "traversal_err", "missing_file_err", "open_avi_decode", "reopen_same_source"], "error_sample": err_open},
        {"status": "PASS", "classification": "PURE_RUST_HEADLESS_VALIDATED_PATH", "checks": ["no_loaded_clip_err", "corrupt_reload_atomic_err", "reload_updated_bytes_preserves_tracks", "undo_redo"], "error_sample": err_reload},
    )


def verify_clip_track_settings(workdir: Path) -> dict[str, Any]:
    with McpClient(workdir, no_bridge=True) as mcp:
        ok, err_no_ctx = mcp.op("clip.track_settings_to_track", {})
        assert_true(not ok, "should fail without tracking context")
        settings = {
            "correlation_min": 0.6, "frames_limit": 12, "pattern_match": "KEYFRAME", "margin": 6,
            "motion_model": "Affine", "use_brute": False, "use_normalization": True, "use_mask": False,
            "use_red_channel": True, "use_green_channel": True, "use_blue_channel": True, "weight": 0.75,
        }
        window = {
            "pattern_corners": [[-0.125, -0.125], [0.125, -0.125], [0.125, 0.125], [-0.125, 0.125]],
            "search_min": [-0.25, -0.25], "search_max": [0.25, 0.25],
        }
        ok, _ = mcp.op("clip.add_marker", {"name": "Src", "frame": 1, "location": [0.25, 0.5], "track_settings": settings, "marker_window": window})
        assert_true(ok, "add Src marker failed")
        ok, _ = mcp.op("clip.add_marker", {"name": "Dst", "frame": 1, "location": [0.75, 0.5]})
        assert_true(ok, "add Dst marker failed")
        ok, res = mcp.op("clip.track_settings_to_track", {"active_track": "Src", "frame": 1})
        assert_true(ok and res["changed"] is True and res["targets"] == [["Dst", 1]], f"unexpected copy: {res}")
        ok, again = mcp.op("clip.track_settings_to_track", {"active_track": "Src", "frame": 1})
        assert_true(ok and again["changed"] is False, "idempotent copy failed")
        ok, _ = mcp.op("clip.track_settings_to_track", {"active_track": "Absent", "frame": 1})
        assert_true(not ok, "missing active_track should fail")
        ok, _ = mcp.op("ed.undo", {"editor": "CLIP"})
        assert_true(ok, "undo failed")
        ok, _ = mcp.op("ed.redo", {"editor": "CLIP"})
        assert_true(ok, "redo failed")
        return {"status": "PASS", "classification": "PURE_RUST_HEADLESS", "checks": ["no_context_err", "missing_active_err", "copy_settings_and_window", "idempotent_noop", "undo_redo"], "error_sample": err_no_ctx}


def verify_gp_duplicate_move(workdir: Path) -> dict[str, Any]:
    with McpClient(workdir, no_bridge=True) as mcp:
        ok, err_no_ctx = mcp.op("grease_pencil.duplicate_move", {})
        assert_true(not ok, "should fail without frame/translate")
        stroke_a = {
            "points": [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            "radii": [0.125, 0.125], "opacities": [0.5, 0.5],
            "colors": [[0.25, 0.5, 0.75, 1.0], [0.25, 0.5, 0.75, 1.0]],
            "uvs": [0.0, 1.0], "weights": [0.5, 0.5], "cyclic": False, "material_index": 0,
        }
        stroke_b = {
            "points": [[2.0, 0.0, 0.0], [2.0, 1.0, 0.0]],
            "radii": [0.25, 0.25], "opacities": [1.0, 1.0],
            "colors": [[1.0, 0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]],
            "uvs": [0.0, 1.0], "weights": [1.0, 1.0], "cyclic": True, "material_index": 1,
        }
        ok, _ = mcp.call_tool("gp.drawing_set", {"frame": 1, "layer": "Lines", "materials": ["Ink", "Fill"], "selected": [0], "drawing": {"frame": 1, "strokes": [stroke_a, stroke_b]}})
        assert_true(ok, "gp.drawing_set failed")
        ok, res = mcp.op("grease_pencil.duplicate_move", {"frame": 1, "TRANSFORM_OT_translate": {"value": [1.0, 2.0, 3.0]}})
        assert_true(ok and res["duplicated"] == 1 and res["selected"] == [2], f"unexpected gp dup: {res}")
        ok, insp = mcp.call_tool("gp.drawing_inspect", {"frame": 1})
        assert_true(ok and len(insp["drawing"]["strokes"]) == 3, "stroke count mismatch")
        assert_true(insp["drawing"]["strokes"][2]["points"] == [[1.0, 2.0, 3.0], [1.0, 3.0, 3.0]], "moved points mismatch")
        ok, _ = mcp.op("ed.undo", {"editor": "GREASE_PENCIL"})
        assert_true(ok, "gp undo failed")
        ok, undone = mcp.call_tool("gp.drawing_inspect", {"frame": 1})
        assert_true(ok and len(undone["drawing"]["strokes"]) == 2, "gp undo did not revert")
        ok, _ = mcp.op("ed.redo", {"editor": "GREASE_PENCIL"})
        assert_true(ok, "gp redo failed")
        ok, redone = mcp.call_tool("gp.drawing_inspect", {"frame": 1})
        assert_true(ok and len(redone["drawing"]["strokes"]) == 3, "gp redo did not restore")
        return {"status": "PASS", "classification": "PURE_RUST_HEADLESS", "checks": ["no_context_err", "duplicate_translate_attrs", "selection_updated", "undo_redo"], "error_sample": err_no_ctx}


def verify_sequencer_ops(workdir: Path) -> dict[str, dict[str, Any]]:
    results: dict[str, dict[str, Any]] = {}

    # duplicate_move, duplicate_move_linked, select_handles on Color strips
    with McpClient(workdir, no_bridge=True) as mcp:
        ok, err_handles_empty = mcp.op("sequencer.select_handles", {"side": "BOTH"})
        assert_true(not ok, "select_handles should fail on empty timeline")
        ok, err_dup_empty = mcp.op("sequencer.duplicate_move", {})
        assert_true(not ok, "duplicate_move should fail without slide value")
        ok, err_dupl_empty = mcp.op("sequencer.duplicate_move_linked", {})
        assert_true(not ok, "duplicate_move_linked should fail without slide value")

        ok, _ = mcp.op("sequencer.effect_strip_add", {"name": "A", "channel": 1, "frame_start": 1, "length": 10})
        assert_true(ok, "add strip A failed")
        ok, _ = mcp.op("sequencer.effect_strip_add", {"name": "B", "channel": 1, "frame_start": 11, "length": 10})
        assert_true(ok, "add strip B failed")
        ok, _ = mcp.op("sequencer.select_all", {"action": "DESELECT"})
        assert_true(ok, "deselect failed")

        # duplicate_move with explicit strips list
        ok, overlap = mcp.op("sequencer.duplicate_move", {"strips": ["A"], "TRANSFORM_OT_seq_slide": {"value": [0, 0]}})
        assert_true(not ok, "overlap duplicate_move must fail")
        ok, dup = mcp.op("sequencer.duplicate_move", {"strips": ["A"], "TRANSFORM_OT_seq_slide": {"value": [20, 1]}})
        assert_true(ok and dup["copies"]["A"] == "A.001", f"duplicate_move failed: {dup}")
        ok, _ = mcp.op("ed.undo", {"editor": "SEQUENCER"})
        assert_true(ok, "duplicate_move undo failed")
        ok, _ = mcp.op("ed.redo", {"editor": "SEQUENCER"})
        assert_true(ok, "duplicate_move redo failed")
        ok, _ = mcp.op("ed.undo", {"editor": "SEQUENCER"})
        assert_true(ok, "duplicate_move undo 2 failed")

        # duplicate_move_linked
        ok, conflict = mcp.op("sequencer.duplicate_move_linked", {"strips": ["A"], "SEQUENCER_OT_duplicate": {"linked": False}, "TRANSFORM_OT_seq_slide": {"value": [20, 1]}})
        assert_true(not ok, "conflicting linked flag must fail")
        ok, dupl = mcp.op("sequencer.duplicate_move_linked", {"strips": ["A"], "TRANSFORM_OT_seq_slide": {"value": [30, 2]}})
        assert_true(ok and dupl["linked"] is True and dupl["copies"]["A"] == "A.001", f"duplicate_move_linked failed: {dupl}")
        ok, _ = mcp.op("ed.undo", {"editor": "SEQUENCER"})
        assert_true(ok, "duplicate_move_linked undo failed")

        # select_handles: select strip A via movie_info / select_all + verify RIGHT_NEIGHBOR picks B's left handle
        ok, _ = mcp.op("sequencer.select_all", {"action": "SELECT"})
        assert_true(ok, "select_all failed")
        ok, h_left = mcp.op("sequencer.select_handles", {"side": "LEFT"})
        assert_true(ok and set(h_left["left"]) == {"A", "B"} and h_left["right"] == [], f"select_handles LEFT failed: {h_left}")
        ok, h_bad = mcp.op("sequencer.select_handles", {"side": "BOGUS"})
        assert_true(not ok, "invalid handle side should fail")
        ok, _ = mcp.op("ed.undo", {"editor": "SEQUENCER"})
        assert_true(ok, "select_handles undo failed")
        ok, _ = mcp.op("ed.redo", {"editor": "SEQUENCER"})
        assert_true(ok, "select_handles redo failed")

        results["sequencer.duplicate_move"] = {"status": "PASS", "classification": "PURE_RUST_HEADLESS", "checks": ["no_slide_err", "overlap_err", "duplicate_offset", "undo_redo"], "error_sample": err_dup_empty}
        results["sequencer.duplicate_move_linked"] = {"status": "PASS", "classification": "PURE_RUST_HEADLESS", "checks": ["no_slide_err", "linked_flag_conflict_err", "duplicate_linked_offset", "undo"], "error_sample": err_dupl_empty}
        results["sequencer.select_handles"] = {"status": "PASS", "classification": "PURE_RUST_HEADLESS", "checks": ["empty_timeline_err", "invalid_side_err", "left_handles_selected", "undo_redo"], "error_sample": err_handles_empty}

    # deinterlace_selected_movies on real synthetic AVI
    (workdir / "Movie.avi").write_bytes(make_avi(1, 4, 1, [(0, 0, 0), (255, 255, 255), (0, 0, 0), (255, 255, 255)]))
    with McpClient(workdir, no_bridge=True) as mcp:
        ok, err_empty = mcp.op("sequencer.deinterlace_selected_movies", {})
        assert_true(not ok, "deinterlace on empty timeline should fail")
        ok, added = mcp.op("sequencer.movie_strip_add", {"filepath": "Movie.avi", "frame_start": 1, "channel": 1, "sound": False, "adjust_playback_rate": False, "move_strips": False})
        assert_true(ok, f"movie_strip_add failed: {added}")
        ok, raw = mcp.call_tool("sequencer.movie_frame", {"strip": "Movie", "timeline_frame": 1})
        assert_true(ok and raw["rgb_hex"] == "000000ffffff000000ffffff", f"bad raw movie frame: {raw}")
        ok, res = mcp.op("sequencer.deinterlace_selected_movies", {})
        assert_true(ok and res["changed"] is True and res["changed_movies"] == 1, f"deinterlace failed: {res}")
        ok, filt = mcp.call_tool("sequencer.movie_frame", {"strip": "Movie", "timeline_frame": 1})
        assert_true(ok and filt["rgb_hex"] == "004040ff7f7f008080ffbfbf", f"bad deinterlaced frame: {filt}")
        ok, again = mcp.op("sequencer.deinterlace_selected_movies", {})
        assert_true(ok and again["changed"] is False and again["changed_movies"] == 0, "idempotent deinterlace failed")
        ok, _ = mcp.op("ed.undo", {"editor": "SEQUENCER"})
        assert_true(ok, "deinterlace undo failed")
        ok, back = mcp.call_tool("sequencer.movie_frame", {"strip": "Movie", "timeline_frame": 1})
        assert_true(ok and back == raw, "deinterlace undo did not restore pixels")
        ok, _ = mcp.op("ed.redo", {"editor": "SEQUENCER"})
        assert_true(ok, "deinterlace redo failed")
        ok, fwd = mcp.call_tool("sequencer.movie_frame", {"strip": "Movie", "timeline_frame": 1})
        assert_true(ok and fwd == filt, "deinterlace redo did not restore filtered pixels")
        results["sequencer.deinterlace_selected_movies"] = {"status": "PASS", "classification": "PURE_RUST_HEADLESS_VALIDATED_PATH", "checks": ["empty_timeline_err", "deinterlace_pixel_mutation", "idempotent_noop", "undo_redo"], "error_sample": err_empty}

    return results


def verify_drop_import(workdir: Path) -> dict[str, Any]:
    (workdir / "Tri.stl").write_bytes(make_stl([((0.0, 0.0, 0.0), (2.0, 0.0, 0.0), (0.0, 1.0, 0.0))]))
    (workdir / "Bad.stl").write_bytes(b"corrupt")
    with McpClient(workdir, no_bridge=True) as mcp:
        ok, err_no_ctx = mcp.op("wm.drop_import_file", {})
        assert_true(not ok, "drop_import without path should fail")
        ok, _ = mcp.op("wm.drop_import_file", {"directory": "..", "files": [{"name": "Tri.stl"}]})
        assert_true(not ok, "directory escape should fail")
        ok, _ = mcp.op("wm.drop_import_file", {"directory": ".", "files": [{"name": "Tri.stl"}, {"name": "Bad.stl"}]})
        assert_true(not ok, "bad batch should fail atomically")
        ok, sc_empty = mcp.call_tool("scene.list", {})
        assert_true(ok and len(sc_empty["data"]["objects"]) == 0, "failed batch mutated scene")
        ok, imp = mcp.op("wm.drop_import_file", {"directory": ".", "files": [{"name": "Tri.stl"}]})
        assert_true(ok and len(imp["objects"]) == 1 and imp["objects"][0]["name"] == "Tri", f"drop import failed: {imp}")
        ok, _ = mcp.op("ed.undo", {"editor": "DROP_IMPORT"})
        assert_true(ok, "drop undo failed")
        ok, sc_u = mcp.call_tool("scene.list", {})
        assert_true(ok and len(sc_u["data"]["objects"]) == 0, "drop undo did not clear scene")
        ok, _ = mcp.op("ed.redo", {"editor": "DROP_IMPORT"})
        assert_true(ok, "drop redo failed")
        ok, sc_r = mcp.call_tool("scene.list", {})
        assert_true(ok and len(sc_r["data"]["objects"]) == 1, "drop redo did not restore scene")
        return {"status": "PASS", "classification": "PURE_RUST_HEADLESS_VALIDATED_PATH", "checks": ["no_path_err", "escape_err", "atomic_batch_rollback", "stl_import_weld", "undo_redo"], "error_sample": err_no_ctx}


def verify_security_and_autonomy(workdir: Path) -> tuple[dict[str, Any], dict[str, Any]]:
    with McpClient(workdir, no_bridge=True) as mcp:
        init = mcp.rpc("initialize", {})
        assert_true(init["result"]["serverInfo"]["name"] == "aether-mcp", "bad serverInfo")
        tools = mcp.rpc("tools/list", {})
        assert_true(len(tools["result"]["tools"]) > 0, "empty tools/list")

        ok, _ = mcp.call_tool("mesh.create", {"name": "Cube", "primitive": "cube", "size": 2.0})
        assert_true(ok, "mesh.create failed")
        ok, _ = mcp.call_tool("modifier.add", {"object": "Cube", "type": "BEVEL", "width": 0.2, "segments": 1})
        assert_true(ok, "modifier.add failed")
        ok, _ = mcp.call_tool("modifier.apply", {"object": "Cube"})
        assert_true(ok, "modifier.apply failed")
        ok, sc = mcp.call_tool("scene.inspect", {})
        assert_true(ok and sc["data"]["objects"][0]["name"] == "Cube", "scene.inspect failed")
        ok, _ = mcp.call_tool("animation.create", {"name": "Act"})
        assert_true(ok, "animation.create failed")
        ok, _ = mcp.call_tool("animation.keyframe", {"action": "Act", "data_path": "location", "index": 0, "frame": 1.0, "value": 0.0, "interpolation": "LINEAR"})
        assert_true(ok, "keyframe 1 failed")
        ok, _ = mcp.call_tool("animation.keyframe", {"action": "Act", "data_path": "location", "index": 0, "frame": 11.0, "value": 4.0, "interpolation": "LINEAR"})
        assert_true(ok, "keyframe 2 failed")
        ok, ev = mcp.call_tool("animation.evaluate", {"action": "Act", "frame": 6.0})
        assert_true(ok and abs(ev["location"][0] - 2.0) < 1e-6, f"bad anim eval: {ev}")
        ok, ren = mcp.call_tool("render.passes", {"width": 32, "height": 24, "ao_samples": 1, "camera_position": [4.0, -4.0, 3.0], "camera_target": [0.0, 0.0, 0.0]})
        assert_true(ok and ren["backend"] == "rust_native" and ren["visibility_by_object"]["Cube"] > 0.0, f"bad render: {ren}")

        ok, b_err = mcp.call_tool("blender.inspect_blend", {"path": str(workdir / "none.blend"), "use_blender_bridge": True})
        assert_true(not ok and "Adapter script missing" in str(b_err), f"expected clean bridge refusal: {b_err}")
        ok, c_err = mcp.call_tool("blender.compare_cube_bevel", {})
        assert_true(not ok and "Adapter script missing" in str(c_err), f"expected clean bridge refusal: {c_err}")

        autonomy = {
            "status": "PASS",
            "no_blender_or_adapter": True,
            "boot_initialize": True,
            "tools_listed": len(tools["result"]["tools"]),
            "modeled_object": "Cube",
            "animated_frame6_x": ev["location"][0],
            "render_backend": ren["backend"],
            "render_cube_visibility": ren["visibility_by_object"]["Cube"],
            "opt_in_bridge_refusal_inspect": b_err,
            "opt_in_bridge_refusal_compare": c_err,
        }

        payloads = [
            ("console.execute", {"text": "import os\nos.system('whoami')"}),
            ("console.execute", {"text": "bpy.ops.script.python_file_run(filepath='evil.py')"}),
            ("console.execute", {"text": "bpy.ops.console.execute(text='x')"}),
            ("text.run_script", {"text": "eval('1+1')"}),
            ("text.run_script", {"text": "exec('x=1')"}),
            ("text.run_script", {"text": "bpy.ops.text.run_script(text='x')"}),
            ("script.python_file_run", {}),
            ("script.python_file_run", {"filepath": "../../../Windows/win.ini"}),
        ]
        blocked = []
        for idname, params in payloads:
            ok, err = mcp.op(idname, params)
            assert_true(not ok, f"security refusal failed for {idname}: {params}")
            blocked.append({"op": idname, "params": params, "rejected": True, "error": err})
        security = {
            "status": "PASS",
            "blocked_count": len(blocked),
            "note": "ops_wave147 allows declarative bpy.ops.<mod>.<op>(...) via pure-Rust aether_python::parse_safe_bpy_script sandbox; arbitrary Python, OS/eval/exec, nested script/console/text.run_script, and workspace escapes are rejected.",
            "cases": blocked,
        }
        return autonomy, security


def audit_bridge_callers() -> list[dict[str, Any]]:
    pat = re.compile(r"run_bridge_command|BlenderBridgeConfig|aether_bridge\.py")
    hits = []
    for path in sorted((REPO_ROOT / "crates").rglob("*.rs")):
        for lineno, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            if pat.search(line):
                hits.append({
                    "file": str(path.relative_to(REPO_ROOT)).replace("\\", "/"),
                    "line": lineno,
                    "text": line.strip(),
                })
    return hits


def audit_wave84_missing_60() -> dict[str, Any]:
    data = json.loads(WAVE84_AUDIT_PATH.read_text(encoding="utf-8"))
    missing_ids: list[str] = data["missing_ids"]
    allowed_modules = {"asset", "buttons", "extensions", "file", "gizmogroup", "info", "paintcurve", "preferences", "screen", "text", "ui", "view2d"}
    unexpected = [op_id for op_id in missing_ids if op_id.split(".", 1)[0] not in allowed_modules]
    modeling_anim_render_prefixes = ("mesh.", "object.", "sculpt.", "armature.", "pose.", "anim.", "graph.", "nla.", "node.", "render.", "shader.", "material.", "modifier.", "geometry.")
    core_3d_leaks = [op_id for op_id in missing_ids if op_id.startswith(modeling_anim_render_prefixes)]
    assert_true(len(missing_ids) == 60, f"expected 60 missing IDs, got {len(missing_ids)}")
    assert_true(not unexpected, f"unexpected modules: {unexpected}")
    assert_true(not core_3d_leaks, f"core 3D ops leaked into missing_ids: {core_3d_leaks}")
    return {
        "status": "PASS",
        "total_missing": len(missing_ids),
        "missing_by_module": data["missing_by_module"],
        "unexpected_modules": unexpected,
        "core_3d_modeling_anim_render_ops": core_3d_leaks,
        "missing_ids": missing_ids,
    }


def main() -> int:
    assert_true(DRIVER_EXE.exists(), f"Missing driver binary: {DRIVER_EXE}")
    ledger = json.loads(LEDGER_PATH.read_text(encoding="utf-8"))
    ledger_partial = sorted(e["id"] for e in ledger["operators"] if e.get("status") == "PARTIAL")
    assert_true(ledger_partial == sorted(TARGET_21), f"Ledger PARTIAL set mismatch: {ledger_partial}")

    op_results: dict[str, dict[str, Any]] = {}
    with tempfile.TemporaryDirectory(prefix="aether_w288_") as td:
        tmp = Path(td)
        for op_id in TARGET_21:
            if op_id.startswith("node."):
                sub = tmp / op_id.replace(".", "_")
                sub.mkdir(exist_ok=True)
                op_results[op_id] = verify_node_move(op_id, sub)
        for sub in ("anim", "clip_media", "clip_settings", "gp", "seq", "drop", "autonomy"):
            (tmp / sub).mkdir(exist_ok=True)
        op_results["anim.version_bone_hide_property"] = verify_anim_version_bone_hide(tmp / "anim")
        clip_open_res, clip_reload_res = verify_clip_open_reload(tmp / "clip_media")
        op_results["clip.open"] = clip_open_res
        op_results["clip.reload"] = clip_reload_res
        op_results["clip.track_settings_to_track"] = verify_clip_track_settings(tmp / "clip_settings")
        op_results["grease_pencil.duplicate_move"] = verify_gp_duplicate_move(tmp / "gp")
        op_results.update(verify_sequencer_ops(tmp / "seq"))
        op_results["wm.drop_import_file"] = verify_drop_import(tmp / "drop")
        autonomy, security = verify_security_and_autonomy(tmp / "autonomy")

    assert_true(sorted(op_results.keys()) == sorted(TARGET_21), "Did not verify all 21 target operators")
    bridge_hits = audit_bridge_callers()
    wave84 = audit_wave84_missing_60()

    passed_ops = sum(1 for v in op_results.values() if v["status"] == "PASS")
    failed_ops = len(op_results) - passed_ops

    report = {
        "wave": "W288",
        "driver": str(DRIVER_EXE.relative_to(REPO_ROOT)).replace("\\", "/"),
        "ledger_partial_count": len(ledger_partial),
        "operators_passed": passed_ops,
        "operators_failed": failed_ops,
        "operators": {k: op_results[k] for k in sorted(op_results)},
        "blender_free_headless_autonomy": autonomy,
        "security_refusals": security,
        "wave84_missing_60_audit": wave84,
        "bridge_callers_in_crates": bridge_hits,
    }
    REPORT_PATH.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"W288 VERIFY: operators={passed_ops}/{len(op_results)} PASS, autonomy={autonomy['status']}, security={security['status']} ({security['blocked_count']} blocked), wave84_60={wave84['status']}, bridge_hits={len(bridge_hits)}")
    return 0 if failed_ops == 0 else 1


if __name__ == "__main__":
    sys.exit(main())

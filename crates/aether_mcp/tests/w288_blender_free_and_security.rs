#![forbid(unsafe_code)]
//! W288 integration tests:
//! 1. All 11 `node.*_item_move` operators support true `from_index`/`to_index`
//!    reordering with strict bounds checks, wire preservation, active-ID tracking,
//!    and session undo/redo.
//! 2. Headless AETHER MCP server boots, inspects, models, animates, and renders
//!    without Blender or `blender_adapter/aether_bridge.py`.
//! 3. Opt-in bridge paths fail cleanly with `BridgeError` when disabled.
//! 4. Security refusals reject arbitrary Python / OS / eval / traversal payloads
//!    in `script.python_file_run`, `console.execute`, and `text.run_script`.

use aether_mcp::AetherEngine;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = root.join(format!("w288_{label}_{}_{nonce}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn op(e: &mut AetherEngine, id: &str, params: Value) -> Result<Value, aether_core::AetherError> {
    e.call_tool("operator.execute", &json!({ "idname": id, "params": params }))
}

fn build_socket_graph_spec(op_id: &str) -> (Value, &'static str, &'static str) {
    let (owner_ty, collection, prefix, pair_in_ty, sides): (
        &str,
        &str,
        &str,
        Option<&str>,
        Vec<(&str, &str, &str)>,
    ) = match op_id {
        "node.closure_input_item_move" => (
            "NodeClosureOutput",
            "input_items",
            "Item_",
            Some("NodeClosureInput"),
            vec![("In", "OUT", "Item_")],
        ),
        "node.closure_output_item_move" => (
            "NodeClosureOutput",
            "output_items",
            "Item_",
            None,
            vec![("Out", "IN", "Item_")],
        ),
        "node.closure_to_list_item_move" => (
            "GeometryNodeClosureToList",
            "list_items",
            "List_",
            None,
            vec![("Out", "OUT", "List_")],
        ),
        "node.evaluate_closure_input_item_move" => (
            "NodeEvaluateClosure",
            "input_items",
            "Item_",
            None,
            vec![("Out", "IN", "Item_")],
        ),
        "node.evaluate_closure_output_item_move" => (
            "NodeEvaluateClosure",
            "output_items",
            "Item_",
            None,
            vec![("Out", "OUT", "Item_")],
        ),
        "node.field_to_grid_item_move" => (
            "GeometryNodeFieldToGrid",
            "grid_items",
            "Field_",
            None,
            vec![("Out", "IN", "Field_"), ("Out", "OUT", "Grid_")],
        ),
        "node.field_to_list_item_move" => (
            "GeometryNodeFieldToList",
            "list_items",
            "Field_",
            None,
            vec![("Out", "IN", "Field_"), ("Out", "OUT", "List_")],
        ),
        "node.foreach_geometry_element_zone_generation_item_move" => (
            "GeometryNodeForeachGeometryElementOutput",
            "generation_items",
            "Generation_",
            None,
            vec![("Out", "IN", "Generation_"), ("Out", "OUT", "Generation_")],
        ),
        "node.foreach_geometry_element_zone_input_item_move" => (
            "GeometryNodeForeachGeometryElementOutput",
            "input_items",
            "Input_",
            Some("GeometryNodeForeachGeometryElementInput"),
            vec![("In", "IN", "Input_"), ("In", "OUT", "Input_")],
        ),
        "node.foreach_geometry_element_zone_main_item_move" => (
            "GeometryNodeForeachGeometryElementOutput",
            "main_items",
            "Main_",
            None,
            vec![("Out", "IN", "Main_"), ("Out", "OUT", "Main_")],
        ),
        "node.sample_attribute_items_item_move" => (
            "ShaderNodeRaycast",
            "sample_attribute_items",
            "Attribute_",
            None,
            vec![("Out", "IN", "Value_"), ("Out", "OUT", "Attribute_")],
        ),
        other => panic!("unexpected op {other}"),
    };

    let item_defs = [(0, "Alpha", "Float", "FLOAT"), (1, "Beta", "Int", "INT"), (2, "Gamma", "Vec3", "VECTOR")];
    let mut out_outputs = serde_json::Map::new();
    let mut in_outputs = serde_json::Map::new();
    let mut out_inputs = serde_json::Map::new();
    let mut in_inputs = serde_json::Map::new();
    let mut items = Vec::new();

    for (id, name, kind, stype) in item_defs {
        let mut sids = serde_json::Map::new();
        for &(node, dir, pfx) in &sides {
            let port = format!("{pfx}{id}");
            sids.insert(format!("{node}:{dir}"), json!(port));
            let port_kind = if owner_ty == "GeometryNodeFieldToGrid" && dir == "OUT" {
                "Grid"
            } else if matches!(owner_ty, "GeometryNodeFieldToList" | "GeometryNodeClosureToList") && dir == "OUT" {
                "List"
            } else if owner_ty == "ShaderNodeRaycast" && dir == "IN" {
                "Text"
            } else {
                kind
            };
            match (node, dir) {
                ("Out", "OUT") => {
                    out_outputs.insert(port, json!({ "kind": port_kind }));
                }
                ("In", "OUT") => {
                    in_outputs.insert(port, json!({ "kind": port_kind }));
                }
                ("Out", "IN") => {
                    out_inputs.insert(port, json!(port_kind));
                }
                ("In", "IN") => {
                    in_inputs.insert(port, json!(port_kind));
                }
                _ => unreachable!(),
            }
        }
        items.push(json!({
            "id": id,
            "name": name,
            "kind": kind,
            "socket_type": stype,
            "socket_identifiers": sids
        }));
    }

    let mut nodes = vec![json!({
        "id": "Out",
        "operation": { "op": "catalog", "bl_idname": owner_ty, "outputs": out_outputs },
        "sockets": {}
    })];
    let mut input_types = serde_json::Map::new();
    input_types.insert("Out".into(), Value::Object(out_inputs));
    let mut pairs = serde_json::Map::new();
    if let Some(in_ty) = pair_in_ty {
        nodes.push(json!({
            "id": "In",
            "operation": { "op": "catalog", "bl_idname": in_ty, "outputs": in_outputs },
            "sockets": {}
        }));
        input_types.insert("In".into(), Value::Object(in_inputs));
        pairs.insert("In".into(), json!("Out"));
    }

    let (primary_node, primary_dir, primary_pfx) = sides[0];
    let primary_side = match (primary_node, primary_dir) {
        ("Out", "IN") => "Out:IN",
        ("Out", "OUT") => "Out:OUT",
        ("In", "IN") => "In:IN",
        ("In", "OUT") => "In:OUT",
        _ => unreachable!(),
    };
    let cfg = json!({
        "tree": "W288Tree",
        "replace": true,
        "editor_graph": {
            "graph": { "inputs": {}, "nodes": nodes, "outputs": {} },
            "input_types": input_types,
            "collections": [{
                "owner": "Out",
                "collection": collection,
                "items": {
                    "prefix": prefix,
                    "next_identifier": 3,
                    "active": 2,
                    "items": items
                }
            }],
            "pairs": pairs,
            "active_node": "Out"
        }
    });
    let _ = primary_pfx;
    (cfg, primary_side, primary_pfx)
}

#[test]
fn all_eleven_node_item_move_ops_support_from_index_to_index_and_undo() {
    let ops = [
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
    ];
    let tmp = TempDirGuard::new("node_moves");
    let mut e = AetherEngine::new(&tmp.0);
    for id in ops {
        let (cfg, side, pfx) = build_socket_graph_spec(id);
        e.call_tool("node.socket_graph_configure", &cfg).unwrap();
        let before = e
            .call_tool("node.socket_graph_inspect", &json!({ "tree": "W288Tree" }))
            .unwrap();
        assert_eq!(
            before["collections"][0]["ordered_ports"][side],
            json!([format!("{pfx}0"), format!("{pfx}1"), format!("{pfx}2")]),
            "{id}"
        );
        // Bounds / validation errors must NOT mutate state.
        for bad in [
            json!({ "tree": "W288Tree", "from_index": 0, "to_index": 3 }),
            json!({ "tree": "W288Tree", "from_index": 3, "to_index": 0 }),
            json!({ "tree": "W288Tree", "from_index": -1, "to_index": 0 }),
            json!({ "tree": "W288Tree", "from_index": 1 }),
            json!({ "tree": "W288Tree", "to_index": 1 }),
            json!({ "tree": "W288Tree", "from_index": 0, "to_index": 1, "direction": "UP" }),
        ] {
            assert!(op(&mut e, id, bad.clone()).is_err(), "{id} should reject {bad}");
        }
        assert_eq!(
            e.call_tool("node.socket_graph_inspect", &json!({ "tree": "W288Tree" }))
                .unwrap(),
            before
        );
        // No-op when from_index == to_index.
        let noop = op(&mut e, id, json!({ "tree": "W288Tree", "from_index": 1, "to_index": 1 })).unwrap();
        assert_eq!(noop["changed"], false, "{id}");
        // True reorder: move item at index 2 (active id=2) to index 0 -> [2, 0, 1].
        let moved = op(&mut e, id, json!({ "tree": "W288Tree", "from_index": 2, "to_index": 0 })).unwrap();
        assert_eq!(moved["changed"], true, "{id}");
        let after = moved["state"].clone();
        assert_eq!(
            after["collections"][0]["ordered_ports"][side],
            json!([format!("{pfx}2"), format!("{pfx}0"), format!("{pfx}1")]),
            "{id}"
        );
        assert_eq!(after["collections"][0]["items"]["active"], 2, "{id}");
        assert_eq!(after["collections"][0]["active_index"], 0, "{id}");
        // Move forward: index 0 -> index 1 -> [0, 2, 1].
        let moved2 = op(&mut e, id, json!({ "tree": "W288Tree", "from_index": 0, "to_index": 1 })).unwrap();
        assert_eq!(moved2["changed"], true, "{id}");
        assert_eq!(
            moved2["state"]["collections"][0]["ordered_ports"][side],
            json!([format!("{pfx}0"), format!("{pfx}2"), format!("{pfx}1")]),
            "{id}"
        );
        assert_eq!(moved2["state"]["collections"][0]["active_index"], 1, "{id}");
        // Undo restores [2, 0, 1], second undo restores [0, 1, 2], redo restores [2, 0, 1].
        op(&mut e, "ed.undo", json!({ "editor": "SOCKET_ITEMS", "tree": "W288Tree" })).unwrap();
        assert_eq!(
            e.call_tool("node.socket_graph_inspect", &json!({ "tree": "W288Tree" }))
                .unwrap()["collections"],
            after["collections"]
        );
        op(&mut e, "ed.undo", json!({ "editor": "SOCKET_ITEMS", "tree": "W288Tree" })).unwrap();
        assert_eq!(
            e.call_tool("node.socket_graph_inspect", &json!({ "tree": "W288Tree" }))
                .unwrap()["collections"],
            before["collections"]
        );
        op(&mut e, "ed.redo", json!({ "editor": "SOCKET_ITEMS", "tree": "W288Tree" })).unwrap();
        assert_eq!(
            e.call_tool("node.socket_graph_inspect", &json!({ "tree": "W288Tree" }))
                .unwrap()["collections"],
            after["collections"]
        );
        // Existing Blender direction mode still works identically.
        let down = op(&mut e, id, json!({ "tree": "W288Tree", "direction": "DOWN" })).unwrap();
        assert_eq!(down["changed"], true, "{id}");
        assert_eq!(
            down["state"]["collections"][0]["ordered_ports"][side],
            json!([format!("{pfx}0"), format!("{pfx}2"), format!("{pfx}1")]),
            "{id}"
        );
    }
}

#[test]
fn headless_mcp_runs_inspect_model_animate_render_without_blender_or_bridge_py() {
    let tmp = TempDirGuard::new("headless_autonomy");
    let mut e = AetherEngine::new(&tmp.0);
    e.bridge.blender_exe = tmp.0.join("no_such_blender.exe");
    e.bridge.adapter_script = tmp.0.join("no_such_aether_bridge.py");
    assert!(!e.bridge.is_available());

    // Boot via MCP JSON-RPC initialize & tools/list.
    let init = e
        .handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }))
        .unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "aether-mcp");
    let list = e
        .handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }))
        .unwrap();
    assert!(!list["result"]["tools"].as_array().unwrap().is_empty());

    // Model: create cube + bevel modifier + apply.
    e.call_tool(
        "mesh.create",
        &json!({ "name": "HeroCube", "primitive": "cube", "size": 2.0 }),
    )
    .unwrap();
    e.call_tool(
        "modifier.add",
        &json!({ "object": "HeroCube", "type": "BEVEL", "width": 0.2, "segments": 1 }),
    )
    .unwrap();
    e.call_tool("modifier.apply", &json!({ "object": "HeroCube" }))
        .unwrap();

    // Inspect.
    let inspected = e.call_tool("scene.inspect", &json!({})).unwrap();
    let objs = inspected["data"]["objects"].as_array().unwrap();
    assert_eq!(objs.len(), 1);
    assert_eq!(objs[0]["name"], "HeroCube");
    assert!(objs[0]["source_counts"]["v"].as_u64().unwrap() > 8);

    // Animate.
    e.call_tool("animation.create", &json!({ "name": "MoveHero" }))
        .unwrap();
    e.call_tool(
        "animation.keyframe",
        &json!({ "action": "MoveHero", "data_path": "location", "index": 0, "frame": 1.0, "value": 0.0, "interpolation": "LINEAR" }),
    )
    .unwrap();
    e.call_tool(
        "animation.keyframe",
        &json!({ "action": "MoveHero", "data_path": "location", "index": 0, "frame": 11.0, "value": 5.0, "interpolation": "LINEAR" }),
    )
    .unwrap();
    let anim = e
        .call_tool("animation.evaluate", &json!({ "action": "MoveHero", "frame": 6.0 }))
        .unwrap();
    assert!((anim["location"][0].as_f64().unwrap() - 2.5).abs() < 1e-6);

    // Render (pure-Rust multi-pass software renderer).
    let rendered = e
        .call_tool(
            "render.passes",
            &json!({ "width": 32, "height": 24, "ao_samples": 1, "camera_position": [4.0, -4.0, 3.0], "camera_target": [0.0, 0.0, 0.0] }),
        )
        .unwrap();
    assert_eq!(rendered["backend"], "rust_native");
    assert_eq!(rendered["width"], 32);
    assert!(rendered["visibility_by_object"]["HeroCube"].as_f64().unwrap() > 0.0);

    // Opt-in legacy bridge paths fail cleanly with BridgeError when unavailable.
    let err_inspect = e
        .call_tool(
            "blender.inspect_blend",
            &json!({ "path": tmp.0.join("missing.blend").to_string_lossy(), "use_blender_bridge": true }),
        )
        .unwrap_err();
    assert!(err_inspect.to_string().contains("Adapter script missing"), "{err_inspect}");
    let err_cmp = e.call_tool("blender.compare_cube_bevel", &json!({})).unwrap_err();
    assert!(err_cmp.to_string().contains("Adapter script missing"), "{err_cmp}");
}

#[test]
fn security_refusals_block_arbitrary_python_and_traversal() {
    let tmp = TempDirGuard::new("security");
    let mut e = AetherEngine::new(&tmp.0);
    let bad_snippets = [
        "import os\nos.system('whoami')",
        "__import__('subprocess').check_output(['cmd'])",
        "eval('1+1')",
        "exec('x = 1')",
        "bpy.ops.script.python_file_run(filepath='evil.py')",
        "bpy.ops.console.execute(text='x')",
        "bpy.ops.text.run_script(text='x')",
        "bpy.ops.mesh.primitive_cube_add(size=1.0); import os",
    ];
    for snippet in bad_snippets {
        assert!(
            op(&mut e, "console.execute", json!({ "text": snippet })).is_err(),
            "console.execute should reject: {snippet}"
        );
        assert!(
            op(&mut e, "text.run_script", json!({ "text": snippet })).is_err(),
            "text.run_script should reject: {snippet}"
        );
    }
    assert!(op(&mut e, "script.python_file_run", json!({})).is_err());
    assert!(
        op(
            &mut e,
            "script.python_file_run",
            json!({ "filepath": "../../../Windows/win.ini" })
        )
        .is_err()
    );
}

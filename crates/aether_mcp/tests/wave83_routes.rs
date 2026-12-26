#![forbid(unsafe_code)]
use aether_mcp::AetherEngine;
use serde_json::{json, Value};

#[test]
fn describe_matches_route_inventory_and_denies_script_execution() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let load = |name: &str| -> Value {
        serde_json::from_slice(&std::fs::read(root.join("mapping").join(name)).unwrap()).unwrap()
    };
    let audit = load("wave84_operator_audit.json");
    let operators = load("operators.json");
    let mut engine = AetherEngine::new(&root);
    let mut native = 0;
    let mut routed = 0;
    let mut disabled = 0;
    for op in operators["runtime_operators"].as_array().unwrap() {
        let id = op["idname"].as_str().unwrap();
        let args = json!({"idname":id});
        let desc = engine.call_tool("operator.describe", &args).unwrap();
        let missing = audit["missing_ids"].as_array().unwrap().contains(&op["idname"]);
        let extra = &audit["route_classification"][id];
        assert_eq!(desc["routed"], !missing, "{id}");
        assert_eq!(desc["rust_native_available"], !missing && extra.is_null(), "{id}");
        // A registered handler still has to reject an incomplete invocation.
        if matches!(id, "image.open_images" | "image.reload" | "image.replace" | "sequencer.movie_strip_add") {
            assert_eq!(desc["status"], "IMPLEMENTED", "{id}");
            let before = serde_json::to_value(&engine.scene).unwrap();
            let err = engine.call_tool("operator.execute", &args).unwrap_err();
            let expected = match id {
                "image.open_images" => "Explicit sequence and UDIM detection false required for bounded standalone PNG batch",
                "sequencer.movie_strip_add" => "Explicit sound:false required for supported silent AVI subset",
                _ => "No actual active file image",
            };
            assert_eq!(err.to_string(), format!("InvalidInput: {expected}"), "{id}");
            assert_eq!(before, serde_json::to_value(&engine.scene).unwrap(), "{id}");
        }
        if extra == "UNSUPPORTED" {
            let before=(engine.scene.revision.0,engine.scene.objects.len(),engine.scene.memory.modification_log.len());
            let err=engine.call_tool("operator.execute", &args).unwrap_err();
            assert!(err.to_string().contains("No headless implementation"),"{id}: {err}");
            assert_eq!(before,(engine.scene.revision.0,engine.scene.objects.len(),engine.scene.memory.modification_log.len()));
        }
        if !extra.is_null() {
            assert_eq!(&desc["status"], extra);
        }
        if id.starts_with("script.") || id.starts_with("console.") || id == "text.run_script" {
            assert_eq!(desc["status"], "IMPLEMENTED");
            assert_eq!(desc["rust_native_available"], true);
            disabled += 1;
        }
        native += usize::from(desc["rust_native_available"] == true);
        routed += usize::from(desc["routed"] == true);
    }
    assert_eq!(audit["described_native"], native);
    assert_eq!(audit["routed"], routed);
    assert_eq!(disabled, 25);
    assert!(engine.call_tool("operator.execute", &json!({"idname":"console.execute","params":{"text":"import os\nos.system('dir')"}})).is_err());
    assert!(engine.call_tool("operator.execute", &json!({"idname":"text.run_script","params":{"text":"eval('1+1')"}})).is_err());
    assert!(engine.call_tool("operator.execute", &json!({"idname":"script.python_file_run","params":{"filepath":"../../../Windows/win.ini"}})).is_err());
}

#[test]
fn multibyte_text_moves_and_bounds() {
    let mut e = AetherEngine::new(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let mut call = |name: &str, p: Value| {
        e.call_tool(
            "operator.execute",
            &json!({"idname":format!("text.{name}"),"params":p}),
        )
    };
    call("new", json!({})).unwrap();
    call("insert", json!({"text":"école\nbêta"})).unwrap();
    assert_eq!(
        call("select_word", json!({})).unwrap()["selection"],
        json!([6, 10])
    );
    assert_eq!(
        call("move_lines", json!({"direction":"UP"})).unwrap()["text"],
        "bêta\nécole"
    );
    assert!(call("move_lines", json!({"direction":"UP"})).is_err());
    assert_eq!(
        call("move_lines", json!({"direction":"DOWN"})).unwrap()["selection"],
        json!([6, 10])
    );
    assert!(call("comment_toggle", json!({"type":"INVALID"})).is_err());
    assert_eq!(call("insert", json!({"text":"z"})).unwrap()["text"], "école\nz");
}

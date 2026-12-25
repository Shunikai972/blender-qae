#![forbid(unsafe_code)]
use aether_mcp::AetherEngine;
use serde_json::{json, Value};

fn engine() -> AetherEngine {
    AetherEngine::new(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}
fn op(e: &mut AetherEngine, id: &str, p: Value) -> Result<Value, aether_core::AetherError> {
    e.call_tool("operator.execute", &json!({"idname":id,"params":p}))
}
#[test]
fn tags_catalogs_and_libraries() {
    let mut e = engine();
    for name in ["Alpha", "Beta"] {
        e.call_tool("mesh.create", &json!({"name":name,"size":1.}))
            .unwrap();
    }
    let mut run = |id: &str, p: Value| op(&mut e, id, p);
    let a = json!({"object":"Alpha"});
    let both = json!({"objects":["Alpha","Beta"]});
    assert!(run("asset.mark", json!({"objects":["Alpha","Absent"]})).is_err());
    assert!(run("asset.tag_add", a.clone()).is_err());
    assert_eq!(
        run("asset.mark_single", a.clone()).unwrap()["assets"][0]["marked"],
        true
    );
    run("asset.mark", both.clone()).unwrap();
    run("asset.tag_add", a.clone()).unwrap();
    assert_eq!(
        run("asset.tag_add", a.clone()).unwrap()["assets"][0]["tags"],
        json!(["Tag", "Tag.001"])
    );
    assert_eq!(
        run("asset.tag_remove", a.clone()).unwrap()["assets"][0]["tags"],
        json!(["Tag"])
    );
    assert_eq!(
        run("asset.clear_single", a).unwrap()["assets"][0]["marked"],
        false
    );
    assert!(run("asset.clear", both).unwrap()["assets"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["marked"] == false));
    run("asset.catalog_undo_push", json!({})).unwrap();
    for name in ["Props", "Props/Wood", "Props2"] {
        run("asset.catalog_new", json!({"name":name})).unwrap();
    }
    assert_eq!(
        run("asset.catalog_delete", json!({"name":"Props"})).unwrap()["catalogs"],
        json!(["Props2"])
    );
    assert_eq!(
        run("asset.catalog_undo", json!({})).unwrap()["catalogs"],
        json!(["Props", "Props/Wood", "Props2"])
    );
    assert_eq!(
        run("asset.catalog_redo", json!({})).unwrap()["catalogs"],
        json!(["Props2"])
    );
    run("asset.catalog_undo", json!({})).unwrap();
    run("asset.catalog_new", json!({"name":"Metal"})).unwrap();
    assert!(run("asset.catalog_redo", json!({})).is_err());
    assert_eq!(
        run("preferences.asset_library_add", json!({"directory":"Models"})).unwrap()["libraries"],
        json!(["Models"])
    );
    assert!(run("preferences.asset_library_remove", json!({"index":5})).is_err());
    assert_eq!(
        run("preferences.asset_library_remove", json!({"index":0})).unwrap()["libraries"],
        json!([])
    );
}
#[test]
fn unicode_navigation_local_clipboard_and_replace() {
    let mut e = engine();
    let mut run = |id: &str, p: Value| op(&mut e, &format!("text.{id}"), p).unwrap();
    run("new", json!({}));
    run("insert", json!({"text":"λ🐦a\nécole école"}));
    run("move", json!({"type":"FILE_TOP"}));
    run("move_select", json!({"type":"NEXT_CHARACTER"}));
    run("copy", json!({}));
    run("replace_set_selected", json!({}));
    run("move", json!({"type":"FILE_BOTTOM"}));
    for _ in 0..5 {
        run("move_select", json!({"type":"PREVIOUS_CHARACTER"}));
    }
    assert_eq!(run("find_set_selected", json!({}))["selection"], json!([10, 15]));
    assert_eq!(run("replace", json!({}))["text"], "λ🐦a\nécole λ");
    assert_eq!(run("find", json!({}))["selection"], json!([4, 9]));
    assert_eq!(run("paste", json!({}))["text"], "λ🐦a\nλ λ");
    run("select_all", json!({}));
    assert_eq!(run("cut", json!({}))["text"], "");
    run("new", json!({}));
    assert_eq!(run("paste", json!({}))["text"], "λ🐦a\nλ λ");
    run("move", json!({"type":"FILE_TOP"}));
    run("overwrite_toggle", json!({}));
    assert_eq!(run("insert", json!({"text":"Z."}))["text"], "Z.a\nλ λ");
    let mut other = engine();
    op(&mut other, "text.new", json!({})).unwrap();
    assert!(op(&mut other, "text.paste", json!({})).is_err());
}

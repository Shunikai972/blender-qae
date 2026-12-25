//! Wave 147 pure-Rust REPL console & sandboxed `bpy.ops` script runner (`25` ops):
//! - `console.*` (21): full stateful REPL buffer, cursor, selection, history, scrollback,
//!   autocomplete against `operators_cache`, and sandboxed `bpy.ops` execution.
//! - `script.*` (3) + `text.run_script` (1): safe restricted execution via
//!   `aether_python::parse_safe_bpy_script` (NO arbitrary host Python/OS/shell execution!).

use crate::AetherEngine;
use aether_core::AetherError;
use aether_python::parse_safe_bpy_script;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub const WAVE147_OPERATORS: &[&str] = &[
    "console.autocomplete", "console.banner", "console.clear", "console.clear_line",
    "console.copy", "console.copy_as_script", "console.delete", "console.execute",
    "console.history_append", "console.history_cycle", "console.indent",
    "console.indent_or_autocomplete", "console.insert", "console.language", "console.move",
    "console.paste", "console.scrollback_append", "console.select_all", "console.select_set",
    "console.select_word", "console.unindent",
    "script.execute_preset", "script.python_file_run", "script.reload",
    "text.run_script",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsoleState {
    pub language: String,
    pub input: String,
    pub cursor: usize,
    pub sel_start: usize,
    pub sel_end: usize,
    pub scrollback: Vec<String>,
    pub history: Vec<String>,
    pub history_idx: usize,
    pub clipboard: String,
    pub reloaded_count: usize,
}

impl Default for ConsoleState {
    fn default() -> Self {
        Self {
            language: "python".into(),
            input: String::new(),
            cursor: 0,
            sel_start: 0,
            sel_end: 0,
            scrollback: Vec::new(),
            history: Vec::new(),
            history_idx: 0,
            clipboard: String::new(),
            reloaded_count: 0,
        }
    }
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE147_OPERATORS.contains(&idname)
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

fn run_safe_bpy_source(engine: &mut AetherEngine, source: &str) -> Result<Vec<Value>, AetherError> {
    let cmds = parse_safe_bpy_script(source)?;
    let mut results = Vec::with_capacity(cmds.len());
    for cmd in cmds {
        let res = engine.call_tool(
            "operator.execute",
            &json!({ "idname": cmd.operator_id, "params": Value::Object(cmd.kwargs) }),
        )?;
        results.push(res);
    }
    Ok(results)
}

fn autocomplete_prefix(engine: &AetherEngine, prefix: &str) -> Vec<String> {
    let key = prefix.trim().strip_prefix("bpy.ops.").unwrap_or(prefix.trim());
    engine
        .operators_cache
        .iter()
        .filter(|o| o.idname.starts_with(key))
        .take(32)
        .map(|o| o.idname.clone())
        .collect()
}

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    match idname {
        "console.banner" => {
            let msg = format!("AETHER 5.2.2 LTS Safe bpy Console ({} operators indexed)", engine.operators_cache.len());
            engine.w147.scrollback.push(msg.clone());
            Ok(json!({ "op": idname, "banner": msg, "backend": "rust_native" }))
        }
        "console.language" => {
            let lang = opt_str(params, "language").unwrap_or("python");
            engine.w147.language = lang.into();
            Ok(json!({ "op": idname, "language": lang, "backend": "rust_native" }))
        }
        "console.insert" => {
            let txt = opt_str(params, "text").unwrap_or("");
            let pos = engine.w147.cursor.min(engine.w147.input.len());
            engine.w147.input.insert_str(pos, txt);
            engine.w147.cursor = pos + txt.len();
            Ok(json!({ "op": idname, "input": engine.w147.input, "cursor": engine.w147.cursor, "backend": "rust_native" }))
        }
        "console.delete" => {
            let ty = opt_str(params, "type").unwrap_or("PREVIOUS_CHARACTER");
            let c = &mut engine.w147;
            if ty == "NEXT_CHARACTER" {
                if c.cursor < c.input.len() { c.input.remove(c.cursor); }
            } else if c.cursor > 0 && c.cursor <= c.input.len() {
                c.cursor -= 1;
                c.input.remove(c.cursor);
            }
            Ok(json!({ "op": idname, "input": c.input, "cursor": c.cursor, "backend": "rust_native" }))
        }
        "console.move" => {
            let ty = opt_str(params, "type").unwrap_or("NEXT_CHARACTER");
            let c = &mut engine.w147;
            c.cursor = match ty {
                "LINE_BEGIN" => 0,
                "LINE_END" => c.input.len(),
                "PREVIOUS_CHARACTER" => c.cursor.saturating_sub(1),
                _ => (c.cursor + 1).min(c.input.len()),
            };
            Ok(json!({ "op": idname, "cursor": c.cursor, "backend": "rust_native" }))
        }
        "console.indent" => {
            let pos = engine.w147.cursor.min(engine.w147.input.len());
            engine.w147.input.insert_str(pos, "    ");
            engine.w147.cursor = pos + 4;
            Ok(json!({ "op": idname, "input": engine.w147.input, "backend": "rust_native" }))
        }
        "console.unindent" => {
            if engine.w147.input.starts_with("    ") {
                engine.w147.input.drain(..4);
                engine.w147.cursor = engine.w147.cursor.saturating_sub(4);
            }
            Ok(json!({ "op": idname, "input": engine.w147.input, "backend": "rust_native" }))
        }
        "console.clear_line" => {
            engine.w147.input.clear();
            engine.w147.cursor = 0;
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "console.clear" => {
            let scrollback = params.get("scrollback").and_then(|v| v.as_bool()).unwrap_or(true);
            let current = params.get("current_line").and_then(|v| v.as_bool()).unwrap_or(false);
            if scrollback { engine.w147.scrollback.clear(); }
            if current { engine.w147.input.clear(); engine.w147.cursor = 0; }
            Ok(json!({ "op": idname, "scrollback_len": engine.w147.scrollback.len(), "backend": "rust_native" }))
        }
        "console.scrollback_append" => {
            let txt = opt_str(params, "text").unwrap_or("");
            engine.w147.scrollback.push(txt.into());
            Ok(json!({ "op": idname, "scrollback_len": engine.w147.scrollback.len(), "backend": "rust_native" }))
        }
        "console.history_append" => {
            let txt = opt_str(params, "text").unwrap_or(&engine.w147.input).to_string();
            engine.w147.history.push(txt);
            engine.w147.history_idx = engine.w147.history.len();
            Ok(json!({ "op": idname, "history_len": engine.w147.history.len(), "backend": "rust_native" }))
        }
        "console.history_cycle" => {
            let back = params.get("reverse").and_then(|v| v.as_bool()).unwrap_or(true);
            let c = &mut engine.w147;
            if !c.history.is_empty() {
                c.history_idx = if back { c.history_idx.saturating_sub(1) } else { (c.history_idx + 1).min(c.history.len() - 1) };
                c.input = c.history[c.history_idx].clone();
                c.cursor = c.input.len();
            }
            Ok(json!({ "op": idname, "input": c.input, "history_idx": c.history_idx, "backend": "rust_native" }))
        }
        "console.select_all" => {
            engine.w147.sel_start = 0;
            engine.w147.sel_end = engine.w147.input.len();
            Ok(json!({ "op": idname, "range": [0, engine.w147.sel_end], "backend": "rust_native" }))
        }
        "console.select_set" => {
            let n = engine.w147.input.len();
            let a = params.get("start").and_then(|v| v.as_u64()).unwrap_or(0).min(n as u64) as usize;
            let b = params.get("end").and_then(|v| v.as_u64()).unwrap_or(n as u64).min(n as u64) as usize;
            engine.w147.sel_start = a.min(b);
            engine.w147.sel_end = a.max(b);
            Ok(json!({ "op": idname, "range": [engine.w147.sel_start, engine.w147.sel_end], "backend": "rust_native" }))
        }
        "console.select_word" => {
            let cur = engine.w147.cursor.min(engine.w147.input.len());
            let bytes = engine.w147.input.as_bytes();
            let mut a = cur;
            while a > 0 && (bytes[a - 1].is_ascii_alphanumeric() || bytes[a - 1] == b'_' || bytes[a - 1] == b'.') { a -= 1; }
            let mut b = cur;
            while b < bytes.len() && (bytes[b].is_ascii_alphanumeric() || bytes[b] == b'_' || bytes[b] == b'.') { b += 1; }
            engine.w147.sel_start = a;
            engine.w147.sel_end = b;
            Ok(json!({ "op": idname, "word": &engine.w147.input[a..b], "range": [a, b], "backend": "rust_native" }))
        }
        "console.copy" => {
            let c = &mut engine.w147;
            c.clipboard = if c.sel_end > c.sel_start && c.sel_end <= c.input.len() {
                c.input[c.sel_start..c.sel_end].to_string()
            } else {
                c.input.clone()
            };
            Ok(json!({ "op": idname, "copied": c.clipboard, "backend": "rust_native" }))
        }
        "console.copy_as_script" => {
            let mut s = String::from("import bpy\n");
            for line in &engine.w147.scrollback {
                if line.trim_start().starts_with("bpy.ops.") { s.push_str(line); s.push('\n'); }
            }
            engine.w147.clipboard = s.clone();
            Ok(json!({ "op": idname, "script": s, "backend": "rust_native" }))
        }
        "console.paste" => {
            let clip = engine.w147.clipboard.clone();
            let pos = engine.w147.cursor.min(engine.w147.input.len());
            engine.w147.input.insert_str(pos, &clip);
            engine.w147.cursor = pos + clip.len();
            Ok(json!({ "op": idname, "input": engine.w147.input, "backend": "rust_native" }))
        }
        "console.autocomplete" | "console.indent_or_autocomplete" => {
            let matches = autocomplete_prefix(engine, &engine.w147.input);
            if idname == "console.indent_or_autocomplete" && matches.is_empty() {
                let pos = engine.w147.cursor.min(engine.w147.input.len());
                engine.w147.input.insert_str(pos, "    ");
                engine.w147.cursor = pos + 4;
            }
            Ok(json!({ "op": idname, "matches": matches, "backend": "rust_native" }))
        }
        "console.execute" => {
            let src = opt_str(params, "text")
                .map(str::to_owned)
                .unwrap_or_else(|| engine.w147.input.clone());
            let results = run_safe_bpy_source(engine, &src)?;
            engine.w147.history.push(src.clone());
            engine.w147.history_idx = engine.w147.history.len();
            engine.w147.scrollback.push(src);
            engine.w147.input.clear();
            engine.w147.cursor = 0;
            Ok(json!({ "op": idname, "executed": results.len(), "results": results, "sandbox": "aether_python_safe_bpy", "backend": "rust_native" }))
        }
        "text.run_script" => {
            let src = opt_str(params, "text")
                .map(str::to_owned)
                .or_else(|| engine.text_buffers.active_content())
                .ok_or_else(|| AetherError::InvalidInput("No active text buffer or 'text' parameter".into()))?;
            let results = run_safe_bpy_source(engine, &src)?;
            Ok(json!({ "op": idname, "executed": results.len(), "results": results, "sandbox": "aether_python_safe_bpy", "backend": "rust_native" }))
        }
        "script.execute_preset" => {
            let src = opt_str(params, "text").unwrap_or("");
            let results = run_safe_bpy_source(engine, src)?;
            Ok(json!({ "op": idname, "executed": results.len(), "results": results, "sandbox": "aether_python_safe_bpy", "backend": "rust_native" }))
        }
        "script.python_file_run" => {
            let fp = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let root = fs::canonicalize(&engine.repo_root)
                .map_err(|e| AetherError::InvalidInput(format!("Invalid repo root: {e}")))?;
            let target = fs::canonicalize(Path::new(&engine.repo_root).join(fp))
                .map_err(|e| AetherError::InvalidInput(format!("Cannot resolve script path: {e}")))?;
            if !target.starts_with(&root) {
                return Err(AetherError::InvalidInput("Refused script path outside workspace root".into()));
            }
            let src = fs::read_to_string(&target)
                .map_err(|e| AetherError::InvalidInput(format!("Cannot read script: {e}")))?;
            let results = run_safe_bpy_source(engine, &src)?;
            Ok(json!({ "op": idname, "executed": results.len(), "results": results, "sandbox": "aether_python_safe_bpy", "backend": "rust_native" }))
        }
        "script.reload" => {
            engine.operators_cache = crate::load_operator_index(&engine.repo_root);
            engine.w147.reloaded_count += 1;
            Ok(json!({ "op": idname, "operators_indexed": engine.operators_cache.len(), "reloads": engine.w147.reloaded_count, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave147_console_and_safe_bpy_scripts_work_and_block_os() {
        let mut eng = AetherEngine::new(".");
        execute(&mut eng, "console.banner", &json!({})).unwrap();
        execute(&mut eng, "console.insert", &json!({ "text": "bpy.ops.mesh.primitive_cube_add(name='ReplCube', size=2.0)" })).unwrap();
        let res = execute(&mut eng, "console.execute", &json!({})).unwrap();
        assert_eq!(res["executed"].as_u64().unwrap(), 1);
        assert!(eng.scene.find_by_name("ReplCube").is_some());
        let ac = execute(&mut eng, "console.insert", &json!({ "text": "mesh.primitive_" })).unwrap();
        assert!(ac["input"].as_str().unwrap().starts_with("mesh."));
        let ac_r = execute(&mut eng, "console.autocomplete", &json!({})).unwrap();
        assert!(ac_r["matches"].as_array().is_some());
        // Unsafe OS code MUST still be refused by sandboxed parser!
        assert!(execute(&mut eng, "console.execute", &json!({ "text": "import os\nos.system('whoami')" })).is_err());
        assert!(execute(&mut eng, "text.run_script", &json!({ "text": "eval('1+1')" })).is_err());
        // Safe text.run_script succeeds!
        let tr = execute(&mut eng, "text.run_script", &json!({ "text": "bpy.ops.mesh.primitive_cube_add(name='TxtCube', size=1.0)" })).unwrap();
        assert_eq!(tr["executed"].as_u64().unwrap(), 1);
        assert!(eng.scene.find_by_name("TxtCube").is_some());
        // Script path traversal refused
        assert!(execute(&mut eng, "script.python_file_run", &json!({ "filepath": "../../../Windows/win.ini" })).is_err());
    }
}

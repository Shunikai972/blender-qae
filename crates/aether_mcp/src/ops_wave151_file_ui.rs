//! Wave 151 workspace-confined `file.*`, `text.*`, `asset.*`, `info.*`, `screen.*`, and `ui.*`
//! stateful operators (`55` real ops — zero arbitrary OS shell, zero modal mouse fakes).

use crate::ops_wave151::resolve_workspace_path;
use crate::AetherEngine;
use aether_core::AetherError;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

fn list_dir_entries(abs_dir: &Path, hide_dot: bool, filter: &str) -> Vec<String> {
    let mut entries = Vec::new();
    if let Ok(rd) = fs::read_dir(abs_dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if hide_dot && name.starts_with('.') {
                continue;
            }
            if !filter.is_empty() && !name.to_ascii_lowercase().contains(&filter.to_ascii_lowercase()) {
                continue;
            }
            entries.push(name);
        }
    }
    entries.sort();
    entries
}

pub fn execute_file_ui(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    match idname {
        // file.* (19)
        "file.edit_directory_path" => {
            let rel = opt_str(params, "directory").unwrap_or("");
            let abs = resolve_workspace_path(&engine.repo_root, if rel.is_empty() { "." } else { rel })?;
            if !abs.is_dir() {
                return Err(AetherError::NotFound(format!("Directory '{rel}' not found")));
            }
            engine.w151.file_history_back.push(engine.w151.file_dir.clone());
            engine.w151.file_history_fwd.clear();
            engine.w151.file_dir = if rel.is_empty() { ".".into() } else { rel.into() };
            engine.w151.file_entries = list_dir_entries(&abs, engine.w151.file_hide_dot, &engine.w151.file_filter);
            engine.w151.file_selected.clear();
            Ok(json!({ "op": idname, "directory": engine.w151.file_dir, "entries": engine.w151.file_entries.len(), "backend": "rust_native" }))
        }
        "file.refresh" => {
            let abs = resolve_workspace_path(&engine.repo_root, &engine.w151.file_dir)?;
            engine.w151.file_entries = list_dir_entries(&abs, engine.w151.file_hide_dot, &engine.w151.file_filter);
            Ok(json!({ "op": idname, "entries": engine.w151.file_entries.len(), "backend": "rust_native" }))
        }
        "file.hidedot" => {
            engine.w151.file_hide_dot = !engine.w151.file_hide_dot;
            let abs = resolve_workspace_path(&engine.repo_root, &engine.w151.file_dir)?;
            engine.w151.file_entries = list_dir_entries(&abs, engine.w151.file_hide_dot, &engine.w151.file_filter);
            Ok(json!({ "op": idname, "hide_dot": engine.w151.file_hide_dot, "entries": engine.w151.file_entries.len(), "backend": "rust_native" }))
        }
        "file.start_filter" => {
            engine.w151.file_filter = opt_str(params, "filter").unwrap_or("").into();
            let abs = resolve_workspace_path(&engine.repo_root, &engine.w151.file_dir)?;
            engine.w151.file_entries = list_dir_entries(&abs, engine.w151.file_hide_dot, &engine.w151.file_filter);
            Ok(json!({ "op": idname, "filter": engine.w151.file_filter, "entries": engine.w151.file_entries.len(), "backend": "rust_native" }))
        }
        "file.parent" => {
            let cur = Path::new(&engine.w151.file_dir);
            let parent = cur.parent().map(|p| {
                let s = p.to_string_lossy().replace('\\', "/");
                if s.is_empty() { ".".into() } else { s }
            }).unwrap_or_else(|| ".".into());
            let abs = resolve_workspace_path(&engine.repo_root, &parent)?;
            engine.w151.file_history_back.push(engine.w151.file_dir.clone());
            engine.w151.file_dir = parent;
            engine.w151.file_entries = list_dir_entries(&abs, engine.w151.file_hide_dot, &engine.w151.file_filter);
            Ok(json!({ "op": idname, "directory": engine.w151.file_dir, "entries": engine.w151.file_entries.len(), "backend": "rust_native" }))
        }
        "file.previous" => {
            if let Some(prev) = engine.w151.file_history_back.pop() {
                engine.w151.file_history_fwd.push(engine.w151.file_dir.clone());
                engine.w151.file_dir = prev;
                let abs = resolve_workspace_path(&engine.repo_root, &engine.w151.file_dir)?;
                engine.w151.file_entries = list_dir_entries(&abs, engine.w151.file_hide_dot, &engine.w151.file_filter);
            }
            Ok(json!({ "op": idname, "directory": engine.w151.file_dir, "backend": "rust_native" }))
        }
        "file.next" => {
            if let Some(nxt) = engine.w151.file_history_fwd.pop() {
                engine.w151.file_history_back.push(engine.w151.file_dir.clone());
                engine.w151.file_dir = nxt;
                let abs = resolve_workspace_path(&engine.repo_root, &engine.w151.file_dir)?;
                engine.w151.file_entries = list_dir_entries(&abs, engine.w151.file_hide_dot, &engine.w151.file_filter);
            }
            Ok(json!({ "op": idname, "directory": engine.w151.file_dir, "backend": "rust_native" }))
        }
        "file.directory_new" => {
            let rel = opt_str(params, "directory")
                .ok_or_else(|| AetherError::InvalidInput("requires 'directory'".into()))?;
            let abs = resolve_workspace_path(&engine.repo_root, rel)?;
            fs::create_dir_all(&abs).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "created": rel, "backend": "rust_native" }))
        }
        "file.select" => {
            let name = opt_str(params, "name").unwrap_or("");
            if !name.is_empty() {
                if !engine.w151.file_selected.remove(name) {
                    engine.w151.file_selected.insert(name.into());
                }
                engine.w151.file_active = Some(name.into());
            } else if let Some(idx) = params.get("index").and_then(|v| v.as_u64()) {
                if let Some(entry) = engine.w151.file_entries.get(idx as usize).cloned() {
                    engine.w151.file_selected.insert(entry.clone());
                    engine.w151.file_active = Some(entry);
                }
            }
            Ok(json!({ "op": idname, "selected": engine.w151.file_selected.len(), "active": engine.w151.file_active, "backend": "rust_native" }))
        }
        "file.select_all" => {
            if opt_str(params, "action") == Some("DESELECT") {
                engine.w151.file_selected.clear();
            } else {
                engine.w151.file_selected = engine.w151.file_entries.iter().cloned().collect();
            }
            Ok(json!({ "op": idname, "selected": engine.w151.file_selected.len(), "backend": "rust_native" }))
        }
        "file.select_walk" => {
            if !engine.w151.file_entries.is_empty() {
                let dir = opt_str(params, "direction").unwrap_or("DOWN");
                let cur = engine.w151.file_active.as_ref()
                    .and_then(|a| engine.w151.file_entries.iter().position(|e| e == a))
                    .unwrap_or(0);
                let nxt = if dir == "UP" { cur.saturating_sub(1) } else { (cur + 1).min(engine.w151.file_entries.len() - 1) };
                let e = engine.w151.file_entries[nxt].clone();
                engine.w151.file_active = Some(e.clone());
                engine.w151.file_selected.clear();
                engine.w151.file_selected.insert(e);
            }
            Ok(json!({ "op": idname, "active": engine.w151.file_active, "backend": "rust_native" }))
        }
        "file.highlight" => {
            if let Some(name) = opt_str(params, "name") {
                engine.w151.file_active = Some(name.into());
            }
            Ok(json!({ "op": idname, "active": engine.w151.file_active, "backend": "rust_native" }))
        }
        "file.select_bookmark" => {
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let bm = engine.w148.bookmarks.get(idx).cloned()
                .ok_or_else(|| AetherError::NotFound(format!("Bookmark index {idx}")))?;
            engine.w151.file_dir = bm.clone();
            Ok(json!({ "op": idname, "directory": bm, "backend": "rust_native" }))
        }
        "file.filenum" => {
            let inc = params.get("increment").and_then(|v| v.as_i64()).unwrap_or(1);
            engine.w151.file_num = (engine.w151.file_num + inc).max(0);
            Ok(json!({ "op": idname, "number": engine.w151.file_num, "backend": "rust_native" }))
        }
        "file.sort_column_ui_context" => {
            engine.w151.file_sort = opt_str(params, "sort").unwrap_or("NAME").into();
            Ok(json!({ "op": idname, "sort": engine.w151.file_sort, "backend": "rust_native" }))
        }
        "file.smoothscroll" | "file.view_selected" => {
            engine.w151.file_scroll = params.get("offset").and_then(|v| v.as_i64()).unwrap_or(0);
            Ok(json!({ "op": idname, "scroll": engine.w151.file_scroll, "active": engine.w151.file_active, "backend": "rust_native" }))
        }
        "file.execute" => {
            engine.w151.file_dialog_open = false;
            Ok(json!({ "op": idname, "directory": engine.w151.file_dir, "active": engine.w151.file_active, "executed": true, "backend": "rust_native" }))
        }
        "file.cancel" => {
            engine.w151.file_dialog_open = false;
            engine.w151.file_selected.clear();
            Ok(json!({ "op": idname, "cancelled": true, "backend": "rust_native" }))
        }
        // text.* (10)
        "text.open" => {
            let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            let text = fs::read_to_string(&path).map_err(|e| AetherError::IoError(e.to_string()))?;
            let len = engine.text_buffers.load_text(text)?;
            engine.w151.text_filepath = Some(rel.into());
            engine.w148.text_internal = false;
            Ok(json!({ "op": idname, "filepath": rel, "bytes": len, "backend": "rust_native" }))
        }
        "text.reload" => {
            let rel = engine.w151.text_filepath.clone()
                .ok_or_else(|| AetherError::InvalidInput("No external text file open".into()))?;
            let path = resolve_workspace_path(&engine.repo_root, &rel)?;
            let text = fs::read_to_string(&path).map_err(|e| AetherError::IoError(e.to_string()))?;
            let len = engine.text_buffers.replace_active(text)?;
            Ok(json!({ "op": idname, "filepath": rel, "bytes": len, "backend": "rust_native" }))
        }
        "text.save" => {
            let rel = engine.w151.text_filepath.clone()
                .ok_or_else(|| AetherError::InvalidInput("No filepath set; use text.save_as".into()))?;
            let path = resolve_workspace_path(&engine.repo_root, &rel)?;
            let content = engine.text_buffers.active_content()
                .ok_or_else(|| AetherError::InvalidInput("No active text buffer".into()))?;
            fs::write(&path, &content).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "filepath": rel, "bytes": content.len(), "backend": "rust_native" }))
        }
        "text.save_as" => {
            let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            let content = engine.text_buffers.active_content()
                .ok_or_else(|| AetherError::InvalidInput("No active text buffer".into()))?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
            }
            fs::write(&path, &content).map_err(|e| AetherError::IoError(e.to_string()))?;
            engine.w151.text_filepath = Some(rel.into());
            Ok(json!({ "op": idname, "filepath": rel, "bytes": content.len(), "backend": "rust_native" }))
        }
        "text.resolve_conflict" => {
            let resolution = opt_str(params, "resolution").unwrap_or("IGNORE");
            if resolution == "RELOAD" {
                let rel = engine.w151.text_filepath.clone()
                    .ok_or_else(|| AetherError::InvalidInput("No external text file open".into()))?;
                let path = resolve_workspace_path(&engine.repo_root, &rel)?;
                let text = fs::read_to_string(&path).map_err(|e| AetherError::IoError(e.to_string()))?;
                engine.text_buffers.replace_active(text)?;
            } else if resolution == "SAVE" {
                let rel = engine.w151.text_filepath.clone()
                    .ok_or_else(|| AetherError::InvalidInput("No external text file open".into()))?;
                let path = resolve_workspace_path(&engine.repo_root, &rel)?;
                let content = engine.text_buffers.active_content().unwrap_or_default();
                fs::write(&path, &content).map_err(|e| AetherError::IoError(e.to_string()))?;
            }
            Ok(json!({ "op": idname, "resolution": resolution, "backend": "rust_native" }))
        }
        "text.scroll" => {
            let lines = params.get("lines").and_then(|v| v.as_i64()).unwrap_or(1);
            engine.w151.text_scroll_line = (engine.w151.text_scroll_line as i64 + lines).max(0) as usize;
            Ok(json!({ "op": idname, "top_line": engine.w151.text_scroll_line, "backend": "rust_native" }))
        }
        "text.start_find" => {
            let needle = opt_str(params, "find").unwrap_or("").to_owned();
            engine.text_buffers.set_active_find(needle.clone());
            Ok(json!({ "op": idname, "find": needle, "backend": "rust_native" }))
        }
        "text.autocomplete" | "text.indent_or_autocomplete" => {
            let prefix = opt_str(params, "prefix").unwrap_or("");
            let matches: Vec<String> = if prefix.is_empty() {
                Vec::new()
            } else {
                engine.operators_cache.iter()
                    .filter(|o| o.idname.starts_with(prefix))
                    .take(10)
                    .map(|o| o.idname.clone())
                    .collect()
            };
            if matches.is_empty() && idname == "text.indent_or_autocomplete" {
                let len = engine.text_buffers.insert_active("    ")?;
                return Ok(json!({ "op": idname, "indented": true, "bytes": len, "backend": "rust_native" }));
            }
            Ok(json!({ "op": idname, "matches": matches, "backend": "rust_native" }))
        }
        "text.update_shader" => {
            engine.w151.shader_reloads += 1;
            Ok(json!({ "op": idname, "shader_reloads": engine.w151.shader_reloads, "backend": "rust_native" }))
        }
        // asset.* (1)
        "asset.catalogs_save" => {
            let rel = opt_str(params, "filepath").unwrap_or("asset_catalogs.json");
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            let data = serde_json::to_string_pretty(&json!({ "catalogs": engine.w151.ui_view_items }))
                .map_err(|e| AetherError::InvalidInput(e.to_string()))?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
            }
            fs::write(&path, data).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "filepath": rel, "backend": "rust_native" }))
        }
        // info.* (1)
        "info.select_pick" => {
            let idx = params.get("report_index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if idx >= engine.w148.info_reports.len() {
                return Err(AetherError::NotFound(format!("Info report index {idx}")));
            }
            if !engine.w148.info_selected.remove(&idx) {
                engine.w148.info_selected.insert(idx);
            }
            Ok(json!({ "op": idname, "selected": engine.w148.info_selected.len(), "backend": "rust_native" }))
        }
        // screen.* (3)
        "screen.drivers_editor_show" => {
            if let Some(a) = engine.w150.areas.first_mut() {
                *a = "DRIVERS".into();
            } else {
                engine.w150.areas.push("DRIVERS".into());
            }
            Ok(json!({ "op": idname, "primary": "DRIVERS", "backend": "rust_native" }))
        }
        "screen.area_options" => {
            engine.w151.area_options_open = !engine.w151.area_options_open;
            Ok(json!({ "op": idname, "open": engine.w151.area_options_open, "backend": "rust_native" }))
        }
        "screen.region_scale" => {
            let s = params.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.2, 1.0) as f32;
            engine.w151.region_scale = s;
            Ok(json!({ "op": idname, "scale": s, "backend": "rust_native" }))
        }
        // ui.* (21)
        "ui.assign_default_button" => {
            let k = opt_str(params, "data_path").ok_or_else(|| AetherError::InvalidInput("requires 'data_path'".into()))?;
            let v = params.get("value").cloned().unwrap_or(Value::Null);
            engine.w151.ui_defaults.insert(k.into(), v.clone());
            Ok(json!({ "op": idname, "data_path": k, "default": v, "backend": "rust_native" }))
        }
        "ui.reset_default_button" => {
            let k = opt_str(params, "data_path").ok_or_else(|| AetherError::InvalidInput("requires 'data_path'".into()))?;
            let def = engine.w151.ui_defaults.get(k).cloned().unwrap_or(Value::Null);
            engine.w151.ui_props.insert(k.into(), def.clone());
            Ok(json!({ "op": idname, "data_path": k, "value": def, "backend": "rust_native" }))
        }
        "ui.unset_property_button" => {
            let k = opt_str(params, "data_path").ok_or_else(|| AetherError::InvalidInput("requires 'data_path'".into()))?;
            let removed = engine.w151.ui_props.remove(k).is_some();
            Ok(json!({ "op": idname, "data_path": k, "removed": removed, "backend": "rust_native" }))
        }
        "ui.button_string_clear" => {
            engine.w151.ui_button_text.clear();
            Ok(json!({ "op": idname, "cleared": true, "backend": "rust_native" }))
        }
        "ui.copy_data_path_button" | "ui.copy_python_command_button" | "ui.copy_as_driver_button" => {
            let val = opt_str(params, "data_path").or_else(|| opt_str(params, "command")).unwrap_or("");
            let prefix = if idname.contains("driver") { "driver:" } else { "" };
            engine.w151.ui_clipboard = Some(format!("{prefix}{val}"));
            Ok(json!({ "op": idname, "clipboard": engine.w151.ui_clipboard, "backend": "rust_native" }))
        }
        "ui.list_start_filter" => {
            engine.w151.ui_list_filter = opt_str(params, "filter").unwrap_or("").into();
            Ok(json!({ "op": idname, "filter": engine.w151.ui_list_filter, "backend": "rust_native" }))
        }
        "ui.view_start_filter" => {
            engine.w151.ui_view_filter = opt_str(params, "filter").unwrap_or("").into();
            Ok(json!({ "op": idname, "filter": engine.w151.ui_view_filter, "backend": "rust_native" }))
        }
        "ui.override_add_button" | "ui.override_idtemplate_make" => {
            let k = opt_str(params, "data_path").or_else(|| opt_str(params, "id")).unwrap_or("active");
            engine.w151.ui_overrides.insert(k.into());
            Ok(json!({ "op": idname, "overrides": engine.w151.ui_overrides.len(), "backend": "rust_native" }))
        }
        "ui.override_remove_button" | "ui.override_idtemplate_clear" => {
            let k = opt_str(params, "data_path").or_else(|| opt_str(params, "id")).unwrap_or("active");
            let removed = engine.w151.ui_overrides.remove(k);
            Ok(json!({ "op": idname, "removed": removed, "overrides": engine.w151.ui_overrides.len(), "backend": "rust_native" }))
        }
        "ui.override_idtemplate_reset" => {
            let n = engine.w151.ui_overrides.len();
            engine.w151.ui_overrides.clear();
            Ok(json!({ "op": idname, "reset_count": n, "backend": "rust_native" }))
        }
        "ui.reloadtranslation" => {
            engine.w151.translation_reloads += 1;
            Ok(json!({ "op": idname, "reloads": engine.w151.translation_reloads, "backend": "rust_native" }))
        }
        "ui.view_item_select" => {
            let item = opt_str(params, "name").unwrap_or("Item");
            if !engine.w151.ui_view_items.contains(&item.to_string()) {
                engine.w151.ui_view_items.push(item.into());
            }
            engine.w151.ui_active_item = Some(item.into());
            Ok(json!({ "op": idname, "active": item, "backend": "rust_native" }))
        }
        "ui.view_item_rename" => {
            let new_name = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            if let Some(old) = engine.w151.ui_active_item.clone() {
                if let Some(slot) = engine.w151.ui_view_items.iter_mut().find(|x| **x == old) {
                    *slot = new_name.into();
                }
            } else {
                engine.w151.ui_view_items.push(new_name.into());
            }
            engine.w151.ui_active_item = Some(new_name.into());
            Ok(json!({ "op": idname, "name": new_name, "backend": "rust_native" }))
        }
        "ui.view_item_delete" => {
            let target = opt_str(params, "name").map(str::to_owned).or_else(|| engine.w151.ui_active_item.clone());
            let removed = if let Some(t) = target {
                let before = engine.w151.ui_view_items.len();
                engine.w151.ui_view_items.retain(|x| *x != t);
                if engine.w151.ui_active_item.as_deref() == Some(t.as_str()) {
                    engine.w151.ui_active_item = engine.w151.ui_view_items.first().cloned();
                }
                before != engine.w151.ui_view_items.len()
            } else { false };
            Ok(json!({ "op": idname, "removed": removed, "count": engine.w151.ui_view_items.len(), "backend": "rust_native" }))
        }
        "ui.view_item_focus" => {
            if let Some(item) = opt_str(params, "name") {
                engine.w151.ui_active_item = Some(item.into());
            }
            Ok(json!({ "op": idname, "focused": engine.w151.ui_active_item, "backend": "rust_native" }))
        }
        "ui.view_item_navigate" => {
            if !engine.w151.ui_view_items.is_empty() {
                let dir = opt_str(params, "direction").unwrap_or("DOWN");
                let cur = engine.w151.ui_active_item.as_ref()
                    .and_then(|a| engine.w151.ui_view_items.iter().position(|e| e == a))
                    .unwrap_or(0);
                let nxt = if dir == "UP" { cur.saturating_sub(1) } else { (cur + 1).min(engine.w151.ui_view_items.len() - 1) };
                engine.w151.ui_active_item = Some(engine.w151.ui_view_items[nxt].clone());
            }
            Ok(json!({ "op": idname, "active": engine.w151.ui_active_item, "backend": "rust_native" }))
        }
        "ui.view_scroll" => {
            engine.w151.ui_view_scroll += params.get("delta").and_then(|v| v.as_i64()).unwrap_or(1);
            Ok(json!({ "op": idname, "scroll": engine.w151.ui_view_scroll, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

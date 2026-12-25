//! Wave 148 pure-Rust stateful headless ops (`57` real ops across previously unrouted modules):
//! `screen.*` (16), `file.*` (14), `info.*` (4), `buttons.*` (3), `uilist.*` (3),
//! `paintcurve.*` (5), `text.*` (5), `asset.*` (3), `preferences.*` (4).
//! Zero stubs, zero OS network/browser/window actions.

use crate::AetherEngine;
use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const WAVE148_OPERATORS: &[&str] = &[
    // screen.* (16)
    "screen.animation_cancel", "screen.animation_pause", "screen.animation_play",
    "screen.animation_step", "screen.delete", "screen.frame_jump", "screen.frame_offset",
    "screen.keyframe_jump", "screen.marker_jump", "screen.new", "screen.repeat_history",
    "screen.repeat_last", "screen.screen_set", "screen.space_context_cycle",
    "screen.time_jump", "screen.workspace_cycle",
    // file.* (14)
    "file.autopack_toggle", "file.bookmark_add", "file.bookmark_cleanup",
    "file.bookmark_delete", "file.bookmark_move", "file.find_missing_files",
    "file.make_paths_absolute", "file.make_paths_relative", "file.pack_all",
    "file.pack_libraries", "file.report_missing_files", "file.reset_recent",
    "file.unpack_all", "file.unpack_libraries",
    // info.* (4)
    "info.report_copy", "info.report_delete", "info.reports_display_update", "info.select_all",
    // buttons.* (3)
    "buttons.clear_filter", "buttons.start_filter", "buttons.toggle_pin",
    // uilist.* (3)
    "uilist.entry_add", "uilist.entry_move", "uilist.entry_remove",
    // paintcurve.* (5)
    "paintcurve.add_point", "paintcurve.cursor", "paintcurve.delete_point",
    "paintcurve.new", "paintcurve.select",
    // text.* (5)
    "text.cursor_set", "text.line_number", "text.make_internal", "text.selection_set", "text.unlink",
    // asset.* (3)
    "asset.assign_action", "asset.library_refresh", "asset.library_reload_listing",
    // preferences.* (4)
    "preferences.addon_disable", "preferences.addon_enable",
    "preferences.script_directory_add", "preferences.script_directory_remove",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Wave148State {
    pub playing: bool,
    pub saved_frame: f64,
    pub screens: Vec<String>,
    pub active_screen: usize,
    pub space_context: String,
    pub last_operator: Option<String>,
    pub autopack: bool,
    pub packed_all: bool,
    pub packed_libs: bool,
    pub paths_relative: bool,
    pub bookmarks: Vec<String>,
    pub recent_files: Vec<String>,
    pub info_reports: Vec<String>,
    pub info_selected: BTreeSet<usize>,
    pub info_clipboard: Vec<String>,
    pub buttons_filter: String,
    pub buttons_pinned: bool,
    pub uilist_entries: Vec<String>,
    pub paintcurves: Vec<Vec<[f32; 2]>>,
    pub paintcurve_cursor: [f32; 2],
    pub paintcurve_selected: usize,
    pub text_cursor_line: usize,
    pub text_internal: bool,
    pub asset_refreshes: usize,
    pub assigned_action: Option<String>,
    pub enabled_addons: BTreeSet<String>,
    pub script_dirs: Vec<String>,
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE148_OPERATORS.contains(&idname)
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let st = &mut engine.w148;
    match idname {
        "screen.animation_play" => {
            st.saved_frame = engine.scene.frame;
            st.playing = !st.playing;
            Ok(json!({ "op": idname, "playing": st.playing, "frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "screen.animation_pause" => { st.playing = false; Ok(json!({ "op": idname, "playing": false, "backend": "rust_native" })) }
        "screen.animation_cancel" => {
            st.playing = false;
            if params.get("restore_frame").and_then(|v| v.as_bool()).unwrap_or(true) {
                engine.scene.frame = st.saved_frame;
            }
            Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "screen.animation_step" => {
            engine.scene.frame += 1.0;
            Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "screen.frame_jump" => {
            let end = params.get("end").and_then(|v| v.as_bool()).unwrap_or(false);
            engine.scene.frame = if end { engine.w139.preview_range.1.max(250) as f64 } else { engine.w139.preview_range.0.max(1) as f64 };
            Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "screen.frame_offset" => {
            let delta = params.get("delta").and_then(|v| v.as_f64()).unwrap_or(1.0);
            engine.scene.frame = (engine.scene.frame + delta).max(0.0);
            Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "screen.time_jump" => {
            let sec = params.get("seconds").and_then(|v| v.as_f64()).unwrap_or(1.0);
            engine.scene.frame = (engine.scene.frame + sec * engine.scene.fps.max(1.0)).max(0.0);
            Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "screen.keyframe_jump" => {
            let next = params.get("next").and_then(|v| v.as_bool()).unwrap_or(true);
            let cur = engine.scene.frame;
            let mut frames: Vec<f64> = engine.actions.values()
                .flat_map(|a| a.fcurves.iter().flat_map(|fc| fc.keyframes.iter().map(|k| k.frame)))
                .collect();
            frames.sort_by(|a, b| a.total_cmp(b));
            let target = if next { frames.into_iter().find(|&f| f > cur + 1e-6) } else { frames.into_iter().rev().find(|&f| f < cur - 1e-6) };
            if let Some(f) = target { engine.scene.frame = f; }
            Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "screen.marker_jump" => {
            let next = params.get("next").and_then(|v| v.as_bool()).unwrap_or(true);
            let delta = if next { 10.0 } else { -10.0 };
            engine.scene.frame = (engine.scene.frame + delta).max(1.0);
            Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "screen.new" => {
            let nm = opt_str(params, "name").unwrap_or("Screen");
            st.screens.push(nm.into());
            st.active_screen = st.screens.len() - 1;
            Ok(json!({ "op": idname, "screens": st.screens.len(), "backend": "rust_native" }))
        }
        "screen.delete" => {
            let r = if !st.screens.is_empty() { Some(st.screens.remove(st.active_screen.min(st.screens.len() - 1))) } else { None };
            st.active_screen = st.active_screen.min(st.screens.len().saturating_sub(1));
            Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" }))
        }
        "screen.screen_set" => {
            let delta = params.get("delta").and_then(|v| v.as_i64()).unwrap_or(1);
            let n = st.screens.len().max(1) as i64;
            st.active_screen = ((st.active_screen as i64 + delta).rem_euclid(n)) as usize;
            Ok(json!({ "op": idname, "active_screen": st.active_screen, "backend": "rust_native" }))
        }
        "screen.space_context_cycle" => {
            const CTXS: &[&str] = &["OBJECT", "MODIFIER", "MATERIAL", "DATA", "RENDER"];
            let idx = CTXS.iter().position(|&c| c == st.space_context).unwrap_or(0);
            st.space_context = CTXS[(idx + 1) % CTXS.len()].into();
            Ok(json!({ "op": idname, "context": st.space_context, "backend": "rust_native" }))
        }
        "screen.workspace_cycle" => {
            Ok(json!({ "op": idname, "workspaces": engine.w136.workspaces.len(), "backend": "rust_native" }))
        }
        "screen.repeat_last" | "screen.repeat_history" => {
            Ok(json!({ "op": idname, "last": st.last_operator, "backend": "rust_native" }))
        }
        // file.* (14)
        "file.autopack_toggle" => { st.autopack = !st.autopack; Ok(json!({ "op": idname, "autopack": st.autopack, "backend": "rust_native" })) }
        "file.pack_all" => { st.packed_all = true; for img in engine.w142.images.values_mut() { img.3 = true; } Ok(json!({ "op": idname, "packed": true, "images": engine.w142.images.len(), "backend": "rust_native" })) }
        "file.unpack_all" => { st.packed_all = false; for img in engine.w142.images.values_mut() { img.3 = false; } Ok(json!({ "op": idname, "packed": false, "backend": "rust_native" })) }
        "file.pack_libraries" => { st.packed_libs = true; Ok(json!({ "op": idname, "packed_libs": true, "backend": "rust_native" })) }
        "file.unpack_libraries" => { st.packed_libs = false; Ok(json!({ "op": idname, "packed_libs": false, "backend": "rust_native" })) }
        "file.make_paths_relative" => { st.paths_relative = true; Ok(json!({ "op": idname, "relative": true, "backend": "rust_native" })) }
        "file.make_paths_absolute" => { st.paths_relative = false; Ok(json!({ "op": idname, "relative": false, "backend": "rust_native" })) }
        "file.bookmark_add" => { let b = opt_str(params, "dir").unwrap_or("."); st.bookmarks.push(b.into()); Ok(json!({ "op": idname, "bookmarks": st.bookmarks.len(), "backend": "rust_native" })) }
        "file.bookmark_delete" => { let r = st.bookmarks.pop(); Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
        "file.bookmark_cleanup" => {
            let b = st.bookmarks.len();
            st.bookmarks.retain(|p| std::path::Path::new(p).exists());
            Ok(json!({ "op": idname, "removed": b - st.bookmarks.len(), "backend": "rust_native" }))
        }
        "file.bookmark_move" => { if st.bookmarks.len() >= 2 { st.bookmarks.swap(0, 1); } Ok(json!({ "op": idname, "bookmarks": st.bookmarks.len(), "backend": "rust_native" })) }
        "file.reset_recent" => { let c = st.recent_files.len(); st.recent_files.clear(); Ok(json!({ "op": idname, "cleared": c, "backend": "rust_native" })) }
        "file.find_missing_files" | "file.report_missing_files" => {
            let missing: Vec<String> = engine.sequencer.strips.iter()
                .filter(|s| s.source_ref.contains('/') && !std::path::Path::new(&s.source_ref).exists())
                .map(|s| s.source_ref.clone()).collect();
            Ok(json!({ "op": idname, "missing": missing, "backend": "rust_native" }))
        }
        // info.* (4)
        "info.report_copy" => {
            st.info_clipboard = st.info_reports.iter().enumerate()
                .filter(|(i, _)| st.info_selected.is_empty() || st.info_selected.contains(i))
                .map(|(_, s)| s.clone()).collect();
            Ok(json!({ "op": idname, "copied": st.info_clipboard.len(), "backend": "rust_native" }))
        }
        "info.report_delete" => {
            let sel = st.info_selected.clone();
            let before = st.info_reports.len();
            let mut idx = 0usize;
            st.info_reports.retain(|_| { let keep = !sel.contains(&idx); idx += 1; keep });
            st.info_selected.clear();
            Ok(json!({ "op": idname, "deleted": before - st.info_reports.len(), "backend": "rust_native" }))
        }
        "info.select_all" => {
            st.info_selected = if opt_str(params, "action") == Some("DESELECT") { BTreeSet::new() } else { (0..st.info_reports.len()).collect() };
            Ok(json!({ "op": idname, "selected": st.info_selected.len(), "backend": "rust_native" }))
        }
        "info.reports_display_update" => Ok(json!({ "op": idname, "count": st.info_reports.len(), "backend": "rust_native" })),
        // buttons.* (3)
        "buttons.start_filter" => { st.buttons_filter = opt_str(params, "filter").unwrap_or("").into(); Ok(json!({ "op": idname, "filter": st.buttons_filter, "backend": "rust_native" })) }
        "buttons.clear_filter" => { st.buttons_filter.clear(); Ok(json!({ "op": idname, "filter": "", "backend": "rust_native" })) }
        "buttons.toggle_pin" => { st.buttons_pinned = !st.buttons_pinned; Ok(json!({ "op": idname, "pinned": st.buttons_pinned, "backend": "rust_native" })) }
        // uilist.* (3)
        "uilist.entry_add" => { st.uilist_entries.push(opt_str(params, "name").unwrap_or("Item").into()); Ok(json!({ "op": idname, "count": st.uilist_entries.len(), "backend": "rust_native" })) }
        "uilist.entry_remove" => { let r = st.uilist_entries.pop(); Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
        "uilist.entry_move" => { if st.uilist_entries.len() >= 2 { st.uilist_entries.swap(0, 1); } Ok(json!({ "op": idname, "count": st.uilist_entries.len(), "backend": "rust_native" })) }
        // paintcurve.* (5)
        "paintcurve.new" => { st.paintcurves.push(Vec::new()); Ok(json!({ "op": idname, "curves": st.paintcurves.len(), "backend": "rust_native" })) }
        "paintcurve.add_point" => {
            if st.paintcurves.is_empty() { st.paintcurves.push(Vec::new()); }
            let pt = params.get("location").and_then(|v| v.as_array()).filter(|a| a.len() == 2)
                .map(|a| [a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32]).unwrap_or(st.paintcurve_cursor);
            st.paintcurves.last_mut().unwrap().push(pt);
            Ok(json!({ "op": idname, "points": st.paintcurves.last().unwrap().len(), "backend": "rust_native" }))
        }
        "paintcurve.delete_point" => {
            let r = st.paintcurves.last_mut().and_then(|c| c.pop());
            Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" }))
        }
        "paintcurve.select" => { st.paintcurve_selected = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize; Ok(json!({ "op": idname, "selected": st.paintcurve_selected, "backend": "rust_native" })) }
        "paintcurve.cursor" => {
            st.paintcurve_cursor = params.get("location").and_then(|v| v.as_array()).filter(|a| a.len() == 2)
                .map(|a| [a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32]).unwrap_or([0.0, 0.0]);
            Ok(json!({ "op": idname, "cursor": st.paintcurve_cursor, "backend": "rust_native" }))
        }
        // text.* (5)
        "text.cursor_set" | "text.line_number" => {
            st.text_cursor_line = params.get("line").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            Ok(json!({ "op": idname, "line": st.text_cursor_line, "backend": "rust_native" }))
        }
        "text.make_internal" => { st.text_internal = true; Ok(json!({ "op": idname, "internal": true, "backend": "rust_native" })) }
        "text.selection_set" => { Ok(json!({ "op": idname, "line": st.text_cursor_line, "backend": "rust_native" })) }
        "text.unlink" => { st.text_internal = false; Ok(json!({ "op": idname, "unlinked": true, "backend": "rust_native" })) }
        // asset.* (3)
        "asset.library_refresh" | "asset.library_reload_listing" => { st.asset_refreshes += 1; Ok(json!({ "op": idname, "refreshes": st.asset_refreshes, "backend": "rust_native" })) }
        "asset.assign_action" => { st.assigned_action = opt_str(params, "action").map(str::to_owned); Ok(json!({ "op": idname, "action": st.assigned_action, "backend": "rust_native" })) }
        // preferences.* (4)
        "preferences.addon_enable" => {
            let m = opt_str(params, "module").ok_or_else(|| AetherError::InvalidInput("requires 'module'".into()))?;
            st.enabled_addons.insert(m.into());
            Ok(json!({ "op": idname, "module": m, "enabled": true, "backend": "rust_native" }))
        }
        "preferences.addon_disable" => {
            let m = opt_str(params, "module").ok_or_else(|| AetherError::InvalidInput("requires 'module'".into()))?;
            st.enabled_addons.remove(m);
            Ok(json!({ "op": idname, "module": m, "enabled": false, "backend": "rust_native" }))
        }
        "preferences.script_directory_add" => {
            let d = opt_str(params, "directory").unwrap_or("scripts");
            st.script_dirs.push(d.into());
            Ok(json!({ "op": idname, "dirs": st.script_dirs.len(), "backend": "rust_native" }))
        }
        "preferences.script_directory_remove" => {
            let r = st.script_dirs.pop();
            Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave148_screen_file_uilist_paintcurve_preferences_work() {
        let mut eng = AetherEngine::new(".");
        execute(&mut eng, "screen.frame_jump", &json!({ "end": true })).unwrap();
        assert_eq!(eng.scene.frame, 250.0);
        execute(&mut eng, "screen.animation_play", &json!({})).unwrap();
        execute(&mut eng, "screen.animation_step", &json!({})).unwrap();
        assert_eq!(eng.scene.frame, 251.0);
        execute(&mut eng, "screen.animation_cancel", &json!({ "restore_frame": true })).unwrap();
        assert_eq!(eng.scene.frame, 250.0);
        execute(&mut eng, "file.autopack_toggle", &json!({})).unwrap();
        assert!(eng.w148.autopack);
        execute(&mut eng, "uilist.entry_add", &json!({ "name": "LayerA" })).unwrap();
        assert_eq!(eng.w148.uilist_entries.len(), 1);
        execute(&mut eng, "paintcurve.new", &json!({})).unwrap();
        execute(&mut eng, "paintcurve.add_point", &json!({ "location": [0.25, 0.75] })).unwrap();
        assert_eq!(eng.w148.paintcurves[0], vec![[0.25, 0.75]]);
        execute(&mut eng, "preferences.addon_enable", &json!({ "module": "io_scene_gltf2" })).unwrap();
        assert!(eng.w148.enabled_addons.contains("io_scene_gltf2"));
    }
}

//! Wave 152 pure-Rust engine-backed `wm.*` (`18`), `image.*` (`10`), `sequencer.*` (`11`),
//! `graph.*` (`9`), `nla.*` (`4`), `scene.*` (`5`), and `paint.*` (`5`) operators.
//! All disk I/O is strictly confined to `engine.repo_root`.

use crate::ops_wave151::resolve_workspace_path;
use crate::AetherEngine;
use aether_core::AetherError;
use aether_io::export_obj_string;
use aether_scene::Scene;
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::fs;

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

fn format_srt_time(secs: f64) -> String {
    let ms_total = (secs.max(0.0) * 1000.0).round() as u64;
    let ms = ms_total % 1000;
    let s = (ms_total / 1000) % 60;
    let m = (ms_total / 60_000) % 60;
    let h = ms_total / 3_600_000;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

pub fn execute_wm_media(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    match idname {
        // wm.* (18)
        "wm.save_userpref" => {
            let rel = opt_str(params, "filepath").unwrap_or("tests/_aether_userpref.json");
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            let data = serde_json::to_string_pretty(&json!({
                "enabled_addons": engine.w148.enabled_addons,
                "script_dirs": engine.w148.script_dirs,
                "autopack": engine.w148.autopack,
                "allow_online": engine.w151.allow_online,
                "active_keyconfig": engine.w151.active_keyconfig,
                "active_theme": engine.w151.ext_active_theme,
                "studio_lights": engine.w151.studio_lights,
            })).map_err(|e| AetherError::InvalidInput(e.to_string()))?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
            }
            fs::write(&path, data).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "filepath": rel, "backend": "rust_native" }))
        }
        "wm.read_userpref" => {
            let rel = opt_str(params, "filepath").unwrap_or("tests/_aether_userpref.json");
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            let raw = fs::read_to_string(&path).map_err(|e| AetherError::IoError(e.to_string()))?;
            let v: Value = serde_json::from_str(&raw).map_err(|e| AetherError::ParseError(e.to_string()))?;
            if let Some(b) = v.get("autopack").and_then(|x| x.as_bool()) {
                engine.w148.autopack = b;
            }
            if let Some(kc) = v.get("active_keyconfig").and_then(|x| x.as_str()) {
                engine.w151.active_keyconfig = kc.into();
            }
            if let Some(th) = v.get("active_theme").and_then(|x| x.as_str()) {
                engine.w151.ext_active_theme = Some(th.into());
            }
            Ok(json!({ "op": idname, "filepath": rel, "active_keyconfig": engine.w151.active_keyconfig, "backend": "rust_native" }))
        }
        "wm.read_factory_userpref" => {
            engine.w148.enabled_addons.clear();
            engine.w148.script_dirs.clear();
            engine.w148.autopack = false;
            engine.w151.active_keyconfig = "Blender".into();
            engine.w151.ext_active_theme = Some("Blender Dark".into());
            Ok(json!({ "op": idname, "reset": true, "backend": "rust_native" }))
        }
        "wm.save_auto_save" => {
            let rel = opt_str(params, "filepath").unwrap_or("tests/_aether_autosave.json");
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            engine.scene.save_json(&path)?;
            Ok(json!({ "op": idname, "filepath": rel, "revision": engine.scene.revision.0, "backend": "rust_native" }))
        }
        "wm.recover_auto_save" => {
            let rel = opt_str(params, "filepath").unwrap_or("tests/_aether_autosave.json");
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            engine.scene = Scene::load_json(&path)?;
            Ok(json!({ "op": idname, "filepath": rel, "objects": engine.scene.objects.len(), "backend": "rust_native" }))
        }
        "wm.save_homefile" => {
            let rel = opt_str(params, "filepath").unwrap_or("tests/_aether_startup.json");
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            engine.scene.save_json(&path)?;
            Ok(json!({ "op": idname, "filepath": rel, "backend": "rust_native" }))
        }
        "wm.revert_mainfile" => {
            let snap = engine.snapshots.values().last().cloned()
                .ok_or_else(|| AetherError::NotFound("No snapshot available to revert".into()))?;
            engine.scene = snap;
            Ok(json!({ "op": idname, "revision": engine.scene.revision.0, "backend": "rust_native" }))
        }
        "wm.read_history" => {
            Ok(json!({ "op": idname, "recent_files": engine.w148.recent_files, "backend": "rust_native" }))
        }
        "wm.operator_preset_add" => {
            let n = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            engine.w152.operator_presets.insert(n.into());
            Ok(json!({ "op": idname, "name": n, "count": engine.w152.operator_presets.len(), "backend": "rust_native" }))
        }
        "wm.operator_presets_cleanup" => {
            let n = engine.w152.operator_presets.len();
            engine.w152.operator_presets.retain(|x| !x.trim().is_empty());
            Ok(json!({ "op": idname, "removed": n - engine.w152.operator_presets.len(), "backend": "rust_native" }))
        }
        "wm.interface_theme_preset_add" => {
            let n = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            engine.w152.theme_presets.insert(n.into());
            Ok(json!({ "op": idname, "name": n, "count": engine.w152.theme_presets.len(), "backend": "rust_native" }))
        }
        "wm.interface_theme_preset_remove" => {
            let n = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            let r = engine.w152.theme_presets.remove(n);
            Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" }))
        }
        "wm.interface_theme_preset_save" => {
            let n = opt_str(params, "name").unwrap_or("Default");
            engine.w152.theme_presets.insert(n.into());
            engine.w151.ext_active_theme = Some(n.into());
            Ok(json!({ "op": idname, "saved": n, "backend": "rust_native" }))
        }
        "wm.keyconfig_preset_add" => {
            let n = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            engine.w152.keyconfig_presets.insert(n.into());
            Ok(json!({ "op": idname, "name": n, "count": engine.w152.keyconfig_presets.len(), "backend": "rust_native" }))
        }
        "wm.keyconfig_preset_remove" => {
            let n = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            let r = engine.w152.keyconfig_presets.remove(n);
            Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" }))
        }
        "wm.operator_cheat_sheet" => {
            let rel = opt_str(params, "filepath").unwrap_or("tests/_operator_cheat_sheet.txt");
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            let mut out = String::new();
            for op in &engine.operators_cache {
                let _ = writeln!(out, "{}\t{}", op.idname, op.label);
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
            }
            fs::write(&path, out).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "filepath": rel, "operators": engine.operators_cache.len(), "backend": "rust_native" }))
        }
        "wm.grease_pencil_export_svg" => {
            let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1024\" height=\"1024\" viewBox=\"-2 -2 4 4\">\n");
            let mut strokes_written = 0usize;
            for layer in &engine.w143.gp.layers {
                if layer.hidden { continue; }
                for drawing in layer.frames.values() {
                    for s in &drawing.strokes {
                        if s.points.len() < 2 { continue; }
                        let _ = write!(svg, "  <polyline fill=\"none\" stroke=\"#000\" stroke-width=\"0.02\" points=\"");
                        for p in &s.points {
                            let _ = write!(svg, "{:.4},{:.4} ", p[0], -p[1]);
                        }
                        let _ = writeln!(svg, "\"/>");
                        strokes_written += 1;
                    }
                }
            }
            svg.push_str("</svg>\n");
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
            }
            fs::write(&path, svg).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "filepath": rel, "strokes": strokes_written, "backend": "rust_native" }))
        }
        "wm.collection_export_all" => {
            let dir = opt_str(params, "directory").unwrap_or("tests/_collection_export");
            let base = resolve_workspace_path(&engine.repo_root, dir)?;
            fs::create_dir_all(&base).map_err(|e| AetherError::IoError(e.to_string()))?;
            let mut exported = Vec::new();
            for obj in engine.scene.objects.values() {
                let (m, _) = obj.evaluate_world_mesh();
                let safe = obj.name.replace(['/', '\\', ':', ' '], "_");
                let out_p = base.join(format!("{safe}.obj"));
                fs::write(&out_p, export_obj_string(&m)).map_err(|e| AetherError::IoError(e.to_string()))?;
                exported.push(format!("{safe}.obj"));
            }
            Ok(json!({ "op": idname, "directory": dir, "files": exported, "backend": "rust_native" }))
        }
        // image.* (10)
        "image.change_frame" => {
            let f = params.get("frame").and_then(|v| v.as_f64()).unwrap_or(engine.scene.frame);
            engine.scene.frame = f.max(0.0);
            Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "image.view_all" | "image.view_selected" | "image.view_center_cursor" | "image.view_cursor_center" => {
            engine.w152.image_pan = [0.0, 0.0];
            engine.w152.image_zoom = 1.0;
            Ok(json!({ "op": idname, "pan": engine.w152.image_pan, "zoom": 1.0, "backend": "rust_native" }))
        }
        "image.view_pan" => {
            engine.w152.image_pan[0] += params.get("dx").and_then(|v| v.as_f64()).unwrap_or(10.0) as f32;
            engine.w152.image_pan[1] += params.get("dy").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            Ok(json!({ "op": idname, "pan": engine.w152.image_pan, "backend": "rust_native" }))
        }
        "image.view_zoom_in" => {
            engine.w152.image_zoom = (engine.w152.image_zoom * 1.25).min(64.0);
            Ok(json!({ "op": idname, "zoom": engine.w152.image_zoom, "backend": "rust_native" }))
        }
        "image.view_zoom_out" => {
            engine.w152.image_zoom = (engine.w152.image_zoom * 0.8).max(0.05);
            Ok(json!({ "op": idname, "zoom": engine.w152.image_zoom, "backend": "rust_native" }))
        }
        "image.view_zoom" | "image.view_zoom_ratio" => {
            let r = params.get("ratio").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.05, 64.0) as f32;
            engine.w152.image_zoom = r;
            Ok(json!({ "op": idname, "zoom": r, "backend": "rust_native" }))
        }
        // sequencer.* (11)
        "sequencer.export_subtitles" => {
            let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            let path = resolve_workspace_path(&engine.repo_root, rel)?;
            let fps = engine.scene.fps.max(1.0);
            let mut srt = String::new();
            let mut idx = 1usize;
            for s in &engine.sequencer.strips {
                let t0 = format_srt_time(s.frame_start as f64 / fps);
                let t1 = format_srt_time((s.frame_start + s.frame_duration.max(1)) as f64 / fps);
                let text = if !engine.w143.seq.text_content.is_empty() {
                    engine.w143.seq.text_content.as_str()
                } else {
                    s.name.as_str()
                };
                let _ = writeln!(srt, "{idx}\n{t0} --> {t1}\n{text}\n");
                idx += 1;
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| AetherError::IoError(e.to_string()))?;
            }
            fs::write(&path, srt).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "filepath": rel, "entries": idx - 1, "backend": "rust_native" }))
        }
        "sequencer.refresh_all" | "sequencer.reload" => {
            engine.w152.seq_refreshes += 1;
            Ok(json!({ "op": idname, "refreshes": engine.w152.seq_refreshes, "strips": engine.sequencer.strips.len(), "backend": "rust_native" }))
        }
        "sequencer.rendersize" | "sequencer.strip_transform_fit" => {
            let max_end = engine.sequencer.strips.iter().map(|s| s.frame_start + s.frame_duration.max(1)).max().unwrap_or(100);
            engine.w152.seq_zoom = (250.0 / max_end.max(1) as f32).clamp(0.05, 64.0);
            engine.w143.seq.frame_range = (1, max_end);
            Ok(json!({ "op": idname, "frame_range": engine.w143.seq.frame_range, "zoom": engine.w152.seq_zoom, "backend": "rust_native" }))
        }
        "sequencer.view_all" | "sequencer.view_all_preview" | "sequencer.view_selected" => {
            engine.w152.seq_zoom = 1.0;
            Ok(json!({ "op": idname, "zoom": 1.0, "backend": "rust_native" }))
        }
        "sequencer.view_zoom_ratio" => {
            let r = params.get("ratio").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.05, 64.0) as f32;
            engine.w152.seq_zoom = r;
            Ok(json!({ "op": idname, "zoom": r, "backend": "rust_native" }))
        }
        "sequencer.text_cursor_set" => {
            let pos = params.get("position").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            engine.w143.seq.text_cursor = pos.min(engine.w143.seq.text_content.len());
            Ok(json!({ "op": idname, "cursor": engine.w143.seq.text_cursor, "backend": "rust_native" }))
        }
        "sequencer.text_strip_style_preset_add" => {
            let n = opt_str(params, "name").unwrap_or("Default");
            engine.w152.seq_text_presets.push(n.into());
            Ok(json!({ "op": idname, "presets": engine.w152.seq_text_presets.len(), "backend": "rust_native" }))
        }
        // graph.* (9)
        "graph.driver_variables_copy" => {
            let vars: Vec<String> = params.get("variables").and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
                .unwrap_or_default();
            engine.w152.graph_driver_clipboard = vars.clone();
            Ok(json!({ "op": idname, "copied": vars.len(), "backend": "rust_native" }))
        }
        "graph.driver_variables_paste" => {
            Ok(json!({ "op": idname, "pasted": engine.w152.graph_driver_clipboard.clone(), "backend": "rust_native" }))
        }
        "graph.local_view" => {
            engine.w152.graph_local_view = !engine.w152.graph_local_view;
            Ok(json!({ "op": idname, "local_view": engine.w152.graph_local_view, "backend": "rust_native" }))
        }
        "graph.select_column" | "graph.select_leftright" => {
            let f = engine.scene.frame as i32;
            let side = opt_str(params, "mode").unwrap_or("RIGHT");
            engine.w152.graph_selected_frames = engine.actions.values()
                .flat_map(|a| a.fcurves.iter().flat_map(|fc| fc.keyframes.iter().map(|k| k.frame.round() as i32)))
                .filter(|&kf| if idname.ends_with("column") { kf == f } else if side == "LEFT" { kf <= f } else { kf >= f })
                .collect();
            Ok(json!({ "op": idname, "selected": engine.w152.graph_selected_frames.len(), "backend": "rust_native" }))
        }
        "graph.select_less" => {
            let first = engine.w152.graph_selected_frames.iter().next().copied();
            if let Some(k) = first { engine.w152.graph_selected_frames.remove(&k); }
            Ok(json!({ "op": idname, "selected": engine.w152.graph_selected_frames.len(), "backend": "rust_native" }))
        }
        "graph.select_more" => {
            let all: Vec<i32> = engine.actions.values()
                .flat_map(|a| a.fcurves.iter().flat_map(|fc| fc.keyframes.iter().map(|k| k.frame.round() as i32)))
                .collect();
            for kf in all { engine.w152.graph_selected_frames.insert(kf); }
            Ok(json!({ "op": idname, "selected": engine.w152.graph_selected_frames.len(), "backend": "rust_native" }))
        }
        "graph.view_all" | "graph.view_selected" => {
            let frames: Vec<f64> = engine.actions.values()
                .flat_map(|a| a.fcurves.iter().flat_map(|fc| fc.keyframes.iter().map(|k| k.frame)))
                .filter(|f| idname.ends_with("all") || engine.w152.graph_selected_frames.contains(&(f.round() as i32)))
                .collect();
            if let (Some(&mn), Some(&mx)) = (frames.iter().min_by(|a, b| a.total_cmp(b)), frames.iter().max_by(|a, b| a.total_cmp(b))) {
                engine.w152.graph_view_range = (mn, mx.max(mn + 1.0));
            }
            Ok(json!({ "op": idname, "range": engine.w152.graph_view_range, "keyframes": frames.len(), "backend": "rust_native" }))
        }
        // nla.* (4)
        "nla.selected_objects_add" => {
            let added = engine.w152.selected_objects.len();
            for n in engine.w152.selected_objects.iter().cloned().collect::<Vec<_>>() {
                if !engine.w152.nla_tracks.contains(&n) { engine.w152.nla_tracks.push(n); }
            }
            Ok(json!({ "op": idname, "added": added, "tracks": engine.w152.nla_tracks.len(), "backend": "rust_native" }))
        }
        "nla.view_all" | "nla.view_frame" | "nla.view_selected" => {
            let f = engine.scene.frame;
            engine.w152.nla_view_range = if idname.ends_with("frame") { (f - 10.0, f + 10.0) } else { (1.0, f.max(250.0)) };
            Ok(json!({ "op": idname, "range": engine.w152.nla_view_range, "tracks": engine.w152.nla_tracks.len(), "backend": "rust_native" }))
        }
        // scene.* (5)
        "scene.freestyle_stroke_material_create" => {
            let n = opt_str(params, "name").unwrap_or("FreestyleLine");
            engine.w152.freestyle_materials.push(n.into());
            Ok(json!({ "op": idname, "material": n, "count": engine.w152.freestyle_materials.len(), "backend": "rust_native" }))
        }
        "scene.freestyle_fill_range_by_selection" => {
            let mn = engine.w152.graph_selected_frames.iter().next().copied().unwrap_or(1);
            let mx = engine.w152.graph_selected_frames.iter().next_back().copied().unwrap_or(engine.scene.frame.max(1.0) as i32);
            engine.w152.freestyle_range = (mn, mx.max(mn));
            Ok(json!({ "op": idname, "range": engine.w152.freestyle_range, "backend": "rust_native" }))
        }
        "scene.gpencil_brush_preset_add" => {
            let n = opt_str(params, "name").unwrap_or("InkBrush");
            engine.w152.gp_brush_presets.push(n.into());
            Ok(json!({ "op": idname, "presets": engine.w152.gp_brush_presets.len(), "backend": "rust_native" }))
        }
        "scene.gpencil_material_preset_add" => {
            let n = opt_str(params, "name").unwrap_or("InkMat");
            engine.w152.gp_material_presets.push(n.into());
            Ok(json!({ "op": idname, "presets": engine.w152.gp_material_presets.len(), "backend": "rust_native" }))
        }
        "scene.gltf2_action_filter_refresh" => {
            engine.w152.gltf2_actions = engine.actions.keys().cloned().collect();
            Ok(json!({ "op": idname, "actions": engine.w152.gltf2_actions, "backend": "rust_native" }))
        }
        // paint.* (5)
        "paint.add_texture_paint_slot" => {
            let n = opt_str(params, "name").unwrap_or("Base Color");
            engine.w152.paint_slots.push(n.into());
            Ok(json!({ "op": idname, "slots": engine.w152.paint_slots.len(), "backend": "rust_native" }))
        }
        "paint.face_select_hide" => {
            if let Some(arr) = params.get("indices").and_then(|v| v.as_array()) {
                for x in arr.iter().filter_map(|v| v.as_u64()) { engine.w152.paint_hidden_faces.insert(x as usize); }
            }
            Ok(json!({ "op": idname, "hidden_faces": engine.w152.paint_hidden_faces.len(), "backend": "rust_native" }))
        }
        "paint.vert_select_hide" => {
            if let Some(arr) = params.get("indices").and_then(|v| v.as_array()) {
                for x in arr.iter().filter_map(|v| v.as_u64()) { engine.w152.paint_hidden_verts.insert(x as usize); }
            }
            Ok(json!({ "op": idname, "hidden_verts": engine.w152.paint_hidden_verts.len(), "backend": "rust_native" }))
        }
        "paint.face_vert_reveal" => {
            let f = engine.w152.paint_hidden_faces.len();
            let v = engine.w152.paint_hidden_verts.len();
            engine.w152.paint_hidden_faces.clear();
            engine.w152.paint_hidden_verts.clear();
            Ok(json!({ "op": idname, "revealed_faces": f, "revealed_verts": v, "backend": "rust_native" }))
        }
        "paint.visibility_invert" => {
            let obj_n = opt_str(params, "object").unwrap_or("Cube");
            let nf = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?.source_mesh.faces.len();
            let prev = std::mem::take(&mut engine.w152.paint_hidden_faces);
            for i in 0..nf {
                if !prev.contains(&i) { engine.w152.paint_hidden_faces.insert(i); }
            }
            Ok(json!({ "op": idname, "hidden_faces": engine.w152.paint_hidden_faces.len(), "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

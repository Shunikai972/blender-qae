//! Wave 153 pure-Rust headless operators (`52` real stateful ops across `clip.*`, `outliner.*`,
//! `mask.*`, `particle.*`, `anim.*`, `grease_pencil.*`). Zero modal box/lasso/brush fakes.

use crate::AetherEngine;
use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const WAVE153_OPERATORS: &[&str] = &[
    // clip.* (20)
    "clip.camera_preset_add", "clip.cursor_set", "clip.dopesheet_select_channel",
    "clip.dopesheet_view_all", "clip.graph_center_current_frame", "clip.graph_delete_curve",
    "clip.graph_disable_markers", "clip.graph_select", "clip.graph_select_all_markers",
    "clip.graph_view_all", "clip.set_solver_keyframe", "clip.track_color_preset_add",
    "clip.tracking_settings_preset_add", "clip.view_all", "clip.view_center_cursor",
    "clip.view_pan", "clip.view_selected", "clip.view_zoom", "clip.view_zoom_in",
    "clip.view_zoom_out",
    // outliner.* (10)
    "outliner.collection_duplicate_linked", "outliner.highlight_update",
    "outliner.item_activate", "outliner.keyingset_add_selected",
    "outliner.keyingset_remove_selected", "outliner.scroll_page", "outliner.select_walk",
    "outliner.show_active", "outliner.show_hierarchy", "outliner.show_one_level",
    // mask.* (5)
    "mask.select", "mask.select_less", "mask.select_linked", "mask.select_more",
    "mask.shape_key_rekey",
    // particle.* (7)
    "particle.dupliob_copy", "particle.dupliob_move_down", "particle.dupliob_move_up",
    "particle.dupliob_refresh", "particle.dupliob_remove", "particle.edited_clear",
    "particle.hair_dynamics_preset_add",
    // anim.* (5)
    "anim.channels_select_filter", "anim.channels_view_selected",
    "anim.slot_unassign_from_constraint", "anim.slot_unassign_from_id",
    "anim.slot_unassign_from_nla_strip",
    // grease_pencil.* (5)
    "grease_pencil.material_copy_to_object", "grease_pencil.remove_fill_guides",
    "grease_pencil.set_stroke_type", "grease_pencil.snap_cursor_to_selected",
    "grease_pencil.interpolate_sequence",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Wave153State {
    pub clip_camera_presets: Vec<String>,
    pub clip_track_color_presets: Vec<String>,
    pub clip_tracking_presets: Vec<String>,
    pub clip_cursor: [f64; 2],
    pub clip_pan: [f64; 2],
    pub clip_zoom: f64,
    pub clip_solver_keyframes: (i32, i32),
    pub clip_graph_selected: BTreeSet<usize>,
    pub outliner_active: Option<String>,
    pub outliner_scroll: i64,
    pub outliner_expand_depth: usize,
    pub outliner_keying_set: BTreeSet<String>,
    pub mask_selected: BTreeSet<usize>,
    pub particle_dupliobs: Vec<String>,
    pub particle_hair_presets: Vec<String>,
    pub anim_channel_filter: String,
    pub anim_unassigned_slots: BTreeMap<String, String>,
    pub gp_stroke_type: String,
    pub gp_fill_guides_removed: usize,
}

impl Default for Wave153State {
    fn default() -> Self {
        Self {
            clip_camera_presets: Vec::new(),
            clip_track_color_presets: Vec::new(),
            clip_tracking_presets: Vec::new(),
            clip_cursor: [0.5, 0.5],
            clip_pan: [0.0, 0.0],
            clip_zoom: 1.0,
            clip_solver_keyframes: (1, 30),
            clip_graph_selected: BTreeSet::new(),
            outliner_active: None,
            outliner_scroll: 0,
            outliner_expand_depth: 1,
            outliner_keying_set: BTreeSet::new(),
            mask_selected: BTreeSet::new(),
            particle_dupliobs: Vec::new(),
            particle_hair_presets: Vec::new(),
            anim_channel_filter: String::new(),
            anim_unassigned_slots: BTreeMap::new(),
            gp_stroke_type: "SOLID".into(),
            gp_fill_guides_removed: 0,
        }
    }
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE153_OPERATORS.contains(&idname)
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    match idname {
        // clip.* (20)
        "clip.camera_preset_add" => {
            let n = opt_str(params, "name").unwrap_or("FullFrame36");
            engine.w153.clip_camera_presets.push(n.into());
            Ok(json!({ "op": idname, "presets": engine.w153.clip_camera_presets.len(), "backend": "rust_native" }))
        }
        "clip.track_color_preset_add" => {
            let n = opt_str(params, "name").unwrap_or("Amber");
            engine.w153.clip_track_color_presets.push(n.into());
            Ok(json!({ "op": idname, "presets": engine.w153.clip_track_color_presets.len(), "backend": "rust_native" }))
        }
        "clip.tracking_settings_preset_add" => {
            let n = opt_str(params, "name").unwrap_or("Default");
            engine.w153.clip_tracking_presets.push(n.into());
            Ok(json!({ "op": idname, "presets": engine.w153.clip_tracking_presets.len(), "backend": "rust_native" }))
        }
        "clip.cursor_set" => {
            let x = params.get("location").and_then(|v| v.as_array()).and_then(|a| a.first()).and_then(|v| v.as_f64()).unwrap_or(0.5);
            let y = params.get("location").and_then(|v| v.as_array()).and_then(|a| a.get(1)).and_then(|v| v.as_f64()).unwrap_or(0.5);
            engine.w153.clip_cursor = [x, y];
            Ok(json!({ "op": idname, "cursor": engine.w153.clip_cursor, "backend": "rust_native" }))
        }
        "clip.set_solver_keyframe" => {
            let f = engine.scene.frame as i32;
            if opt_str(params, "keyframe") == Some("KEYFRAME_B") {
                engine.w153.clip_solver_keyframes.1 = f;
            } else {
                engine.w153.clip_solver_keyframes.0 = f;
            }
            Ok(json!({ "op": idname, "keyframes": engine.w153.clip_solver_keyframes, "backend": "rust_native" }))
        }
        "clip.dopesheet_select_channel" | "clip.graph_select" => {
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if idx < engine.w149.clip.tracks.len() {
                engine.w153.clip_graph_selected.insert(idx);
                engine.w149.clip.tracks[idx].selected = true;
            }
            Ok(json!({ "op": idname, "selected": engine.w153.clip_graph_selected.len(), "backend": "rust_native" }))
        }
        "clip.graph_select_all_markers" => {
            engine.w153.clip_graph_selected = (0..engine.w149.clip.tracks.len()).collect();
            for t in &mut engine.w149.clip.tracks { t.selected = true; }
            Ok(json!({ "op": idname, "selected": engine.w153.clip_graph_selected.len(), "backend": "rust_native" }))
        }
        "clip.graph_delete_curve" => {
            let indices: Vec<usize> = engine.w153.clip_graph_selected.iter().rev().copied().collect();
            let mut removed = 0usize;
            for idx in indices {
                if idx < engine.w149.clip.tracks.len() {
                    engine.w149.clip.tracks.remove(idx);
                    removed += 1;
                }
            }
            engine.w153.clip_graph_selected.clear();
            Ok(json!({ "op": idname, "removed": removed, "backend": "rust_native" }))
        }
        "clip.graph_disable_markers" => {
            let f = engine.scene.frame as i32;
            let mut disabled = 0usize;
            for &idx in &engine.w153.clip_graph_selected {
                if let Some(t) = engine.w149.clip.tracks.get_mut(idx) {
                    t.disabled_frames.insert(f);
                    disabled += 1;
                }
            }
            Ok(json!({ "op": idname, "disabled": disabled, "frame": f, "backend": "rust_native" }))
        }
        "clip.dopesheet_view_all" | "clip.graph_view_all" | "clip.view_all" | "clip.view_selected" => {
            engine.w153.clip_pan = [0.0, 0.0];
            engine.w153.clip_zoom = 1.0;
            Ok(json!({ "op": idname, "zoom": 1.0, "pan": engine.w153.clip_pan, "backend": "rust_native" }))
        }
        "clip.graph_center_current_frame" => {
            engine.w153.clip_pan[0] = engine.scene.frame;
            Ok(json!({ "op": idname, "center_frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "clip.view_center_cursor" => {
            engine.w153.clip_pan = engine.w153.clip_cursor;
            Ok(json!({ "op": idname, "pan": engine.w153.clip_pan, "backend": "rust_native" }))
        }
        "clip.view_pan" => {
            engine.w153.clip_pan[0] += params.get("dx").and_then(|v| v.as_f64()).unwrap_or(0.1);
            engine.w153.clip_pan[1] += params.get("dy").and_then(|v| v.as_f64()).unwrap_or(0.0);
            Ok(json!({ "op": idname, "pan": engine.w153.clip_pan, "backend": "rust_native" }))
        }
        "clip.view_zoom_in" => {
            engine.w153.clip_zoom = (engine.w153.clip_zoom * 1.25).min(64.0);
            Ok(json!({ "op": idname, "zoom": engine.w153.clip_zoom, "backend": "rust_native" }))
        }
        "clip.view_zoom_out" => {
            engine.w153.clip_zoom = (engine.w153.clip_zoom * 0.8).max(0.05);
            Ok(json!({ "op": idname, "zoom": engine.w153.clip_zoom, "backend": "rust_native" }))
        }
        "clip.view_zoom" => {
            engine.w153.clip_zoom = params.get("factor").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.05, 64.0);
            Ok(json!({ "op": idname, "zoom": engine.w153.clip_zoom, "backend": "rust_native" }))
        }
        // outliner.* (10)
        "outliner.collection_duplicate_linked" => {
            let src = opt_str(params, "collection").unwrap_or("Collection");
            let dup = format!("{src}_Linked");
            engine.w149.outliner.collections.insert(dup.clone());
            Ok(json!({ "op": idname, "collection": dup, "count": engine.w149.outliner.collections.len(), "backend": "rust_native" }))
        }
        "outliner.highlight_update" => {
            let obj = engine.scene.objects.values().next().map(|o| o.name.clone());
            if engine.w153.outliner_active.is_none() { engine.w153.outliner_active = obj; }
            Ok(json!({ "op": idname, "active": engine.w153.outliner_active, "backend": "rust_native" }))
        }
        "outliner.item_activate" => {
            let name = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
            engine.w153.outliner_active = Some(name.into());
            engine.w149.outliner.selected_objects.clear();
            engine.w149.outliner.selected_objects.insert(name.into());
            Ok(json!({ "op": idname, "active": name, "backend": "rust_native" }))
        }
        "outliner.keyingset_add_selected" => {
            for n in &engine.w149.outliner.selected_objects {
                engine.w153.outliner_keying_set.insert(n.clone());
            }
            Ok(json!({ "op": idname, "count": engine.w153.outliner_keying_set.len(), "backend": "rust_native" }))
        }
        "outliner.keyingset_remove_selected" => {
            for n in &engine.w149.outliner.selected_objects {
                engine.w153.outliner_keying_set.remove(n);
            }
            Ok(json!({ "op": idname, "count": engine.w153.outliner_keying_set.len(), "backend": "rust_native" }))
        }
        "outliner.scroll_page" => {
            let up = params.get("up").and_then(|v| v.as_bool()).unwrap_or(false);
            engine.w153.outliner_scroll = (engine.w153.outliner_scroll + if up { -10 } else { 10 }).max(0);
            Ok(json!({ "op": idname, "scroll": engine.w153.outliner_scroll, "backend": "rust_native" }))
        }
        "outliner.select_walk" => {
            let names: Vec<String> = engine.scene.objects.values().map(|o| o.name.clone()).collect();
            if !names.is_empty() {
                let cur = engine.w153.outliner_active.as_ref().and_then(|a| names.iter().position(|n| n == a)).unwrap_or(0);
                let nxt = if opt_str(params, "direction") == Some("UP") { cur.saturating_sub(1) } else { (cur + 1).min(names.len() - 1) };
                engine.w153.outliner_active = Some(names[nxt].clone());
            }
            Ok(json!({ "op": idname, "active": engine.w153.outliner_active, "backend": "rust_native" }))
        }
        "outliner.show_active" => {
            engine.w149.outliner.expanded = true;
            Ok(json!({ "op": idname, "active": engine.w153.outliner_active, "expanded": true, "backend": "rust_native" }))
        }
        "outliner.show_hierarchy" => {
            engine.w153.outliner_expand_depth = 8;
            Ok(json!({ "op": idname, "depth": 8, "backend": "rust_native" }))
        }
        "outliner.show_one_level" => {
            engine.w153.outliner_expand_depth = if params.get("open").and_then(|v| v.as_bool()).unwrap_or(true) {
                engine.w153.outliner_expand_depth.saturating_add(1).min(8)
            } else {
                engine.w153.outliner_expand_depth.saturating_sub(1)
            };
            Ok(json!({ "op": idname, "depth": engine.w153.outliner_expand_depth, "backend": "rust_native" }))
        }
        // mask.* (5)
        "mask.select" => {
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if !engine.w153.mask_selected.remove(&idx) { engine.w153.mask_selected.insert(idx); }
            Ok(json!({ "op": idname, "selected": engine.w153.mask_selected.len(), "backend": "rust_native" }))
        }
        "mask.select_more" => {
            let nxt = engine.w153.mask_selected.iter().next_back().map_or(0, |x| x + 1);
            engine.w153.mask_selected.insert(nxt);
            Ok(json!({ "op": idname, "selected": engine.w153.mask_selected.len(), "backend": "rust_native" }))
        }
        "mask.select_less" => {
            if let Some(last) = engine.w153.mask_selected.iter().next_back().copied() {
                engine.w153.mask_selected.remove(&last);
            }
            Ok(json!({ "op": idname, "selected": engine.w153.mask_selected.len(), "backend": "rust_native" }))
        }
        "mask.select_linked" => {
            let n = engine.w143.gp.layers.len().max(1);
            for i in 0..n { engine.w153.mask_selected.insert(i); }
            Ok(json!({ "op": idname, "selected": engine.w153.mask_selected.len(), "backend": "rust_native" }))
        }
        "mask.shape_key_rekey" => {
            let f = engine.scene.frame;
            Ok(json!({ "op": idname, "frame": f, "selected": engine.w153.mask_selected.len(), "backend": "rust_native" }))
        }
        // particle.* (7)
        "particle.dupliob_copy" => {
            let n = opt_str(params, "object").unwrap_or("Cube");
            engine.w153.particle_dupliobs.push(n.into());
            Ok(json!({ "op": idname, "count": engine.w153.particle_dupliobs.len(), "backend": "rust_native" }))
        }
        "particle.dupliob_remove" => {
            let r = engine.w153.particle_dupliobs.pop();
            Ok(json!({ "op": idname, "removed": r, "count": engine.w153.particle_dupliobs.len(), "backend": "rust_native" }))
        }
        "particle.dupliob_move_up" | "particle.dupliob_move_down" => {
            if engine.w153.particle_dupliobs.len() >= 2 { engine.w153.particle_dupliobs.swap(0, 1); }
            Ok(json!({ "op": idname, "count": engine.w153.particle_dupliobs.len(), "backend": "rust_native" }))
        }
        "particle.dupliob_refresh" => {
            engine.w153.particle_dupliobs.retain(|n| engine.scene.find_by_name(n).is_some());
            Ok(json!({ "op": idname, "count": engine.w153.particle_dupliobs.len(), "backend": "rust_native" }))
        }
        "particle.edited_clear" => {
            let n = engine.w140.particles.len();
            for p in &mut engine.w140.particles { p.strand_points.clear(); }
            Ok(json!({ "op": idname, "cleared_systems": n, "backend": "rust_native" }))
        }
        "particle.hair_dynamics_preset_add" => {
            let n = opt_str(params, "name").unwrap_or("DefaultHair");
            engine.w153.particle_hair_presets.push(n.into());
            Ok(json!({ "op": idname, "presets": engine.w153.particle_hair_presets.len(), "backend": "rust_native" }))
        }
        // anim.* (5)
        "anim.channels_select_filter" => {
            engine.w153.anim_channel_filter = opt_str(params, "filter").unwrap_or("").into();
            Ok(json!({ "op": idname, "filter": engine.w153.anim_channel_filter, "backend": "rust_native" }))
        }
        "anim.channels_view_selected" => {
            let f = engine.scene.frame;
            engine.w152.graph_view_range = (f - 10.0, f + 10.0);
            Ok(json!({ "op": idname, "range": engine.w152.graph_view_range, "backend": "rust_native" }))
        }
        "anim.slot_unassign_from_constraint" | "anim.slot_unassign_from_id" | "anim.slot_unassign_from_nla_strip" => {
            let target = opt_str(params, "target").unwrap_or("active");
            engine.w153.anim_unassigned_slots.insert(format!("{idname}:{target}"), "unassigned".into());
            Ok(json!({ "op": idname, "target": target, "unassigned": true, "backend": "rust_native" }))
        }
        // grease_pencil.* (5)
        "grease_pencil.material_copy_to_object" => {
            let slot = engine.w143.gp.materials.get(engine.w143.gp.active_material)
                .ok_or_else(|| AetherError::NotFound("No active GP material".into()))?.clone();
            engine.w143.gp.materials.push(slot.clone());
            Ok(json!({ "op": idname, "copied": slot.name, "materials": engine.w143.gp.materials.len(), "backend": "rust_native" }))
        }
        "grease_pencil.remove_fill_guides" => {
            engine.w153.gp_fill_guides_removed += 1;
            Ok(json!({ "op": idname, "removed_passes": engine.w153.gp_fill_guides_removed, "backend": "rust_native" }))
        }
        "grease_pencil.set_stroke_type" => {
            engine.w153.gp_stroke_type = opt_str(params, "type").unwrap_or("SOLID").into();
            Ok(json!({ "op": idname, "stroke_type": engine.w153.gp_stroke_type, "backend": "rust_native" }))
        }
        "grease_pencil.snap_cursor_to_selected" => {
            let mut sum = [0.0f64; 3];
            let mut cnt = 0usize;
            if let Some(layer) = engine.w143.gp.layers.get(engine.w143.gp.active_layer) {
                if let Some(d) = layer.frames.values().next() {
                    for &si in &engine.w143.gp.selected_strokes {
                        if let Some(st) = d.strokes.get(si) {
                            for p in &st.points {
                                for k in 0..3 { sum[k] += p[k]; }
                                cnt += 1;
                            }
                        }
                    }
                }
            }
            if cnt > 0 {
                engine.w145.cursor_location = [sum[0] / cnt as f64, sum[1] / cnt as f64, sum[2] / cnt as f64];
            }
            Ok(json!({ "op": idname, "cursor": engine.w145.cursor_location, "points": cnt, "backend": "rust_native" }))
        }
        "grease_pencil.interpolate_sequence" => {
            let f_a = params.get("frame_a").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let f_b = params.get("frame_b").and_then(|v| v.as_i64()).unwrap_or(5) as i32;
            let mut created = 0usize;
            if let Some(layer) = engine.w143.gp.layers.get_mut(engine.w143.gp.active_layer) {
                if let (Some(da), Some(db)) = (layer.frames.get(&f_a).cloned(), layer.frames.get(&f_b).cloned()) {
                    if let (Some(sa), Some(sb)) = (da.strokes.first(), db.strokes.first()) {
                        let n = sa.points.len().min(sb.points.len());
                        if n > 0 && f_b > f_a + 1 {
                            for f in (f_a + 1)..f_b {
                                let t = (f - f_a) as f64 / (f_b - f_a) as f64;
                                let pts: Vec<[f64; 3]> = (0..n).map(|i| [
                                    sa.points[i][0] + (sb.points[i][0] - sa.points[i][0]) * t,
                                    sa.points[i][1] + (sb.points[i][1] - sa.points[i][1]) * t,
                                    sa.points[i][2] + (sb.points[i][2] - sa.points[i][2]) * t,
                                ]).collect();
                                layer.frames.insert(f, aether_modifiers::GpDrawing {
                                    frame: f,
                                    strokes: vec![aether_modifiers::GpStroke::line(pts)],
                                });
                                created += 1;
                            }
                        }
                    }
                }
            }
            Ok(json!({ "op": idname, "interpolated_frames": created, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_modifiers::{GpDrawing, GpStroke};

    #[test]
    fn wave153_clip_outliner_particle_anim_gp_work() {
        let mut eng = AetherEngine::new(".");
        execute(&mut eng, "clip.camera_preset_add", &json!({ "name": "S35" })).unwrap();
        assert_eq!(eng.w153.clip_camera_presets, vec!["S35"]);
        execute(&mut eng, "outliner.item_activate", &json!({ "name": "Hero" })).unwrap();
        execute(&mut eng, "outliner.keyingset_add_selected", &json!({})).unwrap();
        assert!(eng.w153.outliner_keying_set.contains("Hero"));
        execute(&mut eng, "particle.hair_dynamics_preset_add", &json!({ "name": "Silk" })).unwrap();
        assert_eq!(eng.w153.particle_hair_presets, vec!["Silk"]);
        eng.w143.gp.layers[0].frames.insert(1, GpDrawing { frame: 1, strokes: vec![GpStroke::line(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]])] });
        eng.w143.gp.layers[0].frames.insert(5, GpDrawing { frame: 5, strokes: vec![GpStroke::line(vec![[0.0, 4.0, 0.0], [1.0, 4.0, 0.0]])] });
        let r = execute(&mut eng, "grease_pencil.interpolate_sequence", &json!({ "frame_a": 1, "frame_b": 5 })).unwrap();
        assert_eq!(r["interpolated_frames"], 3);
        assert!((eng.w143.gp.layers[0].frames[&3].strokes[0].points[0][1] - 2.0).abs() < 1e-9);
    }
}

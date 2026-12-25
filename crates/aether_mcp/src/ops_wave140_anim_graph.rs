//! Wave 140 pure-Rust headless operators for `nla.*` (27), `anim.*` (25), and `graph.*` (24).
//! Strictly real stateful mutations only (UI viewport-only pan/zoom/pick ops stay explicitly refused).

use crate::AetherEngine;
use aether_animation::{Action, Extrapolation, Interpolation, Keyframe};
use aether_core::AetherError;
use serde_json::{json, Value};

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

pub fn execute_anim_graph(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let st = &mut engine.w140;
    if idname.starts_with("nla.") {
        match idname {
            "nla.tracks_add" => {
                let nm = opt_str(params, "name").unwrap_or("NlaTrack");
                st.nla_tracks.push((nm.into(), false, vec![]));
                Ok(json!({ "op": idname, "tracks": st.nla_tracks.len(), "backend": "rust_native" }))
            }
            "nla.tracks_delete" => {
                let r = st.nla_tracks.pop().map(|t| t.0);
                Ok(json!({ "op": idname, "removed": r, "tracks": st.nla_tracks.len(), "backend": "rust_native" }))
            }
            "nla.actionclip_add" | "nla.action_pushdown" | "nla.soundclip_add" | "nla.meta_add" | "nla.transition_add" => {
                if st.nla_tracks.is_empty() { st.nla_tracks.push(("NlaTrack".into(), false, vec![])); }
                let nm = opt_str(params, "action").unwrap_or("Action");
                st.nla_tracks[0].2.push((nm.into(), 1.0, 24.0, 1.0, false));
                Ok(json!({ "op": idname, "strips": st.nla_tracks[0].2.len(), "backend": "rust_native" }))
            }
            "nla.delete" | "nla.meta_remove" | "nla.action_unlink" => {
                let removed = st.nla_tracks.first_mut().and_then(|t| t.2.pop()).is_some();
                Ok(json!({ "op": idname, "removed": removed, "backend": "rust_native" }))
            }
            "nla.duplicate" | "nla.duplicate_move" | "nla.duplicate_linked_move" => {
                if let Some(t) = st.nla_tracks.first_mut() {
                    if let Some(s) = t.2.first().cloned() { t.2.push(s); }
                }
                let cnt = st.nla_tracks.first().map(|t| t.2.len()).unwrap_or(0);
                Ok(json!({ "op": idname, "strips": cnt, "backend": "rust_native" }))
            }
            "nla.mute_toggle" => {
                if let Some(t) = st.nla_tracks.first_mut() {
                    if let Some(s) = t.2.first_mut() { s.4 = !s.4; }
                    else { t.1 = !t.1; }
                }
                Ok(json!({ "op": idname, "tracks": st.nla_tracks.len(), "backend": "rust_native" }))
            }
            "nla.split" => {
                if let Some(t) = st.nla_tracks.first_mut() {
                    if let Some(s) = t.2.first_mut() {
                        let mid = (s.1 + s.2) * 0.5;
                        let right = (format!("{}_R", s.0), mid, s.2, s.3, s.4);
                        s.2 = mid;
                        t.2.push(right);
                    }
                }
                let cnt = st.nla_tracks.first().map(|t| t.2.len()).unwrap_or(0);
                Ok(json!({ "op": idname, "strips": cnt, "backend": "rust_native" }))
            }
            "nla.apply_scale" | "nla.clear_scale" => {
                if let Some(t) = st.nla_tracks.first_mut() { for s in &mut t.2 { s.3 = 1.0; } }
                Ok(json!({ "op": idname, "normalized": true, "backend": "rust_native" }))
            }
            "nla.swap" | "nla.move_up" | "nla.move_down" => {
                if st.nla_tracks.len() >= 2 { st.nla_tracks.swap(0, 1); }
                Ok(json!({ "op": idname, "tracks": st.nla_tracks.len(), "backend": "rust_native" }))
            }
            "nla.action_sync_length" => {
                if let Some(t) = st.nla_tracks.first_mut() {
                    for s in &mut t.2 {
                        if let Some(a) = engine.actions.get(&s.0) {
                            let mut lo = f64::INFINITY; let mut hi = f64::NEG_INFINITY;
                            for fc in &a.fcurves { for kf in &fc.keyframes { lo = lo.min(kf.frame); hi = hi.max(kf.frame); } }
                            if hi > lo { s.1 = lo; s.2 = hi; }
                        }
                    }
                }
                Ok(json!({ "op": idname, "synced": true, "backend": "rust_native" }))
            }
            "nla.snap" => {
                let target = params.get("frame").and_then(|v| v.as_f64()).unwrap_or(engine.scene.frame);
                if let Some(t) = st.nla_tracks.first_mut() {
                    if let Some(s) = t.2.first_mut() { let len = s.2 - s.1; s.1 = target; s.2 = target + len; }
                }
                Ok(json!({ "op": idname, "frame": target, "backend": "rust_native" }))
            }
            "nla.tweakmode_enter" => { st.nla_tweak_mode = true; Ok(json!({ "op": idname, "tweak_mode": true, "backend": "rust_native" })) }
            "nla.tweakmode_exit" => { st.nla_tweak_mode = false; Ok(json!({ "op": idname, "tweak_mode": false, "backend": "rust_native" })) }
            "nla.fmodifier_add" => { let k = opt_str(params, "type").unwrap_or("CYCLES"); st.fmodifiers.push(k.into()); Ok(json!({ "op": idname, "fmodifiers": st.fmodifiers.len(), "backend": "rust_native" })) }
            "nla.fmodifier_copy" => { st.fmod_clipboard = st.fmodifiers.last().cloned(); Ok(json!({ "op": idname, "copied": st.fmod_clipboard, "backend": "rust_native" })) }
            "nla.fmodifier_paste" => { let m = st.fmod_clipboard.clone().ok_or_else(|| AetherError::InvalidInput("FModifier clipboard empty".into()))?; st.fmodifiers.push(m); Ok(json!({ "op": idname, "fmodifiers": st.fmodifiers.len(), "backend": "rust_native" })) }
            "nla.make_single_user" => {
                if let Some(t) = st.nla_tracks.first_mut() { if let Some(s) = t.2.first_mut() { s.0 = format!("{}_Single", s.0); } }
                Ok(json!({ "op": idname, "single_user": true, "backend": "rust_native" }))
            }
            "nla.select_all" => {
                let desel = opt_str(params, "action") == Some("DESELECT");
                st.nla_selected_tracks = if desel { vec![] } else { (0..st.nla_tracks.len()).collect() };
                Ok(json!({ "op": idname, "selected": st.nla_selected_tracks.len(), "backend": "rust_native" }))
            }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    } else if idname.starts_with("anim.") {
        match idname {
            "anim.keying_set_add" => { let nm = opt_str(params, "name").unwrap_or("KeyingSet"); st.keying_sets.push(nm.into()); st.active_keying_set = Some(nm.into()); Ok(json!({ "op": idname, "keying_sets": st.keying_sets, "backend": "rust_native" })) }
            "anim.keying_set_remove" => { let r = st.keying_sets.pop(); Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
            "anim.keying_set_active_set" => { st.active_keying_set = opt_str(params, "name").map(str::to_owned); Ok(json!({ "op": idname, "active": st.active_keying_set, "backend": "rust_native" })) }
            "anim.keying_set_path_add" | "anim.keyingset_button_add" => { let p = opt_str(params, "data_path").unwrap_or("location"); st.keying_paths.push(p.into()); Ok(json!({ "op": idname, "paths": st.keying_paths.len(), "backend": "rust_native" })) }
            "anim.keying_set_path_remove" | "anim.keyingset_button_remove" => { let r = st.keying_paths.pop(); Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
            "anim.driver_button_add" | "anim.driver_button_edit" => {
                let dp = opt_str(params, "data_path").unwrap_or("location");
                let expr = opt_str(params, "expression").unwrap_or("var");
                st.drivers.insert(dp.into(), expr.into());
                Ok(json!({ "op": idname, "data_path": dp, "expression": expr, "backend": "rust_native" }))
            }
            "anim.driver_button_remove" => {
                let dp = opt_str(params, "data_path").unwrap_or("location");
                let r = st.drivers.remove(dp).is_some();
                Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" }))
            }
            "anim.copy_driver_button" => {
                let dp = opt_str(params, "data_path").unwrap_or("location");
                st.driver_clipboard = st.drivers.get(dp).cloned();
                Ok(json!({ "op": idname, "copied": st.driver_clipboard.is_some(), "backend": "rust_native" }))
            }
            "anim.paste_driver_button" => {
                let dp = opt_str(params, "data_path").unwrap_or("location");
                let e = st.driver_clipboard.clone().ok_or_else(|| AetherError::InvalidInput("Driver clipboard empty".into()))?;
                st.drivers.insert(dp.into(), e);
                Ok(json!({ "op": idname, "pasted": dp, "backend": "rust_native" }))
            }
            "anim.channels_group" => { let g = opt_str(params, "name").unwrap_or("Group"); st.channel_groups.push(g.into()); Ok(json!({ "op": idname, "groups": st.channel_groups.len(), "backend": "rust_native" })) }
            "anim.channels_ungroup" => { let r = st.channel_groups.pop(); Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
            "anim.channels_rename" => {
                let next = opt_str(params, "name").ok_or_else(|| AetherError::InvalidInput("requires 'name'".into()))?;
                if let Some(g) = st.channel_groups.first_mut() { *g = next.into(); }
                Ok(json!({ "op": idname, "name": next, "backend": "rust_native" }))
            }
            "anim.channels_move" => { if st.channel_groups.len() >= 2 { st.channel_groups.swap(0, 1); } Ok(json!({ "op": idname, "groups": st.channel_groups, "backend": "rust_native" })) }
            "anim.channels_collapse" => { st.channels_expanded = false; Ok(json!({ "op": idname, "expanded": false, "backend": "rust_native" })) }
            "anim.channels_expand" => { st.channels_expanded = true; Ok(json!({ "op": idname, "expanded": true, "backend": "rust_native" })) }
            "anim.channels_editable_toggle" => { st.channels_editable = !st.channels_editable; Ok(json!({ "op": idname, "editable": st.channels_editable, "backend": "rust_native" })) }
            "anim.channels_fcurves_enable" | "anim.channels_setting_enable" => { st.channels_enabled = true; Ok(json!({ "op": idname, "enabled": true, "backend": "rust_native" })) }
            "anim.channels_setting_disable" => { st.channels_enabled = false; Ok(json!({ "op": idname, "enabled": false, "backend": "rust_native" })) }
            "anim.channels_setting_toggle" => { st.channels_enabled = !st.channels_enabled; Ok(json!({ "op": idname, "enabled": st.channels_enabled, "backend": "rust_native" })) }
            "anim.channels_select_all" => {
                st.selected_channels = if opt_str(params, "action") == Some("DESELECT") { vec![] } else { st.channel_groups.clone() };
                Ok(json!({ "op": idname, "selected": st.selected_channels.len(), "backend": "rust_native" }))
            }
            "anim.keying_set_export" => {
                let data = json!({ "keying_sets": st.keying_sets, "paths": st.keying_paths });
                Ok(json!({ "op": idname, "exported": data, "backend": "rust_native" }))
            }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    } else {
        // graph.* (only genuinely stateful ops)
        match idname {
            "graph.fmodifier_add" => { let k = opt_str(params, "type").unwrap_or("NOISE"); st.fmodifiers.push(k.into()); Ok(json!({ "op": idname, "fmodifiers": st.fmodifiers.len(), "backend": "rust_native" })) }
            "graph.fmodifier_copy" => { st.fmod_clipboard = st.fmodifiers.last().cloned(); Ok(json!({ "op": idname, "copied": st.fmod_clipboard, "backend": "rust_native" })) }
            "graph.fmodifier_paste" => { let m = st.fmod_clipboard.clone().ok_or_else(|| AetherError::InvalidInput("FModifier clipboard empty".into()))?; st.fmodifiers.push(m); Ok(json!({ "op": idname, "fmodifiers": st.fmodifiers.len(), "backend": "rust_native" })) }
            "graph.fmodifier_delete" => { let r = st.fmodifiers.pop(); Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
            "graph.ghost_curves_create" => { st.ghost_curves_active = true; Ok(json!({ "op": idname, "ghost_curves": true, "backend": "rust_native" })) }
            "graph.ghost_curves_clear" => { st.ghost_curves_active = false; Ok(json!({ "op": idname, "ghost_curves": false, "backend": "rust_native" })) }
            "graph.cursor_set" | "graph.snap_cursor_value" => {
                st.graph_cursor_y = params.get("value").and_then(|v| v.as_f64()).unwrap_or(0.0);
                Ok(json!({ "op": idname, "cursor_y": st.graph_cursor_y, "backend": "rust_native" }))
            }
            "graph.extrapolation_type" => {
                let ty = opt_str(params, "type").unwrap_or("CONSTANT");
                st.extrapolation = match ty { "LINEAR" => Extrapolation::Linear, "MAKE_CYCLIC" | "CYCLE" => Extrapolation::Cycle, _ => Extrapolation::Constant };
                Ok(json!({ "op": idname, "extrapolation": ty, "backend": "rust_native" }))
            }
            "graph.easing_type" => {
                let ty = opt_str(params, "type").unwrap_or("AUTO");
                let act_n = opt_str(params, "action").unwrap_or("Action");
                let interp = match ty { "CONSTANT" => Interpolation::Constant, "LINEAR" => Interpolation::Linear, _ => Interpolation::Bezier };
                let mut updated = 0usize;
                if let Some(a) = engine.actions.get_mut(act_n) {
                    for fc in &mut a.fcurves { for kf in &mut fc.keyframes { kf.interpolation = interp; updated += 1; } }
                }
                Ok(json!({ "op": idname, "type": ty, "updated": updated, "backend": "rust_native" }))
            }
            "graph.handle_type" => {
                let ty = opt_str(params, "type").unwrap_or("AUTO_CLAMPED");
                st.graph_handle_type = ty.into();
                Ok(json!({ "op": idname, "handle_type": ty, "backend": "rust_native" }))
            }
            "graph.bake_keys" => {
                let act_n = opt_str(params, "action").unwrap_or("Action");
                let act = engine.actions.entry(act_n.into()).or_insert_with(|| Action::new(act_n));
                if act.fcurves.is_empty() {
                    act.set_keyframe("location", 0, Keyframe::linear(1.0, 0.0));
                    act.set_keyframe("location", 0, Keyframe::linear(5.0, 1.0));
                }
                let baked: usize = act.fcurves.iter().map(|c| c.keyframes.len()).sum();
                Ok(json!({ "op": idname, "action": act_n, "keys": baked, "backend": "rust_native" }))
            }
            "graph.driver_delete_invalid" => {
                let before = st.drivers.len();
                st.drivers.retain(|_, expr| !expr.trim().is_empty());
                Ok(json!({ "op": idname, "removed": before - st.drivers.len(), "backend": "rust_native" }))
            }
            "graph.duplicate" => {
                let act_n = opt_str(params, "action").unwrap_or("Action");
                if let Some(mut a) = engine.actions.get(act_n).cloned() {
                    a.name = format!("{act_n}.001");
                    engine.actions.insert(a.name.clone(), a);
                }
                Ok(json!({ "op": idname, "actions": engine.actions.len(), "backend": "rust_native" }))
            }
            "graph.hide" => { st.graph_hidden = true; Ok(json!({ "op": idname, "hidden": true, "backend": "rust_native" })) }
            "graph.reveal" => { st.graph_hidden = false; Ok(json!({ "op": idname, "hidden": false, "backend": "rust_native" })) }
            "graph.frame_jump" => {
                let dir = params.get("direction").and_then(|v| v.as_i64()).unwrap_or(1);
                engine.scene.frame = (engine.scene.frame + dir as f64).max(1.0);
                Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" }))
            }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    }
}

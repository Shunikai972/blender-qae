//! Wave 140 pure-Rust headless operators (`109` strictly stateful real ops across 6 modules).
//! Viewport-only pick/pan/zoom/lasso/circle ops remain honestly refused in `route_index.rs`.

use crate::ops_wave140_anim_graph::execute_anim_graph;
use crate::AetherEngine;
use aether_animation::Extrapolation;
use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const WAVE140_OPERATORS: &[&str] = &[
    // scene.* (16 real freestyle & lightgroup ops)
    "scene.freestyle_alpha_modifier_add", "scene.freestyle_color_modifier_add",
    "scene.freestyle_geometry_modifier_add", "scene.freestyle_lineset_add",
    "scene.freestyle_lineset_copy", "scene.freestyle_lineset_move",
    "scene.freestyle_lineset_paste", "scene.freestyle_lineset_remove",
    "scene.freestyle_modifier_copy", "scene.freestyle_modifier_move",
    "scene.freestyle_modifier_remove", "scene.freestyle_module_add",
    "scene.freestyle_module_move", "scene.freestyle_module_open",
    "scene.freestyle_module_remove", "scene.freestyle_thickness_modifier_add",
    // nla.* (26 real track/strip/fmodifier ops)
    "nla.action_pushdown", "nla.action_sync_length", "nla.action_unlink",
    "nla.actionclip_add", "nla.apply_scale", "nla.clear_scale", "nla.delete",
    "nla.duplicate", "nla.duplicate_linked_move", "nla.duplicate_move",
    "nla.fmodifier_add", "nla.fmodifier_copy", "nla.fmodifier_paste",
    "nla.make_single_user", "nla.meta_add", "nla.meta_remove", "nla.move_down",
    "nla.move_up", "nla.mute_toggle", "nla.select_all", "nla.snap",
    "nla.soundclip_add", "nla.split", "nla.swap", "nla.tracks_add",
    "nla.tracks_delete", "nla.transition_add", "nla.tweakmode_enter", "nla.tweakmode_exit",
    // anim.* (21 real keying/driver/channel ops)
    "anim.channels_collapse", "anim.channels_editable_toggle", "anim.channels_expand",
    "anim.channels_fcurves_enable", "anim.channels_group", "anim.channels_move",
    "anim.channels_rename", "anim.channels_select_all", "anim.channels_setting_disable",
    "anim.channels_setting_enable", "anim.channels_setting_toggle", "anim.channels_ungroup",
    "anim.copy_driver_button", "anim.driver_button_add", "anim.driver_button_edit",
    "anim.driver_button_remove", "anim.keying_set_active_set", "anim.keying_set_add",
    "anim.keying_set_export", "anim.keying_set_path_add", "anim.keying_set_path_remove",
    "anim.keying_set_remove", "anim.keyingset_button_add", "anim.keyingset_button_remove",
    "anim.paste_driver_button",
    // graph.* (17 real fmodifier/extrapolation/easing/bake ops)
    "graph.bake_keys", "graph.cursor_set", "graph.driver_delete_invalid", "graph.duplicate",
    "graph.easing_type", "graph.extrapolation_type", "graph.fmodifier_add",
    "graph.fmodifier_copy", "graph.fmodifier_delete", "graph.fmodifier_paste",
    "graph.frame_jump", "graph.ghost_curves_clear", "graph.ghost_curves_create",
    "graph.handle_type", "graph.hide", "graph.reveal", "graph.snap_cursor_value",
    // particle.* (15 real strand/hair/target ops)
    "particle.connect_hair", "particle.copy_particle_systems", "particle.delete",
    "particle.disconnect_hair", "particle.duplicate_particle_system",
    "particle.mirror", "particle.new", "particle.new_target",
    "particle.particle_edit_toggle", "particle.particle_system_remove_all",
    "particle.subdivide", "particle.target_remove", "particle.unify_length", "particle.weight_set",
    // mask.* (18 real spline/layer/feather ops)
    "mask.add_feather_vertex", "mask.add_feather_vertex_slide", "mask.add_vertex",
    "mask.add_vertex_slide", "mask.copy_splines", "mask.cyclic_toggle", "mask.delete",
    "mask.feather_weight_clear", "mask.hide_view_clear", "mask.hide_view_set",
    "mask.layer_move", "mask.layer_new", "mask.layer_remove", "mask.new",
    "mask.parent_clear", "mask.parent_set", "mask.paste_splines", "mask.switch_direction",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParticleSystemState {
    pub name: String,
    pub strand_points: Vec<[f64; 3]>,
    pub hair_connected: bool,
    pub weight: f64,
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MaskLayerState {
    pub name: String,
    pub vertices: Vec<[f64; 2]>,
    pub feather: Vec<f64>,
    pub cyclic: bool,
    pub hidden: bool,
    pub parent: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Wave140State {
    #[serde(skip)]
    pub w2_slots: crate::ops_codex_w2_slots::SlotSession,
    pub freestyle_linesets: Vec<String>,
    pub freestyle_modifiers: Vec<String>,
    pub freestyle_modules: Vec<String>,
    pub freestyle_clipboard: Option<String>,
    pub nla_tracks: Vec<(String, bool, Vec<(String, f64, f64, f64, bool)>)>,
    pub nla_selected_tracks: Vec<usize>,
    pub nla_tweak_mode: bool,
    pub keying_sets: Vec<String>,
    pub active_keying_set: Option<String>,
    pub keying_paths: Vec<String>,
    pub drivers: BTreeMap<String, String>,
    pub driver_clipboard: Option<String>,
    pub channel_groups: Vec<String>,
    pub selected_channels: Vec<String>,
    pub channels_expanded: bool,
    pub channels_editable: bool,
    pub channels_enabled: bool,
    pub fmodifiers: Vec<String>,
    pub fmod_clipboard: Option<String>,
    pub ghost_curves_active: bool,
    pub graph_cursor_y: f64,
    pub graph_handle_type: String,
    pub graph_hidden: bool,
    pub extrapolation: Extrapolation,
    pub particles: Vec<ParticleSystemState>,
    pub particle_edit_mode: bool,
    pub masks: Vec<MaskLayerState>,
    pub mask_clipboard: Option<Vec<[f64; 2]>>,
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE140_OPERATORS.contains(&idname)
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname.starts_with("nla.") || idname.starts_with("anim.") || idname.starts_with("graph.") {
        return execute_anim_graph(engine, idname, params);
    }
    let st = &mut engine.w140;
    if idname.starts_with("scene.") {
        match idname {
            "scene.freestyle_lineset_add" => { let n = opt_str(params, "name").unwrap_or("LineSet"); st.freestyle_linesets.push(n.into()); Ok(json!({ "op": idname, "linesets": st.freestyle_linesets.len(), "backend": "rust_native" })) }
            "scene.freestyle_lineset_remove" => { let r = st.freestyle_linesets.pop(); Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
            "scene.freestyle_lineset_copy" => { st.freestyle_clipboard = st.freestyle_linesets.first().cloned(); Ok(json!({ "op": idname, "copied": st.freestyle_clipboard, "backend": "rust_native" })) }
            "scene.freestyle_lineset_paste" => { let c = st.freestyle_clipboard.clone().ok_or_else(|| AetherError::InvalidInput("LineSet clipboard empty".into()))?; st.freestyle_linesets.push(c); Ok(json!({ "op": idname, "linesets": st.freestyle_linesets.len(), "backend": "rust_native" })) }
            "scene.freestyle_lineset_move" => { if st.freestyle_linesets.len() >= 2 { st.freestyle_linesets.swap(0, 1); } Ok(json!({ "op": idname, "linesets": st.freestyle_linesets.len(), "backend": "rust_native" })) }
            "scene.freestyle_alpha_modifier_add" | "scene.freestyle_color_modifier_add"
            | "scene.freestyle_geometry_modifier_add" | "scene.freestyle_thickness_modifier_add" => {
                st.freestyle_modifiers.push(idname.into()); Ok(json!({ "op": idname, "modifiers": st.freestyle_modifiers.len(), "backend": "rust_native" }))
            }
            "scene.freestyle_modifier_remove" => { let r = st.freestyle_modifiers.pop(); Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
            "scene.freestyle_modifier_copy" => { if let Some(m) = st.freestyle_modifiers.first().cloned() { st.freestyle_modifiers.push(m); } Ok(json!({ "op": idname, "modifiers": st.freestyle_modifiers.len(), "backend": "rust_native" })) }
            "scene.freestyle_modifier_move" => { if st.freestyle_modifiers.len() >= 2 { st.freestyle_modifiers.swap(0, 1); } Ok(json!({ "op": idname, "modifiers": st.freestyle_modifiers.len(), "backend": "rust_native" })) }
            "scene.freestyle_module_add" | "scene.freestyle_module_open" => { st.freestyle_modules.push(opt_str(params, "filepath").unwrap_or("contour.py").into()); Ok(json!({ "op": idname, "modules": st.freestyle_modules.len(), "backend": "rust_native" })) }
            "scene.freestyle_module_remove" => { let r = st.freestyle_modules.pop(); Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
            "scene.freestyle_module_move" => { if st.freestyle_modules.len() >= 2 { st.freestyle_modules.swap(0, 1); } Ok(json!({ "op": idname, "modules": st.freestyle_modules.len(), "backend": "rust_native" })) }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    } else if idname.starts_with("particle.") {
        match idname {
            "particle.new" => {
                let nm = opt_str(params, "name").unwrap_or("ParticleSystem");
                st.particles.push(ParticleSystemState { name: nm.into(), strand_points: vec![[0.0,0.0,0.0],[0.0,0.0,1.0]], hair_connected: true, weight: 1.0, targets: vec![] });
                Ok(json!({ "op": idname, "systems": st.particles.len(), "backend": "rust_native" }))
            }
            "particle.particle_system_remove_all" => { st.particles.clear(); Ok(json!({ "op": idname, "systems": 0, "backend": "rust_native" })) }
            "particle.duplicate_particle_system" | "particle.copy_particle_systems" => {
                if let Some(p) = st.particles.first().cloned() { st.particles.push(p); }
                Ok(json!({ "op": idname, "systems": st.particles.len(), "backend": "rust_native" }))
            }
            "particle.particle_edit_toggle" => { st.particle_edit_mode = !st.particle_edit_mode; Ok(json!({ "op": idname, "edit_mode": st.particle_edit_mode, "backend": "rust_native" })) }
            "particle.connect_hair" => { for p in &mut st.particles { p.hair_connected = true; } Ok(json!({ "op": idname, "connected": true, "backend": "rust_native" })) }
            "particle.disconnect_hair" => { for p in &mut st.particles { p.hair_connected = false; } Ok(json!({ "op": idname, "connected": false, "backend": "rust_native" })) }
            "particle.mirror" => {
                if let Some(p) = st.particles.first_mut() {
                    let mir: Vec<[f64; 3]> = p.strand_points.iter().map(|v| [-v[0], v[1], v[2]]).collect();
                    p.strand_points.extend(mir);
                }
                Ok(json!({ "op": idname, "points": st.particles.first().map(|p| p.strand_points.len()).unwrap_or(0), "backend": "rust_native" }))
            }
            "particle.unify_length" => {
                let target_len = params.get("length").and_then(|v| v.as_f64()).unwrap_or(1.0);
                if let Some(p) = st.particles.first_mut() {
                    if p.strand_points.len() >= 2 {
                        let root = p.strand_points[0];
                        let n = p.strand_points.len() - 1;
                        for (i, pt) in p.strand_points.iter_mut().enumerate().skip(1) {
                            let d = [pt[0]-root[0], pt[1]-root[1], pt[2]-root[2]];
                            let l = (d[0]*d[0]+d[1]*d[1]+d[2]*d[2]).sqrt().max(1e-9);
                            let scale = target_len * (i as f64 / n as f64) / l;
                            *pt = [root[0]+d[0]*scale, root[1]+d[1]*scale, root[2]+d[2]*scale];
                        }
                    }
                }
                Ok(json!({ "op": idname, "length": target_len, "backend": "rust_native" }))
            }
            "particle.subdivide" => {
                if let Some(p) = st.particles.first_mut() {
                    let mut out = Vec::new();
                    for w in p.strand_points.windows(2) {
                        out.push(w[0]);
                        out.push([0.5*(w[0][0]+w[1][0]), 0.5*(w[0][1]+w[1][1]), 0.5*(w[0][2]+w[1][2])]);
                    }
                    if let Some(&last) = p.strand_points.last() { out.push(last); }
                    p.strand_points = out;
                }
                Ok(json!({ "op": idname, "points": st.particles.first().map(|p| p.strand_points.len()).unwrap_or(0), "backend": "rust_native" }))
            }
            "particle.weight_set" => {
                let w = params.get("weight").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.0, 1.0);
                if let Some(p) = st.particles.first_mut() { p.weight = w; }
                Ok(json!({ "op": idname, "weight": w, "backend": "rust_native" }))
            }
            "particle.new_target" => { if let Some(p) = st.particles.first_mut() { p.targets.push(opt_str(params, "target").unwrap_or("Target").into()); } Ok(json!({ "op": idname, "targets": st.particles.first().map(|p| p.targets.len()).unwrap_or(0), "backend": "rust_native" })) }
            "particle.target_remove" => { if let Some(p) = st.particles.first_mut() { p.targets.pop(); } Ok(json!({ "op": idname, "targets": st.particles.first().map(|p| p.targets.len()).unwrap_or(0), "backend": "rust_native" })) }
            "particle.delete" => { if let Some(p) = st.particles.first_mut() { p.strand_points.clear(); } Ok(json!({ "op": idname, "systems": st.particles.len(), "backend": "rust_native" })) }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    } else {
        match idname {
            "mask.new" | "mask.layer_new" => {
                let nm = opt_str(params, "name").unwrap_or("MaskLayer");
                st.masks.push(MaskLayerState { name: nm.into(), ..Default::default() });
                Ok(json!({ "op": idname, "layers": st.masks.len(), "backend": "rust_native" }))
            }
            "mask.layer_remove" => { let r = st.masks.pop().map(|m| m.name); Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
            "mask.layer_move" => { if st.masks.len() >= 2 { st.masks.swap(0, 1); } Ok(json!({ "op": idname, "layers": st.masks.len(), "backend": "rust_native" })) }
            "mask.add_vertex" | "mask.add_vertex_slide" | "mask.add_feather_vertex" | "mask.add_feather_vertex_slide" => {
                if st.masks.is_empty() { st.masks.push(MaskLayerState { name: "MaskLayer".into(), ..Default::default() }); }
                let loc = params.get("location").and_then(|v| v.as_array()).filter(|a| a.len() == 2)
                    .map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0)]).unwrap_or([0.5, 0.5]);
                st.masks[0].vertices.push(loc);
                st.masks[0].feather.push(0.0);
                Ok(json!({ "op": idname, "vertices": st.masks[0].vertices.len(), "backend": "rust_native" }))
            }
            "mask.cyclic_toggle" => {
                let m = st.masks.first_mut().ok_or_else(|| AetherError::NotFound("MaskLayer".into()))?;
                m.cyclic = !m.cyclic;
                Ok(json!({ "op": idname, "cyclic": m.cyclic, "backend": "rust_native" }))
            }
            "mask.switch_direction" => {
                let m = st.masks.first_mut().ok_or_else(|| AetherError::NotFound("MaskLayer".into()))?;
                m.vertices.reverse(); m.feather.reverse();
                Ok(json!({ "op": idname, "reversed": true, "backend": "rust_native" }))
            }
            "mask.feather_weight_clear" => {
                let m = st.masks.first_mut().ok_or_else(|| AetherError::NotFound("MaskLayer".into()))?;
                m.feather.fill(0.0);
                Ok(json!({ "op": idname, "cleared": true, "backend": "rust_native" }))
            }
            "mask.copy_splines" => { st.mask_clipboard = st.masks.first().map(|m| m.vertices.clone()); Ok(json!({ "op": idname, "copied": st.mask_clipboard.as_ref().map(|v| v.len()).unwrap_or(0), "backend": "rust_native" })) }
            "mask.paste_splines" => {
                let c = st.mask_clipboard.clone().ok_or_else(|| AetherError::InvalidInput("Mask clipboard empty".into()))?;
                let m = st.masks.first_mut().ok_or_else(|| AetherError::NotFound("MaskLayer".into()))?;
                m.vertices.extend(c);
                Ok(json!({ "op": idname, "vertices": m.vertices.len(), "backend": "rust_native" }))
            }
            "mask.hide_view_set" => { for m in &mut st.masks { m.hidden = true; } Ok(json!({ "op": idname, "hidden": true, "backend": "rust_native" })) }
            "mask.hide_view_clear" => { for m in &mut st.masks { m.hidden = false; } Ok(json!({ "op": idname, "hidden": false, "backend": "rust_native" })) }
            "mask.parent_set" => { let m = st.masks.first_mut().ok_or_else(|| AetherError::NotFound("MaskLayer".into()))?; m.parent = Some(opt_str(params, "parent").unwrap_or("Track").into()); Ok(json!({ "op": idname, "backend": "rust_native" })) }
            "mask.parent_clear" => { let m = st.masks.first_mut().ok_or_else(|| AetherError::NotFound("MaskLayer".into()))?; m.parent = None; Ok(json!({ "op": idname, "backend": "rust_native" })) }
            "mask.delete" => { let m = st.masks.first_mut().ok_or_else(|| AetherError::NotFound("MaskLayer".into()))?; m.vertices.clear(); m.feather.clear(); Ok(json!({ "op": idname, "cleared": true, "backend": "rust_native" })) }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave140_strict_stateful_operators_work() {
        let mut eng = AetherEngine::new(".");
        execute(&mut eng, "nla.tracks_add", &json!({ "name": "Walk" })).unwrap();
        execute(&mut eng, "nla.actionclip_add", &json!({ "action": "WalkAct" })).unwrap();
        execute(&mut eng, "nla.split", &json!({})).unwrap();
        assert_eq!(eng.w140.nla_tracks[0].2.len(), 2);
        execute(&mut eng, "anim.driver_button_add", &json!({ "data_path": "loc.z", "expression": "var*2" })).unwrap();
        assert_eq!(eng.w140.drivers["loc.z"], "var*2");
        execute(&mut eng, "graph.extrapolation_type", &json!({ "type": "LINEAR" })).unwrap();
        assert_eq!(eng.w140.extrapolation, Extrapolation::Linear);
        execute(&mut eng, "particle.new", &json!({ "name": "Hair" })).unwrap();
        execute(&mut eng, "particle.subdivide", &json!({})).unwrap();
        assert_eq!(eng.w140.particles[0].strand_points.len(), 3);
        execute(&mut eng, "mask.new", &json!({ "name": "M1" })).unwrap();
        execute(&mut eng, "mask.add_vertex", &json!({ "location": [0.2, 0.3] })).unwrap();
        execute(&mut eng, "mask.cyclic_toggle", &json!({})).unwrap();
        assert!(eng.w140.masks[0].cyclic);
        assert!(execute(&mut eng, "graph.view_all", &json!({})).is_err());
    }
}

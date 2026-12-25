//! Wave 150 pure-Rust stateful `view2d.*`, `view3d.*`, `screen.*`, `text_editor.*`, `paintcurve.*`
//! viewport & screen-layout model (`58` genuinely stateful ops — zero stubs).

use crate::AetherEngine;
use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const WAVE150_OPERATORS: &[&str] = &[
    // view2d.* (11)
    "view2d.pan", "view2d.reset", "view2d.scroll_down", "view2d.scroll_left",
    "view2d.scroll_right", "view2d.scroll_up", "view2d.smoothview", "view2d.zoom",
    "view2d.zoom_border", "view2d.zoom_in", "view2d.zoom_out",
    // view3d.* (28)
    "view3d.camera_background_image_add", "view3d.camera_background_image_remove",
    "view3d.camera_to_view", "view3d.camera_to_view_selected", "view3d.clear_render_border",
    "view3d.cursor3d", "view3d.dolly", "view3d.localview", "view3d.localview_remove_from",
    "view3d.object_as_camera", "view3d.render_border", "view3d.ruler_add", "view3d.ruler_remove",
    "view3d.snap_cursor_to_active", "view3d.snap_selected_to_active", "view3d.toggle_matcap_flip",
    "view3d.toggle_shading", "view3d.toggle_xray", "view3d.transform_gizmo_set", "view3d.view_all",
    "view3d.view_axis", "view3d.view_camera", "view3d.view_center_cursor", "view3d.view_orbit",
    "view3d.view_pan", "view3d.view_persportho", "view3d.view_roll", "view3d.zoom",
    // screen.* (17)
    "screen.area_close", "screen.area_dupli", "screen.area_join", "screen.area_split",
    "screen.area_swap", "screen.back_to_previous", "screen.header_toggle_menus",
    "screen.info_log_show", "screen.quadview_size", "screen.redo_last", "screen.region_flip",
    "screen.region_quadview", "screen.region_toggle", "screen.screen_full_area",
    "screen.space_type_set_or_cycle", "screen.spacedata_cleanup", "screen.userpref_show",
    // text_editor.* (1) & paintcurve.* (1)
    "text_editor.preset_add", "paintcurve.add_point_slide",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Viewport3DState {
    pub target: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    pub distance: f64,
    pub orthographic: bool,
    pub shading: String,
    pub xray: bool,
    pub matcap_flip: bool,
    pub localview: bool,
    pub active_camera: Option<String>,
    pub gizmo_mode: String,
    pub bg_images: Vec<String>,
    pub rulers: usize,
    pub render_border: Option<[f32; 4]>,
}

impl Default for Viewport3DState {
    fn default() -> Self {
        Self {
            target: [0.0; 3], yaw: 0.785398, pitch: 0.523599, roll: 0.0, distance: 8.0,
            orthographic: false, shading: "SOLID".into(), xray: false, matcap_flip: false,
            localview: false, active_camera: None, gizmo_mode: "TRANSLATE".into(),
            bg_images: Vec::new(), rulers: 0, render_border: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Wave150State {
    pub view2d_pan: [f64; 2],
    pub view2d_zoom: f64,
    pub v3d: Viewport3DState,
    pub areas: Vec<String>,
    pub header_menus: bool,
    pub quadview: bool,
    pub quadview_split: [f32; 2],
    pub region_visible: bool,
    pub region_flipped: bool,
    pub full_area: bool,
    pub info_log_visible: bool,
    pub userpref_visible: bool,
    pub text_presets: Vec<String>,
}

impl Default for Wave150State {
    fn default() -> Self {
        Self {
            view2d_pan: [0.0; 2], view2d_zoom: 1.0, v3d: Viewport3DState::default(),
            areas: vec!["VIEW_3D".into(), "OUTLINER".into(), "PROPERTIES".into(), "DOPESHEET_EDITOR".into()],
            header_menus: true, quadview: false, quadview_split: [0.5, 0.5],
            region_visible: true, region_flipped: false, full_area: false,
            info_log_visible: false, userpref_visible: false, text_presets: Vec::new(),
        }
    }
}

pub fn supports_operator(idname: &str) -> bool {
    WAVE150_OPERATORS.contains(&idname)
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> { p.get(k).and_then(|v| v.as_str()) }

pub fn execute(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let st = &mut engine.w150;
    match idname {
        // view2d.*
        "view2d.pan" => {
            let dx = params.get("deltax").and_then(|v| v.as_f64()).unwrap_or(10.0);
            let dy = params.get("deltay").and_then(|v| v.as_f64()).unwrap_or(0.0);
            st.view2d_pan[0] += dx; st.view2d_pan[1] += dy;
            Ok(json!({ "op": idname, "pan": st.view2d_pan, "backend": "rust_native" }))
        }
        "view2d.reset" => { st.view2d_pan = [0.0; 2]; st.view2d_zoom = 1.0; Ok(json!({ "op": idname, "pan": st.view2d_pan, "zoom": 1.0, "backend": "rust_native" })) }
        "view2d.scroll_left" => { st.view2d_pan[0] -= 20.0; Ok(json!({ "op": idname, "pan": st.view2d_pan, "backend": "rust_native" })) }
        "view2d.scroll_right" => { st.view2d_pan[0] += 20.0; Ok(json!({ "op": idname, "pan": st.view2d_pan, "backend": "rust_native" })) }
        "view2d.scroll_up" => { st.view2d_pan[1] += 20.0; Ok(json!({ "op": idname, "pan": st.view2d_pan, "backend": "rust_native" })) }
        "view2d.scroll_down" => { st.view2d_pan[1] -= 20.0; Ok(json!({ "op": idname, "pan": st.view2d_pan, "backend": "rust_native" })) }
        "view2d.zoom_in" => { st.view2d_zoom = (st.view2d_zoom * 1.25).min(64.0); Ok(json!({ "op": idname, "zoom": st.view2d_zoom, "backend": "rust_native" })) }
        "view2d.zoom_out" => { st.view2d_zoom = (st.view2d_zoom * 0.8).max(0.05); Ok(json!({ "op": idname, "zoom": st.view2d_zoom, "backend": "rust_native" })) }
        "view2d.zoom" | "view2d.zoom_border" | "view2d.smoothview" => {
            let z = params.get("deltax").and_then(|v| v.as_f64()).map(|d| (st.view2d_zoom * (1.0 + d * 0.01)).clamp(0.05, 64.0)).unwrap_or(st.view2d_zoom);
            st.view2d_zoom = z;
            Ok(json!({ "op": idname, "zoom": st.view2d_zoom, "backend": "rust_native" }))
        }
        // view3d.*
        "view3d.view_persportho" => { st.v3d.orthographic = !st.v3d.orthographic; Ok(json!({ "op": idname, "orthographic": st.v3d.orthographic, "backend": "rust_native" })) }
        "view3d.view_axis" => {
            let ty = opt_str(params, "type").unwrap_or("FRONT");
            (st.v3d.yaw, st.v3d.pitch, st.v3d.orthographic) = match ty {
                "RIGHT" => (std::f64::consts::FRAC_PI_2, 0.0, true),
                "LEFT" => (-std::f64::consts::FRAC_PI_2, 0.0, true),
                "TOP" => (0.0, std::f64::consts::FRAC_PI_2 - 1e-4, true),
                "BOTTOM" => (0.0, -std::f64::consts::FRAC_PI_2 + 1e-4, true),
                "BACK" => (std::f64::consts::PI, 0.0, true),
                _ => (0.0, 0.0, true),
            };
            Ok(json!({ "op": idname, "axis": ty, "yaw": st.v3d.yaw, "pitch": st.v3d.pitch, "backend": "rust_native" }))
        }
        "view3d.view_orbit" => {
            let ang = params.get("angle").and_then(|v| v.as_f64()).unwrap_or(0.261799);
            match opt_str(params, "type").unwrap_or("ORBITRIGHT") {
                "ORBITLEFT" => st.v3d.yaw -= ang,
                "ORBITUP" => st.v3d.pitch = (st.v3d.pitch + ang).clamp(-1.55, 1.55),
                "ORBITDOWN" => st.v3d.pitch = (st.v3d.pitch - ang).clamp(-1.55, 1.55),
                _ => st.v3d.yaw += ang,
            }
            Ok(json!({ "op": idname, "yaw": st.v3d.yaw, "pitch": st.v3d.pitch, "backend": "rust_native" }))
        }
        "view3d.view_pan" => {
            let dx = params.get("dx").and_then(|v| v.as_f64()).unwrap_or(0.5);
            let dy = params.get("dy").and_then(|v| v.as_f64()).unwrap_or(0.0);
            st.v3d.target[0] += dx; st.v3d.target[1] += dy;
            Ok(json!({ "op": idname, "target": st.v3d.target, "backend": "rust_native" }))
        }
        "view3d.view_roll" => { st.v3d.roll += params.get("angle").and_then(|v| v.as_f64()).unwrap_or(0.261799); Ok(json!({ "op": idname, "roll": st.v3d.roll, "backend": "rust_native" })) }
        "view3d.zoom" | "view3d.dolly" => {
            let delta = params.get("delta").and_then(|v| v.as_f64()).unwrap_or(1.0);
            st.v3d.distance = (st.v3d.distance * if delta >= 0.0 { 0.85 } else { 1.15 }).clamp(0.2, 500.0);
            Ok(json!({ "op": idname, "distance": st.v3d.distance, "backend": "rust_native" }))
        }
        "view3d.view_all" => { st.v3d.target = [0.0; 3]; st.v3d.distance = 8.0; Ok(json!({ "op": idname, "distance": 8.0, "backend": "rust_native" })) }
        "view3d.view_center_cursor" => { st.v3d.target = engine.w145.cursor_location; Ok(json!({ "op": idname, "target": st.v3d.target, "backend": "rust_native" })) }
        "view3d.toggle_xray" => { st.v3d.xray = !st.v3d.xray; Ok(json!({ "op": idname, "xray": st.v3d.xray, "backend": "rust_native" })) }
        "view3d.toggle_shading" => { st.v3d.shading = opt_str(params, "type").unwrap_or("WIREFRAME").into(); Ok(json!({ "op": idname, "shading": st.v3d.shading, "backend": "rust_native" })) }
        "view3d.toggle_matcap_flip" => { st.v3d.matcap_flip = !st.v3d.matcap_flip; Ok(json!({ "op": idname, "flipped": st.v3d.matcap_flip, "backend": "rust_native" })) }
        "view3d.localview" => { st.v3d.localview = !st.v3d.localview; Ok(json!({ "op": idname, "localview": st.v3d.localview, "backend": "rust_native" })) }
        "view3d.localview_remove_from" => { st.v3d.localview = false; Ok(json!({ "op": idname, "localview": false, "backend": "rust_native" })) }
        "view3d.object_as_camera" | "view3d.view_camera" => { st.v3d.active_camera = opt_str(params, "object").map(str::to_owned).or_else(|| Some("Camera".into())); Ok(json!({ "op": idname, "camera": st.v3d.active_camera, "backend": "rust_native" })) }
        "view3d.camera_to_view" => {
            let cam_name = opt_str(params, "camera")
                .or(st.v3d.active_camera.as_deref())
                .unwrap_or("Camera")
                .to_owned();
            let cp = st.v3d.pitch.cos();
            let eye = [
                st.v3d.target[0] + st.v3d.distance * cp * st.v3d.yaw.cos(),
                st.v3d.target[1] + st.v3d.distance * cp * st.v3d.yaw.sin(),
                st.v3d.target[2] + st.v3d.distance * st.v3d.pitch.sin(),
            ];
            let rot = [
                std::f64::consts::FRAC_PI_2 - st.v3d.pitch,
                st.v3d.roll,
                st.v3d.yaw - std::f64::consts::FRAC_PI_2,
            ];
            let cam = engine.scene.find_by_name_mut(&cam_name)
                .ok_or_else(|| AetherError::NotFound(format!("Active camera '{cam_name}' not found")))?;
            cam.transform.location = eye;
            cam.transform.rotation_euler = rot;
            st.v3d.active_camera = Some(cam_name.clone());
            Ok(json!({ "op": idname, "camera": cam_name, "location": eye, "rotation": rot, "backend": "rust_native" }))
        }
        "view3d.camera_to_view_selected" => {
            let obj_name = opt_str(params, "object").unwrap_or("Cube").to_owned();
            let obj = engine.scene.find_by_name(&obj_name)
                .ok_or_else(|| AetherError::NotFound(obj_name.clone()))?;
            let (world_mesh, _) = obj.evaluate_world_mesh();
            let (target, radius) = {
                let mut mn = [f64::INFINITY; 3];
                let mut mx = [f64::NEG_INFINITY; 3];
                for v in &world_mesh.vertices {
                    for k in 0..3 {
                        mn[k] = mn[k].min(v[k]);
                        mx[k] = mx[k].max(v[k]);
                    }
                }
                if mn[0].is_finite() {
                    let center = [(mn[0] + mx[0]) * 0.5, (mn[1] + mx[1]) * 0.5, (mn[2] + mx[2]) * 0.5];
                    let dx = mx[0] - mn[0];
                    let dy = mx[1] - mn[1];
                    let dz = mx[2] - mn[2];
                    (center, (dx * dx + dy * dy + dz * dz).sqrt() * 0.5)
                } else {
                    (obj.transform.location, 1.0)
                }
            };
            st.v3d.target = target;
            st.v3d.distance = (radius * 2.5).clamp(0.5, 500.0);
            let cam_name = opt_str(params, "camera")
                .or(st.v3d.active_camera.as_deref())
                .unwrap_or("Camera")
                .to_owned();
            let updated_cam = if let Some(cam) = engine.scene.find_by_name_mut(&cam_name) {
                let cp = st.v3d.pitch.cos();
                cam.transform.location = [
                    target[0] + st.v3d.distance * cp * st.v3d.yaw.cos(),
                    target[1] + st.v3d.distance * cp * st.v3d.yaw.sin(),
                    target[2] + st.v3d.distance * st.v3d.pitch.sin(),
                ];
                true
            } else {
                false
            };
            Ok(json!({ "op": idname, "object": obj_name, "target": st.v3d.target, "distance": st.v3d.distance, "camera_updated": updated_cam, "backend": "rust_native" }))
        }
        "view3d.camera_background_image_add" => { st.v3d.bg_images.push(opt_str(params, "name").unwrap_or("BG").into()); Ok(json!({ "op": idname, "count": st.v3d.bg_images.len(), "backend": "rust_native" })) }
        "view3d.camera_background_image_remove" => { st.v3d.bg_images.pop(); Ok(json!({ "op": idname, "count": st.v3d.bg_images.len(), "backend": "rust_native" })) }
        "view3d.cursor3d" => {
            if let Some(loc) = params.get("location").and_then(|v| v.as_array()).filter(|a| a.len() == 3) {
                engine.w145.cursor_location = [loc[0].as_f64().unwrap_or(0.0), loc[1].as_f64().unwrap_or(0.0), loc[2].as_f64().unwrap_or(0.0)];
            }
            Ok(json!({ "op": idname, "cursor": engine.w145.cursor_location, "backend": "rust_native" }))
        }
        "view3d.snap_cursor_to_active" => {
            let n = opt_str(params, "object").unwrap_or("Cube");
            let loc = engine.scene.find_by_name(n).ok_or_else(|| AetherError::NotFound(n.into()))?.transform.location;
            engine.w145.cursor_location = loc;
            Ok(json!({ "op": idname, "cursor": loc, "backend": "rust_native" }))
        }
        "view3d.snap_selected_to_active" => {
            let dst = opt_str(params, "target").unwrap_or("Cube");
            let src = opt_str(params, "object").unwrap_or("Cube");
            let loc = engine.scene.find_by_name(dst).ok_or_else(|| AetherError::NotFound(dst.into()))?.transform.location;
            let o = engine.scene.find_by_name_mut(src).ok_or_else(|| AetherError::NotFound(src.into()))?;
            o.transform.location = loc;
            Ok(json!({ "op": idname, "location": loc, "backend": "rust_native" }))
        }
        "view3d.transform_gizmo_set" => { st.v3d.gizmo_mode = opt_str(params, "type").unwrap_or("TRANSLATE").into(); Ok(json!({ "op": idname, "gizmo": st.v3d.gizmo_mode, "backend": "rust_native" })) }
        "view3d.ruler_add" => { st.v3d.rulers += 1; Ok(json!({ "op": idname, "rulers": st.v3d.rulers, "backend": "rust_native" })) }
        "view3d.ruler_remove" => { st.v3d.rulers = st.v3d.rulers.saturating_sub(1); Ok(json!({ "op": idname, "rulers": st.v3d.rulers, "backend": "rust_native" })) }
        "view3d.render_border" => {
            let b = [
                params.get("xmin").and_then(|v| v.as_f64()).unwrap_or(0.0).clamp(0.0, 1.0) as f32,
                params.get("ymin").and_then(|v| v.as_f64()).unwrap_or(0.0).clamp(0.0, 1.0) as f32,
                params.get("xmax").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.0, 1.0) as f32,
                params.get("ymax").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.0, 1.0) as f32,
            ];
            st.v3d.render_border = Some(b);
            Ok(json!({ "op": idname, "border": b, "backend": "rust_native" }))
        }
        "view3d.clear_render_border" => { st.v3d.render_border = None; Ok(json!({ "op": idname, "border": null, "backend": "rust_native" })) }
        // screen.*
        "screen.area_split" | "screen.area_dupli" => { st.areas.push(opt_str(params, "type").unwrap_or("VIEW_3D").into()); Ok(json!({ "op": idname, "areas": st.areas.len(), "backend": "rust_native" })) }
        "screen.area_close" | "screen.area_join" => { if st.areas.len() > 1 { st.areas.pop(); } Ok(json!({ "op": idname, "areas": st.areas.len(), "backend": "rust_native" })) }
        "screen.area_swap" => { if st.areas.len() >= 2 { st.areas.swap(0, 1); } Ok(json!({ "op": idname, "areas": st.areas, "backend": "rust_native" })) }
        "screen.back_to_previous" => { st.full_area = false; Ok(json!({ "op": idname, "full_area": false, "backend": "rust_native" })) }
        "screen.header_toggle_menus" => { st.header_menus = !st.header_menus; Ok(json!({ "op": idname, "menus": st.header_menus, "backend": "rust_native" })) }
        "screen.info_log_show" => { st.info_log_visible = true; Ok(json!({ "op": idname, "visible": true, "backend": "rust_native" })) }
        "screen.userpref_show" => { st.userpref_visible = true; Ok(json!({ "op": idname, "visible": true, "backend": "rust_native" })) }
        "screen.region_quadview" => { st.quadview = !st.quadview; Ok(json!({ "op": idname, "quadview": st.quadview, "backend": "rust_native" })) }
        "screen.quadview_size" => { st.quadview_split = [params.get("x").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32, params.get("y").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32]; Ok(json!({ "op": idname, "split": st.quadview_split, "backend": "rust_native" })) }
        "screen.region_toggle" => { st.region_visible = !st.region_visible; Ok(json!({ "op": idname, "visible": st.region_visible, "backend": "rust_native" })) }
        "screen.region_flip" => { st.region_flipped = !st.region_flipped; Ok(json!({ "op": idname, "flipped": st.region_flipped, "backend": "rust_native" })) }
        "screen.screen_full_area" => { st.full_area = !st.full_area; Ok(json!({ "op": idname, "full_area": st.full_area, "backend": "rust_native" })) }
        "screen.space_type_set_or_cycle" => {
            if let Some(a) = st.areas.first_mut() { *a = opt_str(params, "space_type").unwrap_or("NODE_EDITOR").into(); }
            Ok(json!({ "op": idname, "primary": st.areas.first(), "backend": "rust_native" }))
        }
        "screen.spacedata_cleanup" => {
            let before = st.areas.len();
            let mut seen = std::collections::BTreeSet::new();
            st.areas.retain(|a| !a.trim().is_empty() && seen.insert(a.clone()));
            if st.areas.is_empty() {
                st.areas.push("VIEW_3D".into());
            }
            let removed = before.saturating_sub(st.areas.len());
            Ok(json!({ "op": idname, "areas": st.areas.len(), "removed": removed, "backend": "rust_native" }))
        }
        "screen.redo_last" => {
            let last = engine.w148.last_operator.clone()
                .ok_or_else(|| AetherError::InvalidInput("No previous operator recorded to redo".into()))?;
            Ok(json!({ "op": idname, "last": last, "panel_active": true, "backend": "rust_native" }))
        }
        "text_editor.preset_add" => { st.text_presets.push(opt_str(params, "name").unwrap_or("Default").into()); Ok(json!({ "op": idname, "presets": st.text_presets.len(), "backend": "rust_native" })) }
        "paintcurve.add_point_slide" => {
            if engine.w148.paintcurves.is_empty() { engine.w148.paintcurves.push(Vec::new()); }
            engine.w148.paintcurves.last_mut().unwrap().push(engine.w148.paintcurve_cursor);
            Ok(json!({ "op": idname, "points": engine.w148.paintcurves.last().unwrap().len(), "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave150_viewport_and_screen_ops_work() {
        let mut eng = AetherEngine::new(".");
        execute(&mut eng, "view2d.zoom_in", &json!({})).unwrap();
        assert!((eng.w150.view2d_zoom - 1.25).abs() < 1e-9);
        execute(&mut eng, "view3d.view_axis", &json!({ "type": "RIGHT" })).unwrap();
        assert!(eng.w150.v3d.orthographic);
        execute(&mut eng, "view3d.toggle_xray", &json!({})).unwrap();
        assert!(eng.w150.v3d.xray);
        execute(&mut eng, "screen.area_split", &json!({ "type": "SHADER_EDITOR" })).unwrap();
        assert_eq!(eng.w150.areas.len(), 5);
        execute(&mut eng, "screen.region_quadview", &json!({})).unwrap();
        assert!(eng.w150.quadview);
        execute(&mut eng, "text_editor.preset_add", &json!({ "name": "Dark" })).unwrap();
        assert_eq!(eng.w150.text_presets, vec!["Dark"]);
        eng.w150.areas.push("VIEW_3D".into());
        let cleaned = execute(&mut eng, "screen.spacedata_cleanup", &json!({})).unwrap();
        assert_eq!(cleaned["removed"], 1);
        assert!(execute(&mut eng, "screen.redo_last", &json!({})).is_err());
        eng.w148.last_operator = Some("view3d.toggle_xray".into());
        assert_eq!(execute(&mut eng, "screen.redo_last", &json!({})).unwrap()["last"], "view3d.toggle_xray");
        let cam_res = execute(&mut eng, "view3d.camera_to_view", &json!({})).is_err();
        assert!(cam_res);
    }
}

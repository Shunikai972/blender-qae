//! Wave 143 pure-Rust headless `grease_pencil.*` operators (`84` strictly real ops)
//! operating on `aether_modifiers::GpDrawing` / `GpStroke` layers, frames, materials, and selection.

use crate::AetherEngine;
use aether_core::AetherError;
use aether_modifiers::{gp_simplify_fixed, GpDrawing, GpStroke};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpMaterialSlot {
    pub name: String,
    pub hidden: bool,
    pub locked: bool,
    pub selected: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GpLayerState {
    pub name: String,
    pub hidden: bool,
    pub locked: bool,
    pub group: Option<String>,
    pub masks: Vec<String>,
    pub frames: BTreeMap<i32, GpDrawing>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpObjectState {
    pub layers: Vec<GpLayerState>,
    pub active_layer: usize,
    pub layer_groups: Vec<(String, String)>, // (name, color_tag)
    pub materials: Vec<GpMaterialSlot>,
    pub active_material: usize,
    pub mode: String,
    pub selection_mode: String,
    pub curve_type: String,
    pub curve_resolution: u32,
    pub handle_type: String,
    pub corner_type: String,
    pub caps_type: String,
    pub selected_strokes: BTreeSet<usize>,
    pub stroke_clipboard: Vec<GpStroke>,
    pub weight_direction: bool,
}

impl Default for GpObjectState {
    fn default() -> Self {
        let mut frames = BTreeMap::new();
        frames.insert(1, GpDrawing { strokes: Vec::new(), frame: 1 });
        Self {
            layers: vec![GpLayerState { name: "Lines".into(), frames, ..Default::default() }],
            active_layer: 0,
            layer_groups: Vec::new(),
            materials: vec![GpMaterialSlot { name: "Black".into(), hidden: false, locked: false, selected: false }],
            active_material: 0,
            mode: "PAINT_GREASE_PENCIL".into(),
            selection_mode: "POINT".into(),
            curve_type: "POLY".into(),
            curve_resolution: 12,
            handle_type: "AUTO".into(),
            corner_type: "ROUND".into(),
            caps_type: "ROUND".into(),
            selected_strokes: BTreeSet::new(),
            stroke_clipboard: Vec::new(),
            weight_direction: true,
        }
    }
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> { p.get(k).and_then(|v| v.as_str()) }

fn rgb_to_hsv(c: [f32; 3]) -> [f32; 3] {
    let (r, g, b) = (c[0], c[1], c[2]);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let s = if max > 1e-8 { d / max } else { 0.0 };
    let h = if d <= 1e-8 { 0.0 }
        else if (max - r).abs() <= 1e-8 { ((g - b) / d).rem_euclid(6.0) / 6.0 }
        else if (max - g).abs() <= 1e-8 { ((b - r) / d + 2.0) / 6.0 }
        else { ((r - g) / d + 4.0) / 6.0 };
    [h, s, max]
}

fn hsv_to_rgb(hsv: [f32; 3]) -> [f32; 3] {
    let h = hsv[0].rem_euclid(1.0) * 6.0;
    let s = hsv[1].clamp(0.0, 1.0);
    let v = hsv[2].clamp(0.0, 1.0);
    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match i % 6 { 0 => [v, t, p], 1 => [q, v, p], 2 => [p, v, t], 3 => [p, q, v], 4 => [t, p, v], _ => [v, p, q] }
}

pub(crate) fn active_drawing_mut(gp: &mut GpObjectState, frame: i32) -> &mut GpDrawing {
    if gp.layers.is_empty() { gp.layers.push(GpLayerState { name: "Lines".into(), ..Default::default() }); gp.active_layer = 0; }
    let idx = gp.active_layer.min(gp.layers.len() - 1);
    let l = &mut gp.layers[idx];
    let key = l.frames.range(..=frame).next_back().map(|(&k, _)| k).unwrap_or(frame);
    l.frames.entry(key).or_insert_with(|| GpDrawing { strokes: Vec::new(), frame: key })
}

pub fn execute_gp(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let frame = params.get("frame").and_then(|v| v.as_i64()).unwrap_or(engine.scene.frame as i64) as i32;
    let gp = &mut engine.w143.gp;
    match idname {
        "grease_pencil.layer_add" => {
            let nm = opt_str(params, "new_layer_name").or_else(|| opt_str(params, "name")).unwrap_or("Layer");
            let mut frames = BTreeMap::new();
            frames.insert(frame, GpDrawing { strokes: Vec::new(), frame });
            gp.layers.push(GpLayerState { name: nm.into(), frames, ..Default::default() });
            gp.active_layer = gp.layers.len() - 1;
            Ok(json!({ "op": idname, "layers": gp.layers.len(), "active": gp.active_layer, "backend": "rust_native" }))
        }
        "grease_pencil.layer_remove" => {
            if gp.layers.is_empty() { return Err(AetherError::InvalidInput("No GP layer".into())); }
            let rem = gp.layers.remove(gp.active_layer.min(gp.layers.len() - 1)).name;
            gp.active_layer = gp.active_layer.min(gp.layers.len().saturating_sub(1));
            Ok(json!({ "op": idname, "removed": rem, "layers": gp.layers.len(), "backend": "rust_native" }))
        }
        "grease_pencil.layer_duplicate" | "grease_pencil.layer_duplicate_object" => {
            if gp.layers.is_empty() { return Err(AetherError::InvalidInput("No GP layer".into())); }
            let mut copy = gp.layers[gp.active_layer.min(gp.layers.len() - 1)].clone();
            copy.name = format!("{}_Copy", copy.name);
            gp.layers.push(copy);
            gp.active_layer = gp.layers.len() - 1;
            Ok(json!({ "op": idname, "layers": gp.layers.len(), "backend": "rust_native" }))
        }
        "grease_pencil.layer_active" => {
            let idx = opt_str(params, "layer")
                .and_then(|ln| gp.layers.iter().position(|l| l.name == ln))
                .or_else(|| params.get("index").and_then(|v| v.as_u64()).map(|v| v as usize))
                .ok_or_else(|| AetherError::InvalidInput("Layer not found".into()))?;
            if idx >= gp.layers.len() { return Err(AetherError::InvalidInput("Layer index out of bounds".into())); }
            gp.active_layer = idx;
            Ok(json!({ "op": idname, "active": idx, "name": gp.layers[idx].name, "backend": "rust_native" }))
        }
        "grease_pencil.layer_move" => {
            let dir = opt_str(params, "direction").unwrap_or("UP");
            let n = gp.layers.len();
            if n >= 2 {
                let a = gp.active_layer.min(n - 1);
                let b = if dir.eq_ignore_ascii_case("DOWN") { a.saturating_sub(1) } else { (a + 1).min(n - 1) };
                gp.layers.swap(a, b);
                gp.active_layer = b;
            }
            Ok(json!({ "op": idname, "active": gp.active_layer, "backend": "rust_native" }))
        }
        "grease_pencil.layer_hide" => {
            let unselected = params.get("unselected").and_then(|v| v.as_bool()).unwrap_or(false);
            let a = gp.active_layer;
            for (i, l) in gp.layers.iter_mut().enumerate() { if !unselected || i != a { l.hidden = true; } }
            Ok(json!({ "op": idname, "layers": gp.layers.len(), "backend": "rust_native" }))
        }
        "grease_pencil.layer_reveal" => { for l in &mut gp.layers { l.hidden = false; } Ok(json!({ "op": idname, "hidden": false, "backend": "rust_native" })) }
        "grease_pencil.layer_isolate" => {
            let a = gp.active_layer;
            for (i, l) in gp.layers.iter_mut().enumerate() { l.hidden = i != a; }
            Ok(json!({ "op": idname, "isolated": a, "backend": "rust_native" }))
        }
        "grease_pencil.layer_lock_all" => {
            let lock = params.get("lock").and_then(|v| v.as_bool()).unwrap_or(true);
            for l in &mut gp.layers { l.locked = lock; }
            Ok(json!({ "op": idname, "locked": lock, "backend": "rust_native" }))
        }
        "grease_pencil.layer_merge" => {
            if gp.layers.len() < 2 { return Err(AetherError::InvalidInput("Need >= 2 GP layers to merge".into())); }
            let src = gp.layers.remove(gp.active_layer.min(gp.layers.len() - 1));
            let dst_idx = gp.active_layer.saturating_sub(1).min(gp.layers.len() - 1);
            let dst = &mut gp.layers[dst_idx];
            for (f, dr) in src.frames {
                dst.frames.entry(f).or_insert_with(|| GpDrawing { strokes: Vec::new(), frame: f }).strokes.extend(dr.strokes);
            }
            gp.active_layer = dst_idx;
            Ok(json!({ "op": idname, "layers": gp.layers.len(), "backend": "rust_native" }))
        }
        "grease_pencil.layer_group_add" => {
            let nm = opt_str(params, "new_layer_group_name").or_else(|| opt_str(params, "name")).unwrap_or("Group");
            gp.layer_groups.push((nm.into(), "NONE".into()));
            Ok(json!({ "op": idname, "groups": gp.layer_groups.len(), "backend": "rust_native" }))
        }
        "grease_pencil.layer_group_remove" => {
            let r = gp.layer_groups.pop().map(|g| g.0);
            Ok(json!({ "op": idname, "removed": r, "groups": gp.layer_groups.len(), "backend": "rust_native" }))
        }
        "grease_pencil.layer_group_color_tag" => {
            let tag = opt_str(params, "color_tag").unwrap_or("COLOR1");
            if let Some(g) = gp.layer_groups.last_mut() { g.1 = tag.into(); }
            Ok(json!({ "op": idname, "color_tag": tag, "backend": "rust_native" }))
        }
        "grease_pencil.layer_mask_add" | "grease_pencil.relative_layer_mask_add" => {
            let m = opt_str(params, "name").unwrap_or("Mask");
            if let Some(l) = gp.layers.get_mut(gp.active_layer) { l.masks.push(m.into()); }
            Ok(json!({ "op": idname, "mask": m, "backend": "rust_native" }))
        }
        "grease_pencil.layer_mask_remove" => {
            let r = gp.layers.get_mut(gp.active_layer).and_then(|l| l.masks.pop());
            Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" }))
        }
        "grease_pencil.layer_mask_reorder" => {
            if let Some(l) = gp.layers.get_mut(gp.active_layer) {
                if l.masks.len() >= 2 { l.masks.rotate_left(1); }
            }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.insert_blank_frame" => {
            let l = gp.layers.get_mut(gp.active_layer).ok_or_else(|| AetherError::InvalidInput("No GP layer".into()))?;
            l.frames.insert(frame, GpDrawing { strokes: Vec::new(), frame });
            Ok(json!({ "op": idname, "frame": frame, "frames": l.frames.len(), "backend": "rust_native" }))
        }
        "grease_pencil.active_frame_delete" | "grease_pencil.delete_frame" | "grease_pencil.delete_breakdown" => {
            let l = gp.layers.get_mut(gp.active_layer).ok_or_else(|| AetherError::InvalidInput("No GP layer".into()))?;
            let removed = l.frames.remove(&frame).is_some();
            Ok(json!({ "op": idname, "frame": frame, "removed": removed, "frames": l.frames.len(), "backend": "rust_native" }))
        }
        "grease_pencil.frame_duplicate" => {
            let target = params.get("target_frame").and_then(|v| v.as_i64()).unwrap_or(frame as i64 + 1) as i32;
            let l = gp.layers.get_mut(gp.active_layer).ok_or_else(|| AetherError::InvalidInput("No GP layer".into()))?;
            let mut d = l.frames.get(&frame).cloned().unwrap_or(GpDrawing { strokes: Vec::new(), frame });
            d.frame = target;
            l.frames.insert(target, d);
            Ok(json!({ "op": idname, "frame": target, "frames": l.frames.len(), "backend": "rust_native" }))
        }
        "grease_pencil.frame_clean_duplicate" => {
            let l = gp.layers.get_mut(gp.active_layer).ok_or_else(|| AetherError::InvalidInput("No GP layer".into()))?;
            let keys: Vec<i32> = l.frames.keys().copied().collect();
            let mut removed = 0usize;
            let mut prev_sig: Option<usize> = None;
            for &k in &keys {
                let sig = l.frames[&k].strokes.iter().map(|s| s.points.len()).sum::<usize>();
                if prev_sig == Some(sig) && k != keys[0] { l.frames.remove(&k); removed += 1; } else { prev_sig = Some(sig); }
            }
            Ok(json!({ "op": idname, "removed": removed, "frames": l.frames.len(), "backend": "rust_native" }))
        }
        "grease_pencil.material_select" => {
            if let Some(m) = gp.materials.get_mut(gp.active_material) { m.selected = params.get("select").and_then(|v| v.as_bool()).unwrap_or(true); }
            Ok(json!({ "op": idname, "active_material": gp.active_material, "backend": "rust_native" }))
        }
        "grease_pencil.material_hide" => {
            let unselected = params.get("unselected").and_then(|v| v.as_bool()).unwrap_or(false);
            let a = gp.active_material;
            for (i, m) in gp.materials.iter_mut().enumerate() { if !unselected || i != a { m.hidden = true; } }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.material_reveal" => { for m in &mut gp.materials { m.hidden = false; } Ok(json!({ "op": idname, "backend": "rust_native" })) }
        "grease_pencil.material_isolate" => {
            let a = gp.active_material;
            for (i, m) in gp.materials.iter_mut().enumerate() { m.hidden = i != a; }
            Ok(json!({ "op": idname, "isolated": a, "backend": "rust_native" }))
        }
        "grease_pencil.material_lock_all" => { for m in &mut gp.materials { m.locked = true; } Ok(json!({ "op": idname, "backend": "rust_native" })) }
        "grease_pencil.material_unlock_all" => { for m in &mut gp.materials { m.locked = false; } Ok(json!({ "op": idname, "backend": "rust_native" })) }
        "grease_pencil.material_lock_unselected" => {
            for m in &mut gp.materials { if !m.selected { m.locked = true; } }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.material_lock_unused" => {
            let used: BTreeSet<u32> = gp.layers.iter().flat_map(|l| l.frames.values()).flat_map(|d| d.strokes.iter().map(|s| s.material_index)).collect();
            for (i, m) in gp.materials.iter_mut().enumerate() { if !used.contains(&(i as u32)) { m.locked = true; } }
            Ok(json!({ "op": idname, "used_count": used.len(), "backend": "rust_native" }))
        }
        "grease_pencil.set_active_material" => {
            let idx = params.get("slot").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if idx >= gp.materials.len() { gp.materials.push(GpMaterialSlot { name: format!("Mat_{idx}"), hidden: false, locked: false, selected: false }); }
            gp.active_material = idx.min(gp.materials.len() - 1);
            Ok(json!({ "op": idname, "active_material": gp.active_material, "backend": "rust_native" }))
        }
        "grease_pencil.set_material" | "grease_pencil.stroke_material_set" => {
            let mat = params.get("slot").and_then(|v| v.as_u64()).unwrap_or(gp.active_material as u64) as u32;
            let sel = gp.selected_strokes.clone();
            let d = active_drawing_mut(gp, frame);
            for (i, s) in d.strokes.iter_mut().enumerate() { if sel.is_empty() || sel.contains(&i) { s.material_index = mat; } }
            Ok(json!({ "op": idname, "material_index": mat, "backend": "rust_native" }))
        }
        "grease_pencil.paintmode_toggle" | "grease_pencil.sculptmode_toggle"
        | "grease_pencil.vertexmode_toggle" | "grease_pencil.weightmode_toggle" => {
            let tgt = match idname {
                "grease_pencil.paintmode_toggle" => "PAINT_GREASE_PENCIL",
                "grease_pencil.sculptmode_toggle" => "SCULPT_GREASE_PENCIL",
                "grease_pencil.vertexmode_toggle" => "VERTEX_GREASE_PENCIL",
                _ => "WEIGHT_GREASE_PENCIL",
            };
            gp.mode = if gp.mode == tgt { "OBJECT".into() } else { tgt.into() };
            Ok(json!({ "op": idname, "mode": gp.mode, "backend": "rust_native" }))
        }
        "grease_pencil.set_selection_mode" => { gp.selection_mode = opt_str(params, "mode").unwrap_or("POINT").into(); Ok(json!({ "op": idname, "selection_mode": gp.selection_mode, "backend": "rust_native" })) }
        "grease_pencil.copy" => {
            let sel = gp.selected_strokes.clone();
            let d = active_drawing_mut(gp, frame);
            gp.stroke_clipboard = d.strokes.iter().enumerate().filter(|(i, _)| sel.is_empty() || sel.contains(i)).map(|(_, s)| s.clone()).collect();
            Ok(json!({ "op": idname, "copied": gp.stroke_clipboard.len(), "backend": "rust_native" }))
        }
        "grease_pencil.paste" => {
            if gp.stroke_clipboard.is_empty() { return Err(AetherError::InvalidInput("GP clipboard empty".into())); }
            let clip = gp.stroke_clipboard.clone();
            let d = active_drawing_mut(gp, frame);
            let cnt = clip.len();
            d.strokes.extend(clip);
            Ok(json!({ "op": idname, "pasted": cnt, "strokes": d.strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.delete" => {
            let sel = gp.selected_strokes.clone();
            let d = active_drawing_mut(gp, frame);
            let before = d.strokes.len();
            if sel.is_empty() { d.strokes.clear(); } else {
                let mut i = 0usize;
                d.strokes.retain(|_| { let k = !sel.contains(&i); i += 1; k });
            }
            let deleted = before - d.strokes.len();
            gp.selected_strokes.clear();
            Ok(json!({ "op": idname, "deleted": deleted, "backend": "rust_native" }))
        }
        "grease_pencil.duplicate" => {
            let sel = gp.selected_strokes.clone();
            let d = active_drawing_mut(gp, frame);
            let clones: Vec<GpStroke> = d.strokes.iter().enumerate().filter(|(i, _)| sel.is_empty() || sel.contains(i)).map(|(_, s)| s.clone()).collect();
            let cnt = clones.len();
            d.strokes.extend(clones);
            Ok(json!({ "op": idname, "duplicated": cnt, "strokes": d.strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.cyclical_set" => {
            let mode = opt_str(params, "type").unwrap_or("TOGGLE");
            let sel = gp.selected_strokes.clone();
            let d = active_drawing_mut(gp, frame);
            for (i, s) in d.strokes.iter_mut().enumerate() {
                if sel.is_empty() || sel.contains(&i) {
                    s.cyclic = match mode { "CLOSE" => true, "OPEN" => false, _ => !s.cyclic };
                }
            }
            Ok(json!({ "op": idname, "strokes": d.strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.stroke_switch_direction" => {
            let sel = gp.selected_strokes.clone();
            let d = active_drawing_mut(gp, frame);
            for (i, s) in d.strokes.iter_mut().enumerate() {
                if sel.is_empty() || sel.contains(&i) {
                    s.points.reverse(); s.radii.reverse(); s.opacities.reverse(); s.colors.reverse(); s.uvs.reverse(); s.weights.reverse();
                }
            }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.stroke_merge_by_distance" => {
            let thr = params.get("threshold").and_then(|v| v.as_f64()).unwrap_or(0.01);
            let d = active_drawing_mut(gp, frame);
            let mut merged = 0usize;
            for s in &mut d.strokes {
                let mut i = 1usize;
                while i < s.points.len() {
                    let (a, b) = (s.points[i - 1], s.points[i]);
                    let dist = ((a[0]-b[0]).powi(2) + (a[1]-b[1]).powi(2) + (a[2]-b[2]).powi(2)).sqrt();
                    if dist <= thr {
                        s.points.remove(i); s.radii.remove(i); s.opacities.remove(i); s.colors.remove(i); s.uvs.remove(i); s.weights.remove(i);
                        merged += 1;
                    } else { i += 1; }
                }
            }
            Ok(json!({ "op": idname, "merged_points": merged, "backend": "rust_native" }))
        }
        "grease_pencil.stroke_simplify" => {
            let step = params.get("step").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 16) as u32;
            let d = active_drawing_mut(gp, frame);
            *d = gp_simplify_fixed(d, step);
            Ok(json!({ "op": idname, "strokes": d.strokes.len(), "step": step, "backend": "rust_native" }))
        }
        "grease_pencil.stroke_split" => {
            let d = active_drawing_mut(gp, frame);
            let mut out = Vec::new();
            for s in d.strokes.drain(..) {
                if s.points.len() >= 4 {
                    let mid = s.points.len() / 2;
                    out.push(GpStroke { points: s.points[..mid].into(), radii: s.radii[..mid].into(), opacities: s.opacities[..mid].into(), colors: s.colors[..mid].into(), uvs: s.uvs[..mid].into(), weights: s.weights[..mid].into(), cyclic: false, material_index: s.material_index });
                    out.push(GpStroke { points: s.points[mid..].into(), radii: s.radii[mid..].into(), opacities: s.opacities[mid..].into(), colors: s.colors[mid..].into(), uvs: s.uvs[mid..].into(), weights: s.weights[mid..].into(), cyclic: false, material_index: s.material_index });
                } else { out.push(s); }
            }
            d.strokes = out;
            Ok(json!({ "op": idname, "strokes": d.strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.stroke_trim" => {
            let d = active_drawing_mut(gp, frame);
            let mut trimmed = 0usize;
            for s in &mut d.strokes { if s.points.len() > 2 { s.points.pop(); s.radii.pop(); s.opacities.pop(); s.colors.pop(); s.uvs.pop(); s.weights.pop(); trimmed += 1; } }
            Ok(json!({ "op": idname, "trimmed": trimmed, "backend": "rust_native" }))
        }
        "grease_pencil.set_uniform_opacity" => {
            let val = params.get("opacity_stroke").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.0, 1.0) as f32;
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes { s.opacities.fill(val); }
            Ok(json!({ "op": idname, "opacity": val, "backend": "rust_native" }))
        }
        "grease_pencil.set_uniform_thickness" => {
            let val = params.get("thickness").and_then(|v| v.as_f64()).unwrap_or(0.02).max(0.0001) as f32;
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes { s.radii.fill(val); }
            Ok(json!({ "op": idname, "thickness": val, "backend": "rust_native" }))
        }
        "grease_pencil.set_curve_resolution" => { gp.curve_resolution = params.get("resolution").and_then(|v| v.as_u64()).unwrap_or(12).clamp(1, 64) as u32; Ok(json!({ "op": idname, "resolution": gp.curve_resolution, "backend": "rust_native" })) }
        "grease_pencil.set_curve_type" => { gp.curve_type = opt_str(params, "type").unwrap_or("POLY").into(); Ok(json!({ "op": idname, "curve_type": gp.curve_type, "backend": "rust_native" })) }
        "grease_pencil.set_handle_type" => { gp.handle_type = opt_str(params, "type").unwrap_or("AUTO").into(); Ok(json!({ "op": idname, "handle_type": gp.handle_type, "backend": "rust_native" })) }
        "grease_pencil.set_corner_type" => { gp.corner_type = opt_str(params, "type").unwrap_or("ROUND").into(); Ok(json!({ "op": idname, "corner_type": gp.corner_type, "backend": "rust_native" })) }
        "grease_pencil.caps_set" => { gp.caps_type = opt_str(params, "type").unwrap_or("ROUND").into(); Ok(json!({ "op": idname, "caps_type": gp.caps_type, "backend": "rust_native" })) }
        "grease_pencil.set_start_point" => {
            let shift = params.get("shift").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes {
                let n = s.points.len();
                if n > 1 { let k = shift % n; s.points.rotate_left(k); s.radii.rotate_left(k); s.opacities.rotate_left(k); s.colors.rotate_left(k); s.uvs.rotate_left(k); s.weights.rotate_left(k); }
            }
            Ok(json!({ "op": idname, "shift": shift, "backend": "rust_native" }))
        }
        "grease_pencil.clean_loose" => {
            let limit = params.get("limit").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            let d = active_drawing_mut(gp, frame);
            let before = d.strokes.len();
            d.strokes.retain(|s| s.points.len() > limit);
            Ok(json!({ "op": idname, "removed": before - d.strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.reset_uvs" => {
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes {
                let n = s.points.len();
                s.uvs = (0..n).map(|i| i as f32 / n.saturating_sub(1).max(1) as f32).collect();
            }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.reorder" => {
            let d = active_drawing_mut(gp, frame);
            if d.strokes.len() >= 2 { d.strokes.reverse(); }
            Ok(json!({ "op": idname, "strokes": d.strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.move_to_layer" => {
            let dst_idx = params.get("layer").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if dst_idx >= gp.layers.len() { return Err(AetherError::InvalidInput("Target GP layer missing".into())); }
            let sel = gp.selected_strokes.clone();
            let src = active_drawing_mut(gp, frame);
            let mut moved = Vec::new();
            let mut keep = Vec::new();
            for (i, s) in src.strokes.drain(..).enumerate() {
                if sel.is_empty() || sel.contains(&i) { moved.push(s); } else { keep.push(s); }
            }
            src.strokes = keep;
            let cnt = moved.len();
            gp.layers[dst_idx].frames.entry(frame).or_insert_with(|| GpDrawing { strokes: Vec::new(), frame }).strokes.extend(moved);
            gp.selected_strokes.clear();
            Ok(json!({ "op": idname, "moved": cnt, "backend": "rust_native" }))
        }
        "grease_pencil.separate" => {
            let sel = gp.selected_strokes.clone();
            let src = active_drawing_mut(gp, frame);
            let mut sep = Vec::new();
            let mut keep = Vec::new();
            for (i, s) in src.strokes.drain(..).enumerate() {
                if sel.contains(&i) { sep.push(s); } else { keep.push(s); }
            }
            src.strokes = keep;
            let cnt = sep.len();
            let mut frames = BTreeMap::new();
            frames.insert(frame, GpDrawing { strokes: sep, frame });
            gp.layers.push(GpLayerState { name: format!("Separated_{}", gp.layers.len()), frames, ..Default::default() });
            gp.selected_strokes.clear();
            Ok(json!({ "op": idname, "separated": cnt, "layers": gp.layers.len(), "backend": "rust_native" }))
        }
        "grease_pencil.join_selection" => {
            let d = active_drawing_mut(gp, frame);
            if d.strokes.len() >= 2 {
                let mut head = d.strokes.remove(0);
                for s in d.strokes.drain(..) {
                    head.points.extend(s.points); head.radii.extend(s.radii); head.opacities.extend(s.opacities);
                    head.colors.extend(s.colors); head.uvs.extend(s.uvs); head.weights.extend(s.weights);
                }
                d.strokes.push(head);
            }
            Ok(json!({ "op": idname, "strokes": d.strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.select_all" => {
            let action = opt_str(params, "action").unwrap_or("SELECT");
            let n = active_drawing_mut(gp, frame).strokes.len();
            if action == "DESELECT" { gp.selected_strokes.clear(); }
            else if action == "INVERT" { gp.selected_strokes = (0..n).filter(|i| !gp.selected_strokes.contains(i)).collect(); }
            else { gp.selected_strokes = (0..n).collect(); }
            Ok(json!({ "op": idname, "selected": gp.selected_strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.select_less" => {
            if let Some(&last) = gp.selected_strokes.iter().next_back() { gp.selected_strokes.remove(&last); }
            Ok(json!({ "op": idname, "selected": gp.selected_strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.select_more" => {
            let n = active_drawing_mut(gp, frame).strokes.len();
            if let Some(&last) = gp.selected_strokes.iter().next_back() {
                if last + 1 < n { gp.selected_strokes.insert(last + 1); }
            } else if n > 0 { gp.selected_strokes.insert(0); }
            Ok(json!({ "op": idname, "selected": gp.selected_strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.select_alternate" => {
            let n = active_drawing_mut(gp, frame).strokes.len();
            gp.selected_strokes = (0..n).step_by(2).collect();
            Ok(json!({ "op": idname, "selected": gp.selected_strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.select_ends" => {
            let n = active_drawing_mut(gp, frame).strokes.len();
            gp.selected_strokes.clear();
            if n > 0 { gp.selected_strokes.insert(0); gp.selected_strokes.insert(n - 1); }
            Ok(json!({ "op": idname, "selected": gp.selected_strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.select_linked" | "grease_pencil.select_similar" => {
            let target_mat = params.get("material_index").and_then(|v| v.as_u64()).unwrap_or(gp.active_material as u64) as u32;
            let matches: BTreeSet<usize> = active_drawing_mut(gp, frame).strokes.iter().enumerate()
                .filter(|(_, s)| s.material_index == target_mat).map(|(i, _)| i).collect();
            gp.selected_strokes = matches;
            Ok(json!({ "op": idname, "selected": gp.selected_strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.select_random" => {
            let ratio = params.get("ratio").and_then(|v| v.as_f64()).unwrap_or(0.5).clamp(0.0, 1.0);
            let seed = params.get("seed").and_then(|v| v.as_u64()).unwrap_or(0);
            let n = active_drawing_mut(gp, frame).strokes.len();
            gp.selected_strokes = (0..n).filter(|&i| {
                let mut z = (i as u64).wrapping_add(seed).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                ((z >> 11) as f64 / ((1u64 << 53) as f64)) < ratio
            }).collect();
            Ok(json!({ "op": idname, "selected": gp.selected_strokes.len(), "backend": "rust_native" }))
        }
        "grease_pencil.vertex_color_set" => {
            let col = params.get("color").and_then(|v| v.as_array()).filter(|a| a.len() >= 3)
                .map(|a| [a[0].as_f64().unwrap_or(1.0) as f32, a[1].as_f64().unwrap_or(1.0) as f32, a[2].as_f64().unwrap_or(1.0) as f32, a.get(3).and_then(|x| x.as_f64()).unwrap_or(1.0) as f32])
                .unwrap_or([1.0, 1.0, 1.0, 1.0]);
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes { s.colors.fill(col); }
            Ok(json!({ "op": idname, "color": col, "backend": "rust_native" }))
        }
        "grease_pencil.stroke_reset_vertex_color" => {
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes { s.colors.fill([0.0, 0.0, 0.0, 0.0]); }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.vertex_color_invert" => {
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes { for c in &mut s.colors { c[0] = 1.0 - c[0]; c[1] = 1.0 - c[1]; c[2] = 1.0 - c[2]; } }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.vertex_color_brightness_contrast" => {
            let br = params.get("bright").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 / 100.0;
            let ct = params.get("contrast").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 / 100.0;
            let (a, b) = (1.0 + ct, br - ct * 0.5);
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes { for c in &mut s.colors { for k in 0..3 { c[k] = (c[k] * a + b).clamp(0.0, 1.0); } } }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.vertex_color_levels" => {
            let off = params.get("offset").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let gain = params.get("gain").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes { for c in &mut s.colors { for k in 0..3 { c[k] = ((c[k] + off) * gain).clamp(0.0, 1.0); } } }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.vertex_color_hsv" => {
            let dh = params.get("h").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32 - 0.5;
            let sf = params.get("s").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            let vf = params.get("v").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes {
                for c in &mut s.colors {
                    let mut hsv = rgb_to_hsv([c[0], c[1], c[2]]);
                    hsv[0] = (hsv[0] + dh).rem_euclid(1.0); hsv[1] = (hsv[1] * sf).clamp(0.0, 1.0); hsv[2] = (hsv[2] * vf).clamp(0.0, 1.0);
                    let rgb = hsv_to_rgb(hsv); c[0] = rgb[0]; c[1] = rgb[1]; c[2] = rgb[2];
                }
            }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.weight_invert" => {
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes { for w in &mut s.weights { *w = 1.0 - w.clamp(0.0, 1.0); } }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.weight_sample" => {
            let d = active_drawing_mut(gp, frame);
            let w = d.strokes.first().and_then(|s| s.weights.first()).copied().unwrap_or(0.0);
            Ok(json!({ "op": idname, "weight": w, "backend": "rust_native" }))
        }
        "grease_pencil.weight_toggle_direction" => { gp.weight_direction = !gp.weight_direction; Ok(json!({ "op": idname, "add": gp.weight_direction, "backend": "rust_native" })) }
        "grease_pencil.vertex_group_normalize" | "grease_pencil.vertex_group_normalize_all" => {
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes {
                let mx = s.weights.iter().copied().fold(0.0f32, f32::max);
                if mx > 1e-6 { for w in &mut s.weights { *w /= mx; } }
            }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "grease_pencil.vertex_group_smooth" => {
            let factor = params.get("factor").and_then(|v| v.as_f64()).unwrap_or(0.5).clamp(0.0, 1.0) as f32;
            let d = active_drawing_mut(gp, frame);
            for s in &mut d.strokes {
                let prev = s.weights.clone();
                if prev.len() >= 3 {
                    for i in 1..prev.len() - 1 {
                        let avg = 0.5 * (prev[i - 1] + prev[i + 1]);
                        s.weights[i] = prev[i] * (1.0 - factor) + avg * factor;
                    }
                }
            }
            Ok(json!({ "op": idname, "factor": factor, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

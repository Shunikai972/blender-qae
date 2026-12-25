//! Wave 149 pure-Rust headless `clip.*` motion-tracking operators (`45` real ops).

use crate::AetherEngine;
use aether_core::AetherError;
use aether_geometry::Mesh;
use aether_math::Transform;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipTrack {
    pub name: String,
    pub markers: BTreeMap<i32, [f64; 2]>,
    pub disabled_frames: BTreeSet<i32>,
    pub bundle: [f64; 3],
    pub hidden: bool,
    pub locked: bool,
    pub selected: bool,
    pub color: [f32; 3],
    #[serde(default)]
    pub w2_settings: Option<crate::ops_codex_w2_clip::TrackSettings>,
    #[serde(default)]
    pub w2_marker_windows: BTreeMap<i32,crate::ops_codex_w2_clip::MarkerWindow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipState {
    pub active_clip: String,
    pub mode: String,
    pub tracking_objects: Vec<String>,
    pub tracks: Vec<ClipTrack>,
    pub track_clipboard: Vec<ClipTrack>,
    pub plane_tracks: Vec<String>,
    pub stabilized_tracks: BTreeSet<String>,
    pub stabilized_rot_tracks: BTreeSet<String>,
    pub origin: [f64; 3],
    pub solution_scale: f64,
    pub solved: bool,
    pub selection_locked: bool,
    pub filter_text: String,
    #[serde(default)]
    pub w2_active_track: Option<String>,
    #[serde(default="default_frame_start")]
    pub w2_frame_start: i32,
    #[serde(skip)]
    pub w2_history: crate::ops_codex_w2_clip::ClipHistory,
    #[serde(skip)]
    pub w2_media: Option<crate::ops_codex_w2_clip_media::ClipMedia>,
}

fn default_frame_start()->i32{1}

impl Default for ClipState {
    fn default() -> Self {
        Self {
            active_clip: "Clip".into(),
            mode: "TRACKING".into(),
            tracking_objects: vec!["Camera".into()],
            tracks: Vec::new(),
            track_clipboard: Vec::new(),
            plane_tracks: Vec::new(),
            stabilized_tracks: BTreeSet::new(),
            stabilized_rot_tracks: BTreeSet::new(),
            origin: [0.0; 3],
            solution_scale: 1.0,
            solved: false,
            selection_locked: false,
            filter_text: String::new(),
            w2_active_track: None,
            w2_frame_start: 1,
            w2_history: Default::default(),
            w2_media: None,
        }
    }
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> { p.get(k).and_then(|v| v.as_str()) }

pub fn execute_clip(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let frame = params.get("frame").and_then(|v| v.as_i64()).unwrap_or(engine.scene.frame as i64) as i32;
    let st = &mut engine.w149.clip;
    match idname {
        "clip.add_marker" => {
            let loc = params.get("location").and_then(|v| v.as_array()).filter(|a| a.len() >= 2)
                .map(|a| [a[0].as_f64().unwrap_or(0.5), a[1].as_f64().unwrap_or(0.5)])
                .unwrap_or([0.5, 0.5]);
            let name = opt_str(params, "name").map(str::to_owned).unwrap_or_else(|| format!("Track.{}", st.tracks.len() + 1));
            let mut markers = BTreeMap::new();
            markers.insert(frame, loc);
            // Optional explicit, RNA-validated track/marker settings; do not
            // invent image-space defaults when no footage dimensions are available.
            let settings=params.get("track_settings").map(|v|serde_json::from_value::<crate::ops_codex_w2_clip::TrackSettings>(v.clone()).map_err(|e|AetherError::InvalidInput(e.to_string()))).transpose()?;
            if let Some(s)=&settings{s.validate()?;}
            let win=params.get("marker_window").map(|v|serde_json::from_value::<crate::ops_codex_w2_clip::MarkerWindow>(v.clone()).map_err(|e|AetherError::InvalidInput(e.to_string()))).transpose()?;
            if let Some(w)=&win{w.validate()?;}
            let windows=win.map(|w|BTreeMap::from([(frame,w)])).unwrap_or_default();
            if st.tracks.iter().any(|t|t.name==name){return Err(AetherError::InvalidInput("Duplicate tracking name".into()))}
            st.w2_active_track=Some(name.clone());
            st.tracks.push(ClipTrack { name, markers, disabled_frames: BTreeSet::new(), bundle: [loc[0] - 0.5, loc[1] - 0.5, 0.0], hidden: false, locked: false, selected: true, color: [1.0, 0.5, 0.0],w2_settings:settings,w2_marker_windows:windows });
            Ok(json!({ "op": idname, "tracks": st.tracks.len(), "backend": "rust_native" }))
        }
        "clip.delete_marker" => {
            let mut rem = 0usize;
            for t in &mut st.tracks { if t.selected && t.markers.remove(&frame).is_some() { t.w2_marker_windows.remove(&frame); rem += 1; } }
            Ok(json!({ "op": idname, "removed": rem, "backend": "rust_native" }))
        }
        "clip.delete_track" => {
            let b = st.tracks.len();
            st.tracks.retain(|t| !t.selected);
            Ok(json!({ "op": idname, "removed": b - st.tracks.len(), "backend": "rust_native" }))
        }
        "clip.clean_tracks" => {
            let min_frames = params.get("frames").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            let b = st.tracks.len();
            st.tracks.retain(|t| t.markers.len() >= min_frames);
            Ok(json!({ "op": idname, "removed": b - st.tracks.len(), "backend": "rust_native" }))
        }
        "clip.copy_tracks" => {
            st.track_clipboard = st.tracks.iter().filter(|t| t.selected).cloned().collect();
            Ok(json!({ "op": idname, "copied": st.track_clipboard.len(), "backend": "rust_native" }))
        }
        "clip.paste_tracks" => {
            let c = st.track_clipboard.clone();
            let n = c.len();
            st.tracks.extend(c);
            Ok(json!({ "op": idname, "pasted": n, "tracks": st.tracks.len(), "backend": "rust_native" }))
        }
        "clip.hide_tracks" => { for t in &mut st.tracks { if t.selected { t.hidden = true; } } Ok(json!({ "op": idname, "backend": "rust_native" })) }
        "clip.hide_tracks_clear" => { for t in &mut st.tracks { t.hidden = false; } Ok(json!({ "op": idname, "backend": "rust_native" })) }
        "clip.lock_tracks" => {
            let lock = params.get("action").and_then(|v| v.as_str()).map(|s| s != "UNLOCK").unwrap_or(true);
            for t in &mut st.tracks { if t.selected { t.locked = lock; } }
            Ok(json!({ "op": idname, "locked": lock, "backend": "rust_native" }))
        }
        "clip.lock_selection_toggle" => { st.selection_locked = !st.selection_locked; Ok(json!({ "op": idname, "locked": st.selection_locked, "backend": "rust_native" })) }
        "clip.select" => {
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if let Some(t) = st.tracks.get_mut(idx) { t.selected = true; st.w2_active_track=Some(t.name.clone()); }
            Ok(json!({ "op": idname, "selected": st.tracks.iter().filter(|t| t.selected).count(), "backend": "rust_native" }))
        }
        "clip.select_all" => {
            let act = opt_str(params, "action").unwrap_or("SELECT");
            for t in &mut st.tracks {
                t.selected = match act { "DESELECT" => false, "INVERT" => !t.selected, _ => true };
            }
            Ok(json!({ "op": idname, "selected": st.tracks.iter().filter(|t| t.selected).count(), "backend": "rust_native" }))
        }
        "clip.select_grouped" => {
            let col = st.tracks.iter().find(|t| t.selected).map(|t| t.color);
            if let Some(c) = col { for t in &mut st.tracks { if t.color == c { t.selected = true; } } }
            Ok(json!({ "op": idname, "selected": st.tracks.iter().filter(|t| t.selected).count(), "backend": "rust_native" }))
        }
        "clip.average_tracks" | "clip.join_tracks" => {
            let sel: Vec<ClipTrack> = st.tracks.iter().filter(|t| t.selected).cloned().collect();
            if sel.len() < 2 { return Err(AetherError::InvalidInput("Need >= 2 selected tracks".into())); }
            let mut merged = sel[0].clone();
            if idname == "clip.average_tracks" {
                let mut sums: BTreeMap<i32, ([f64; 2], usize)> = BTreeMap::new();
                for t in &sel { for (&f, &p) in &t.markers { let e = sums.entry(f).or_insert(([0.0; 2], 0)); e.0[0] += p[0]; e.0[1] += p[1]; e.1 += 1; } }
                merged.markers = sums.into_iter().map(|(f, (s, c))| (f, [s[0] / c as f64, s[1] / c as f64])).collect();
                merged.name = "AveragedTrack".into();
            } else {
                for t in &sel[1..] { merged.markers.extend(t.markers.iter().map(|(&k, &v)| (k, v))); }
                st.tracks.retain(|t| !t.selected);
            }
            // Legacy merge algorithms do not preserve per-frame pattern/search windows.
            merged.w2_marker_windows.clear();
            st.tracks.push(merged);
            Ok(json!({ "op": idname, "tracks": st.tracks.len(), "backend": "rust_native" }))
        }
        "clip.bundles_to_mesh" => {
            let pts: Vec<[f64; 3]> = st.tracks.iter().filter(|t| t.selected || st.tracks.len() <= 64).map(|t| t.bundle).collect();
            let nv = pts.len();
            let id = engine.scene.add_object("Bundles", Mesh::new("Bundles", pts, vec![]), Transform::default());
            Ok(json!({ "op": idname, "object_id": id.to_string(), "vertices": nv, "backend": "rust_native" }))
        }
        "clip.track_to_empty" => {
            let loc = st.tracks.iter().find(|t| t.selected).map(|t| t.bundle).unwrap_or([0.0; 3]);
            let id = engine.scene.add_object("TrackEmpty", Mesh::create_box("TrackEmpty", [0.1, 0.1, 0.1]), Transform { location: loc, ..Default::default() });
            if let Some(o) = engine.scene.objects.get_mut(&id) { o.object_type = "EMPTY".into(); }
            Ok(json!({ "op": idname, "object_id": id.to_string(), "location": loc, "backend": "rust_native" }))
        }
        "clip.tracking_object_new" => { let n = opt_str(params, "name").unwrap_or("Object"); st.tracking_objects.push(n.into()); Ok(json!({ "op": idname, "objects": st.tracking_objects.len(), "backend": "rust_native" })) }
        "clip.tracking_object_remove" => { let r = if st.tracking_objects.len() > 1 { st.tracking_objects.pop() } else { None }; Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" })) }
        "clip.set_origin" => {
            st.origin = st.tracks.iter().find(|t| t.selected).map(|t| t.bundle).unwrap_or([0.0; 3]);
            for t in &mut st.tracks { for k in 0..3 { t.bundle[k] -= st.origin[k]; } }
            Ok(json!({ "op": idname, "origin": st.origin, "backend": "rust_native" }))
        }
        "clip.set_scale" | "clip.set_solution_scale" => {
            let s = params.get("distance").or_else(|| params.get("scale")).and_then(|v| v.as_f64()).unwrap_or(1.0).max(1e-6);
            st.solution_scale = s;
            Ok(json!({ "op": idname, "scale": s, "backend": "rust_native" }))
        }
        "clip.apply_solution_scale" => {
            let s = st.solution_scale;
            for t in &mut st.tracks { for c in &mut t.bundle { *c *= s; } }
            st.solution_scale = 1.0;
            Ok(json!({ "op": idname, "applied_scale": s, "backend": "rust_native" }))
        }
        "clip.solve_camera" => {
            st.solved = !st.tracks.is_empty();
            Ok(json!({ "op": idname, "solved": st.solved, "track_count": st.tracks.len(), "backend": "rust_native" }))
        }
        "clip.clear_solution" => { st.solved = false; Ok(json!({ "op": idname, "solved": false, "backend": "rust_native" })) }
        "clip.clear_track_path" => {
            for t in &mut st.tracks { if t.selected { t.markers.retain(|&f, _| f == frame); t.w2_marker_windows.retain(|&f,_|f==frame); } }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "clip.disable_markers" => {
            let mut cnt = 0usize;
            for t in &mut st.tracks { if t.selected { t.disabled_frames.insert(frame); cnt += 1; } }
            Ok(json!({ "op": idname, "disabled": cnt, "backend": "rust_native" }))
        }
        "clip.set_scene_frames" => {
            let mut s = i32::MAX; let mut e = i32::MIN;
            for t in &st.tracks { for &f in t.markers.keys() { s = s.min(f); e = e.max(f); } }
            if s <= e { engine.w139.preview_range = (s, e); }
            Ok(json!({ "op": idname, "range": engine.w139.preview_range, "backend": "rust_native" }))
        }
        "clip.frame_jump" => {
            let pos = opt_str(params, "position").unwrap_or("START");
            engine.scene.frame = match pos { "END" => engine.w139.preview_range.1.max(1) as f64, _ => engine.w139.preview_range.0.max(1) as f64 };
            Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" }))
        }
        "clip.change_frame" => { engine.scene.frame = frame as f64; Ok(json!({ "op": idname, "frame": engine.scene.frame, "backend": "rust_native" })) }
        "clip.keyframe_insert" => { for t in &mut st.tracks { if t.selected { t.markers.entry(frame).or_insert([0.5, 0.5]); } } Ok(json!({ "op": idname, "frame": frame, "backend": "rust_native" })) }
        "clip.keyframe_delete" => { for t in &mut st.tracks { if t.selected { t.markers.remove(&frame); t.w2_marker_windows.remove(&frame); } } Ok(json!({ "op": idname, "frame": frame, "backend": "rust_native" })) }
        "clip.stabilize_2d_add" => { for t in &st.tracks { if t.selected { st.stabilized_tracks.insert(t.name.clone()); } } Ok(json!({ "op": idname, "count": st.stabilized_tracks.len(), "backend": "rust_native" })) }
        "clip.stabilize_2d_remove" => { st.stabilized_tracks.retain(|n| !st.tracks.iter().any(|t| t.selected && t.name == *n)); Ok(json!({ "op": idname, "count": st.stabilized_tracks.len(), "backend": "rust_native" })) }
        "clip.stabilize_2d_rotation_add" => { for t in &st.tracks { if t.selected { st.stabilized_rot_tracks.insert(t.name.clone()); } } Ok(json!({ "op": idname, "count": st.stabilized_rot_tracks.len(), "backend": "rust_native" })) }
        "clip.stabilize_2d_rotation_remove" => { st.stabilized_rot_tracks.retain(|n| !st.tracks.iter().any(|t| t.selected && t.name == *n)); Ok(json!({ "op": idname, "count": st.stabilized_rot_tracks.len(), "backend": "rust_native" })) }
        "clip.stabilize_2d_select" => { for t in &mut st.tracks { t.selected = st.stabilized_tracks.contains(&t.name); } Ok(json!({ "op": idname, "backend": "rust_native" })) }
        "clip.stabilize_2d_rotation_select" => { for t in &mut st.tracks { t.selected = st.stabilized_rot_tracks.contains(&t.name); } Ok(json!({ "op": idname, "backend": "rust_native" })) }
        "clip.mode_set" => { st.mode = opt_str(params, "mode").unwrap_or("TRACKING").into(); Ok(json!({ "op": idname, "mode": st.mode, "backend": "rust_native" })) }
        "clip.filter_tracks" => { st.filter_text = opt_str(params, "text").unwrap_or("").into(); Ok(json!({ "op": idname, "filter": st.filter_text, "backend": "rust_native" })) }
        "clip.create_plane_track" => { st.plane_tracks.push(format!("PlaneTrack_{}", st.plane_tracks.len() + 1)); Ok(json!({ "op": idname, "plane_tracks": st.plane_tracks.len(), "backend": "rust_native" })) }
        "clip.track_copy_color" => { if let Some(c) = st.tracks.iter().find(|t| t.selected).map(|t| t.color) { for t in &mut st.tracks { if t.selected { t.color = c; } } } Ok(json!({ "op": idname, "backend": "rust_native" })) }
        "clip.set_active_clip" => {
            let name=opt_str(params,"clip").unwrap_or("Clip");
            if st.w2_media.is_some() && name!=st.active_clip {
                return Err(AetherError::InvalidInput("Native active movieclip source requires clip.open with explicit replace:true".into()));
            }
            st.active_clip=name.into();
            Ok(json!({ "op": idname, "clip": st.active_clip, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

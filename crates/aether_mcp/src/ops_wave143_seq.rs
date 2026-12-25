//! Wave 143 pure-Rust headless `sequencer.*` operators (`44` strictly real ops)
//! mutating `engine.sequencer` (`SequenceTimeline`) and per-strip modifiers/retiming/text state.

use crate::AetherEngine;
use aether_core::AetherError;
use aether_sequencer::{Strip, StripKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SeqState {
    pub strip_modifiers: BTreeMap<String, Vec<String>>,
    pub active_modifier: BTreeMap<String, usize>,
    pub color_tags: BTreeMap<String, String>,
    pub proxies_enabled: BTreeSet<String>,
    pub proxy_rebuilt_count: usize,
    pub connections: Vec<(String, String)>,
    pub metas: BTreeMap<String, Vec<Strip>>,
    pub meta_open: Option<String>,
    pub channel_names: BTreeMap<u32, String>,
    pub fades: BTreeMap<String, (f32, f32)>,
    pub retiming_visible: bool,
    pub retiming_keys: BTreeMap<String, Vec<i32>>,
    pub selected_strips: BTreeSet<String>,
    #[serde(default)]
    pub selected_left_handles: BTreeSet<String>,
    #[serde(default)]
    pub selected_right_handles: BTreeSet<String>,
    #[serde(skip)]
    pub w2_history: crate::ops_codex_w2_timeline::TimelineHistory,
    #[serde(skip)]
    pub w2_movies: crate::ops_codex_w2_movie::MovieRegistry,
    pub frame_range: (i32, i32),
    pub text_edit_mode: bool,
    pub text_content: String,
    pub text_cursor: usize,
    pub text_all_selected: bool,
    pub text_clipboard: String,
}

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> { p.get(k).and_then(|v| v.as_str()) }

pub fn execute_seq(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let strip_name = opt_str(params, "strip")
        .map(str::to_owned)
        .or_else(|| engine.sequencer.strips.first().map(|s| s.name.clone()));
    let seq = &mut engine.w143.seq;
    match idname {
        "sequencer.strip_modifier_add" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let ty = opt_str(params, "type").unwrap_or("COLOR_BALANCE");
            let list = seq.strip_modifiers.entry(sn).or_default();
            list.push(ty.into());
            Ok(json!({ "op": idname, "modifiers": list, "backend": "rust_native" }))
        }
        "sequencer.strip_modifier_remove" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let r = seq.strip_modifiers.entry(sn).or_default().pop();
            Ok(json!({ "op": idname, "removed": r, "backend": "rust_native" }))
        }
        "sequencer.strip_modifier_copy" | "sequencer.strip_modifier_duplicate" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let list = seq.strip_modifiers.entry(sn).or_default();
            if let Some(m) = list.first().cloned() { list.push(m); }
            Ok(json!({ "op": idname, "modifiers": list.len(), "backend": "rust_native" }))
        }
        "sequencer.strip_modifier_move" | "sequencer.strip_modifier_move_to_index" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let list = seq.strip_modifiers.entry(sn).or_default();
            let n = list.len();
            if n >= 2 {
                let from = params.get("from").and_then(|v| v.as_u64()).unwrap_or(0).min(n as u64 - 1) as usize;
                let to = params.get("index").and_then(|v| v.as_u64()).unwrap_or(1).min(n as u64 - 1) as usize;
                let m = list.remove(from);
                list.insert(to, m);
            }
            Ok(json!({ "op": idname, "modifiers": list, "backend": "rust_native" }))
        }
        "sequencer.strip_modifier_set_active" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let idx = params.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            seq.active_modifier.insert(sn, idx);
            Ok(json!({ "op": idname, "active_index": idx, "backend": "rust_native" }))
        }
        "sequencer.strip_color_tag_set" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let tag = opt_str(params, "color").unwrap_or("COLOR_01");
            seq.color_tags.insert(sn, tag.into());
            Ok(json!({ "op": idname, "color_tag": tag, "backend": "rust_native" }))
        }
        "sequencer.strip_transform_clear" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            if let Some(s) = engine.sequencer.strips.iter_mut().find(|s| s.name == sn) { s.opacity = 1.0; }
            Ok(json!({ "op": idname, "opacity": 1.0, "backend": "rust_native" }))
        }
        "sequencer.fades_add" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let dur = params.get("duration_seconds").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
            seq.fades.insert(sn, (dur, dur));
            Ok(json!({ "op": idname, "fade_seconds": dur, "backend": "rust_native" }))
        }
        "sequencer.fades_clear" => {
            if let Some(sn) = strip_name { seq.fades.remove(&sn); } else { seq.fades.clear(); }
            Ok(json!({ "op": idname, "fades": seq.fades.len(), "backend": "rust_native" }))
        }
        "sequencer.rename_channel" => {
            let ch = params.get("channel").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
            let name = opt_str(params, "name").unwrap_or("Channel");
            seq.channel_names.insert(ch, name.into());
            Ok(json!({ "op": idname, "channel": ch, "name": name, "backend": "rust_native" }))
        }
        "sequencer.enable_proxies" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            seq.proxies_enabled.insert(sn);
            Ok(json!({ "op": idname, "proxies": seq.proxies_enabled.len(), "backend": "rust_native" }))
        }
        "sequencer.rebuild_proxy" => {
            seq.proxy_rebuilt_count += seq.proxies_enabled.len().max(1);
            Ok(json!({ "op": idname, "rebuilt": seq.proxy_rebuilt_count, "backend": "rust_native" }))
        }
        "sequencer.connect" => {
            let a = opt_str(params, "from").ok_or_else(|| AetherError::InvalidInput("requires 'from'".into()))?;
            let b = opt_str(params, "to").ok_or_else(|| AetherError::InvalidInput("requires 'to'".into()))?;
            seq.connections.push((a.into(), b.into()));
            Ok(json!({ "op": idname, "connections": seq.connections.len(), "backend": "rust_native" }))
        }
        "sequencer.disconnect" => {
            let before = seq.connections.len();
            if let Some(s) = strip_name { seq.connections.retain(|(a, b)| a != &s && b != &s); }
            Ok(json!({ "op": idname, "removed": before - seq.connections.len(), "backend": "rust_native" }))
        }
        "sequencer.meta_make" => {
            if engine.sequencer.strips.is_empty() { return Err(AetherError::InvalidInput("No strips to group".into())); }
            let nm = opt_str(params, "name").unwrap_or("MetaStrip");
            let children = std::mem::take(&mut engine.sequencer.strips);
            let start = children.iter().map(|s| s.frame_start).min().unwrap_or(1);
            let end = children.iter().map(|s| s.frame_end()).max().unwrap_or(start + 1);
            let ch = children.first().map(|s| s.channel).unwrap_or(1);
            seq.metas.insert(nm.into(), children);
            engine.sequencer.strips.push(Strip { name: nm.into(), kind: StripKind::Scene, channel: ch, frame_start: start, frame_duration: (end - start).max(1), opacity: 1.0, source_ref: format!("meta:{nm}"), muted: false, locked: false });
            Ok(json!({ "op": idname, "meta": nm, "backend": "rust_native" }))
        }
        "sequencer.meta_separate" => {
            let nm = strip_name.ok_or_else(|| AetherError::NotFound("MetaStrip".into()))?;
            let children = seq.metas.remove(&nm).ok_or_else(|| AetherError::NotFound(nm.clone()))?;
            engine.sequencer.strips.retain(|s| s.name != nm);
            let cnt = children.len();
            engine.sequencer.strips.extend(children);
            Ok(json!({ "op": idname, "expanded": cnt, "backend": "rust_native" }))
        }
        "sequencer.meta_toggle" => {
            seq.meta_open = if seq.meta_open.is_some() { None } else { strip_name };
            Ok(json!({ "op": idname, "meta_open": seq.meta_open, "backend": "rust_native" }))
        }
        "sequencer.offset_clear" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            if let Some(s) = engine.sequencer.strips.iter_mut().find(|s| s.name == sn) { s.frame_start = 1; }
            Ok(json!({ "op": idname, "frame_start": 1, "backend": "rust_native" }))
        }
        "sequencer.change_path" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let fp = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("requires 'filepath'".into()))?;
            if let Some(s) = engine.sequencer.strips.iter_mut().find(|s| s.name == sn) { s.source_ref = fp.into(); }
            Ok(json!({ "op": idname, "source_ref": fp, "backend": "rust_native" }))
        }
        "sequencer.change_effect_type" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let ty = opt_str(params, "type").unwrap_or("CROSS");
            if let Some(s) = engine.sequencer.strips.iter_mut().find(|s| s.name == sn) {
                s.kind = match ty { "IMAGE" => StripKind::Image, "COLOR" => StripKind::Color, "AUDIO" => StripKind::Audio, "SCENE" => StripKind::Scene, _ => StripKind::Crossfade };
            }
            Ok(json!({ "op": idname, "type": ty, "backend": "rust_native" }))
        }
        "sequencer.scene_frame_range_update" | "sequencer.set_range_to_strips" => {
            let start = engine.sequencer.strips.iter().map(|s| s.frame_start).min().unwrap_or(1);
            let end = engine.sequencer.strips.iter().map(|s| s.frame_end()).max().unwrap_or(start + 1);
            seq.frame_range = (start, end);
            Ok(json!({ "op": idname, "frame_start": start, "frame_end": end, "backend": "rust_native" }))
        }
        "sequencer.retiming_show" => { seq.retiming_visible = !seq.retiming_visible; Ok(json!({ "op": idname, "visible": seq.retiming_visible, "backend": "rust_native" })) }
        "sequencer.retiming_key_add" | "sequencer.retiming_freeze_frame_add" | "sequencer.retiming_transition_add" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let f = params.get("frame").and_then(|v| v.as_i64()).unwrap_or(engine.scene.frame as i64) as i32;
            let keys = seq.retiming_keys.entry(sn).or_default();
            if !keys.contains(&f) { keys.push(f); keys.sort_unstable(); }
            Ok(json!({ "op": idname, "keys": keys, "backend": "rust_native" }))
        }
        "sequencer.retiming_key_delete" => {
            let sn = strip_name.ok_or_else(|| AetherError::NotFound("Strip".into()))?;
            let f = params.get("frame").and_then(|v| v.as_i64()).unwrap_or(engine.scene.frame as i64) as i32;
            let keys = seq.retiming_keys.entry(sn).or_default();
            keys.retain(|&k| k != f);
            Ok(json!({ "op": idname, "keys": keys, "backend": "rust_native" }))
        }
        "sequencer.retiming_reset" => {
            if let Some(sn) = strip_name { seq.retiming_keys.remove(&sn); }
            Ok(json!({ "op": idname, "backend": "rust_native" }))
        }
        "sequencer.select_linked" => {
            if let Some(sn) = strip_name { seq.selected_strips.insert(sn); }
            Ok(json!({ "op": idname, "selected": seq.selected_strips.len(), "backend": "rust_native" }))
        }
        "sequencer.select_side_of_frame" | "sequencer.select_side" => {
            let f = params.get("frame").and_then(|v| v.as_i64()).unwrap_or(engine.scene.frame as i64) as i32;
            let side = opt_str(params, "side").unwrap_or("RIGHT");
            seq.selected_strips = engine.sequencer.strips.iter()
                .filter(|s| if side == "LEFT" { s.frame_start < f } else { s.frame_start >= f })
                .map(|s| s.name.clone()).collect();
            Ok(json!({ "op": idname, "selected": seq.selected_strips.len(), "backend": "rust_native" }))
        }
        "sequencer.select_grouped" => {
            let target_ch = engine.sequencer.strips.first().map(|s| s.channel).unwrap_or(1);
            seq.selected_strips = engine.sequencer.strips.iter().filter(|s| s.channel == target_ch).map(|s| s.name.clone()).collect();
            Ok(json!({ "op": idname, "selected": seq.selected_strips.len(), "backend": "rust_native" }))
        }
        "sequencer.text_edit_mode_toggle" => { seq.text_edit_mode = !seq.text_edit_mode; Ok(json!({ "op": idname, "active": seq.text_edit_mode, "backend": "rust_native" })) }
        "sequencer.text_insert" => {
            let txt = opt_str(params, "string").unwrap_or("");
            let pos = seq.text_cursor.min(seq.text_content.len());
            seq.text_content.insert_str(pos, txt);
            seq.text_cursor = pos + txt.len();
            Ok(json!({ "op": idname, "text": seq.text_content, "cursor": seq.text_cursor, "backend": "rust_native" }))
        }
        "sequencer.text_line_break" => {
            let pos = seq.text_cursor.min(seq.text_content.len());
            seq.text_content.insert(pos, '\n');
            seq.text_cursor = pos + 1;
            Ok(json!({ "op": idname, "text": seq.text_content, "backend": "rust_native" }))
        }
        "sequencer.text_delete" => {
            if seq.text_all_selected { seq.text_content.clear(); seq.text_cursor = 0; seq.text_all_selected = false; }
            else if seq.text_cursor > 0 && seq.text_cursor <= seq.text_content.len() {
                seq.text_content.remove(seq.text_cursor - 1);
                seq.text_cursor -= 1;
            }
            Ok(json!({ "op": idname, "text": seq.text_content, "backend": "rust_native" }))
        }
        "sequencer.text_cursor_move" => {
            let ty = opt_str(params, "type").unwrap_or("NEXT_CHARACTER");
            seq.text_cursor = match ty {
                "LINE_BEGIN" | "TEXT_BEGIN" => 0,
                "LINE_END" | "TEXT_END" => seq.text_content.len(),
                "PREVIOUS_CHARACTER" => seq.text_cursor.saturating_sub(1),
                _ => (seq.text_cursor + 1).min(seq.text_content.len()),
            };
            Ok(json!({ "op": idname, "cursor": seq.text_cursor, "backend": "rust_native" }))
        }
        "sequencer.text_select_all" => { seq.text_all_selected = true; Ok(json!({ "op": idname, "all": true, "backend": "rust_native" })) }
        "sequencer.text_deselect_all" => { seq.text_all_selected = false; Ok(json!({ "op": idname, "all": false, "backend": "rust_native" })) }
        "sequencer.text_edit_copy" => { seq.text_clipboard = seq.text_content.clone(); Ok(json!({ "op": idname, "len": seq.text_clipboard.len(), "backend": "rust_native" })) }
        "sequencer.text_edit_cut" => { seq.text_clipboard = std::mem::take(&mut seq.text_content); seq.text_cursor = 0; Ok(json!({ "op": idname, "len": seq.text_clipboard.len(), "backend": "rust_native" })) }
        "sequencer.text_edit_paste" => {
            let pos = seq.text_cursor.min(seq.text_content.len());
            let clip = seq.text_clipboard.clone();
            seq.text_content.insert_str(pos, &clip);
            seq.text_cursor = pos + clip.len();
            Ok(json!({ "op": idname, "text": seq.text_content, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
    }
}

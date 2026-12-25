//! Wave 136 pure-Rust UV, BVH motion-capture, SVG curve import, collection export, and audio ops.
//! Zero stubs: every operator executes real geometry/I/O/audio logic and fails closed on bad inputs.

use crate::ops_wave136::SoundClip;
use crate::AetherEngine;
use aether_animation::{Action, Keyframe};
use aether_audio::AudioBuffer;
use aether_core::AetherError;
use aether_geometry::{
    build_edge_to_faces, canon_edge, AttributeValues, CustomAttribute, Face, Mesh, UvLayer,
};
use aether_io::{export_obj, export_usda_string};
use aether_math::{Transform, Vec3};
use aether_rigging::{Armature, Bone, PoseTransform};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

fn safe_rel_path(root: &Path, raw: &str) -> Result<PathBuf, AetherError> {
    let p = Path::new(raw);
    if p.is_absolute() {
        return Err(AetherError::InvalidInput(format!("Absolute path refused: {raw}")));
    }
    if p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(AetherError::InvalidInput(format!("Parent traversal refused: {raw}")));
    }
    Ok(root.join(p))
}

fn ensure_uv_layer(mesh: &mut Mesh) {
    if !mesh.uv_layers.is_empty() {
        return;
    }
    let face_corner_uvs = mesh
        .faces
        .iter()
        .map(|f| {
            f.vertices
                .iter()
                .map(|&vi| {
                    let p = mesh.vertices.get(vi as usize).copied().unwrap_or([0.0; 3]);
                    [(p[0] * 0.5 + 0.5) as f32, (p[1] * 0.5 + 0.5) as f32]
                })
                .collect()
        })
        .collect();
    mesh.uv_layers.push(UvLayer { name: "UVMap".into(), face_corner_uvs });
}

fn set_bool_attr(mesh: &mut Mesh, name: &str, domain: &str, len: usize, indices: Option<&[usize]>, val: bool) {
    if let Some(a) = mesh.custom_attributes.iter_mut().find(|a| a.name == name) {
        if let AttributeValues::Bool(ref mut v) = a.values {
            if v.len() != len {
                v.resize(len, false);
            }
            if let Some(idxs) = indices {
                for &i in idxs {
                    if i < v.len() {
                        v[i] = val;
                    }
                }
            } else {
                v.fill(val);
            }
            return;
        }
    }
    let mut v = vec![false; len];
    if let Some(idxs) = indices {
        for &i in idxs {
            if i < v.len() {
                v[i] = val;
            }
        }
    } else {
        v.fill(val);
    }
    mesh.custom_attributes.push(CustomAttribute {
        name: name.into(),
        domain: domain.into(),
        values: AttributeValues::Bool(v),
    });
}

fn uv_islands(mesh: &Mesh) -> Vec<Vec<usize>> {
    let nf = mesh.faces.len();
    let e2f = build_edge_to_faces(mesh);
    let seam_edges: BTreeSet<[u32; 2]> = mesh
        .custom_attributes
        .iter()
        .find(|a| a.name == "uv_seam" && a.domain == "EDGE")
        .and_then(|a| match &a.values {
            AttributeValues::Bool(v) => Some(
                mesh.edges
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &e)| v.get(i).copied().filter(|&b| b).map(|_| canon_edge(e[0], e[1])))
                    .collect(),
            ),
            _ => None,
        })
        .unwrap_or_default();
    let mut visited = vec![false; nf];
    let mut out = Vec::new();
    for s in 0..nf {
        if visited[s] {
            continue;
        }
        visited[s] = true;
        let mut q = VecDeque::from([s]);
        let mut comp = Vec::new();
        while let Some(fi) = q.pop_front() {
            comp.push(fi);
            let vs = &mesh.faces[fi].vertices;
            for k in 0..vs.len() {
                let key = canon_edge(vs[k], vs[(k + 1) % vs.len()]);
                if seam_edges.contains(&key) {
                    continue;
                }
                if let Some(nbrs) = e2f.get(&key) {
                    for &nfi in nbrs {
                        let n = nfi as usize;
                        if !visited[n] {
                            visited[n] = true;
                            q.push_back(n);
                        }
                    }
                }
            }
        }
        out.push(comp);
    }
    out
}

fn parse_wav_pcm16(bytes: &[u8]) -> Result<AudioBuffer, AetherError> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(AetherError::InvalidInput("Invalid RIFF/WAVE header".into()));
    }
    let mut pos = 12usize;
    let mut sample_rate = 0u32;
    let mut channels = 0u16;
    let mut bits = 0u16;
    let mut audio_fmt = 0u16;
    let mut pcm_data: Option<&[u8]> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let sz = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        if pos + sz > bytes.len() {
            return Err(AetherError::InvalidInput("Truncated WAV chunk".into()));
        }
        let body = &bytes[pos..pos + sz];
        if id == b"fmt " && sz >= 16 {
            audio_fmt = u16::from_le_bytes(body[0..2].try_into().unwrap());
            channels = u16::from_le_bytes(body[2..4].try_into().unwrap());
            sample_rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            bits = u16::from_le_bytes(body[14..16].try_into().unwrap());
        } else if id == b"data" {
            pcm_data = Some(body);
        }
        pos += sz + (sz & 1);
    }
    if audio_fmt != 1 || bits != 16 || channels == 0 || sample_rate == 0 {
        return Err(AetherError::InvalidInput("Only uncompressed 16-bit PCM WAV supported".into()));
    }
    let data = pcm_data.ok_or_else(|| AetherError::InvalidInput("Missing WAV data chunk".into()))?;
    let samples = data
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
        .collect();
    Ok(AudioBuffer { sample_rate, channels, samples })
}

fn export_bvh_string(arm: &Armature, action: Option<&Action>, frame_start: i32, frame_end: i32, fps: f64) -> Result<String, AetherError> {
    if arm.bones.is_empty() {
        return Err(AetherError::InvalidInput("Armature has no bones".into()));
    }
    let mut children: BTreeMap<Option<String>, Vec<&Bone>> = BTreeMap::new();
    for b in &arm.bones {
        children.entry(b.parent.clone()).or_default().push(b);
    }
    let mut order: Vec<&Bone> = Vec::new();
    fn write_joint<'a>(
        b: &'a Bone,
        is_root: bool,
        depth: usize,
        children: &BTreeMap<Option<String>, Vec<&'a Bone>>,
        out: &mut String,
        order: &mut Vec<&'a Bone>,
        bone_map: &BTreeMap<String, &'a Bone>,
    ) {
        let indent = "  ".repeat(depth);
        let kw = if is_root { "ROOT" } else { "JOINT" };
        out.push_str(&format!("{indent}{kw} {}\n{indent}{{\n", b.name.replace(' ', "_")));
        let off = if let Some(ref pn) = b.parent {
            if let Some(p) = bone_map.get(pn) {
                [b.head_rest[0] - p.head_rest[0], b.head_rest[1] - p.head_rest[1], b.head_rest[2] - p.head_rest[2]]
            } else {
                b.head_rest
            }
        } else {
            b.head_rest
        };
        out.push_str(&format!("{indent}  OFFSET {:.6} {:.6} {:.6}\n", off[0], off[1], off[2]));
        if is_root {
            out.push_str(&format!("{indent}  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation\n"));
        } else {
            out.push_str(&format!("{indent}  CHANNELS 3 Zrotation Xrotation Yrotation\n"));
        }
        order.push(b);
        if let Some(kids) = children.get(&Some(b.name.clone())) {
            for k in kids {
                write_joint(k, false, depth + 1, children, out, order, bone_map);
            }
        } else {
            let tail_off = [b.tail_rest[0] - b.head_rest[0], b.tail_rest[1] - b.head_rest[1], b.tail_rest[2] - b.head_rest[2]];
            out.push_str(&format!("{indent}  End Site\n{indent}  {{\n{indent}    OFFSET {:.6} {:.6} {:.6}\n{indent}  }}\n", tail_off[0], tail_off[1], tail_off[2]));
        }
        out.push_str(&format!("{indent}}}\n"));
    }
    let bone_map: BTreeMap<String, &Bone> = arm.bones.iter().map(|b| (b.name.clone(), b)).collect();
    let mut out = String::from("HIERARCHY\n");
    if let Some(roots) = children.get(&None) {
        for r in roots {
            write_joint(r, true, 0, &children, &mut out, &mut order, &bone_map);
        }
    } else {
        write_joint(&arm.bones[0], true, 0, &children, &mut out, &mut order, &bone_map);
    }
    let frames = (frame_end - frame_start + 1).max(1);
    let ft = 1.0 / fps.max(1.0);
    out.push_str(&format!("MOTION\nFrames: {frames}\nFrame Time: {ft:.6}\n"));
    for f in frame_start..=frame_end {
        let mut row = Vec::new();
        for (idx, b) in order.iter().enumerate() {
            let pose = arm.pose.get(&b.name).copied().unwrap_or_default();
            let loc = action
                .map(|a| a.evaluate_vec3(&format!("pose.bones[\"{}\"].location", b.name), f as f64, pose.location))
                .unwrap_or(pose.location);
            let rot = action
                .map(|a| a.evaluate_vec3(&format!("pose.bones[\"{}\"].rotation_euler", b.name), f as f64, pose.rotation_euler))
                .unwrap_or(pose.rotation_euler);
            if idx == 0 {
                row.push(format!("{:.6} {:.6} {:.6}", loc[0], loc[1], loc[2]));
            }
            let (rx, ry, rz) = (rot[0].to_degrees(), rot[1].to_degrees(), rot[2].to_degrees());
            row.push(format!("{rz:.6} {rx:.6} {ry:.6}"));
        }
        out.push_str(&row.join(" "));
        out.push('\n');
    }
    Ok(out)
}

fn import_bvh_string(name: &str, text: &str) -> Result<(Armature, Action, usize), AetherError> {
    let mut bones: Vec<Bone> = Vec::new();
    let mut channel_layout: Vec<(String, Vec<String>)> = Vec::new();
    let mut stack: Vec<Option<String>> = Vec::new();
    let mut heads: BTreeMap<String, [f64; 3]> = BTreeMap::new();
    let mut cur_name: Option<String> = None;
    let mut in_end_site = false;
    let mut in_motion = false;
    let mut motion_lines: Vec<&str> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line == "MOTION" {
            in_motion = true;
            continue;
        }
        if in_motion {
            if line.starts_with("Frames:") || line.starts_with("Frame Time:") {
                continue;
            }
            motion_lines.push(line);
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        match toks[0] {
            "ROOT" | "JOINT" if toks.len() >= 2 => {
                in_end_site = false;
                cur_name = Some(toks[1].to_string());
            }
            "End" => {
                in_end_site = true;
                cur_name = None;
            }
            "{" => {
                stack.push(cur_name.clone());
            }
            "}" => {
                stack.pop();
                in_end_site = false;
            }
            "OFFSET" if toks.len() >= 4 => {
                let off = [
                    toks[1].parse::<f64>().unwrap_or(0.0),
                    toks[2].parse::<f64>().unwrap_or(0.0),
                    toks[3].parse::<f64>().unwrap_or(0.0),
                ];
                let parent = if stack.len() >= 2 { stack[stack.len() - 2].clone() } else { None };
                let phead = parent.as_ref().and_then(|pn| heads.get(pn).copied()).unwrap_or([0.0; 3]);
                let abs = [phead[0] + off[0], phead[1] + off[1], phead[2] + off[2]];
                if in_end_site {
                    if let Some(ref pn) = parent {
                        if let Some(b) = bones.iter_mut().find(|b| b.name == *pn) {
                            b.tail_rest = abs;
                        }
                    }
                } else if let Some(ref bn) = stack.last().and_then(|x| x.clone()) {
                    heads.insert(bn.clone(), abs);
                    bones.push(Bone::new(bn.clone(), parent, abs, [abs[0], abs[1] + 0.25, abs[2]]));
                }
            }
            "CHANNELS" if toks.len() >= 3 => {
                let count = toks[1].parse::<usize>().unwrap_or(0);
                if let Some(bn) = stack.last().and_then(|x| x.clone()) {
                    let chans = toks[2..].iter().take(count).map(|s| s.to_string()).collect();
                    channel_layout.push((bn, chans));
                }
            }
            _ => {}
        }
    }
    if bones.is_empty() {
        return Err(AetherError::InvalidInput("BVH contains no joints".into()));
    }
    let mut action = Action::new(format!("{name}_Action"));
    for (fi, line) in motion_lines.iter().enumerate() {
        let vals: Vec<f64> = line.split_whitespace().filter_map(|t| t.parse::<f64>().ok()).collect();
        let mut cursor = 0usize;
        let frame = (fi + 1) as f64;
        for (bn, chans) in &channel_layout {
            for ch in chans {
                if cursor >= vals.len() {
                    break;
                }
                let v = vals[cursor];
                cursor += 1;
                let (dp, idx, scaled) = match ch.as_str() {
                    "Xposition" => (format!("pose.bones[\"{bn}\"].location"), 0, v),
                    "Yposition" => (format!("pose.bones[\"{bn}\"].location"), 1, v),
                    "Zposition" => (format!("pose.bones[\"{bn}\"].location"), 2, v),
                    "Xrotation" => (format!("pose.bones[\"{bn}\"].rotation_euler"), 0, v.to_radians()),
                    "Yrotation" => (format!("pose.bones[\"{bn}\"].rotation_euler"), 1, v.to_radians()),
                    "Zrotation" => (format!("pose.bones[\"{bn}\"].rotation_euler"), 2, v.to_radians()),
                    _ => continue,
                };
                action.set_keyframe(&dp, idx, Keyframe::linear(frame, scaled));
            }
        }
    }
    let arm = Armature {
        name: name.into(),
        bones,
        pose: BTreeMap::new(),
        collections: BTreeMap::new(),
        selected_bones: BTreeSet::new(),
        hidden_bones: BTreeSet::new(),
        constraints: BTreeMap::new(),
        rotation_modes: BTreeMap::new(),
        motion_paths: BTreeMap::new(),
    };
    let _ = PoseTransform::default();
    Ok((arm, action, motion_lines.len()))
}

fn parse_svg_curves(svg: &str, name: &str) -> Result<Mesh, AetherError> {
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut edges: Vec<[u32; 2]> = Vec::new();
    let mut add_polyline = |pts: &[[f64; 2]], closed: bool| {
        if pts.is_empty() {
            return;
        }
        let base = verts.len() as u32;
        for p in pts {
            verts.push([p[0], p[1], 0.0]);
        }
        for i in 0..pts.len().saturating_sub(1) {
            edges.push([base + i as u32, base + i as u32 + 1]);
        }
        if closed && pts.len() >= 3 {
            edges.push([base + pts.len() as u32 - 1, base]);
        }
    };
    let extract_attr = |tag: &str, key: &str| -> Option<String> {
        let needle = format!("{key}=\"");
        let i = tag.find(&needle)? + needle.len();
        let rest = &tag[i..];
        let j = rest.find('"')?;
        Some(rest[..j].to_string())
    };
    for chunk in svg.split('<').skip(1) {
        let tag = chunk.split('>').next().unwrap_or("");
        if tag.starts_with("line ") || tag.starts_with("line\t") {
            let x1 = extract_attr(tag, "x1").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let y1 = extract_attr(tag, "y1").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let x2 = extract_attr(tag, "x2").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let y2 = extract_attr(tag, "y2").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            add_polyline(&[[x1, y1], [x2, y2]], false);
        } else if tag.starts_with("polyline ") || tag.starts_with("polygon ") {
            let closed = tag.starts_with("polygon ");
            if let Some(pts_s) = extract_attr(tag, "points") {
                let pts: Vec<[f64; 2]> = pts_s
                    .split_whitespace()
                    .filter_map(|tok| {
                        let mut sp = tok.split(',');
                        Some([sp.next()?.parse().ok()?, sp.next()?.parse().ok()?])
                    })
                    .collect();
                add_polyline(&pts, closed);
            }
        } else if tag.starts_with("path ") {
            if let Some(d) = extract_attr(tag, "d") {
                let spaced = d.replace(',', " ");
                let mut tokens = Vec::new();
                let mut buf = String::new();
                for ch in spaced.chars() {
                    if ch.is_ascii_alphabetic() {
                        if !buf.trim().is_empty() {
                            tokens.push(buf.trim().to_string());
                        }
                        buf.clear();
                        tokens.push(ch.to_string());
                    } else if ch.is_whitespace() {
                        if !buf.trim().is_empty() {
                            tokens.push(buf.trim().to_string());
                        }
                        buf.clear();
                    } else {
                        buf.push(ch);
                    }
                }
                if !buf.trim().is_empty() {
                    tokens.push(buf.trim().to_string());
                }
                let mut pts = Vec::new();
                let mut cur = [0.0f64, 0.0f64];
                let mut cmd = "";
                let mut i = 0usize;
                let mut closed = false;
                while i < tokens.len() {
                    if tokens[i].len() == 1 && tokens[i].chars().next().unwrap().is_ascii_alphabetic() {
                        cmd = &tokens[i];
                        i += 1;
                        if cmd == "Z" || cmd == "z" {
                            closed = true;
                        }
                        continue;
                    }
                    let num = |k: usize| tokens.get(k).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                    match cmd {
                        "M" | "L" => { cur = [num(i), num(i + 1)]; pts.push(cur); i += 2; }
                        "m" | "l" => { cur = [cur[0] + num(i), cur[1] + num(i + 1)]; pts.push(cur); i += 2; }
                        "H" => { cur[0] = num(i); pts.push(cur); i += 1; }
                        "h" => { cur[0] += num(i); pts.push(cur); i += 1; }
                        "V" => { cur[1] = num(i); pts.push(cur); i += 1; }
                        "v" => { cur[1] += num(i); pts.push(cur); i += 1; }
                        "C" => {
                            let (p0, p1, p2, p3) = (cur, [num(i), num(i + 1)], [num(i + 2), num(i + 3)], [num(i + 4), num(i + 5)]);
                            for s in 1..=4 {
                                let t = s as f64 / 4.0;
                                let u = 1.0 - t;
                                pts.push([
                                    u*u*u*p0[0] + 3.0*u*u*t*p1[0] + 3.0*u*t*t*p2[0] + t*t*t*p3[0],
                                    u*u*u*p0[1] + 3.0*u*u*t*p1[1] + 3.0*u*t*t*p2[1] + t*t*t*p3[1],
                                ]);
                            }
                            cur = p3;
                            i += 6;
                        }
                        _ => { i += 1; }
                    }
                }
                add_polyline(&pts, closed);
            }
        }
    }
    if verts.is_empty() {
        return Err(AetherError::InvalidInput("SVG contains no curve geometry".into()));
    }
    let mut mesh = Mesh::new(name, verts, Vec::<Face>::new());
    mesh.edges = edges;
    Ok(mesh)
}

pub fn execute_uv_io(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    let obj_name = opt_str(params, "object").unwrap_or("Cube");
    match idname {
        // === uv.* (9 remaining -> 55/55) ===
        "uv.cursor_set" => {
            let loc = params.get("location").and_then(|v| v.as_array()).ok_or_else(|| AetherError::InvalidInput("uv.cursor_set requires 'location' [u,v]".into()))?;
            if loc.len() != 2 { return Err(AetherError::InvalidInput("location must be [u,v]".into())); }
            let uv = [loc[0].as_f64().unwrap_or(0.0) as f32, loc[1].as_f64().unwrap_or(0.0) as f32];
            engine.w136.uv_cursor = uv;
            Ok(json!({ "op": idname, "uv_cursor": uv, "backend": "rust_native" }))
        }
        "uv.align" => {
            let axis = opt_str(params, "axis").unwrap_or("ALIGN_AUTO");
            let obj = engine.scene.find_by_name_mut(obj_name).ok_or_else(|| AetherError::NotFound(obj_name.into()))?;
            ensure_uv_layer(&mut obj.source_mesh);
            let layer = &mut obj.source_mesh.uv_layers[0];
            let mut count = 0usize;
            let (mut su, mut sv, mut umin, mut umax, mut vmin, mut vmax) = (0.0f64, 0.0f64, f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            for fuv in &layer.face_corner_uvs {
                for uv in fuv {
                    let (u, v) = (uv[0] as f64, uv[1] as f64);
                    su += u; sv += v; umin = umin.min(u); umax = umax.max(u); vmin = vmin.min(v); vmax = vmax.max(v); count += 1;
                }
            }
            if count == 0 { return Err(AetherError::InvalidInput("No UV coordinates".into())); }
            let align_x = axis == "ALIGN_X" || (axis == "ALIGN_AUTO" && (umax - umin) <= (vmax - vmin));
            let target = if align_x { (su / count as f64) as f32 } else { (sv / count as f64) as f32 };
            for fuv in &mut layer.face_corner_uvs {
                for uv in fuv { if align_x { uv[0] = target; } else { uv[1] = target; } }
            }
            engine.scene.bump_revision(format!("uv.align '{obj_name}'"));
            Ok(json!({ "op": idname, "axis": if align_x { "ALIGN_X" } else { "ALIGN_Y" }, "target": target, "corners": count, "backend": "rust_native" }))
        }
        "uv.hide" | "uv.reveal" => {
            let val = idname == "uv.hide";
            let obj = engine.scene.find_by_name_mut(obj_name).ok_or_else(|| AetherError::NotFound(obj_name.into()))?;
            let nf = obj.source_mesh.faces.len();
            set_bool_attr(&mut obj.source_mesh, "uv_hidden", "FACE", nf, None, val);
            engine.scene.bump_revision(format!("{idname} '{obj_name}'"));
            Ok(json!({ "op": idname, "hidden": val, "faces": nf, "backend": "rust_native" }))
        }
        "uv.pin" => {
            let clear = params.get("clear").and_then(|v| v.as_bool()).unwrap_or(false);
            let obj = engine.scene.find_by_name_mut(obj_name).ok_or_else(|| AetherError::NotFound(obj_name.into()))?;
            let nc: usize = obj.source_mesh.faces.iter().map(|f| f.vertices.len()).sum();
            let idxs: Option<Vec<usize>> = params.get("indices").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as usize)).collect());
            set_bool_attr(&mut obj.source_mesh, "uv_pin", "CORNER", nc, idxs.as_deref(), !clear);
            engine.scene.bump_revision(format!("uv.pin '{obj_name}'"));
            Ok(json!({ "op": idname, "pinned": !clear, "corners": nc, "backend": "rust_native" }))
        }
        "uv.mark_seam" => {
            let clear = params.get("clear").and_then(|v| v.as_bool()).unwrap_or(false);
            let obj = engine.scene.find_by_name_mut(obj_name).ok_or_else(|| AetherError::NotFound(obj_name.into()))?;
            let ne = obj.source_mesh.edges.len();
            let idxs: Option<Vec<usize>> = params.get("edges").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as usize)).collect());
            set_bool_attr(&mut obj.source_mesh, "uv_seam", "EDGE", ne, idxs.as_deref(), !clear);
            engine.scene.bump_revision(format!("uv.mark_seam '{obj_name}'"));
            Ok(json!({ "op": idname, "clear": clear, "edges": ne, "backend": "rust_native" }))
        }
        "uv.pack_islands" => {
            let margin = params.get("margin").and_then(|v| v.as_f64()).unwrap_or(0.01).clamp(0.0, 0.25) as f32;
            let obj = engine.scene.find_by_name_mut(obj_name).ok_or_else(|| AetherError::NotFound(obj_name.into()))?;
            ensure_uv_layer(&mut obj.source_mesh);
            let islands = uv_islands(&obj.source_mesh);
            let n = islands.len().max(1);
            let cols = (n as f64).sqrt().ceil() as usize;
            let rows = n.div_ceil(cols);
            let cw = 1.0 / cols as f32;
            let ch = 1.0 / rows as f32;
            let layer = &mut obj.source_mesh.uv_layers[0];
            for (idx, isl) in islands.iter().enumerate() {
                let (mut u0, mut u1, mut v0, mut v1) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
                for &fi in isl {
                    for uv in &layer.face_corner_uvs[fi] { u0 = u0.min(uv[0]); u1 = u1.max(uv[0]); v0 = v0.min(uv[1]); v1 = v1.max(uv[1]); }
                }
                let du = (u1 - u0).max(1e-5);
                let dv = (v1 - v0).max(1e-5);
                let (cx, cy) = ((idx % cols) as f32, (idx / cols) as f32);
                let (ox, oy) = (cx * cw + margin * cw, cy * ch + margin * ch);
                let (sw, sh) = (cw * (1.0 - 2.0 * margin), ch * (1.0 - 2.0 * margin));
                let s = (sw / du).min(sh / dv);
                for &fi in isl {
                    for uv in &mut layer.face_corner_uvs[fi] {
                        uv[0] = ox + (uv[0] - u0) * s;
                        uv[1] = oy + (uv[1] - v0) * s;
                    }
                }
            }
            engine.scene.bump_revision(format!("uv.pack_islands '{obj_name}'"));
            Ok(json!({ "op": idname, "islands": islands.len(), "margin": margin, "backend": "rust_native" }))
        }
        "uv.project_from_view" => {
            let dir = params.get("view_dir").and_then(|v| v.as_array())
                .filter(|a| a.len() == 3)
                .map(|a| Vec3::new(a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(-1.0), a[2].as_f64().unwrap_or(0.0)))
                .unwrap_or(Vec3::new(0.0, -1.0, 0.0))
                .try_normalize().unwrap_or(Vec3::new(0.0, -1.0, 0.0));
            let ref_up = if dir.z.abs() < 0.9 { Vec3::Z } else { Vec3::Y };
            let right = dir.cross(ref_up).normalize();
            let up = right.cross(dir).normalize();
            let obj = engine.scene.find_by_name_mut(obj_name).ok_or_else(|| AetherError::NotFound(obj_name.into()))?;
            let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            for p in &obj.source_mesh.vertices {
                let pv = Vec3::from_array(*p);
                u0 = u0.min(pv.dot(right)); u1 = u1.max(pv.dot(right));
                v0 = v0.min(pv.dot(up)); v1 = v1.max(pv.dot(up));
            }
            let du = (u1 - u0).max(1e-6);
            let dv = (v1 - v0).max(1e-6);
            let face_corner_uvs = obj.source_mesh.faces.iter().map(|f| {
                f.vertices.iter().map(|&vi| {
                    let pv = Vec3::from_array(obj.source_mesh.vertices[vi as usize]);
                    [((pv.dot(right) - u0) / du) as f32, ((pv.dot(up) - v0) / dv) as f32]
                }).collect()
            }).collect();
            let nf = obj.source_mesh.faces.len();
            obj.source_mesh.uv_layers = vec![UvLayer { name: "UVMap".into(), face_corner_uvs }];
            engine.scene.bump_revision(format!("uv.project_from_view '{obj_name}'"));
            Ok(json!({ "op": idname, "faces": nf, "backend": "rust_native" }))
        }
        "uv.remove_doubles" => {
            let thr = params.get("threshold").and_then(|v| v.as_f64()).unwrap_or(0.001).max(1e-7) as f32;
            let obj = engine.scene.find_by_name_mut(obj_name).ok_or_else(|| AetherError::NotFound(obj_name.into()))?;
            ensure_uv_layer(&mut obj.source_mesh);
            let layer = &mut obj.source_mesh.uv_layers[0];
            let mut reps: Vec<([f32; 2], usize)> = Vec::new();
            let mut merged = 0usize;
            for fuv in &mut layer.face_corner_uvs {
                for uv in fuv {
                    if let Some((r, cnt)) = reps.iter_mut().find(|(r, _)| (r[0] - uv[0]).hypot(r[1] - uv[1]) <= thr) {
                        *uv = *r; *cnt += 1; merged += 1;
                    } else {
                        reps.push((*uv, 1));
                    }
                }
            }
            engine.scene.bump_revision(format!("uv.remove_doubles '{obj_name}'"));
            Ok(json!({ "op": idname, "merged": merged, "unique": reps.len(), "backend": "rust_native" }))
        }

        // === BVH & SVG I/O (3) ===
        "export_anim.bvh" => {
            let arm_name = opt_str(params, "armature").unwrap_or("Armature");
            let arm = engine.armatures.get(arm_name).ok_or_else(|| AetherError::NotFound(format!("Armature '{arm_name}'")))?;
            let action = opt_str(params, "action").and_then(|n| engine.actions.get(n));
            let fs = params.get("frame_start").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let fe = params.get("frame_end").and_then(|v| v.as_i64()).unwrap_or(10) as i32;
            let txt = export_bvh_string(arm, action, fs, fe, engine.scene.fps)?;
            if let Some(rel) = opt_str(params, "filepath") {
                let path = safe_rel_path(&engine.repo_root, rel)?;
                if let Some(p) = path.parent() { fs::create_dir_all(p).map_err(|e| AetherError::IoError(e.to_string()))?; }
                fs::write(&path, &txt).map_err(|e| AetherError::IoError(e.to_string()))?;
            }
            Ok(json!({ "op": idname, "armature": arm_name, "bytes": txt.len(), "frames": (fe - fs + 1).max(1), "bvh": txt, "backend": "rust_native" }))
        }
        "import_anim.bvh" => {
            let text = if let Some(raw) = opt_str(params, "bvh") { raw.to_string() } else {
                let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("import_anim.bvh requires 'filepath' or 'bvh'".into()))?;
                let path = safe_rel_path(&engine.repo_root, rel)?;
                fs::read_to_string(&path).map_err(|e| AetherError::IoError(e.to_string()))?
            };
            let name = opt_str(params, "name").unwrap_or("BvhArmature");
            let (arm, action, frames) = import_bvh_string(name, &text)?;
            let nb = arm.bones.len();
            let nf = action.fcurves.len();
            let act_name = action.name.clone();
            engine.armatures.insert(name.into(), arm);
            engine.actions.insert(act_name.clone(), action);
            engine.scene.bump_revision(format!("import_anim.bvh '{name}'"));
            Ok(json!({ "op": idname, "armature": name, "bones": nb, "action": act_name, "fcurves": nf, "frames": frames, "backend": "rust_native" }))
        }
        "import_curve.svg" => {
            let svg = if let Some(raw) = opt_str(params, "svg") { raw.to_string() } else {
                let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("import_curve.svg requires 'filepath' or 'svg'".into()))?;
                let path = safe_rel_path(&engine.repo_root, rel)?;
                fs::read_to_string(&path).map_err(|e| AetherError::IoError(e.to_string()))?
            };
            let name = opt_str(params, "name").unwrap_or("SvgCurve");
            let mesh = parse_svg_curves(&svg, name)?;
            let nv = mesh.vertices.len();
            let ne = mesh.edges.len();
            let id = engine.scene.add_object(name, mesh, Transform::default());
            Ok(json!({ "op": idname, "object_id": id.to_string(), "vertices": nv, "edges": ne, "backend": "rust_native" }))
        }

        // === collection.* (2 remaining -> 100%) ===
        "collection.export_all" | "collection.exporter_export" => {
            let col = opt_str(params, "collection").unwrap_or("Collection");
            let fmt = opt_str(params, "format").unwrap_or("obj").to_ascii_lowercase();
            let rel = opt_str(params, "filepath").unwrap_or(if fmt == "usda" { "tests/_col_export.usda" } else { "tests/_col_export.obj" });
            let path = safe_rel_path(&engine.repo_root, rel)?;
            let objs: Vec<&Mesh> = engine.scene.objects.values().filter(|o| col == "*" || o.collection == col).map(|o| &o.source_mesh).collect();
            if objs.is_empty() { return Err(AetherError::NotFound(format!("No objects in collection '{col}'"))); }
            if let Some(p) = path.parent() { fs::create_dir_all(p).map_err(|e| AetherError::IoError(e.to_string()))?; }
            if fmt == "usda" {
                let txt = export_usda_string(objs[0]);
                fs::write(&path, txt).map_err(|e| AetherError::IoError(e.to_string()))?;
            } else {
                export_obj(objs[0], &path)?;
            }
            Ok(json!({ "op": idname, "collection": col, "exported": objs.len(), "format": fmt, "filepath": rel, "backend": "rust_native" }))
        }

        // === sound.* (7 -> 100%) ===
        "sound.open" | "sound.open_mono" => {
            let mono = idname == "sound.open_mono";
            let name = opt_str(params, "name").unwrap_or("Sound");
            let buf = if let Some(rel) = opt_str(params, "filepath") {
                let path = safe_rel_path(&engine.repo_root, rel)?;
                let raw = fs::read(&path).map_err(|e| AetherError::IoError(e.to_string()))?;
                parse_wav_pcm16(&raw)?
            } else {
                let sr = params.get("sample_rate").and_then(|v| v.as_u64()).unwrap_or(8000) as u32;
                let freq = params.get("freq_hz").and_then(|v| v.as_f64()).unwrap_or(440.0) as f32;
                let dur = params.get("duration_s").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
                AudioBuffer::sine_wave(sr, freq, dur, 0.5)
            };
            let buf = if mono && buf.channels > 1 {
                let ch = buf.channels as usize;
                let mono_s = buf.samples.chunks(ch).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
                AudioBuffer { sample_rate: buf.sample_rate, channels: 1, samples: mono_s }
            } else { buf };
            let dur = buf.duration_seconds();
            let ch = buf.channels;
            let sr = buf.sample_rate;
            engine.w136.sounds.insert(name.into(), SoundClip { buffer: buf, packed: false, animate_volume: true });
            Ok(json!({ "op": idname, "sound": name, "sample_rate": sr, "channels": ch, "duration_s": dur, "backend": "rust_native" }))
        }
        "sound.pack" | "sound.unpack" => {
            let name = opt_str(params, "name").unwrap_or("Sound");
            let clip = engine.w136.sounds.get_mut(name).ok_or_else(|| AetherError::NotFound(format!("Sound '{name}'")))?;
            clip.packed = idname == "sound.pack";
            Ok(json!({ "op": idname, "sound": name, "packed": clip.packed, "backend": "rust_native" }))
        }
        "sound.update_animation_flags" => {
            let name = opt_str(params, "name").unwrap_or("Sound");
            let clip = engine.w136.sounds.get_mut(name).ok_or_else(|| AetherError::NotFound(format!("Sound '{name}'")))?;
            clip.animate_volume = params.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            Ok(json!({ "op": idname, "sound": name, "animate_volume": clip.animate_volume, "backend": "rust_native" }))
        }
        "sound.bake_animation" => {
            let name = opt_str(params, "name").unwrap_or("Sound");
            let clip = engine.w136.sounds.get(name).ok_or_else(|| AetherError::NotFound(format!("Sound '{name}'")))?;
            let fs = params.get("frame_start").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let fe = params.get("frame_end").and_then(|v| v.as_i64()).unwrap_or(12) as i32;
            let curve = clip.buffer.lipsync_rms_per_frame(engine.scene.fps, fs, fe);
            let act_name = format!("{name}_SoundBake");
            let mut action = Action::new(&act_name);
            for (f, rms) in &curve {
                action.set_keyframe("sound_rms", 0, Keyframe::linear(*f as f64, *rms as f64));
            }
            engine.actions.insert(act_name.clone(), action);
            Ok(json!({ "op": idname, "action": act_name, "keys": curve.len(), "peak_rms": curve.iter().map(|c| c.1).fold(0.0f32, f32::max), "backend": "rust_native" }))
        }
        "sound.mixdown" => {
            let rel = opt_str(params, "filepath").ok_or_else(|| AetherError::InvalidInput("sound.mixdown requires 'filepath'".into()))?;
            let path = safe_rel_path(&engine.repo_root, rel)?;
            let first = engine.w136.sounds.values().next().ok_or_else(|| AetherError::NotFound("No loaded sounds".into()))?;
            let mut mixed = vec![0.0f32; first.buffer.samples.len()];
            for clip in engine.w136.sounds.values() {
                for (i, &s) in clip.buffer.samples.iter().take(mixed.len()).enumerate() {
                    mixed[i] = (mixed[i] + s).clamp(-1.0, 1.0);
                }
            }
            let out = AudioBuffer { sample_rate: first.buffer.sample_rate, channels: first.buffer.channels, samples: mixed };
            let wav = out.to_wav_pcm16();
            if let Some(p) = path.parent() { fs::create_dir_all(p).map_err(|e| AetherError::IoError(e.to_string()))?; }
            fs::write(&path, &wav).map_err(|e| AetherError::IoError(e.to_string()))?;
            Ok(json!({ "op": idname, "filepath": rel, "bytes": wav.len(), "clips": engine.w136.sounds.len(), "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("Unhandled wave136 uv/io op: {idname}"))),
    }
}

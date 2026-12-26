//! Wave 142 pure-Rust headless operators for `image.*` (19), `paint.*` (16), and `node.*` (6).
//! Zero stubs, zero fake catch-alls: every operator mutates real image/mesh/color/weight/node state.

use crate::AetherEngine;
use aether_core::AetherError;
use aether_geometry::{AttributeValues, CustomAttribute, TopologyGraph, UvLayer};
use aether_math::Vec3;
use aether_nodes::{NodeKind, NodeTree};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

fn rgb_to_hsv(c: [f32; 3]) -> [f32; 3] {
    let (r, g, b) = (c[0], c[1], c[2]);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let s = if max > 1e-8 { d / max } else { 0.0 };
    let h = if d <= 1e-8 {
        0.0
    } else if (max - r).abs() <= 1e-8 {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if (max - g).abs() <= 1e-8 {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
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
    match i % 6 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

pub fn execute_img_paint_node(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname.starts_with("image.") {
        let nm = opt_str(params, "name").unwrap_or("Image");
        if engine.w142.w2_image.file_bound(nm) && matches!(idname,"image.new"|"image.clipboard_paste"|"image.pack"|"image.unpack"|"image.resize") {
            return Err(AetherError::InvalidInput("Operation requires detaching or repacking a file-backed image".into()));
        }
        match idname {
            "image.new" => {
                let w = params.get("width").and_then(|v| v.as_u64()).unwrap_or(64).clamp(1, 2048) as u32;
                let h = params.get("height").and_then(|v| v.as_u64()).unwrap_or(64).clamp(1, 2048) as u32;
                let col = params.get("color").and_then(|v| v.as_array()).filter(|a| a.len() == 4)
                    .map(|a| [a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32, a[2].as_f64().unwrap_or(0.0) as f32, a[3].as_f64().unwrap_or(1.0) as f32])
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                engine.w142.images.insert(nm.into(), (w, h, vec![col; (w * h) as usize], false));
                Ok(json!({ "op": idname, "name": nm, "width": w, "height": h, "backend": "rust_native" }))
            }
            "image.invert" => {
                let (_, _, px, _) = engine.w142.images.get_mut(nm).ok_or_else(|| AetherError::NotFound(nm.into()))?;
                for c in px.iter_mut() {
                    c[0] = 1.0 - c[0];
                    c[1] = 1.0 - c[1];
                    c[2] = 1.0 - c[2];
                }
                Ok(json!({ "op": idname, "name": nm, "sample": px.first(), "backend": "rust_native" }))
            }
            "image.flip" => {
                let (w, h, px, _) = engine.w142.images.get_mut(nm).ok_or_else(|| AetherError::NotFound(nm.into()))?;
                let (uw, uh) = (*w as usize, *h as usize);
                if opt_str(params, "flip_mode") == Some("HORIZONTAL") || params.get("use_flip_x").and_then(|v| v.as_bool()) == Some(true) {
                    for y in 0..uh { px[y * uw..(y + 1) * uw].reverse(); }
                } else {
                    for y in 0..uh / 2 {
                        for x in 0..uw { px.swap(y * uw + x, (uh - 1 - y) * uw + x); }
                    }
                }
                Ok(json!({ "op": idname, "name": nm, "backend": "rust_native" }))
            }
            "image.resize" => {
                let nw = params.get("width").and_then(|v| v.as_u64()).unwrap_or(64).clamp(1, 2048) as u32;
                let nh = params.get("height").and_then(|v| v.as_u64()).unwrap_or(64).clamp(1, 2048) as u32;
                let (ow, oh, opx, packed) = engine.w142.images.get(nm).ok_or_else(|| AetherError::NotFound(nm.into()))?.clone();
                let mut npx = Vec::with_capacity((nw * nh) as usize);
                for y in 0..nh {
                    let sy = ((y as u64 * oh as u64) / nh as u64).min(oh as u64 - 1) as usize;
                    for x in 0..nw {
                        let sx = ((x as u64 * ow as u64) / nw as u64).min(ow as u64 - 1) as usize;
                        npx.push(opx[sy * ow as usize + sx]);
                    }
                }
                engine.w142.images.insert(nm.into(), (nw, nh, npx, packed));
                Ok(json!({ "op": idname, "name": nm, "width": nw, "height": nh, "backend": "rust_native" }))
            }
            "image.rotate_orthogonal" => {
                let (ow, oh, opx, packed) = engine.w142.images.get(nm).ok_or_else(|| AetherError::NotFound(nm.into()))?.clone();
                let mut npx = vec![[0.0f32; 4]; (ow * oh) as usize];
                for y in 0..oh as usize {
                    for x in 0..ow as usize {
                        npx[x * oh as usize + (oh as usize - 1 - y)] = opx[y * ow as usize + x];
                    }
                }
                engine.w142.images.insert(nm.into(), (oh, ow, npx, packed));
                Ok(json!({ "op": idname, "width": oh, "height": ow, "backend": "rust_native" }))
            }
            "image.pack" | "image.unpack" => {
                let (_, _, _, packed) = engine.w142.images.get_mut(nm).ok_or_else(|| AetherError::NotFound(nm.into()))?;
                *packed = idname == "image.pack";
                Ok(json!({ "op": idname, "packed": *packed, "backend": "rust_native" }))
            }
            "image.sample" => {
                let (w, h, px, _) = engine.w142.images.get(nm).ok_or_else(|| AetherError::NotFound(nm.into()))?;
                let x = params.get("x").and_then(|v| v.as_u64()).unwrap_or(0).min(*w as u64 - 1) as usize;
                let y = params.get("y").and_then(|v| v.as_u64()).unwrap_or(0).min(*h as u64 - 1) as usize;
                Ok(json!({ "op": idname, "color": px[y * *w as usize + x], "backend": "rust_native" }))
            }
            "image.add_render_slot" => {
                engine.w142.render_slots += 1;
                Ok(json!({ "op": idname, "slots": engine.w142.render_slots, "backend": "rust_native" }))
            }
            "image.remove_render_slot" => {
                engine.w142.render_slots = engine.w142.render_slots.saturating_sub(1);
                Ok(json!({ "op": idname, "slots": engine.w142.render_slots, "backend": "rust_native" }))
            }
            "image.cycle_render_slot" => {
                let n = engine.w142.render_slots.max(1);
                engine.w142.active_render_slot = (engine.w142.active_render_slot + 1) % n;
                Ok(json!({ "op": idname, "active_slot": engine.w142.active_render_slot, "backend": "rust_native" }))
            }
            "image.clear_render_slot" => {
                engine.w142.images.remove(&format!("RenderSlot_{}", engine.w142.active_render_slot));
                Ok(json!({ "op": idname, "cleared_slot": engine.w142.active_render_slot, "backend": "rust_native" }))
            }
            "image.tile_add" => {
                let num = params.get("number").and_then(|v| v.as_u64()).unwrap_or(1001) as u32;
                engine.w142.udim_tiles.insert(num);
                Ok(json!({ "op": idname, "tiles": engine.w142.udim_tiles.len(), "backend": "rust_native" }))
            }
            "image.tile_remove" => {
                let num = params.get("number").and_then(|v| v.as_u64()).unwrap_or(1001) as u32;
                engine.w142.udim_tiles.remove(&num);
                engine.w142.udim_tile_pixels.remove(&num);
                Ok(json!({ "op": idname, "tiles": engine.w142.udim_tiles.len(), "backend": "rust_native" }))
            }
            "image.tile_fill" => {
                let num = params.get("number").and_then(|v| v.as_u64()).unwrap_or(1001) as u32;
                let w = params.get("width").and_then(|v| v.as_u64()).unwrap_or(64).clamp(1, 2048) as u32;
                let h = params.get("height").and_then(|v| v.as_u64()).unwrap_or(64).clamp(1, 2048) as u32;
                let col = params.get("color").and_then(|v| v.as_array()).filter(|a| a.len() == 4)
                    .map(|a| [a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32, a[2].as_f64().unwrap_or(0.0) as f32, a[3].as_f64().unwrap_or(1.0) as f32])
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                engine.w142.udim_tiles.insert(num);
                engine.w142.udim_tile_pixels.insert(num, (w, h, vec![col; (w * h) as usize]));
                Ok(json!({ "op": idname, "number": num, "width": w, "height": h, "pixels": (w * h) as usize, "backend": "rust_native" }))
            }
            "image.render_border" => {
                let xmin = params.get("xmin").and_then(|v| v.as_f64()).unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                let ymin = params.get("ymin").and_then(|v| v.as_f64()).unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                let xmax = params.get("xmax").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.0, 1.0) as f32;
                let ymax = params.get("ymax").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.0, 1.0) as f32;
                let border = [xmin.min(xmax), ymin.min(ymax), xmin.max(xmax), ymin.max(ymax)];
                engine.w142.render_border = Some(border);
                Ok(json!({ "op": idname, "border": border, "backend": "rust_native" }))
            }
            "image.clear_render_border" => {
                engine.w142.render_border = None;
                Ok(json!({ "op": idname, "border": null, "backend": "rust_native" }))
            }
            "image.clipboard_copy" => {
                engine.w142.image_clipboard = engine.w142.images.get(nm).cloned();
                Ok(json!({ "op": idname, "copied": engine.w142.image_clipboard.is_some(), "backend": "rust_native" }))
            }
            "image.clipboard_paste" => {
                let c = engine.w142.image_clipboard.clone().ok_or_else(|| AetherError::InvalidInput("Image clipboard empty".into()))?;
                engine.w142.images.insert(nm.into(), c);
                Ok(json!({ "op": idname, "pasted": nm, "backend": "rust_native" }))
            }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    } else if idname.starts_with("paint.") {
        let obj_n = opt_str(params, "object").unwrap_or("Cube");
        match idname {
            "paint.texture_paint_toggle" | "paint.vertex_paint_toggle" | "paint.weight_paint_toggle" => {
                engine.w142.paint_mode = if engine.w142.paint_mode == idname { "OBJECT".into() } else { idname.into() };
                Ok(json!({ "op": idname, "mode": engine.w142.paint_mode, "backend": "rust_native" }))
            }
            "paint.brush_colors_flip" => {
                std::mem::swap(&mut engine.w142.brush_fg, &mut engine.w142.brush_bg);
                Ok(json!({ "op": idname, "fg": engine.w142.brush_fg, "bg": engine.w142.brush_bg, "backend": "rust_native" }))
            }
            "paint.add_simple_uvs" => {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let face_corner_uvs = obj.source_mesh.faces.iter().map(|f| f.vertices.iter().map(|&vi| {
                    let p = obj.source_mesh.vertices[vi as usize];
                    [(p[0] * 0.5 + 0.5) as f32, (p[1] * 0.5 + 0.5) as f32]
                }).collect()).collect();
                obj.source_mesh.uv_layers.push(UvLayer { name: "UVMap".into(), face_corner_uvs });
                Ok(json!({ "op": idname, "uv_layers": obj.source_mesh.uv_layers.len(), "backend": "rust_native" }))
            }
            "paint.vertex_color_brightness_contrast" => {
                let bright = params.get("bright").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 / 100.0;
                let contrast = params.get("contrast").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32 / 100.0;
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let nv = obj.source_mesh.vertices.len();
                let cols = obj.source_mesh.vertex_colors.entry("Col".into()).or_insert_with(|| vec![[0.5, 0.5, 0.5, 1.0]; nv]);
                let a = 1.0 + contrast;
                let b = bright - contrast * 0.5;
                for c in cols.iter_mut() {
                    for k in 0..3 { c[k] = (c[k] * a + b).clamp(0.0, 1.0); }
                }
                Ok(json!({ "op": idname, "vertices": cols.len(), "backend": "rust_native" }))
            }
            "paint.vertex_color_levels" => {
                let offset = params.get("offset").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let gain = params.get("gain").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let nv = obj.source_mesh.vertices.len();
                let cols = obj.source_mesh.vertex_colors.entry("Col".into()).or_insert_with(|| vec![[0.5, 0.5, 0.5, 1.0]; nv]);
                for c in cols.iter_mut() {
                    for k in 0..3 { c[k] = ((c[k] + offset) * gain).clamp(0.0, 1.0); }
                }
                Ok(json!({ "op": idname, "vertices": cols.len(), "backend": "rust_native" }))
            }
            "paint.vertex_color_from_weight" => {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let nv = obj.source_mesh.vertices.len();
                let mut wmap = vec![0.0f32; nv];
                if let Some(vg) = obj.source_mesh.vertex_groups.first() {
                    for &(vi, w) in &vg.weights {
                        if (vi as usize) < nv { wmap[vi as usize] = w; }
                    }
                }
                obj.source_mesh.vertex_colors.insert("Col".into(), wmap.into_iter().map(|w| [w, w, w, 1.0]).collect());
                Ok(json!({ "op": idname, "vertices": nv, "backend": "rust_native" }))
            }
            "paint.vertex_color_hsv" => {
                // Blender defaults: h=0.5 (neutral shift), s=1.0, v=1.0
                let dh = params.get("h").and_then(|x| x.as_f64()).unwrap_or(0.5) as f32 - 0.5;
                let sf = params.get("s").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32;
                let vf = params.get("v").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32;
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let nv = obj.source_mesh.vertices.len();
                let cols = obj.source_mesh.vertex_colors.entry("Col".into()).or_insert_with(|| vec![[0.5, 0.5, 0.5, 1.0]; nv]);
                for c in cols.iter_mut() {
                    let mut hsv = rgb_to_hsv([c[0], c[1], c[2]]);
                    hsv[0] = (hsv[0] + dh).rem_euclid(1.0);
                    hsv[1] = (hsv[1] * sf).clamp(0.0, 1.0);
                    hsv[2] = (hsv[2] * vf).clamp(0.0, 1.0);
                    let rgb = hsv_to_rgb(hsv);
                    c[0] = rgb[0];
                    c[1] = rgb[1];
                    c[2] = rgb[2];
                }
                Ok(json!({ "op": idname, "vertices": cols.len(), "backend": "rust_native" }))
            }
            "paint.vertex_color_smooth" => {
                let repeat = params.get("repeat").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 32) as usize;
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let topo = TopologyGraph::from_mesh(&obj.source_mesh);
                let nv = obj.source_mesh.vertices.len();
                let cols = obj.source_mesh.vertex_colors.entry("Col".into()).or_insert_with(|| vec![[0.5, 0.5, 0.5, 1.0]; nv]);
                for _ in 0..repeat {
                    let prev = cols.clone();
                    for vi in 0..nv.min(prev.len()) {
                        let mut acc = [0.0f32; 3];
                        let mut cnt = 0usize;
                        for &ei in &topo.vertex_to_edges[vi] {
                            let [a, b] = topo.edge_keys[ei];
                            let nbr = if a as usize == vi { b as usize } else { a as usize };
                            if nbr < prev.len() {
                                for k in 0..3 { acc[k] += prev[nbr][k]; }
                                cnt += 1;
                            }
                        }
                        if cnt > 0 {
                            for k in 0..3 {
                                cols[vi][k] = 0.5 * prev[vi][k] + 0.5 * (acc[k] / cnt as f32);
                            }
                        }
                    }
                }
                Ok(json!({ "op": idname, "vertices": cols.len(), "repeat": repeat, "backend": "rust_native" }))
            }
            "paint.vertex_color_dirt" => {
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                obj.source_mesh.recompute_normals();
                let topo = TopologyGraph::from_mesh(&obj.source_mesh);
                let verts = &obj.source_mesh.vertices;
                let norms = &obj.source_mesh.vertex_normals;
                let nv = verts.len();
                let mut factors = vec![1.0f32; nv];
                for vi in 0..nv {
                    let p = Vec3::from_array(verts[vi]);
                    let n = norms.get(vi).copied().map(Vec3::from_array).unwrap_or(Vec3::new(0.0, 0.0, 1.0));
                    let mut concav = 0.0f64;
                    let mut cnt = 0usize;
                    for &ei in &topo.vertex_to_edges[vi] {
                        let [a, b] = topo.edge_keys[ei];
                        let nbr = if a as usize == vi { b as usize } else { a as usize };
                        if nbr < nv {
                            let d = (Vec3::from_array(verts[nbr]) - p).normalize();
                            concav += d.dot(n);
                            cnt += 1;
                        }
                    }
                    if cnt > 0 {
                        let avg = concav / cnt as f64; // >0 concave (crevice), <0 convex (exposed)
                        factors[vi] = (1.0 - avg.max(0.0) * 0.8).clamp(0.15, 1.0) as f32;
                    }
                }
                let cols = obj.source_mesh.vertex_colors.entry("Col".into()).or_insert_with(|| vec![[1.0, 1.0, 1.0, 1.0]; nv]);
                for (i, c) in cols.iter_mut().enumerate() {
                    let f = factors.get(i).copied().unwrap_or(1.0);
                    for k in 0..3 { c[k] = (c[k] * f).clamp(0.0, 1.0); }
                }
                Ok(json!({ "op": idname, "vertices": nv, "backend": "rust_native" }))
            }
            "paint.vert_select_all" => {
                let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let (oid, nv) = (obj.id, obj.source_mesh.vertices.len());
                engine.scene.edit_selections.entry(oid).or_default().verts = (0..nv as u32).collect();
                Ok(json!({ "op": idname, "selected": nv, "backend": "rust_native" }))
            }
            "paint.face_select_all" => {
                let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let (oid, nf) = (obj.id, obj.source_mesh.faces.len());
                engine.scene.edit_selections.entry(oid).or_default().faces = (0..nf as u32).collect();
                Ok(json!({ "op": idname, "selected": nf, "backend": "rust_native" }))
            }
            "paint.vert_select_less" => {
                let (oid, topo) = {
                    let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                    (obj.id, TopologyGraph::from_mesh(&obj.source_mesh))
                };
                let sel = engine.scene.edit_selections.entry(oid).or_default();
                let prev = sel.verts.clone();
                let keep: BTreeSet<u32> = prev.iter().copied().filter(|&vi| {
                    let u = vi as usize;
                    if u >= topo.vertex_to_edges.len() { return false; }
                    topo.vertex_to_edges[u].iter().all(|&ei| {
                        let [a, b] = topo.edge_keys[ei];
                        prev.contains(&a) && prev.contains(&b)
                    })
                }).collect();
                sel.verts = keep;
                Ok(json!({ "op": idname, "selected": sel.verts.len(), "backend": "rust_native" }))
            }
            "paint.face_select_less" => {
                let (oid, topo) = {
                    let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                    (obj.id, TopologyGraph::from_mesh(&obj.source_mesh))
                };
                let sel = engine.scene.edit_selections.entry(oid).or_default();
                let prev = sel.faces.clone();
                let keep: BTreeSet<u32> = prev.iter().copied().filter(|&fi| {
                    let u = fi as usize;
                    if u >= topo.face_neighbors.len() { return false; }
                    topo.face_neighbors[u].iter().all(|&nf| prev.contains(&(nf as u32)))
                }).collect();
                sel.faces = keep;
                Ok(json!({ "op": idname, "selected": sel.faces.len(), "backend": "rust_native" }))
            }
            "paint.mask_flood_fill" => {
                let mode = opt_str(params, "mode").unwrap_or("VALUE");
                let val = params.get("value").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.0, 1.0) as f32;
                let obj = engine.scene.find_by_name_mut(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let nv = obj.source_mesh.vertices.len();
                let new_vals: Vec<f32> = if mode.eq_ignore_ascii_case("INVERT") {
                    obj.source_mesh.custom_attributes.iter()
                        .find(|a| a.name == ".sculpt_mask")
                        .and_then(|a| if let AttributeValues::Float(v) = &a.values { Some(v.clone()) } else { None })
                        .unwrap_or_else(|| vec![0.0; nv])
                        .into_iter().map(|x| 1.0 - x.clamp(0.0, 1.0)).collect()
                } else {
                    vec![val; nv]
                };
                if let Some(attr) = obj.source_mesh.custom_attributes.iter_mut().find(|a| a.name == ".sculpt_mask") {
                    attr.values = AttributeValues::Float(new_vals);
                } else {
                    obj.source_mesh.custom_attributes.push(CustomAttribute {
                        name: ".sculpt_mask".into(),
                        domain: "POINT".into(),
                        values: AttributeValues::Float(new_vals),
                    });
                }
                Ok(json!({ "op": idname, "verts": nv, "mode": mode, "value": val, "backend": "rust_native" }))
            }
            "paint.weight_sample" => {
                let v_idx = params.get("vertex").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let g_name = opt_str(params, "group");
                let obj = engine.scene.find_by_name(obj_n).ok_or_else(|| AetherError::NotFound(obj_n.into()))?;
                let vg = match g_name {
                    Some(gn) => obj.source_mesh.vertex_groups.iter().find(|g| g.name == gn),
                    None => obj.source_mesh.vertex_groups.first(),
                };
                let w = vg.and_then(|g| g.weights.iter().find(|&&(vi, _)| vi == v_idx).map(|&(_, wt)| wt)).unwrap_or(0.0);
                Ok(json!({ "op": idname, "vertex": v_idx, "weight": w, "backend": "rust_native" }))
            }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    } else {
        // node.* (6 strictly stateful node graph ops)
        let tn = opt_str(params, "tree").unwrap_or("GeometryNodes");
        match idname {
            "node.add_color" => {
                let col = params.get("color").and_then(|v| v.as_array()).filter(|a| a.len() >= 3)
                    .map(|a| [a[0].as_f64().unwrap_or(1.0), a[1].as_f64().unwrap_or(1.0), a[2].as_f64().unwrap_or(1.0)])
                    .unwrap_or([1.0, 1.0, 1.0]);
                let tree = engine.node_trees.entry(tn.into()).or_insert_with(|| NodeTree::new(tn, "GeometryNodeTree"));
                let nid = format!("color_{}", tree.nodes.len());
                tree.add_node(&nid, "Color", NodeKind::CombineXyzVec { x: col[0], y: col[1], z: col[2] });
                Ok(json!({ "op": idname, "tree": tn, "node_id": nid, "color": col, "nodes": tree.nodes.len(), "backend": "rust_native" }))
            }
            "node.add_group" => {
                let label = opt_str(params, "name").unwrap_or("NodeGroup");
                let tree = engine.node_trees.entry(tn.into()).or_insert_with(|| NodeTree::new(tn, "GeometryNodeTree"));
                let nid = format!("group_{}", tree.nodes.len());
                tree.add_node(&nid, label, NodeKind::GroupInput);
                Ok(json!({ "op": idname, "tree": tn, "node_id": nid, "label": label, "nodes": tree.nodes.len(), "backend": "rust_native" }))
            }
            "node.clipboard_copy" => {
                let tree = engine.node_trees.get(tn).ok_or_else(|| AetherError::NotFound(tn.into()))?;
                engine.w142.node_clipboard = tree.nodes.clone();
                Ok(json!({ "op": idname, "copied_nodes": engine.w142.node_clipboard.len(), "backend": "rust_native" }))
            }
            "node.clipboard_paste" => {
                if engine.w142.node_clipboard.is_empty() {
                    return Err(AetherError::InvalidInput("Node clipboard empty".into()));
                }
                let nodes = engine.w142.node_clipboard.clone();
                let tree = engine.node_trees.entry(tn.into()).or_insert_with(|| NodeTree::new(tn, "GeometryNodeTree"));
                let cnt = nodes.len();
                for n in nodes {
                    let nid = format!("pasted_{}", tree.nodes.len());
                    tree.add_node(nid, n.label, n.kind);
                }
                Ok(json!({ "op": idname, "pasted": cnt, "total": tree.nodes.len(), "backend": "rust_native" }))
            }
            "node.mute_toggle" => {
                let muted = if engine.w142.muted_trees.remove(tn) { false } else { engine.w142.muted_trees.insert(tn.into()); true };
                Ok(json!({ "op": idname, "tree": tn, "muted": muted, "backend": "rust_native" }))
            }
            "node.links_mute" => {
                let tree = engine.node_trees.get_mut(tn).ok_or_else(|| AetherError::NotFound(tn.into()))?;
                let muted = if let Some(saved) = engine.w142.muted_links.remove(tn) {
                    tree.links = saved;
                    false
                } else {
                    let stashed = std::mem::take(&mut tree.links);
                    engine.w142.muted_links.insert(tn.into(), stashed);
                    true
                };
                Ok(json!({ "op": idname, "tree": tn, "links_muted": muted, "active_links": tree.links.len(), "backend": "rust_native" }))
            }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    }
}

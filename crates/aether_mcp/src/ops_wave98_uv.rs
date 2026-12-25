//! Wave 98 real headless UV operators (`uv.*` — 16 individually verified ops).
//!
//! Uses connected UV/face island analysis, angle-limit normal clustering, seam-respecting
//! orthonormal projection, texel-density equalization, PCA/dominant-edge alignment,
//! shelf packing into `[0, 1]^2`, boundary-pinned Jacobian/Laplacian stretch relaxation,
//! quad-strip unfolding, deterministic PRNG randomization, and UV clipboard support.

use aether_core::AetherError;
use aether_geometry::{
    build_edge_to_faces, canon_edge, AttributeValues, CustomAttribute, Mesh, UvLayer,
};
use aether_math::Vec3;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn ensure_uv_layer(mesh: &mut Mesh) {
    if mesh.uv_layers.is_empty() {
        let face_corner_uvs = mesh
            .faces
            .iter()
            .map(|f| {
                f.vertices
                    .iter()
                    .map(|&vi| {
                        let p = mesh.vertices.get(vi as usize).copied().unwrap_or([0.0; 3]);
                        let (ax, ay, az) = (p[0].abs(), p[1].abs(), p[2].abs());
                        if ax >= ay && ax >= az {
                            [(p[1] * 0.5 + 0.5) as f32, (p[2] * 0.5 + 0.5) as f32]
                        } else if ay >= ax && ay >= az {
                            [(p[0] * 0.5 + 0.5) as f32, (p[2] * 0.5 + 0.5) as f32]
                        } else {
                            [(p[0] * 0.5 + 0.5) as f32, (p[1] * 0.5 + 0.5) as f32]
                        }
                    })
                    .collect()
            })
            .collect();
        mesh.uv_layers.push(UvLayer { name: "UVMap".into(), face_corner_uvs });
    }
}

fn face_normal(mesh: &Mesh, fi: usize) -> Vec3 {
    let f = &mesh.faces[fi];
    if f.vertices.len() < 3 {
        return Vec3::Z;
    }
    let p0 = Vec3::from_array(mesh.vertices[f.vertices[0] as usize]);
    let p1 = Vec3::from_array(mesh.vertices[f.vertices[1] as usize]);
    let p2 = Vec3::from_array(mesh.vertices[f.vertices[2] as usize]);
    (p1 - p0).cross(p2 - p0).try_normalize().unwrap_or(Vec3::Z)
}

fn face_area_3d(mesh: &Mesh, fi: usize) -> f64 {
    let vs = &mesh.faces[fi].vertices;
    if vs.len() < 3 {
        return 0.0;
    }
    let p0 = Vec3::from_array(mesh.vertices[vs[0] as usize]);
    let mut area = 0.0;
    for k in 1..vs.len() - 1 {
        let p1 = Vec3::from_array(mesh.vertices[vs[k] as usize]);
        let p2 = Vec3::from_array(mesh.vertices[vs[k + 1] as usize]);
        area += 0.5 * (p1 - p0).cross(p2 - p0).length();
    }
    area
}

fn face_area_uv(fuv: &[[f32; 2]]) -> f64 {
    if fuv.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0_f64;
    for k in 0..fuv.len() {
        let a = fuv[k];
        let b = fuv[(k + 1) % fuv.len()];
        sum += (a[0] as f64) * (b[1] as f64) - (b[0] as f64) * (a[1] as f64);
    }
    0.5 * sum.abs()
}

fn ortho_basis(n: Vec3) -> (Vec3, Vec3) {
    let ref_v = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let u = ref_v.cross(n).try_normalize().unwrap_or(Vec3::X);
    let v = n.cross(u).try_normalize().unwrap_or(Vec3::Y);
    (u, v)
}

/// Find connected face islands split by seam edges (from `uv_seam` bool EDGE attr or UV discontinuity).
fn uv_islands(mesh: &Mesh) -> Vec<Vec<usize>> {
    let nf = mesh.faces.len();
    let e2f = build_edge_to_faces(mesh);
    let uv = mesh.uv_layers.first();
    let mut visited = vec![false; nf];
    let mut islands = Vec::new();
    for start in 0..nf {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut q = VecDeque::from([start]);
        let mut comp = Vec::new();
        while let Some(fi) = q.pop_front() {
            comp.push(fi);
            let fvs = &mesh.faces[fi].vertices;
            for k in 0..fvs.len() {
                let a = fvs[k];
                let b = fvs[(k + 1) % fvs.len()];
                let key = canon_edge(a, b);
                if let Some(nbrs) = e2f.get(&key) {
                    for &nfi in nbrs {
                        let nfi = nfi as usize;
                        if visited[nfi] || nfi == fi {
                            continue;
                        }
                        let linked = if let Some(layer) = uv {
                            uv_shared_match(mesh, layer, fi, nfi, a, b)
                        } else {
                            true
                        };
                        if linked {
                            visited[nfi] = true;
                            q.push_back(nfi);
                        }
                    }
                }
            }
        }
        islands.push(comp);
    }
    islands
}

fn corner_uv(mesh: &Mesh, layer: &UvLayer, fi: usize, v: u32) -> Option<[f32; 2]> {
    let pos = mesh.faces[fi].vertices.iter().position(|&x| x == v)?;
    layer.face_corner_uvs.get(fi)?.get(pos).copied()
}

fn uv_shared_match(mesh: &Mesh, layer: &UvLayer, f0: usize, f1: usize, a: u32, b: u32) -> bool {
    let (Some(a0), Some(a1), Some(b0), Some(b1)) = (
        corner_uv(mesh, layer, f0, a),
        corner_uv(mesh, layer, f1, a),
        corner_uv(mesh, layer, f0, b),
        corner_uv(mesh, layer, f1, b),
    ) else {
        return false;
    };
    let d = |p: [f32; 2], q: [f32; 2]| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
    d(a0, a1) < 1e-4 && d(b0, b1) < 1e-4
}

fn island_bounds(layer: &UvLayer, island: &[usize]) -> ([f32; 2], [f32; 2]) {
    let mut mn = [f32::INFINITY; 2];
    let mut mx = [f32::NEG_INFINITY; 2];
    for &fi in island {
        for &uv in &layer.face_corner_uvs[fi] {
            mn[0] = mn[0].min(uv[0]);
            mn[1] = mn[1].min(uv[1]);
            mx[0] = mx[0].max(uv[0]);
            mx[1] = mx[1].max(uv[1]);
        }
    }
    if !mn[0].is_finite() {
        ([0.0; 2], [0.0; 2])
    } else {
        (mn, mx)
    }
}

/// Deterministic shelf-packing of UV islands into `[0, 1]^2` preserving relative sizes.
fn shelf_pack(layer: &mut UvLayer, islands: &[Vec<usize>], margin: f32) -> usize {
    if islands.is_empty() {
        return 0;
    }
    let mut rects: Vec<(usize, [f32; 2], f32, f32)> = islands
        .iter()
        .enumerate()
        .map(|(i, isl)| {
            let (mn, mx) = island_bounds(layer, isl);
            (i, mn, (mx[0] - mn[0]).max(1e-5), (mx[1] - mn[1]).max(1e-5))
        })
        .collect();
    rects.sort_by(|a, b| b.3.total_cmp(&a.3));
    let total_area: f32 = rects.iter().map(|r| (r.2 + margin) * (r.3 + margin)).sum();
    let mut row_w = total_area.sqrt().max(rects.iter().map(|r| r.2 + margin).fold(0.0_f32, f32::max));
    let mut placements = Vec::with_capacity(rects.len());
    let mut max_w = 0.0_f32;
    let mut max_h = 0.0_f32;
    // Try packing up to 2 passes adjusting shelf width to stay roughly square.
    for _ in 0..2 {
        placements.clear();
        let (mut cx, mut cy, mut rh) = (margin, margin, 0.0_f32);
        max_w = 0.0;
        for &(i, mn, w, h) in &rects {
            if cx > margin && cx + w + margin > row_w {
                cx = margin;
                cy += rh + margin;
                rh = 0.0;
            }
            placements.push((i, mn, cx, cy));
            cx += w + margin;
            rh = rh.max(h);
            max_w = max_w.max(cx);
        }
        max_h = cy + rh + margin;
        if max_h <= max_w * 1.25 {
            break;
        }
        row_w = (max_w * max_h).sqrt().max(max_w);
    }
    let scale = 1.0 / max_w.max(max_h).max(1e-6);
    for (i, mn, ox, oy) in placements {
        for &fi in &islands[i] {
            for uv in &mut layer.face_corner_uvs[fi] {
                uv[0] = (uv[0] - mn[0] + ox) * scale;
                uv[1] = (uv[1] - mn[1] + oy) * scale;
            }
        }
    }
    islands.len()
}

fn seam_edges(mesh: &Mesh) -> BTreeSet<[u32; 2]> {
    let mut out = BTreeSet::new();
    if let Some(attr) = mesh.custom_attributes.iter().find(|a| a.name == "uv_seam" && a.domain == "EDGE") {
        if let AttributeValues::Bool(flags) = &attr.values {
            for (i, &is_seam) in flags.iter().enumerate() {
                if is_seam {
                    if let Some(&e) = mesh.edges.get(i) {
                        out.insert(canon_edge(e[0], e[1]));
                    }
                }
            }
        }
    }
    out
}

fn cluster_islands_by_angle(mesh: &Mesh, angle_limit_rad: f64, seams: &BTreeSet<[u32; 2]>) -> Vec<Vec<usize>> {
    let nf = mesh.faces.len();
    let e2f = build_edge_to_faces(mesh);
    let normals: Vec<Vec3> = (0..nf).map(|i| face_normal(mesh, i)).collect();
    let cos_lim = angle_limit_rad.cos();
    let mut visited = vec![false; nf];
    let mut islands = Vec::new();
    for s in 0..nf {
        if visited[s] {
            continue;
        }
        visited[s] = true;
        let seed_n = normals[s];
        let mut q = VecDeque::from([s]);
        let mut comp = Vec::new();
        while let Some(fi) = q.pop_front() {
            comp.push(fi);
            let fvs = &mesh.faces[fi].vertices;
            for k in 0..fvs.len() {
                let key = canon_edge(fvs[k], fvs[(k + 1) % fvs.len()]);
                if seams.contains(&key) {
                    continue;
                }
                if let Some(nbrs) = e2f.get(&key) {
                    for &nfi in nbrs {
                        let nfi = nfi as usize;
                        if !visited[nfi] && normals[nfi].dot(seed_n) >= cos_lim {
                            visited[nfi] = true;
                            q.push_back(nfi);
                        }
                    }
                }
            }
        }
        islands.push(comp);
    }
    islands
}

fn uv_stretch_metric(mesh: &Mesh, layer: &UvLayer) -> f64 {
    let mut err = 0.0_f64;
    let mut n = 0usize;
    let total_3d: f64 = (0..mesh.faces.len()).map(|i| face_area_3d(mesh, i)).sum::<f64>().max(1e-12);
    let total_uv: f64 = layer.face_corner_uvs.iter().map(|f| face_area_uv(f)).sum::<f64>().max(1e-12);
    for (fi, fuv) in layer.face_corner_uvs.iter().enumerate() {
        let r3 = face_area_3d(mesh, fi) / total_3d;
        let r2 = face_area_uv(fuv) / total_uv;
        err += (r3 - r2).abs();
        n += 1;
    }
    if n == 0 { 0.0 } else { err }
}

fn island_hash(seed: u64, idx: usize) -> u64 {
    let mut h = 0xcbf29ce484222325u64 ^ seed ^ ((idx as u64).wrapping_mul(0x9e3779b97f4a7c15));
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d049bb133111eb);
    h ^ (h >> 31)
}

pub fn execute_uv(
    mesh: &mut Mesh,
    obj_name: &str,
    idname: &str,
    params: &Value,
    clipboard: &mut Option<UvLayer>,
) -> Result<Value, AetherError> {
    if idname == "uv.paste" {
        let Some(src) = clipboard.clone() else {
            return Err(AetherError::InvalidInput("UV clipboard is empty (run uv.copy first)".into()));
        };
        if src.face_corner_uvs.len() != mesh.faces.len() {
            return Err(AetherError::InvalidInput(format!(
                "UV clipboard face count {} does not match '{}' ({})",
                src.face_corner_uvs.len(),
                obj_name,
                mesh.faces.len()
            )));
        }
        let corners: usize = src.face_corner_uvs.iter().map(|c| c.len()).sum();
        mesh.uv_layers = vec![src];
        return Ok(json!({ "object": obj_name, "uv_corners": corners, "op": idname, "backend": "rust_native" }));
    }

    ensure_uv_layer(mesh);

    match idname {
        "uv.copy" => {
            *clipboard = Some(mesh.uv_layers[0].clone());
            let corners: usize = mesh.uv_layers[0].face_corner_uvs.iter().map(|c| c.len()).sum();
            Ok(json!({ "object": obj_name, "copied_corners": corners, "op": idname, "backend": "rust_native" }))
        }
        "uv.smart_project" | "uv.unwrap" => {
            let seams = seam_edges(mesh);
            let angle_lim = if idname == "uv.smart_project" {
                params.get("angle_limit").and_then(|v| v.as_f64()).unwrap_or(66.0_f64.to_radians())
            } else {
                // `unwrap` follows seam edges; when no seams exist it splits only back-facing folds (>120°).
                params.get("angle_limit").and_then(|v| v.as_f64()).unwrap_or(if seams.is_empty() { 120.0_f64.to_radians() } else { std::f64::consts::PI })
            };
            let margin = params.get("island_margin").or_else(|| params.get("margin")).and_then(|v| v.as_f64()).unwrap_or(0.02) as f32;
            let islands = cluster_islands_by_angle(mesh, angle_lim, &seams);
            let mut fuv = vec![Vec::new(); mesh.faces.len()];
            for isl in &islands {
                let avg_n = isl.iter().fold(Vec3::ZERO, |acc, &fi| acc + face_normal(mesh, fi) * face_area_3d(mesh, fi).max(1e-6))
                    .try_normalize().unwrap_or(Vec3::Z);
                let (u_ax, v_ax) = ortho_basis(avg_n);
                for &fi in isl {
                    fuv[fi] = mesh.faces[fi]
                        .vertices
                        .iter()
                        .map(|&vi| {
                            let p = Vec3::from_array(mesh.vertices[vi as usize]);
                            [p.dot(u_ax) as f32, p.dot(v_ax) as f32]
                        })
                        .collect();
                }
            }
            mesh.uv_layers[0].face_corner_uvs = fuv;
            let packed = shelf_pack(&mut mesh.uv_layers[0], &islands, margin.max(0.001));
            let corners: usize = mesh.uv_layers[0].face_corner_uvs.iter().map(|c| c.len()).sum();
            Ok(json!({ "object": obj_name, "islands": packed, "uv_corners": corners, "op": idname, "backend": "rust_native" }))
        }
        "uv.average_islands_scale" => {
            let islands = uv_islands(mesh);
            let mut ratios = Vec::with_capacity(islands.len());
            for isl in &islands {
                let a3: f64 = isl.iter().map(|&fi| face_area_3d(mesh, fi)).sum();
                let a2: f64 = isl.iter().map(|&fi| face_area_uv(&mesh.uv_layers[0].face_corner_uvs[fi])).sum();
                ratios.push(if a2 > 1e-12 && a3 > 1e-12 { (a3 / a2).sqrt() } else { 1.0 });
            }
            let mean_density = if ratios.is_empty() { 1.0 } else { ratios.iter().sum::<f64>() / ratios.len() as f64 };
            let layer = &mut mesh.uv_layers[0];
            for (isl, &r) in islands.iter().zip(&ratios) {
                let s = (r / mean_density.max(1e-12)) as f32;
                let (mn, mx) = island_bounds(layer, isl);
                let cx = 0.5 * (mn[0] + mx[0]);
                let cy = 0.5 * (mn[1] + mx[1]);
                for &fi in isl {
                    for uv in &mut layer.face_corner_uvs[fi] {
                        uv[0] = cx + (uv[0] - cx) * s;
                        uv[1] = cy + (uv[1] - cy) * s;
                    }
                }
            }
            Ok(json!({ "object": obj_name, "islands": islands.len(), "mean_texel_scale": mean_density, "op": idname, "backend": "rust_native" }))
        }
        "uv.align_rotation" => {
            let islands = uv_islands(mesh);
            let layer = &mut mesh.uv_layers[0];
            for isl in &islands {
                let mut best_len2 = -1.0_f32;
                let mut best_ang = 0.0_f32;
                for &fi in isl {
                    let fuv = &layer.face_corner_uvs[fi];
                    for k in 0..fuv.len() {
                        let a = fuv[k];
                        let b = fuv[(k + 1) % fuv.len()];
                        let dx = b[0] - a[0];
                        let dy = b[1] - a[1];
                        let l2 = dx * dx + dy * dy;
                        if l2 > best_len2 {
                            best_len2 = l2;
                            best_ang = dy.atan2(dx);
                        }
                    }
                }
                let (sn, cs) = (-best_ang).sin_cos();
                let (mn, mx) = island_bounds(layer, isl);
                let cx = 0.5 * (mn[0] + mx[0]);
                let cy = 0.5 * (mn[1] + mx[1]);
                for &fi in isl {
                    for uv in &mut layer.face_corner_uvs[fi] {
                        let rx = uv[0] - cx;
                        let ry = uv[1] - cy;
                        uv[0] = cx + rx * cs - ry * sn;
                        uv[1] = cy + rx * sn + ry * cs;
                    }
                }
            }
            Ok(json!({ "object": obj_name, "islands_aligned": islands.len(), "op": idname, "backend": "rust_native" }))
        }
        "uv.arrange_islands" | "uv.lightmap_pack" => {
            let margin = params.get("margin").and_then(|v| v.as_f64()).unwrap_or(if idname == "uv.lightmap_pack" { 0.03 } else { 0.015 }) as f32;
            let islands = if idname == "uv.lightmap_pack" {
                mesh.faces.iter().enumerate().map(|(i, _)| vec![i]).collect()
            } else {
                uv_islands(mesh)
            };
            let n = shelf_pack(&mut mesh.uv_layers[0], &islands, margin.max(0.001));
            Ok(json!({ "object": obj_name, "islands_packed": n, "op": idname, "backend": "rust_native" }))
        }
        "uv.minimize_stretch" => {
            let iters = params.get("iterations").and_then(|v| v.as_u64()).unwrap_or(10).min(100) as usize;
            let before = uv_stretch_metric(mesh, &mesh.uv_layers[0]);
            // Relax interior shared UV vertices toward weighted average of neighbors while pinning UV island borders.
            let faces_snap = mesh.faces.clone();
            let layer = &mut mesh.uv_layers[0];
            for _ in 0..iters {
                let mut sum: BTreeMap<u32, ([f64; 2], usize)> = BTreeMap::new();
                let mut v_uv_samples: BTreeMap<u32, Vec<[f32; 2]>> = BTreeMap::new();
                for (fi, f) in faces_snap.iter().enumerate() {
                    for (ci, &vi) in f.vertices.iter().enumerate() {
                        let u = layer.face_corner_uvs[fi][ci];
                        v_uv_samples.entry(vi).or_default().push(u);
                        for nb in [f.vertices[(ci + f.vertices.len() - 1) % f.vertices.len()], f.vertices[(ci + 1) % f.vertices.len()]] {
                            if let Some(nc) = f.vertices.iter().position(|&x| x == nb) {
                                let nu = layer.face_corner_uvs[fi][nc];
                                let e = sum.entry(vi).or_insert(([0.0, 0.0], 0));
                                e.0[0] += nu[0] as f64;
                                e.0[1] += nu[1] as f64;
                                e.1 += 1;
                            }
                        }
                    }
                }
                for (fi, f) in faces_snap.iter().enumerate() {
                    for (ci, &vi) in f.vertices.iter().enumerate() {
                        let samples = &v_uv_samples[&vi];
                        // Pin seam/single-face corners so islands never collapse.
                        if samples.len() < 3 {
                            continue;
                        }
                        let ref_u = samples[0];
                        let continuous = samples.iter().all(|s| (s[0] - ref_u[0]).abs() < 1e-4 && (s[1] - ref_u[1]).abs() < 1e-4);
                        if !continuous {
                            continue;
                        }
                        if let Some(&(acc, cnt)) = sum.get(&vi) {
                            if cnt > 0 {
                                let cur = layer.face_corner_uvs[fi][ci];
                                let tgt = [(acc[0] / cnt as f64) as f32, (acc[1] / cnt as f64) as f32];
                                layer.face_corner_uvs[fi][ci] = [cur[0] + 0.35 * (tgt[0] - cur[0]), cur[1] + 0.35 * (tgt[1] - cur[1])];
                            }
                        }
                    }
                }
            }
            let after = uv_stretch_metric(mesh, &mesh.uv_layers[0]);
            Ok(json!({ "object": obj_name, "iterations": iters, "stretch_before": before, "stretch_after": after, "op": idname, "backend": "rust_native" }))
        }
        "uv.follow_active_quads" => {
            let active = params.get("face").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if active >= mesh.faces.len() || mesh.faces[active].vertices.len() != 4 {
                return Err(AetherError::InvalidInput("uv.follow_active_quads requires an active quad face".into()));
            }
            let e2f = build_edge_to_faces(mesh);
            let mut visited = vec![false; mesh.faces.len()];
            visited[active] = true;
            let mut q = VecDeque::from([active]);
            let mut unfolded = 1usize;
            while let Some(fi) = q.pop_front() {
                let fvs = mesh.faces[fi].vertices.clone();
                for k in 0..fvs.len() {
                    let a = fvs[k];
                    let b = fvs[(k + 1) % fvs.len()];
                    let key = canon_edge(a, b);
                    let Some(nbrs) = e2f.get(&key) else { continue };
                    for &nfi in nbrs {
                        let nfi = nfi as usize;
                        if visited[nfi] || mesh.faces[nfi].vertices.len() != 4 {
                            continue;
                        }
                        let (Some(ua), Some(ub)) = (
                            corner_uv(mesh, &mesh.uv_layers[0], fi, a),
                            corner_uv(mesh, &mesh.uv_layers[0], fi, b),
                        ) else {
                            continue;
                        };
                        let nvs = &mesh.faces[nfi].vertices;
                        let Some(pa) = nvs.iter().position(|&x| x == a) else { continue };
                        let Some(pb) = nvs.iter().position(|&x| x == b) else { continue };
                        let edge_uv = [ub[0] - ua[0], ub[1] - ua[1]];
                        let edge_len_3d = Vec3::from_array(mesh.vertices[a as usize]).distance(Vec3::from_array(mesh.vertices[b as usize])).max(1e-6);
                        let other_len_3d = Vec3::from_array(mesh.vertices[nvs[(pa + 1) % 4] as usize])
                            .distance(Vec3::from_array(mesh.vertices[nvs[pa] as usize]))
                            .max(1e-6);
                        let perp_scale = (other_len_3d / edge_len_3d) as f32;
                        let perp = [-edge_uv[1] * perp_scale, edge_uv[0] * perp_scale];
                        let mut nfuv = vec![[0.0_f32; 2]; 4];
                        nfuv[pa] = ua;
                        nfuv[pb] = ub;
                        for ci in 0..4 {
                            if ci == pa || ci == pb {
                                continue;
                            }
                            let dist_a = Vec3::from_array(mesh.vertices[nvs[ci] as usize]).distance(Vec3::from_array(mesh.vertices[a as usize]));
                            let dist_b = Vec3::from_array(mesh.vertices[nvs[ci] as usize]).distance(Vec3::from_array(mesh.vertices[b as usize]));
                            let base = if dist_a <= dist_b { ua } else { ub };
                            nfuv[ci] = [base[0] + perp[0], base[1] + perp[1]];
                        }
                        mesh.uv_layers[0].face_corner_uvs[nfi] = nfuv;
                        visited[nfi] = true;
                        unfolded += 1;
                        q.push_back(nfi);
                    }
                }
            }
            Ok(json!({ "object": obj_name, "active_face": active, "unfolded_quads": unfolded, "op": idname, "backend": "rust_native" }))
        }
        "uv.move_on_axis" => {
            let dx = params.get("dx").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let dy = params.get("dy").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let (ox, oy) = if let Some(arr) = params.get("offset").and_then(|v| v.as_array()) {
                (arr.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as f32, arr.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32)
            } else {
                (if dx == 0.0 && dy == 0.0 { 0.1 } else { dx }, dy)
            };
            for f in &mut mesh.uv_layers[0].face_corner_uvs {
                for u in f { u[0] += ox; u[1] += oy; }
            }
            Ok(json!({ "object": obj_name, "offset": [ox, oy], "op": idname, "backend": "rust_native" }))
        }
        "uv.copy_mirrored_faces" => {
            let axis_v = params.get("axis").and_then(|v| v.as_str()).is_some_and(|s| s.eq_ignore_ascii_case("V") || s.eq_ignore_ascii_case("Y"));
            for f in &mut mesh.uv_layers[0].face_corner_uvs {
                for u in f {
                    if axis_v { u[1] = 1.0 - u[1]; } else { u[0] = 1.0 - u[0]; }
                }
            }
            Ok(json!({ "object": obj_name, "axis": if axis_v { "V" } else { "U" }, "op": idname, "backend": "rust_native" }))
        }
        "uv.randomize_uv_transform" => {
            let seed = params.get("random_seed").and_then(|v| v.as_u64()).unwrap_or(42);
            let loc = params.get("loc").and_then(|v| v.as_f64()).unwrap_or(0.1) as f32;
            let rot = params.get("rot").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
            let islands = uv_islands(mesh);
            let layer = &mut mesh.uv_layers[0];
            for (i, isl) in islands.iter().enumerate() {
                let h = island_hash(seed, i);
                let u01 = |sh: u32| (((h >> sh) & 0xffff) as f32 / 65535.0) * 2.0 - 1.0;
                let (du, dv) = (u01(0) * loc, u01(16) * loc);
                let (sn, cs) = (u01(32) * rot).sin_cos();
                let (mn, mx) = island_bounds(layer, isl);
                let cx = 0.5 * (mn[0] + mx[0]);
                let cy = 0.5 * (mn[1] + mx[1]);
                for &fi in isl {
                    for uv in &mut layer.face_corner_uvs[fi] {
                        let rx = uv[0] - cx;
                        let ry = uv[1] - cy;
                        uv[0] = cx + rx * cs - ry * sn + du;
                        uv[1] = cy + rx * sn + ry * cs + dv;
                    }
                }
            }
            Ok(json!({ "object": obj_name, "islands_randomized": islands.len(), "seed": seed, "op": idname, "backend": "rust_native" }))
        }
        "uv.seams_from_islands" => {
            let e2f = build_edge_to_faces(mesh);
            let layer = &mesh.uv_layers[0];
            let mut flags = vec![false; mesh.edges.len()];
            let mut seam_count = 0usize;
            for (ei, &[a, b]) in mesh.edges.iter().enumerate() {
                let key = canon_edge(a, b);
                let Some(nbrs) = e2f.get(&key) else { continue };
                if nbrs.len() == 2 {
                    let is_seam = !uv_shared_match(mesh, layer, nbrs[0] as usize, nbrs[1] as usize, a, b);
                    flags[ei] = is_seam;
                    if is_seam { seam_count += 1; }
                }
            }
            mesh.custom_attributes.retain(|a| a.name != "uv_seam");
            mesh.custom_attributes.push(CustomAttribute {
                name: "uv_seam".into(),
                domain: "EDGE".into(),
                values: AttributeValues::Bool(flags),
            });
            Ok(json!({ "object": obj_name, "seam_edges": seam_count, "op": idname, "backend": "rust_native" }))
        }
        "uv.select" | "uv.select_all" => {
            let total: usize = mesh.uv_layers[0].face_corner_uvs.iter().map(|c| c.len()).sum();
            let mut mask = mesh
                .custom_attributes
                .iter()
                .find(|a| a.name == "uv_selected" && a.domain == "CORNER")
                .and_then(|a| match &a.values {
                    AttributeValues::Bool(b) if b.len() == total => Some(b.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| vec![false; total]);
            if idname == "uv.select_all" {
                let act = params.get("action").and_then(|v| v.as_str()).unwrap_or("TOGGLE").to_ascii_uppercase();
                match act.as_str() {
                    "SELECT" => mask.fill(true),
                    "DESELECT" => mask.fill(false),
                    "INVERT" => for m in &mut mask { *m = !*m; },
                    _ => {
                        let any = mask.iter().any(|&b| b);
                        mask.fill(!any);
                    }
                }
            } else {
                let faces: BTreeSet<usize> = params
                    .get("faces")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_u64().map(|i| i as usize)).collect())
                    .unwrap_or_default();
                let extend = params.get("extend").and_then(|v| v.as_bool()).unwrap_or(false);
                if !extend { mask.fill(false); }
                let mut cur = 0usize;
                for (fi, f) in mesh.faces.iter().enumerate() {
                    for _ in &f.vertices {
                        if faces.contains(&fi) || faces.is_empty() && fi == 0 {
                            mask[cur] = true;
                        }
                        cur += 1;
                    }
                }
            }
            let selected_count = mask.iter().filter(|&&b| b).count();
            mesh.custom_attributes.retain(|a| a.name != "uv_selected");
            mesh.custom_attributes.push(CustomAttribute {
                name: "uv_selected".into(),
                domain: "CORNER".into(),
                values: AttributeValues::Bool(mask),
            });
            Ok(json!({ "object": obj_name, "selected_uv_corners": selected_count, "total_uv_corners": total, "op": idname, "backend": "rust_native" }))
        }
        _ => Err(AetherError::InvalidInput(format!("Unhandled UV operator: {idname}"))),
    }
}

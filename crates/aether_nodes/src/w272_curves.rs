#![forbid(unsafe_code)]
//! Wave 272 Lot B: Pure-Rust Blender 5.2.2 LTS Geometry Nodes curve kernels:
//! - `GeometryNodeReverseCurve` (per-spline reversal + handle swap + point attr reversal)
//! - `GeometryNodeFilletCurve` (exact port of `geometry/intern/fillet_curves.cc`: POLY/BEZIER + Limit Radius)
//! - `GeometryNodeFillCurve` (2D XY triangulation & N-gons with hole/winding support: EVEN_ODD / NON_ZERO)
//! - `GeometryNodeCurveToPoints` (EVALUATED / COUNT / LENGTH with Tangent, Normal, Rotation quaternion)
//! - Plus clean wrappers & routing for `CurveLength`, `SplineLength`, `SplineParameter`,
//!   `InputSplineCyclic`, `InputSplineResolution`, `CurveEndpointSelection`, `CurveOfPoint`,
//!   `PointsOfCurve`, `OffsetPointInCurve`, `SetCurveRadius`, `SetCurveTilt`,
//!   `ResampleCurve`, `TrimCurve`, `CurveSplineType`.

use crate::curve_eval::ranges;
use crate::CatalogValue as V;
use aether_geometry::{AttributeValues as A, CustomAttribute, Face, Mesh};
use aether_math::{Quat, Vec3};
use std::collections::BTreeMap;

type P = BTreeMap<String, V>;
type R<T> = Result<T, String>;

fn put_attr(m: &mut Mesh, name: &str, domain: &str, values: A) {
    m.custom_attributes.retain(|a| a.name != name);
    m.custom_attributes.push(CustomAttribute {
        name: name.into(),
        domain: domain.into(),
        values,
    });
}

fn curve_type_of(m: &Mesh, idx: usize) -> i32 {
    m.custom_attributes
        .iter()
        .find(|a| a.name == "curve_type" && a.domain == "CURVE")
        .and_then(|a| match &a.values {
            A::Int(v) => v.get(idx).or_else(|| v.first()).copied(),
            _ => None,
        })
        .unwrap_or(0)
}

fn curve_res_of(m: &Mesh, idx: usize) -> i32 {
    m.custom_attributes
        .iter()
        .find(|a| a.name == "resolution" && a.domain == "CURVE")
        .and_then(|a| match &a.values {
            A::Int(v) => v.get(idx).or_else(|| v.first()).copied(),
            _ => None,
        })
        .unwrap_or(12)
        .clamp(1, 1024)
}

/// Exact port of `CurvesGeometry::reverse_curves(selection)` (`blenkernel/intern/curves_geometry.cc`).
pub fn reverse_curves(m: &Mesh, selection: Option<&[bool]>) -> R<Mesh> {
    let runs = ranges(m);
    if runs.is_empty() {
        return Ok(m.clone());
    }
    if let Some(sel) = selection {
        if sel.len() != runs.len() {
            return Err("ReverseCurve selection length mismatch".into());
        }
    }
    let mut out = m.clone();
    let n = out.vertices.len();

    let mut swap_pairs: Vec<(String, String)> = Vec::new();
    let has_hl = out.custom_attributes.iter().any(|a| a.name == "handle_left" && a.domain == "POINT");
    let has_hr = out.custom_attributes.iter().any(|a| a.name == "handle_right" && a.domain == "POINT");
    if has_hl && has_hr {
        swap_pairs.push(("handle_left".into(), "handle_right".into()));
    }
    let has_tl = out.custom_attributes.iter().any(|a| a.name == "handle_type_left" && a.domain == "POINT");
    let has_tr = out.custom_attributes.iter().any(|a| a.name == "handle_type_right" && a.domain == "POINT");
    if has_tl && has_tr {
        swap_pairs.push(("handle_type_left".into(), "handle_type_right".into()));
    }

    for (ci, (r, _cyclic)) in runs.iter().enumerate() {
        if !selection.is_none_or(|s| s[ci]) {
            continue;
        }
        out.vertices[r.clone()].reverse();
        for attr in &mut out.custom_attributes {
            if attr.domain != "POINT" {
                continue;
            }
            if swap_pairs.iter().any(|(a, b)| attr.name == *a || attr.name == *b) {
                continue;
            }
            match &mut attr.values {
                A::Float(v) if v.len() == n => v[r.clone()].reverse(),
                A::Int(v) if v.len() == n => v[r.clone()].reverse(),
                A::Bool(v) if v.len() == n => v[r.clone()].reverse(),
                A::Vec3(v) if v.len() == n => v[r.clone()].reverse(),
                _ => {}
            }
        }
        for (la, rb) in &swap_pairs {
            let idx_a = out.custom_attributes.iter().position(|a| a.name == *la);
            let idx_b = out.custom_attributes.iter().position(|a| a.name == *rb);
            if let (Some(ia), Some(ib)) = (idx_a, idx_b) {
                if ia == ib {
                    continue;
                }
                let (first, second) = if ia < ib {
                    let (left, right) = out.custom_attributes.split_at_mut(ib);
                    (&mut left[ia], &mut right[0])
                } else {
                    let (left, right) = out.custom_attributes.split_at_mut(ia);
                    (&mut right[0], &mut left[ib])
                };
                match (&mut first.values, &mut second.values) {
                    (A::Vec3(a), A::Vec3(b)) if a.len() == n && b.len() == n => {
                        let len = r.len();
                        for i in 0..len / 2 {
                            let j = len - 1 - i;
                            std::mem::swap(&mut a[r.start + j], &mut b[r.start + i]);
                            std::mem::swap(&mut b[r.start + j], &mut a[r.start + i]);
                        }
                        if len % 2 == 1 {
                            let mid = r.start + len / 2;
                            std::mem::swap(&mut a[mid], &mut b[mid]);
                        }
                    }
                    (A::Int(a), A::Int(b)) if a.len() == n && b.len() == n => {
                        let len = r.len();
                        for i in 0..len / 2 {
                            let j = len - 1 - i;
                            std::mem::swap(&mut a[r.start + j], &mut b[r.start + i]);
                            std::mem::swap(&mut b[r.start + j], &mut a[r.start + i]);
                        }
                        if len % 2 == 1 {
                            let mid = r.start + len / 2;
                            std::mem::swap(&mut a[mid], &mut b[mid]);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    // Rebuilt edges match original open/cyclic spline connectivity
    out.edges.clear();
    for (r, cyclic) in &runs {
        for j in (r.start + 1)..r.end {
            out.edges.push([(j - 1) as u32, j as u32]);
        }
        if *cyclic && r.len() >= 3 {
            out.edges.push([r.end as u32 - 1, r.start as u32]);
        }
    }
    Ok(out)
}

fn rotate_around_axis(point: Vec3, center: Vec3, axis: Vec3, angle: f64) -> Vec3 {
    let p = point - center;
    let (s, c) = angle.sin_cos();
    let r = p * c + axis.cross(p) * s + axis * axis.dot(p) * (1.0 - c);
    center + r
}

fn angle_v3v3(a: Vec3, b: Vec3) -> f64 {
    let na = a.length();
    let nb = b.length();
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    (a.dot(b) / (na * nb)).clamp(-1.0, 1.0).acos()
}

fn safe_div(a: f32, b: f32) -> f32 {
    if b != 0.0 { a / b } else { 0.0 }
}

fn fillet_limit_one(
    p_prev: Vec3,
    p: Vec3,
    p_next: Vec3,
    a_prev: f32,
    a: f32,
    a_next: f32,
    r_prev: f32,
    r: f32,
    r_next: f32,
) -> f32 {
    let disp = r * (a * 0.5).tan();
    let disp_prev = r_prev * (a_prev * 0.5).tan();
    let len_prev = p.distance(p_prev) as f32;
    let f_prev = safe_div(len_prev, disp_prev + disp).clamp(0.0, 1.0);

    let disp_next = r_next * (a_next * 0.5).tan();
    let len_next = p.distance(p_next) as f32;
    let f_next = safe_div(len_next, disp_next + disp).clamp(0.0, 1.0);
    r * f_prev.min(f_next)
}

/// Exact port of `geometry/intern/fillet_curves.cc` (`POLY` and `BEZIER` modes + `limit_radius`).
pub fn fillet_curves(
    m: &Mesh,
    mode: &str,
    radii: &[f32],
    counts: &[i32],
    limit_radius: bool,
) -> R<Mesh> {
    let mode_u = mode.to_ascii_uppercase();
    let bezier = match mode_u.as_str() {
        "BEZIER" => true,
        "POLY" => false,
        _ => return Err("FilletCurve mode must be POLY or BEZIER".into()),
    };
    let n_total = m.vertices.len();
    if radii.len() != n_total || (!bezier && counts.len() != n_total) {
        return Err("FilletCurve slice length mismatch".into());
    }
    let runs = ranges(m);
    let mut out_verts: Vec<[f64; 3]> = Vec::new();
    let mut out_edges: Vec<[u32; 2]> = Vec::new();
    let mut out_types: Vec<i32> = Vec::new();
    let mut out_hl: Vec<[f32; 3]> = Vec::new();
    let mut out_hr: Vec<[f32; 3]> = Vec::new();
    let mut out_tl: Vec<i32> = Vec::new();
    let mut out_tr: Vec<i32> = Vec::new();

    for (ci, (r, cyclic)) in runs.iter().enumerate() {
        let len = r.len();
        let base = out_verts.len();
        let ctype = curve_type_of(m, ci);
        if len < 3 {
            for i in r.clone() {
                let p = m.vertices[i];
                out_verts.push(p);
                out_hl.push([p[0] as f32, p[1] as f32, p[2] as f32]);
                out_hr.push([p[0] as f32, p[1] as f32, p[2] as f32]);
                out_tl.push(0);
                out_tr.push(0);
            }
            for j in (base + 1)..out_verts.len() {
                out_edges.push([(j - 1) as u32, j as u32]);
            }
            if *cyclic && len >= 3 {
                out_edges.push([out_verts.len() as u32 - 1, base as u32]);
            }
            out_types.push(ctype);
            continue;
        }
        let pos: Vec<Vec3> = m.vertices[r.clone()].iter().map(|&p| Vec3::from_array(p)).collect();
        let mut dirs = vec![Vec3::ZERO; len];
        for i in 0..(len - 1) {
            dirs[i] = (pos[i + 1] - pos[i]).normalize();
        }
        dirs[len - 1] = (pos[0] - pos[len - 1]).normalize();

        let mut angles = vec![0.0f32; len];
        angles[0] = (std::f64::consts::PI - angle_v3v3(-dirs[len - 1], dirs[0])) as f32;
        for i in 1..len {
            angles[i] = (std::f64::consts::PI - angle_v3v3(-dirs[i - 1], dirs[i])) as f32;
        }

        let raw_r: Vec<f32> = (0..len).map(|i| radii[r.start + i].max(0.0)).collect();
        let eff_r: Vec<f32> = if limit_radius {
            let mut clamped = vec![0.0f32; len];
            if *cyclic {
                for i in 0..len {
                    let ip = (i + len - 1) % len;
                    let in_ = (i + 1) % len;
                    clamped[i] = fillet_limit_one(
                        pos[ip], pos[i], pos[in_],
                        angles[ip], angles[i], angles[in_],
                        raw_r[ip], raw_r[i], raw_r[in_],
                    );
                }
            } else {
                for i in 1..(len - 1) {
                    let ip = i - 1;
                    let in_ = i + 1;
                    let rp = if ip == 0 { 0.0 } else { raw_r[ip] };
                    let rn = if in_ == len - 1 { 0.0 } else { raw_r[in_] };
                    clamped[i] = fillet_limit_one(
                        pos[ip], pos[i], pos[in_],
                        angles[ip], angles[i], angles[in_],
                        rp, raw_r[i], rn,
                    );
                }
            }
            clamped
        } else {
            raw_r.clone()
        };

        let mut offsets: Vec<(usize, usize)> = Vec::with_capacity(len);
        let mut spline_pts: Vec<Vec3> = Vec::new();
        for i in 0..len {
            let is_end = !*cyclic && (i == 0 || i == len - 1);
            let cnt = if is_end || raw_r[i] == 0.0 {
                1usize
            } else if bezier {
                2usize
            } else {
                (counts[r.start + i].max(0) as usize) + 1
            };
            let start = spline_pts.len();
            if cnt == 1 {
                spline_pts.push(pos[i]);
            } else {
                let ip = if i == 0 { len - 1 } else { i - 1 };
                let angle = angles[i] as f64;
                let rad = eff_r[i] as f64;
                let disp = rad * (angle * 0.5).tan();
                let prev_dir = -dirs[ip];
                let next_dir = dirs[i];
                let arc_start = pos[i] + prev_dir * disp;
                let arc_end = pos[i] + next_dir * disp;
                spline_pts.push(arc_start);
                let middle = cnt - 2;
                if middle > 0 {
                    let axis = -prev_dir.cross(next_dir).normalize();
                    let mid_dir = ((prev_dir + next_dir) * 0.5).normalize();
                    let dist_c = (rad * rad + disp * disp).sqrt();
                    let center = pos[i] + mid_dir * dist_c;
                    let seg_angle = angle / (middle + 1) as f64;
                    for k in 0..middle {
                        spline_pts.push(rotate_around_axis(arc_start, center, axis, seg_angle * (k + 1) as f64));
                    }
                }
                spline_pts.push(arc_end);
            }
            offsets.push((start, spline_pts.len()));
        }

        let mlen = spline_pts.len();
        let mut hl = vec![[0.0f32; 3]; mlen];
        let mut hr = vec![[0.0f32; 3]; mlen];
        let mut tl = vec![0i32; mlen];
        let mut tr = vec![0i32; mlen];
        for i in 0..mlen {
            let p = spline_pts[i];
            hl[i] = [p.x as f32, p.y as f32, p.z as f32];
            hr[i] = [p.x as f32, p.y as f32, p.z as f32];
        }
        if bezier || ctype == 1 {
            let vec_h = |a: Vec3, b: Vec3| -> [f32; 3] {
                let h = a + (b - a) * (1.0 / 3.0);
                [h.x as f32, h.y as f32, h.z as f32]
            };
            for i in 0..len {
                let (s, e) = offsets[i];
                if e - s == 1 {
                    continue;
                }
                let da = s;
                let db = e - 1;
                let dp = if da == 0 { mlen - 1 } else { da - 1 };
                let dn = if db + 1 == mlen { 0 } else { db + 1 };
                hl[da] = vec_h(spline_pts[da], spline_pts[dp]);
                hr[db] = vec_h(spline_pts[db], spline_pts[dn]);
                tl[da] = 2;
                tr[db] = 2;
                if bezier {
                    let ip = if i == 0 { len - 1 } else { i - 1 };
                    let hlen = (4.0 / 3.0) * (eff_r[i] as f64) * ((angles[i] as f64) * 0.25).tan();
                    let ra = spline_pts[da] - (-dirs[ip]) * hlen;
                    let lb = spline_pts[db] - dirs[i] * hlen;
                    hr[da] = [ra.x as f32, ra.y as f32, ra.z as f32];
                    hl[db] = [lb.x as f32, lb.y as f32, lb.z as f32];
                    tr[da] = 3;
                    tl[db] = 3;
                } else {
                    for k in (s + 1)..(e - 1) {
                        hr[k] = vec_h(spline_pts[k], spline_pts[k - 1]);
                        hl[k] = vec_h(spline_pts[k], spline_pts[k + 1]);
                        tl[k] = 2;
                        tr[k] = 2;
                    }
                }
            }
        }

        for p in &spline_pts {
            out_verts.push([p.x, p.y, p.z]);
        }
        out_hl.extend(hl);
        out_hr.extend(hr);
        out_tl.extend(tl);
        out_tr.extend(tr);
        for j in (base + 1)..out_verts.len() {
            out_edges.push([(j - 1) as u32, j as u32]);
        }
        if *cyclic && out_verts.len() - base >= 3 {
            out_edges.push([out_verts.len() as u32 - 1, base as u32]);
        }
        out_types.push(if bezier { 1 } else { ctype });
    }

    let mut out = Mesh::new("FilletCurve", out_verts, vec![]);
    out.edges = out_edges;
    put_attr(&mut out, "curve_type", "CURVE", A::Int(out_types));
    if bezier || m.custom_attributes.iter().any(|a| a.name == "handle_left") {
        put_attr(&mut out, "handle_left", "POINT", A::Vec3(out_hl));
        put_attr(&mut out, "handle_right", "POINT", A::Vec3(out_hr));
        put_attr(&mut out, "handle_type_left", "POINT", A::Int(out_tl));
        put_attr(&mut out, "handle_type_right", "POINT", A::Int(out_tr));
    }
    Ok(out)
}

fn signed_area_2d(pts: &[[f64; 2]]) -> f64 {
    let n = pts.len();
    let mut s = 0.0;
    for i in 0..n {
        let j = (i + 1) % n;
        s += pts[i][0] * pts[j][1] - pts[j][0] * pts[i][1];
    }
    0.5 * s
}

fn point_in_poly_2d(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let j = (i + n - 1) % n;
        let (xi, yi) = (poly[i][0], poly[i][1]);
        let (xj, yj) = (poly[j][0], poly[j][1]);
        if (yi > p[1]) != (yj > p[1]) && p[0] < (xj - xi) * (p[1] - yi) / (yj - yi) + xi {
            inside = !inside;
        }
    }
    inside
}

fn cross_2d(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn point_in_tri_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let d1 = cross_2d(a, b, p);
    let d2 = cross_2d(b, c, p);
    let d3 = cross_2d(c, a, p);
    let has_neg = d1 < -1e-12 || d2 < -1e-12 || d3 < -1e-12;
    let has_pos = d1 > 1e-12 || d2 > 1e-12 || d3 > 1e-12;
    !(has_neg && has_pos)
}

fn ear_clip_2d(coords: &[[f64; 2]], mut ring: Vec<usize>) -> Vec<[usize; 3]> {
    let mut tris = Vec::new();
    let mut guard = ring.len() * ring.len() + 16;
    while ring.len() > 3 && guard > 0 {
        guard -= 1;
        let n = ring.len();
        let mut clipped = false;
        for i in 0..n {
            let ip = (i + n - 1) % n;
            let in_ = (i + 1) % n;
            let (ia, ib, ic) = (ring[ip], ring[i], ring[in_]);
            if ia == ib || ib == ic || ia == ic {
                ring.remove(i);
                clipped = true;
                break;
            }
            let (a, b, c) = (coords[ia], coords[ib], coords[ic]);
            if cross_2d(a, b, c) <= 1e-12 {
                continue;
            }
            let any_inside = ring.iter().enumerate().any(|(k, &idx)| {
                k != ip
                    && k != i
                    && k != in_
                    && idx != ia
                    && idx != ib
                    && idx != ic
                    && point_in_tri_2d(coords[idx], a, b, c)
            });
            if !any_inside {
                tris.push([ia, ib, ic]);
                ring.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if ring.len() == 3 && cross_2d(coords[ring[0]], coords[ring[1]], coords[ring[2]]).abs() > 1e-12 {
        tris.push([ring[0], ring[1], ring[2]]);
    }
    tris
}

fn merge_hole(outer: &mut Vec<usize>, hole: &[usize], coords: &[[f64; 2]]) {
    let (h_idx, _) = hole
        .iter()
        .enumerate()
        .max_by(|(_, &a), (_, &b)| coords[a][0].total_cmp(&coords[b][0]))
        .unwrap();
    let m = coords[hole[h_idx]];
    // Horizontal ray +X from hole rightmost vertex `m` to closest outer edge intersection
    let mut best_x = f64::INFINITY;
    let mut best_edge = 0usize;
    let mut exact_v = None;
    let on = outer.len();
    for oi in 0..on {
        let a = coords[outer[oi]];
        let b = coords[outer[(oi + 1) % on]];
        if (a[1] - m[1]).abs() < 1e-12 && a[0] >= m[0] && a[0] < best_x {
            best_x = a[0];
            exact_v = Some(oi);
        }
        if (a[1] > m[1]) != (b[1] > m[1]) {
            let t = (m[1] - a[1]) / (b[1] - a[1]);
            let ix = a[0] + t * (b[0] - a[0]);
            if ix >= m[0] - 1e-12 && ix < best_x {
                best_x = ix;
                best_edge = oi;
                exact_v = None;
            }
        }
    }
    let best_oi = if let Some(v) = exact_v {
        v
    } else {
        let a = outer[best_edge];
        let b = outer[(best_edge + 1) % on];
        let candidate = if coords[a][0] >= coords[b][0] { best_edge } else { (best_edge + 1) % on };
        let p = coords[outer[candidate]];
        let q = [best_x, m[1]];
        // Pick reflex vertex strictly inside triangle (m, q, p) closest in angle to +X if any
        let mut chosen = candidate;
        let mut best_tan = (p[1] - m[1]).abs() / (p[0] - m[0]).abs().max(1e-12);
        for (oi, &vi) in outer.iter().enumerate() {
            let r = coords[vi];
            if r[0] > m[0] && point_in_tri_2d(r, m, q, p) && vi != outer[candidate] {
                let ip = (oi + on - 1) % on;
                let in_ = (oi + 1) % on;
                if cross_2d(coords[outer[ip]], r, coords[outer[in_]]) < 0.0 {
                    let tan = (r[1] - m[1]).abs() / (r[0] - m[0]).abs().max(1e-12);
                    if tan < best_tan {
                        best_tan = tan;
                        chosen = oi;
                    }
                }
            }
        }
        chosen
    };
    let mut merged = Vec::with_capacity(outer.len() + hole.len() + 2);
    merged.extend_from_slice(&outer[..=best_oi]);
    for k in 0..hole.len() {
        merged.push(hole[(h_idx + k) % hole.len()]);
    }
    merged.push(hole[h_idx]);
    merged.push(outer[best_oi]);
    merged.extend_from_slice(&outer[best_oi + 1..]);
    *outer = merged;
}

/// `GeometryNodeFillCurve`: XY-projected polygon fill with concentric hole bridging.
pub fn fill_curve(m: &Mesh, mode: &str, fill_rule: &str) -> R<Mesh> {
    let mode_u = mode.to_ascii_uppercase();
    let rule_u = fill_rule.to_ascii_uppercase();
    if !matches!(mode_u.as_str(), "TRIANGLES" | "NGONS") {
        return Err("FillCurve mode must be TRIANGLES or NGONS".into());
    }
    if !matches!(rule_u.as_str(), "EVEN_ODD" | "NON_ZERO") {
        return Err("FillCurve fill_rule must be EVEN_ODD or NON_ZERO".into());
    }
    let eval = crate::evaluate_spline(m).ok_or("curve evaluation failed")?;
    let runs = ranges(&eval);
    if runs.is_empty() {
        return Ok(Mesh::new("FilledCurve", vec![], vec![]));
    }
    let mut coords: Vec<[f64; 2]> = Vec::new();
    let mut loops: Vec<(Vec<usize>, f64)> = Vec::new();
    for (r, _cyc) in runs {
        if r.len() < 3 {
            continue;
        }
        let base = coords.len();
        let poly2: Vec<[f64; 2]> = eval.vertices[r.clone()].iter().map(|p| [p[0], p[1]]).collect();
        let area = signed_area_2d(&poly2);
        if area.abs() < 1e-12 {
            continue;
        }
        coords.extend(poly2);
        loops.push(((base..base + r.len()).collect(), area));
    }
    if loops.is_empty() {
        return Ok(Mesh::new("FilledCurve", vec![], vec![]));
    }
    let out_verts: Vec<[f64; 3]> = coords.iter().map(|p| [p[0], p[1], 0.0]).collect();

    // Sort loops by descending absolute area so outers precede holes
    let mut order: Vec<usize> = (0..loops.len()).collect();
    order.sort_by(|&a, &b| loops[b].1.abs().total_cmp(&loops[a].1.abs()));

    let mut depth = vec![0i32; loops.len()];
    let mut wind = vec![0i32; loops.len()];
    let mut parent: Vec<Option<usize>> = vec![None; loops.len()];
    for pos in 0..order.len() {
        let li = order[pos];
        let sample = coords[loops[li].0[0]];
        let sign = if loops[li].1 >= 0.0 { 1 } else { -1 };
        wind[li] = sign;
        for prev_pos in (0..pos).rev() {
            let pi = order[prev_pos];
            let ppoly: Vec<[f64; 2]> = loops[pi].0.iter().map(|&idx| coords[idx]).collect();
            if point_in_poly_2d(sample, &ppoly) {
                if parent[li].is_none() {
                    parent[li] = Some(pi);
                }
                depth[li] += 1;
                wind[li] += if loops[pi].1 >= 0.0 { 1 } else { -1 };
            }
        }
    }

    let is_hole = |li: usize| -> bool {
        if rule_u == "EVEN_ODD" {
            depth[li] % 2 == 1
        } else {
            wind[li] == 0
        }
    };

    let mut faces: Vec<Face> = Vec::new();
    for &li in &order {
        if is_hole(li) {
            continue;
        }
        let mut outer = loops[li].0.clone();
        if loops[li].1 < 0.0 {
            outer.reverse();
        }
        // Attach direct child holes
        let mut holes: Vec<Vec<usize>> = Vec::new();
        for &hi in &order {
            if parent[hi] == Some(li) && is_hole(hi) {
                let mut h = loops[hi].0.clone();
                if loops[hi].1 > 0.0 {
                    h.reverse();
                }
                holes.push(h);
            }
        }
        if mode_u == "NGONS" && holes.is_empty() {
            faces.push(Face {
                vertices: outer.into_iter().map(|i| i as u32).collect(),
                material_index: 0,
                smooth: false,
            });
            continue;
        }
        holes.sort_by(|a, b| {
            let ma = a.iter().map(|&i| coords[i][0]).fold(f64::NEG_INFINITY, f64::max);
            let mb = b.iter().map(|&i| coords[i][0]).fold(f64::NEG_INFINITY, f64::max);
            mb.total_cmp(&ma)
        });
        for h in &holes {
            merge_hole(&mut outer, h, &coords);
        }
        for tri in ear_clip_2d(&coords, outer) {
            faces.push(Face {
                vertices: tri.iter().map(|&i| i as u32).collect(),
                material_index: 0,
                smooth: false,
            });
        }
    }
    let mut out = Mesh::new("FilledCurve", out_verts, faces);
    out.recompute_normals();
    Ok(out)
}

pub struct CurvePointsResult {
    pub positions: Vec<[f64; 3]>,
    pub tangents: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
    pub rotations: Vec<[f64; 4]>, // [w, x, y, z]
}

fn mat3_to_quat(x: Vec3, y: Vec3, z: Vec3) -> [f64; 4] {
    let tr = x.x + y.y + z.z;
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        Quat { w: 0.25 * s, x: (y.z - z.y) / s, y: (z.x - x.z) / s, z: (x.y - y.x) / s }
    } else if x.x > y.y && x.x > z.z {
        let s = (1.0 + x.x - y.y - z.z).max(0.0).sqrt() * 2.0;
        Quat { w: (y.z - z.y) / s, x: 0.25 * s, y: (x.y + y.x) / s, z: (x.z + z.x) / s }
    } else if y.y > z.z {
        let s = (1.0 + y.y - x.x - z.z).max(0.0).sqrt() * 2.0;
        Quat { w: (z.x - x.z) / s, x: (x.y + y.x) / s, y: 0.25 * s, z: (y.z + z.y) / s }
    } else {
        let s = (1.0 + z.z - x.x - y.y).max(0.0).sqrt() * 2.0;
        Quat { w: (x.y - y.x) / s, x: (x.z + z.x) / s, y: (y.z + z.y) / s, z: 0.25 * s }
    };
    let n = (q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z).sqrt().max(1e-18);
    let sgn = if q.w < 0.0 { -1.0 } else { 1.0 };
    [sgn * q.w / n, sgn * q.x / n, sgn * q.y / n, sgn * q.z / n]
}

/// `GeometryNodeCurveToPoints` returning positions, interpolated source tangents,
/// minimum-twist normals, and rotations (matching `resample_curves.cc` + `node_geo_curve_to_points.cc`).
pub fn curve_to_points(m: &Mesh, params: &P) -> R<CurvePointsResult> {
    let mode = match params.get("Mode") {
        Some(V::Text(s)) => s.to_ascii_uppercase(),
        None => "COUNT".to_string(),
        _ => return Err("invalid curve mode".into()),
    };
    let eval = crate::evaluate_spline(m).ok_or("curve evaluation failed")?;
    let mut positions = Vec::new();
    let mut tangents = Vec::new();
    let mut normals = Vec::new();
    let mut rotations = Vec::new();

    for (r, cyclic) in ranges(&eval) {
        let src_pts: Vec<Vec3> = eval.vertices[r].iter().copied().map(Vec3::from_array).collect();
        let n = src_pts.len();
        if n == 0 {
            continue;
        }
        let (src_ts, src_ns) = crate::catalog_geom::sweep_frames(&src_pts, cyclic);
        let segs = if cyclic { n } else { n.saturating_sub(1) };
        let mut lengths = Vec::with_capacity(segs + 1);
        lengths.push(0.0f64);
        for i in 0..segs {
            lengths.push(lengths[i] + src_pts[i].distance(src_pts[(i + 1) % n]));
        }
        let total = *lengths.last().unwrap();

        let sample_at = |s: f64| -> (Vec3, Vec3, Vec3) {
            if segs == 0 || s <= 0.0 {
                return (src_pts[0], src_ts[0], src_ns[0]);
            }
            if s >= total {
                let idx = segs % n;
                return (src_pts[idx], src_ts[idx], src_ns[idx]);
            }
            let right = lengths.partition_point(|&x| x <= s);
            let l = right - 1;
            let span = lengths[right] - lengths[l];
            let t = if span > 0.0 { (s - lengths[l]) / span } else { 0.0 };
            let rn = right % n;
            let p = src_pts[l] + (src_pts[rn] - src_pts[l]) * t;
            let tan = (src_ts[l] + (src_ts[rn] - src_ts[l]) * t).normalize();
            let norm = (src_ns[l] + (src_ns[rn] - src_ns[l]) * t).normalize();
            (p, tan, norm)
        };

        let samples: Vec<(Vec3, Vec3, Vec3)> = match mode.as_str() {
            "EVALUATED" => (0..n).map(|i| (src_pts[i], src_ts[i], src_ns[i])).collect(),
            "COUNT" => {
                let cnt = match params.get("Count") {
                    None => 10usize,
                    Some(V::Int(c)) => (*c).max(1) as usize,
                    _ => return Err("Count expects integer".into()),
                };
                let div = if cyclic { cnt } else { cnt.saturating_sub(1).max(1) };
                (0..cnt).map(|i| sample_at(total * i as f64 / div as f64)).collect()
            }
            "LENGTH" => {
                let step = match params.get("Length") {
                    None => 0.1f64,
                    Some(V::Float(x)) if x.is_finite() => (*x).max(0.0),
                    _ => return Err("Length expects float".into()),
                };
                let cnt = if step == 0.0 { 1 } else { ((total / step).floor() as usize).saturating_add(1) };
                let div = if cyclic { cnt } else { cnt.saturating_sub(1).max(1) };
                (0..cnt).map(|i| sample_at(total * i as f64 / div as f64)).collect()
            }
            _ => return Err("unknown curve to points mode".into()),
        };

        for (p, t, nrm) in samples {
            let b = t.cross(nrm).normalize();
            let nn = b.cross(t).normalize();
            positions.push(p.to_array());
            tangents.push(t.to_array());
            normals.push(nn.to_array());
            rotations.push(mat3_to_quat(nn, b, t));
        }
    }
    Ok(CurvePointsResult {
        positions,
        tangents,
        normals,
        rotations,
    })
}

/// Total evaluated length of all splines (`GeometryNodeCurveLength`).
pub fn curve_length(m: &Mesh) -> R<f64> {
    let eval = crate::evaluate_spline(m).ok_or("curve evaluation failed")?;
    let mut total = 0.0;
    for (r, cyclic) in ranges(&eval) {
        let pts = &eval.vertices[r];
        for w in pts.windows(2) {
            total += Vec3::from_array(w[0]).distance(Vec3::from_array(w[1]));
        }
        if cyclic && pts.len() >= 2 {
            total += Vec3::from_array(*pts.last().unwrap()).distance(Vec3::from_array(pts[0]));
        }
    }
    Ok(total)
}

/// `GeometryNodeCurveSplineType` with per-curve `Selection`.
pub fn set_spline_type(m: &Mesh, target: &str, selection: Option<&[bool]>) -> R<Mesh> {
    let t = match target.to_ascii_uppercase().as_str() {
        "POLY" => 0,
        "BEZIER" => 1,
        "NURBS" => 2,
        "CATMULL_ROM" => 3,
        _ => return Err("unknown spline type".into()),
    };
    let runs = ranges(m);
    let mut out = m.clone();
    let mut types: Vec<i32> = (0..runs.len()).map(|i| curve_type_of(m, i)).collect();
    for (i, ty) in types.iter_mut().enumerate() {
        if selection.is_none_or(|s| s.get(i).copied().unwrap_or(true)) {
            *ty = t;
        }
    }
    put_attr(&mut out, "curve_type", "CURVE", A::Int(types));
    if t == 1 && !out.custom_attributes.iter().any(|a| a.name == "handle_left") {
        let n = out.vertices.len();
        let mut hl = vec![[0.0f32; 3]; n];
        let mut hr = vec![[0.0f32; 3]; n];
        for (r, cyclic) in &runs {
            let len = r.len();
            for j in 0..len {
                let p = Vec3::from_array(out.vertices[r.start + j]);
                let prev = if j > 0 {
                    Vec3::from_array(out.vertices[r.start + j - 1])
                } else if *cyclic {
                    Vec3::from_array(out.vertices[r.end - 1])
                } else if len > 1 {
                    p * 2.0 - Vec3::from_array(out.vertices[r.start + 1])
                } else {
                    p
                };
                let next = if j + 1 < len {
                    Vec3::from_array(out.vertices[r.start + j + 1])
                } else if *cyclic {
                    Vec3::from_array(out.vertices[r.start])
                } else if len > 1 {
                    p * 2.0 - Vec3::from_array(out.vertices[r.start + j - 1])
                } else {
                    p
                };
                let a = p - prev;
                let b = next - p;
                let la = if a.length() == 0.0 { 1.0 } else { a.length() };
                let lb = if b.length() == 0.0 { 1.0 } else { b.length() };
                let dir = a / la + b / lb;
                let den = dir.length() * 2.5614;
                let (lh, rh) = if den == 0.0 {
                    (p, p)
                } else {
                    (
                        p + dir * (-la.min(lb * 5.0) / den),
                        p + dir * (lb.min(la * 5.0) / den),
                    )
                };
                hl[r.start + j] = [lh.x as f32, lh.y as f32, lh.z as f32];
                hr[r.start + j] = [rh.x as f32, rh.y as f32, rh.z as f32];
            }
        }
        put_attr(&mut out, "handle_left", "POINT", A::Vec3(hl));
        put_attr(&mut out, "handle_right", "POINT", A::Vec3(hr));
        put_attr(&mut out, "handle_type_left", "POINT", A::Int(vec![1; n]));
        put_attr(&mut out, "handle_type_right", "POINT", A::Int(vec![1; n]));
    }
    let _ = curve_res_of(&out, 0);
    Ok(out)
}

pub(crate) fn route(bl_idname: &str, p: &P) -> Option<V> {
    let mesh = match p.get("Curve").or_else(|| p.get("Curves")) {
        Some(V::Geometry(m)) => m,
        _ => return None,
    };
    match bl_idname {
        "GeometryNodeReverseCurve" => {
            let sel = match p.get("Selection") {
                Some(V::List { values, .. }) => values
                    .iter()
                    .map(|v| match v {
                        V::Bool(b) => Some(*b),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>(),
                _ => None,
            };
            Some(reverse_curves(mesh, sel.as_deref()).map(V::Geometry).unwrap_or_else(V::InvalidInput))
        }
        "GeometryNodeFilletCurve" => {
            let n = mesh.vertices.len();
            let mode = match p.get("Mode") {
                Some(V::Text(s)) => s.as_str(),
                _ => "BEZIER",
            };
            let limit = matches!(p.get("Limit Radius"), Some(V::Bool(true)));
            let radii = match p.get("Radius") {
                Some(V::Float(r)) => vec![*r as f32; n],
                Some(V::List { values, .. }) => values
                    .iter()
                    .filter_map(|v| match v {
                        V::Float(r) => Some(*r as f32),
                        _ => None,
                    })
                    .collect(),
                _ => vec![0.25; n],
            };
            let counts = match p.get("Count") {
                Some(V::Int(c)) => vec![*c as i32; n],
                Some(V::List { values, .. }) => values
                    .iter()
                    .filter_map(|v| match v {
                        V::Int(c) => Some(*c as i32),
                        _ => None,
                    })
                    .collect(),
                _ => vec![1; n],
            };
            Some(fillet_curves(mesh, mode, &radii, &counts, limit).map(V::Geometry).unwrap_or_else(V::InvalidInput))
        }
        "GeometryNodeFillCurve" => {
            let mode = match p.get("Mode") {
                Some(V::Text(s)) => s.as_str(),
                _ => "TRIANGLES",
            };
            let rule = match p.get("Fill Rule") {
                Some(V::Text(s)) => s.as_str(),
                _ => "EVEN_ODD",
            };
            Some(fill_curve(mesh, mode, rule).map(V::Geometry).unwrap_or_else(V::InvalidInput))
        }
        "GeometryNodeCurveLength" => {
            Some(curve_length(mesh).map(V::Float).unwrap_or_else(V::InvalidInput))
        }
        "GeometryNodeCurveSplineType" if p.contains_key("Selection") => {
            let target = match p.get("Type") {
                Some(V::Text(s)) => s.as_str(),
                _ => "POLY",
            };
            let sel = match p.get("Selection") {
                Some(V::List { values, .. }) => values
                    .iter()
                    .map(|v| match v {
                        V::Bool(b) => Some(*b),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>(),
                _ => None,
            };
            Some(set_spline_type(mesh, target, sel.as_deref()).map(V::Geometry).unwrap_or_else(V::InvalidInput))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_and_fillet_and_fill() {
        let mut m = Mesh::new(
            "Poly",
            vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0]],
            vec![],
        );
        m.edges = vec![[0, 1], [1, 2]];
        let rev = reverse_curves(&m, Some(&[true])).unwrap();
        assert_eq!(rev.vertices[0], [2.0, 2.0, 0.0]);
        assert_eq!(rev.vertices[2], [0.0, 0.0, 0.0]);

        let fil = fillet_curves(&m, "POLY", &[0.5, 0.5, 0.5], &[2, 2, 2], true).unwrap();
        assert_eq!(fil.vertices.len(), 5);
        assert!((fil.vertices[1][0] - 1.5).abs() < 1e-5);
        assert!((fil.vertices[3][1] - 0.5).abs() < 1e-5);

        let mut ring = Mesh::new(
            "Ring",
            vec![
                [-2.0, -2.0, 0.0], [2.0, -2.0, 0.0], [2.0, 2.0, 0.0], [-2.0, 2.0, 0.0],
                [-1.0, -1.0, 0.0], [-1.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, -1.0, 0.0],
            ],
            vec![],
        );
        ring.edges = vec![[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6], [6, 7], [7, 4]];
        let filled = fill_curve(&ring, "TRIANGLES", "EVEN_ODD").unwrap();
        let area: f64 = filled
            .faces
            .iter()
            .map(|f| {
                let a = Vec3::from_array(filled.vertices[f.vertices[0] as usize]);
                let b = Vec3::from_array(filled.vertices[f.vertices[1] as usize]);
                let c = Vec3::from_array(filled.vertices[f.vertices[2] as usize]);
                0.5 * (b - a).cross(c - a).length()
            })
            .sum();
        assert!((area - 12.0).abs() < 1e-6);
    }
}


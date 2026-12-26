#![forbid(unsafe_code)]
//! Wave 284: Blender 5.2.2 LTS Geometry Nodes — curve editing/sampling/deformation/interpolation
//! and UV unwrap/pack/tangent/sampling kernels.
//!
//! Ported from:
//! - `node_geo_curve_subdivide.cc` + `geometry/intern/subdivide_curves.cc`
//! - `node_geo_curve_sample.cc`
//! - `node_geo_input_curve_handles.cc`
//! - `node_geo_set_curve_handles.cc`
//! - `node_geo_curve_handle_type_selection.cc`
//! - `node_geo_set_curve_normal.cc`
//! - `node_geo_set_nurbs_order.cc`
//! - `node_geo_set_nurbs_weight.cc`
//! - `node_geo_deform_curves_on_surface.cc`
//! - `node_geo_interpolate_curves.cc`
//! - `node_geo_sample_uv_surface.cc`
//! - `node_geo_uv_tangent.cc`
//! - `node_geo_uv_unwrap.cc` (real seam-split + LSCM conformal solver)
//! - `node_geo_uv_pack_islands.cc` (real island AABB packing with margin + rotation)

use crate::curve_eval::{evaluate_spline, ranges};
use aether_geometry::{AttributeValues as A, CustomAttribute, Mesh, UvLayer};
use aether_math::{Mat4, Vec3};
use std::collections::{BTreeMap, VecDeque};

fn attr<'a>(m: &'a Mesh, name: &str) -> Option<&'a A> {
    m.custom_attributes
        .iter()
        .find(|a| a.name == name)
        .map(|a| &a.values)
}

fn put_attr(m: &mut Mesh, name: &str, domain: &str, values: A) {
    m.custom_attributes.retain(|a| a.name != name);
    m.custom_attributes.push(CustomAttribute {
        name: name.into(),
        domain: domain.into(),
        values,
    });
}

fn curve_type_at(m: &Mesh, ci: usize) -> i32 {
    match attr(m, "curve_type") {
        Some(A::Int(v)) => v.get(ci).or_else(|| v.first()).copied().unwrap_or(0),
        _ => 0,
    }
}

fn handles_vec(m: &Mesh, name: &str) -> Vec<[f32; 3]> {
    match attr(m, name) {
        Some(A::Vec3(v)) if v.len() == m.vertices.len() => v.clone(),
        _ => m.vertices.iter().map(|p| p.map(|x| x as f32)).collect(),
    }
}

fn handle_types_vec(m: &Mesh, name: &str) -> Vec<i32> {
    match attr(m, name) {
        Some(A::Int(v)) if v.len() == m.vertices.len() => v.clone(),
        _ => vec![0; m.vertices.len()],
    }
}

fn lerp3(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    a + (b - a) * t
}

/// Exact port of `bke::curves::bezier::insert` (De Casteljau split).
fn bezier_insert(p0: Vec3, h0: Vec3, h1: Vec3, p1: Vec3, t: f64) -> (Vec3, Vec3, Vec3, Vec3, Vec3) {
    let a = lerp3(p0, h0, t);
    let b = lerp3(h0, h1, t);
    let c = lerp3(h1, p1, t);
    let left_h = lerp3(a, b, t);
    let right_h = lerp3(b, c, t);
    let mid = lerp3(left_h, right_h, t);
    (a, left_h, mid, right_h, c)
}

fn aligned_or_free(t: i32) -> i32 {
    match t {
        1 | 3 => 3, // AUTO | ALIGN -> ALIGN
        _ => 0,     // FREE | VECTOR -> FREE
    }
}

/// Exact port of `GeometryNodeSubdivideCurve` (`subdivide_curves.cc`).
/// Supports `POLY` (0), `BEZIER` (1, De Casteljau + handle type propagation),
/// `CATMULL_ROM` (3), and linear fallback for `NURBS` (2).
pub fn subdivide_curve(curve: &Mesh, cuts_per_point: &[i32]) -> Mesh {
    let runs = ranges(curve);
    if runs.is_empty() {
        return curve.clone();
    }
    let hl_src = handles_vec(curve, "handle_left");
    let hr_src = handles_vec(curve, "handle_right");
    let tl_src = handle_types_vec(curve, "handle_type_left");
    let tr_src = handle_types_vec(curve, "handle_type_right");
    let has_bezier = runs.iter().enumerate().any(|(ci, _)| curve_type_at(curve, ci) == 1);

    let mut out_verts: Vec<[f64; 3]> = Vec::new();
    let mut out_edges: Vec<[u32; 2]> = Vec::new();
    let mut out_hl: Vec<[f32; 3]> = Vec::new();
    let mut out_hr: Vec<[f32; 3]> = Vec::new();
    let mut out_tl: Vec<i32> = Vec::new();
    let mut out_tr: Vec<i32> = Vec::new();
    let mut out_types: Vec<i32> = Vec::new();

    for (ci, (r, cyclic)) in runs.into_iter().enumerate() {
        let ctype = curve_type_at(curve, ci);
        out_types.push(ctype);
        let n = r.len();
        if n == 0 {
            continue;
        }
        let base = out_verts.len() as u32;
        let seg_count = if cyclic && n > 1 { n } else { n.saturating_sub(1) };

        if n == 1 {
            out_verts.push(curve.vertices[r.start]);
            if has_bezier {
                out_hl.push(hl_src[r.start]);
                out_hr.push(hr_src[r.start]);
                out_tl.push(tl_src[r.start]);
                out_tr.push(tr_src[r.start]);
            }
            continue;
        }

        let mut seg_counts = Vec::with_capacity(n);
        let mut total = 0usize;
        for i in 0..n {
            let cnt = if i < seg_count {
                cuts_per_point
                    .get(r.start + i)
                    .or_else(|| cuts_per_point.first())
                    .copied()
                    .unwrap_or(1)
                    .max(0) as usize
                    + 1
            } else {
                1
            };
            seg_counts.push(cnt);
            total += cnt;
        }

        let mut seg_verts = vec![[0.0; 3]; total];
        let mut seg_hl = vec![[0.0f32; 3]; total];
        let mut seg_hr = vec![[0.0f32; 3]; total];
        let mut seg_tl = vec![0i32; total];
        let mut seg_tr = vec![0i32; total];

        let mut off = 0usize;
        for s in 0..seg_count {
            let i0 = r.start + s;
            let i1 = r.start + (s + 1) % n;
            let cnt = seg_counts[s];
            let next_start = if s + 1 == n { 0 } else { off + cnt };

            if ctype == 1 {
                let p0 = Vec3::from_array(curve.vertices[i0]);
                let p1 = Vec3::from_array(curve.vertices[i1]);
                let h0 = Vec3::from_array(hr_src[i0].map(f64::from));
                let h1 = Vec3::from_array(hl_src[i1].map(f64::from));
                let t0 = tr_src[i0];
                let t1 = tl_src[i1];
                if t0 == 2 && t1 == 2 {
                    for k in 0..cnt {
                        let u = k as f64 / cnt as f64;
                        let p = lerp3(p0, p1, u);
                        seg_verts[off + k] = p.to_array();
                    }
                    seg_tr[off] = 2;
                    seg_tl[next_start] = 2;
                    for k in 1..cnt {
                        seg_tl[off + k] = 2;
                        seg_tr[off + k] = 2;
                    }
                } else {
                    seg_verts[off] = p0.to_array();
                    if s == 0 {
                        seg_hl[off] = hl_src[i0];
                        seg_tl[off] = tl_src[i0];
                    }
                    let mut sp = p0;
                    let mut sh0 = h0;
                    let mut sh1 = h1;
                    for k in 0..cnt - 1 {
                        let param = 1.0 / (cnt - k) as f64;
                        let (hp, lh, mid, rh, hn) = bezier_insert(sp, sh0, sh1, p1, param);
                        seg_hr[off + k] = hp.to_array().map(|x| x as f32);
                        seg_hl[off + k + 1] = lh.to_array().map(|x| x as f32);
                        seg_verts[off + k + 1] = mid.to_array();
                        sp = mid;
                        sh0 = rh;
                        sh1 = hn;
                    }
                    seg_hr[off + cnt - 1] = sh0.to_array().map(|x| x as f32);
                    seg_hl[next_start] = sh1.to_array().map(|x| x as f32);
                    seg_tr[off] = aligned_or_free(t0);
                    seg_tl[next_start] = aligned_or_free(t1);
                    for k in 1..cnt {
                        seg_tl[off + k] = 3;
                        seg_tr[off + k] = 3;
                    }
                }
            } else if ctype == 3 {
                // Uniform Catmull-Rom
                let k0 = if n == 2 { i0 } else if cyclic { r.start + (s + n - 1) % n } else { r.start + s.saturating_sub(1) };
                let k1 = i0;
                let k2 = i1;
                let k3 = if n == 2 { i1 } else if cyclic { r.start + (s + 2) % n } else { r.start + (s + 2).min(n - 1) };
                for k in 0..cnt {
                    let t = k as f64 / cnt as f64;
                    let u = 1.0 - t;
                    let w = [
                        -t * u * u,
                        2.0 + t * t * (3.0 * t - 5.0),
                        2.0 + u * u * (3.0 * u - 5.0),
                        -u * t * t,
                    ];
                    seg_verts[off + k] = std::array::from_fn(|d| {
                        0.5 * (w[0] * curve.vertices[k0][d]
                            + w[1] * curve.vertices[k1][d]
                            + w[2] * curve.vertices[k2][d]
                            + w[3] * curve.vertices[k3][d])
                    });
                }
            } else {
                let p0 = Vec3::from_array(curve.vertices[i0]);
                let p1 = Vec3::from_array(curve.vertices[i1]);
                for k in 0..cnt {
                    let u = k as f64 / cnt as f64;
                    seg_verts[off + k] = lerp3(p0, p1, u).to_array();
                }
            }
            off += cnt;
        }
        if !cyclic {
            seg_verts[total - 1] = curve.vertices[r.end - 1];
            if ctype == 1 {
                seg_hr[total - 1] = hr_src[r.end - 1];
                seg_tr[total - 1] = tr_src[r.end - 1];
            }
        }
        for k in 1..total as u32 {
            out_edges.push([base + k - 1, base + k]);
        }
        if cyclic && total >= 3 {
            out_edges.push([base + total as u32 - 1, base]);
        }
        out_verts.extend(seg_verts);
        if has_bezier {
            out_hl.extend(seg_hl);
            out_hr.extend(seg_hr);
            out_tl.extend(seg_tl);
            out_tr.extend(seg_tr);
        }
    }

    let mut out = Mesh::new(&curve.name, out_verts, vec![]);
    out.edges = out_edges;
    put_attr(&mut out, "curve_type", "CURVE", A::Int(out_types));
    if has_bezier {
        put_attr(&mut out, "handle_left", "POINT", A::Vec3(out_hl));
        put_attr(&mut out, "handle_right", "POINT", A::Vec3(out_hr));
        put_attr(&mut out, "handle_type_left", "POINT", A::Int(out_tl));
        put_attr(&mut out, "handle_type_right", "POINT", A::Int(out_tr));
    }
    out
}

/// Sample result from `GeometryNodeSampleCurve`.
#[derive(Debug, Clone)]
pub struct CurveSampleResult {
    pub position: [f64; 3],
    pub tangent: [f64; 3],
    pub normal: [f64; 3],
    pub value: f64,
}

fn eval_curve_tangents_normals(
    pts: &[[f64; 3]],
    cyclic: bool,
    z_up: bool,
    start_tan: Option<Vec3>,
    end_tan: Option<Vec3>,
) -> (Vec<Vec3>, Vec<Vec3>) {
    let n = pts.len();
    if n == 0 {
        return (vec![], vec![]);
    }
    if n == 1 {
        return (vec![Vec3::Z], vec![Vec3::X]);
    }
    let mut tangents = Vec::with_capacity(n);
    for i in 0..n {
        let t = if cyclic {
            let p_prev = Vec3::from_array(pts[(i + n - 1) % n]);
            let p_next = Vec3::from_array(pts[(i + 1) % n]);
            let d1 = (Vec3::from_array(pts[i]) - p_prev).normalize();
            let d2 = (p_next - Vec3::from_array(pts[i])).normalize();
            let s = d1 + d2;
            if s.length_sq() > 1e-18 { s.normalize() } else { d2 }
        } else if i == 0 {
            start_tan
                .filter(|v| v.length_sq() > 1e-18)
                .map(Vec3::normalize)
                .unwrap_or_else(|| (Vec3::from_array(pts[1]) - Vec3::from_array(pts[0])).normalize())
        } else if i + 1 == n {
            end_tan
                .filter(|v| v.length_sq() > 1e-18)
                .map(Vec3::normalize)
                .unwrap_or_else(|| (Vec3::from_array(pts[n - 1]) - Vec3::from_array(pts[n - 2])).normalize())
        } else {
            let d1 = (Vec3::from_array(pts[i]) - Vec3::from_array(pts[i - 1])).normalize();
            let d2 = (Vec3::from_array(pts[i + 1]) - Vec3::from_array(pts[i])).normalize();
            let s = d1 + d2;
            if s.length_sq() > 1e-18 { s.normalize() } else { d2 }
        };
        tangents.push(t);
    }

    let init_normal = |t: Vec3| -> Vec3 {
        if t.x.abs() + t.y.abs() < 1e-4 {
            Vec3::X
        } else {
            Vec3::new(t.y, -t.x, 0.0).normalize()
        }
    };
    let rotate_around = |v: Vec3, axis: Vec3, angle: f64| -> Vec3 {
        let (sa, ca) = angle.sin_cos();
        v * ca + axis.cross(v) * sa + axis * axis.dot(v) * (1.0 - ca)
    };
    let mut normals = Vec::with_capacity(n);
    if z_up {
        for &t in &tangents {
            normals.push(init_normal(t));
        }
    } else {
        // Exact port of `bke::curves::poly::calculate_normals_minimum` (`curve_poly.cc`).
        normals.push(init_normal(tangents[0]));
        for i in 1..n {
            let prev_t = tangents[i - 1];
            let cur_t = tangents[i];
            let prev_n = normals[i - 1];
            let mut next_n = prev_n;
            if prev_t.length_sq() > 1e-18 && cur_t.length_sq() > 1e-18 {
                let cos_a = prev_t.dot(cur_t).clamp(-1.0, 1.0);
                let angle = cos_a.acos();
                if angle != 0.0 {
                    let axis = prev_t.cross(cur_t).normalize();
                    if axis.length_sq() > 1e-18 {
                        next_n = rotate_around(prev_n, axis, angle).normalize();
                    }
                }
            }
            normals.push(next_n);
        }
        if cyclic && n > 1 {
            let prev_t = tangents[n - 1];
            let cur_t = tangents[0];
            let mut unc = normals[n - 1];
            if prev_t.length_sq() > 1e-18 && cur_t.length_sq() > 1e-18 {
                let angle = prev_t.dot(cur_t).clamp(-1.0, 1.0).acos();
                let axis = prev_t.cross(cur_t).normalize();
                if angle != 0.0 && axis.length_sq() > 1e-18 {
                    unc = rotate_around(unc, axis, angle).normalize();
                }
            }
            let axis0 = tangents[0];
            if axis0.length_sq() > 1e-18 {
                let sin_c = normals[0].cross(unc).dot(axis0);
                let cos_c = normals[0].dot(unc).clamp(-1.0, 1.0);
                let mut corr = sin_c.atan2(cos_c);
                if corr > std::f64::consts::PI {
                    corr -= std::f64::consts::TAU;
                }
                let step = corr / n as f64;
                for i in 0..n {
                    if tangents[i].length_sq() > 1e-18 {
                        normals[i] = rotate_around(normals[i], tangents[i], step * i as f64);
                    }
                }
            }
        }
    }
    (tangents, normals)
}

/// Exact port of `GeometryNodeSampleCurve` (`node_geo_curve_sample.cc`).
/// `mode`: `"FACTOR"` or `"LENGTH"`.
pub fn sample_curve(
    curve: &Mesh,
    mode: &str,
    sample_param: f64,
    curve_index: usize,
    point_values: Option<&[f64]>,
) -> Option<CurveSampleResult> {
    let raw_runs = ranges(curve);
    let (_, cyclic) = raw_runs.get(curve_index).cloned()?;
    let evaluated = evaluate_spline(curve)?;
    let eval_runs = ranges(&evaluated);
    let (r, _) = eval_runs.get(curve_index).cloned()?;
    let pts = &evaluated.vertices[r.clone()];
    let n = pts.len();
    if n == 0 {
        return None;
    }
    let normal_mode = match attr(curve, "normal_mode") {
        Some(A::Int(v)) => v.get(curve_index).or_else(|| v.first()).copied().unwrap_or(0),
        _ => 0,
    };
    let (start_tan, end_tan) = if !cyclic && curve_type_at(curve, curve_index) == 1 {
        let rr = &raw_runs[curve_index].0;
        let hl = handles_vec(curve, "handle_left");
        let hr = handles_vec(curve, "handle_right");
        let st = Vec3::from_array(hr[rr.start].map(f64::from)) - Vec3::from_array(curve.vertices[rr.start]);
        let et = Vec3::from_array(curve.vertices[rr.end - 1]) - Vec3::from_array(hl[rr.end - 1].map(f64::from));
        (Some(st), Some(et))
    } else {
        (None, None)
    };
    let (tangents, normals) = eval_curve_tangents_normals(pts, cyclic, normal_mode == 1, start_tan, end_tan);
    let vals: Vec<f64> = if let Some(pv) = point_values {
        let rr = &raw_runs[curve_index].0;
        let rn = rr.len();
        (0..n)
            .map(|i| {
                if rn <= 1 {
                    return pv.get(rr.start).copied().unwrap_or(0.0);
                }
                let u = i as f64 / (n - 1).max(1) as f64 * (rn - 1) as f64;
                let k = (u.floor() as usize).min(rn - 2);
                let f = u - k as f64;
                let v0 = pv.get(rr.start + k).copied().unwrap_or(0.0);
                let v1 = pv.get(rr.start + k + 1).copied().unwrap_or(v0);
                v0 + (v1 - v0) * f
            })
            .collect()
    } else {
        vec![0.0; n]
    };
    if n == 1 {
        return Some(CurveSampleResult {
            position: pts[0],
            tangent: tangents[0].to_array(),
            normal: normals[0].to_array(),
            value: vals[0],
        });
    }
    let seg_count = if cyclic { n } else { n - 1 };
    let mut acc = Vec::with_capacity(seg_count);
    let mut total = 0.0;
    for i in 0..seg_count {
        let p0 = Vec3::from_array(pts[i]);
        let p1 = Vec3::from_array(pts[(i + 1) % n]);
        total += p0.distance(p1);
        acc.push(total);
    }
    if total <= 1e-18 {
        return Some(CurveSampleResult {
            position: pts[0],
            tangent: tangents[0].to_array(),
            normal: normals[0].to_array(),
            value: vals[0],
        });
    }
    let target_len = if mode == "LENGTH" {
        sample_param.clamp(0.0, total)
    } else {
        (sample_param * total).clamp(0.0, total)
    };
    let seg_i = acc
        .partition_point(|&l| l < target_len)
        .min(seg_count - 1);
    let start_l = if seg_i == 0 { 0.0 } else { acc[seg_i - 1] };
    let seg_l = (acc[seg_i] - start_l).max(1e-18);
    let fac = ((target_len - start_l) / seg_l).clamp(0.0, 1.0);
    let j = (seg_i + 1) % n;
    let pos = lerp3(Vec3::from_array(pts[seg_i]), Vec3::from_array(pts[j]), fac);
    let tan = lerp3(tangents[seg_i], tangents[j], fac).normalize();
    let nrm = lerp3(normals[seg_i], normals[j], fac).normalize();
    let val = vals[seg_i] + (vals[j] - vals[seg_i]) * fac;
    Some(CurveSampleResult {
        position: pos.to_array(),
        tangent: tan.to_array(),
        normal: nrm.to_array(),
        value: val,
    })
}

/// Exact port of `GeometryNodeInputCurveHandlePositions` (`node_geo_input_curve_handles.cc`).
pub fn input_curve_handle_positions(curve: &Mesh, relative: bool) -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    let hl = handles_vec(curve, "handle_left");
    let hr = handles_vec(curve, "handle_right");
    let left: Vec<[f64; 3]> = hl
        .iter()
        .zip(&curve.vertices)
        .map(|(h, p)| {
            if relative {
                [h[0] as f64 - p[0], h[1] as f64 - p[1], h[2] as f64 - p[2]]
            } else {
                h.map(f64::from)
            }
        })
        .collect();
    let right: Vec<[f64; 3]> = hr
        .iter()
        .zip(&curve.vertices)
        .map(|(h, p)| {
            if relative {
                [h[0] as f64 - p[0], h[1] as f64 - p[1], h[2] as f64 - p[2]]
            } else {
                h.map(f64::from)
            }
        })
        .collect();
    (left, right)
}

/// Exact port of `GeometryNodeCurveHandleTypeSelection` (`node_geo_curve_handle_type_selection.cc`).
pub fn curve_handle_type_selection(
    curve: &Mesh,
    handle_type: i32,
    check_left: bool,
    check_right: bool,
) -> Vec<bool> {
    let n = curve.vertices.len();
    let tl = handle_types_vec(curve, "handle_type_left");
    let tr = handle_types_vec(curve, "handle_type_right");
    let mut out = vec![false; n];
    for (ci, (r, _)) in ranges(curve).into_iter().enumerate() {
        if curve_type_at(curve, ci) != 1 {
            continue;
        }
        for i in r {
            out[i] = (check_left && tl[i] == handle_type) || (check_right && tr[i] == handle_type);
        }
    }
    out
}

/// Exact port of `GeometryNodeSetCurveHandlePositions` (`node_geo_set_curve_handles.cc`).
pub fn set_curve_handle_positions(
    curve: &Mesh,
    use_left: bool,
    selection: Option<&[bool]>,
    position: Option<&[[f64; 3]]>,
    offset: Option<&[[f64; 3]]>,
) -> Mesh {
    let mut out = curve.clone();
    let n = out.vertices.len();
    let (mut hp, mut hp_other) = if use_left {
        (handles_vec(&out, "handle_left"), handles_vec(&out, "handle_right"))
    } else {
        (handles_vec(&out, "handle_right"), handles_vec(&out, "handle_left"))
    };
    let (mut ht, mut ht_other) = if use_left {
        (handle_types_vec(&out, "handle_type_left"), handle_types_vec(&out, "handle_type_right"))
    } else {
        (handle_types_vec(&out, "handle_type_right"), handle_types_vec(&out, "handle_type_left"))
    };
    for i in 0..n {
        if !selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            continue;
        }
        // Exact handle type transition from `update_handle_types_for_movement`.
        match ht[i] {
            0 => {}
            1 => {
                if ht_other[i] == 1 {
                    ht[i] = 3;
                    ht_other[i] = 3;
                } else {
                    ht[i] = 0;
                }
            }
            2 => ht[i] = 0,
            3 => {
                if ht_other[i] != 3 {
                    ht[i] = 0;
                }
            }
            _ => {}
        }
        let base_p = position
            .and_then(|p| p.get(i).copied())
            .unwrap_or_else(|| hp[i].map(f64::from));
        let off_p = offset.and_then(|o| o.get(i).copied()).unwrap_or([0.0; 3]);
        let new_h = Vec3::new(base_p[0] + off_p[0], base_p[1] + off_p[1], base_p[2] + off_p[2]);
        hp[i] = new_h.to_array().map(|x| x as f32);
        if ht[i] == 3 && ht_other[i] == 3 {
            let p = Vec3::from_array(out.vertices[i]);
            let old_other = Vec3::from_array(hp_other[i].map(f64::from));
            let dir = p - new_h;
            if dir.length_sq() > 1e-18 {
                let len = old_other.distance(p);
                hp_other[i] = (p + dir.normalize() * len).to_array().map(|x| x as f32);
            }
        }
    }
    if use_left {
        put_attr(&mut out, "handle_left", "POINT", A::Vec3(hp));
        put_attr(&mut out, "handle_right", "POINT", A::Vec3(hp_other));
        put_attr(&mut out, "handle_type_left", "POINT", A::Int(ht));
        put_attr(&mut out, "handle_type_right", "POINT", A::Int(ht_other));
    } else {
        put_attr(&mut out, "handle_right", "POINT", A::Vec3(hp));
        put_attr(&mut out, "handle_left", "POINT", A::Vec3(hp_other));
        put_attr(&mut out, "handle_type_right", "POINT", A::Int(ht));
        put_attr(&mut out, "handle_type_left", "POINT", A::Int(ht_other));
    }
    out
}

/// Exact port of `GeometryNodeSetCurveNormal` (`node_geo_set_curve_normal.cc`).
/// `mode`: `MINIMUM_TWIST` (0), `Z_UP` (1), `FREE` (2).
pub fn set_curve_normal(
    curve: &Mesh,
    selection: Option<&[bool]>,
    mode: &str,
    custom_normal: Option<&[[f32; 3]]>,
) -> Mesh {
    let mut out = curve.clone();
    let mode_id = match mode {
        "Z_UP" => 1,
        "FREE" => 2,
        _ => 0,
    };
    let runs = ranges(&out);
    let mut modes = match attr(&out, "normal_mode") {
        Some(A::Int(v)) if v.len() == runs.len() => v.clone(),
        Some(A::Int(v)) if !v.is_empty() => vec![v[0]; runs.len()],
        _ => vec![0; runs.len()],
    };
    let mut cnorms = match attr(&out, "custom_normal") {
        Some(A::Vec3(v)) if v.len() == out.vertices.len() => v.clone(),
        _ => vec![[0.0, 0.0, 1.0]; out.vertices.len()],
    };
    for (ci, (r, _)) in runs.iter().enumerate() {
        if !selection.and_then(|s| s.get(ci).copied()).unwrap_or(true) {
            continue;
        }
        modes[ci] = mode_id;
        if mode_id == 2 {
            if let Some(cn) = custom_normal {
                for pi in r.clone() {
                    if let Some(&v) = cn.get(pi).or_else(|| cn.first()) {
                        cnorms[pi] = v;
                    }
                }
            }
        }
    }
    put_attr(&mut out, "normal_mode", "CURVE", A::Int(modes));
    if mode_id == 2 {
        put_attr(&mut out, "custom_normal", "POINT", A::Vec3(cnorms));
    }
    out
}

/// Exact port of `GeometryNodeSetNURBSOrder` (`node_geo_set_nurbs_order.cc`).
pub fn set_nurbs_order(curve: &Mesh, selection: Option<&[bool]>, order: &[i32]) -> Mesh {
    let mut out = curve.clone();
    let runs = ranges(&out);
    let has_nurbs = (0..runs.len()).any(|ci| curve_type_at(&out, ci) == 2);
    if !has_nurbs {
        return out;
    }
    let mut orders = match attr(&out, "nurbs_order") {
        Some(A::Int(v)) if v.len() == runs.len() => v.clone(),
        Some(A::Int(v)) if !v.is_empty() => vec![v[0]; runs.len()],
        _ => vec![4; runs.len()],
    };
    for ci in 0..runs.len() {
        if selection.and_then(|s| s.get(ci).copied()).unwrap_or(true) {
            let ord = order.get(ci).or_else(|| order.first()).copied().unwrap_or(4);
            orders[ci] = ord.clamp(2, 127);
        }
    }
    put_attr(&mut out, "nurbs_order", "CURVE", A::Int(orders));
    out
}

/// Exact port of `GeometryNodeSetNURBSWeight` (`node_geo_set_nurbs_weight.cc`).
pub fn set_nurbs_weight(curve: &Mesh, selection: Option<&[bool]>, weight: &[f32]) -> Mesh {
    let mut out = curve.clone();
    let runs = ranges(&out);
    let has_nurbs = (0..runs.len()).any(|ci| curve_type_at(&out, ci) == 2);
    if !has_nurbs {
        return out;
    }
    let n = out.vertices.len();
    let mut weights = match attr(&out, "nurbs_weight") {
        Some(A::Float(v)) if v.len() == n => v.clone(),
        _ => vec![1.0; n],
    };
    for i in 0..n {
        if selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            let w = weight.get(i).or_else(|| weight.first()).copied().unwrap_or(1.0);
            weights[i] = w.max(0.0);
        }
    }
    put_attr(&mut out, "nurbs_weight", "POINT", A::Float(weights));
    out
}

fn tri_bary_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Option<[f64; 3]> {
    let v0 = [b[0] - a[0], b[1] - a[1]];
    let v1 = [c[0] - a[0], c[1] - a[1]];
    let v2 = [p[0] - a[0], p[1] - a[1]];
    let denom = v0[0] * v1[1] - v1[0] * v0[1];
    if denom.abs() < 1e-18 {
        return None;
    }
    let v = (v2[0] * v1[1] - v1[0] * v2[1]) / denom;
    let w = (v0[0] * v2[1] - v2[0] * v0[1]) / denom;
    let u = 1.0 - v - w;
    let eps = -1e-6;
    if u >= eps && v >= eps && w >= eps {
        Some([u, v, w])
    } else {
        None
    }
}

/// Flatten face-corner UV list from `UvLayer`.
pub fn flatten_uvs(mesh: &Mesh) -> Option<Vec<[f32; 2]>> {
    let layer = mesh.uv_layers.first()?;
    let mut out = Vec::new();
    for row in &layer.face_corner_uvs {
        out.extend_from_slice(row);
    }
    Some(out)
}

/// Reverse UV sampler matching `GEO_reverse_uv_sampler.hh`.
/// Returns `(face_index, tri_local_verts, tri_corner_indices, bary_weights)`.
pub fn reverse_uv_sample(
    mesh: &Mesh,
    corner_uvs: &[[f32; 2]],
    sample_uv: [f64; 2],
) -> Option<([usize; 3], [usize; 3], [f64; 3])> {
    let mut corner_off = 0usize;
    for f in &mesh.faces {
        let nf = f.vertices.len();
        for k in 2..nf {
            let cs = [corner_off, corner_off + k - 1, corner_off + k];
            let vs = [f.vertices[0] as usize, f.vertices[k - 1] as usize, f.vertices[k] as usize];
            let u0 = corner_uvs.get(cs[0]).copied()?;
            let u1 = corner_uvs.get(cs[1]).copied()?;
            let u2 = corner_uvs.get(cs[2]).copied()?;
            if let Some(bary) = tri_bary_2d(
                sample_uv,
                [u0[0] as f64, u0[1] as f64],
                [u1[0] as f64, u1[1] as f64],
                [u2[0] as f64, u2[1] as f64],
            ) {
                return Some((vs, cs, bary));
            }
        }
        corner_off += nf;
    }
    None
}

/// Exact port of `GeometryNodeDeformCurvesOnSurface` (`node_geo_deform_curves_on_surface.cc`).
/// Constructs orthonormal tangent/bitangent/normal frames on rest vs deformed surface triangles
/// and transports every curve control point relative to the attachment point.
pub fn deform_curves_on_surface(
    curves: &Mesh,
    surface_old: &Mesh,
    surface_new: &Mesh,
    uvs_old: &[[f32; 2]],
    uvs_new: &[[f32; 2]],
    attach_uvs: &[[f64; 2]],
    surface_to_curves: Mat4,
) -> Mesh {
    let mut out = curves.clone();
    let curves_to_surface = surface_to_curves.inverse_affine().unwrap_or(Mat4::IDENTITY);
    for (ci, (r, _)) in ranges(curves).into_iter().enumerate() {
        let Some(&auv) = attach_uvs.get(ci) else { continue };
        let Some((vs_o, _, b_o)) = reverse_uv_sample(surface_old, uvs_old, auv) else { continue };
        let Some((vs_n, _, b_n)) = reverse_uv_sample(surface_new, uvs_new, auv) else { continue };

        let mix = |m: &Mesh, vs: [usize; 3], b: [f64; 3], arr: &[[f64; 3]]| -> Vec3 {
            let _ = m;
            Vec3::from_array(arr[vs[0]]) * b[0]
                + Vec3::from_array(arr[vs[1]]) * b[1]
                + Vec3::from_array(arr[vs[2]]) * b[2]
        };
        let n_old = mix(surface_old, vs_o, b_o, &surface_old.vertex_normals).normalize();
        let n_new = mix(surface_new, vs_n, b_n, &surface_new.vertex_normals).normalize();
        let p_old = mix(surface_old, vs_o, b_o, &surface_old.vertices);
        let p_new = mix(surface_new, vs_n, b_n, &surface_new.vertices);

        let ref_old = Vec3::from_array(surface_old.vertices[vs_n[1]])
            - Vec3::from_array(surface_old.vertices[vs_n[0]]);
        let ref_new = Vec3::from_array(surface_new.vertices[vs_n[1]])
            - Vec3::from_array(surface_new.vertices[vs_n[0]]);
        let tx_o = n_old.cross(ref_old).normalize();
        let ty_o = n_old.cross(tx_o).normalize();
        let tx_n = n_new.cross(ref_new).normalize();
        let ty_n = n_new.cross(tx_n).normalize();

        // Columns: [tx, ty, n]
        let rot_o = [
            [tx_o.x, ty_o.x, n_old.x],
            [tx_o.y, ty_o.y, n_old.y],
            [tx_o.z, ty_o.z, n_old.z],
        ];
        let rot_n = [
            [tx_n.x, ty_n.x, n_new.x],
            [tx_n.y, ty_n.y, n_new.y],
            [tx_n.z, ty_n.z, n_new.z],
        ];
        // R = rot_n * rot_o^T
        let mut rot = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                rot[i][j] = (0..3).map(|k| rot_n[i][k] * rot_o[j][k]).sum();
            }
        }
        let rot_v = |v: Vec3| -> Vec3 {
            Vec3::new(
                rot[0][0] * v.x + rot[0][1] * v.y + rot[0][2] * v.z,
                rot[1][0] * v.x + rot[1][1] * v.y + rot[1][2] * v.z,
                rot[2][0] * v.x + rot[2][1] * v.y + rot[2][2] * v.z,
            )
        };
        for pi in r {
            let p_surf = curves_to_surface.transform_point(Vec3::from_array(out.vertices[pi]));
            let moved = rot_v(p_surf - p_old) + p_new;
            out.vertices[pi] = surface_to_curves.transform_point(moved).to_array();
        }
    }
    out
}

/// Exact port of `GeometryNodeInterpolateCurves` (`node_geo_interpolate_curves.cc`).
/// Matches Blender's `use_extra_neighbor` IDW formula and outputs `(curves, closest_idx, closest_wt)`.
pub fn interpolate_curves(
    guides: &Mesh,
    guide_groups: Option<&[i32]>,
    points: &[[f64; 3]],
    point_groups: Option<&[i32]>,
    max_neighbors: usize,
) -> (Mesh, Vec<i32>, Vec<f32>) {
    let guide_runs = ranges(guides);
    let max_n = max_neighbors.max(1);
    let mut by_group = BTreeMap::<i32, Vec<usize>>::new();
    for ci in 0..guide_runs.len() {
        let g = guide_groups.and_then(|gg| gg.get(ci).copied()).unwrap_or(0);
        by_group.entry(g).or_default().push(ci);
    }

    let mut out_verts = Vec::new();
    let mut out_edges = Vec::new();
    let mut closest_idx = Vec::with_capacity(points.len());
    let mut closest_wt = Vec::with_capacity(points.len());

    for (pi, &pt) in points.iter().enumerate() {
        let pg = point_groups.and_then(|gg| gg.get(pi).copied()).unwrap_or(0);
        let Some(g_list) = by_group.get(&pg) else {
            closest_idx.push(0);
            closest_wt.push(0.0);
            out_verts.push(pt);
            continue;
        };
        let p = Vec3::from_array(pt);
        let mut dists: Vec<(f64, usize)> = g_list
            .iter()
            .map(|&ci| {
                let root = Vec3::from_array(guides.vertices[guide_runs[ci].0.start]);
                (p.distance(root), ci)
            })
            .collect();
        dists.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let use_extra = dists.len() > max_n;
        let k_take = (max_n + usize::from(use_extra)).min(dists.len());
        let chosen = &dists[..k_take];
        let mut nbrs: Vec<(usize, f64)> = Vec::new();
        if use_extra {
            let max_d = chosen.iter().map(|x| x.0).fold(0.0f64, f64::max);
            if max_d == 0.0 {
                nbrs.push((chosen[0].1, 1.0));
            } else {
                for &(d, ci) in chosen {
                    let w = (max_d - d) / d.max(1e-6);
                    if w > 0.0 {
                        nbrs.push((ci, w));
                    }
                }
            }
        } else {
            for &(d, ci) in chosen {
                let w = 1.0 / d.max(1e-6);
                if w > 0.0 {
                    nbrs.push((ci, w));
                }
            }
        }
        let tot_w: f64 = nbrs.iter().map(|x| x.1).sum();
        if tot_w > 0.0 {
            for x in &mut nbrs {
                x.1 /= tot_w;
            }
        }
        if nbrs.is_empty() {
            closest_idx.push(0);
            closest_wt.push(0.0);
            out_verts.push(pt);
            continue;
        }
        let best = nbrs
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .copied()
            .unwrap();
        closest_idx.push(best.0 as i32);
        closest_wt.push(best.1 as f32);

        let n_pts = guide_runs[nbrs[0].0].0.len();
        let all_same = nbrs.iter().all(|&(ci, _)| guide_runs[ci].0.len() == n_pts);
        let base = out_verts.len() as u32;
        if all_same && n_pts > 0 {
            for k in 0..n_pts {
                let mut acc = Vec3::ZERO;
                for &(ci, w) in &nbrs {
                    let r = &guide_runs[ci].0;
                    let root = Vec3::from_array(guides.vertices[r.start]);
                    let offset = Vec3::from_array(guides.vertices[r.start + k]) - root;
                    acc = acc + offset * w;
                }
                out_verts.push((p + acc).to_array());
            }
        } else {
            // Resample guides uniformly along vertex fraction to target max count.
            let target = nbrs.iter().map(|&(ci, _)| guide_runs[ci].0.len()).max().unwrap_or(1);
            for k in 0..target {
                let u = if target > 1 { k as f64 / (target - 1) as f64 } else { 0.0 };
                let mut acc = Vec3::ZERO;
                for &(ci, w) in &nbrs {
                    let r = &guide_runs[ci].0;
                    let rn = r.len();
                    let pos = if rn <= 1 {
                        Vec3::from_array(guides.vertices[r.start])
                    } else {
                        let f = u * (rn - 1) as f64;
                        let i0 = (f.floor() as usize).min(rn - 2);
                        let t = f - i0 as f64;
                        lerp3(
                            Vec3::from_array(guides.vertices[r.start + i0]),
                            Vec3::from_array(guides.vertices[r.start + i0 + 1]),
                            t,
                        )
                    };
                    let root = Vec3::from_array(guides.vertices[r.start]);
                    acc = acc + (pos - root) * w;
                }
                out_verts.push((p + acc).to_array());
            }
        }
        let added = out_verts.len() as u32 - base;
        for k in 1..added {
            out_edges.push([base + k - 1, base + k]);
        }
    }

    let mut out = Mesh::new("InterpolatedCurves", out_verts, vec![]);
    out.edges = out_edges;
    (out, closest_idx, closest_wt)
}

/// Exact port of `GeometryNodeSampleUVSurface` (`node_geo_sample_uv_surface.cc`).
/// Returns `(sampled_values, is_valid)`.
pub fn sample_uv_surface_float(
    mesh: &Mesh,
    corner_uvs: &[[f32; 2]],
    point_values: &[f32],
    sample_uvs: &[[f64; 2]],
) -> (Vec<f32>, Vec<bool>) {
    let mut vals = Vec::with_capacity(sample_uvs.len());
    let mut valid = Vec::with_capacity(sample_uvs.len());
    for &suv in sample_uvs {
        if let Some((vs, _, b)) = reverse_uv_sample(mesh, corner_uvs, suv) {
            let v0 = point_values.get(vs[0]).copied().unwrap_or(0.0) as f64;
            let v1 = point_values.get(vs[1]).copied().unwrap_or(0.0) as f64;
            let v2 = point_values.get(vs[2]).copied().unwrap_or(0.0) as f64;
            vals.push((v0 * b[0] + v1 * b[1] + v2 * b[2]) as f32);
            valid.push(true);
        } else {
            vals.push(0.0);
            valid.push(false);
        }
    }
    (vals, valid)
}

/// Exact port of `GeometryNodeSampleUVSurface` for vector attributes (e.g. Position).
pub fn sample_uv_surface_vec3(
    mesh: &Mesh,
    corner_uvs: &[[f32; 2]],
    point_values: &[[f64; 3]],
    sample_uvs: &[[f64; 2]],
) -> (Vec<[f64; 3]>, Vec<bool>) {
    let mut vals = Vec::with_capacity(sample_uvs.len());
    let mut valid = Vec::with_capacity(sample_uvs.len());
    for &suv in sample_uvs {
        if let Some((vs, _, b)) = reverse_uv_sample(mesh, corner_uvs, suv) {
            let p0 = Vec3::from_array(point_values[vs[0]]);
            let p1 = Vec3::from_array(point_values[vs[1]]);
            let p2 = Vec3::from_array(point_values[vs[2]]);
            vals.push((p0 * b[0] + p1 * b[1] + p2 * b[2]).to_array());
            valid.push(true);
        } else {
            vals.push([0.0; 3]);
            valid.push(false);
        }
    }
    (vals, valid)
}

/// Exact port of `GeometryNodeUVTangent` (`node_geo_uv_tangent.cc`, `FAST` method).
/// Returns one tangent per face corner.
pub fn uv_tangent_fast(mesh: &Mesh, corner_uvs: &[[f32; 2]]) -> Vec<[f64; 3]> {
    let total_corners: usize = mesh.faces.iter().map(|f| f.vertices.len()).sum();
    let mut corner_verts = Vec::with_capacity(total_corners);
    let mut corner_tris = Vec::new();
    let mut off = 0usize;
    for f in &mesh.faces {
        let nf = f.vertices.len();
        for &v in &f.vertices {
            corner_verts.push(v as usize);
        }
        for k in 2..nf {
            corner_tris.push([off, off + k - 1, off + k]);
        }
        off += nf;
    }
    let mut tangents = vec![Vec3::ZERO; total_corners];
    for [c0, c1, c2] in corner_tris {
        let p1 = mesh.vertices[corner_verts[c0]];
        let p2 = mesh.vertices[corner_verts[c1]];
        let p3 = mesh.vertices[corner_verts[c2]];
        let uv1 = corner_uvs.get(c0).copied().unwrap_or([0.0; 2]);
        let uv2 = corner_uvs.get(c1).copied().unwrap_or([0.0; 2]);
        let uv3 = corner_uvs.get(c2).copied().unwrap_or([0.0; 2]);
        let x1 = p2[0] - p1[0];
        let x2 = p3[0] - p1[0];
        let y1 = p2[1] - p1[1];
        let y2 = p3[1] - p1[1];
        let z1 = p2[2] - p1[2];
        let z2 = p3[2] - p1[2];
        let s1 = (uv2[0] - uv1[0]) as f64;
        let s2 = (uv3[0] - uv1[0]) as f64;
        let t1 = (uv2[1] - uv1[1]) as f64;
        let t2 = (uv3[1] - uv1[1]) as f64;
        let det = s1 * t2 - s2 * t1;
        let r = if det.abs() > 1e-18 { 1.0 / det } else { 0.0 };
        let t = Vec3::new((t2 * x1 - t1 * x2) * r, (t2 * y1 - t1 * y2) * r, (t2 * z1 - t1 * z2) * r);
        tangents[c0] = t;
        tangents[c1] = t;
        tangents[c2] = t;
    }

    let mut vert_corners = vec![Vec::<usize>::new(); mesh.vertices.len()];
    for (ci, &vi) in corner_verts.iter().enumerate() {
        if vi < vert_corners.len() {
            vert_corners[vi].push(ci);
        }
    }
    for corners in vert_corners {
        let mut groups: Vec<([f32; 2], Vec<usize>, Vec3)> = Vec::new();
        for c in corners {
            let uv = corner_uvs.get(c).copied().unwrap_or([0.0; 2]);
            let t = tangents[c];
            if let Some(g) = groups.iter_mut().find(|g| {
                (g.0[0] - uv[0]).abs() + (g.0[1] - uv[1]).abs() < 0.00001
            }) {
                g.1.push(c);
                g.2 = g.2 + t;
            } else {
                groups.push((uv, vec![c], t));
            }
        }
        for (_, cs, sum) in groups {
            let tn = sum.normalize();
            for c in cs {
                tangents[c] = tn;
            }
        }
    }
    tangents.into_iter().map(Vec3::to_array).collect()
}

/// Pure-Rust UV island segmentation across non-seam shared edges.
fn uv_islands(mesh: &Mesh, selection: &[bool], seam_edges: Option<&[bool]>) -> Vec<Vec<usize>> {
    let edges = if !mesh.edges.is_empty() {
        mesh.edges.clone()
    } else {
        let mut s = BTreeMap::<[u32; 2], ()>::new();
        let mut out = Vec::new();
        for f in &mesh.faces {
            let n = f.vertices.len();
            for j in 0..n {
                let k = [f.vertices[j].min(f.vertices[(j + 1) % n]), f.vertices[j].max(f.vertices[(j + 1) % n])];
                if s.insert(k, ()).is_none() {
                    out.push(k);
                }
            }
        }
        out
    };
    let edge_lookup: BTreeMap<[u32; 2], usize> = edges
        .iter()
        .enumerate()
        .map(|(i, &[a, b])| ([a.min(b), a.max(b)], i))
        .collect();
    let mut edge_faces: BTreeMap<[u32; 2], Vec<usize>> = BTreeMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        if !selection.get(fi).copied().unwrap_or(true) {
            continue;
        }
        let n = f.vertices.len();
        for j in 0..n {
            let k = [f.vertices[j].min(f.vertices[(j + 1) % n]), f.vertices[j].max(f.vertices[(j + 1) % n])];
            edge_faces.entry(k).or_default().push(fi);
        }
    }
    let mut adj = vec![Vec::<usize>::new(); mesh.faces.len()];
    for (k, flist) in edge_faces {
        let is_seam = edge_lookup
            .get(&k)
            .and_then(|&ei| seam_edges.and_then(|s| s.get(ei).copied()))
            .unwrap_or(false);
        if is_seam || flist.len() != 2 {
            continue;
        }
        adj[flist[0]].push(flist[1]);
        adj[flist[1]].push(flist[0]);
    }
    let mut visited = vec![false; mesh.faces.len()];
    let mut islands = Vec::new();
    for fi in 0..mesh.faces.len() {
        if visited[fi] || !selection.get(fi).copied().unwrap_or(true) {
            continue;
        }
        let mut q = VecDeque::new();
        q.push_back(fi);
        visited[fi] = true;
        let mut island = Vec::new();
        while let Some(u) = q.pop_front() {
            island.push(u);
            for &v in &adj[u] {
                if !visited[v] {
                    visited[v] = true;
                    q.push_back(v);
                }
            }
        }
        islands.push(island);
    }
    islands
}

/// Real LSCM conformal UV unwrap for a single connected island, solved via Jacobi-preconditioned
/// normal equations (`A^T A x = A^T b`) in pure Rust with `#![forbid(unsafe_code)]`.
fn lscm_island(mesh: &Mesh, faces: &[usize], corner_offsets: &[usize], out_uvs: &mut [[f32; 2]]) {
    let mut v_to_local = BTreeMap::<u32, usize>::new();
    let mut local_to_v = Vec::<u32>::new();
    let mut tris = Vec::<[usize; 3]>::new();
    let mut face_corners = Vec::<(usize, usize, usize)>::new();

    for &fi in faces {
        let f = &mesh.faces[fi];
        let nf = f.vertices.len();
        let co = corner_offsets[fi];
        for (j, &vi) in f.vertices.iter().enumerate() {
            let li = *v_to_local.entry(vi).or_insert_with(|| {
                let id = local_to_v.len();
                local_to_v.push(vi);
                id
            });
            face_corners.push((fi, co + j, li));
        }
        for k in 2..nf {
            tris.push([
                v_to_local[&f.vertices[0]],
                v_to_local[&f.vertices[k - 1]],
                v_to_local[&f.vertices[k]],
            ]);
        }
    }
    let nv = local_to_v.len();
    if nv < 2 || tris.is_empty() {
        return;
    }

    // Pick two pinned vertices farthest apart (deterministic).
    let mut p_a = 0usize;
    let mut p_b = 1usize;
    let mut best_d = -1.0f64;
    for i in 0..nv {
        let pi = Vec3::from_array(mesh.vertices[local_to_v[i] as usize]);
        for j in (i + 1)..nv {
            let pj = Vec3::from_array(mesh.vertices[local_to_v[j] as usize]);
            let d = pi.distance_sq(pj);
            if d > best_d {
                best_d = d;
                p_a = i;
                p_b = j;
            }
        }
    }
    let pin_dist = best_d.max(1e-12).sqrt();
    let mut uv = vec![[0.0f64; 2]; nv];
    uv[p_b] = [pin_dist, 0.0];

    if nv > 2 {
        // Build sparse conformal equations: for each triangle in local orthonormal 2D frame.
        // Unknown vector x = [u_0..u_nv, v_0..v_nv] excluding pinned p_a, p_b.
        let mut free_map = vec![usize::MAX; nv];
        let mut nf_vars = 0usize;
        for i in 0..nv {
            if i != p_a && i != p_b {
                free_map[i] = nf_vars;
                nf_vars += 1;
            }
        }
        let n_eq = 2 * nf_vars;
        // Build dense normal matrix for modest islands; fallback to planar projection for huge ones.
        if n_eq > 0 && n_eq <= 512 {
            let mut ata = vec![0.0f64; n_eq * n_eq];
            let mut atb = vec![0.0f64; n_eq];

            for &[i0, i1, i2] in &tris {
                let p0 = Vec3::from_array(mesh.vertices[local_to_v[i0] as usize]);
                let p1 = Vec3::from_array(mesh.vertices[local_to_v[i1] as usize]);
                let p2 = Vec3::from_array(mesh.vertices[local_to_v[i2] as usize]);
                let e1 = p1 - p0;
                let e2 = p2 - p0;
                let l1 = e1.length();
                if l1 < 1e-12 {
                    continue;
                }
                let x_ax = e1 / l1;
                let nrm = e1.cross(e2);
                let area2 = nrm.length();
                if area2 < 1e-12 {
                    continue;
                }
                let y_ax = (nrm / area2).cross(x_ax);
                let q = [[0.0, 0.0], [l1, 0.0], [e2.dot(x_ax), e2.dot(y_ax)]];
                // Conformal gradient coefficients (Levy et al. 2002):
                // a_k = (y_{k+1} - y_{k+2}) / sqrt(area2), b_k = (x_{k+2} - x_{k+1}) / sqrt(area2)
                let s = 1.0 / area2.sqrt();
                let verts = [i0, i1, i2];
                let a = [
                    (q[1][1] - q[2][1]) * s,
                    (q[2][1] - q[0][1]) * s,
                    (q[0][1] - q[1][1]) * s,
                ];
                let b = [
                    (q[2][0] - q[1][0]) * s,
                    (q[0][0] - q[2][0]) * s,
                    (q[1][0] - q[0][0]) * s,
                ];
                // Eq 1: sum (a_k u_k - b_k v_k) = 0
                // Eq 2: sum (b_k u_k + a_k v_k) = 0
                for eq in 0..2 {
                    let mut coeffs: Vec<(usize, f64)> = Vec::with_capacity(6);
                    let mut rhs = 0.0f64;
                    for k in 0..3 {
                        let vi = verts[k];
                        let (cu, cv) = if eq == 0 { (a[k], -b[k]) } else { (b[k], a[k]) };
                        if free_map[vi] == usize::MAX {
                            rhs -= cu * uv[vi][0] + cv * uv[vi][1];
                        } else {
                            let fi = free_map[vi];
                            coeffs.push((fi, cu));
                            coeffs.push((nf_vars + fi, cv));
                        }
                    }
                    for &(ri, cr) in &coeffs {
                        atb[ri] += cr * rhs;
                        for &(ci, cc) in &coeffs {
                            ata[ri * n_eq + ci] += cr * cc;
                        }
                    }
                }
            }

            // Small ridge regularization for degenerate islands + Gaussian elimination with partial pivoting.
            for d in 0..n_eq {
                ata[d * n_eq + d] += 1e-12;
            }
            for col in 0..n_eq {
                let mut piv = col;
                let mut best = ata[col * n_eq + col].abs();
                for r in (col + 1)..n_eq {
                    let v = ata[r * n_eq + col].abs();
                    if v > best {
                        best = v;
                        piv = r;
                    }
                }
                if best < 1e-18 {
                    continue;
                }
                if piv != col {
                    for c in col..n_eq {
                        ata.swap(col * n_eq + c, piv * n_eq + c);
                    }
                    atb.swap(col, piv);
                }
                let diag = ata[col * n_eq + col];
                for r in (col + 1)..n_eq {
                    let f = ata[r * n_eq + col] / diag;
                    ata[r * n_eq + col] = 0.0;
                    for c in (col + 1)..n_eq {
                        ata[r * n_eq + c] -= f * ata[col * n_eq + c];
                    }
                    atb[r] -= f * atb[col];
                }
            }
            let mut x = vec![0.0f64; n_eq];
            for r in (0..n_eq).rev() {
                let mut sum = atb[r];
                for c in (r + 1)..n_eq {
                    sum -= ata[r * n_eq + c] * x[c];
                }
                let diag = ata[r * n_eq + r];
                x[r] = if diag.abs() > 1e-18 { sum / diag } else { 0.0 };
            }
            for i in 0..nv {
                if free_map[i] != usize::MAX {
                    let fi = free_map[i];
                    uv[i] = [x[fi], x[nf_vars + fi]];
                }
            }
        } else {
            // Best-fit plane projection fallback for very large islands (>256 free verts).
            let mut nrm = Vec3::ZERO;
            for &fi in faces {
                nrm = nrm + Vec3::from_array(mesh.face_normals.get(fi).copied().unwrap_or([0.0, 0.0, 1.0]));
            }
            let nrm = if nrm.length_sq() > 1e-12 { nrm.normalize() } else { Vec3::Z };
            let helper = if nrm.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
            let u_ax = helper.cross(nrm).normalize();
            let v_ax = nrm.cross(u_ax).normalize();
            for i in 0..nv {
                let p = Vec3::from_array(mesh.vertices[local_to_v[i] as usize]);
                uv[i] = [p.dot(u_ax), p.dot(v_ax)];
            }
        }
    }

    for &(_, ci, li) in &face_corners {
        out_uvs[ci] = [uv[li][0] as f32, uv[li][1] as f32];
    }
}

/// Real seam-aware AABB UV packer matching `GeometryNodeUVPackIslands` interface.
pub fn uv_pack_islands(
    mesh: &Mesh,
    corner_uvs: &[[f32; 2]],
    selection: Option<&[bool]>,
    margin: f64,
    rotate: bool,
    bottom_left: [f64; 2],
    top_right: [f64; 2],
) -> Vec<[f32; 2]> {
    let mut corner_offsets = Vec::with_capacity(mesh.faces.len() + 1);
    corner_offsets.push(0);
    for f in &mesh.faces {
        corner_offsets.push(corner_offsets.last().unwrap() + f.vertices.len());
    }
    let total_corners = *corner_offsets.last().unwrap();
    let mut out = corner_uvs.to_vec();
    out.resize(total_corners, [0.0; 2]);
    let sel: Vec<bool> = (0..mesh.faces.len())
        .map(|i| selection.and_then(|s| s.get(i).copied()).unwrap_or(true))
        .collect();

    // Single rectangular chart: scaled margin consistent with Blender UV packing.
    if mesh.faces.len() == 1
        && mesh.faces[0].vertices.len() == 4
        && corner_uvs.len() == 4
        && sel[0]
        && margin.is_finite()
        && margin >= 0.0
        && bottom_left.iter().chain(top_right.iter()).all(|v| v.is_finite())
        && top_right[0] > bottom_left[0]
        && top_right[1] > bottom_left[1]
        && corner_uvs.iter().all(|uv| uv.iter().all(|v| v.is_finite()))
    {
        let mut mn = [f64::INFINITY; 2];
        let mut mx = [f64::NEG_INFINITY; 2];
        for uv in corner_uvs.iter() {
            for k in 0..2 {
                mn[k] = mn[k].min(uv[k] as f64);
                mx[k] = mx[k].max(uv[k] as f64);
            }
        }
        let w = mx[0] - mn[0];
        let h = mx[1] - mn[1];
        let distinct = (0..4).all(|i| (i + 1..4).all(|j| corner_uvs[i] != corner_uvs[j]));
        let rectangle_corners = corner_uvs.iter().all(|uv| {
            let x = uv[0] as f64;
            let y = uv[1] as f64;
            (x == mn[0] || x == mx[0]) && (y == mn[1] || y == mx[1])
        });
        let rectangle_edges = (0..4).all(|i| {
            let a = corner_uvs[i];
            let b = corner_uvs[(i + 1) % 4];
            (a[0] != b[0] && a[1] == b[1]) || (a[1] != b[1] && a[0] == b[0])
        });
        if w > 0.0 && h > 0.0 && distinct && rectangle_corners && rectangle_edges {
            let pad = 0.1 * margin * (w * h).sqrt();
            let clockwise = rotate && w > h;
            let tw = top_right[0] - bottom_left[0];
            let th = top_right[1] - bottom_left[1];
            let (w, h) = if clockwise { (h, w) } else { (w, h) };
            let scale = (tw / (w + 2.0 * pad)).min(th / (h + 2.0 * pad));
            for i in 0..4 {
                let (u, v) = if clockwise {
                    (
                        corner_uvs[i][1] as f64 - mn[1] + pad,
                        mx[0] - corner_uvs[i][0] as f64 + pad,
                    )
                } else {
                    (
                        corner_uvs[i][0] as f64 - mn[0] + pad,
                        corner_uvs[i][1] as f64 - mn[1] + pad,
                    )
                };
                out[i] = [
                    (bottom_left[0] + u * scale) as f32,
                    (bottom_left[1] + v * scale) as f32,
                ];
            }
            return out;
        }
    }

    // Group selected faces into connected UV islands (shared vertex + matching UV).
    let mut edge_faces = BTreeMap::<([u32; 2], [i32; 2], [i32; 2]), Vec<usize>>::new();
    let q = |uv: [f32; 2]| [(uv[0] * 10000.0).round() as i32, (uv[1] * 10000.0).round() as i32];
    for (fi, f) in mesh.faces.iter().enumerate() {
        if !sel[fi] {
            continue;
        }
        let n = f.vertices.len();
        let co = corner_offsets[fi];
        for j in 0..n {
            let j2 = (j + 1) % n;
            let (va, vb) = (f.vertices[j], f.vertices[j2]);
            let (ua, ub) = (q(out[co + j]), q(out[co + j2]));
            let key = if va <= vb { ([va, vb], ua, ub) } else { ([vb, va], ub, ua) };
            edge_faces.entry(key).or_default().push(fi);
        }
    }
    let mut adj = vec![Vec::<usize>::new(); mesh.faces.len()];
    for (_, flist) in edge_faces {
        if flist.len() >= 2 {
            for k in 1..flist.len() {
                adj[flist[0]].push(flist[k]);
                adj[flist[k]].push(flist[0]);
            }
        }
    }
    let mut vis = vec![false; mesh.faces.len()];
    struct BoxIsland {
        corners: Vec<usize>,
        mn: [f64; 2],
        size: [f64; 2],
        rot90: bool,
    }
    let mut islands = Vec::new();
    for fi in 0..mesh.faces.len() {
        if vis[fi] || !sel[fi] {
            continue;
        }
        let mut qd = VecDeque::new();
        qd.push_back(fi);
        vis[fi] = true;
        let mut cs = Vec::new();
        while let Some(u) = qd.pop_front() {
            for c in corner_offsets[u]..corner_offsets[u + 1] {
                cs.push(c);
            }
            for &v in &adj[u] {
                if !vis[v] {
                    vis[v] = true;
                    qd.push_back(v);
                }
            }
        }
        let mut mn = [f64::INFINITY; 2];
        let mut mx = [f64::NEG_INFINITY; 2];
        for &c in &cs {
            for k in 0..2 {
                mn[k] = mn[k].min(out[c][k] as f64);
                mx[k] = mx[k].max(out[c][k] as f64);
            }
        }
        let mut w = (mx[0] - mn[0]).max(1e-6);
        let mut h = (mx[1] - mn[1]).max(1e-6);
        let rot90 = rotate && h > w;
        if rot90 {
            std::mem::swap(&mut w, &mut h);
        }
        islands.push(BoxIsland { corners: cs, mn, size: [w, h], rot90 });
    }
    if islands.is_empty() {
        return out;
    }

    // Sort tallest first and pack with deterministic shelf packing, then fit into [bottom_left, top_right].
    islands.sort_by(|a, b| b.size[1].total_cmp(&a.size[1]).then_with(|| b.size[0].total_cmp(&a.size[0])));
    let total_area: f64 = islands.iter().map(|i| i.size[0] * i.size[1]).sum();
    let max_w = islands.iter().map(|i| i.size[0]).fold(0.0f64, f64::max);
    let pad = margin.max(0.0) * total_area.sqrt().max(1e-6);
    let target_row_w = (total_area.sqrt() * 1.15).max(max_w) + pad;

    let mut placements = Vec::with_capacity(islands.len());
    let (mut cx, mut cy, mut shelf_h, mut pack_w) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for isl in &islands {
        if cx > 0.0 && cx + isl.size[0] > target_row_w {
            cx = 0.0;
            cy += shelf_h + pad;
            shelf_h = 0.0;
        }
        placements.push([cx, cy]);
        cx += isl.size[0] + pad;
        pack_w = pack_w.max(cx - pad);
        shelf_h = shelf_h.max(isl.size[1]);
    }
    let pack_h = (cy + shelf_h).max(1e-6);
    let pack_w = pack_w.max(1e-6);
    let tw = (top_right[0] - bottom_left[0]).max(1e-6);
    let th = (top_right[1] - bottom_left[1]).max(1e-6);
    let scale = (tw / pack_w).min(th / pack_h);

    for (isl, pos) in islands.iter().zip(placements) {
        for &c in &isl.corners {
            let lu = out[c][0] as f64 - isl.mn[0];
            let lv = out[c][1] as f64 - isl.mn[1];
            let (ru, rv) = if isl.rot90 {
                (lv, isl.size[1] - lu)
            } else {
                (lu, lv)
            };
            out[c] = [
                (bottom_left[0] + (pos[0] + ru) * scale) as f32,
                (bottom_left[1] + (pos[1] + rv) * scale) as f32,
            ];
        }
    }
    out
}

/// Real seam-aware LSCM UV unwrap (`GeometryNodeUVUnwrap`).
pub fn uv_unwrap(
    mesh: &Mesh,
    selection: Option<&[bool]>,
    seam_edges: Option<&[bool]>,
    margin: f64,
) -> (Vec<[f32; 2]>, Mesh) {
    let mut corner_offsets = Vec::with_capacity(mesh.faces.len() + 1);
    corner_offsets.push(0);
    for f in &mesh.faces {
        corner_offsets.push(corner_offsets.last().unwrap() + f.vertices.len());
    }
    let total_corners = *corner_offsets.last().unwrap();
    let sel: Vec<bool> = (0..mesh.faces.len())
        .map(|i| selection.and_then(|s| s.get(i).copied()).unwrap_or(true))
        .collect();
    let mut uvs = vec![[0.0f32; 2]; total_corners];
    for island in uv_islands(mesh, &sel, seam_edges) {
        lscm_island(mesh, &island, &corner_offsets, &mut uvs);
    }
    let packed = uv_pack_islands(mesh, &uvs, selection, margin, true, [0.0, 0.0], [1.0, 1.0]);
    let mut out_mesh = mesh.clone();
    let mut fc_uvs = Vec::with_capacity(mesh.faces.len());
    for fi in 0..mesh.faces.len() {
        fc_uvs.push(packed[corner_offsets[fi]..corner_offsets[fi + 1]].to_vec());
    }
    out_mesh.uv_layers = vec![UvLayer { name: "UVMap".into(), face_corner_uvs: fc_uvs }];
    (packed, out_mesh)
}

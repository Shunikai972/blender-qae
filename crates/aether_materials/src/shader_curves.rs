//! Exact Blender 5.2.2 LTS `CurveMapping` baking & Cycles SVM ramp lookup (`colortools.cc`, `curve.cc`, `cycles/blender/util.h`, `cycles/kernel/svm/ramp.h`).

use serde::{Deserialize, Serialize};

const CM_RESOL: usize = 32;
const CM_TABLE: usize = 256;
const CM_TABLEDIV: f32 = 1.0 / 256.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShaderCurveHandle {
    Auto,
    Vector,
    AutoAnim,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShaderCurvePoint {
    pub x: f32,
    pub y: f32,
    pub handle: ShaderCurveHandle,
}

impl ShaderCurvePoint {
    pub const fn auto(x: f32, y: f32) -> Self {
        Self { x, y, handle: ShaderCurveHandle::Auto }
    }
    pub const fn vector(x: f32, y: f32) -> Self {
        Self { x, y, handle: ShaderCurveHandle::Vector }
    }
}

#[derive(Clone, Copy)]
struct BezTriple {
    vec: [[f32; 2]; 3],
    h1: ShaderCurveHandle,
    h2: ShaderCurveHandle,
}

impl BezTriple {
    fn zero() -> Self {
        Self { vec: [[0.0; 2]; 3], h1: ShaderCurveHandle::Auto, h2: ShaderCurveHandle::Auto }
    }
}

fn calchandle(bezt: &mut BezTriple, prev: Option<BezTriple>, next: Option<BezTriple>) {
    let p2 = bezt.vec[1];
    let p1 = match prev {
        Some(p) => p.vec[1],
        None => {
            let n = next.unwrap().vec[1];
            [2.0 * p2[0] - n[0], 2.0 * p2[1] - n[1]]
        }
    };
    let p3 = match next {
        Some(n) => n.vec[1],
        None => {
            let p = prev.unwrap().vec[1];
            [2.0 * p2[0] - p[0], 2.0 * p2[1] - p[1]]
        }
    };
    let dvec_a = [p2[0] - p1[0], p2[1] - p1[1]];
    let dvec_b = [p3[0] - p2[0], p3[1] - p2[1]];
    let mut len_a = (dvec_a[0] * dvec_a[0] + dvec_a[1] * dvec_a[1]).sqrt();
    let mut len_b = (dvec_b[0] * dvec_b[0] + dvec_b[1] * dvec_b[1]).sqrt();
    if len_a == 0.0 { len_a = 1.0; }
    if len_b == 0.0 { len_b = 1.0; }
    let is_auto = |h: ShaderCurveHandle| matches!(h, ShaderCurveHandle::Auto | ShaderCurveHandle::AutoAnim);
    if is_auto(bezt.h1) || is_auto(bezt.h2) {
        let tvec = [dvec_b[0] / len_b + dvec_a[0] / len_a, dvec_b[1] / len_b + dvec_a[1] / len_a];
        let len = (tvec[0] * tvec[0] + tvec[1] * tvec[1]).sqrt() * 2.5614;
        if len != 0.0 {
            if is_auto(bezt.h1) {
                len_a /= len;
                bezt.vec[0] = [p2[0] - tvec[0] * len_a, p2[1] - tvec[1] * len_a];
            }
            if is_auto(bezt.h2) {
                len_b /= len;
                bezt.vec[2] = [p2[0] + tvec[0] * len_b, p2[1] + tvec[1] * len_b];
            }
        }
    }
    if bezt.h1 == ShaderCurveHandle::Vector {
        bezt.vec[0] = [p2[0] - dvec_a[0] / 3.0, p2[1] - dvec_a[1] / 3.0];
    }
    if bezt.h2 == ShaderCurveHandle::Vector {
        bezt.vec[2] = [p2[0] + dvec_b[0] / 3.0, p2[1] + dvec_b[1] / 3.0];
    }
}

fn correct_bezpart(v1: [f32; 2], v2: &mut [f32; 2], v3: &mut [f32; 2], v4: [f32; 2]) {
    let h1 = [v1[0] - v2[0], v1[1] - v2[1]];
    let h2 = [v4[0] - v3[0], v4[1] - v3[1]];
    let len = v4[0] - v1[0];
    let len1 = h1[0].abs();
    let len2 = h2[0].abs();
    if (len1 + len2) > len && (len1 + len2) != 0.0 {
        let fac = len / (len1 + len2);
        *v2 = [v1[0] - fac * h1[0], v1[1] - fac * h1[1]];
        *v3 = [v4[0] - fac * h2[0], v4[1] - fac * h2[1]];
    }
}

fn forward_diff_bezier(q0: f32, q1: f32, q2: f32, q3: f32, out: &mut [[f32; 2]], axis: usize, it: usize) {
    let f1 = it as f32;
    let rt1 = 3.0 * (q1 - q0) / f1;
    let f2 = f1 * f1;
    let rt2 = 3.0 * (q0 - 2.0 * q1 + q2) / f2;
    let rt3 = (q3 - q0 + 3.0 * (q1 - q2)) / (f2 * f1);
    let mut c0 = q0;
    let mut c1 = rt1 + rt2 + rt3;
    let mut c2 = 2.0 * rt2 + 6.0 * rt3;
    let c3 = 6.0 * rt3;
    for slot in out.iter_mut().take(it + 1) {
        slot[axis] = c0;
        c0 += c1;
        c1 += c2;
        c2 += c3;
    }
}

struct BakedCurveMap {
    table: Vec<[f32; 2]>,
    mintable: f32,
    range: f32,
    ext_in: [f32; 2],
    ext_out: [f32; 2],
}

impl BakedCurveMap {
    fn calc_extend(&self, extrapolate: bool, x: f32, first: [f32; 2], last: [f32; 2]) -> f32 {
        if x <= first[0] {
            if !extrapolate { return first[1]; }
            if self.ext_in[0] == 0.0 { return first[1] + self.ext_in[1] * 10000.0; }
            return first[1] + self.ext_in[1] * (x - first[0]) / self.ext_in[0];
        }
        if x >= last[0] {
            if !extrapolate { return last[1]; }
            if self.ext_out[0] == 0.0 { return last[1] - self.ext_out[1] * 10000.0; }
            return last[1] + self.ext_out[1] * (x - last[0]) / self.ext_out[0];
        }
        0.0
    }

    fn build(points: &[ShaderCurvePoint], clip_xmin: f32, clip_xmax: f32, extrapolate: bool) -> Self {
        let mut sorted = points.to_vec();
        sorted.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut mintable = clip_xmin;
        let mut maxtable = clip_xmax;
        let n = sorted.len().max(2);
        let mut bezt = vec![BezTriple::zero(); n];
        if sorted.len() >= 2 {
            for (a, pt) in sorted.iter().enumerate() {
                mintable = mintable.min(pt.x);
                maxtable = maxtable.max(pt.x);
                bezt[a].vec[1] = [pt.x, pt.y];
                bezt[a].h1 = pt.handle;
                bezt[a].h2 = pt.handle;
            }
        }
        let table_range = (maxtable - mintable).max(1e-6);
        let mut prev_opt = None;
        for a in 0..n {
            let next_opt = if a + 1 < n { Some(bezt[a + 1]) } else { None };
            calchandle(&mut bezt[a], prev_opt, next_opt);
            prev_opt = Some(bezt[a]);
        }
        if n > 2 {
            if bezt[0].h2 == ShaderCurveHandle::Auto {
                let hlen = ((bezt[0].vec[2][0] - bezt[0].vec[1][0]).powi(2) + (bezt[0].vec[2][1] - bezt[0].vec[1][1]).powi(2)).sqrt();
                let vx = bezt[1].vec[0][0].max(bezt[0].vec[1][0]) - bezt[0].vec[1][0];
                let vy = bezt[1].vec[0][1] - bezt[0].vec[1][1];
                let nlen = (vx * vx + vy * vy).sqrt();
                if nlen > f32::EPSILON {
                    let s = hlen / nlen;
                    bezt[0].vec[2] = [bezt[0].vec[1][0] + vx * s, bezt[0].vec[1][1] + vy * s];
                    bezt[0].vec[0] = [bezt[0].vec[1][0] - vx * s, bezt[0].vec[1][1] - vy * s];
                }
            }
            let a = n - 1;
            if bezt[a].h2 == ShaderCurveHandle::Auto {
                let hlen = ((bezt[a].vec[0][0] - bezt[a].vec[1][0]).powi(2) + (bezt[a].vec[0][1] - bezt[a].vec[1][1]).powi(2)).sqrt();
                let vx = bezt[a - 1].vec[2][0].min(bezt[a].vec[1][0]) - bezt[a].vec[1][0];
                let vy = bezt[a - 1].vec[2][1] - bezt[a].vec[1][1];
                let nlen = (vx * vx + vy * vy).sqrt();
                if nlen > f32::EPSILON {
                    let s = hlen / nlen;
                    bezt[a].vec[0] = [bezt[a].vec[1][0] + vx * s, bezt[a].vec[1][1] + vy * s];
                    bezt[a].vec[2] = [bezt[a].vec[1][0] - vx * s, bezt[a].vec[1][1] - vy * s];
                }
            }
        }
        let totpoint = (n - 1) * CM_RESOL;
        let mut allpoints = vec![[0.0f32; 2]; totpoint];
        for a in 0..n - 1 {
            let off = a * CM_RESOL;
            let (mut l, mut r) = (bezt[a].vec, bezt[a + 1].vec);
            let s1 = l[1];
            let e1 = r[1];
            correct_bezpart(s1, &mut l[2], &mut r[0], e1);
            forward_diff_bezier(l[1][0], l[2][0], r[0][0], r[1][0], &mut allpoints[off..off + CM_RESOL], 0, CM_RESOL - 1);
            forward_diff_bezier(l[1][1], l[2][1], r[0][1], r[1][1], &mut allpoints[off..off + CM_RESOL], 1, CM_RESOL - 1);
            bezt[a].vec = l;
            bezt[a + 1].vec = r;
        }
        let mut ext_in = [bezt[0].vec[0][0] - bezt[0].vec[1][0], bezt[0].vec[0][1] - bezt[0].vec[1][1]];
        let ein_r = (ext_in[0] * ext_in[0] + ext_in[1] * ext_in[1]).sqrt();
        if ein_r > 0.0 { ext_in[0] /= ein_r; ext_in[1] /= ein_r; }
        let oa = n - 1;
        let mut ext_out = [bezt[oa].vec[1][0] - bezt[oa].vec[2][0], bezt[oa].vec[1][1] - bezt[oa].vec[2][1]];
        let eout_r = (ext_out[0] * ext_out[0] + ext_out[1] * ext_out[1]).sqrt();
        if eout_r > 0.0 { ext_out[0] /= eout_r; ext_out[1] /= eout_r; }

        let step = CM_TABLEDIV * table_range;
        let mut out = Self { table: vec![[0.0; 2]; CM_TABLE + 1], mintable, range: 1.0 / step, ext_in, ext_out };
        let first = allpoints[0];
        let last = allpoints[totpoint - 1];
        let mut pidx = 0usize;
        let last_idx = totpoint - 1;
        for a in 0..=CM_TABLE {
            let cur_x = mintable + step * a as f32;
            while cur_x >= allpoints[pidx][0] && pidx != last_idx {
                pidx += 1;
            }
            let y = if pidx == 0 || (pidx == last_idx && cur_x >= allpoints[pidx][0]) {
                if (cur_x - allpoints[pidx][0]).abs() < 1e-6 { allpoints[pidx][1] } else { out.calc_extend(extrapolate, cur_x, first, last) }
            } else {
                let mut fac1 = allpoints[pidx][0] - allpoints[pidx - 1][0];
                let fac2 = allpoints[pidx][0] - cur_x;
                fac1 = if fac1 > f32::EPSILON { fac2 / fac1 } else { 0.0 };
                fac1 * allpoints[pidx - 1][1] + (1.0 - fac1) * allpoints[pidx][1]
            };
            out.table[a] = [cur_x, y];
        }
        out
    }

    fn eval(&self, extrapolate: bool, value: f32) -> f32 {
        let fi = (value - self.mintable) * self.range;
        if !(0.0..=CM_TABLE as f32).contains(&fi) {
            return self.calc_extend(extrapolate, value, self.table[0], self.table[CM_TABLE]);
        }
        let i = fi as usize;
        if i >= CM_TABLE { return self.table[CM_TABLE][1]; }
        let t = fi - i as f32;
        (1.0 - t) * self.table[i][1] + t * self.table[i + 1][1]
    }
}

fn minmax_curve(points: &[ShaderCurvePoint], min_x: &mut f32, max_x: &mut f32) {
    for pt in points {
        *min_x = (*min_x).min(pt.x);
        *max_x = (*max_x).max(pt.x);
    }
}

/// Bakes a Cycles `ShaderNodeFloatCurve` LUT (`cycles/blender/util.h:192-216`).
pub fn bake_float_curve_table(points: &[ShaderCurvePoint], extrapolate: bool, size: usize) -> (f32, f32, Vec<f32>) {
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    minmax_curve(points, &mut min_x, &mut max_x);
    if min_x > max_x { min_x = 0.0; max_x = 1.0; }
    let map = BakedCurveMap::build(points, 0.0, 1.0, extrapolate);
    let range = max_x - min_x;
    let n = size.max(1);
    let table = (0..=n).map(|i| map.eval(extrapolate, min_x + (i as f32 / n as f32) * range)).collect();
    (min_x, max_x, table)
}

/// Bakes a Cycles `ShaderNodeRGBCurve` LUT (`cycles/blender/util.h:218-266`: `mapR(mapI(t))`).
pub fn bake_rgb_curve_table(
    r: &[ShaderCurvePoint],
    g: &[ShaderCurvePoint],
    b: &[ShaderCurvePoint],
    combined: &[ShaderCurvePoint],
    extrapolate: bool,
    size: usize,
) -> (f32, f32, Vec<[f32; 3]>) {
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    for c in [r, g, b, combined] { minmax_curve(c, &mut min_x, &mut max_x); }
    if min_x > max_x { min_x = 0.0; max_x = 1.0; }
    let mr = BakedCurveMap::build(r, 0.0, 1.0, extrapolate);
    let mg = BakedCurveMap::build(g, 0.0, 1.0, extrapolate);
    let mb = BakedCurveMap::build(b, 0.0, 1.0, extrapolate);
    let mi = BakedCurveMap::build(combined, 0.0, 1.0, extrapolate);
    let range = max_x - min_x;
    let n = size.max(1);
    let table = (0..=n).map(|i| {
        let t = min_x + (i as f32 / n as f32) * range;
        let it = mi.eval(extrapolate, t);
        [mr.eval(extrapolate, it), mg.eval(extrapolate, it), mb.eval(extrapolate, it)]
    }).collect();
    (min_x, max_x, table)
}

/// Bakes a Cycles `ShaderNodeVectorCurve` LUT (`cycles/blender/util.h:218-279`, `clipr = [-1, 1]`).
pub fn bake_vector_curve_table(
    x: &[ShaderCurvePoint],
    y: &[ShaderCurvePoint],
    z: &[ShaderCurvePoint],
    extrapolate: bool,
    size: usize,
) -> (f32, f32, Vec<[f32; 3]>) {
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    for c in [x, y, z] { minmax_curve(c, &mut min_x, &mut max_x); }
    if min_x > max_x { min_x = -1.0; max_x = 1.0; }
    let mx = BakedCurveMap::build(x, -1.0, 1.0, extrapolate);
    let my = BakedCurveMap::build(y, -1.0, 1.0, extrapolate);
    let mz = BakedCurveMap::build(z, -1.0, 1.0, extrapolate);
    let range = max_x - min_x;
    let n = size.max(1);
    let table = (0..=n).map(|i| {
        let t = min_x + (i as f32 / n as f32) * range;
        [mx.eval(extrapolate, t), my.eval(extrapolate, t), mz.eval(extrapolate, t)]
    }).collect();
    (min_x, max_x, table)
}

/// Exact Cycles `float_ramp_lookup` (`cycles/kernel/svm/ramp.h:19-55`).
pub fn eval_float_ramp_lookup(table: &[f32], f_in: f32, extrapolate: bool) -> f32 {
    let n = table.len();
    if n == 0 { return 0.0; }
    if n == 1 { return table[0]; }
    if (!(0.0..=1.0).contains(&f_in)) && extrapolate {
        if f_in < 0.0 {
            let t0 = table[0];
            let dy = t0 - table[1];
            return t0 + dy * (-f_in) * (n - 1) as f32;
        }
        let t0 = table[n - 1];
        let dy = t0 - table[n - 2];
        return t0 + dy * (f_in - 1.0) * (n - 1) as f32;
    }
    let f = f_in.clamp(0.0, 1.0) * (n - 1) as f32;
    let i = (f as usize).min(n - 1);
    let t = f - i as f32;
    let a = table[i];
    if t > 0.0 && i + 1 < n { (1.0 - t) * a + t * table[i + 1] } else { a }
}

/// Exact Cycles `rgb_ramp_lookup` (`cycles/kernel/svm/ramp.h:57-93`).
pub fn eval_rgb_ramp_lookup(table: &[[f32; 3]], f_in: f32, extrapolate: bool) -> [f32; 3] {
    let n = table.len();
    if n == 0 { return [0.0; 3]; }
    if n == 1 { return table[0]; }
    if (!(0.0..=1.0).contains(&f_in)) && extrapolate {
        if f_in < 0.0 {
            let t0 = table[0];
            let t1 = table[1];
            let s = (-f_in) * (n - 1) as f32;
            return [t0[0] + (t0[0] - t1[0]) * s, t0[1] + (t0[1] - t1[1]) * s, t0[2] + (t0[2] - t1[2]) * s];
        }
        let t0 = table[n - 1];
        let t1 = table[n - 2];
        let s = (f_in - 1.0) * (n - 1) as f32;
        return [t0[0] + (t0[0] - t1[0]) * s, t0[1] + (t0[1] - t1[1]) * s, t0[2] + (t0[2] - t1[2]) * s];
    }
    let f = f_in.clamp(0.0, 1.0) * (n - 1) as f32;
    let i = (f as usize).min(n - 1);
    let t = f - i as f32;
    let a = table[i];
    if t > 0.0 && i + 1 < n {
        let b = table[i + 1];
        [(1.0 - t) * a[0] + t * b[0], (1.0 - t) * a[1] + t * b[1], (1.0 - t) * a[2] + t * b[2]]
    } else {
        a
    }
}

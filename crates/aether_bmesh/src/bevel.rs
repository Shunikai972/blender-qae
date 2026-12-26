#![forbid(unsafe_code)]
//! Pure-Rust port of Blender 5.2.2 LTS `bmesh/tools/bmesh_bevel.cc` (`bmesh.ops.bevel`).
//!
//! Supports both edge bevel (`BevelAffect::Edges`) and vertex bevel (`BevelAffect::Vertices`)
//! on closed manifold meshes and open sheets, with:
//! - `BevelOffsetType::{Offset, Width, Depth, Percent, Absolute}`
//! - `segments >= 1` (1-segment chamfer + multi-segment superellipse arc & corner patch)
//! - `profile` (`0.0..=1.0`, exact `super_r = -ln(2)/ln(sqrt(profile))` & even-chord solver)
//! - `clamp_overlap` (`geometry_collide_offset` for edges, pairwise length limit for verts)
//! - `M_NONE`, `M_POLY`, `M_TRI_FAN`, and `M_ADJ` (`tri_corner_adj_vmesh` / `make_cube_corner_adj_vmesh`
//!   + general `adj_vmesh` with Catmull-Clark `cubic_subdiv` and `interp_vmesh`).

#[path="codex_bevel_flags.rs"]
mod edge_data;
pub use edge_data::BevelEdgeDataOptions;
use aether_geometry::{canon_edge, derive_edges_from_faces, Face, Mesh};
use aether_math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const BEVEL_EPS: f64 = 1e-6;
const BEVEL_EPS_SQ: f64 = 1e-12;
const BEVEL_EPS_ANG: f64 = 1e-4;
const PRO_SQUARE_R: f64 = 1e4;
const PRO_CIRCLE_R: f64 = 2.0;
const PRO_LINE_R: f64 = 1.0;
const PRO_SQUARE_IN_R: f64 = 1e-4;
const CIRCLE_FULLNESS: [f64; 11] = [
    0.0, 0.559, 0.642, 0.551, 0.646, 0.624, 0.646, 0.619, 0.647, 0.639, 0.647,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BevelOffsetType {
    Offset,
    Width,
    Depth,
    Percent,
    Absolute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BevelAffect {
    Edges,
    Vertices,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BevelParams {
    pub offset: f64,
    pub offset_type: BevelOffsetType,
    pub segments: usize,
    pub profile: f64,
    pub affect: BevelAffect,
    pub clamp_overlap: bool,
}

impl Default for BevelParams {
    fn default() -> Self {
        Self {
            offset: 0.1,
            offset_type: BevelOffsetType::Offset,
            segments: 1,
            profile: 0.5,
            affect: BevelAffect::Edges,
            clamp_overlap: true,
        }
    }
}

#[derive(Debug, Clone)]
struct ProfileSpacing {
    seg: usize,
    seg_2: usize,
    xvals: Vec<f64>,
    yvals: Vec<f64>,
    xvals_2: Vec<f64>,
    yvals_2: Vec<f64>,
    fullness: f64,
}

#[derive(Debug, Clone)]
struct Profile {
    super_r: f64,
    start: Vec3,
    middle: Vec3,
    end: Vec3,
    plane_co: Vec3,
    plane_no: Vec3,
    proj_dir: Vec3,
    prof_co: Vec<Vec3>,
    prof_co_2: Vec<Vec3>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            super_r: PRO_CIRCLE_R,
            start: Vec3::ZERO,
            middle: Vec3::ZERO,
            end: Vec3::ZERO,
            plane_co: Vec3::ZERO,
            plane_no: Vec3::ZERO,
            proj_dir: Vec3::ZERO,
            prof_co: Vec::new(),
            prof_co_2: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct EdgeHalf {
    edge_key: [u32; 2],
    other_v: u32,
    fprev: Option<usize>,
    fnext: Option<usize>,
    is_bev: bool,
    offset_l_spec: f64,
    offset_r_spec: f64,
    offset_l: f64,
    offset_r: f64,
    leftv: Option<usize>,
    rightv: Option<usize>,
}

#[derive(Debug, Clone)]
struct BoundVert {
    co: Vec3,
    bm_v: Option<u32>,
    ebev_idx: Option<usize>,
    profile: Profile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MeshKind {
    None,
    Poly,
    TriFan,
    Adj,
}

#[derive(Debug, Clone)]
struct VMeshData {
    count: usize,
    seg: usize,
    co: Vec<Vec3>,
    bm_v: Vec<Option<u32>>,
}

impl VMeshData {
    fn new(count: usize, seg: usize) -> Self {
        let ns2 = seg / 2;
        let total = count * (ns2 + 1) * (seg + 1);
        Self {
            count,
            seg,
            co: vec![Vec3::ZERO; total],
            bm_v: vec![None; total],
        }
    }

    fn idx(&self, i: usize, j: usize, k: usize) -> usize {
        let ns2 = self.seg / 2;
        let s1 = self.seg + 1;
        (i * (ns2 + 1) + j) * s1 + k
    }

    fn is_canon(&self, i: usize, j: usize, k: usize) -> bool {
        let ns2 = self.seg / 2;
        if self.seg % 2 == 1 {
            j <= ns2 && k <= ns2
        } else {
            (j < ns2 && k <= ns2) || (j == ns2 && k == ns2 && i == 0)
        }
    }

    fn canon_ijk(&self, i: usize, j: usize, k: usize) -> (usize, usize, usize) {
        let n = self.count;
        let ns = self.seg;
        let ns2 = ns / 2;
        let odd = ns % 2;
        if odd == 0 && j == ns2 && k == ns2 {
            return (0, j, k);
        }
        if j <= ns2 - 1 + odd && k <= ns2 {
            return (i, j, k);
        }
        if k <= ns2 {
            return ((i + n - 1) % n, k, ns - j);
        }
        ((i + 1) % n, ns - k, j)
    }

    fn get_co(&self, i: usize, j: usize, k: usize) -> Vec3 {
        self.co[self.idx(i, j, k)]
    }

    fn get_co_canon(&self, i: usize, j: usize, k: usize) -> Vec3 {
        let (ci, cj, ck) = self.canon_ijk(i, j, k);
        self.co[self.idx(ci, cj, ck)]
    }

    fn set_co(&mut self, i: usize, j: usize, k: usize, v: Vec3) {
        let id = self.idx(i, j, k);
        self.co[id] = v;
    }

    fn set_co_canon(&mut self, i: usize, j: usize, k: usize, v: Vec3) {
        let (ci, cj, ck) = self.canon_ijk(i, j, k);
        let id = self.idx(ci, cj, ck);
        self.co[id] = v;
    }

    fn get_v(&self, i: usize, j: usize, k: usize) -> Option<u32> {
        self.bm_v[self.idx(i, j, k)]
    }

    fn set_v(&mut self, i: usize, j: usize, k: usize, v: u32) {
        let id = self.idx(i, j, k);
        self.bm_v[id] = Some(v);
    }

    fn copy_equiv_verts(&mut self) {
        let n = self.count;
        let ns = self.seg;
        let ns2 = ns / 2;
        for i in 0..n {
            for j in 0..=ns2 {
                for k in 0..=ns {
                    if self.is_canon(i, j, k) {
                        continue;
                    }
                    let (ci, cj, ck) = self.canon_ijk(i, j, k);
                    let src = self.idx(ci, cj, ck);
                    let dst = self.idx(i, j, k);
                    self.co[dst] = self.co[src];
                    self.bm_v[dst] = self.bm_v[src];
                }
            }
        }
    }

    fn center(&self) -> Vec3 {
        let ns2 = self.seg / 2;
        if self.seg % 2 == 1 {
            let mut acc = Vec3::ZERO;
            for i in 0..self.count {
                acc = acc + self.get_co(i, ns2, ns2);
            }
            acc / (self.count as f64)
        } else {
            self.get_co(0, ns2, ns2)
        }
    }
}

#[derive(Debug, Clone)]
struct BevVert {
    v: u32,
    co: Vec3,
    edges: Vec<EdgeHalf>,
    selcount: usize,
    offset: f64,
    bound: Vec<BoundVert>,
    mesh_kind: MeshKind,
    vmesh: Option<VMeshData>,
    is_closed_fan: bool,
}

fn super_r_from_profile(profile: f64) -> f64 {
    let p = profile.clamp(0.0, 1.0);
    if p >= 0.95 {
        return PRO_SQUARE_R;
    }
    if p <= 1e-6 {
        return PRO_SQUARE_IN_R;
    }
    let r = -(2.0f64).ln() / p.sqrt().ln();
    if (r - PRO_CIRCLE_R).abs() < 1e-4 {
        PRO_CIRCLE_R
    } else if (r - PRO_LINE_R).abs() < 1e-4 {
        PRO_LINE_R
    } else if r < 1e-4 {
        PRO_SQUARE_IN_R
    } else {
        r
    }
}

fn superellipse_co(x: f64, r: f64, rbig: bool) -> f64 {
    if rbig {
        (1.0 - x.clamp(0.0, 1.0).powf(r)).max(0.0).powf(1.0 / r)
    } else {
        1.0 - (1.0 - (1.0 - x).clamp(0.0, 1.0).powf(r)).max(0.0).powf(1.0 / r)
    }
}

fn find_superellipse_chord_endpoint(x0: f64, dtarget: f64, r: f64, rbig: bool) -> f64 {
    let y0 = superellipse_co(x0, r, rbig);
    let tol = 1e-13;
    let mut xmin = (x0 + std::f64::consts::FRAC_1_SQRT_2 * dtarget).min(1.0);
    let mut xmax = (x0 + dtarget).min(1.0);
    let ymin = superellipse_co(xmin, r, rbig);
    let ymax = superellipse_co(xmax, r, rbig);
    let mut dmaxerr = ((xmax - x0).powi(2) + (ymax - y0).powi(2)).sqrt() - dtarget;
    let mut dminerr = ((xmin - x0).powi(2) + (ymin - y0).powi(2)).sqrt() - dtarget;
    if (dmaxerr - dminerr).abs() < 1e-15 {
        return xmin;
    }
    let mut xnew = xmax - dmaxerr * (xmax - xmin) / (dmaxerr - dminerr);
    let mut last_upper = true;
    for _ in 0..10 {
        let xcl = xnew.clamp(0.0, 1.0);
        let ynew = superellipse_co(xcl, r, rbig);
        let dnewerr = ((xcl - x0).powi(2) + (ynew - y0).powi(2)).sqrt() - dtarget;
        if dnewerr.abs() < tol {
            return xcl;
        }
        if dnewerr < 0.0 {
            xmin = xcl;
            dminerr = dnewerr;
            let denom = dmaxerr * 0.5 - dminerr;
            xnew = if !last_upper && denom.abs() > 1e-15 {
                (dmaxerr * 0.5 * xmin - dminerr * xmax) / denom
            } else if (dmaxerr - dminerr).abs() > 1e-15 {
                xmax - dmaxerr * (xmax - xmin) / (dmaxerr - dminerr)
            } else {
                0.5 * (xmin + xmax)
            };
            last_upper = false;
        } else {
            xmax = xcl;
            dmaxerr = dnewerr;
            let denom = dmaxerr - dminerr * 0.5;
            xnew = if last_upper && denom.abs() > 1e-15 {
                (dmaxerr * xmin - dminerr * 0.5 * xmax) / denom
            } else if (dmaxerr - dminerr).abs() > 1e-15 {
                xmax - dmaxerr * (xmax - xmin) / (dmaxerr - dminerr)
            } else {
                0.5 * (xmin + xmax)
            };
            last_upper = true;
        }
    }
    xnew.clamp(0.0, 1.0)
}

fn find_even_superellipse_chords(n: usize, r: f64) -> (Vec<f64>, Vec<f64>) {
    let mut xvals = vec![0.0; n + 1];
    let mut yvals = vec![0.0; n + 1];
    let seg_odd = n % 2 == 1;
    let n2 = n / 2;

    if r == PRO_LINE_R {
        for i in 0..=n {
            xvals[i] = i as f64 / n as f64;
            yvals[i] = 1.0 - xvals[i];
        }
        return (xvals, yvals);
    }
    if r == PRO_CIRCLE_R {
        let step = std::f64::consts::FRAC_PI_2 / n as f64;
        for i in 0..=n {
            xvals[i] = (i as f64 * step).sin();
            yvals[i] = (i as f64 * step).cos();
        }
        return (xvals, yvals);
    }
    if r == PRO_SQUARE_IN_R {
        if !seg_odd {
            for i in 0..=n2 {
                xvals[i] = 0.0;
                yvals[i] = 1.0 - i as f64 / n2 as f64;
                xvals[n - i] = yvals[i];
                yvals[n - i] = xvals[i];
            }
        } else {
            let temp = 1.0 / (n2 as f64 + std::f64::consts::FRAC_1_SQRT_2);
            for i in 0..=n2 {
                xvals[i] = 0.0;
                yvals[i] = 1.0 - i as f64 * temp;
                xvals[n - i] = yvals[i];
                yvals[n - i] = xvals[i];
            }
        }
        return (xvals, yvals);
    }
    if r == PRO_SQUARE_R {
        if !seg_odd {
            for i in 0..=n2 {
                xvals[i] = i as f64 / n2 as f64;
                yvals[i] = 1.0;
                xvals[n - i] = yvals[i];
                yvals[n - i] = xvals[i];
            }
        } else {
            let temp = 1.0 / (n2 as f64 + std::f64::consts::FRAC_1_SQRT_2);
            for i in 0..=n2 {
                xvals[i] = i as f64 * temp;
                yvals[i] = 1.0;
                xvals[n - i] = yvals[i];
                yvals[n - i] = xvals[i];
            }
        }
        return (xvals, yvals);
    }

    let imax = (n + 1) / 2 - 1;
    let rbig = r > 1.0;
    let mx = if rbig {
        0.5f64.powf(1.0 / r)
    } else {
        1.0 - 0.5f64.powf(1.0 / r)
    };
    for i in 0..=imax {
        xvals[i] = i as f64 * mx / n as f64 * 2.0;
        yvals[i] = superellipse_co(xvals[i], r, rbig);
    }
    yvals[0] = 1.0;
    for _ in 0..10 {
        let mut sum = 0.0;
        let mut dmin = 2.0f64;
        let mut dmax = 0.0f64;
        for i in 0..imax {
            let d = ((xvals[i + 1] - xvals[i]).powi(2) + (yvals[i + 1] - yvals[i]).powi(2)).sqrt();
            sum += d;
            dmax = dmax.max(d);
            dmin = dmin.min(d);
        }
        let davg = if seg_odd {
            sum += std::f64::consts::FRAC_1_SQRT_2 * (yvals[imax] - xvals[imax]);
            sum / (imax as f64 + 0.5)
        } else {
            sum += ((xvals[imax] - mx).powi(2) + (yvals[imax] - mx).powi(2)).sqrt();
            sum / (imax as f64 + 1.0)
        };
        if (dmax - davg) <= 1e-7 && (dmin - davg) >= -1e-7 {
            break;
        }
        for i in 1..=imax {
            xvals[i] = find_superellipse_chord_endpoint(xvals[i - 1], davg, r, rbig);
            yvals[i] = superellipse_co(xvals[i], r, rbig);
        }
    }
    if !seg_odd {
        xvals[imax + 1] = mx;
        yvals[imax + 1] = mx;
    }
    for i in (imax + 1)..=n {
        yvals[i] = xvals[n - i];
        xvals[i] = yvals[n - i];
    }
    if !rbig {
        for i in 0..=n {
            let tmp = xvals[i];
            xvals[i] = 1.0 - yvals[i];
            yvals[i] = 1.0 - tmp;
        }
    }
    (xvals, yvals)
}

fn power_of_2_max(x: usize) -> usize {
    let mut p = 1usize;
    while p < x {
        p <<= 1;
    }
    p
}

fn build_profile_spacing(seg: usize, profile: f64, super_r: f64) -> ProfileSpacing {
    if seg <= 1 {
        return ProfileSpacing {
            seg,
            seg_2: 0,
            xvals: Vec::new(),
            yvals: Vec::new(),
            xvals_2: Vec::new(),
            yvals_2: Vec::new(),
            fullness: 0.0,
        };
    }
    let seg_2 = power_of_2_max(seg).max(4);
    let (xvals, yvals) = find_even_superellipse_chords(seg, super_r);
    let (xvals_2, yvals_2) = if seg_2 == seg {
        (xvals.clone(), yvals.clone())
    } else {
        find_even_superellipse_chords(seg_2, super_r)
    };
    let fullness = if super_r == PRO_LINE_R {
        0.0
    } else if super_r == PRO_CIRCLE_R && seg <= CIRCLE_FULLNESS.len() {
        CIRCLE_FULLNESS[seg - 1]
    } else if seg % 2 == 0 {
        2.4506 * profile - 0.000003 * seg as f64 - 0.6266
    } else {
        2.3635 * profile + 0.000152 * seg as f64 - 0.6060
    };
    ProfileSpacing {
        seg,
        seg_2,
        xvals,
        yvals,
        xvals_2,
        yvals_2,
        fullness,
    }
}

fn make_unit_square_map(va: Vec3, vmid: Vec3, vb: Vec3) -> Option<[Vec3; 4]> {
    let va_vmid = vmid - va;
    let vb_vmid = vmid - vb;
    let la = va_vmid.length();
    let lb = vb_vmid.length();
    if la <= BEVEL_EPS || lb <= BEVEL_EPS {
        return None;
    }
    let ang = (va_vmid.dot(vb_vmid) / (la * lb)).clamp(-1.0, 1.0).acos();
    if (ang - std::f64::consts::PI).abs() <= BEVEL_EPS_ANG {
        return None;
    }
    let vo = va - vb_vmid;
    let vddir = vb_vmid.cross(va_vmid).try_normalize().unwrap_or(Vec3::Z);
    let vd = vo + vddir;
    Some([
        vmid - va,
        vmid - vb,
        vmid + vd - va - vb,
        va + vb - vmid,
    ])
}

fn mul_map(m: &[Vec3; 4], p: Vec3) -> Vec3 {
    m[0] * p.x + m[1] * p.y + m[2] * p.z + m[3]
}

fn make_unit_cube_map(va: Vec3, vb: Vec3, vc: Vec3, vd: Vec3) -> [Vec3; 4] {
    [
        (va - vb - vc + vd) * 0.5,
        (vb - va - vc + vd) * 0.5,
        (vc - va - vb + vd) * 0.5,
        (va + vb + vc - vd) * 0.5,
    ]
}

fn isect_line_line_closest(a1: Vec3, a2: Vec3, b1: Vec3, b2: Vec3) -> Option<(Vec3, Vec3)> {
    let d1 = a2 - a1;
    let d2 = b2 - b1;
    let r = a1 - b1;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    if a <= 1e-18 || e <= 1e-18 {
        return None;
    }
    let b = d1.dot(d2);
    let c = d1.dot(r);
    let denom = a * e - b * b;
    if denom.abs() <= 1e-18 {
        return None;
    }
    let s = (b * f - c * e) / denom;
    let t = (a * f - b * c) / denom;
    Some((a1 + d1 * s, b1 + d2 * t))
}

fn isect_line_plane(a: Vec3, b: Vec3, p_co: Vec3, p_no: Vec3) -> Option<Vec3> {
    let ab = b - a;
    let denom = ab.dot(p_no);
    if denom.abs() <= 1e-14 {
        return None;
    }
    let t = (p_co - a).dot(p_no) / denom;
    Some(a + ab * t)
}

fn calculate_profile_segments(
    pro: &Profile,
    map: Option<&[Vec3; 4]>,
    ns: usize,
    xvals: &[f64],
    yvals: &[f64],
) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(ns + 1);
    for k in 0..=ns {
        let co = if k == 0 {
            pro.start
        } else if k == ns {
            pro.end
        } else if let Some(m) = map {
            mul_map(m, Vec3::new(xvals[k], yvals[k], 0.0))
        } else {
            pro.start + (pro.end - pro.start) * (k as f64 / ns as f64)
        };
        let proj = if pro.proj_dir.length_sq() > 1e-18 && pro.plane_no.length_sq() > 1e-18 {
            isect_line_plane(co, co + pro.proj_dir, pro.plane_co, pro.plane_no).unwrap_or(co)
        } else {
            co
        };
        out.push(proj);
    }
    out
}

fn calculate_profile(spacing: &ProfileSpacing, pro: &mut Profile) {
    if spacing.seg <= 1 {
        return;
    }
    let map = if pro.super_r == PRO_LINE_R {
        None
    } else {
        make_unit_square_map(pro.start, pro.middle, pro.end)
    };
    pro.prof_co = calculate_profile_segments(
        pro,
        map.as_ref(),
        spacing.seg,
        &spacing.xvals,
        &spacing.yvals,
    );
    pro.prof_co_2 = if spacing.seg_2 == spacing.seg {
        pro.prof_co.clone()
    } else {
        calculate_profile_segments(
            pro,
            map.as_ref(),
            spacing.seg_2,
            &spacing.xvals_2,
            &spacing.yvals_2,
        )
    };
}

fn get_profile_point(spacing: &ProfileSpacing, pro: &Profile, i: usize, nseg: usize) -> Vec3 {
    if spacing.seg <= 1 {
        return if i == 0 { pro.start } else { pro.end };
    }
    if nseg == spacing.seg {
        pro.prof_co[i]
    } else {
        let step = spacing.seg_2 / nseg;
        pro.prof_co_2[i * step]
    }
}

fn snap_to_superellipsoid(co: Vec3, r: f64) -> Vec3 {
    if r == PRO_CIRCLE_R {
        return co.try_normalize().unwrap_or(co);
    }
    let a = co.x.max(0.0);
    let b = co.y.max(0.0);
    let c = co.z.max(0.0);
    if r == PRO_SQUARE_R || r == PRO_SQUARE_IN_R {
        return Vec3::new(a.min(1.0), b.min(1.0), c.min(1.0));
    }
    let rinv = 1.0 / r;
    if a == 0.0 {
        if b == 0.0 {
            Vec3::new(0.0, 0.0, c.powf(rinv))
        } else {
            let y = (1.0 / (1.0 + (c / b).powf(r))).powf(rinv);
            Vec3::new(0.0, y, c * y / b)
        }
    } else {
        let x = (1.0 / (1.0 + (b / a).powf(r) + (c / a).powf(r))).powf(rinv);
        Vec3::new(x, b * x / a, c * x / a)
    }
}

fn sabin_gamma(n: usize) -> f64 {
    match n {
        0..=2 => 0.0,
        3 => 0.065247584,
        4 => 0.25,
        5 => 0.401983447,
        6 => 0.523423277,
        _ => {
            let k = (std::f64::consts::PI / n as f64).cos();
            let k2 = k * k;
            let k4 = k2 * k2;
            let k6 = k4 * k2;
            let y = ((3.0f64).sqrt() * (64.0 * k6 - 144.0 * k4 + 135.0 * k2 - 27.0).sqrt()
                + 9.0 * k)
                .cbrt();
            let x = 0.480749856769136 * y - (0.231120424783545 * (12.0 * k2 - 9.0)) / y;
            (k * x + 2.0 * k2 - 1.0) / (x * x * (k * x + 1.0))
        }
    }
}

fn avg4(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> Vec3 {
    (a + b + c + d) * 0.25
}

fn cubic_subdiv(spacing: &ProfileSpacing, profiles: &[Profile], vm_in: &mut VMeshData) -> VMeshData {
    let n_bnd = vm_in.count;
    let ns_in = vm_in.seg;
    let ns_in2 = ns_in / 2;
    let ns_out = 2 * ns_in;
    let mut vm_out = VMeshData::new(n_bnd, ns_out);

    for i in 0..n_bnd {
        vm_out.set_co(i, 0, 0, vm_in.get_co(i, 0, 0));
        for k in 1..ns_in {
            let co = vm_in.get_co(i, 0, k);
            let co1 = vm_in.get_co(i, 0, k - 1);
            let co2 = vm_in.get_co(i, 0, k + 1);
            let acc = (co1 + co2) - co * 2.0;
            vm_out.set_co_canon(i, 0, 2 * k, co - acc / 6.0);
        }
    }
    for i in 0..n_bnd {
        for k in (1..ns_out).step_by(2) {
            let co = get_profile_point(spacing, &profiles[i], k, ns_out);
            let co1 = vm_out.get_co_canon(i, 0, k - 1);
            let co2 = vm_out.get_co_canon(i, 0, k + 1);
            let acc = (co1 + co2) - co * 2.0;
            vm_out.set_co_canon(i, 0, k, co - acc / 6.0);
        }
    }
    vm_out.copy_equiv_verts();

    for i in 0..n_bnd {
        for k in 0..ns_in {
            vm_in.set_co(i, 0, k, vm_out.get_co(i, 0, 2 * k));
        }
    }
    vm_in.copy_equiv_verts();

    // Face vertices
    for i in 0..n_bnd {
        for j in 0..ns_in2 {
            for k in 0..ns_in2 {
                let c = avg4(
                    vm_in.get_co(i, j, k),
                    vm_in.get_co(i, j, k + 1),
                    vm_in.get_co(i, j + 1, k),
                    vm_in.get_co(i, j + 1, k + 1),
                );
                vm_out.set_co(i, 2 * j + 1, 2 * k + 1, c);
            }
        }
    }
    // Vertical edge vertices
    for i in 0..n_bnd {
        for j in 0..ns_in2 {
            for k in 1..=ns_in2 {
                let c = avg4(
                    vm_in.get_co(i, j, k),
                    vm_in.get_co(i, j + 1, k),
                    vm_out.get_co_canon(i, 2 * j + 1, 2 * k - 1),
                    vm_out.get_co_canon(i, 2 * j + 1, 2 * k + 1),
                );
                vm_out.set_co(i, 2 * j + 1, 2 * k, c);
            }
        }
    }
    // Horizontal edge vertices
    for i in 0..n_bnd {
        for j in 1..ns_in2 {
            for k in 0..ns_in2 {
                let c = avg4(
                    vm_in.get_co(i, j, k),
                    vm_in.get_co(i, j, k + 1),
                    vm_out.get_co_canon(i, 2 * j - 1, 2 * k + 1),
                    vm_out.get_co_canon(i, 2 * j + 1, 2 * k + 1),
                );
                vm_out.set_co(i, 2 * j, 2 * k + 1, c);
            }
        }
    }
    // Interior vertices
    let gamma = 0.25;
    let beta = -gamma;
    for i in 0..n_bnd {
        for j in 1..ns_in2 {
            for k in 1..=ns_in2 {
                let co1 = avg4(
                    vm_out.get_co_canon(i, 2 * j, 2 * k - 1),
                    vm_out.get_co_canon(i, 2 * j, 2 * k + 1),
                    vm_out.get_co_canon(i, 2 * j - 1, 2 * k),
                    vm_out.get_co_canon(i, 2 * j + 1, 2 * k),
                );
                let co2 = avg4(
                    vm_out.get_co_canon(i, 2 * j - 1, 2 * k - 1),
                    vm_out.get_co_canon(i, 2 * j + 1, 2 * k - 1),
                    vm_out.get_co_canon(i, 2 * j - 1, 2 * k + 1),
                    vm_out.get_co_canon(i, 2 * j + 1, 2 * k + 1),
                );
                let c = co1 + co2 * beta + vm_in.get_co(i, j, k) * gamma;
                vm_out.set_co(i, 2 * j, 2 * k, c);
            }
        }
    }
    vm_out.copy_equiv_verts();

    // Center vertex (Sabin modification)
    let sg = sabin_gamma(n_bnd);
    let sb = -sg;
    let mut co1 = Vec3::ZERO;
    let mut co2 = Vec3::ZERO;
    for i in 0..n_bnd {
        co1 = co1 + vm_out.get_co(i, ns_in, ns_in - 1);
        co2 = co2 + vm_out.get_co(i, ns_in - 1, ns_in - 1);
        co2 = co2 + vm_out.get_co(i, ns_in - 1, ns_in + 1);
    }
    let center = co1 / (n_bnd as f64)
        + co2 * (sb / (2.0 * n_bnd as f64))
        + vm_in.get_co(0, ns_in2, ns_in2) * sg;
    for i in 0..n_bnd {
        vm_out.set_co(i, ns_in, ns_in, center);
    }

    // Copy profile boundary vertices back
    for i in 0..n_bnd {
        let inext = (i + 1) % n_bnd;
        for k in 0..=ns_out {
            let co = get_profile_point(spacing, &profiles[i], k, ns_out);
            vm_out.set_co(i, 0, k, co);
            if k >= ns_in && k < ns_out {
                vm_out.set_co(inext, ns_out - k, 0, co);
            }
        }
    }
    vm_out
}

fn fill_vmesh_fracs(vm: &VMeshData, i: usize) -> Vec<f64> {
    let ns = vm.seg;
    let mut frac = vec![0.0; ns + 1];
    let mut total = 0.0;
    for k in 0..ns {
        total += vm.get_co(i, 0, k).distance(vm.get_co(i, 0, k + 1));
        frac[k + 1] = total;
    }
    if total > 0.0 {
        for f in frac.iter_mut().skip(1) {
            *f /= total;
        }
    } else {
        frac[ns] = 1.0;
    }
    frac
}

fn fill_profile_fracs(spacing: &ProfileSpacing, pro: &Profile, ns: usize) -> Vec<f64> {
    let mut frac = vec![0.0; ns + 1];
    let mut total = 0.0;
    let mut prev = pro.start;
    for k in 0..ns {
        let next = get_profile_point(spacing, pro, k + 1, ns);
        total += prev.distance(next);
        frac[k + 1] = total;
        prev = next;
    }
    if total > 0.0 {
        for f in frac.iter_mut().skip(1) {
            *f /= total;
        }
    } else {
        frac[ns] = 1.0;
    }
    frac
}

fn interp_range(frac: &[f64], n: usize, f: f64) -> (usize, f64) {
    for i in 0..n {
        if f <= frac[i + 1] {
            let rest = f - frac[i];
            let span = frac[i + 1] - frac[i];
            let mut r = if rest == 0.0 || span.abs() < 1e-15 { 0.0 } else { rest / span };
            if i == n - 1 && (r - 1.0).abs() < 1e-12 {
                return (n, 0.0);
            }
            r = r.clamp(0.0, 1.0);
            return (i, r);
        }
    }
    (n, 0.0)
}

fn interp_vmesh(spacing: &ProfileSpacing, profiles: &[Profile], vm_in: &VMeshData, nseg: usize) -> VMeshData {
    let n_bnd = vm_in.count;
    let ns_in = vm_in.seg;
    let nseg2 = nseg / 2;
    let odd = nseg % 2;
    let mut vm_out = VMeshData::new(n_bnd, nseg);
    let mut prev_frac = fill_vmesh_fracs(vm_in, n_bnd - 1);
    let mut prev_new_frac = fill_profile_fracs(spacing, &profiles[n_bnd - 1], nseg);
    for i in 0..n_bnd {
        let frac = fill_vmesh_fracs(vm_in, i);
        let new_frac = fill_profile_fracs(spacing, &profiles[i], nseg);
        for j in 0..=(nseg2 - 1 + odd) {
            for k in 0..=nseg2 {
                let (k_in, restk) = interp_range(&frac, ns_in, new_frac[k]);
                let (k_in_prev, restkprev) = interp_range(&prev_frac, ns_in, prev_new_frac[nseg - j]);
                let mut j_in = ns_in - k_in_prev;
                let mut restj = -restkprev;
                if restj > -BEVEL_EPS {
                    restj = 0.0;
                } else {
                    j_in -= 1;
                    restj += 1.0;
                }
                let co = if restj < BEVEL_EPS && restk < BEVEL_EPS {
                    vm_in.get_co_canon(i, j_in, k_in)
                } else {
                    let j0inc = if restj < BEVEL_EPS || j_in == ns_in { 0 } else { 1 };
                    let k0inc = if restk < BEVEL_EPS || k_in == ns_in { 0 } else { 1 };
                    let q0 = vm_in.get_co_canon(i, j_in, k_in);
                    let q1 = vm_in.get_co_canon(i, j_in, k_in + k0inc);
                    let q2 = vm_in.get_co_canon(i, j_in + j0inc, k_in + k0inc);
                    let q3 = vm_in.get_co_canon(i, j_in + j0inc, k_in);
                    let b0 = q0 + (q1 - q0) * restk;
                    let b1 = q3 + (q2 - q3) * restk;
                    b0 + (b1 - b0) * restj
                };
                vm_out.set_co(i, j, k, co);
            }
        }
        prev_frac = frac;
        prev_new_frac = new_frac;
    }
    if odd == 0 {
        vm_out.set_co(0, nseg2, nseg2, vm_in.center());
    }
    vm_out.copy_equiv_verts();
    vm_out
}

fn make_cube_corner_adj_vmesh(spacing: &ProfileSpacing, super_r: f64) -> VMeshData {
    let nseg = spacing.seg;
    let ns2 = nseg / 2;
    if super_r == PRO_SQUARE_R {
        let mut vm = VMeshData::new(3, nseg);
        for i in 0..3 {
            for j in 0..=ns2 {
                for k in 0..=ns2 {
                    if !vm.is_canon(i, j, k) {
                        continue;
                    }
                    let mut c = [0.0; 3];
                    c[i] = 1.0;
                    c[(i + 1) % 3] = k as f64 * 2.0 / nseg as f64;
                    c[(i + 2) % 3] = j as f64 * 2.0 / nseg as f64;
                    vm.set_co(i, j, k, Vec3::from_array(c));
                }
            }
        }
        vm.copy_equiv_verts();
        return vm;
    }

    let mut vm0 = VMeshData::new(3, 2);
    let mut profiles = Vec::with_capacity(3);
    let bpts = [Vec3::X, Vec3::Y, Vec3::Z];
    for i in 0..3 {
        let start = bpts[i];
        let end = bpts[(i + 1) % 3];
        let mut mid = [0.0; 3];
        mid[i] = 1.0;
        mid[(i + 1) % 3] = 1.0;
        let pno = start.cross(end);
        let mut pro = Profile {
            super_r,
            start,
            middle: Vec3::from_array(mid),
            end,
            plane_co: start,
            plane_no: pno,
            proj_dir: pno,
            prof_co: Vec::new(),
            prof_co_2: Vec::new(),
        };
        calculate_profile(spacing, &mut pro);
        vm0.set_co(i, 0, 0, start);
        vm0.set_co(i, 0, 1, get_profile_point(spacing, &pro, 1, 2));
        profiles.push(pro);
    }
    let mut center = Vec3::new(1.0 / 3.0f64.sqrt(), 1.0 / 3.0f64.sqrt(), 1.0 / 3.0f64.sqrt());
    if nseg > 2 {
        if super_r > 1.5 {
            center = center * 1.4;
        } else if super_r < 0.75 {
            center = center * 0.6;
        }
    }
    vm0.set_co(0, 1, 1, center);
    vm0.copy_equiv_verts();

    let mut vm1 = vm0;
    while vm1.seg < nseg {
        vm1 = cubic_subdiv(spacing, &profiles, &mut vm1);
    }
    if vm1.seg != nseg {
        vm1 = interp_vmesh(spacing, &profiles, &vm1, nseg);
    }
    for i in 0..3 {
        for j in 0..=ns2 {
            for k in 0..=nseg {
                let c = vm1.get_co(i, j, k);
                vm1.set_co(i, j, k, snap_to_superellipsoid(c, super_r));
            }
        }
    }
    vm1
}

fn edge_face_angle(edge: &EdgeHalf, face_normals: &[Vec3]) -> f64 {
    if let (Some(fp), Some(fnx)) = (edge.fprev, edge.fnext) {
        let d = face_normals[fp].dot(face_normals[fnx]).clamp(-1.0, 1.0);
        std::f64::consts::PI - d.acos()
    } else {
        0.0
    }
}

fn slide_dist(v_co: Vec3, other_co: Vec3, d: f64) -> Vec3 {
    let dir = (other_co - v_co).try_normalize().unwrap_or(Vec3::ZERO);
    v_co + dir * d
}

fn offset_in_plane(v_co: Vec3, other_co: Vec3, plane_no: Option<Vec3>, left: bool, dist: f64) -> Vec3 {
    let dir = (other_co - v_co).try_normalize().unwrap_or(Vec3::X);
    let no = plane_no.unwrap_or_else(|| {
        if dir.x.abs() < dir.y.abs() { Vec3::X } else { Vec3::Y }
    });
    let fdir = if left { dir.cross(no) } else { no.cross(dir) }
        .try_normalize()
        .unwrap_or(Vec3::ZERO);
    v_co + fdir * dist
}

fn offset_meet(
    v_co: Vec3,
    e1: &EdgeHalf,
    e2: &EdgeHalf,
    verts: &[Vec3],
    f_no: Option<Vec3>,
    offset_type: BevelOffsetType,
    face_normals: &[Vec3],
) -> Vec3 {
    let p1 = verts[e1.other_v as usize];
    let p2 = verts[e2.other_v as usize];
    let dir1 = v_co - p1;
    let dir2 = p2 - v_co;
    let l1 = dir1.length();
    let l2 = dir2.length();
    if l1 <= 1e-12 || l2 <= 1e-12 {
        return v_co;
    }
    let ang = (dir1.dot(dir2) / (l1 * l2)).clamp(-1.0, 1.0).acos();
    let ref_n = f_no
        .or_else(|| e1.fnext.map(|fi| face_normals[fi]))
        .or_else(|| e2.fprev.map(|fi| face_normals[fi]))
        .unwrap_or(Vec3::Z);
    if ang < BEVEL_EPS_ANG {
        let perp = (dir1 + dir2).cross(ref_n).try_normalize().unwrap_or(Vec3::ZERO);
        let d = e1.offset_r.max(e2.offset_l) / (ang * 0.5).cos().max(1e-6);
        return v_co + perp * d;
    }
    if (ang - std::f64::consts::PI).abs() < BEVEL_EPS_ANG {
        return slide_dist(v_co, p2, e1.offset_r.max(e2.offset_l));
    }
    let mut norm_v = dir2.cross(dir1).try_normalize().unwrap_or(ref_n);
    if norm_v.dot(ref_n) < 0.0 {
        norm_v = -norm_v;
    }
    let norm_perp1 = dir1.cross(norm_v).try_normalize().unwrap_or(Vec3::ZERO);
    let norm_perp2 = dir2.cross(norm_v).try_normalize().unwrap_or(Vec3::ZERO);
    let (off1a, off1b, off2a, off2b) = if matches!(offset_type, BevelOffsetType::Percent | BevelOffsetType::Absolute) {
        let a1 = slide_dist(v_co, p2, e1.offset_r);
        let b1 = slide_dist(p1, p1 + (p2 - v_co), e1.offset_r);
        let a2 = slide_dist(v_co, p1, e2.offset_l);
        let b2 = slide_dist(p2, p2 + (p1 - v_co), e2.offset_l);
        (a1, b1, a2, b2)
    } else {
        let a1 = v_co + norm_perp1 * e1.offset_r;
        let b1 = a1 - dir1;
        let a2 = v_co + norm_perp2 * e2.offset_l;
        let b2 = a2 + dir2;
        (a1, b1, a2, b2)
    };
    if let Some((meet, _)) = isect_line_line_closest(off1a, off1b, off2a, off2b) {
        meet
    } else {
        0.5 * (off1a + off2a)
    }
}

/// Slide a miter meeting point along the sole intervening non-beveled edge.
/// Only convex, non-collinear face angles qualify (Blender BEVEL_GOOD_ANGLE).
/// Corresponds to good_offset_on_edge_between / offset_on_edge_between.
fn offset_between_single_edge(bv:&BevVert,e1:&EdgeHalf,e2:&EdgeHalf,emid:&EdgeHalf,
                              verts:&[Vec3],normal:Vec3,offset_type:BevelOffsetType)->Option<Vec3>{
    let d1=(verts[e1.other_v as usize]-bv.co).try_normalize()?;
    let d2=(verts[e2.other_v as usize]-bv.co).try_normalize()?;
    let dv=verts[emid.other_v as usize]-bv.co;
    let dm=dv.try_normalize()?;
    let angle=|a:Vec3,b:Vec3|->Option<f64>{
        let c=a.dot(b).clamp(-1.,1.);
        let ang=c.acos();
        (ang>=0.1 && std::f64::consts::PI-ang>=0.1 && a.cross(b).dot(normal)>=0.).then_some(ang)
    };
    let a=angle(d1,dm)?;let b=angle(dm,d2)?;
    let len=match offset_type{
        BevelOffsetType::Percent=>dv.length()*bv.offset/100.,
        BevelOffsetType::Absolute=>bv.offset,
        _=>0.5*(e1.offset_r/a.sin()+e2.offset_l/b.sin()),
    };
    Some(bv.co+dm*len)
}

fn make_profile(
    bp: &BevelParams,
    super_r: f64,
    bv: &BevVert,
    bnd_idx: usize,
    verts: &[Vec3],
) -> Profile {
    let n = bv.bound.len();
    let start = bv.bound[bnd_idx].co;
    let end = bv.bound[(bnd_idx + 1) % n].co;
    let mut pro = Profile {
        super_r,
        start,
        end,
        ..Default::default()
    };
    if let Some(ei) = bv.bound[bnd_idx].ebev_idx {
        let e = &bv.edges[ei];
        let p_other = verts[e.other_v as usize];
        let proj_dir = (bv.co - p_other).try_normalize().unwrap_or(Vec3::Z);
        let middle = isect_line_line_closest(bv.co, p_other, start, end)
            .map(|(m, _)| m)
            .unwrap_or(bv.co);
        let d1 = (middle - start).try_normalize().unwrap_or(Vec3::ZERO);
        let d2 = (middle - end).try_normalize().unwrap_or(Vec3::ZERO);
        let plane_no = d1.cross(d2).try_normalize().unwrap_or(Vec3::ZERO);
        if plane_no.length_sq() < 1e-12 {
            let mut linear = true;
            let ep = &bv.edges[(ei + bv.edges.len() - 1) % bv.edges.len()];
            let en = &bv.edges[(ei + 1) % bv.edges.len()];
            if ep.is_bev && en.is_bev && bv.selcount >= 3 {
                let d3 = (bv.co - verts[ep.other_v as usize]).try_normalize().unwrap_or(Vec3::ZERO);
                let d4 = (bv.co - verts[en.other_v as usize]).try_normalize().unwrap_or(Vec3::ZERO);
                if let Some((meet, _)) = isect_line_line_closest(start, start + d3, end, end + d4) {
                    let nd1 = (meet - start).try_normalize().unwrap_or(Vec3::ZERO);
                    let nd2 = (meet - end).try_normalize().unwrap_or(Vec3::ZERO);
                    let npn = nd1.cross(nd2).try_normalize().unwrap_or(Vec3::ZERO);
                    if npn.length_sq() > 1e-12 {
                        pro.middle = meet;
                        pro.plane_co = start;
                        pro.plane_no = npn;
                        pro.proj_dir = npn;
                        linear = false;
                    }
                }
            }
            if linear {
                pro.super_r = PRO_LINE_R;
                pro.middle = (start + end) * 0.5;
            }
        } else {
            pro.middle = middle;
            pro.plane_co = start;
            pro.plane_no = plane_no;
            pro.proj_dir = proj_dir;
        }
    } else if bp.affect == BevelAffect::Vertices {
        let d1 = (bv.co - start).try_normalize().unwrap_or(Vec3::ZERO);
        let d2 = (bv.co - end).try_normalize().unwrap_or(Vec3::ZERO);
        if d1.cross(d2).length_sq() < 1e-12 {
            pro.super_r = PRO_LINE_R;
            pro.middle = (start + end) * 0.5;
        } else {
            pro.middle = bv.co;
            pro.super_r = super_r;
        }
    } else {
        pro.super_r = PRO_LINE_R;
        pro.middle = (start + end) * 0.5;
    }
    pro
}

fn build_ordered_edge_fan(
    v: u32,
    mesh: &Mesh,
    edge_faces: &BTreeMap<[u32; 2], Vec<usize>>,
    bev_edges: &BTreeSet<[u32; 2]>,
) -> (Vec<EdgeHalf>, bool) {
    // Each incident face contributes a directed corner `(prev_other -> v -> next_other)` in face CCW order.
    // Looking down from outward normal: next edge in CCW fan around `v` shares `fnext == prev_face.fprev`.
    let mut next_by_edge: BTreeMap<u32, u32> = BTreeMap::new();
    let mut f_before: BTreeMap<u32, usize> = BTreeMap::new();
    let mut f_after: BTreeMap<u32, usize> = BTreeMap::new();
    let mut incident_others: BTreeSet<u32> = BTreeSet::new();

    for (fi, f) in mesh.faces.iter().enumerate() {
        let n = f.vertices.len();
        if let Some(pos) = f.vertices.iter().position(|&vi| vi == v) {
            let v_prev = f.vertices[(pos + n - 1) % n];
            let v_next = f.vertices[(pos + 1) % n];
            incident_others.insert(v_prev);
            incident_others.insert(v_next);
            // Going CCW around `v`: from `v_next` across face `fi` to `v_prev`.
            f_after.insert(v_next, fi);
            f_before.insert(v_prev, fi);
            next_by_edge.insert(v_next, v_prev);
        }
    }
    if incident_others.is_empty() {
        return (Vec::new(), false);
    }
    // Check if open boundary (some edge has no f_before)
    let open_start = incident_others.iter().copied().find(|o| !f_before.contains_key(o));
    let is_closed = open_start.is_none();
    let start = open_start.unwrap_or_else(|| *incident_others.iter().next().unwrap());

    let mut ordered = Vec::with_capacity(incident_others.len());
    let mut cur = start;
    let mut seen = BTreeSet::new();
    while seen.insert(cur) {
        let key = canon_edge(v, cur);
        let fp = f_before.get(&cur).copied();
        let fnx = f_after.get(&cur).copied();
        let is_bev = edge_faces.get(&key).is_some_and(|fs| fs.len() == 2) && bev_edges.contains(&key);
        ordered.push(EdgeHalf {
            edge_key: key,
            other_v: cur,
            fprev: fp,
            fnext: fnx,
            is_bev,
            offset_l_spec: 0.0,
            offset_r_spec: 0.0,
            offset_l: 0.0,
            offset_r: 0.0,
            leftv: None,
            rightv: None,
        });
        if let Some(&nxt) = next_by_edge.get(&cur) {
            cur = nxt;
        } else {
            break;
        }
    }
    // Reverse so order matches Blender's `bv->edges` (`fnext` of `e` equals `fprev` of `e.next`)?
    // Verify: in our loop, `f_after[cur] == fi == f_before[nxt]`, so `e.fnext == e_next.fprev`!
    // Wait: let's check left/right convention!
    // In face `fi`: vertices go `v_prev -> v -> v_next`. So outward normal points `(v_next - v) x (v_prev - v)`.
    // For edge `v -> v_next` (`e`), `fi` is to the LEFT of `v -> v_next` (`dir x n` points opposite to `v_prev` -> `left` is `fprev`? No: `n x dir` points INTO `fi`, i.e., `fnext` is on the RIGHT? Let's verify!).
    // Take unit cube top face (+Z): `( -1,-1,1 ) -> ( 1,-1,1 ) -> ( 1,1,1 ) -> ( -1,1,1 )`.
    // At corner `v = (1,1,1)`: `v_prev = (1,-1,1)`, `v_next = (-1,1,1)`.
    // `next_by_edge[-X] = -Y`. Face `top` (+Z) has `f_after[-X] = top`, `f_before[-Y] = top`.
    // For edge `e = (-X)` going `(1,1,1)->(-1,1,1)` (`dir = (-1,0,0)`):
    //   `top` is on `(-Y)` side = LEFT of `(-1,0,0)` when looking from `+Z`!
    //   `back` (+Y) is `f_before[-X]` = RIGHT of `(-1,0,0)` when looking from `+Z`!
    // And `e_next = (-Y)` going `(1,1,1)->(1,-1,1)` has `f_before[-Y] = top`.
    // So between `e` and `e.next` lies `e.fnext == e.next.fprev == top`!
    // In Blender's `offset_meet(e1, e2)`: `dir1 = v - p1 = (+1,0,0)`, `dir2 = p2 - v = (0,-1,0)`.
    //   `norm_v = dir2 x dir1 = (0,0,+1) == +Z` (matches `top->no`!).
    //   `norm_perp1 = dir1 x norm_v = (0,-1,0)` (points INTO `top`!).
    //   `norm_perp2 = dir2 x norm_v = (-1,0,0)` (points INTO `top`!).
    //   Exact match with `bmesh_bevel.cc:1973-2001`!
    (ordered, is_closed)
}

fn tri_corner_test(bv: &BevVert, verts: &[Vec3], face_normals: &[Vec3]) -> bool {
    if bv.edges.len() != 3 || bv.selcount != 3 || !bv.is_closed_fan {
        return false;
    }
    let off0 = bv.edges[0].offset_l;
    let mut tot = 0.0;
    for e in &bv.edges {
        let ang = edge_face_angle(e, face_normals);
        if ang <= std::f64::consts::FRAC_PI_4 || ang >= 3.0 * std::f64::consts::FRAC_PI_4 {
            return false;
        }
        if (e.offset_l - off0).abs() > BEVEL_EPS {
            return false;
        }
        tot += ang;
    }
    let _ = verts;
    (tot - 1.5 * std::f64::consts::PI).abs() <= std::f64::consts::FRAC_PI_4
}

fn angle_v3(a: Vec3, b: Vec3) -> f64 {
    let la = a.length();
    let lb = b.length();
    if la <= 1e-15 || lb <= 1e-15 {
        return 0.0;
    }
    (a.dot(b) / (la * lb)).clamp(-1.0, 1.0).acos()
}

fn angle_v3v3v3(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    angle_v3(a - b, c - b)
}

/// Core pure-Rust bevel operator matching Blender 5.2.2 LTS `bmesh.ops.bevel`.
pub fn bevel_mesh(
    mesh: &Mesh,
    edge_keys: &[[u32; 2]],
    vert_indices: &[u32],
    params: BevelParams,
) -> Result<Mesh, String> {
    bevel_mesh_with_edge_data(mesh,edge_keys,vert_indices,params,BevelEdgeDataOptions::default())
}

/// Bevel while retaining EDGE-domain uv_seam/sharp_edge and optionally
/// extending their flags through intervening bevel profiles (closed fans).
pub fn bevel_mesh_with_edge_data(
    mesh: &Mesh, edge_keys:&[[u32;2]], vert_indices:&[u32],
    params:BevelParams, edge_options:BevelEdgeDataOptions,
)->Result<Mesh,String>{
    let mut edge_data=edge_data::EdgeData::from_mesh(mesh,edge_options)?;
    if !params.offset.is_finite() || !params.profile.is_finite() {
        return Err("non-finite bevel parameters".into());
    }
    if params.offset <= 0.0 || mesh.faces.is_empty() || mesh.vertices.is_empty() {
        return Ok(mesh.clone());
    }
    let seg = params.segments.max(1);
    let profile = params.profile.clamp(0.0, 1.0);
    let super_r = super_r_from_profile(profile);
    let spacing = build_profile_spacing(seg, profile, super_r);

    let verts: Vec<Vec3> = mesh.vertices.iter().copied().map(Vec3::from_array).collect();
    let mut work = mesh.clone();
    work.recompute_normals();
    let face_normals: Vec<Vec3> = work.face_normals.iter().copied().map(Vec3::from_array).collect();

    // Build edge -> incident faces map
    let mut edge_faces: BTreeMap<[u32; 2], Vec<usize>> = BTreeMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let n = f.vertices.len();
        for i in 0..n {
            let key = canon_edge(f.vertices[i], f.vertices[(i + 1) % n]);
            edge_faces.entry(key).or_default().push(fi);
        }
    }

    let mut bev_edges: BTreeSet<[u32; 2]> = BTreeSet::new();
    let mut touched_verts: BTreeSet<u32> = BTreeSet::new();
    match params.affect {
        BevelAffect::Edges => {
            for &[a, b] in edge_keys {
                let key = canon_edge(a, b);
                if edge_faces.get(&key).is_some_and(|fs| fs.len() == 2) {
                    bev_edges.insert(key);
                    touched_verts.insert(key[0]);
                    touched_verts.insert(key[1]);
                }
            }
        }
        BevelAffect::Vertices => {
            for &vi in vert_indices {
                if (vi as usize) < verts.len() {
                    touched_verts.insert(vi);
                }
            }
        }
    }
    if touched_verts.is_empty() {
        return Ok(mesh.clone());
    }

    // Build BevVerts
    let mut bev_verts: Vec<BevVert> = Vec::new();
    let mut bv_map: BTreeMap<u32, usize> = BTreeMap::new();
    for &vi in &touched_verts {
        let (edges, is_closed_fan) = build_ordered_edge_fan(vi, mesh, &edge_faces, &bev_edges);
        if edges.len() <= 1 {
            continue;
        }
        let selcount = edges.iter().filter(|e| e.is_bev).count();
        if params.affect == BevelAffect::Edges && selcount == 0 {
            continue;
        }
        let idx = bev_verts.len();
        bv_map.insert(vi, idx);
        bev_verts.push(BevVert {
            v: vi,
            co: verts[vi as usize],
            edges,
            selcount,
            offset: params.offset,
            bound: Vec::new(),
            mesh_kind: MeshKind::None,
            vmesh: None,
            is_closed_fan,
        });
    }
    if bev_verts.is_empty() {
        return Ok(mesh.clone());
    }

    // Compute per-edge spec offsets matching `bmesh_bevel.cc:6984-7086`
    for bv in &mut bev_verts {
        let vert_axis = if params.affect == BevelAffect::Vertices
            && matches!(params.offset_type, BevelOffsetType::Width | BevelOffsetType::Depth)
        {
            bv.edges.iter().fold(Vec3::ZERO, |acc, e| {
                acc + (bv.co - verts[e.other_v as usize]).try_normalize().unwrap_or(Vec3::ZERO)
            })
        } else {
            Vec3::ZERO
        };
        let ne = bv.edges.len();
        for i in 0..ne {
            let e_len = bv.co.distance(verts[bv.edges[i].other_v as usize]);
            let prev_len = bv.co.distance(verts[bv.edges[(i + ne - 1) % ne].other_v as usize]);
            let next_len = bv.co.distance(verts[bv.edges[(i + 1) % ne].other_v as usize]);
            let ang_f = edge_face_angle(&bv.edges[i], &face_normals);
            let e = &mut bv.edges[i];
            if e.is_bev {
                let (ol, or) = match params.offset_type {
                    BevelOffsetType::Offset => (params.offset, params.offset),
                    BevelOffsetType::Width => {
                        let z = (2.0 * (ang_f * 0.5).sin()).abs();
                        let d = if z < BEVEL_EPS { 0.01 * params.offset } else { params.offset / z };
                        (d, d)
                    }
                    BevelOffsetType::Depth => {
                        let z = (ang_f * 0.5).cos().abs();
                        let d = if z < BEVEL_EPS { 0.01 * params.offset } else { params.offset / z };
                        (d, d)
                    }
                    BevelOffsetType::Percent => {
                        (prev_len * params.offset / 100.0, next_len * params.offset / 100.0)
                    }
                    BevelOffsetType::Absolute => (params.offset, params.offset),
                };
                e.offset_l_spec = ol;
                e.offset_r_spec = or;
            } else if params.affect == BevelAffect::Vertices {
                let edge_dir = bv.co - verts[e.other_v as usize];
                let d = match params.offset_type {
                    BevelOffsetType::Offset | BevelOffsetType::Absolute => bv.offset,
                    BevelOffsetType::Width => {
                        let z = (2.0 * angle_v3(vert_axis, edge_dir).sin()).abs();
                        if z < BEVEL_EPS { 0.01 * params.offset } else { params.offset / z }
                    }
                    BevelOffsetType::Depth => {
                        let z = angle_v3(vert_axis, edge_dir).cos().abs();
                        if z < BEVEL_EPS { 0.01 * params.offset } else { params.offset / z }
                    }
                    BevelOffsetType::Percent => e_len * bv.offset / 100.0,
                };
                e.offset_l_spec = d;
                e.offset_r_spec = d;
            } else {
                e.offset_l_spec = 0.0;
                e.offset_r_spec = 0.0;
            }
            e.offset_l = e.offset_l_spec;
            e.offset_r = e.offset_r_spec;
        }
    }

    // Clamp overlap (`geometry_collide_offset` simplified cleanly per edge face loop + vertex edge span)
    if params.clamp_overlap {
        let mut scale = 1.0f64;
        if params.affect == BevelAffect::Vertices {
            for bv in &bev_verts {
                for e in &bv.edges {
                    let elen = bv.co.distance(verts[e.other_v as usize]);
                    let other_off = bv_map
                        .get(&e.other_v)
                        .and_then(|&oi| bev_verts[oi].edges.iter().find(|oe| oe.edge_key == e.edge_key))
                        .map_or(0.0, |oe| oe.offset_l_spec);
                    let need = e.offset_l_spec + other_off;
                    if need > elen && need > BEVEL_EPS {
                        scale = scale.min(elen / need);
                    }
                }
            }
        } else {
            for bv in &bev_verts {
                let ne = bv.edges.len();
                for i in 0..ne {
                    let eb = &bv.edges[i];
                    if !eb.is_bev {
                        continue;
                    }
                    let vb = bv.co;
                    let vc = verts[eb.other_v as usize];
                    let blen = vb.distance(vc);
                    if blen <= BEVEL_EPS {
                        continue;
                    }
                    if matches!(params.offset_type, BevelOffsetType::Percent | BevelOffsetType::Absolute) {
                        let ea = &bv.edges[(i + 1) % ne];
                        let other_prev_bev = bv_map.get(&eb.other_v).is_some_and(|&oi| {
                            let obv = &bev_verts[oi];
                            if let Some(pos) = obv.edges.iter().position(|oe| oe.edge_key == eb.edge_key) {
                                obv.edges[(pos + obv.edges.len() - 1) % obv.edges.len()].is_bev
                            } else {
                                false
                            }
                        });
                        if ea.is_bev && other_prev_bev {
                            let max_off = if params.offset_type == BevelOffsetType::Percent {
                                50.0
                            } else {
                                blen * 0.5
                            };
                            if params.offset > max_off {
                                scale = scale.min(max_off / params.offset);
                            }
                        }
                        continue;
                    }
                    let ea = &bv.edges[(i + 1) % ne];
                    let va = verts[ea.other_v as usize];
                    let kb = eb.offset_l_spec;
                    let ka = ea.offset_r_spec;
                    let (kc, vd) = if let Some(&oi) = bv_map.get(&eb.other_v) {
                        let obv = &bev_verts[oi];
                        if let Some(pos) = obv.edges.iter().position(|oe| oe.edge_key == eb.edge_key) {
                            let ec = &obv.edges[(pos + obv.edges.len() - 1) % obv.edges.len()];
                            (ec.offset_l_spec, verts[ec.other_v as usize])
                        } else {
                            continue;
                        }
                    } else if let Some(fnx) = eb.fnext {
                        let fv = &mesh.faces[fnx].vertices;
                        let n = fv.len();
                        let Some(pc) = fv.iter().position(|&x| x == eb.other_v) else { continue };
                        let cand1 = fv[(pc + 1) % n];
                        let cand2 = fv[(pc + n - 1) % n];
                        let d_v = if cand1 == bv.v { cand2 } else { cand1 };
                        (0.0, verts[d_v as usize])
                    } else {
                        continue;
                    };
                    let th1 = angle_v3v3v3(va, vb, vc);
                    let th2 = angle_v3v3v3(vb, vc, vd);
                    let proj = (ka + th1.cos() * kb) / th1.sin().max(1e-6)
                        + (kc + th2.cos() * kb) / th2.sin().max(1e-6);
                    if proj > blen && proj > BEVEL_EPS {
                        scale = scale.min(blen / proj);
                    }
                }
            }
        }
        if scale < 1.0 {
            for bv in &mut bev_verts {
                bv.offset *= scale;
                for e in &mut bv.edges {
                    e.offset_l = e.offset_l_spec * scale;
                    e.offset_r = e.offset_r_spec * scale;
                }
            }
        }
    }

    // Build boundaries for every BevVert
    for bv in &mut bev_verts {
        let ne = bv.edges.len();
        if params.affect == BevelAffect::Vertices {
            for i in 0..ne {
                let other_co = verts[bv.edges[i].other_v as usize];
                let co = slide_dist(bv.co, other_co, bv.edges[i].offset_l);
                let bi = bv.bound.len();
                bv.bound.push(BoundVert {
                    co,
                    bm_v: None,
                    ebev_idx: None,
                    profile: Profile::default(),
                });
                bv.edges[i].leftv = Some(bi);
                bv.edges[i].rightv = Some(bi);
            }
            bv.mesh_kind = if bv.bound.len() == 2 {
                MeshKind::None
            } else if seg == 1 {
                MeshKind::Poly
            } else {
                MeshKind::Adj
            };
        } else if bv.selcount == 1 {
            // Terminal edge (`build_boundary_terminal_edge`)
            let efirst = bv.edges.iter().position(|e| e.is_bev).unwrap();
            if ne == 2 {
                let e = &bv.edges[efirst];
                let other_co = verts[e.other_v as usize];
                let no_l = e.fprev.or(e.fnext).map(|fi| face_normals[fi]);
                let no_r = e.fnext.or(e.fprev).map(|fi| face_normals[fi]);
                let co_l = offset_in_plane(bv.co, other_co, no_l, true, e.offset_l);
                let co_r = offset_in_plane(bv.co, other_co, no_r, false, e.offset_r);
                let en = (efirst + 1) % 2;
                let co_e = slide_dist(bv.co, verts[bv.edges[en].other_v as usize], e.offset_l);
                bv.bound.push(BoundVert {
                    co: co_l, bm_v: None, ebev_idx: Some(efirst), profile: Profile::default(),
                });
                bv.bound.push(BoundVert {
                    co: co_r, bm_v: None, ebev_idx: None, profile: Profile::default(),
                });
                bv.bound.push(BoundVert {
                    co: co_e, bm_v: None, ebev_idx: None, profile: Profile::default(),
                });
                bv.edges[efirst].leftv = Some(0);
                bv.edges[efirst].rightv = Some(1);
                bv.edges[en].leftv = Some(2);
                bv.edges[en].rightv = Some(2);
                bv.mesh_kind = MeshKind::Poly;
            } else {
                let e_prev = (efirst + ne - 1) % ne;
                let leg_slide = matches!(params.offset_type, BevelOffsetType::Percent | BevelOffsetType::Absolute);
                let co0 = if leg_slide {
                    slide_dist(bv.co, verts[bv.edges[e_prev].other_v as usize], bv.edges[efirst].offset_l)
                } else {
                    let f_no = bv.edges[efirst].fprev.map(|fi| face_normals[fi]);
                    offset_meet(bv.co, &bv.edges[e_prev], &bv.edges[efirst], &verts, f_no, params.offset_type, &face_normals)
                };
                bv.bound.push(BoundVert {
                    co: co0, bm_v: None, ebev_idx: Some(efirst), profile: Profile::default(),
                });
                bv.edges[efirst].leftv = Some(0);
                bv.edges[e_prev].leftv = Some(0);
                bv.edges[e_prev].rightv = Some(0);

                let e_nxt = (efirst + 1) % ne;
                let co1 = if leg_slide {
                    slide_dist(bv.co, verts[bv.edges[e_nxt].other_v as usize], bv.edges[efirst].offset_r)
                } else {
                    let f_no = bv.edges[e_nxt].fprev.map(|fi| face_normals[fi]);
                    offset_meet(bv.co, &bv.edges[efirst], &bv.edges[e_nxt], &verts, f_no, params.offset_type, &face_normals)
                };
                bv.bound.push(BoundVert {
                    co: co1, bm_v: None, ebev_idx: None, profile: Profile::default(),
                });
                bv.edges[efirst].rightv = Some(1);
                bv.edges[e_nxt].leftv = Some(1);
                bv.edges[e_nxt].rightv = Some(1);

                let d = bv.edges[efirst].offset_l_spec * if profile < 0.25 { std::f64::consts::SQRT_2 } else { 1.0 };
                let mut cur = (e_nxt + 1) % ne;
                while (cur + 1) % ne != efirst {
                    let co = slide_dist(bv.co, verts[bv.edges[cur].other_v as usize], d);
                    let bi = bv.bound.len();
                    bv.bound.push(BoundVert {
                        co, bm_v: None, ebev_idx: None, profile: Profile::default(),
                    });
                    bv.edges[cur].leftv = Some(bi);
                    bv.edges[cur].rightv = Some(bi);
                    cur = (cur + 1) % ne;
                }
                bv.mesh_kind = if bv.bound.len() == 2 && ne == 3 {
                    MeshKind::None
                } else if bv.bound.len() == 3 {
                    MeshKind::TriFan
                } else {
                    MeshKind::Poly
                };
                if seg == 1 && bv.mesh_kind == MeshKind::TriFan {
                    bv.mesh_kind = MeshKind::Poly;
                }
            }
        } else {
            // 2+ beveled edges at vertex
            let efirst = bv.edges.iter().position(|e| e.is_bev).unwrap();
            let mut cur = efirst;
            loop {
                let mut e2 = (cur + 1) % ne;
                while !bv.edges[e2].is_bev {
                    e2 = (e2 + 1) % ne;
                }
                let f_no = if (cur + 1) % ne == e2 {
                    bv.edges[cur].fnext.map(|fi| face_normals[fi])
                } else {
                    None
                };
                let co = if !bv.is_closed_fan && e2 < cur {
                    // Across open boundary gap: offset e in its fnext plane (or vice versa)
                    let no = bv.edges[cur].fnext.or(bv.edges[cur].fprev).map(|fi| face_normals[fi]);
                    offset_in_plane(bv.co, verts[bv.edges[cur].other_v as usize], no, false, bv.edges[cur].offset_r)
                } else {
                    let slide=if bv.is_closed_fan && (cur+2)%ne==e2 && ne>2 {
                        offset_between_single_edge(bv,&bv.edges[cur],&bv.edges[e2],&bv.edges[(cur+1)%ne],
                                                   &verts,Vec3::from_array(work.vertex_normals[bv.v as usize]),params.offset_type)
                    }else{None};
                    slide.unwrap_or_else(||offset_meet(bv.co, &bv.edges[cur], &bv.edges[e2], &verts, f_no, params.offset_type, &face_normals))
                };
                let bi = bv.bound.len();
                let is_open_gap = !bv.is_closed_fan && e2 < cur;
                bv.bound.push(BoundVert {
                    co,
                    bm_v: None,
                    ebev_idx: if is_open_gap { None } else { Some(e2) },
                    profile: Profile::default(),
                });
                bv.edges[cur].rightv = Some(bi);
                bv.edges[e2].leftv = Some(bi);
                let mut mid = (cur + 1) % ne;
                while mid != e2 {
                    bv.edges[mid].leftv = Some(bi);
                    bv.edges[mid].rightv = Some(bi);
                    mid = (mid + 1) % ne;
                }
                cur = e2;
                if cur == efirst {
                    break;
                }
            }
            if !bv.is_closed_fan && bv.bound.len() >= 2 {
                // Open boundary sheet with 2+ beveled edges: also add left corner of efirst
                let e = &bv.edges[efirst];
                if e.fprev.is_none() {
                    let no = e.fnext.map(|fi| face_normals[fi]);
                    let co_l = offset_in_plane(bv.co, verts[e.other_v as usize], no, true, e.offset_l);
                    let last = bv.bound.len() - 1;
                    bv.bound[last].co = co_l;
                }
            }
            bv.mesh_kind = if bv.selcount == 2 && bv.bound.len() == 2 {
                MeshKind::None
            } else if seg == 1 {
                MeshKind::Poly
            } else {
                MeshKind::Adj
            };
        }
    }

    // Build output vertices & faces
    let mut out_verts: Vec<[f64; 3]> = Vec::new();
    let mut out_faces: Vec<Face> = Vec::new();
    let add_v = |ov: &mut Vec<[f64; 3]>, p: Vec3| -> u32 {
        let id = ov.len() as u32;
        ov.push(p.to_array());
        id
    };

    // Build VMesh & profiles for each BevVert
    for bv in &mut bev_verts {
        let n_bnd = bv.bound.len();
        if n_bnd == 0 {
            continue;
        }
        // Compute parameters first. A two-edge weld shares a miter plane:
        // move_weld_profile_planes before sampling either profile.
        for bi in 0..n_bnd {
            bv.bound[bi].profile = make_profile(&params, super_r, bv, bi, &verts);
        }
        let weld=params.affect==BevelAffect::Edges && bv.selcount==2 && n_bnd==2;
        if weld && bv.bound.iter().all(|b|b.profile.proj_dir.length_sq()>BEVEL_EPS_SQ){
            let d1=bv.co-bv.bound[0].co;let d2=bv.co-bv.bound[1].co;
            if let Some(no)=d1.cross(d2).try_normalize(){
                for (i,d) in [d1,d2].into_iter().enumerate(){
                    let pro=&mut bv.bound[i].profile;
                    let old=d.cross(pro.proj_dir).try_normalize().unwrap_or(Vec3::ZERO);
                    if (no.dot(old).abs()-1.).abs()>BEVEL_EPS {pro.plane_no=no;}
                }
            }
        }
        for b in &mut bv.bound {calculate_profile(&spacing,&mut b.profile);}
        let mut vm = VMeshData::new(n_bnd, seg);
        for bi in 0..n_bnd {
            let vid = add_v(&mut out_verts, bv.bound[bi].co);
            bv.bound[bi].bm_v = Some(vid);
            vm.set_co(bi, 0, 0, bv.bound[bi].co);
            vm.set_v(bi, 0, 0, vid);
        }
        for bi in 0..n_bnd {
            let nxt = (bi + 1) % n_bnd;
            vm.set_co(bi, 0, seg, bv.bound[nxt].co);
            if let Some(vid) = bv.bound[nxt].bm_v {
                vm.set_v(bi, 0, seg, vid);
            }
            if bv.mesh_kind != MeshKind::Adj && seg > 1 {
                if weld {
                    continue;
                }
                if !bv.is_closed_fan && params.affect == BevelAffect::Vertices && bi == n_bnd - 1 {
                    continue;
                }
                if bv.bound[bi].ebev_idx.is_some() || params.affect == BevelAffect::Vertices {
                    for k in 1..seg {
                        let co = get_profile_point(&spacing, &bv.bound[bi].profile, k, seg);
                        let vid = add_v(&mut out_verts, co);
                        vm.set_co(bi, 0, k, co);
                        vm.set_v(bi, 0, k, vid);
                    }
                }
            }
        }
        if weld && seg > 1 {
            for k in 1..seg {
                let p0 = get_profile_point(&spacing, &bv.bound[0].profile, k, seg);
                let p1 = get_profile_point(&spacing, &bv.bound[1].profile, seg - k, seg);
                let co = (p0 + p1) * 0.5;
                let vid = add_v(&mut out_verts, co);
                vm.set_co(0, 0, k, co);
                vm.set_v(0, 0, k, vid);
                vm.set_co(1, 0, seg - k, co);
                vm.set_v(1, 0, seg - k, vid);
            }
        }

        match bv.mesh_kind {
            MeshKind::None => {
                // 2-edge open corner vertex bevel: nothing extra to fill (original face picks up profile!)
            }
            MeshKind::Poly => {
                let mut fverts = Vec::new();
                for bi in 0..n_bnd {
                    fverts.push(vm.get_v(bi, 0, 0).unwrap());
                    if seg > 1 && (bv.bound[bi].ebev_idx.is_some() || params.affect == BevelAffect::Vertices) {
                        for k in 1..seg {
                            if let Some(vid) = vm.get_v(bi, 0, k) {
                                fverts.push(vid);
                            }
                        }
                    }
                }
                if fverts.len() >= 3 {
                    // Orient polygon outward using vertex's average incident face normal
                    let avg_n = bv.edges.iter().filter_map(|e| e.fnext).fold(Vec3::ZERO, |a, fi| a + face_normals[fi]);
                    if poly_normal(&out_verts, &fverts).dot(avg_n) < 0.0 {
                        fverts.reverse();
                    }
                    out_faces.push(Face { vertices: fverts, material_index: 0, smooth: false });
                }
            }
            MeshKind::TriFan => {
                // Terminal edge with 3 boundary verts & seg > 1: fan from non-bevel vertex (index 2)
                let tip = vm.get_v(2, 0, 0).unwrap();
                for k in 0..seg {
                    let a = vm.get_v(0, 0, k).unwrap();
                    let b = vm.get_v(0, 0, k + 1).unwrap();
                    let mut tri = vec![a, b, tip];
                    let avg_n = bv.edges.iter().filter_map(|e| e.fnext).fold(Vec3::ZERO, |acc, fi| acc + face_normals[fi]);
                    if poly_normal(&out_verts, &tri).dot(avg_n) < 0.0 {
                        tri.reverse();
                    }
                    out_faces.push(Face { vertices: tri, material_index: 0, smooth: true });
                }
            }
            MeshKind::Adj => {
                let profiles: Vec<Profile> = bv.bound.iter().map(|b| b.profile.clone()).collect();
                let vm1 = if params.affect == BevelAffect::Edges && tri_corner_test(bv, &verts, &face_normals) {
                    let mat = make_unit_cube_map(bv.bound[0].co, bv.bound[1].co, bv.bound[2].co, bv.co);
                    let mut cvm = make_cube_corner_adj_vmesh(&spacing, super_r);
                    let ns2 = seg / 2;
                    for i in 0..3 {
                        for j in 0..=ns2 {
                            for k in 0..=seg {
                                let c = cvm.get_co(i, j, k);
                                cvm.set_co(i, j, k, mul_map(&mat, c));
                            }
                        }
                    }
                    cvm
                } else {
                    let mut vm0 = VMeshData::new(n_bnd, 2);
                    let mut bcent = Vec3::ZERO;
                    for i in 0..n_bnd {
                        vm0.set_co(i, 0, 0, bv.bound[i].co);
                        vm0.set_co(i, 0, 1, get_profile_point(&spacing, &profiles[i], 1, 2));
                        bcent = bcent + bv.bound[i].co;
                    }
                    bcent = bcent / (n_bnd as f64);
                    let cdir = bv.co - bcent;
                    let cpos = if cdir.length_sq() > BEVEL_EPS_SQ {
                        bcent + cdir * spacing.fullness
                    } else {
                        bcent
                    };
                    vm0.set_co(0, 1, 1, cpos);
                    vm0.copy_equiv_verts();
                    // Exact `do { cubic_subdiv } while (seg < nseg)` (`bmesh_bevel.cc:5138-5140`).
                    let mut sub = vm0;
                    loop {
                        sub = cubic_subdiv(&spacing, &profiles, &mut sub);
                        if sub.seg >= seg {
                            break;
                        }
                    }
                    if sub.seg != seg {
                        sub = interp_vmesh(&spacing, &profiles, &sub, seg);
                    }
                    sub
                };
                let ns2 = seg / 2;
                let odd = seg % 2;
                for i in 0..n_bnd {
                    for j in 0..=ns2 {
                        for k in 0..=seg {
                            if j == 0 && (k == 0 || k == seg) {
                                continue;
                            }
                            if !vm.is_canon(i, j, k) {
                                continue;
                            }
                            let co = vm1.get_co(i, j, k);
                            let vid = add_v(&mut out_verts, co);
                            vm.set_co(i, j, k, co);
                            vm.set_v(i, j, k, vid);
                        }
                    }
                }
                vm.copy_equiv_verts();
                let avg_n = bv.edges.iter().filter_map(|e| e.fnext).fold(Vec3::ZERO, |acc, fi| acc + face_normals[fi]);
                for i in 0..n_bnd {
                    for j in 0..ns2 {
                        for k in 0..(seg / 2 + odd) {
                            let mut q = vec![
                                vm.get_v(i, j, k).unwrap(),
                                vm.get_v(i, j, k + 1).unwrap(),
                                vm.get_v(i, j + 1, k + 1).unwrap(),
                                vm.get_v(i, j + 1, k).unwrap(),
                            ];
                            if poly_normal(&out_verts, &q).dot(avg_n) < 0.0 {
                                q.reverse();
                            }
                            out_faces.push(Face { vertices: q, material_index: 0, smooth: true });
                        }
                    }
                }
                if odd == 1 {
                    let mut center_poly: Vec<u32> = (0..n_bnd).map(|i| vm.get_v(i, ns2, ns2).unwrap()).collect();
                    if poly_normal(&out_verts, &center_poly).dot(avg_n) < 0.0 {
                        center_poly.reverse();
                    }
                    out_faces.push(Face { vertices: center_poly, material_index: 0, smooth: true });
                }
            }
        }
        bv.vmesh = Some(vm);
        edge_data.extend(bv,seg);
    }

    // Helper: lookup output vertex IDs for an original untouched vertex
    let mut untouched_map: BTreeMap<u32, u32> = BTreeMap::new();
    let mut get_untouched = |vi: u32, ov: &mut Vec<[f64; 3]>| -> u32 {
        *untouched_map.entry(vi).or_insert_with(|| add_v(ov, verts[vi as usize]))
    };

    // Rebuild original faces
    for (fi, f) in mesh.faces.iter().enumerate() {
        let mut new_fv: Vec<u32> = Vec::with_capacity(f.vertices.len() * 2);
        let n = f.vertices.len();
        for i in 0..n {
            let mut corner_fv=Vec::new();
            let v_cur = f.vertices[i];
            let v_prev = f.vertices[(i + n - 1) % n];
            let v_next = f.vertices[(i + 1) % n];
            if let Some(&bvi) = bv_map.get(&v_cur) {
                let bv = &bev_verts[bvi];
                let vm = bv.vmesh.as_ref().unwrap();
                // In face `fi`: edge `v_cur -> v_prev` enters via `fprev == fi`, `v_cur -> v_next` leaves via `fnext == fi`.
                let e_in = bv.edges.iter().position(|e| e.other_v == v_prev).unwrap();
                let e_out = bv.edges.iter().position(|e| e.other_v == v_next).unwrap();
                let bi_in = bv.edges[e_in].leftv.unwrap();
                let bi_out = bv.edges[e_out].rightv.unwrap();
                if bi_in == bi_out {
                    if let Some(vid) = bv.bound[bi_in].bm_v {
                        push_dedup(&mut corner_fv, vid);
                    }
                } else {
                    // Emit full profile arc between `bi_in` and `bi_out` when `seg > 1`
                    // (handles 2-boundvert welds, open sheet corners, and vertex bevels).
                    let n_bnd = bv.bound.len();
                    let forward = (bi_in + 1) % n_bnd == bi_out && vm.get_v(bi_in, 0, 1).is_some();
                    let backward = (bi_out + 1) % n_bnd == bi_in && vm.get_v(bi_out, 0, 1).is_some();
                    if seg > 1 && forward {
                        for k in 0..=seg {
                            if let Some(vid) = vm.get_v(bi_in, 0, k) {
                                push_dedup(&mut corner_fv, vid);
                            }
                        }
                    } else if seg > 1 && backward {
                        for k in (0..=seg).rev() {
                            if let Some(vid) = vm.get_v(bi_out, 0, k) {
                                push_dedup(&mut corner_fv, vid);
                            }
                        }
                    } else {
                        if let Some(vid) = bv.bound[bi_in].bm_v {
                            push_dedup(&mut corner_fv, vid);
                        }
                        if let Some(vid) = bv.bound[bi_out].bm_v {
                            push_dedup(&mut corner_fv, vid);
                        }
                    }
                }
            } else {
                let vid = get_untouched(v_cur, &mut out_verts);
                push_dedup(&mut corner_fv, vid);
            }
            // New transverse corner edges inherit a mark iff both old face
            // edges were marked (rebuild_existing_polygons continuity rule).
            for p in corner_fv.windows(2){
                edge_data.copy_continuous(canon_edge(v_cur,v_prev),canon_edge(v_cur,v_next),canon_edge(p[0],p[1]));
            }
            for vid in corner_fv {push_dedup(&mut new_fv,vid);}
            let _ = fi;
        }
        if new_fv.len() > 1 && new_fv.first() == new_fv.last() {
            new_fv.pop();
        }
        if new_fv.len() >= 3 {
            out_faces.push(Face {
                vertices: new_fv,
                material_index: f.material_index,
                smooth: f.smooth,
            });
        }
    }

    // Every old face edge has a unique counterpart between the outgoing bound
    // of its first corner and incoming bound of its next corner, even when the
    // selected original edge has become two strip rails.
    let at = |a:u32,b:u32,outgoing:bool| -> Option<u32> {
        if let Some(&bvi)=bv_map.get(&a){
            let bv=&bev_verts[bvi];
            let e=bv.edges.iter().find(|e|e.other_v==b)?;
            let bound=if outgoing {e.rightv?}else{e.leftv?};
            bv.bound.get(bound)?.bm_v
        }else{untouched_map.get(&a).copied()}
    };
    for f in &mesh.faces{
        for j in 0..f.vertices.len(){
            let a=f.vertices[j];let b=f.vertices[(j+1)%f.vertices.len()];
            if let (Some(x),Some(y))=(at(a,b,true),at(b,a,false)){
                if x!=y{edge_data.copy(canon_edge(a,b),canon_edge(x,y));}
            }
        }
    }

    // Build edge strips connecting both ends of every beveled edge
    if params.affect == BevelAffect::Edges {
        for &ek in &bev_edges {
            let [va, vb] = ek;
            let (Some(&bva), Some(&bvb)) = (bv_map.get(&va), bv_map.get(&vb)) else {
                continue;
            };
            let bv0 = &bev_verts[bva];
            let bv1 = &bev_verts[bvb];
            let ei0 = bv0.edges.iter().position(|e| e.edge_key == ek).unwrap();
            let ei1 = bv1.edges.iter().position(|e| e.edge_key == ek).unwrap();
            let vm0 = bv0.vmesh.as_ref().unwrap();
            let vm1 = bv1.vmesh.as_ref().unwrap();

            // At bv0, profile runs from `leftv` (`k=0`) to `rightv` (`k=seg`) along `ebev == ei0`.
            // Find the BoundVert index whose `ebev_idx == Some(ei0)` (or fallback to `leftv` -> `rightv`).
            let (row0, row1) = (
                edge_profile_row(bv0, vm0, ei0, seg),
                edge_profile_row(bv1, vm1, ei1, seg),
            );
            // Reverse row1 because bv0 and bv1 face opposite directions along the shared edge!
            let row1_rev: Vec<u32> = row1.into_iter().rev().collect();
            let adj = &edge_faces[&ek];
            let avg_n = (face_normals[adj[0]] + face_normals[adj[1]]).try_normalize().unwrap_or(Vec3::Z);
            // Determine exact topological winding directly from the rebuilt `fprev`/`fnext` corner edges
            // so even zero-area clamped bevel faces stay strictly orientable (`is_watertight_manifold`).
            let rev_strip = {
                let s0 = row0[0];
                let s1 = row1_rev[0];
                let e0 = row0[seg];
                let e1 = row1_rev[seg];
                let mut found: Option<bool> = None;
                for f in &out_faces {
                    let m = f.vertices.len();
                    for j in 0..m {
                        let a = f.vertices[j];
                        let b = f.vertices[(j + 1) % m];
                        if (a == s0 && b == s1) || (a == e1 && b == e0) {
                            found = Some(true); // strip must go s1->s0 / e0->e1
                            break;
                        } else if (a == s1 && b == s0) || (a == e0 && b == e1) {
                            found = Some(false); // strip must go s0->s1 / e1->e0
                            break;
                        }
                    }
                    if found.is_some() { break; }
                }
                found
            };
            for k in 0..seg {
                let mut q = vec![row0[k], row1_rev[k], row1_rev[k + 1], row0[k + 1]];
                let flip = match rev_strip {
                    Some(r) => r,
                    None => poly_normal(&out_verts, &q).dot(avg_n) < 0.0,
                };
                if flip {
                    q.reverse();
                }
                out_faces.push(Face {
                    vertices: q,
                    material_index: mesh.faces[adj[0]].material_index,
                    smooth: seg > 1,
                });
            }
        }
    }

    let mut out = Mesh::new(format!("{}_Bevel", mesh.name), out_verts, out_faces);
    out.material_slots = mesh.material_slots.clone();
    out.edges = derive_edges_from_faces(&out.faces);
    out.recompute_normals();
    edge_data.finish(&mut out);
    Ok(out)
}

fn edge_profile_row(bv: &BevVert, vm: &VMeshData, ei: usize, seg: usize) -> Vec<u32> {
    let left_bi = bv.edges[ei].leftv.unwrap();
    let right_bi = bv.edges[ei].rightv.unwrap();
    let n_bnd = bv.bound.len();
    // Normally `(left_bi + 1) % n_bnd == right_bi` and `bv.bound[left_bi].ebev_idx == Some(ei)`.
    if (left_bi + 1) % n_bnd == right_bi {
        (0..=seg).map(|k| vm.get_v(left_bi, 0, k).unwrap()).collect()
    } else if (right_bi + 1) % n_bnd == left_bi {
        (0..=seg).rev().map(|k| vm.get_v(right_bi, 0, k).unwrap()).collect()
    } else {
        (0..=seg).map(|k| vm.get_v(left_bi, 0, k).unwrap()).collect()
    }
}

fn push_dedup(v: &mut Vec<u32>, id: u32) {
    if v.last().copied() != Some(id) {
        v.push(id);
    }
}

fn poly_normal(verts: &[[f64; 3]], fv: &[u32]) -> Vec3 {
    let mut acc = Vec3::ZERO;
    let n = fv.len();
    for i in 0..n {
        let a = verts[fv[i] as usize];
        let b = verts[fv[(i + 1) % n] as usize];
        acc.x += (a[1] - b[1]) * (a[2] + b[2]);
        acc.y += (a[2] - b[2]) * (a[0] + b[0]);
        acc.z += (a[0] - b[0]) * (a[1] + b[1]);
    }
    acc
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::TopologyGraph;

    #[test]
    fn bevel_preserves_material_slots() {
        let mut cube = Mesh::create_box("Cube", [2.0; 3]);
        cube.material_slots = vec!["Base".into(), "Detail".into(), "Spare".into()];
        for (i, f) in cube.faces.iter_mut().enumerate() {
            f.material_index = if i % 2 == 0 { 1 } else { 0 };
        }
        let out = bevel_mesh(
            &cube,
            &cube.edges,
            &[],
            BevelParams {
                offset: 0.1,
                segments: 2,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(out.material_slots, cube.material_slots);
        assert_eq!(out.faces.len(), 54);
        assert!(out.faces.iter().any(|f| f.material_index == 1));
        assert!(out
            .faces
            .iter()
            .all(|f| (f.material_index as usize) < out.material_slots.len()));
    }

    #[test]
    fn cube_bevel_chamfer_and_multi_segment_watertight() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let all_edges = derive_edges_from_faces(&cube.faces);
        let c1 = bevel_mesh(&cube, &all_edges, &[], BevelParams {
            offset: 0.2,
            offset_type: BevelOffsetType::Offset,
            segments: 1,
            profile: 0.5,
            affect: BevelAffect::Edges,
            clamp_overlap: true,
        }).unwrap();
        assert_eq!(c1.vertices.len(), 24);
        assert_eq!(c1.faces.len(), 26);
        assert!(TopologyGraph::from_mesh(&c1).is_watertight_manifold());

        let c2 = bevel_mesh(&cube, &all_edges, &[], BevelParams {
            offset: 0.2,
            offset_type: BevelOffsetType::Offset,
            segments: 2,
            profile: 0.5,
            affect: BevelAffect::Edges,
            clamp_overlap: true,
        }).unwrap();
        assert_eq!(c2.vertices.len(), 56);
        assert_eq!(c2.faces.len(), 54);
        assert!(TopologyGraph::from_mesh(&c2).is_watertight_manifold());
    }
}

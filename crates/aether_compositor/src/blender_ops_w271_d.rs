//! Exact Blender 5.2.2 LTS compositor operators — Wave 271 Lot D.
//!
//! Reference upstream sources (`upstream/blender/source/blender/`):
//! - `nodes/composite/nodes/node_composite_blank_image.cc` (`CompositorNodeBlankImage`)
//! - `nodes/composite/nodes/node_composite_color.cc` (`CompositorNodeRGB`)
//! - `nodes/composite/nodes/node_composite_relative_to_pixel.cc` (`CompositorNodeRelativeToPixel`)
//! - `nodes/composite/nodes/node_composite_levels.cc` (`CompositorNodeLevels`)
//! - `compositor/algorithms/intern/parallel_reduction.cc` (sum/ssd/min/max reductions)
//! - `nodes/composite/nodes/node_composite_rgb_curves.cc` (`CompositorNodeCurveRGB`)
//! - `nodes/composite/nodes/node_composite_hue_correct.cc` (`CompositorNodeHueCorrect`)
//! - `blenkernel/intern/colortools.cc` & `blenkernel/intern/curve.cc` (`CurveMapping`)
//! - `nodes/composite/nodes/node_composite_glare.cc` (`CompositorNodeGlare`, all 7 types)
//! - `compositor/cached_resources/intern/fog_glow_kernel.cc` & `blenlib/intern/fftw.cc`
//! - `nodes/composite/nodes/node_composite_directional_blur.cc` (`CompositorNodeDBlur`)
//! - `nodes/composite/nodes/node_composite_displace.cc` (`CompositorNodeDisplace`)
//! - `nodes/composite/nodes/node_composite_corner_pin.cc` (`CompositorNodeCornerPin`)
//! - `nodes/composite/nodes/node_composite_inpaint.cc` (`CompositorNodeInpaint`)
//! - `compositor/algorithms/intern/symmetric_separable_blur_variable_size.cc`

use crate::blender_ops_w266::{hsv_to_rgb, rgb_to_hsv};
use crate::blender_ops_w269::ExtensionMode;
use crate::blender_ops_w271_a::{
    blender_convolve_color, blender_convolve_float, symmetric_separable_weights, BlurType,
};
use crate::blender_ops_w271_c::{run_jfa, sample_image, InterpMode};
use crate::blender_ops_w271_smaa::smaa_float;
use crate::ImageBuffer;

const CM_RESOL: usize = 32;
const CM_TABLE: usize = 256;
const CM_TABLEDIV: f32 = 1.0 / 256.0;
const MAX_GLARE_ITERATIONS: i32 = 5;
const BT709_LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

fn check_image(img: &ImageBuffer) -> Result<(), String> {
    let expected = (img.width as usize)
        .checked_mul(img.height as usize)
        .ok_or("Image dimension overflow")?;
    if expected == 0 || img.pixels.len() != expected {
        return Err("Invalid image buffer dimensions".into());
    }
    Ok(())
}

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp_rgba(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        lerp_f32(a[0], b[0], t),
        lerp_f32(a[1], b[1], t),
        lerp_f32(a[2], b[2], t),
        lerp_f32(a[3], b[3], t),
    ]
}

#[inline]
fn load_ext(img: &ImageBuffer, x: i32, y: i32) -> [f32; 4] {
    let cx = x.clamp(0, img.width as i32 - 1);
    let cy = y.clamp(0, img.height as i32 - 1);
    img.pixels[(cy * img.width as i32 + cx) as usize]
}

#[inline]
fn sample_bilinear_ext(img: &ImageBuffer, u: f32, v: f32) -> [f32; 4] {
    sample_image(img, u, v, InterpMode::Bilinear, ExtensionMode::Extend, ExtensionMode::Extend)
}

#[inline]
fn sample_bilinear_zero(img: &ImageBuffer, u: f32, v: f32) -> [f32; 4] {
    sample_image(img, u, v, InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip)
}

// ---------------------------------------------------------------------------
// 1. CompositorNodeBlankImage & 2. CompositorNodeRGB
// ---------------------------------------------------------------------------

/// `CompositorNodeBlankImage` (`node_composite_blank_image.cc`).
pub fn blender_blank_image(width: u32, height: u32, color: [f32; 4]) -> Result<ImageBuffer, String> {
    let w = width.max(1);
    let h = height.max(1);
    let n = (w as usize).checked_mul(h as usize).ok_or("BlankImage dimension overflow")?;
    if n > 16_777_216 {
        return Err("BlankImage budget exceeded".into());
    }
    Ok(ImageBuffer { width: w, height: h, pixels: vec![color; n] })
}

/// `CompositorNodeRGB` (`node_composite_color.cc`).
/// In standalone image form, produces a solid buffer filled with `color`.
pub fn blender_rgb(width: u32, height: u32, color: [f32; 4]) -> Result<ImageBuffer, String> {
    blender_blank_image(width, height, color)
}

// ---------------------------------------------------------------------------
// 3. CompositorNodeRelativeToPixel
// ---------------------------------------------------------------------------

/// Reference dimension enum matching `node_composite_relative_to_pixel.cc:372-398`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelativeRefDim {
    PerDimension,
    X,
    Y,
    Greater,
    Smaller,
    Diagonal,
}

/// Computes `reference_size` matching `RelativeToPixelOperation::compute_reference_size`.
pub fn relative_reference_size(img_w: u32, img_h: u32, ref_dim: RelativeRefDim) -> [f32; 2] {
    let sx = img_w as f32;
    let sy = img_h as f32;
    match ref_dim {
        RelativeRefDim::PerDimension => [sx, sy],
        RelativeRefDim::X => [sx, sx],
        RelativeRefDim::Y => [sy, sy],
        RelativeRefDim::Greater => {
            let m = sx.max(sy);
            [m, m]
        }
        RelativeRefDim::Smaller => {
            let m = sx.min(sy);
            [m, m]
        }
        RelativeRefDim::Diagonal => {
            let d = (sx * sx + sy * sy).sqrt();
            [d, d]
        }
    }
}

/// `CompositorNodeRelativeToPixel` (Float mode, non-`PerDimension`).
pub fn blender_relative_to_pixel_float(
    values: &[f32],
    img_w: u32,
    img_h: u32,
    ref_dim: RelativeRefDim,
) -> Vec<f32> {
    let rs = relative_reference_size(img_w, img_h, ref_dim)[0];
    values.iter().map(|&v| v * rs).collect()
}

/// `CompositorNodeRelativeToPixel` (Float mode with `PerDimension`, outputs 2D vector).
pub fn blender_relative_to_pixel_float_per_dim(
    values: &[f32],
    img_w: u32,
    img_h: u32,
) -> Vec<[f32; 2]> {
    let rs = relative_reference_size(img_w, img_h, RelativeRefDim::PerDimension);
    values.iter().map(|&v| [v * rs[0], v * rs[1]]).collect()
}

/// `CompositorNodeRelativeToPixel` (Vector mode).
pub fn blender_relative_to_pixel_vector(
    values: &[[f32; 2]],
    img_w: u32,
    img_h: u32,
    ref_dim: RelativeRefDim,
) -> Vec<[f32; 2]> {
    let rs = relative_reference_size(img_w, img_h, ref_dim);
    values.iter().map(|&v| [v[0] * rs[0], v[1] * rs[1]]).collect()
}

// ---------------------------------------------------------------------------
// 4. CompositorNodeLevels
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelsChannel {
    CombinedRgb,
    Red,
    Green,
    Blue,
    LuminanceBt709,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LevelsStats {
    pub mean: f32,
    pub std_dev: f32,
    pub min: f32,
    pub max: f32,
}

/// `CompositorNodeLevels` (`node_composite_levels.cc:53-157`, `parallel_reduction.cc:133-507`).
/// Note: Blender applies channel/luminance dot product *after* per-channel color min/max reductions.
pub fn blender_levels(img: &ImageBuffer, channel: LevelsChannel) -> Result<LevelsStats, String> {
    check_image(img)?;
    let count = img.pixels.len() as f64;
    let mut sum = [0.0f64; 4];
    let mut min_c = [f32::MAX; 4];
    let mut max_c = [f32::MIN; 4];
    for p in &img.pixels {
        for c in 0..4 {
            sum[c] += p[c] as f64;
            min_c[c] = min_c[c].min(p[c]);
            max_c[c] = max_c[c].max(p[c]);
        }
    }
    let count_f = img.pixels.len() as f32;
    let mean_c = [
        sum[0] as f32 / count_f,
        sum[1] as f32 / count_f,
        sum[2] as f32 / count_f,
        sum[3] as f32 / count_f,
    ];
    let mut ssd = [0.0f64; 4];
    for p in &img.pixels {
        for c in 0..4 {
            let d = p[c] - mean_c[c];
            ssd[c] += (d * d) as f64;
        }
    }
    let std_c = [
        (ssd[0] as f32 / count as f32).sqrt(),
        (ssd[1] as f32 / count as f32).sqrt(),
        (ssd[2] as f32 / count as f32).sqrt(),
        (ssd[3] as f32 / count as f32).sqrt(),
    ];
    let project = |v: [f32; 4]| -> f32 {
        match channel {
            LevelsChannel::Red => v[0],
            LevelsChannel::Green => v[1],
            LevelsChannel::Blue => v[2],
            LevelsChannel::CombinedRgb | LevelsChannel::LuminanceBt709 => {
                v[0] * BT709_LUMA[0] + v[1] * BT709_LUMA[1] + v[2] * BT709_LUMA[2]
            }
        }
    };
    Ok(LevelsStats {
        mean: project(mean_c),
        std_dev: project(std_c),
        min: project(min_c),
        max: project(max_c),
    })
}

// ---------------------------------------------------------------------------
// CurveMapping (`colortools.cc` & `curve.cc`) for CurveRGB & HueCorrect
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveHandleType {
    Auto,
    Vector,
    AutoAnim,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurvePoint {
    pub x: f32,
    pub y: f32,
    pub handle: CurveHandleType,
}

impl CurvePoint {
    pub const fn auto(x: f32, y: f32) -> Self {
        Self { x, y, handle: CurveHandleType::Auto }
    }
    pub const fn vector(x: f32, y: f32) -> Self {
        Self { x, y, handle: CurveHandleType::Vector }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveTone {
    Standard,
    FilmLike,
}

#[derive(Clone, Copy)]
struct BezTriple {
    vec: [[f32; 2]; 3],
    h1: CurveHandleType,
    h2: CurveHandleType,
}

impl BezTriple {
    fn zero() -> Self {
        Self { vec: [[0.0; 2]; 3], h1: CurveHandleType::Auto, h2: CurveHandleType::Auto }
    }
}

fn calchandle_curvemap(bezt: &mut BezTriple, prev: Option<BezTriple>, next: Option<BezTriple>) {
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
    if len_a == 0.0 {
        len_a = 1.0;
    }
    if len_b == 0.0 {
        len_b = 1.0;
    }
    let is_auto = |h: CurveHandleType| matches!(h, CurveHandleType::Auto | CurveHandleType::AutoAnim);
    if is_auto(bezt.h1) || is_auto(bezt.h2) {
        let tvec = [dvec_b[0] / len_b + dvec_a[0] / len_a, dvec_b[1] / len_b + dvec_a[1] / len_a];
        let len = (tvec[0] * tvec[0] + tvec[1] * tvec[1]).sqrt() * 2.5614;
        if len != 0.0 {
            if is_auto(bezt.h1) {
                len_a /= len;
                bezt.vec[0] = [p2[0] - tvec[0] * len_a, p2[1] - tvec[1] * len_a];
                if bezt.h1 == CurveHandleType::AutoAnim {
                    if let (Some(pv), Some(nx)) = (prev, next) {
                        let ydiff1 = pv.vec[1][1] - p2[1];
                        let ydiff2 = nx.vec[1][1] - p2[1];
                        if (ydiff1 <= 0.0 && ydiff2 <= 0.0) || (ydiff1 >= 0.0 && ydiff2 >= 0.0) {
                            bezt.vec[0][1] = p2[1];
                        } else if ydiff1 <= 0.0 {
                            bezt.vec[0][1] = pv.vec[1][1].max(bezt.vec[0][1]);
                        } else {
                            bezt.vec[0][1] = pv.vec[1][1].min(bezt.vec[0][1]);
                        }
                    }
                }
            }
            if is_auto(bezt.h2) {
                len_b /= len;
                bezt.vec[2] = [p2[0] + tvec[0] * len_b, p2[1] + tvec[1] * len_b];
                if bezt.h2 == CurveHandleType::AutoAnim {
                    if let (Some(pv), Some(nx)) = (prev, next) {
                        let ydiff1 = pv.vec[1][1] - p2[1];
                        let ydiff2 = nx.vec[1][1] - p2[1];
                        if (ydiff1 <= 0.0 && ydiff2 <= 0.0) || (ydiff1 >= 0.0 && ydiff2 >= 0.0) {
                            bezt.vec[2][1] = p2[1];
                        } else if ydiff1 <= 0.0 {
                            bezt.vec[2][1] = nx.vec[1][1].min(bezt.vec[2][1]);
                        } else {
                            bezt.vec[2][1] = nx.vec[1][1].max(bezt.vec[2][1]);
                        }
                    }
                }
            }
        }
    }
    if bezt.h1 == CurveHandleType::Vector {
        bezt.vec[0] = [p2[0] - dvec_a[0] / 3.0, p2[1] - dvec_a[1] / 3.0];
    }
    if bezt.h2 == CurveHandleType::Vector {
        bezt.vec[2] = [p2[0] + dvec_b[0] / 3.0, p2[1] + dvec_b[1] / 3.0];
    }
}

fn correct_bezpart(v1: [f32; 2], v2: &mut [f32; 2], v3: &mut [f32; 2], v4: [f32; 2]) {
    let h1 = [v1[0] - v2[0], v1[1] - v2[1]];
    let h2 = [v4[0] - v3[0], v4[1] - v3[1]];
    let len = v4[0] - v1[0];
    let len1 = h1[0].abs();
    let len2 = h2[0].abs();
    if (len1 + len2) == 0.0 {
        return;
    }
    if (len1 + len2) > len {
        let fac = len / (len1 + len2);
        *v2 = [v1[0] - fac * h1[0], v1[1] - fac * h1[1]];
        *v3 = [v4[0] - fac * h2[0], v4[1] - fac * h2[1]];
    }
}

fn forward_diff_bezier(q0: f32, q1: f32, q2: f32, q3: f32, out: &mut [[f32; 2]], axis: usize, it: usize) {
    let f1 = it as f32;
    let rt0 = q0;
    let rt1 = 3.0 * (q1 - q0) / f1;
    let f2 = f1 * f1;
    let rt2 = 3.0 * (q0 - 2.0 * q1 + q2) / f2;
    let f3 = f2 * it as f32;
    let rt3 = (q3 - q0 + 3.0 * (q1 - q2)) / f3;

    let mut c0 = rt0;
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

fn eval_bezier_segment(start: &mut [[f32; 2]; 3], end: &mut [[f32; 2]; 3], out: &mut [[f32; 2]]) {
    let s1 = start[1];
    let e1 = end[1];
    correct_bezpart(s1, &mut start[2], &mut end[0], e1);
    forward_diff_bezier(start[1][0], start[2][0], end[0][0], end[1][0], out, 0, CM_RESOL - 1);
    forward_diff_bezier(start[1][1], start[2][1], end[0][1], end[1][1], out, 1, CM_RESOL - 1);
}

#[derive(Debug, Clone)]
pub struct CurveTable {
    table: Vec<[f32; 2]>,
    mintable: f32,
    range: f32,
    ext_in: [f32; 2],
    ext_out: [f32; 2],
}

impl CurveTable {
    fn calc_extend(&self, extrapolate: bool, x: f32, first: [f32; 2], last: [f32; 2]) -> f32 {
        if x <= first[0] {
            if !extrapolate {
                return first[1];
            }
            if self.ext_in[0] == 0.0 {
                return first[1] + self.ext_in[1] * 10000.0;
            }
            return first[1] + self.ext_in[1] * (x - first[0]) / self.ext_in[0];
        }
        if x >= last[0] {
            if !extrapolate {
                return last[1];
            }
            if self.ext_out[0] == 0.0 {
                return last[1] - self.ext_out[1] * 10000.0;
            }
            return last[1] + self.ext_out[1] * (x - last[0]) / self.ext_out[0];
        }
        0.0
    }

    /// Builds `CurveMap::table` matching `curvemap_make_table` (`colortools.cc:732-962`).
    pub fn build(points: &[CurvePoint], clipr: [f32; 4], extrapolate: bool, use_wrapping: bool) -> Self {
        let mut sorted = points.to_vec();
        sorted.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut mintable = clipr[0];
        let mut maxtable = clipr[2];
        let bezt_tot = sorted.len().max(2);
        let mut bezt = vec![BezTriple::zero(); bezt_tot];
        if sorted.len() >= 2 {
            for (a, pt) in sorted.iter().enumerate() {
                mintable = mintable.min(pt.x);
                maxtable = maxtable.max(pt.x);
                bezt[a].vec[1] = [pt.x, pt.y];
                bezt[a].h1 = pt.handle;
                bezt[a].h2 = pt.handle;
            }
        } else {
            mintable = 0.0;
            maxtable = 0.0;
        }
        let table_range = maxtable - mintable;
        let mut bezt_pre = bezt[bezt_tot - 1];
        let mut bezt_post = bezt[0];
        let mut prev_opt = if use_wrapping {
            bezt_pre.h1 = bezt[bezt_tot - 1].h2;
            bezt_pre.h2 = bezt[bezt_tot - 1].h2;
            bezt_pre.vec[1][0] = bezt[bezt_tot - 1].vec[1][0] - table_range;
            bezt_pre.vec[1][1] = bezt[bezt_tot - 1].vec[1][1];
            bezt_post.h1 = bezt[0].h1;
            bezt_post.h2 = bezt[0].h1;
            bezt_post.vec[1][0] = bezt[0].vec[1][0] + table_range;
            bezt_post.vec[1][1] = bezt[0].vec[1][1];
            Some(bezt_pre)
        } else {
            None
        };
        let post_opt = if use_wrapping { Some(bezt_post) } else { None };
        for a in 0..bezt_tot {
            let next_opt = if a + 1 != bezt_tot { Some(bezt[a + 1]) } else { post_opt };
            calchandle_curvemap(&mut bezt[a], prev_opt, next_opt);
            prev_opt = Some(bezt[a]);
        }
        bezt_pre.vec[0] = [bezt[bezt_tot - 1].vec[0][0] - table_range, bezt[bezt_tot - 1].vec[0][1]];
        bezt_pre.vec[2] = [bezt[bezt_tot - 1].vec[2][0] - table_range, bezt[bezt_tot - 1].vec[2][1]];
        bezt_post.vec[0] = [bezt[0].vec[0][0] + table_range, bezt[0].vec[0][1]];
        bezt_post.vec[2] = [bezt[0].vec[2][0] + table_range, bezt[0].vec[2][1]];

        if bezt_tot > 2 && !use_wrapping {
            if bezt[0].h2 == CurveHandleType::Auto {
                let hlen = ((bezt[0].vec[2][0] - bezt[0].vec[1][0]).powi(2)
                    + (bezt[0].vec[2][1] - bezt[0].vec[1][1]).powi(2))
                .sqrt();
                let vx = bezt[1].vec[0][0].max(bezt[0].vec[1][0]) - bezt[0].vec[1][0];
                let vy = bezt[1].vec[0][1] - bezt[0].vec[1][1];
                let nlen = (vx * vx + vy * vy).sqrt();
                if nlen > f32::EPSILON {
                    let s = hlen / nlen;
                    bezt[0].vec[2] = [bezt[0].vec[1][0] + vx * s, bezt[0].vec[1][1] + vy * s];
                    bezt[0].vec[0] = [bezt[0].vec[1][0] - vx * s, bezt[0].vec[1][1] - vy * s];
                }
            }
            let a = bezt_tot - 1;
            if bezt[a].h2 == CurveHandleType::Auto {
                let hlen = ((bezt[a].vec[0][0] - bezt[a].vec[1][0]).powi(2)
                    + (bezt[a].vec[0][1] - bezt[a].vec[1][1]).powi(2))
                .sqrt();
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

        let segs = if use_wrapping { bezt_tot + 1 } else { bezt_tot - 1 };
        let totpoint = segs * CM_RESOL;
        let mut allpoints = vec![[0.0f32; 2]; totpoint];
        let mut off = 0;
        if use_wrapping {
            let mut b0 = bezt[0];
            eval_bezier_segment(&mut bezt_pre.vec, &mut b0.vec, &mut allpoints[off..off + CM_RESOL]);
            bezt[0] = b0;
            off += CM_RESOL;
        }
        for a in 0..bezt_tot - 1 {
            let mut left = bezt[a];
            let mut right = bezt[a + 1];
            eval_bezier_segment(&mut left.vec, &mut right.vec, &mut allpoints[off..off + CM_RESOL]);
            bezt[a] = left;
            bezt[a + 1] = right;
            off += CM_RESOL;
        }
        if use_wrapping {
            let mut bl = bezt[bezt_tot - 1];
            eval_bezier_segment(&mut bl.vec, &mut bezt_post.vec, &mut allpoints[off..off + CM_RESOL]);
            bezt[bezt_tot - 1] = bl;
        }

        let mut ext_in = [bezt[0].vec[0][0] - bezt[0].vec[1][0], bezt[0].vec[0][1] - bezt[0].vec[1][1]];
        let ein_r = (ext_in[0] * ext_in[0] + ext_in[1] * ext_in[1]).sqrt();
        if ein_r > 0.0 {
            ext_in[0] /= ein_r;
            ext_in[1] /= ein_r;
        }
        let oa = bezt_tot - 1;
        let mut ext_out = [bezt[oa].vec[1][0] - bezt[oa].vec[2][0], bezt[oa].vec[1][1] - bezt[oa].vec[2][1]];
        let eout_r = (ext_out[0] * ext_out[0] + ext_out[1] * ext_out[1]).sqrt();
        if eout_r > 0.0 {
            ext_out[0] /= eout_r;
            ext_out[1] /= eout_r;
        }

        let step = CM_TABLEDIV * table_range;
        let range = 1.0 / step;
        let first = allpoints[0];
        let last = allpoints[totpoint - 1];
        let mut out = Self { table: vec![[0.0; 2]; CM_TABLE + 1], mintable, range, ext_in, ext_out };
        let mut pidx = 0usize;
        let last_idx = totpoint - 1;
        for a in 0..=CM_TABLE {
            let cur_x = mintable + step * a as f32;
            while cur_x >= allpoints[pidx][0] && pidx != last_idx {
                pidx += 1;
            }
            let y = if (pidx == 0 || (pidx == last_idx && cur_x >= allpoints[pidx][0])) && !use_wrapping {
                if (cur_x - allpoints[pidx][0]).abs() < 1e-6 {
                    allpoints[pidx][1]
                } else {
                    out.calc_extend(extrapolate, cur_x, first, last)
                }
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

    pub fn eval(&self, extrapolate: bool, value: f32) -> f32 {
        let fi = (value - self.mintable) * self.range;
        if !(0.0..=CM_TABLE as f32).contains(&fi) {
            return self.calc_extend(extrapolate, value, self.table[0], self.table[CM_TABLE]);
        }
        let i = fi as i32;
        if i < 0 {
            return self.table[0][1];
        }
        if i >= CM_TABLE as i32 {
            return self.table[CM_TABLE][1];
        }
        let t = fi - i as f32;
        let iu = i as usize;
        (1.0 - t) * self.table[iu][1] + t * self.table[iu + 1][1]
    }
}

#[derive(Debug, Clone)]
pub struct CurveMapping {
    pub curves: [CurveTable; 4],
    pub do_clip: bool,
    pub extrapolate: bool,
    pub clip_ymin: f32,
    pub clip_ymax: f32,
    pub tone: CurveTone,
}

impl CurveMapping {
    /// Builds an RGB Curves mapping with premultiplication (`node_composite_rgb_curves.cc:155-156`).
    pub fn for_rgb_curves(
        r: &[CurvePoint],
        g: &[CurvePoint],
        b: &[CurvePoint],
        combined: &[CurvePoint],
        tone: CurveTone,
    ) -> Self {
        let clipr = [0.0, 0.0, 1.0, 1.0];
        let mut cr = CurveTable::build(r, clipr, true, false);
        let mut cg = CurveTable::build(g, clipr, true, false);
        let mut cb = CurveTable::build(b, clipr, true, false);
        let cc = CurveTable::build(combined, clipr, true, false);
        for c in [&mut cr, &mut cg, &mut cb] {
            for slot in &mut c.table {
                slot[1] = cc.eval(true, slot[1]);
            }
            c.ext_in[0] *= cc.ext_in[0];
            c.ext_in[1] *= cc.ext_in[1];
            c.ext_out[0] *= cc.ext_out[0];
            c.ext_out[1] *= cc.ext_out[1];
        }
        Self {
            curves: [cr, cg, cb, cc],
            do_clip: true,
            extrapolate: true,
            clip_ymin: 0.0,
            clip_ymax: 1.0,
            tone,
        }
    }

    /// Builds a Hue Correct wrapping mapping (`node_composite_hue_correct.cc:39-53`).
    pub fn for_hue_correct(h: &[CurvePoint], s: &[CurvePoint], v: &[CurvePoint]) -> Self {
        let clipr = [0.0, 0.0, 1.0, 1.0];
        let ch = CurveTable::build(h, clipr, true, true);
        let cs = CurveTable::build(s, clipr, true, true);
        let cv = CurveTable::build(v, clipr, true, true);
        let dummy = CurveTable::build(&[CurvePoint::auto(0.0, 0.0), CurvePoint::auto(1.0, 1.0)], clipr, true, true);
        Self {
            curves: [ch, cs, cv, dummy],
            do_clip: true,
            extrapolate: true,
            clip_ymin: 0.0,
            clip_ymax: 1.0,
            tone: CurveTone::Standard,
        }
    }

    /// Default `CURVE_PRESET_MID8` control points (`colortools.cc:405-411`).
    pub fn mid8_points() -> Vec<CurvePoint> {
        (0..8).map(|i| CurvePoint::auto(i as f32 / 8.0, 0.5)).collect()
    }

    fn eval_clipped(&self, idx: usize, value: f32) -> f32 {
        let mut val = self.curves[idx].eval(self.extrapolate, value);
        if self.do_clip {
            val = val.clamp(self.clip_ymin, self.clip_ymax);
        }
        val
    }
}

// ---------------------------------------------------------------------------
// 5. CompositorNodeCurveRGB
// ---------------------------------------------------------------------------

/// `CompositorNodeCurveRGB` (`node_composite_rgb_curves.cc:136-148`, `colortools.cc:185-195, 1245-1297`).
pub fn blender_curve_rgb(
    img: &ImageBuffer,
    mapping: &CurveMapping,
    factor: f32,
    black: [f32; 3],
    white: [f32; 3],
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let fac = factor.clamp(0.0, 1.0);
    let bwmul = [
        1.0 / (white[0] - black[0]).max(1e-5),
        1.0 / (white[1] - black[1]).max(1e-5),
        1.0 / (white[2] - black[2]).max(1e-5),
    ];
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for &p in &img.pixels {
        let r = (p[0] - black[0]) * bwmul[0];
        let g = (p[1] - black[1]) * bwmul[1];
        let b = (p[2] - black[2]) * bwmul[2];
        let res = match mapping.tone {
            CurveTone::Standard => [
                mapping.curves[0].eval(mapping.extrapolate, r),
                mapping.curves[1].eval(mapping.extrapolate, g),
                mapping.curves[2].eval(mapping.extrapolate, b),
            ],
            CurveTone::FilmLike => {
                let c = &mapping.curves[3];
                let mn = r.min(g).min(b);
                let mx = r.max(g).max(b);
                let md = r.min(g).max(b.min(r.max(g)));
                let nmn = c.eval(mapping.extrapolate, mn);
                let nmx = c.eval(mapping.extrapolate, mx);
                let ratio = (nmx - nmn) / (mx - mn);
                let nmd = nmn + (md - mn) * ratio;
                let pick = |v: f32| {
                    let mid_or_min = if v == mn { nmn } else { nmd };
                    if v == mx { nmx } else { mid_or_min }
                };
                [pick(r), pick(g), pick(b)]
            }
        };
        pixels.push([
            lerp_f32(p[0], res[0], fac),
            lerp_f32(p[1], res[1], fac),
            lerp_f32(p[2], res[2], fac),
            p[3],
        ]);
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

// ---------------------------------------------------------------------------
// 6. CompositorNodeHueCorrect
// ---------------------------------------------------------------------------

/// `CompositorNodeHueCorrect` (`node_composite_hue_correct.cc:93-119`).
pub fn blender_hue_correct(
    img: &ImageBuffer,
    mapping: &CurveMapping,
    factor: f32,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for &p in &img.pixels {
        let mut hsv = rgb_to_hsv(p[0], p[1], p[2]);
        let param = hsv[0];
        hsv[0] += mapping.eval_clipped(0, param) - 0.5;
        hsv[1] *= mapping.eval_clipped(1, param) * 2.0;
        hsv[2] *= mapping.eval_clipped(2, param) * 2.0;
        hsv[0] = hsv[0].rem_euclid(1.0);
        hsv[1] = hsv[1].clamp(0.0, 1.0);
        let rgb = hsv_to_rgb(hsv[0], hsv[1], hsv[2]);
        let res = [rgb[0].max(0.0), rgb[1].max(0.0), rgb[2].max(0.0), p[3]];
        pixels.push(lerp_rgba(p, res, factor));
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

// ---------------------------------------------------------------------------
// 7. CompositorNodeGlare (all 7 types)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlareType {
    Bloom,
    Ghosts,
    Streaks,
    FogGlow,
    SimpleStar,
    SunBeams,
    Kernel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlareQuality {
    High = 0,
    Medium = 1,
    Low = 2,
}

#[derive(Debug, Clone)]
pub enum GlareKernel {
    Float { width: u32, height: u32, data: Vec<f32> },
    Color(ImageBuffer),
}

#[derive(Debug, Clone)]
pub struct GlareParams {
    pub glare_type: GlareType,
    pub quality: GlareQuality,
    pub threshold: f32,
    pub smoothness: f32,
    pub clamp_highlights: bool,
    pub max_highlights: f32,
    pub strength: f32,
    pub saturation: f32,
    pub tint: [f32; 3],
    pub size: f32,
    pub streaks: i32,
    pub streaks_angle: f32,
    pub iterations: i32,
    pub fade: f32,
    pub color_modulation: f32,
    pub diagonal_star: bool,
    pub jitter: f32,
    pub sun_position: [f32; 2],
    pub kernel: Option<GlareKernel>,
}

impl Default for GlareParams {
    fn default() -> Self {
        Self {
            glare_type: GlareType::Streaks,
            quality: GlareQuality::Medium,
            threshold: 1.0,
            smoothness: 0.1,
            clamp_highlights: false,
            max_highlights: 10.0,
            strength: 1.0,
            saturation: 1.0,
            tint: [1.0, 1.0, 1.0],
            size: 0.5,
            streaks: 4,
            streaks_angle: 0.0,
            iterations: 3,
            fade: 0.9,
            color_modulation: 0.25,
            diagonal_star: true,
            jitter: 0.0,
            sun_position: [0.5, 0.5],
            kernel: None,
        }
    }
}

pub struct GlareOutput {
    pub image: ImageBuffer,
    pub glare: ImageBuffer,
    pub highlights: ImageBuffer,
}

fn smooth_min(a: f32, b: f32, smoothness: f32) -> f32 {
    if smoothness == 0.0 {
        return a.min(b);
    }
    let h = (smoothness - (a - b).abs()).max(0.0) / smoothness;
    a.min(b) - h * h * smoothness * 0.25
}

fn smooth_max(a: f32, b: f32, smoothness: f32) -> f32 {
    -smooth_min(-a, -b, smoothness)
}

fn adaptive_smooth_clamp(x: f32, min_val: f32, max_val: f32, smoothness: f32) -> f32 {
    let range_d = (max_val - min_val).abs();
    let min_to_zero = min_val.abs();
    let max_to_zero = max_val.abs();
    let min_s = smoothness.min(min_to_zero.min(range_d));
    let max_s = smoothness.min(max_to_zero.min(range_d));
    smooth_min(max_val, smooth_max(min_val, x, min_s), max_s)
}

fn adjust_glare_color(color: [f32; 4], saturation: f32, tint: [f32; 3]) -> [f32; 3] {
    let mut hsv = rgb_to_hsv(color[0], color[1], color[2]);
    hsv[1] = (hsv[1] * saturation).clamp(0.0, 1.0);
    let rgb = hsv_to_rgb(hsv[0], hsv[1], hsv[2]);
    [rgb[0] * tint[0], rgb[1] * tint[1], rgb[2] * tint[2]]
}

fn is_humble(mut n: i32) -> bool {
    if n <= 1 {
        return true;
    }
    for d in [2, 3, 5, 7] {
        while n % d == 0 {
            n /= d;
        }
    }
    n == 1
}

fn next_even_humble(mut n: i32) -> i32 {
    if n % 2 == 1 {
        n += 1;
    }
    while !is_humble(n) {
        n += 2;
    }
    n
}

fn compute_fog_glow_kernel_value(dx: i32, dy: i32, fov_per_px_deg: f32) -> f32 {
    let theta_deg = ((dx * dx + dy * dy) as f32).sqrt() * fov_per_px_deg;
    let f0 = 2.61e6 * (-(theta_deg / 0.02).powi(2)).exp();
    let f1 = 20.91 / (theta_deg + 0.02).powi(3);
    let f2 = 72.37 / (theta_deg + 0.02).powi(2);
    0.384 * f0 + 0.478 * f1 + 0.138 * f2
}

fn glare_simple_star_line(buf: &mut [[f32; 4]], w: i32, h: i32, start: [i32; 2], dir: [i32; 2], len: i32, iters: i32, fade: f32) {
    let load_z = |b: &[[f32; 4]], x: i32, y: i32| -> [f32; 4] {
        if x < 0 || y < 0 || x >= w || y >= h {
            [0.0; 4]
        } else {
            b[(y * w + x) as usize]
        }
    };
    let end = [start[0] + (len - 1) * dir[0], start[1] + (len - 1) * dir[1]];
    for i in 0..iters {
        for j in 0..len {
            let tx = start[0] + j * dir[0];
            let ty = start[1] + j * dir[1];
            let prev = load_z(buf, tx - i * dir[0], ty - i * dir[1]);
            let cur = buf[(ty * w + tx) as usize];
            let next = load_z(buf, tx + i * dir[0], ty + i * dir[1]);
            let avg = [
                (prev[0] + next[0]) * 0.5,
                (prev[1] + next[1]) * 0.5,
                (prev[2] + next[2]) * 0.5,
                (prev[3] + next[3]) * 0.5,
            ];
            buf[(ty * w + tx) as usize] = lerp_rgba(cur, avg, fade);
        }
        for j in 0..len {
            let tx = end[0] - j * dir[0];
            let ty = end[1] - j * dir[1];
            let prev = load_z(buf, tx + i * dir[0], ty + i * dir[1]);
            let cur = buf[(ty * w + tx) as usize];
            let next = load_z(buf, tx - i * dir[0], ty - i * dir[1]);
            let avg = [
                (prev[0] + next[0]) * 0.5,
                (prev[1] + next[1]) * 0.5,
                (prev[2] + next[2]) * 0.5,
                (prev[3] + next[3]) * 0.5,
            ];
            buf[(ty * w + tx) as usize] = lerp_rgba(cur, avg, fade);
        }
    }
}

fn symmetric_separable_gauss(img: &ImageBuffer, radius: f32) -> ImageBuffer {
    let w = img.width as i32;
    let h = img.height as i32;
    let weights = symmetric_separable_weights(BlurType::Gauss, radius);
    let r = weights.len() as i32 - 1;
    let mut horiz = vec![[0.0f32; 4]; img.pixels.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 4];
            let cw = weights[0];
            let c = img.pixels[(y * w + x) as usize];
            for ch in 0..4 {
                acc[ch] += c[ch] * cw;
            }
            for i in 1..=r {
                let wt = weights[i as usize];
                let p1 = load_ext(img, x + i, y);
                let p2 = load_ext(img, x - i, y);
                for ch in 0..4 {
                    acc[ch] += (p1[ch] + p2[ch]) * wt;
                }
            }
            horiz[(y * w + x) as usize] = acc;
        }
    }
    let h_img = ImageBuffer { width: img.width, height: img.height, pixels: horiz };
    let mut out = vec![[0.0f32; 4]; img.pixels.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 4];
            let cw = weights[0];
            let c = h_img.pixels[(y * w + x) as usize];
            for ch in 0..4 {
                acc[ch] += c[ch] * cw;
            }
            for i in 1..=r {
                let wt = weights[i as usize];
                let p1 = load_ext(&h_img, x, y + i);
                let p2 = load_ext(&h_img, x, y - i);
                for ch in 0..4 {
                    acc[ch] += (p1[ch] + p2[ch]) * wt;
                }
            }
            out[(y * w + x) as usize] = acc;
        }
    }
    ImageBuffer { width: img.width, height: img.height, pixels: out }
}

fn karis_weighted_sum(c1: [f32; 4], c2: [f32; 4], c3: [f32; 4], c4: [f32; 4]) -> [f32; 4] {
    let b = [
        c1[0].max(c1[1]).max(c1[2]),
        c2[0].max(c2[1]).max(c2[2]),
        c3[0].max(c3[1]).max(c3[2]),
        c4[0].max(c4[1]).max(c4[2]),
    ];
    let w = [1.0 / (b[0] + 1.0), 1.0 / (b[1] + 1.0), 1.0 / (b[2] + 1.0), 1.0 / (b[3] + 1.0)];
    let wsum = w[0] + w[1] + w[2] + w[3];
    let rcp = if wsum != 0.0 { 1.0 / wsum } else { 0.0 };
    [
        (c1[0] * w[0] + c2[0] * w[1] + c3[0] * w[2] + c4[0] * w[3]) * rcp,
        (c1[1] * w[0] + c2[1] * w[1] + c3[1] * w[2] + c4[1] * w[3]) * rcp,
        (c1[2] * w[0] + c2[2] * w[1] + c3[2] * w[2] + c4[2] * w[3]) * rcp,
        (c1[3] * w[0] + c2[3] * w[1] + c3[3] * w[2] + c4[3] * w[3]) * rcp,
    ]
}

fn bloom_downsample(input: &ImageBuffer, use_karis: bool) -> ImageBuffer {
    let w = input.width / 2;
    let h = input.height / 2;
    let px = 1.0 / input.width as f32;
    let py = 1.0 / input.height as f32;
    let mut pixels = vec![[0.0f32; 4]; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let v = (y as f32 + 0.5) / h as f32;
            let c = sample_bilinear_ext(input, u, v);
            let ul_n = sample_bilinear_ext(input, u - px, v + py);
            let ur_n = sample_bilinear_ext(input, u + px, v + py);
            let ll_n = sample_bilinear_ext(input, u - px, v - py);
            let lr_n = sample_bilinear_ext(input, u + px, v - py);
            let l_f = sample_bilinear_ext(input, u - 2.0 * px, v);
            let r_f = sample_bilinear_ext(input, u + 2.0 * px, v);
            let u_f = sample_bilinear_ext(input, u, v + 2.0 * py);
            let d_f = sample_bilinear_ext(input, u, v - 2.0 * py);
            let ul_f = sample_bilinear_ext(input, u - 2.0 * px, v + 2.0 * py);
            let ur_f = sample_bilinear_ext(input, u + 2.0 * px, v + 2.0 * py);
            let ll_f = sample_bilinear_ext(input, u - 2.0 * px, v - 2.0 * py);
            let lr_f = sample_bilinear_ext(input, u + 2.0 * px, v - 2.0 * py);
            let res = if !use_karis {
                let mut o = [0.0f32; 4];
                for ch in 0..4 {
                    o[ch] = (4.0 / 32.0) * c[ch]
                        + (4.0 / 32.0) * (ul_n[ch] + ur_n[ch] + ll_n[ch] + lr_n[ch])
                        + (2.0 / 32.0) * (l_f[ch] + r_f[ch] + u_f[ch] + d_f[ch])
                        + (1.0 / 32.0) * (ul_f[ch] + ur_f[ch] + ll_f[ch] + lr_f[ch]);
                }
                o
            } else {
                let cw = karis_weighted_sum(ul_n, ur_n, lr_n, ll_n);
                let ulw = karis_weighted_sum(ul_f, u_f, c, l_f);
                let urw = karis_weighted_sum(u_f, ur_f, r_f, c);
                let lrw = karis_weighted_sum(c, r_f, lr_f, d_f);
                let llw = karis_weighted_sum(l_f, c, d_f, ll_f);
                let mut o = [0.0f32; 4];
                for ch in 0..4 {
                    o[ch] = (4.0 / 8.0) * cw[ch] + (1.0 / 8.0) * (ulw[ch] + urw[ch] + llw[ch] + lrw[ch]);
                }
                o
            };
            pixels[(y * w + x) as usize] = res;
        }
    }
    ImageBuffer { width: w, height: h, pixels }
}

fn bloom_upsample_add(input: &ImageBuffer, output: &mut ImageBuffer) {
    let w = output.width;
    let h = output.height;
    let px = 1.0 / w as f32;
    let py = 1.0 / h as f32;
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let v = (y as f32 + 0.5) / h as f32;
            let c = sample_bilinear_ext(input, u, v);
            let l = sample_bilinear_ext(input, u - px, v);
            let t = sample_bilinear_ext(input, u, v + py);
            let r = sample_bilinear_ext(input, u + px, v);
            let d = sample_bilinear_ext(input, u, v - py);
            let ll = sample_bilinear_ext(input, u - px, v - py);
            let ul = sample_bilinear_ext(input, u - px, v + py);
            let lr = sample_bilinear_ext(input, u + px, v - py);
            let ur = sample_bilinear_ext(input, u + px, v + py);
            let dst = &mut output.pixels[(y * w + x) as usize];
            for ch in 0..3 {
                let up = (4.0 / 16.0) * c[ch]
                    + (2.0 / 16.0) * (l[ch] + t[ch] + r[ch] + d[ch])
                    + (1.0 / 16.0) * (ll[ch] + ul[ch] + lr[ch] + ur[ch]);
                dst[ch] += up;
            }
            dst[3] = 1.0;
        }
    }
}

/// `CompositorNodeGlare` (`node_composite_glare.cc:305-2813`).
/// Sun Beams uses Blender's deterministic global-shift jitter.
pub fn blender_glare(img: &ImageBuffer, params: &GlareParams) -> Result<GlareOutput, String> {
    check_image(img)?;
    let q_factor = 1u32 << (params.quality as u32);
    let (iw, ih) = (img.width, img.height);
    let gw = iw.div_ceil(q_factor);
    let gh = ih.div_ceil(q_factor);

    let threshold = params.threshold.max(0.0);
    let smoothness = params.smoothness.max(0.0);
    let max_brightness = if params.clamp_highlights {
        threshold + params.max_highlights.max(0.0)
    } else {
        f32::MAX
    };
    let strength = params.strength.max(0.0);
    let saturation = params.saturation.max(0.0);
    let size = params.size.clamp(0.0, 1.0);
    let iterations = params.iterations.clamp(2, 5);
    let fade = params.fade.clamp(0.75, 1.0);
    let color_mod = params.color_modulation.clamp(0.0, 1.0);
    let num_streaks = params.streaks.clamp(1, 16);

    // 1. Highlights extraction
    let mut hl_px = vec![[0.0f32; 4]; (gw * gh) as usize];
    for y in 0..gh {
        for x in 0..gw {
            let color = match params.quality {
                GlareQuality::High => img.pixels[(y * iw + x) as usize],
                GlareQuality::Medium => {
                    let u = (x as f32 * 2.0 + 1.0) / iw as f32;
                    let v = (y as f32 * 2.0 + 1.0) / ih as f32;
                    sample_bilinear_ext(img, u, v)
                }
                GlareQuality::Low => {
                    let ll = sample_bilinear_ext(img, (x as f32 * 4.0 + 1.0) / iw as f32, (y as f32 * 4.0 + 1.0) / ih as f32);
                    let lr = sample_bilinear_ext(img, (x as f32 * 4.0 + 3.0) / iw as f32, (y as f32 * 4.0 + 1.0) / ih as f32);
                    let ul = sample_bilinear_ext(img, (x as f32 * 4.0 + 1.0) / iw as f32, (y as f32 * 4.0 + 3.0) / ih as f32);
                    let ur = sample_bilinear_ext(img, (x as f32 * 4.0 + 3.0) / iw as f32, (y as f32 * 4.0 + 3.0) / ih as f32);
                    [
                        (ll[0] + lr[0] + ul[0] + ur[0]) * 0.25,
                        (ll[1] + lr[1] + ul[1] + ur[1]) * 0.25,
                        (ll[2] + lr[2] + ul[2] + ur[2]) * 0.25,
                        (ll[3] + lr[3] + ul[3] + ur[3]) * 0.25,
                    ]
                }
            };
            let mut hsv = rgb_to_hsv(color[0], color[1], color[2]);
            let clamped = adaptive_smooth_clamp(hsv[2], threshold, max_brightness, smoothness);
            hsv[2] = clamped - threshold;
            let rgb = hsv_to_rgb(hsv[0], hsv[1], hsv[2]);
            hl_px[(y * gw + x) as usize] = [rgb[0], rgb[1], rgb[2], 1.0];
        }
    }
    let highlights = ImageBuffer { width: gw, height: gh, pixels: hl_px };

    let bloom_chain_len = ((gw.min(gh) as f32 * size).max(1.0).log2()) as i32;
    let norm_scale = match params.glare_type {
        GlareType::Bloom => bloom_chain_len.max(1) as f32,
        _ => 1.0,
    };
    let corr_tint = [
        params.tint[0] * strength / norm_scale,
        params.tint[1] * strength / norm_scale,
        params.tint[2] * strength / norm_scale,
    ];

    // 2. Glare computation at (gw, gh)
    let glare_raw = match params.glare_type {
        GlareType::SimpleStar => {
            let (w, h) = (gw as i32, gh as i32);
            if params.diagonal_star {
                let mut diag = highlights.pixels.clone();
                let mut anti = highlights.pixels.clone();
                let count = w + h - 1;
                let longest = w.min(h);
                for idx in 0..count {
                    let len = longest.min((idx + 1).min(count - idx));
                    let d_start = [0.max(idx - (h - 1)), 0.max((h - 1) - idx)];
                    glare_simple_star_line(&mut diag, w, h, d_start, [1, 1], len, iterations, fade);
                    let a_start = [(w - 1).min(idx), 0.max(idx - (w - 1))];
                    glare_simple_star_line(&mut anti, w, h, a_start, [-1, 1], len, iterations, fade);
                }
                let mut out = vec![[0.0f32; 4]; (gw * gh) as usize];
                for i in 0..out.len() {
                    out[i] = [diag[i][0] + anti[i][0], diag[i][1] + anti[i][1], diag[i][2] + anti[i][2], 1.0];
                }
                ImageBuffer { width: gw, height: gh, pixels: out }
            } else {
                let mut hor = highlights.pixels.clone();
                let mut ver = highlights.pixels.clone();
                for y in 0..h {
                    glare_simple_star_line(&mut hor, w, h, [0, y], [1, 0], w, iterations, fade);
                }
                for x in 0..w {
                    glare_simple_star_line(&mut ver, w, h, [x, 0], [0, 1], h, iterations, fade);
                }
                let mut out = vec![[0.0f32; 4]; (gw * gh) as usize];
                for i in 0..out.len() {
                    out[i] = [hor[i][0] + ver[i][0], hor[i][1] + ver[i][1], hor[i][2] + ver[i][2], 1.0];
                }
                ImageBuffer { width: gw, height: gh, pixels: out }
            }
        }
        GlareType::Streaks => {
            let mut acc = vec![[0.0f32; 4]; (gw * gh) as usize];
            let atten = 1.0 / (MAX_GLARE_ITERATIONS + 1 - iterations) as f32;
            for si in 0..num_streaks {
                let angle = params.streaks_angle + (si as f32 / num_streaks as f32) * std::f32::consts::TAU;
                let dir = [angle.cos(), angle.sin()];
                let mut inp = highlights.clone();
                let mut out = ImageBuffer { width: gw, height: gh, pixels: vec![[0.0; 4]; (gw * gh) as usize] };
                for it in 0..iterations {
                    let cmod = 1.0 - color_mod.powi(it + 1);
                    let mag = 4.0f32.powi(it);
                    let ff = fade.powf(mag);
                    let ffs = [ff, ff * ff, ff * ff * ff];
                    let vx = (dir[0] * mag) / gw as f32;
                    let vy = (dir[1] * mag) / gh as f32;
                    for y in 0..gh {
                        for x in 0..gw {
                            let u = (x as f32 + 0.5) / gw as f32;
                            let v = (y as f32 + 0.5) / gh as f32;
                            let mut n0 = sample_bilinear_zero(&inp, u + vx, v + vy);
                            let mut n1 = sample_bilinear_zero(&inp, u + vx * 2.0, v + vy * 2.0);
                            let mut n2 = sample_bilinear_zero(&inp, u + vx * 3.0, v + vy * 3.0);
                            n0 = [n0[0], n0[1] * cmod, n0[2] * cmod, n0[3]];
                            n1 = [n1[0] * cmod, n1[1] * cmod, n1[2], n1[3]];
                            n2 = [n2[0] * cmod, n2[1], n2[2] * cmod, n2[3]];
                            let center = sample_bilinear_zero(&inp, u, v);
                            let mut res = [0.0f32; 4];
                            for ch in 0..4 {
                                let wsum = ffs[0] * n0[ch] + ffs[1] * n1[ch] + ffs[2] * n2[ch];
                                res[ch] = (center[ch] + wsum) * 0.5;
                            }
                            out.pixels[(y * gw + x) as usize] = res;
                        }
                    }
                    if it + 1 != iterations {
                        inp.pixels.copy_from_slice(&out.pixels);
                    }
                }
                for i in 0..acc.len() {
                    acc[i] = [
                        acc[i][0] + out.pixels[i][0] * atten,
                        acc[i][1] + out.pixels[i][1] * atten,
                        acc[i][2] + out.pixels[i][2] * atten,
                        1.0,
                    ];
                }
            }
            ImageBuffer { width: gw, height: gh, pixels: acc }
        }
        GlareType::Ghosts => {
            let small_r = 16.0 / q_factor as f32;
            let big_r = small_r * 2.0;
            let small_g = symmetric_separable_gauss(&highlights, small_r);
            let big_g = symmetric_separable_gauss(&highlights, big_r);
            let mut base_px = vec![[0.0f32; 4]; (gw * gh) as usize];
            for y in 0..gh {
                for x in 0..gw {
                    let u = (x as f32 + 0.5) / gw as f32;
                    let v = (y as f32 + 0.5) / gh as f32;
                    let ss = 2.13f32;
                    let bs = -0.97f32;
                    let su = (u - 0.5) * ss + 0.5;
                    let sv = (v - 0.5) * ss + 0.5;
                    let bu = (u - 0.5) * bs + 0.5;
                    let bv = (v - 0.5) * bs + 0.5;
                    let dist = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt() * 2.0;
                    let sa = (1.0 - dist * ss).max(0.0);
                    let ba = (1.0 - dist * bs.abs()).max(0.0);
                    let sc = sample_bilinear_zero(&small_g, su, sv);
                    let bc = sample_bilinear_zero(&big_g, bu, bv);
                    base_px[(y * gw + x) as usize] = [
                        sc[0] * sa + bc[0] * ba,
                        sc[1] * sa + bc[1] * ba,
                        sc[2] * sa + bc[2] * ba,
                        sc[3] * sa + bc[3] * ba,
                    ];
                }
            }
            let cm = 1.0 - color_mod;
            let cmods = [
                [1.0, 1.0, 1.0, 1.0],
                [1.0, cm, cm, 1.0],
                [cm, cm, 1.0, 1.0],
                [cm, 1.0, cm, 1.0],
            ];
            let mut inp = ImageBuffer { width: gw, height: gh, pixels: base_px };
            let mut acc = vec![[0.0f32; 4]; (gw * gh) as usize];
            let offset = if iterations % 2 == 1 { 0.5 } else { 0.0 };
            for it in 1..iterations {
                let mut scales = [0.0f32; 4];
                for (i, slot) in scales.iter_mut().enumerate() {
                    let gi = (it * 4 + i as i32) as f32;
                    let prog = (gi + offset) / (iterations * 4) as f32;
                    let mut sc = 2.1 * (1.0 - prog);
                    if i % 2 == 1 {
                        sc = -0.99 / sc;
                    }
                    *slot = sc;
                }
                for y in 0..gh {
                    for x in 0..gw {
                        let u = (x as f32 + 0.5) / gw as f32;
                        let v = (y as f32 + 0.5) / gh as f32;
                        let dist = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt() * 2.0;
                        let mut gsum = [0.0f32; 4];
                        for i in 0..4 {
                            let sc = scales[i];
                            let su = (u - 0.5) * sc + 0.5;
                            let sv = (v - 0.5) * sc + 0.5;
                            let atten = (1.0 - dist * sc.abs()).max(0.0) * 0.25;
                            let col = sample_bilinear_zero(&inp, su, sv);
                            for ch in 0..4 {
                                gsum[ch] += col[ch] * atten * cmods[i][ch];
                            }
                        }
                        let idx = (y * gw + x) as usize;
                        acc[idx] = [
                            acc[idx][0] + gsum[0],
                            acc[idx][1] + gsum[1],
                            acc[idx][2] + gsum[2],
                            1.0,
                        ];
                    }
                }
                if it + 1 != iterations {
                    inp.pixels.copy_from_slice(&acc);
                }
            }
            ImageBuffer { width: gw, height: gh, pixels: acc }
        }
        GlareType::Bloom => {
            if bloom_chain_len < 2 {
                highlights.clone()
            } else {
                let mut chain = Vec::with_capacity(bloom_chain_len as usize);
                chain.push(highlights.clone());
                for i in 0..(bloom_chain_len - 1) as usize {
                    let next = bloom_downsample(&chain[i], i == 0);
                    chain.push(next);
                }
                for i in (1..chain.len()).rev() {
                    let low = chain.pop().unwrap();
                    bloom_upsample_add(&low, &mut chain[i - 1]);
                }
                chain.pop().unwrap()
            }
        }
        GlareType::FogGlow => {
            let kernel_size = gw.max(gh) as i32;
            let sp_w = next_even_humble(gw as i32 + kernel_size - 1);
            let sp_h = next_even_humble(gh as i32 + kernel_size - 1);
            let fov_deg = lerp_f32(180.0, 10.0, size.powf(1.0 / 3.0));
            let fov_per_px_deg = fov_deg.to_radians() / kernel_size as f32 * (180.0 / std::f32::consts::PI);
            let cx = sp_w / 2;
            let cy = sp_h / 2;
            let mut norm_sum = 0.0f64;
            for y in 0..sp_h {
                for x in 0..sp_w {
                    norm_sum += compute_fog_glow_kernel_value(x - cx, y - cy, fov_per_px_deg) as f64;
                }
            }
            let norm = norm_sum as f32;
            let (w, h) = (gw as i32, gh as i32);
            let mut out = vec![[0.0f32; 4]; (gw * gh) as usize];
            for oy in 0..h {
                for ox in 0..w {
                    let mut acc = [0.0f64; 3];
                    for iy in 0..h {
                        let dy = oy - iy;
                        for ix in 0..w {
                            let dx = ox - ix;
                            let kv = compute_fog_glow_kernel_value(dx, dy, fov_per_px_deg) / norm;
                            let p = highlights.pixels[(iy * w + ix) as usize];
                            acc[0] += p[0] as f64 * kv as f64;
                            acc[1] += p[1] as f64 * kv as f64;
                            acc[2] += p[2] as f64 * kv as f64;
                        }
                    }
                    let a = highlights.pixels[(oy * w + ox) as usize][3];
                    out[(oy * w + ox) as usize] = [acc[0] as f32, acc[1] as f32, acc[2] as f32, a];
                }
            }
            ImageBuffer { width: gw, height: gh, pixels: out }
        }
        GlareType::SunBeams => {
            let diag = ((gw as f32).powi(2) + (gh as f32).powi(2)).sqrt();
            let max_steps = (size * diag) as i32;
            if max_steps == 0 {
                highlights.clone()
            } else {
                let src = params.sun_position;
                let mut out = vec![[0.0f32; 4]; (gw * gh) as usize];
                for y in 0..gh {
                    for x in 0..gw {
                        let dx = x as f32 - src[0] * gw as f32;
                        let dy = y as f32 - src[1] * gh as f32;
                        let unbounded = (dx * dx + dy * dy).sqrt().max(1.0);
                        let steps = max_steps.min(unbounded as i32);
                        let u = (x as f32 + 0.5) / gw as f32;
                        let v = (y as f32 + 0.5) / gh as f32;
                        let step_x = (src[0] - u) / unbounded;
                        let step_y = (src[1] - v) / unbounded;
                        let mut acc_w = 0.0f32;
                        let mut acc_c = [0.0f32; 4];
                        let density = 1.0 - params.jitter.clamp(0.0, 1.0);
                        let offset = if density == 1.0 { 0.0 } else { crate::codex_filter::noise(x,y) };
                        for i in 0..=(steps as f32 * density) as i32 {
                            let fi = if density == 0.0 { 0.0 } else { (i as f32 + offset) / density };
                            let px = u + fi * step_x;
                            let py = v + fi * step_y;
                            if !(0.0..=1.0).contains(&px) || !(0.0..=1.0).contains(&py) {
                                break;
                            }
                            let sc = sample_bilinear_zero(&highlights, px, py);
                            let wt = (1.0 - fi / steps as f32).powi(2);
                            acc_w += wt;
                            for ch in 0..4 {
                                acc_c[ch] += sc[ch] * wt;
                            }
                        }
                        out[(y * gw + x) as usize] = if acc_w != 0.0 {
                            [acc_c[0] / acc_w, acc_c[1] / acc_w, acc_c[2] / acc_w, acc_c[3] / acc_w]
                        } else {
                            sample_bilinear_zero(&highlights, u, v)
                        };
                    }
                }
                ImageBuffer { width: gw, height: gh, pixels: out }
            }
        }
        GlareType::Kernel => match &params.kernel {
            None => highlights.clone(),
            Some(GlareKernel::Float { width: kw, height: kh, data }) => {
                if params.quality == GlareQuality::High {
                    blender_convolve_float(&highlights, *kw, *kh, data, true)?
                } else {
                    let k_img = ImageBuffer {
                        width: *kw,
                        height: *kh,
                        pixels: data.iter().map(|&v| [v, v, v, 1.0]).collect(),
                    };
                    let dw = (kw / q_factor).max(1);
                    let dh = (kh / q_factor).max(1);
                    let mut dk = Vec::with_capacity((dw * dh) as usize);
                    for y in 0..dh {
                        for x in 0..dw {
                            let u = (x as f32 + 0.5) / dw as f32;
                            let v = (y as f32 + 0.5) / dh as f32;
                            dk.push(sample_bilinear_ext(&k_img, u, v)[0]);
                        }
                    }
                    blender_convolve_float(&highlights, dw, dh, &dk, true)?
                }
            }
            Some(GlareKernel::Color(k_img)) => {
                if params.quality == GlareQuality::High {
                    blender_convolve_color(&highlights, k_img, true)?
                } else {
                    let dw = (k_img.width / q_factor).max(1);
                    let dh = (k_img.height / q_factor).max(1);
                    let mut dk = Vec::with_capacity((dw * dh) as usize);
                    for y in 0..dh {
                        for x in 0..dw {
                            let u = (x as f32 + 0.5) / dw as f32;
                            let v = (y as f32 + 0.5) / dh as f32;
                            dk.push(sample_bilinear_ext(k_img, u, v));
                        }
                    }
                    let d_img = ImageBuffer { width: dw, height: dh, pixels: dk };
                    blender_convolve_color(&highlights, &d_img, true)?
                }
            }
        },
    };

    // 3. Mix & upsampled Glare / Highlights outputs
    let mut img_out = vec![[0.0f32; 4]; (iw * ih) as usize];
    let mut glare_out = vec![[0.0f32; 4]; (iw * ih) as usize];
    let mut hl_out = vec![[0.0f32; 4]; (iw * ih) as usize];
    let same_size = gw == iw && gh == ih;
    for y in 0..ih {
        for x in 0..iw {
            let idx = (y * iw + x) as usize;
            let u = (x as f32 + 0.5) / iw as f32;
            let v = (y as f32 + 0.5) / ih as f32;
            let raw_g = sample_bilinear_ext(&glare_raw, u, v);
            let adj = adjust_glare_color(raw_g, saturation, corr_tint);
            let inp = img.pixels[idx].map(|c| c.max(0.0));
            img_out[idx] = [inp[0] + adj[0], inp[1] + adj[1], inp[2] + adj[2], inp[3]];
            glare_out[idx] = [adj[0], adj[1], adj[2], 1.0];
            hl_out[idx] = if same_size {
                highlights.pixels[idx]
            } else {
                sample_bilinear_ext(&highlights, u, v)
            };
        }
    }

    Ok(GlareOutput {
        image: ImageBuffer { width: iw, height: ih, pixels: img_out },
        glare: ImageBuffer { width: iw, height: ih, pixels: glare_out },
        highlights: ImageBuffer { width: iw, height: ih, pixels: hl_out },
    })
}

// ---------------------------------------------------------------------------
// 8. CompositorNodeDBlur (Directional Blur)
// ---------------------------------------------------------------------------

/// `CompositorNodeDBlur` (`node_composite_directional_blur.cc:128-230`).
pub fn blender_directional_blur(
    img: &ImageBuffer,
    samples: i32,
    center: [f32; 2],
    rotation_rad: f32,
    scale: f32,
    translation_amount: f32,
    translation_direction_rad: f32,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    if translation_amount == 0.0 && rotation_rad == 0.0 && scale == 1.0 {
        return Ok(img.clone());
    }
    let s = samples.clamp(1, 29);
    let wf = img.width as f32;
    let hf = img.height as f32;
    let diag = (wf * wf + hf * hf).sqrt();
    let upper = diag.ceil() as i32;
    let iters = (2i32 << (s - 1)).min(upper).max(1);
    let total_iters = iters + 1;
    let origin = [center[0] * wf, center[1] * hf];
    let t_amt = diag * translation_amount;
    let t_step = -t_amt / iters as f32;
    let c_dir = (-translation_direction_rad).cos();
    let s_dir = (-translation_direction_rad).sin();
    let delta_tx = c_dir * t_step;
    let delta_ty = s_dir * t_step;
    let delta_rot = rotation_rad / iters as f32;
    let delta_rsin = delta_rot.sin();
    let delta_rcos = delta_rot.cos();
    let delta_scale = (scale - 1.0) / iters as f32;

    let mut pixels = vec![[0.0f32; 4]; img.pixels.len()];
    for y in 0..img.height {
        for x in 0..img.width {
            let cx0 = x as f32 + 0.5;
            let cy0 = y as f32 + 0.5;
            let mut cur_sin = 0.0f32;
            let mut cur_cos = 1.0f32;
            let mut cur_scale = 1.0f32;
            let mut cur_tx = 0.0f32;
            let mut cur_ty = 0.0f32;
            let mut acc = [0.0f32; 4];
            for _ in 0..total_iters {
                let px = (cx0 - origin[0]) / cur_scale - cur_tx;
                let py = (cy0 - origin[1]) / cur_scale - cur_ty;
                // Row-vector multiply matching `v * float2x2((c, s), (-s, c))`
                let rx = px * cur_cos + py * cur_sin + origin[0];
                let ry = -px * cur_sin + py * cur_cos + origin[1];
                let col = sample_bilinear_zero(img, rx / wf, ry / hf);
                for ch in 0..4 {
                    acc[ch] += col[ch];
                }
                cur_scale += delta_scale;
                cur_tx += delta_tx;
                cur_ty += delta_ty;
                let ns = cur_sin * delta_rcos + cur_cos * delta_rsin;
                cur_cos = cur_cos * delta_rcos - cur_sin * delta_rsin;
                cur_sin = ns;
            }
            let inv = total_iters as f32;
            pixels[(y * img.width + x) as usize] = [acc[0] / inv, acc[1] / inv, acc[2] / inv, acc[3] / inv];
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

// ---------------------------------------------------------------------------
// 9. CompositorNodeDisplace
// ---------------------------------------------------------------------------

/// `CompositorNodeDisplace` (`node_composite_displace.cc:167-260`).
pub fn blender_displace(
    img: &ImageBuffer,
    displacement: &[[f32; 2]],
    interp: InterpMode,
    ext_x: ExtensionMode,
    ext_y: ExtensionMode,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    if displacement.len() != img.pixels.len() {
        return Err("Displace dimension mismatch".into());
    }
    let wf = img.width as f32;
    let hf = img.height as f32;
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for y in 0..img.height {
        for x in 0..img.width {
            let d = displacement[(y * img.width + x) as usize];
            let u = (x as f32 + 0.5) / wf - d[0] / wf;
            let v = (y as f32 + 0.5) / hf - d[1] / hf;
            if interp == InterpMode::Anisotropic {
                let coord = |a:u32,b:u32| {
                    let delta = displacement[(b.min(img.height-1)*img.width+a.min(img.width-1)) as usize];
                    [(a as f32+0.5)/wf-delta[0]/wf, (b as f32+0.5)/hf-delta[1]/hf]
                };
                let sub = |a:[f32;2],b:[f32;2]| [a[0]-b[0],a[1]-b[1]];
                let dx = sub(coord(x|1,y),coord(x & !1,y));
                let dy = sub(coord(x,y|1),coord(x,y & !1));
                pixels.push(crate::codex_filter::ewa(img,[u,v],[dx,dy],ext_x,ext_y));
            } else {
                pixels.push(sample_image(img, u, v, interp, ext_x, ext_y));
            }
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

// ---------------------------------------------------------------------------
// 10. CompositorNodeCornerPin
// ---------------------------------------------------------------------------

fn is_quad_convex_v2(v1: [f32; 2], v2: [f32; 2], v3: [f32; 2], v4: [f32; 2]) -> bool {
    // Matches `isect_seg_seg_v2(v1, v3, v2, v4) > 0` (`math_geom.cc:5542-5546`).
    let a = [v3[0] - v1[0], v3[1] - v1[1]];
    let b = [v4[0] - v2[0], v4[1] - v2[1]];
    let denom = a[0] * b[1] - a[1] * b[0];
    if denom == 0.0 {
        return false;
    }
    let c = [v2[0] - v1[0], v2[1] - v1[1]];
    let s = (c[0] * b[1] - c[1] * b[0]) / denom;
    let t = (c[0] * a[1] - c[1] * a[0]) / denom;
    (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)
}

fn invert_mat3_f64(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = m[1][2] * m[2][0] - m[1][0] * m[2][2];
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if det.abs() < 1e-18 {
        return None;
    }
    let inv_d = 1.0 / det;
    Some([
        [
            c00 * inv_d,
            (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * inv_d,
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv_d,
        ],
        [
            c01 * inv_d,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv_d,
            (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * inv_d,
        ],
        [
            c02 * inv_d,
            (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * inv_d,
            (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv_d,
        ],
    ])
}

/// Computes the 3x3 homography mapping `(LL, LR, UR, UL)` to `((0,0), (1,0), (1,1), (0,1))`.
fn homography_quad_to_unit(ll: [f32; 2], lr: [f32; 2], ur: [f32; 2], ul: [f32; 2]) -> [[f32; 3]; 3] {
    let (x0, y0) = (ll[0] as f64, ll[1] as f64);
    let (x1, y1) = (lr[0] as f64, lr[1] as f64);
    let (x2, y2) = (ur[0] as f64, ur[1] as f64);
    let (x3, y3) = (ul[0] as f64, ul[1] as f64);
    let dx1 = x1 - x2;
    let dy1 = y1 - y2;
    let dx2 = x3 - x2;
    let dy2 = y3 - y2;
    let sx = x0 - x1 + x2 - x3;
    let sy = y0 - y1 + y2 - y3;
    let denom = dx1 * dy2 - dx2 * dy1;
    if denom.abs() < 1e-18 {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    }
    let g = (sx * dy2 - dx2 * sy) / denom;
    let h = (dx1 * sy - sx * dy1) / denom;
    let unit_to_quad = [
        [x1 - x0 + g * x1, x3 - x0 + h * x3, x0],
        [y1 - y0 + g * y1, y3 - y0 + h * y3, y0],
        [g, h, 1.0],
    ];
    let Some(inv) = invert_mat3_f64(unit_to_quad) else {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    };
    let s = if inv[2][2].abs() > 1e-18 { 1.0 / inv[2][2] } else { 1.0 };
    [
        [(inv[0][0] * s) as f32, (inv[0][1] * s) as f32, (inv[0][2] * s) as f32],
        [(inv[1][0] * s) as f32, (inv[1][1] * s) as f32, (inv[1][2] * s) as f32],
        [(inv[2][0] * s) as f32, (inv[2][1] * s) as f32, (inv[2][2] * s) as f32],
    ]
}

/// `CompositorNodeCornerPin` (`node_composite_corner_pin.cc:100-340`).
/// Returns `(warped_image, aa_plane_mask)`.
pub fn blender_corner_pin(
    img: &ImageBuffer,
    lower_left: [f32; 2],
    lower_right: [f32; 2],
    upper_right: [f32; 2],
    upper_left: [f32; 2],
    interp: InterpMode,
    ext_x: ExtensionMode,
    ext_y: ExtensionMode,
) -> Result<(ImageBuffer, ImageBuffer), String> {
    check_image(img)?;
    let (w, h) = (img.width, img.height);
    if !is_quad_convex_v2(lower_left, lower_right, upper_right, upper_left) {
        return Ok((img.clone(), ImageBuffer::solid(w, h, [1.0, 1.0, 1.0, 1.0])));
    }
    let hm = homography_quad_to_unit(lower_left, lower_right, upper_right, upper_left);
    let is_id = hm == [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    if is_id {
        return Ok((img.clone(), ImageBuffer::solid(w, h, [1.0, 1.0, 1.0, 1.0])));
    }
    let is_x_clip = ext_x == ExtensionMode::Clip;
    let is_y_clip = ext_y == ExtensionMode::Clip;
    let wf = w as f32;
    let hf = h as f32;
    let mut mask_px = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / wf;
            let v = (y as f32 + 0.5) / hf;
            let tz = hm[2][0] * u + hm[2][1] * v + hm[2][2];
            if tz == 0.0 {
                mask_px.push([0.0, 0.0, 0.0, 1.0]);
                continue;
            }
            let pu = (hm[0][0] * u + hm[0][1] * v + hm[0][2]) / tz;
            let pv = (hm[1][0] * u + hm[1][1] * v + hm[1][2]) / tz;
            let in_x = (0.0..=1.0).contains(&pu) || !is_x_clip;
            let in_y = (0.0..=1.0).contains(&pv) || !is_y_clip;
            let m = if in_x && in_y { 1.0 } else { 0.0 };
            mask_px.push([m, m, m, 1.0]);
        }
    }
    let raw_mask = ImageBuffer { width: w, height: h, pixels: mask_px };
    let aa_mask = smaa_float(&raw_mask);
    let mut out_px = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / wf;
            let v = (y as f32 + 0.5) / hf;
            let tz = hm[2][0] * u + hm[2][1] * v + hm[2][2];
            if tz == 0.0 {
                out_px.push([0.0; 4]);
                continue;
            }
            let pu = (hm[0][0] * u + hm[0][1] * v + hm[0][2]) / tz;
            let pv = (hm[1][0] * u + hm[1][1] * v + hm[1][2]) / tz;
            let col = if interp == InterpMode::Anisotropic {
                let grad = |i:usize, dim:f32| std::array::from_fn(|j| {
                    let t = hm[j][0]*u + hm[j][1]*v + hm[j][2];
                    (hm[j][i]*tz - t*hm[2][i])/(tz*tz*dim)
                });
                crate::codex_filter::ewa(img,[pu,pv],[grad(0,wf),grad(1,hf)],ExtensionMode::Extend,ExtensionMode::Extend)
            } else { sample_image(img, pu, pv, interp, ext_x, ext_y) };
            let m = aa_mask.pixels[(y * w + x) as usize][0];
            out_px.push([col[0] * m, col[1] * m, col[2] * m, col[3] * m]);
        }
    }
    Ok((ImageBuffer { width: w, height: h, pixels: out_px }, aa_mask))
}

// ---------------------------------------------------------------------------
// 11. CompositorNodeInpaint
// ---------------------------------------------------------------------------

fn variable_gauss_pass(input: &ImageBuffer, radius_map: &[f32], weights: &[f32], is_vertical: bool) -> ImageBuffer {
    let w = input.width as i32;
    let h = input.height as i32;
    let w_len = weights.len() as i32;
    let sample_w = |u: f32| -> f32 {
        let tx = u * w_len as f32 - 0.5;
        let tf = tx.floor();
        let x1 = (tf as i32).clamp(0, w_len - 1);
        let x2 = (tf as i32 + 1).clamp(0, w_len - 1);
        let fx = tx - tf;
        weights[x1 as usize] * (1.0 - fx) + weights[x2 as usize] * fx
    };
    let mut out = vec![[0.0f32; 4]; input.pixels.len()];
    // Input has size (w, h); output is transposed (h, w).
    for y in 0..h {
        for x in 0..w {
            let mut acc_c = [0.0f32; 4];
            let cw = weights[0];
            let cc = input.pixels[(y * w + x) as usize];
            for ch in 0..4 {
                acc_c[ch] += cc[ch] * cw;
            }
            let mut acc_w = cw;
            let r_idx = if is_vertical { x * h + y } else { y * w + x } as usize;
            let rad = radius_map[r_idx] as i32;
            for i in 1..=rad {
                let wt = sample_w((i as f32 + 0.5) / (rad + 1) as f32);
                let p1 = load_ext(input, x + i, y);
                let p2 = load_ext(input, x - i, y);
                for ch in 0..4 {
                    acc_c[ch] += (p1[ch] + p2[ch]) * wt;
                }
                acc_w += wt * 2.0;
            }
            out[(x * h + y) as usize] = [acc_c[0] / acc_w, acc_c[1] / acc_w, acc_c[2] / acc_w, acc_c[3] / acc_w];
        }
    }
    ImageBuffer { width: input.height, height: input.width, pixels: out }
}

/// `CompositorNodeInpaint` (`node_composite_inpaint.cc:43-346`).
pub fn blender_inpaint(img: &ImageBuffer, size: i32) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let max_dist = size.max(0);
    if max_dist == 0 {
        return Ok(img.clone());
    }
    let (w, h) = (img.width as i32, img.height as i32);
    let n = img.pixels.len();
    let mut seeds = vec![[-1i32, -1i32]; n];
    for y in 0..h {
        for x in 0..w {
            if img.pixels[(y * w + x) as usize][3] != 1.0 {
                continue;
            }
            let mut has_trans = false;
            'outer: for j in -1..=1 {
                for i in -1..=1 {
                    if i == 0 && j == 0 {
                        continue;
                    }
                    if load_ext(img, x + i, y + j)[3] < 1.0 {
                        has_trans = true;
                        break 'outer;
                    }
                }
            }
            if has_trans {
                seeds[(y * w + x) as usize] = [x, y];
            }
        }
    }
    let flooded = run_jfa(&seeds, w, h);
    let mut filled_px = vec![[0.0f32; 4]; n];
    let mut dist_map = vec![0.0f32; n];
    let mut rad_map = vec![0.0f32; n];
    let sqrt2 = std::f32::consts::SQRT_2;
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            let col = img.pixels[idx];
            if col[3] == 1.0 {
                filled_px[idx] = col;
                continue;
            }
            let b = flooded[idx];
            let dx = x as f32 - b[0] as f32;
            let dy = y as f32 - b[1] as f32;
            let dist = (dx * dx + dy * dy).sqrt();
            dist_map[idx] = dist;
            let blur_win = (max_dist as f32).min(dist) / sqrt2;
            rad_map[idx] = if dist > max_dist as f32 * 2.0 { 0.0 } else { blur_win };
            let b_col = load_ext(img, b[0], b[1]);
            filled_px[idx] = lerp_rgba(b_col, col, col[3]);
        }
    }
    let filled = ImageBuffer { width: img.width, height: img.height, pixels: filled_px };
    let weights = symmetric_separable_weights(BlurType::Gauss, max_dist as f32);
    let horiz = variable_gauss_pass(&filled, &rad_map, &weights, false);
    let smoothed = variable_gauss_pass(&horiz, &rad_map, &weights, true);

    let mut out_px = Vec::with_capacity(n);
    for idx in 0..n {
        let col = img.pixels[idx];
        if col[3] == 1.0 || dist_map[idx] > max_dist as f32 {
            out_px.push(col);
        } else {
            let sm = smoothed.pixels[idx];
            out_px.push([
                lerp_f32(sm[0], col[0], col[3]),
                lerp_f32(sm[1], col[1], col[3]),
                lerp_f32(sm[2], col[2], col[3]),
                1.0,
            ]);
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels: out_px })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_w271_d_smoke() {
        let b = blender_blank_image(4, 3, [0.2, 0.3, 0.4, 1.0]).unwrap();
        assert_eq!(b.pixels.len(), 12);
        let r = blender_rgb(2, 2, [0.5, 0.6, 0.7, 1.0]).unwrap();
        assert_eq!(r.pixels[0], [0.5, 0.6, 0.7, 1.0]);
        let stats = blender_levels(&b, LevelsChannel::Red).unwrap();
        assert!((stats.mean - 0.2).abs() < 1e-6);
        assert!(stats.std_dev.abs() < 1e-6);
        let mid = CurveMapping::mid8_points();
        let hc = CurveMapping::for_hue_correct(&mid, &mid, &mid);
        let out = blender_hue_correct(&b, &hc, 1.0).unwrap();
        assert!((out.pixels[0][0] - 0.2).abs() < 1e-5);
        let g = blender_glare(&b, &GlareParams { glare_type: GlareType::Bloom, ..Default::default() }).unwrap();
        assert_eq!(g.image.pixels.len(), 12);
        let db = blender_directional_blur(&b, 2, [0.5, 0.5], 0.1, 1.1, 0.2, 0.3).unwrap();
        assert_eq!(db.pixels.len(), 12);
        let cp = blender_corner_pin(&b, [0.1, 0.1], [0.9, 0.0], [0.8, 0.9], [0.0, 0.8], InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip).unwrap();
        assert_eq!(cp.0.pixels.len(), 12);
        let mut hole = ImageBuffer::solid(6, 6, [0.8, 0.2, 0.1, 1.0]);
        hole.pixels[14] = [0.0, 0.0, 0.0, 0.0];
        let inp = blender_inpaint(&hole, 2).unwrap();
        assert!((inp.pixels[14][0] - 0.8).abs() < 1e-5);
        assert!((inp.pixels[14][3] - 1.0).abs() < 1e-6);
    }
}

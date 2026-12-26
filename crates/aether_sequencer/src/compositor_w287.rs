//! Blender 5.2.2 LTS Video Sequence Editor (VSE) pixel compositing, blend modes,
//! strip transform, and `SpeedEffectStrip` time remapping.
//!
//! Reference sources (read-only in `upstream/blender/`):
//! - `source/blender/sequencer/intern/effects/effect_blend.cc`
//! - `source/blender/sequencer/intern/effects/effect_cross.cc`
//! - `source/blender/sequencer/intern/effects/effect_add_sub_mul.cc`
//! - `source/blender/sequencer/intern/effects/effect_speed.cc`
//! - `source/blender/sequencer/intern/render.cc` (`calc_strip_transform_matrix`, `seq_must_swap_input_in_blend_mode`)
//! - `source/blender/blenlib/intern/math_color_blend_inline.cc`

use serde::{Deserialize, Serialize};

/// All requested VSE blend modes (18 match Blender 5.2.2 LTS `STRIP_BLEND_*` RNA directly;
/// `OverDrop` is legacy pre-5.0 and falls back to premultiplied `AlphaOver` semantics).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VseBlendMode {
    Replace,
    Cross,
    AlphaOver,
    AlphaUnder,
    Add,
    Subtract,
    Multiply,
    OverDrop,
    GammaCross,
    Darken,
    Lighten,
    Screen,
    Overlay,
    SoftLight,
    HardLight,
    ColorBurn,
    LinearBurn,
    Difference,
    Exclusion,
}

/// Strip transform filter matching `render.cc::get_auto_filter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransformFilter {
    #[default]
    Auto,
    Nearest,
    Bilinear,
}

/// 2D strip transform matching Blender `StripTransform` (bottom-left `(0, 0)` pixel convention).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StripTransform {
    pub offset_x: f32,
    pub offset_y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotation_rad: f32,
    /// Normalized origin in `[0, 1]` (Blender default `(0.5, 0.5)`).
    pub origin_x: f32,
    pub origin_y: f32,
    pub filter: TransformFilter,
}

impl Default for StripTransform {
    fn default() -> Self {
        Self {
            offset_x: 0.0,
            offset_y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_rad: 0.0,
            origin_x: 0.5,
            origin_y: 0.5,
            filter: TransformFilter::Auto,
        }
    }
}

impl StripTransform {
    pub fn is_identity(&self) -> bool {
        self.offset_x == 0.0
            && self.offset_y == 0.0
            && self.scale_x == 1.0
            && self.scale_y == 1.0
            && self.rotation_rad == 0.0
    }

    fn effective_filter(&self) -> TransformFilter {
        match self.filter {
            TransformFilter::Nearest => TransformFilter::Nearest,
            TransformFilter::Bilinear => TransformFilter::Bilinear,
            TransformFilter::Auto => {
                let sx = self.scale_x.abs();
                let sy = self.scale_y.abs();
                if sx == 1.0
                    && sy == 1.0
                    && self.offset_x.round() == self.offset_x
                    && self.offset_y.round() == self.offset_y
                    && self.rotation_rad == 0.0
                {
                    TransformFilter::Nearest
                } else {
                    TransformFilter::Bilinear
                }
            }
        }
    }

    /// Map an output canvas pixel `(ox + 0.5, oy + 0.5)` back to input image coordinates,
    /// inverting `render.cc::calc_strip_transform_matrix` (`center_in_canvas * user_transforms * center_image`).
    fn inverse_map(&self, out_x: f32, out_y: f32, in_w: usize, in_h: usize, out_w: usize, out_h: usize) -> Option<(f32, f32)> {
        if self.scale_x.abs() < 1e-12 || self.scale_y.abs() < 1e-12 {
            return None;
        }
        let in_wf = in_w as f32;
        let in_hf = in_h as f32;
        let out_wf = out_w as f32;
        let out_hf = out_h as f32;
        // Center of canvas (matching render.cc:446-447 integer center offset for untransformed parity).
        let cx_out = in_wf * 0.5 + ((out_w as i32 - in_w as i32) / 2) as f32;
        let cy_out = in_hf * 0.5 + ((out_h as i32 - in_h as i32) / 2) as f32;
        // Origin mapped into centered image coordinates.
        let ox = in_wf * (self.origin_x - 0.5);
        let oy = in_hf * (self.origin_y - 0.5);
        // Step 1: undo center_in_canvas, origin offset, and translation.
        let px = out_x - cx_out - ox - self.offset_x;
        let py = out_y - cy_out - oy - self.offset_y;
        // Step 2: undo rotation (Blender positive rotation is CCW).
        let (s, c) = self.rotation_rad.sin_cos();
        let rx = c * px + s * py;
        let ry = -s * px + c * py;
        // Step 3: undo scale, restore origin offset, undo center_image.
        let _ = (out_wf, out_hf);
        let sx = rx / self.scale_x + ox + in_wf * 0.5;
        let sy = ry / self.scale_y + oy + in_hf * 0.5;
        Some((sx, sy))
    }

    /// Forward-map source image corner `(ix, iy)` to output canvas coordinates
    /// matching `render.cc::calc_strip_transform_matrix`.
    fn forward_map(&self, ix: f32, iy: f32, in_w: usize, in_h: usize, out_w: usize, out_h: usize) -> [f32; 2] {
        let in_wf = in_w as f32;
        let in_hf = in_h as f32;
        let cx_out = in_wf * 0.5 + ((out_w as i32 - in_w as i32) / 2) as f32;
        let cy_out = in_hf * 0.5 + ((out_h as i32 - in_h as i32) / 2) as f32;
        let ox = in_wf * (self.origin_x - 0.5);
        let oy = in_hf * (self.origin_y - 0.5);
        let sx = (ix - in_wf * 0.5 - ox) * self.scale_x;
        let sy = (iy - in_hf * 0.5 - oy) * self.scale_y;
        let (s, c) = self.rotation_rad.sin_cos();
        let rx = c * sx - s * sy;
        let ry = s * sx + c * sy;
        [rx + ox + cx_out + self.offset_x, ry + oy + cy_out + self.offset_y]
    }
}

/// Coverage helper matching `source/blender/imbuf/intern/transform.cc:372-391`.
fn edge_aa_coverage(pos: [f32; 2], ipos: [i32; 2], delta: [f32; 2], is_steep: bool) -> f32 {
    let mut cov = if is_steep {
        let c = (ipos[0] as f32 - pos[0]).abs();
        if delta[1] < 0.0 { 1.0 - c } else { c }
    } else {
        let c = (ipos[1] as f32 - pos[1]).abs();
        if delta[0] > 0.0 { 1.0 - c } else { c }
    };
    cov = cov.clamp(0.0, 1.0);
    cov * cov
}

/// Edge AA pass matching `source/blender/imbuf/intern/transform.cc:394-455`.
fn apply_edge_aa_f32(out: &mut ImageBufferF32, tr: &StripTransform, in_w: usize, in_h: usize) {
    let w = in_w as f32;
    let h = in_h as f32;
    let corners = [
        tr.forward_map(0.0, 0.0, in_w, in_h, out.width, out.height),
        tr.forward_map(w, 0.0, in_w, in_h, out.width, out.height),
        tr.forward_map(w, h, in_w, in_h, out.width, out.height),
        tr.forward_map(0.0, h, in_w, in_h, out.width, out.height),
    ];
    for line_idx in 0..4 {
        let pt_a = corners[line_idx];
        let pt_b = corners[(line_idx + 1) & 3];
        let mut dx = pt_b[0] - pt_a[0];
        let mut dy = pt_b[1] - pt_a[1];
        let adx = dx.abs();
        let ady = dy.abs();
        let length = adx.max(ady);
        if length < 1.0 {
            continue;
        }
        let is_steep = length == ady;
        const NO_ROTATION: f32 = 1.0e-6;
        const NO_AA_CONTRIB: f32 = 1.0e-2;
        if is_steep {
            if adx < NO_ROTATION && (pt_a[0] - pt_a[0].round()).abs() < NO_AA_CONTRIB {
                continue;
            }
        } else if ady < NO_ROTATION && (pt_a[1] - pt_a[1].round()).abs() < NO_AA_CONTRIB {
            continue;
        }
        dx /= length;
        dy /= length;
        let steps = length.ceil() as i32;
        for i in 0..steps {
            if (i as f32) >= length {
                break;
            }
            let pos = [pt_a[0] + i as f32 * dx, pt_a[1] + i as f32 * dy];
            let ipos = [pos[0] as i32, pos[1] as i32];
            if ipos[0] >= 0 && ipos[0] < out.width as i32 && ipos[1] >= 0 && ipos[1] < out.height as i32 {
                let cov = edge_aa_coverage(pos, ipos, [dx, dy], is_steep);
                let px = &mut out.pixels[ipos[1] as usize * out.width + ipos[0] as usize];
                for c in 0..4 {
                    px[c] *= cov;
                }
            }
        }
    }
}

/// Premultiplied RGBA float32 image buffer, row-major bottom-to-top (matching Blender `ImBuf` float).
#[derive(Debug, Clone, PartialEq)]
pub struct ImageBufferF32 {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f32; 4]>,
}

impl ImageBufferF32 {
    pub fn filled(width: usize, height: usize, rgba: [f32; 4]) -> Self {
        Self {
            width,
            height,
            pixels: vec![rgba; width * height],
        }
    }

    pub fn from_straight(width: usize, height: usize, straight: &[[f32; 4]]) -> Self {
        assert_eq!(straight.len(), width * height);
        let pixels = straight
            .iter()
            .map(|&[r, g, b, a]| [r * a, g * a, b * a, a])
            .collect();
        Self { width, height, pixels }
    }

    pub fn transform(&self, out_w: usize, out_h: usize, tr: &StripTransform) -> Self {
        if tr.is_identity() && self.width == out_w && self.height == out_h {
            return self.clone();
        }
        let mut out = Self::filled(out_w, out_h, [0.0; 4]);
        let filter = tr.effective_filter();
        for y in 0..out_h {
            for x in 0..out_w {
                let Some((sx, sy)) = tr.inverse_map(x as f32 + 0.5, y as f32 + 0.5, self.width, self.height, out_w, out_h) else {
                    continue;
                };
                out.pixels[y * out_w + x] = match filter {
                    TransformFilter::Nearest | TransformFilter::Auto => {
                        let ix = sx.floor() as isize;
                        let iy = sy.floor() as isize;
                        if ix >= 0 && iy >= 0 && (ix as usize) < self.width && (iy as usize) < self.height {
                            self.pixels[iy as usize * self.width + ix as usize]
                        } else {
                            [0.0; 4]
                        }
                    }
                    TransformFilter::Bilinear => sample_bilinear_f32(self, sx - 0.5, sy - 0.5),
                };
            }
        }
        if matches!(filter, TransformFilter::Bilinear) {
            apply_edge_aa_f32(&mut out, tr, self.width, self.height);
        }
        out
    }
}

fn sample_bilinear_f32(img: &ImageBufferF32, u: f32, v: f32) -> [f32; 4] {
    if u < -0.5 || v < -0.5 || u > img.width as f32 - 0.5 || v > img.height as f32 - 0.5 {
        return [0.0; 4];
    }
    let x0 = u.floor() as isize;
    let y0 = v.floor() as isize;
    let fx = u - x0 as f32;
    let fy = v - y0 as f32;
    // Clamp border taps to `[0, w-1] x [0, h-1]` matching `transform.cc` (`edge_aa` handles outer AA).
    let get = |x: isize, y: isize| -> [f32; 4] {
        let cx = x.clamp(0, img.width.saturating_sub(1) as isize) as usize;
        let cy = y.clamp(0, img.height.saturating_sub(1) as isize) as usize;
        img.pixels[cy * img.width + cx]
    };
    let p00 = get(x0, y0);
    let p10 = get(x0 + 1, y0);
    let p01 = get(x0, y0 + 1);
    let p11 = get(x0 + 1, y0 + 1);
    std::array::from_fn(|c| {
        let top = p00[c] * (1.0 - fx) + p10[c] * fx;
        let bot = p01[c] * (1.0 - fx) + p11[c] * fx;
        top * (1.0 - fy) + bot * fy
    })
}

/// Straight RGBA u8 image buffer, row-major bottom-to-top (matching Blender `ImBuf` byte).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageBufferU8 {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

impl ImageBufferU8 {
    pub fn filled(width: usize, height: usize, rgba: [u8; 4]) -> Self {
        Self {
            width,
            height,
            pixels: vec![rgba; width * height],
        }
    }

    pub fn transform(&self, out_w: usize, out_h: usize, tr: &StripTransform) -> Self {
        if tr.is_identity() && self.width == out_w && self.height == out_h {
            return self.clone();
        }
        let mut out = Self::filled(out_w, out_h, [0; 4]);
        let filter = tr.effective_filter();
        for y in 0..out_h {
            for x in 0..out_w {
                let Some((sx, sy)) = tr.inverse_map(x as f32 + 0.5, y as f32 + 0.5, self.width, self.height, out_w, out_h) else {
                    continue;
                };
                out.pixels[y * out_w + x] = match filter {
                    TransformFilter::Nearest | TransformFilter::Auto => {
                        let ix = sx.floor() as isize;
                        let iy = sy.floor() as isize;
                        if ix >= 0 && iy >= 0 && (ix as usize) < self.width && (iy as usize) < self.height {
                            self.pixels[iy as usize * self.width + ix as usize]
                        } else {
                            [0; 4]
                        }
                    }
                    TransformFilter::Bilinear => {
                        let u = sx - 0.5;
                        let v = sy - 0.5;
                        if u < -0.5 || v < -0.5 || u > self.width as f32 - 0.5 || v > self.height as f32 - 0.5 {
                            [0; 4]
                        } else {
                            let x0 = u.floor() as isize;
                            let y0 = v.floor() as isize;
                            let fx = u - x0 as f32;
                            let fy = v - y0 as f32;
                            let get = |x: isize, y: isize| -> [f32; 4] {
                                let cx = x.clamp(0, self.width.saturating_sub(1) as isize) as usize;
                                let cy = y.clamp(0, self.height.saturating_sub(1) as isize) as usize;
                                load_premul_u8(self.pixels[cy * self.width + cx])
                            };
                            let p00 = get(x0, y0);
                            let p10 = get(x0 + 1, y0);
                            let p01 = get(x0, y0 + 1);
                            let p11 = get(x0 + 1, y0 + 1);
                            let p = std::array::from_fn(|c| {
                                let top = p00[c] * (1.0 - fx) + p10[c] * fx;
                                let bot = p01[c] * (1.0 - fx) + p11[c] * fx;
                                top * (1.0 - fy) + bot * fy
                            });
                            store_premul_u8(p)
                        }
                    }
                };
            }
        }
        out
    }
}

/// Render layer for stack compositing.
#[derive(Debug, Clone)]
pub struct VseLayerF32 {
    pub image: ImageBufferF32,
    pub blend_mode: VseBlendMode,
    /// `blend_alpha` in `[0.0, 1.0]`.
    pub blend_alpha: f32,
    pub transform: StripTransform,
    pub muted: bool,
}

/// Render layer for 8-bit straight-alpha stack compositing.
#[derive(Debug, Clone)]
pub struct VseLayerU8 {
    pub image: ImageBufferU8,
    pub blend_mode: VseBlendMode,
    pub blend_alpha: f32,
    pub transform: StripTransform,
    pub muted: bool,
}

/// Composite layers bottom-to-top matching `render.cc::seq_render_strip_stack`.
pub fn composite_stack_float(out_w: usize, out_h: usize, layers: &[VseLayerF32]) -> ImageBufferF32 {
    let mut dst = ImageBufferF32::filled(out_w, out_h, [0.0; 4]);
    let mut have_any = false;
    for layer in layers {
        if layer.muted {
            continue;
        }
        let fac = layer.blend_alpha.clamp(0.0, 1.0);
        let top = layer.image.transform(out_w, out_h, &layer.transform);
        if layer.blend_mode == VseBlendMode::Replace {
            // `render.cc:360-361`: `mul *= blend_opacity / 100.0` scales RGB only (preserving alpha
            // unless `SEQ_MULTIPLY_ALPHA` is set).
            for (d, &t) in dst.pixels.iter_mut().zip(&top.pixels) {
                *d = [t[0] * fac, t[1] * fac, t[2] * fac, t[3]];
            }
            have_any = true;
            continue;
        }
        if !have_any && matches!(layer.blend_mode, VseBlendMode::AlphaOver | VseBlendMode::OverDrop) {
            if fac >= 1.0 {
                dst = top;
            } else {
                for (d, &t) in dst.pixels.iter_mut().zip(&top.pixels) {
                    *d = [t[0] * fac, t[1] * fac, t[2] * fac, t[3] * fac];
                }
            }
            have_any = true;
            continue;
        }
        for (d, &t) in dst.pixels.iter_mut().zip(&top.pixels) {
            *d = blend_pixel_float(layer.blend_mode, fac, *d, t);
        }
        have_any = true;
    }
    dst
}

/// Composite byte layers bottom-to-top matching `render.cc::seq_render_strip_stack`.
pub fn composite_stack_byte(out_w: usize, out_h: usize, layers: &[VseLayerU8]) -> ImageBufferU8 {
    let mut dst = ImageBufferU8::filled(out_w, out_h, [0; 4]);
    let mut have_any = false;
    for layer in layers {
        if layer.muted {
            continue;
        }
        let fac = layer.blend_alpha.clamp(0.0, 1.0);
        let top = layer.image.transform(out_w, out_h, &layer.transform);
        if layer.blend_mode == VseBlendMode::Replace {
            if fac >= 1.0 {
                dst = top;
            } else {
                for (d, &t) in dst.pixels.iter_mut().zip(&top.pixels) {
                    *d = [
                        (t[0] as f32 * fac) as u8,
                        (t[1] as f32 * fac) as u8,
                        (t[2] as f32 * fac) as u8,
                        t[3],
                    ];
                }
            }
            have_any = true;
            continue;
        }
        if !have_any && matches!(layer.blend_mode, VseBlendMode::AlphaOver | VseBlendMode::OverDrop) {
            if fac >= 1.0 {
                dst = top;
            } else {
                for (d, &t) in dst.pixels.iter_mut().zip(&top.pixels) {
                    let p = load_premul_u8(t);
                    *d = store_premul_u8([p[0] * fac, p[1] * fac, p[2] * fac, p[3] * fac]);
                }
            }
            have_any = true;
            continue;
        }
        for (d, &t) in dst.pixels.iter_mut().zip(&top.pixels) {
            *d = blend_pixel_byte(layer.blend_mode, fac, *d, t);
        }
        have_any = true;
    }
    dst
}

fn gamma_correct(c: f32) -> f32 {
    if c < 0.0 { -(c * c) } else { c * c }
}

fn inv_gamma_correct(c: f32) -> f32 {
    if c < 0.0 { -(-c).sqrt() } else { c.sqrt() }
}

fn load_premul_u8(p: [u8; 4]) -> [f32; 4] {
    let a = p[3] as f32 * (1.0 / 255.0);
    [
        p[0] as f32 * (1.0 / 255.0) * a,
        p[1] as f32 * (1.0 / 255.0) * a,
        p[2] as f32 * (1.0 / 255.0) * a,
        a,
    ]
}

fn store_premul_u8(p: [f32; 4]) -> [u8; 4] {
    let a = p[3].clamp(0.0, 1.0);
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8;
    if a <= 0.0 {
        return [0, 0, 0, 0];
    }
    let inv_a = 1.0 / a;
    [to_u8(p[0] * inv_a), to_u8(p[1] * inv_a), to_u8(p[2] * inv_a), to_u8(a)]
}

#[inline]
fn divide_round_i(a: i32, b: i32) -> i32 {
    // Blender math_base_inline.h::divide_round_i
    if a >= 0 {
        (a + b / 2) / b
    } else {
        (a - b / 2) / b
    }
}

/// Blend one premultiplied float32 pixel (`bottom` = stack below, `top` = current strip, `fac` = `blend_alpha`).
pub fn blend_pixel_float(mode: VseBlendMode, fac: f32, bottom: [f32; 4], top: [f32; 4]) -> [f32; 4] {
    let fac = fac.clamp(0.0, 1.0);
    if matches!(mode, VseBlendMode::Replace) {
        return [top[0] * fac, top[1] * fac, top[2] * fac, top[3]];
    }
    if fac <= 0.0 {
        return bottom;
    }
    match mode {
        VseBlendMode::Replace => unreachable!(),
        // `render.cc:1767`: AlphaOver swaps inputs -> src1=top, src2=bottom
        VseBlendMode::AlphaOver | VseBlendMode::OverDrop => {
            if fac == 1.0 && top[3] >= 1.0 {
                return top;
            }
            let mfac = 1.0 - fac * top[3];
            std::array::from_fn(|c| fac * top[c] + mfac * bottom[c])
        }
        // `render.cc:1767`: AlphaUnder swaps inputs -> src1=top, src2=bottom
        VseBlendMode::AlphaUnder => {
            if bottom[3] <= 0.0 && fac >= 1.0 {
                return top;
            }
            if bottom[3] >= 1.0 {
                return bottom;
            }
            let mfac = fac * (1.0 - bottom[3]);
            std::array::from_fn(|c| mfac * top[c] + bottom[c])
        }
        VseBlendMode::Cross => {
            if fac >= 1.0 {
                return top;
            }
            let mfac = 1.0 - fac;
            std::array::from_fn(|c| mfac * bottom[c] + fac * top[c])
        }
        VseBlendMode::GammaCross => {
            if fac >= 1.0 {
                return top;
            }
            let mfac = 1.0 - fac;
            std::array::from_fn(|c| {
                gamma_correct(mfac * inv_gamma_correct(bottom[c]) + fac * inv_gamma_correct(top[c]))
            })
        }
        VseBlendMode::Add => {
            let f = (1.0 - bottom[3] * (1.0 - fac)) * top[3];
            [
                bottom[0] + f * top[0],
                bottom[1] + f * top[1],
                bottom[2] + f * top[2],
                bottom[3],
            ]
        }
        VseBlendMode::Subtract => {
            let f = (1.0 - bottom[3] * (1.0 - fac)) * top[3];
            [
                (bottom[0] - f * top[0]).max(0.0),
                (bottom[1] - f * top[1]).max(0.0),
                (bottom[2] - f * top[2]).max(0.0),
                bottom[3],
            ]
        }
        VseBlendMode::Multiply => {
            std::array::from_fn(|c| bottom[c] + fac * bottom[c] * (top[c] - 1.0))
        }
        // `effect_blend.cc::apply_blend_function`: t = top[3] * fac; dst[3] = bottom[3]
        _ => {
            let t = top[3] * fac;
            if t == 0.0 {
                return bottom;
            }
            let mt = 1.0 - t;
            let mut out = bottom;
            for c in 0..3 {
                let s1 = bottom[c];
                let s2 = top[c];
                out[c] = match mode {
                    VseBlendMode::Darken => {
                        let map_a = bottom[3] / t;
                        mt * s1 + t * s1.min(s2 * map_a)
                    }
                    VseBlendMode::Lighten => {
                        let map_a = bottom[3] / t;
                        mt * s1 + t * s1.max(s2 * map_a)
                    }
                    VseBlendMode::Screen => {
                        let temp = (1.0 - (1.0 - s1) * (1.0 - s2)).max(0.0);
                        temp * t + s1 * mt
                    }
                    VseBlendMode::Overlay => {
                        let temp = if s1 > 0.5 {
                            1.0 - (1.0 - 2.0 * (s1 - 0.5)) * (1.0 - s2)
                        } else {
                            2.0 * s1 * s2
                        };
                        (temp * t + s1 * mt).min(1.0)
                    }
                    VseBlendMode::SoftLight => {
                        let screen = 1.0 - (1.0 - s1) * (1.0 - s2);
                        let soft = ((1.0 - s1) * s2 + screen) * s1;
                        s1 * mt + soft * t
                    }
                    VseBlendMode::HardLight => {
                        let temp = if s2 > 0.5 {
                            1.0 - (1.0 - 2.0 * (s2 - 0.5)) * (1.0 - s1)
                        } else {
                            2.0 * s2 * s1
                        };
                        (temp * t + s1 * mt).min(1.0)
                    }
                    VseBlendMode::ColorBurn => {
                        let temp = if s2 == 0.0 {
                            0.0
                        } else {
                            (1.0 - ((1.0 - s1) / s2)).max(0.0)
                        };
                        temp * t + s1 * mt
                    }
                    VseBlendMode::LinearBurn => {
                        let temp = (s1 + s2 - 1.0).max(0.0);
                        temp * t + s1 * mt
                    }
                    VseBlendMode::Difference => (s1 - s2).abs() * t + s1 * mt,
                    VseBlendMode::Exclusion => {
                        let temp = 0.5 - 2.0 * (s1 - 0.5) * (s2 - 0.5);
                        temp * t + s1 * mt
                    }
                    _ => unreachable!(),
                };
            }
            out[3] = bottom[3];
            out
        }
    }
}

/// Blend one straight RGBA u8 pixel (`bottom` = stack below, `top` = current strip, `fac` = `blend_alpha`).
pub fn blend_pixel_byte(mode: VseBlendMode, fac: f32, bottom: [u8; 4], top: [u8; 4]) -> [u8; 4] {
    let fac = fac.clamp(0.0, 1.0);
    if mode == VseBlendMode::Replace {
        return [
            (top[0] as f32 * fac) as u8,
            (top[1] as f32 * fac) as u8,
            (top[2] as f32 * fac) as u8,
            top[3],
        ];
    }
    if fac <= 0.0 {
        return bottom;
    }
    let ifac = (256.0 * fac) as i32;
    let imfac = 256 - ifac;
    match mode {
        VseBlendMode::Replace => unreachable!(),
        VseBlendMode::AlphaOver | VseBlendMode::OverDrop => {
            if top[3] == 0 {
                return bottom;
            }
            if fac == 1.0 && top[3] == 255 {
                return top;
            }
            let c1 = load_premul_u8(top);
            let c2 = load_premul_u8(bottom);
            let mfac = 1.0 - fac * c1[3];
            store_premul_u8(std::array::from_fn(|c| fac * c1[c] + mfac * c2[c]))
        }
        VseBlendMode::AlphaUnder => {
            if bottom[3] == 0 && fac >= 1.0 {
                return top;
            }
            if bottom[3] == 255 {
                return bottom;
            }
            let c1 = load_premul_u8(top);
            let c2 = load_premul_u8(bottom);
            let mfac = fac * (1.0 - c2[3]);
            store_premul_u8(std::array::from_fn(|c| mfac * c1[c] + c2[c]))
        }
        VseBlendMode::Cross => {
            if fac >= 1.0 {
                return top;
            }
            std::array::from_fn(|c| ((imfac * bottom[c] as i32 + ifac * top[c] as i32) >> 8) as u8)
        }
        VseBlendMode::GammaCross => {
            if fac >= 1.0 {
                return top;
            }
            let mfac = 1.0 - fac;
            let c1 = load_premul_u8(bottom);
            let c2 = load_premul_u8(top);
            store_premul_u8(std::array::from_fn(|c| {
                gamma_correct(mfac * inv_gamma_correct(c1[c]) + fac * inv_gamma_correct(c2[c]))
            }))
        }
        VseBlendMode::Add => {
            let f = ifac * top[3] as i32;
            [
                (bottom[0] as i32 + ((f * top[0] as i32) >> 16)).min(255) as u8,
                (bottom[1] as i32 + ((f * top[1] as i32) >> 16)).min(255) as u8,
                (bottom[2] as i32 + ((f * top[2] as i32) >> 16)).min(255) as u8,
                bottom[3],
            ]
        }
        VseBlendMode::Subtract => {
            let f = ifac * top[3] as i32;
            [
                (bottom[0] as i32 - ((f * top[0] as i32) >> 16)).max(0) as u8,
                (bottom[1] as i32 - ((f * top[1] as i32) >> 16)).max(0) as u8,
                (bottom[2] as i32 - ((f * top[2] as i32) >> 16)).max(0) as u8,
                bottom[3],
            ]
        }
        VseBlendMode::Multiply => std::array::from_fn(|c| {
            (bottom[c] as i32 + ((ifac * bottom[c] as i32 * (top[c] as i32 - 255)) >> 16)) as u8
        }),
        _ => {
            // `effect_blend.cc:158`: `T(achannel * fac)` truncates to u8.
            let t = (top[3] as f32 * fac) as i32;
            if t == 0 {
                return bottom;
            }
            let mt = 255 - t;
            let mut out = bottom;
            for c in 0..3 {
                let s1 = bottom[c] as i32;
                let s2 = top[c] as i32;
                out[c] = match mode {
                    VseBlendMode::Darken => divide_round_i(mt * s1 + t * s1.min(s2), 255) as u8,
                    VseBlendMode::Lighten => divide_round_i(mt * s1 + t * s1.max(s2), 255) as u8,
                    VseBlendMode::Screen => {
                        let temp = (255 - (((255 - s1) * (255 - s2)) / 255)).max(0);
                        ((temp * t + s1 * mt) / 255) as u8
                    }
                    VseBlendMode::Overlay => {
                        let temp = if s1 > 127 {
                            255 - ((255 - 2 * (s1 - 127)) * (255 - s2) / 255)
                        } else {
                            (2 * s1 * s2) >> 8
                        };
                        (((temp * t + s1 * mt) / 255).min(255)) as u8
                    }
                    VseBlendMode::SoftLight => {
                        let f = t as f32 / 255.0;
                        let mf = 1.0 - f;
                        let v1 = s1 as f32 / 255.0;
                        let v2 = s2 as f32 / 255.0;
                        let screen = 1.0 - (1.0 - v1) * (1.0 - v2);
                        let soft = ((1.0 - v1) * v2 + screen) * v1;
                        ((v1 * mf + soft * f) * 255.0).round().clamp(0.0, 255.0) as u8
                    }
                    VseBlendMode::HardLight => {
                        let temp = if s2 > 127 {
                            255 - ((255 - 2 * (s2 - 127)) * (255 - s1) / 255)
                        } else {
                            (2 * s2 * s1) >> 8
                        };
                        (((temp * t + s1 * mt) / 255).min(255)) as u8
                    }
                    VseBlendMode::ColorBurn => {
                        let temp = if s2 == 0 {
                            0
                        } else {
                            (255 - ((255 - s1) * 255) / s2).max(0)
                        };
                        ((temp * t + s1 * mt) / 255) as u8
                    }
                    VseBlendMode::LinearBurn => {
                        let temp = (s1 + s2 - 255).max(0);
                        ((temp * t + s1 * mt) / 255) as u8
                    }
                    VseBlendMode::Difference => (((s1 - s2).abs() * t + s1 * mt) / 255) as u8,
                    VseBlendMode::Exclusion => {
                        let temp = 127 - ((2 * (s1 - 127) * (s2 - 127)) / 255).min(127);
                        ((temp * t + s1 * mt) / 255) as u8
                    }
                    _ => unreachable!(),
                };
            }
            out[3] = bottom[3];
            out
        }
    }
}

/// Speed effect strip modes matching `effect_speed.cc:122-153`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SpeedControlMode {
    Stretch,
    Multiply { speed_factor: f32 },
    /// Integrated per-frame speed factors starting from frame index `0` (`strip_effect_speed_rebuild_map`).
    MultiplyCurve { frame_speed_factors: Vec<f32> },
    Length { percent: f32 },
    FrameNumber { frame: f32 },
}

/// `SpeedEffectStrip` matching `sequencer/intern/effects/effect_speed.cc`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeedControlStrip {
    pub frame_start: f32,
    pub frame_end: f32,
    pub source_start: f32,
    pub source_start_offset: f32,
    pub source_length: f32,
    pub mode: SpeedControlMode,
    pub use_frame_interpolation: bool,
}

impl SpeedControlStrip {
    /// Compute source frame to fetch (`input == 0` current frame, `input == 1` next ceil frame).
    pub fn target_frame(&self, timeline_frame: f32, input: usize) -> f32 {
        let frame_index = (timeline_frame - self.frame_start).round();
        let mut target = match &self.mode {
            SpeedControlMode::Stretch => {
                let target_content_len = self.source_length - self.source_start_offset;
                let effect_len = (self.frame_end - self.frame_start).max(1.0);
                target_content_len * (frame_index / effect_len)
            }
            SpeedControlMode::Multiply { speed_factor } => {
                let mut t = frame_index * *speed_factor;
                if *speed_factor < 0.0 {
                    t += self.source_length;
                }
                t
            }
            SpeedControlMode::MultiplyCurve { frame_speed_factors } => {
                let idx = frame_index.max(0.0) as usize;
                let mut acc = 0.0_f32;
                let limit = idx.min(frame_speed_factors.len().saturating_sub(1));
                for &v in frame_speed_factors.iter().skip(1).take(limit) {
                    acc = (acc + v).clamp(0.0, self.source_length);
                }
                acc
            }
            SpeedControlMode::Length { percent } => self.source_length * (*percent / 100.0),
            SpeedControlMode::FrameNumber { frame } => *frame,
        };
        target = target.clamp(0.0, self.source_length) + self.source_start;
        if !self.use_frame_interpolation || input == 0 {
            target
        } else {
            target.ceil()
        }
    }

    /// Fractional crossfade factor between floor and ceil source frames (`effect_speed.cc:168-175`).
    pub fn interpolation_ratio(&self, timeline_frame: f32) -> f32 {
        let t = self.target_frame(timeline_frame, 0);
        t - t.floor()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_blend_modes_finite_and_opacity_zero_is_noop() {
        let all = [
            VseBlendMode::Replace,
            VseBlendMode::Cross,
            VseBlendMode::AlphaOver,
            VseBlendMode::AlphaUnder,
            VseBlendMode::Add,
            VseBlendMode::Subtract,
            VseBlendMode::Multiply,
            VseBlendMode::OverDrop,
            VseBlendMode::GammaCross,
            VseBlendMode::Darken,
            VseBlendMode::Lighten,
            VseBlendMode::Screen,
            VseBlendMode::Overlay,
            VseBlendMode::SoftLight,
            VseBlendMode::HardLight,
            VseBlendMode::ColorBurn,
            VseBlendMode::LinearBurn,
            VseBlendMode::Difference,
            VseBlendMode::Exclusion,
        ];
        let b = [0.2, 0.4, 0.6, 0.8];
        let t = [0.5, 0.2, 0.7, 0.9];
        for m in all {
            let p = blend_pixel_float(m, 0.6, b, t);
            assert!(p.iter().all(|v| v.is_finite()), "{m:?} -> {p:?}");
            if m != VseBlendMode::Replace {
                assert_eq!(blend_pixel_float(m, 0.0, b, t), b, "{m:?} fac=0");
            }
        }
    }

    #[test]
    fn speed_control_multiply_and_frame_number() {
        let sp = SpeedControlStrip {
            frame_start: 1.0,
            frame_end: 21.0,
            source_start: 10.0,
            source_start_offset: 0.0,
            source_length: 40.0,
            mode: SpeedControlMode::Multiply { speed_factor: 1.5 },
            use_frame_interpolation: true,
        };
        assert!((sp.target_frame(2.0, 0) - 11.5).abs() < 1e-6);
        assert!((sp.target_frame(2.0, 1) - 12.0).abs() < 1e-6);
        assert!((sp.interpolation_ratio(2.0) - 0.5).abs() < 1e-6);
        let sp_fn = SpeedControlStrip {
            mode: SpeedControlMode::FrameNumber { frame: 7.0 },
            ..sp
        };
        assert!((sp_fn.target_frame(15.0, 0) - 17.0).abs() < 1e-6);
    }
}

//! Pure-Rust Blender 5.2.2 LTS compositor lot 3 ported directly from:
//! - `nodes/composite/nodes/node_composite_color_correction.cc:211-302`
//! - `nodes/composite/nodes/node_composite_filter.cc:151-279` (all 8 kernels)
use crate::{check_image, ImageBuffer};

#[derive(Debug, Clone, Copy)]
pub struct CcZone {
    pub saturation: f32,
    pub contrast: f32,
    pub gamma: f32,
    pub gain: f32,
    pub offset: f32,
}

impl Default for CcZone {
    fn default() -> Self {
        Self { saturation: 1.0, contrast: 1.0, gamma: 1.0, gain: 1.0, offset: 0.0 }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ColorCorrectionParams {
    pub mask: f32,
    pub master: CcZone,
    pub highlights: CcZone,
    pub midtones: CcZone,
    pub shadows: CcZone,
    pub midtones_start: f32,
    pub midtones_end: f32,
    pub apply_rgb: [bool; 3],
}

fn fallback_pow(base: f32, exp: f32, fallback: f32) -> f32 {
    if base < 0.0 || (base == 0.0 && exp <= 0.0) {
        fallback
    } else {
        base.powf(exp)
    }
}

/// `CompositorNodeColorCorrection` (`node_composite_color_correction.cc:211-302`).
pub fn blender_color_correction(img: &ImageBuffer, p: ColorCorrectionParams) -> Result<ImageBuffer, String> {
    check_image(img)?;
    const LUM: [f32; 3] = [0.2126, 0.7152, 0.0722];
    const MARGIN: f32 = 0.10;
    const MARGIN_DIV: f32 = 0.5 / MARGIN;
    let mask_w = p.mask.min(1.0);
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for &c in &img.pixels {
        let level = (c[0] + c[1] + c[2]) / 3.0;
        let (ls, lm, lh) = if level < p.midtones_start - MARGIN {
            (1.0, 0.0, 0.0)
        } else if level < p.midtones_start + MARGIN {
            let m = (level - p.midtones_start) * MARGIN_DIV + 0.5;
            (1.0 - m, m, 0.0)
        } else if level < p.midtones_end - MARGIN {
            (0.0, 1.0, 0.0)
        } else if level < p.midtones_end + MARGIN {
            let h = (level - p.midtones_end) * MARGIN_DIV + 0.5;
            (0.0, 1.0 - h, h)
        } else {
            (0.0, 0.0, 1.0)
        };
        let blend = |f: fn(&CcZone) -> f32| ls * f(&p.shadows) + lm * f(&p.midtones) + lh * f(&p.highlights);
        let contrast = blend(|z| z.contrast) * p.master.contrast;
        let saturation = blend(|z| z.saturation) * p.master.saturation;
        let gamma = blend(|z| z.gamma) * p.master.gamma;
        let gain = blend(|z| z.gain) * p.master.gain;
        let offset = blend(|z| z.offset) + p.master.offset;
        let inv_gamma = 1.0 / gamma;
        let luma = c[0] * LUM[0] + c[1] * LUM[1] + c[2] * LUM[2];
        let mut out = [0.0f32; 4];
        for ch in 0..3 {
            let mut v = luma + saturation * (c[ch] - luma);
            v = 0.5 + (v - 0.5) * contrast;
            v = v * gain + offset;
            v = v.max(c[ch].min(0.0));
            v = fallback_pow(v, inv_gamma, v);
            v = c[ch] * (1.0 - mask_w) + v * mask_w;
            out[ch] = if p.apply_rgb[ch] { v } else { c[ch] };
        }
        out[3] = c[3];
        pixels.push(out);
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMethod {
    Soft,
    SharpBox,
    Laplace,
    Sobel,
    Prewitt,
    Kirsch,
    Shadow,
    SharpDiamond,
}

impl FilterMethod {
    fn is_edge(self) -> bool {
        matches!(self, Self::Laplace | Self::Sobel | Self::Prewitt | Self::Kirsch)
    }
    /// Exact row-major `kernel[j][i]` from `node_composite_filter.cc:230-275`.
    fn kernel(self) -> [[f32; 3]; 3] {
        match self {
            Self::Soft => [[1.0/16.0, 2.0/16.0, 1.0/16.0], [2.0/16.0, 4.0/16.0, 2.0/16.0], [1.0/16.0, 2.0/16.0, 1.0/16.0]],
            Self::SharpBox => [[-1.0, -1.0, -1.0], [-1.0, 9.0, -1.0], [-1.0, -1.0, -1.0]],
            Self::Laplace => [[-1.0/8.0, -1.0/8.0, -1.0/8.0], [-1.0/8.0, 1.0, -1.0/8.0], [-1.0/8.0, -1.0/8.0, -1.0/8.0]],
            Self::Sobel => [[1.0, 0.0, -1.0], [2.0, 0.0, -2.0], [1.0, 0.0, -1.0]],
            Self::Prewitt => [[1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [1.0, 0.0, -1.0]],
            Self::Kirsch => [[5.0, -3.0, -2.0], [5.0, -3.0, -2.0], [5.0, -3.0, -2.0]],
            Self::Shadow => [[1.0, 2.0, 1.0], [0.0, 1.0, 0.0], [-1.0, -2.0, -1.0]],
            Self::SharpDiamond => [[0.0, -1.0, 0.0], [-1.0, 5.0, -1.0], [0.0, -1.0, 0.0]],
        }
    }
}

/// `CompositorNodeFilter` (`node_composite_filter.cc:151-211`).
pub fn blender_filter(img: &ImageBuffer, method: FilterMethod, fac: f32) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let (w, h) = (img.width as i32, img.height as i32);
    let k = method.kernel();
    let sample = |x: i32, y: i32| -> [f32; 4] {
        let cx = x.clamp(0, w - 1) as u32;
        let cy = y.clamp(0, h - 1) as u32;
        img.pixels[(cy * img.width + cx) as usize]
    };
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let orig = sample(x, y);
            if method.is_edge() {
                let mut cx = [0.0f32; 3];
                let mut cy = [0.0f32; 3];
                for j in 0..3 {
                    for i in 0..3 {
                        let p = sample(x + i - 1, y + j - 1);
                        let kx = k[j as usize][i as usize];
                        let ky = k[i as usize][j as usize];
                        for ch in 0..3 {
                            cx[ch] += p[ch] * kx;
                            cy[ch] += p[ch] * ky;
                        }
                    }
                }
                let mut out = [0.0f32; 4];
                for ch in 0..3 {
                    let mag = (cx[ch] * cx[ch] + cy[ch] * cy[ch]).sqrt();
                    out[ch] = orig[ch] * (1.0 - fac) + mag * fac;
                }
                out[3] = orig[3];
                pixels.push(out);
            } else {
                let mut acc = [0.0f32; 4];
                for j in 0..3 {
                    for i in 0..3 {
                        let p = sample(x + i - 1, y + j - 1);
                        let kv = k[j as usize][i as usize];
                        for ch in 0..4 {
                            acc[ch] += p[ch] * kv;
                        }
                    }
                }
                let mut out = [0.0f32; 4];
                for ch in 0..4 {
                    out[ch] = (orig[ch] * (1.0 - fac) + acc[ch] * fac).max(0.0);
                }
                pixels.push(out);
            }
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w268_filter_and_cc_unit() {
        let img = ImageBuffer::solid(4, 4, [0.4, 0.5, 0.6, 1.0]);
        let soft = blender_filter(&img, FilterMethod::Soft, 1.0).unwrap();
        assert!((soft.pixels[5][0] - 0.4).abs() < 1e-6);
        let sobel = blender_filter(&img, FilterMethod::Sobel, 1.0).unwrap();
        assert!(sobel.pixels[5][0].abs() < 1e-6);
        let id = blender_color_correction(&img, ColorCorrectionParams {
            mask: 1.0,
            master: CcZone::default(),
            highlights: CcZone::default(),
            midtones: CcZone::default(),
            shadows: CcZone::default(),
            midtones_start: 0.2,
            midtones_end: 0.7,
            apply_rgb: [true; 3],
        }).unwrap();
        for ch in 0..3 {
            assert!((id.pixels[0][ch] - img.pixels[0][ch]).abs() < 1e-6);
        }
    }
}

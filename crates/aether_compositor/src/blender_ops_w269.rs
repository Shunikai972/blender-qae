//! Pure-Rust Blender 5.2.2 LTS compositor lot 4 ported directly from:
//! - `nodes/composite/nodes/node_composite_despeckle.cc:104-177`
//! - `nodes/composite/nodes/node_composite_crop.cc:124-142` (`Alpha Crop`)
//! - `nodes/composite/nodes/node_composite_dilate_erode.cc` (`Step` morphological)
//! - `nodes/composite/nodes/node_composite_translate.cc` (`Nearest`, `Clip`/`Repeat`/`Extend`)
//! - `nodes/composite/nodes/node_composite_normal.cc`
use crate::{check_image, ImageBuffer};

/// `CompositorNodeDespeckle` (`node_composite_despeckle.cc:104-177`).
pub fn blender_despeckle(
    img: &ImageBuffer,
    fac: f32,
    color_threshold: f32,
    neighbor_threshold: f32,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let (w, h) = (img.width as i32, img.height as i32);
    let ct = color_threshold.max(0.0);
    let nt = neighbor_threshold.clamp(0.0, 1.0);
    let corner_w = 1.0f32 / 2.0f32.sqrt();
    let sum_w = 4.0 + 4.0 * corner_w;
    let weights = [[corner_w, 1.0, corner_w], [1.0, 0.0, 1.0], [corner_w, 1.0, corner_w]];
    let is_eq = |a: [f32; 3], b: [f32; 3]| -> bool {
        (a[0] - b[0]).abs() <= ct && (a[1] - b[1]).abs() <= ct && (a[2] - b[2]).abs() <= ct
    };
    let sample = |x: i32, y: i32| -> [f32; 4] {
        let cx = x.clamp(0, w - 1) as u32;
        let cy = y.clamp(0, h - 1) as u32;
        img.pixels[(cy * img.width + cx) as usize]
    };
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let center = sample(x, y);
            let mut sum_c = [0.0f32; 4];
            let mut acc_w = 0.0f32;
            let mut acc_c = [0.0f32; 4];
            for j in 0..3 {
                for i in 0..3 {
                    let wt = weights[j as usize][i as usize];
                    let p = sample(x + i - 1, y + j - 1);
                    let wc = [p[0] * wt, p[1] * wt, p[2] * wt, p[3] * wt];
                    for ch in 0..4 {
                        sum_c[ch] += wc[ch];
                    }
                    // Matches Blender 5.2.2 LTS line 141: compares center against weighted color.
                    if !is_eq([center[0], center[1], center[2]], [wc[0], wc[1], wc[2]]) {
                        for ch in 0..4 {
                            acc_c[ch] += wc[ch];
                        }
                        acc_w += wt;
                    }
                }
            }
            if acc_w == 0.0
                || acc_w / sum_w < nt
                || is_eq(
                    [center[0], center[1], center[2]],
                    [sum_c[0] / sum_w, sum_c[1] / sum_w, sum_c[2] / sum_w],
                )
            {
                pixels.push(center);
            } else {
                let mut out = [0.0f32; 4];
                for ch in 0..4 {
                    let mean = acc_c[ch] / acc_w;
                    out[ch] = center[ch] * (1.0 - fac) + mean * fac;
                }
                pixels.push(out);
            }
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeCrop` with `Alpha Crop = true` (`node_composite_crop.cc:124-142`).
pub fn blender_alpha_crop(
    img: &ImageBuffer,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let (w, h) = (img.width as i32, img.height as i32);
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for py in 0..h {
        for px in 0..w {
            let inside = px >= x && py >= y && px < x + width && py < y + height;
            pixels.push(if inside { img.pixels[(py * w + px) as usize] } else { [0.0; 4] });
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeDilateErode` (`Steps` separable morphological filter).
/// Positive `size` dilates (max); negative `size` erodes (min).
pub fn blender_dilate_erode_step(mask: &ImageBuffer, size: i32) -> Result<ImageBuffer, String> {
    check_image(mask)?;
    let (w, h) = (mask.width as i32, mask.height as i32);
    if size == 0 {
        return Ok(mask.clone());
    }
    let radius = size.abs();
    let dilate = size > 0;
    let pick = |a: f32, b: f32| if dilate { a.max(b) } else { a.min(b) };
    let mut horiz = vec![0.0f32; mask.pixels.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = mask.pixels[(y * w + x) as usize][0];
            for dx in -radius..=radius {
                let cx = (x + dx).clamp(0, w - 1);
                acc = pick(acc, mask.pixels[(y * w + cx) as usize][0]);
            }
            horiz[(y * w + x) as usize] = acc;
        }
    }
    let mut pixels = Vec::with_capacity(mask.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let mut acc = horiz[(y * w + x) as usize];
            for dy in -radius..=radius {
                let cy = (y + dy).clamp(0, h - 1);
                acc = pick(acc, horiz[(cy * w + x) as usize]);
            }
            pixels.push([acc, acc, acc, 1.0]);
        }
    }
    Ok(ImageBuffer { width: mask.width, height: mask.height, pixels })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionMode {
    Clip,
    Repeat,
    Extend,
}

/// `CompositorNodeTranslate` (integer/nearest translation with per-axis extension modes).
pub fn blender_translate_nearest(
    img: &ImageBuffer,
    dx: i32,
    dy: i32,
    ext_x: ExtensionMode,
    ext_y: ExtensionMode,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let (w, h) = (img.width as i32, img.height as i32);
    let resolve = |c: i32, lim: i32, ext: ExtensionMode| -> Option<i32> {
        match ext {
            ExtensionMode::Clip => (0..lim).contains(&c).then_some(c),
            ExtensionMode::Repeat => Some(c.rem_euclid(lim)),
            ExtensionMode::Extend => Some(c.clamp(0, lim - 1)),
        }
    };
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let sx = resolve(x - dx, w, ext_x);
            let sy = resolve(y - dy, h, ext_y);
            match (sx, sy) {
                (Some(ix), Some(iy)) => pixels.push(img.pixels[(iy * w + ix) as usize]),
                _ => pixels.push([0.0; 4]),
            }
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeNormal` (`node_composite_normal.cc:37`).
pub fn blender_normal(n: [f32; 3]) -> [f32; 3] {
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len > 1e-20 {
        [n[0] / len, n[1] / len, n[2] / len]
    } else {
        [0.0, 0.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w269_unit_checks() {
        let mut img = ImageBuffer::solid(4, 4, [0.0, 0.0, 0.0, 1.0]);
        img.pixels[5] = [1.0, 1.0, 1.0, 1.0];
        let d = blender_dilate_erode_step(&img, 1).unwrap();
        assert_eq!(d.pixels[0][0], 1.0);
        assert_eq!(d.pixels[15][0], 0.0);
        let c = blender_alpha_crop(&img, 1, 1, 2, 2).unwrap();
        assert_eq!(c.pixels[0], [0.0; 4]);
        assert_eq!(c.pixels[5], [1.0; 4]);
        let tr = blender_translate_nearest(&img, 1, 0, ExtensionMode::Clip, ExtensionMode::Clip).unwrap();
        assert_eq!(tr.pixels[6], [1.0; 4]);
        assert_eq!(tr.pixels[5], [0.0, 0.0, 0.0, 1.0]);
        let n = blender_normal([3.0, 0.0, 4.0]);
        assert!((n[0] - 0.6).abs() < 1e-6 && (n[2] - 0.8).abs() < 1e-6);
    }
}

//! Pure-Rust Blender 5.2.2 LTS compositor ops lot 2 ported from:
//! - `nodes/composite/nodes/node_composite_box_mask.cc`
//! - `nodes/composite/nodes/node_composite_ellipse_mask.cc`
//! - `nodes/composite/nodes/node_composite_pixelate.cc`
//! - `nodes/composite/nodes/node_composite_split.cc`
//! - `CompositorNodeSeparateColor`, `CompositorNodeCombineColor`, `CompositorNodeSwitch`,
//!   `CompositorNodeLumaMatte`, `CompositorNodeCrop`
use crate::{check_image, ImageBuffer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskOp {
    Add,
    Subtract,
    Multiply,
    Not,
}

fn apply_mask_op(op: MaskOp, is_inside: bool, base: f32, val: f32) -> f32 {
    match op {
        MaskOp::Add => if is_inside { base.max(val) } else { base },
        MaskOp::Subtract => if is_inside { (base - val).clamp(0.0, 1.0) } else { base },
        MaskOp::Multiply => if is_inside { base * val } else { 0.0 },
        MaskOp::Not => if is_inside { if base > 0.0 { 0.0 } else { val } } else { base },
    }
}

/// `CompositorNodeBoxMask` (`node_composite_box_mask.cc:68-103`).
/// Note: Blender's `Size` input is `(width, height)`, compared as half-extents against `|uv|`.
pub fn blender_box_mask(
    base: &ImageBuffer,
    op: MaskOp,
    value: f32,
    position: [f32; 2],
    size: [f32; 2],
    rotation_rad: f32,
) -> Result<ImageBuffer, String> {
    check_image(base)?;
    let (w, h) = (base.width, base.height);
    let dx = (w as f32 - 1.0).max(1.0);
    let dy = (h as f32 - 1.0).max(1.0);
    let aspect = h as f32 / w as f32;
    let (s, c) = rotation_rad.sin_cos();
    let half = [size[0] * 0.5, size[1] * 0.5];
    let mut pixels = Vec::with_capacity(base.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let mut ux = x as f32 / dx - position[0];
            let mut uy = (y as f32 / dy - position[1]) * aspect;
            // Column-major `float2x2((c, -s), (s, c)) * uv`.
            let rx = c * ux + s * uy;
            let ry = -s * ux + c * uy;
            ux = rx;
            uy = ry;
            let inside = ux.abs() < half[0] && uy.abs() < half[1];
            let b = base.pixels[(y * w + x) as usize][0];
            let m = apply_mask_op(op, inside, b, value);
            pixels.push([m, m, m, 1.0]);
        }
    }
    Ok(ImageBuffer { width: w, height: h, pixels })
}

/// `CompositorNodeEllipseMask` (`node_composite_ellipse_mask.cc:66-101`).
pub fn blender_ellipse_mask(
    base: &ImageBuffer,
    op: MaskOp,
    value: f32,
    position: [f32; 2],
    size: [f32; 2],
    rotation_rad: f32,
) -> Result<ImageBuffer, String> {
    check_image(base)?;
    let (w, h) = (base.width, base.height);
    let dx = (w as f32 - 1.0).max(1.0);
    let dy = (h as f32 - 1.0).max(1.0);
    let aspect = h as f32 / w as f32;
    let (s, c) = rotation_rad.sin_cos();
    let rad = [(size[0] * 0.5).max(1e-20), (size[1] * 0.5).max(1e-20)];
    let mut pixels = Vec::with_capacity(base.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let ux = x as f32 / dx - position[0];
            let uy = (y as f32 / dy - position[1]) * aspect;
            let rx = c * ux + s * uy;
            let ry = -s * ux + c * uy;
            let nx = rx / rad[0];
            let ny = ry / rad[1];
            let inside = (nx * nx + ny * ny).sqrt() < 1.0;
            let b = base.pixels[(y * w + x) as usize][0];
            let m = apply_mask_op(op, inside, b, value);
            pixels.push([m, m, m, 1.0]);
        }
    }
    Ok(ImageBuffer { width: w, height: h, pixels })
}

/// `CompositorNodePixelate` (`node_composite_pixelate.cc:80-105`).
pub fn blender_pixelate(img: &ImageBuffer, size: u32) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let ps = size.max(1);
    let (w, h) = (img.width, img.height);
    let mut pixels = vec![[0.0f32; 4]; img.pixels.len()];
    for y in 0..h {
        for x in 0..w {
            let sx = (x / ps) * ps;
            let sy = (y / ps) * ps;
            let ex = (sx + ps).min(w);
            let ey = (sy + ps).min(h);
            let mut acc = [0.0f32; 4];
            let mut cnt = 0.0f32;
            for yy in sy..ey {
                for xx in sx..ex {
                    let p = img.pixels[(yy * w + xx) as usize];
                    for c in 0..4 {
                        acc[c] += p[c];
                    }
                    cnt += 1.0;
                }
            }
            pixels[(y * w + x) as usize] = acc.map(|v| v / cnt);
        }
    }
    Ok(ImageBuffer { width: w, height: h, pixels })
}

/// `CompositorNodeSplit` (`node_composite_split.cc:90-108`).
pub fn blender_split(
    first: &ImageBuffer,
    second: &ImageBuffer,
    position: [f32; 2],
    rotation_rad: f32,
) -> Result<ImageBuffer, String> {
    check_image(first)?;
    check_image(second)?;
    if first.width != second.width || first.height != second.height {
        return Err("Split images must have matching dimensions".into());
    }
    let (w, h) = (first.width, first.height);
    let nx = -rotation_rad.sin();
    let ny = rotation_rad.cos();
    let px = w as f32 * position[0];
    let py = h as f32 * position[1];
    let mut pixels = Vec::with_capacity(first.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let proj = nx * (px - x as f32) + ny * (py - y as f32);
            let idx = (y * w + x) as usize;
            pixels.push(if proj <= 0.0 { first.pixels[idx] } else { second.pixels[idx] });
        }
    }
    Ok(ImageBuffer { width: w, height: h, pixels })
}

/// `CompositorNodeSwitch`.
pub fn blender_switch(flag: bool, off: &ImageBuffer, on: &ImageBuffer) -> Result<ImageBuffer, String> {
    check_image(off)?;
    check_image(on)?;
    Ok(if flag { on.clone() } else { off.clone() })
}

/// `CompositorNodeSeparateColor` (RGB) outputting a single scalar channel as `[v, v, v, 1.0]`.
pub fn blender_separate_color_channel(img: &ImageBuffer, channel: usize) -> Result<ImageBuffer, String> {
    check_image(img)?;
    if channel > 3 {
        return Err("Invalid RGBA channel index".into());
    }
    let pixels = img.pixels.iter().map(|p| { let v = p[channel]; [v, v, v, 1.0] }).collect();
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeCombineColor` (RGB) combining 4 scalar images/constants.
pub fn blender_combine_color(r: &ImageBuffer, g: &ImageBuffer, b: &ImageBuffer, a: &ImageBuffer) -> Result<ImageBuffer, String> {
    check_image(r)?;
    check_image(g)?;
    check_image(b)?;
    check_image(a)?;
    if r.width != g.width || r.height != g.height || r.width != b.width || r.height != b.height || r.width != a.width || r.height != a.height {
        return Err("CombineColor dimensions mismatch".into());
    }
    let pixels = (0..r.pixels.len())
        .map(|i| [r.pixels[i][0], g.pixels[i][0], b.pixels[i][0], a.pixels[i][0]])
        .collect();
    Ok(ImageBuffer { width: r.width, height: r.height, pixels })
}

/// `CompositorNodeLumaMatte` (Rec.709 scene-linear luminance key).
pub fn blender_luma_matte(img: &ImageBuffer, low: f32, high: f32) -> Result<(ImageBuffer, ImageBuffer), String> {
    check_image(img)?;
    let mut matte_px = Vec::with_capacity(img.pixels.len());
    let mut out_px = Vec::with_capacity(img.pixels.len());
    for &p in &img.pixels {
        let l = p[0] * 0.2126 + p[1] * 0.7152 + p[2] * 0.0722;
        let alpha = if l > high {
            1.0
        } else if l < low {
            0.0
        } else if (high - low).abs() < 1e-20 {
            1.0
        } else {
            ((l - low) / (high - low)).clamp(0.0, 1.0)
        };
        let m = alpha.min(p[3]);
        matte_px.push([m, m, m, 1.0]);
        out_px.push([p[0] * m, p[1] * m, p[2] * m, p[3] * m]);
    }
    Ok((
        ImageBuffer { width: img.width, height: img.height, pixels: out_px },
        ImageBuffer { width: img.width, height: img.height, pixels: matte_px },
    ))
}

/// `CompositorNodeCrop` (`x`, `y`, `width`, `height` clamped to image bounds).
pub fn blender_crop(img: &ImageBuffer, x: u32, y: u32, width: u32, height: u32) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let x0 = x.min(img.width);
    let y0 = y.min(img.height);
    let x1 = x0.saturating_add(width).min(img.width);
    let y1 = y0.saturating_add(height).min(img.height);
    let cw = x1 - x0;
    let ch = y1 - y0;
    if cw == 0 || ch == 0 {
        return Err("Crop produces empty image".into());
    }
    let mut pixels = Vec::with_capacity((cw * ch) as usize);
    for yy in y0..y1 {
        for xx in x0..x1 {
            pixels.push(img.pixels[(yy * img.width + xx) as usize]);
        }
    }
    Ok(ImageBuffer { width: cw, height: ch, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w267_compositor_ops_unit() {
        let img = ImageBuffer::solid(4, 4, [0.5, 0.2, 0.8, 1.0]);
        let px = blender_pixelate(&img, 2).unwrap();
        assert_eq!(px.pixels[0], img.pixels[0]);
        let cr = blender_crop(&img, 1, 1, 2, 2).unwrap();
        assert_eq!((cr.width, cr.height, cr.pixels.len()), (2, 2, 4));
        let sep = blender_separate_color_channel(&img, 2).unwrap();
        let com = blender_combine_color(&sep, &sep, &sep, &ImageBuffer::solid(4, 4, [1.0; 4])).unwrap();
        assert_eq!(com.pixels[0], [0.8, 0.8, 0.8, 1.0]);
        let (k, m) = blender_luma_matte(&img, 0.1, 0.9).unwrap();
        assert!(m.pixels[0][0] > 0.0 && m.pixels[0][0] < 1.0 && k.pixels[0][3] == m.pixels[0][0]);
    }
}

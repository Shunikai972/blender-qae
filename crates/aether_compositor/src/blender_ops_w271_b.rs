//! Pure-Rust Blender 5.2.2 LTS compositor Lot B (wave 271) ported directly from:
//! - `nodes/composite/nodes/node_composite_channel_key.cc`
//! - `nodes/composite/nodes/node_composite_chroma_key.cc`
//! - `nodes/composite/nodes/node_composite_color_key.cc`
//! - `nodes/composite/nodes/node_composite_color_spill.cc`
//! - `nodes/composite/nodes/node_composite_difference_key.cc`
//! - `nodes/composite/nodes/node_composite_distance_key.cc`
//! - `nodes/composite/nodes/node_composite_normalize.cc`
//! - `nodes/composite/nodes/node_composite_convert_color_space.cc` (Linear Rec.709 <-> sRGB / Non-Color)
//! - `nodes/composite/nodes/node_composite_convert_to_display.cc` (sRGB / Standard view transform)
//! - `blenlib/intern/math_color.cc` (`rgb_to_yuv`, `rgb_to_ycc` ITU BT.709)
use crate::blender_ops_w266::rgb_to_hsv;
use crate::{check_image, ImageBuffer};

/// Exact Blender `rgb_to_yuv` with `BLI_YUV_ITU_BT709` (`math_color.cc:79-85`).
#[inline]
pub fn rgb_to_yuv_bt709(r: f32, g: f32, b: f32) -> [f32; 3] {
    [
        0.2126 * r + 0.7152 * g + 0.0722 * b,
        -0.09991 * r - 0.33609 * g + 0.436 * b,
        0.615 * r - 0.55861 * g - 0.05639 * b,
    ]
}

/// Exact Blender `rgb_to_ycc` with `BLI_YCC_ITU_BT709` normalized by `255.0` (`math_color.cc:132-135`).
#[inline]
pub fn rgb_to_ycc_bt709_norm(r: f32, g: f32, b: f32) -> [f32; 3] {
    let sr = 255.0 * r;
    let sg = 255.0 * g;
    let sb = 255.0 * b;
    [
        (0.183 * sr + 0.614 * sg + 0.062 * sb + 16.0) / 255.0,
        (-0.101 * sr - 0.338 * sg + 0.439 * sb + 128.0) / 255.0,
        (0.439 * sr - 0.399 * sg - 0.040 * sb + 128.0) / 255.0,
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelMatteSpace {
    Rgb,
    Hsv,
    Yuv,
    Ycc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelMatteLimit {
    Single,
    Max,
}

/// `CompositorNodeChannelMatte` (`node_composite_channel_key.cc:340-379`).
/// Returns `(keyed_image, matte_image)`.
pub fn blender_channel_matte(
    img: &ImageBuffer,
    minimum: f32,
    maximum: f32,
    color_space: ChannelMatteSpace,
    key_channel: usize,
    limit_method: ChannelMatteLimit,
    limit_channel: usize,
) -> Result<(ImageBuffer, ImageBuffer), String> {
    check_image(img)?;
    let kc = key_channel.min(2);
    let lc = limit_channel.min(2);
    let (l0, l1) = match limit_method {
        ChannelMatteLimit::Max => ((kc + 1) % 3, (kc + 2) % 3),
        ChannelMatteLimit::Single => (lc, lc),
    };
    let mut out_px = Vec::with_capacity(img.pixels.len());
    let mut mat_px = Vec::with_capacity(img.pixels.len());
    for &p in &img.pixels {
        let ch = match color_space {
            ChannelMatteSpace::Rgb => [p[0], p[1], p[2]],
            ChannelMatteSpace::Hsv => rgb_to_hsv(p[0], p[1], p[2]),
            ChannelMatteSpace::Yuv => rgb_to_yuv_bt709(p[0], p[1], p[2]),
            ChannelMatteSpace::Ycc => rgb_to_ycc_bt709_norm(p[0], p[1], p[2]),
        };
        let matte_val = ch[kc];
        let limit_val = ch[l0].max(ch[l1]);
        let mut alpha = 1.0 - (matte_val - limit_val);
        if alpha > maximum {
            alpha = p[3];
        } else if alpha < minimum {
            alpha = 0.0;
        } else {
            alpha = (alpha - minimum) / (maximum - minimum);
        }
        let m = alpha.min(p[3]);
        mat_px.push([m, m, m, 1.0]);
        out_px.push([p[0] * m, p[1] * m, p[2] * m, p[3] * m]);
    }
    Ok((
        ImageBuffer { width: img.width, height: img.height, pixels: out_px },
        ImageBuffer { width: img.width, height: img.height, pixels: mat_px },
    ))
}

/// `CompositorNodeChromaMatte` (`node_composite_chroma_key.cc:66-107`).
/// `minimum` and `maximum` are angles in radians. Returns `(keyed_image, matte_image)`.
pub fn blender_chroma_matte(
    img: &ImageBuffer,
    key: [f32; 4],
    minimum: f32,
    maximum: f32,
    falloff: f32,
) -> Result<(ImageBuffer, ImageBuffer), String> {
    check_image(img)?;
    let key_ycc = rgb_to_ycc_bt709_norm(key[0], key[1], key[2]);
    let kx = key_ycc[1] * 2.0 - 1.0;
    let ky = key_ycc[2] * 2.0 - 1.0;
    let klen = (kx * kx + ky * ky).sqrt();
    let (nkx, nky) = if klen > 0.0 { (kx / klen, ky / klen) } else { (0.0, 0.0) };
    // math::from_direction(float2(nkx, -nky)): cols (nkx, -nky), (nky, nkx).
    let inv_tan = 1.0 / (maximum * 0.5).tan();
    let min_half = minimum * 0.5;
    let mut out_px = Vec::with_capacity(img.pixels.len());
    let mut mat_px = Vec::with_capacity(img.pixels.len());
    for &p in &img.pixels {
        let cycc = rgb_to_ycc_bt709_norm(p[0], p[1], p[2]);
        let cx = cycc[1] * 2.0 - 1.0;
        let cy = cycc[2] * 2.0 - 1.0;
        let rx = nkx * cx + nky * cy;
        let ry = -nky * cx + nkx * cy;
        let fg_key = rx - ry.abs() * inv_tan;
        let mut alpha = p[3];
        if fg_key > 0.0 {
            alpha = 1.0 - (fg_key / falloff);
            if ry.atan2(rx).abs() < min_half {
                alpha = 0.0;
            }
        }
        let m = alpha.min(p[3]);
        mat_px.push([m, m, m, 1.0]);
        out_px.push([p[0] * m, p[1] * m, p[2] * m, p[3] * m]);
    }
    Ok((
        ImageBuffer { width: img.width, height: img.height, pixels: out_px },
        ImageBuffer { width: img.width, height: img.height, pixels: mat_px },
    ))
}

/// `CompositorNodeColorMatte` (`node_composite_color_key.cc:71-97`).
/// Returns `(keyed_image, matte_image)`.
pub fn blender_color_matte(
    img: &ImageBuffer,
    key: [f32; 4],
    hue_threshold: f32,
    sat_eps: f32,
    val_eps: f32,
) -> Result<(ImageBuffer, ImageBuffer), String> {
    check_image(img)?;
    let key_hsv = rgb_to_hsv(key[0], key[1], key[2]);
    let hue_eps = hue_threshold * 0.5;
    let mut out_px = Vec::with_capacity(img.pixels.len());
    let mut mat_px = Vec::with_capacity(img.pixels.len());
    for &p in &img.pixels {
        let hsv = rgb_to_hsv(p[0], p[1], p[2]);
        let ok_s = (hsv[1] - key_hsv[1]).abs() < sat_eps;
        let ok_v = (hsv[2] - key_hsv[2]).abs() < val_eps;
        let min_h = hsv[0].min(key_hsv[0]);
        let max_h = hsv[0].max(key_hsv[0]);
        let ok_h = (hsv[0] - key_hsv[0]).abs() < hue_eps || (min_h + (1.0 - max_h)) < hue_eps;
        let m = if ok_h && ok_s && ok_v { 0.0 } else { p[3] };
        mat_px.push([m, m, m, 1.0]);
        out_px.push([p[0] * m, p[1] * m, p[2] * m, p[3] * m]);
    }
    Ok((
        ImageBuffer { width: img.width, height: img.height, pixels: out_px },
        ImageBuffer { width: img.width, height: img.height, pixels: mat_px },
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpillLimitMethod {
    Single,
    Average,
}

/// `CompositorNodeColorSpill` (`node_composite_color_spill.cc:146-161`).
pub fn blender_color_spill(
    img: &ImageBuffer,
    factor: f32,
    spill_channel: usize,
    limit_method: SpillLimitMethod,
    limit_channel: usize,
    limit_strength: f32,
    use_spill_strength: bool,
    spill_strength: [f32; 3],
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let sc = spill_channel.min(2);
    let lc = limit_channel.min(2);
    let (l0, l1) = match limit_method {
        SpillLimitMethod::Average => ((sc + 1) % 3, (sc + 2) % 3),
        SpillLimitMethod::Single => (lc, lc),
    };
    let mut scale = if use_spill_strength {
        spill_strength
    } else {
        [0.0, 0.0, 0.0]
    };
    if use_spill_strength {
        scale[sc] *= -1.0;
    } else {
        scale[sc] = -1.0;
    }
    let pixels = img
        .pixels
        .iter()
        .map(|&p| {
            let avg_limit = (p[l0] + p[l1]) * 0.5;
            let map = factor * p[sc] - limit_strength * avg_limit;
            if map > 0.0 {
                [
                    p[0] + scale[0] * map,
                    p[1] + scale[1] * map,
                    p[2] + scale[2] * map,
                    p[3],
                ]
            } else {
                p
            }
        })
        .collect();
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeDiffMatte` (`node_composite_difference_key.cc:58-73`).
/// Returns `(keyed_image, matte_image)`.
pub fn blender_diff_matte(
    img1: &ImageBuffer,
    img2: &ImageBuffer,
    tolerance: f32,
    falloff: f32,
) -> Result<(ImageBuffer, ImageBuffer), String> {
    check_image(img1)?;
    check_image(img2)?;
    if img1.width != img2.width || img1.height != img2.height {
        return Err("DiffMatte dimension mismatch".into());
    }
    let mut out_px = Vec::with_capacity(img1.pixels.len());
    let mut mat_px = Vec::with_capacity(img1.pixels.len());
    for (&c, &k) in img1.pixels.iter().zip(img2.pixels.iter()) {
        let diff = ((c[0] - k[0]).abs() + (c[1] - k[1]).abs() + (c[2] - k[2]).abs()) / 3.0;
        let alpha = if diff > tolerance + falloff {
            c[3]
        } else if falloff != 0.0 {
            (diff - tolerance).max(0.0) / falloff
        } else {
            0.0
        };
        let m = alpha.min(c[3]);
        mat_px.push([m, m, m, 1.0]);
        out_px.push([c[0] * m, c[1] * m, c[2] * m, c[3] * m]);
    }
    Ok((
        ImageBuffer { width: img1.width, height: img1.height, pixels: out_px },
        ImageBuffer { width: img1.width, height: img1.height, pixels: mat_px },
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistanceMatteSpace {
    Rgb,
    Ycc,
}

/// `CompositorNodeDistanceMatte` (`node_composite_distance_key.cc:78-114`).
/// Returns `(keyed_image, matte_image)`.
pub fn blender_distance_matte(
    img: &ImageBuffer,
    key: [f32; 4],
    color_space: DistanceMatteSpace,
    tolerance: f32,
    falloff: f32,
) -> Result<(ImageBuffer, ImageBuffer), String> {
    check_image(img)?;
    let kv = match color_space {
        DistanceMatteSpace::Rgb => [key[0], key[1], key[2]],
        DistanceMatteSpace::Ycc => rgb_to_ycc_bt709_norm(key[0], key[1], key[2]),
    };
    let mut out_px = Vec::with_capacity(img.pixels.len());
    let mut mat_px = Vec::with_capacity(img.pixels.len());
    for &c in &img.pixels {
        let cv = match color_space {
            DistanceMatteSpace::Rgb => [c[0], c[1], c[2]],
            DistanceMatteSpace::Ycc => rgb_to_ycc_bt709_norm(c[0], c[1], c[2]),
        };
        let dx = cv[0] - kv[0];
        let dy = cv[1] - kv[1];
        let dz = cv[2] - kv[2];
        let diff = (dx * dx + dy * dy + dz * dz).sqrt();
        let alpha = if diff > tolerance + falloff {
            c[3]
        } else if falloff != 0.0 {
            (diff - tolerance).max(0.0) / falloff
        } else {
            0.0
        };
        let m = alpha.min(c[3]);
        mat_px.push([m, m, m, 1.0]);
        out_px.push([c[0] * m, c[1] * m, c[2] * m, c[3] * m]);
    }
    Ok((
        ImageBuffer { width: img.width, height: img.height, pixels: out_px },
        ImageBuffer { width: img.width, height: img.height, pixels: mat_px },
    ))
}

/// `CompositorNodeNormalize` (`node_composite_normalize.cc:36-99`).
/// Normalizes a scalar float image ignoring values outside `[-10000, 10000]`, then clamps to `[0, 1]`.
pub fn blender_normalize(values: &[f32], width: u32, height: u32) -> Result<ImageBuffer, String> {
    const RANGE: f32 = 10000.0;
    let n = (width as usize).checked_mul(height as usize).ok_or("Normalize overflow")?;
    if n == 0 || n != values.len() || values.iter().any(|v| !v.is_finite()) {
        return Err("Invalid normalize input".into());
    }
    let mut mn = f32::INFINITY;
    let mut mx = f32::NEG_INFINITY;
    for &v in values {
        if (-RANGE..=RANGE).contains(&v) {
            mn = mn.min(v);
            mx = mx.max(v);
        }
    }
    let scale = if mx.is_finite() && mn.is_finite() && mx != mn {
        1.0 / (mx - mn)
    } else {
        0.0
    };
    let pixels = values
        .iter()
        .map(|&v| {
            let nv = ((v - mn) * scale).clamp(0.0, 1.0);
            [nv, nv, nv, 1.0]
        })
        .collect();
    Ok(ImageBuffer { width, height, pixels })
}

/// Exact IEC 61966-2-1 linear Rec.709 -> sRGB transfer (matches Blender OCIO sRGB).
#[inline]
pub fn linear_to_srgb(v: f32) -> f32 {
    if v <= 0.0031308 {
        (v * 12.92).max(0.0)
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// Exact IEC 61966-2-1 sRGB -> linear Rec.709 transfer (matches Blender OCIO sRGB).
#[inline]
pub fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        (v / 12.92).max(0.0)
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// `CompositorNodeConvertColorSpace` for the standalone IEC 61966-2-1 `Linear Rec.709` <-> `sRGB`
/// subset (other OCIO named spaces such as AgX/Filmic/ACES require the full Blender OCIO config).
pub fn blender_convert_color_space_srgb(img: &ImageBuffer, to_srgb: bool) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let f = if to_srgb { linear_to_srgb } else { srgb_to_linear };
    let pixels = img.pixels.iter().map(|p| [f(p[0]), f(p[1]), f(p[2]), p[3]]).collect();
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeConvertToDisplay` for `display_device='sRGB'`, `view_transform='Standard'`,
/// `look='None'` (normal or inverted).
pub fn blender_convert_to_display_standard_srgb(img: &ImageBuffer, invert: bool) -> Result<ImageBuffer, String> {
    blender_convert_color_space_srgb(img, !invert)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w271_b_unit_checks() {
        let img = ImageBuffer::solid(2, 2, [0.2, 0.8, 0.3, 1.0]);
        let (ck, cm) = blender_channel_matte(&img, 0.0, 1.0, ChannelMatteSpace::Rgb, 1, ChannelMatteLimit::Max, 0).unwrap();
        assert!((cm.pixels[0][0] - 0.5).abs() < 1e-6);
        assert!((ck.pixels[0][1] - 0.4).abs() < 1e-6);
        let sp = blender_color_spill(&img, 1.0, 1, SpillLimitMethod::Average, 0, 1.0, false, [0.0; 3]).unwrap();
        assert!((sp.pixels[0][1] - 0.25).abs() < 1e-6);
        let (dk, dm) = blender_diff_matte(&img, &img, 0.1, 0.1).unwrap();
        assert_eq!(dm.pixels[0][0], 0.0);
        assert_eq!(dk.pixels[0][0], 0.0);
        let norm = blender_normalize(&[2.0, 4.0, 10.0, 20000.0], 2, 2).unwrap();
        assert_eq!(norm.pixels[0][0], 0.0);
        assert!((norm.pixels[1][0] - 0.25).abs() < 1e-6);
        assert_eq!(norm.pixels[2][0], 1.0);
        assert_eq!(norm.pixels[3][0], 1.0);
        let cs = blender_convert_color_space_srgb(&img, true).unwrap();
        let rt = blender_convert_color_space_srgb(&cs, false).unwrap();
        assert!((rt.pixels[0][1] - img.pixels[0][1]).abs() < 1e-6);
    }
}

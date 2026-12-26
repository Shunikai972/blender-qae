//! Pure-Rust Blender 5.2.2 LTS compositor node operations ported directly from:
//! - `nodes/composite/nodes/node_composite_color_balance.cc` (LGG + ASC-CDL)
//! - `nodes/composite/nodes/node_composite_posterize.cc`
//! - `nodes/composite/nodes/node_composite_rgb_to_bw.cc`
//! - `blenlib/intern/math_color.cc` (exact `rgb_to_hsv` / `hsv_to_rgb`)
//! - `nodes/shader/nodes/node_shader_hue_saturation.cc` / `CompositorNodeHueSat`
//! - `CompositorNodeGamma`, `CompositorNodeSeparateColor`, `CompositorNodeCombineColor`
use crate::{check_image, ImageBuffer};

/// Exact Blender `rgb_to_hsv` (`BLI_math_color.h`).
pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> [f32; 3] {
    let mut k = 0.0f32;
    let (mut g, mut b) = (g, b);
    if g < b {
        std::mem::swap(&mut g, &mut b);
        k = -1.0;
    }
    let mut r = r;
    let mut min_gb = b;
    if r < g {
        std::mem::swap(&mut r, &mut g);
        k = -2.0 / 6.0 - k;
        min_gb = g.min(b);
    }
    let chroma = r - min_gb;
    let h = (k + (g - b) / (6.0 * chroma + 1e-20)).abs();
    let s = chroma / (r + 1e-20);
    [h, s, r]
}

/// Exact Blender `hsv_to_rgb` (`BLI_math_color.h`).
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let nr = (h * 6.0).rem_euclid(6.0);
    if s == 0.0 {
        return [v, v, v];
    }
    let i = nr.floor();
    let f = nr - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match i as i32 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// `CompositorNodeHueSat` (`hue_sat_val` with Blender defaults `hue=0.5, sat=1.0, val=1.0, fac=1.0`).
pub fn blender_hue_sat(
    img: &ImageBuffer,
    hue: f32,
    sat: f32,
    val: f32,
    fac: f32,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    if ![hue, sat, val, fac].iter().all(|v| v.is_finite()) {
        return Err("Non-finite HueSat parameter".into());
    }
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for &p in &img.pixels {
        let mut hsv = rgb_to_hsv(p[0], p[1], p[2]);
        hsv[0] = (hsv[0] + hue + 0.5).rem_euclid(1.0);
        hsv[1] = (hsv[1] * sat).clamp(0.0, 1.0);
        hsv[2] *= val;
        let mut rgb = hsv_to_rgb(hsv[0], hsv[1], hsv[2]);
        for c in 0..3 {
            rgb[c] = rgb[c].max(0.0);
            rgb[c] = fac * rgb[c] + (1.0 - fac) * p[c];
        }
        pixels.push([rgb[0], rgb[1], rgb[2], p[3]]);
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeColorBalance` — `LIFT_GAMMA_GAIN` (`node_composite_color_balance.cc:236-254`).
pub fn blender_color_balance_lgg(
    img: &ImageBuffer,
    factor: f32,
    base_lift: f32,
    color_lift: [f32; 3],
    base_gamma: f32,
    color_gamma: [f32; 3],
    base_gain: f32,
    color_gain: [f32; 3],
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let fac = factor.min(1.0);
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for &p in &img.pixels {
        let mut out = [0.0f32; 4];
        for c in 0..3 {
            let lift = base_lift + color_lift[c];
            let lift_bal = (p[c] - 1.0) * (2.0 - lift) + 1.0;
            let gain = base_gain * color_gain[c];
            let gain_bal = (lift_bal * gain).max(0.0);
            let gamma = (base_gamma * color_gamma[c]).max(1e-6);
            let bal = gain_bal.powf(1.0 / gamma);
            out[c] = p[c] * (1.0 - fac) + bal * fac;
        }
        out[3] = p[3];
        pixels.push(out);
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeColorBalance` — `OFFSET_POWER_SLOPE` (ASC-CDL, `node_composite_color_balance.cc:256-274`).
pub fn blender_color_balance_cdl(
    img: &ImageBuffer,
    factor: f32,
    base_offset: f32,
    color_offset: [f32; 3],
    base_power: f32,
    color_power: [f32; 3],
    base_slope: f32,
    color_slope: [f32; 3],
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let fac = factor.min(1.0);
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for &p in &img.pixels {
        let mut out = [0.0f32; 4];
        for c in 0..3 {
            let slope = base_slope * color_slope[c];
            let offset = base_offset + color_offset[c];
            let power = base_power * color_power[c];
            let bal = (p[c] * slope + offset).max(0.0).powf(power);
            out[c] = p[c] * (1.0 - fac) + bal * fac;
        }
        out[3] = p[3];
        pixels.push(out);
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeGamma` (`pow(max(c, 0), gamma)`).
pub fn blender_gamma(img: &ImageBuffer, gamma: f32) -> Result<ImageBuffer, String> {
    check_image(img)?;
    if !gamma.is_finite() {
        return Err("Non-finite Gamma parameter".into());
    }
    let pixels = img
        .pixels
        .iter()
        .map(|p| {
            [
                if p[0] > 0.0 { p[0].powf(gamma) } else { 0.0 },
                if p[1] > 0.0 { p[1].powf(gamma) } else { 0.0 },
                if p[2] > 0.0 { p[2].powf(gamma) } else { 0.0 },
                p[3],
            ]
        })
        .collect();
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodePosterize` (`node_composite_posterize.cc:45-48`).
pub fn blender_posterize(img: &ImageBuffer, steps: f32) -> Result<ImageBuffer, String> {
    check_image(img)?;
    if !steps.is_finite() {
        return Err("Non-finite Posterize steps".into());
    }
    let s = steps.clamp(2.0, 1024.0);
    let pixels = img
        .pixels
        .iter()
        .map(|p| {
            [
                (p[0] * s).floor() / s,
                (p[1] * s).floor() / s,
                (p[2] * s).floor() / s,
                p[3],
            ]
        })
        .collect();
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeRGBToBW` (Rec.709 scene-linear luminance, `node_composite_rgb_to_bw.cc:46-49`).
pub fn blender_rgb_to_bw(img: &ImageBuffer) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let pixels = img
        .pixels
        .iter()
        .map(|p| {
            let y = p[0] * 0.2126 + p[1] * 0.7152 + p[2] * 0.0722;
            [y, y, y, 1.0]
        })
        .collect();
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeFlip` (`flip_x`, `flip_y`).
pub fn blender_flip(img: &ImageBuffer, flip_x: bool, flip_y: bool) -> Result<ImageBuffer, String> {
    check_image(img)?;
    Ok(img.flip(flip_x, flip_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_roundtrip_and_blender_ops() {
        let img = ImageBuffer::solid(2, 1, [0.8, 0.2, 0.4, 1.0]);
        let hs = blender_hue_sat(&img, 0.5, 1.0, 1.0, 1.0).unwrap();
        for c in 0..3 {
            assert!((hs.pixels[0][c] - img.pixels[0][c]).abs() < 1e-6);
        }
        let rot = blender_hue_sat(&img, 0.75, 0.5, 1.2, 1.0).unwrap();
        assert!(rot.pixels[0][0] != img.pixels[0][0]);
        let post = blender_posterize(&img, 4.0).unwrap();
        assert_eq!(post.pixels[0][0], 0.75);
        assert_eq!(post.pixels[0][1], 0.0);
        let bw = blender_rgb_to_bw(&img).unwrap();
        assert!((bw.pixels[0][0] - (0.8 * 0.2126 + 0.2 * 0.7152 + 0.4 * 0.0722)).abs() < 1e-6);
    }
}

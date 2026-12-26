//! CPU postprocess of Blender 5.2.2's Keying node: tweak/masks -> box blur ->
//! disk dilation/erosion -> multiply/despill the original (not blurred) RGBA.
use super::{keyed_pixel, keying, KeyResult, KeySettings};
use crate::ImageBuffer;

#[derive(Debug, Clone, Copy, Default)]
pub struct PostSettings {
    /// Blender socket value (diameter); nonpositive sizes bypass blur.
    pub blur_size: i32,
    /// Positive values dilate, negative values erode, in pixels.
    pub dilate_size: i32,
}

fn blur(input: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    let offsets = 1..=radius;
    let weight = 1.0 / (2 * radius + 1) as f32;
    let mut temp = vec![0.0; input.len()];
    let mut out = vec![0.0; input.len()];
    // Clamp samples to the border. Match the CPU kernel's center, +i, -i order.
    for y in 0..h {
        for x in 0..w {
            let at = |xx: usize| input[y * w + xx];
            let mut value = at(x) * weight;
            for k in offsets.clone() {
                value += at((x + k).min(w - 1)) * weight;
                value += at(x.saturating_sub(k)) * weight;
            }
            temp[y * w + x] = value;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let at = |yy: usize| temp[yy * w + x];
            let mut value = at(y) * weight;
            for k in offsets.clone() {
                value += at((y + k).min(h - 1)) * weight;
                value += at(y.saturating_sub(k)) * weight;
            }
            out[y * w + x] = value;
        }
    }
    out
}

fn disk(input: &[f32], w: usize, h: usize, dist: i32) -> Vec<f32> {
    let r = dist.unsigned_abs() as usize;
    let mut out = Vec::with_capacity(input.len());
    let spans: Vec<usize> = (0..=r).map(|d| (r*r-d*d).isqrt()).collect();
    for y in 0..h {
        for x in 0..w {
            let mut value = input[y * w + x];
            for yy in y.saturating_sub(r)..=(y+r).min(h-1) {
                let dx = spans[y.abs_diff(yy)];
                let row = &input[yy*w+x.saturating_sub(dx)..=yy*w+(x+dx).min(w-1)];
                for &s in row {
                    value = if dist > 0 { value.max(s) } else { value.min(s) };
                }
            }
            out.push(value);
        }
    }
    out
}

/// Run ordinary keying, preserve its unprocessed edge output and apply the spatial
/// post-process to the matte. This does not implement chroma preblur or feathering.
pub fn keying_with_postprocess(
    img: &ImageBuffer, key: &ImageBuffer, garbage: Option<&ImageBuffer>,
    core: Option<&ImageBuffer>, settings: &KeySettings, post: PostSettings,
) -> Result<KeyResult, String> {
    let diameter = post.blur_size.max(0) as usize;
    let r = (post.dilate_size as i64).unsigned_abs();
    // Reject pathological requests explicitly: no silent radius clamping.
    if diameter > 512 || r > 256 {
        return Err("Keying postprocess exceeds supported filter radius".into());
    }
    let br = diameter / 2;
    let samples = (1 + 4 * br as u64 + if r == 0 {0} else {(r*2+1).pow(2)})
        .saturating_mul(img.pixels.len() as u64);
    if samples > 512_000_000 {
        return Err("Keying postprocess exceeds CPU sample budget".into());
    }
    let mut result = keying(img, key, garbage, core, settings)?;
    if br == 0 && r == 0 { return Ok(result); }
    let (w,h) = (img.width as usize, img.height as usize);
    let mut matte: Vec<f32> = result.matte.pixels.iter().map(|p| p[0]).collect();
    if br > 0 { matte = blur(&matte,w,h,br); }
    if r > 0 { matte = disk(&matte,w,h,post.dilate_size); }
    for (i,&m) in matte.iter().enumerate() {
        result.matte.pixels[i] = [m,m,m,1.0];
        result.image.pixels[i] = keyed_pixel(img.pixels[i],key.pixels[i],m,settings);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn structuring_disk_excludes_diagonal_at_unit_radius() {
        let mut keys = vec![0.;9];keys[4] = 1.;
        assert_eq!(disk(&keys,3,3,1),[0.,1.,0.,1.,1.,1.,0.,1.,0.]);
        assert_eq!(disk(&keys,3,3,2),[1.;9]);
    }
    #[test] fn clamp_border_preserves_constant_field() {
        assert!(blur(&[0.5;6],3,2,2).into_iter().all(|v| (v-0.5).abs()<2e-7));
    }
}

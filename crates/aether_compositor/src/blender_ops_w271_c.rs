//! Pure-Rust Blender 5.2.2 LTS compositor Lot C (wave 271) ported directly from:
//! - `nodes/composite/nodes/node_composite_kuwahara.cc` (Classic & Anisotropic)
//! - `compositor/cached_resources/intern/bokeh_kernel.cc` (`CompositorNodeBokehImage`)
//! - `nodes/composite/nodes/node_composite_bokeh_blur.cc` (constant & variable size)
//! - `nodes/composite/nodes/node_composite_lens_distortion.cc` (Radial & Horizontal)
//! - `nodes/composite/nodes/node_composite_scale.cc` / `rotate.cc` / `transform.cc`
//!   & `compositor/intern/realize_on_domain_operation.cc` (Nearest & Bilinear)
//! - `nodes/composite/nodes/node_composite_tone_map.cc` (RH_SIMPLE & RD_PHOTORECEPTOR)
//! - `nodes/composite/nodes/node_composite_map_uv.cc` (Nearest & Bilinear)
//! - `nodes/composite/nodes/node_composite_double_edge_mask.cc`
use crate::blender_ops_w269::ExtensionMode;
use crate::blender_ops_w271_a::{blender_blur, BlurType};
use crate::{check_image, ImageBuffer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterpMode {
    Nearest,
    Bilinear,
    Bicubic,
    Anisotropic,
}

#[inline]
pub(crate) fn fetch_wrap(img: &ImageBuffer, x: i32, y: i32, ext_x: ExtensionMode, ext_y: ExtensionMode) -> [f32; 4] {
    let w = img.width as i32;
    let h = img.height as i32;
    let rx = match ext_x {
        ExtensionMode::Clip => {
            if x < 0 || x >= w {
                return [0.0; 4];
            }
            x
        }
        ExtensionMode::Repeat => x.rem_euclid(w),
        ExtensionMode::Extend => x.clamp(0, w - 1),
    };
    let ry = match ext_y {
        ExtensionMode::Clip => {
            if y < 0 || y >= h {
                return [0.0; 4];
            }
            y
        }
        ExtensionMode::Repeat => y.rem_euclid(h),
        ExtensionMode::Extend => y.clamp(0, h - 1),
    };
    img.pixels[(ry * w + rx) as usize]
}

/// Exact Blender `Result::sample` for `Nearest` / `Bilinear` (`COM_result.hh:679-717`).
#[inline]
pub fn sample_image(
    img: &ImageBuffer,
    u_norm: f32,
    v_norm: f32,
    interp: InterpMode,
    ext_x: ExtensionMode,
    ext_y: ExtensionMode,
) -> [f32; 4] {
    let tx = u_norm * img.width as f32;
    let ty = v_norm * img.height as f32;
    match interp {
        InterpMode::Nearest => fetch_wrap(img, tx.floor() as i32, ty.floor() as i32, ext_x, ext_y),
        InterpMode::Bicubic => crate::codex_filter::bicubic(img,tx,ty,ext_x,ext_y),
        InterpMode::Anisotropic => crate::codex_filter::ewa(img,[u_norm,v_norm],[[1.0/img.width as f32,0.0],[0.0,1.0/img.height as f32]],ext_x,ext_y),
        InterpMode::Bilinear => {
            let u = tx - 0.5;
            let v = ty - 0.5;
            let uf = u.floor();
            let vf = v.floor();
            let x1 = uf as i32;
            let y1 = vf as i32;
            let fx = u - uf;
            let fy = v - vf;
            let p00 = fetch_wrap(img, x1, y1, ext_x, ext_y);
            let p10 = fetch_wrap(img, x1 + 1, y1, ext_x, ext_y);
            let p01 = fetch_wrap(img, x1, y1 + 1, ext_x, ext_y);
            let p11 = fetch_wrap(img, x1 + 1, y1 + 1, ext_x, ext_y);
            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;
            [
                p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11,
                p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11,
                p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11,
                p00[3] * w00 + p10[3] * w10 + p01[3] * w01 + p11[3] * w11,
            ]
        }
    }
}

#[inline]
fn load_zero(img: &ImageBuffer, x: i32, y: i32) -> [f32; 4] {
    if x < 0 || y < 0 || x >= img.width as i32 || y >= img.height as i32 {
        [0.0; 4]
    } else {
        img.pixels[(y * img.width as i32 + x) as usize]
    }
}

#[inline]
fn load_ext(img: &ImageBuffer, x: i32, y: i32) -> [f32; 4] {
    let cx = x.clamp(0, img.width as i32 - 1);
    let cy = y.clamp(0, img.height as i32 - 1);
    img.pixels[(cy * img.width as i32 + cx) as usize]
}

/// `CompositorNodeKuwahara` Classic (`node_composite_kuwahara.cc:272-338`).
pub fn blender_kuwahara_classic(img: &ImageBuffer, size: f32) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let radius = (size as i32).max(0);
    let (w, h) = (img.width as i32, img.height as i32);
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let mut best_var = f32::MAX;
            let mut best_mean = [0.0f32; 4];
            for q in 0..4 {
                let sx = (q % 2) * 2 - 1;
                let sy = (q / 2) * 2 - 1;
                let lx = (x - if sx > 0 { 0 } else { radius }).clamp(0, w - 1);
                let ly = (y - if sy > 0 { 0 } else { radius }).clamp(0, h - 1);
                let ux = (x + if sx < 0 { 0 } else { radius }).clamp(0, w - 1);
                let uy = (y + if sy < 0 { 0 } else { radius }).clamp(0, h - 1);
                let count = ((ux - lx + 1) * (uy - ly + 1)) as f32;
                let mut sum = [0.0f32; 4];
                let mut sum_sq = [0.0f32; 4];
                for j in 0..=radius {
                    for i in 0..=radius {
                        let c = load_zero(img, x + i * sx, y + j * sy);
                        for ch in 0..4 {
                            sum[ch] += c[ch];
                            sum_sq[ch] += c[ch] * c[ch];
                        }
                    }
                }
                let mean = sum.map(|v| v / count);
                let sq_mean = sum_sq.map(|v| v / count);
                let var = (sq_mean[0] - mean[0] * mean[0])
                    + (sq_mean[1] - mean[1] * mean[1])
                    + (sq_mean[2] - mean[2] * mean[2]);
                if q == 0 || var < best_var {
                    best_var = var;
                    best_mean = mean;
                }
            }
            pixels.push(best_mean);
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeKuwahara` Anisotropic (`node_composite_kuwahara.cc:405-799`).
pub fn blender_kuwahara_anisotropic(
    img: &ImageBuffer,
    size: f32,
    uniformity: i32,
    sharpness_in: f32,
    eccentricity_in: f32,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let (w, h) = (img.width as i32, img.height as i32);
    let radius = size.max(0.0);
    if radius == 0.0 {
        return Ok(img.clone());
    }
    let sharpness = sharpness_in.clamp(0.0, 1.0);
    let sharpness = sharpness * sharpness * 16.0;
    let eccentricity = 1.0 / eccentricity_in.clamp(0.0, 2.0).max(0.01);
    let unif = uniformity.max(0) as f32;

    const CORNER_W: f32 = 0.182;
    const CENTER_W: f32 = 1.0 - 2.0 * CORNER_W;
    let mut tensor_px = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let ul = load_ext(img, x - 1, y + 1);
            let ml = load_ext(img, x - 1, y);
            let ll = load_ext(img, x - 1, y - 1);
            let um = load_ext(img, x, y + 1);
            let lm = load_ext(img, x, y - 1);
            let ur = load_ext(img, x + 1, y + 1);
            let mr = load_ext(img, x + 1, y);
            let lr = load_ext(img, x + 1, y - 1);
            let dx = [
                ul[0] * -CORNER_W + ml[0] * -CENTER_W + ll[0] * -CORNER_W + ur[0] * CORNER_W + mr[0] * CENTER_W + lr[0] * CORNER_W,
                ul[1] * -CORNER_W + ml[1] * -CENTER_W + ll[1] * -CORNER_W + ur[1] * CORNER_W + mr[1] * CENTER_W + lr[1] * CORNER_W,
                ul[2] * -CORNER_W + ml[2] * -CENTER_W + ll[2] * -CORNER_W + ur[2] * CORNER_W + mr[2] * CENTER_W + lr[2] * CORNER_W,
            ];
            let dy = [
                ul[0] * CORNER_W + um[0] * CENTER_W + ur[0] * CORNER_W + ll[0] * -CORNER_W + lm[0] * -CENTER_W + lr[0] * -CORNER_W,
                ul[1] * CORNER_W + um[1] * CENTER_W + ur[1] * CORNER_W + ll[1] * -CORNER_W + lm[1] * -CENTER_W + lr[1] * -CORNER_W,
                ul[2] * CORNER_W + um[2] * CENTER_W + ur[2] * CORNER_W + ll[2] * -CORNER_W + lm[2] * -CENTER_W + lr[2] * -CORNER_W,
            ];
            let dxdx = dx[0] * dx[0] + dx[1] * dx[1] + dx[2] * dx[2];
            let dxdy = dx[0] * dy[0] + dx[1] * dy[1] + dx[2] * dy[2];
            let dydy = dy[0] * dy[0] + dy[1] * dy[1] + dy[2] * dy[2];
            tensor_px.push([dxdx, dxdy, dxdy, dydy]);
        }
    }
    let tensor_buf = ImageBuffer { width: img.width, height: img.height, pixels: tensor_px };
    let smoothed = blender_blur(&tensor_buf, unif, unif, BlurType::Gauss, false, true)?;

    let env_angle = (1.5 * std::f32::consts::PI) / 8.0;
    let center_overlap = 2.0 / radius;
    let cross_overlap = (center_overlap + env_angle.cos()) / (env_angle.sin() * env_angle.sin());
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;

    let mut out_px = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let st = smoothed.pixels[(y * w + x) as usize];
            let (dxdx, dxdy, dydy) = (st[0], st[1], st[3]);
            let e1 = (dxdx + dydy) * 0.5;
            let es = ((dxdx - dydy).powi(2) + 4.0 * dxdy * dxdy).sqrt() * 0.5;
            let l1 = e1 + es;
            let l2 = e1 - es;
            let evx = l1 - dxdx;
            let evy = -dxdy;
            let ev_len = (evx * evx + evy * evy).sqrt();
            let (ux, uy) = if ev_len != 0.0 { (evx / ev_len, evy / ev_len) } else { (1.0, 1.0) };
            let esum = l1 + l2;
            let aniso = if esum > 0.0 { (l1 - l2) / esum } else { 0.0 };
            let ewf = (eccentricity + aniso) / eccentricity;
            let ew = ewf * radius;
            let eh = radius / ewf;
            let (cos_a, sin_a) = (ux, uy);
            let maj_x = ew * ux;
            let maj_y = ew * uy;
            let min_x = eh * -uy;
            let min_y = eh * ux;
            let bx = (maj_x * maj_x + min_x * min_x).sqrt().ceil() as i32;
            let by = (maj_y * maj_y + min_y * min_y).sqrt().ceil() as i32;

            let center = img.pixels[(y * w + x) as usize];
            let cw = 1.0 / 8.0_f32;
            let mut sum_c = [[center[0] * cw, center[1] * cw, center[2] * cw, center[3] * cw]; 8];
            let mut sum_sq = [[center[0] * center[0] * cw, center[1] * center[1] * cw, center[2] * center[2] * cw, center[3] * center[3] * cw]; 8];
            let mut sum_w = [cw; 8];

            for j in 0..=by {
                for i in -bx..=bx {
                    if j == 0 && i <= 0 {
                        continue;
                    }
                    let dpx = (cos_a / ew) * i as f32 + (sin_a / ew) * j as f32;
                    let dpy = (-sin_a / eh) * i as f32 + (cos_a / eh) * j as f32;
                    let r2 = dpx * dpx + dpy * dpy;
                    if r2 > 1.0 {
                        continue;
                    }
                    let px = center_overlap - cross_overlap * (dpx * dpx);
                    let py = center_overlap - cross_overlap * (dpy * dpy);
                    let mut sw = [0.0f32; 8];
                    sw[0] = (dpy + px).max(0.0).powi(2);
                    sw[2] = (-dpx + py).max(0.0).powi(2);
                    sw[4] = (-dpy + px).max(0.0).powi(2);
                    sw[6] = (dpx + py).max(0.0).powi(2);
                    let rx = inv_sqrt2 * (dpx - dpy);
                    let ry = inv_sqrt2 * (dpx + dpy);
                    let rpx = center_overlap - cross_overlap * (rx * rx);
                    let rpy = center_overlap - cross_overlap * (ry * ry);
                    sw[1] = (ry + rpx).max(0.0).powi(2);
                    sw[3] = (-rx + rpy).max(0.0).powi(2);
                    sw[5] = (-ry + rpx).max(0.0).powi(2);
                    sw[7] = (rx + rpy).max(0.0).powi(2);
                    let sw_sum: f32 = sw.iter().sum();
                    let rad_g = (-std::f32::consts::PI * r2).exp() / sw_sum;
                    let uc = load_ext(img, x + i, y + j);
                    let lc = load_ext(img, x - i, y - j);
                    for k in 0..8 {
                        let wt = sw[k] * rad_g;
                        sum_w[k] += wt;
                        let lk = (k + 4) % 8;
                        sum_w[lk] += wt;
                        for ch in 0..4 {
                            sum_c[k][ch] += uc[ch] * wt;
                            sum_sq[k][ch] += uc[ch] * uc[ch] * wt;
                            sum_c[lk][ch] += lc[ch] * wt;
                            sum_sq[lk][ch] += lc[ch] * lc[ch] * wt;
                        }
                    }
                }
            }
            let mut total_w = 0.0f32;
            let mut acc = [0.0f32; 4];
            for k in 0..8 {
                let m = sum_c[k].map(|v| v / sum_w[k]);
                let sm = sum_sq[k].map(|v| v / sum_w[k]);
                let stddev = (sm[0] - m[0] * m[0]).abs().sqrt()
                    + (sm[1] - m[1] * m[1]).abs().sqrt()
                    + (sm[2] - m[2] * m[2]).abs().sqrt();
                let wt = 1.0 / stddev.max(0.02).powf(sharpness);
                total_w += wt;
                for ch in 0..4 {
                    acc[ch] += m[ch] * wt;
                }
            }
            out_px.push(if total_w == 0.0 { center } else { acc.map(|v| v / total_w) });
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels: out_px })
}

fn bokeh_value(
    px: f32,
    py: f32,
    circumradius: f32,
    ext_angle: f32,
    rotation: f32,
    roundness: f32,
    catadioptric: f32,
) -> f32 {
    if circumradius == 0.0 {
        return 0.0;
    }
    let tau = 2.0 * std::f32::consts::PI;
    let angle = (py.atan2(px) + rotation).rem_euclid(tau);
    let vi = (angle / ext_angle) as i32;
    let a1 = ext_angle * vi as f32 - rotation;
    let a2 = ext_angle * (vi + 1) as f32 - rotation;
    let x1 = a1.cos() * circumradius;
    let y1 = a1.sin() * circumradius;
    let x2 = a2.cos() * circumradius;
    let y2 = a2.sin() * circumradius;
    let lx = x2 - x1;
    let ly = y2 - y1;
    let param = ((px - x1) * lx + (py - y1) * ly) / (lx * lx + ly * ly);
    let cx = x1 + lx * param;
    let cy = y1 + ly * param;
    let d_edge = (cx * cx + cy * cy).sqrt();
    let d_round = d_edge * (1.0 - roundness) + circumradius * roundness;
    let dist = (px * px + py * py).sqrt();
    if dist > d_round {
        return 0.0;
    }
    let cata_d = d_round * catadioptric;
    if dist < cata_d {
        return 0.0;
    }
    if d_round - dist < 1.0 {
        return d_round - dist;
    }
    if catadioptric != 0.0 && dist - cata_d < 1.0 {
        return dist - cata_d;
    }
    1.0
}

/// `CompositorNodeBokehImage` (`compositor/cached_resources/intern/bokeh_kernel.cc`).
/// Blender's node always generates a `512x512` image; `size` is parameterized here.
pub fn blender_bokeh_image(
    size: u32,
    flaps: i32,
    angle_rad: f32,
    roundness: f32,
    catadioptric: f32,
    color_shift: f32,
) -> Result<ImageBuffer, String> {
    if size == 0 || (size as usize).checked_mul(size as usize).is_none_or(|n| n > 16_777_216) {
        return Err("Invalid BokehImage size".into());
    }
    let sides = flaps.clamp(3, 24);
    let round = roundness.clamp(0.0, 1.0);
    let cata = catadioptric.clamp(0.0, 1.0);
    let shift = color_shift.clamp(-1.0, 1.0);
    let ext_angle = ((std::f64::consts::PI * 2.0) / sides as f64) as f32;
    let offset = (std::f64::consts::PI / 2.0 - ext_angle as f64) as f32;
    let rot = angle_rad - offset;
    let cr = size as f32 * 0.5;
    let min_shift = (shift * cr).abs();
    let med_shift = min_shift * 0.5;
    let mut pixels = Vec::with_capacity((size * size) as usize);
    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5 - cr;
            let py = y as f32 + 0.5 - cr;
            let mn = bokeh_value(px, py, cr - min_shift, ext_angle, rot, round, cata);
            let md = bokeh_value(px, py, cr - med_shift, ext_angle, rot, round, cata);
            let mx = bokeh_value(px, py, cr, ext_angle, rot, round, cata);
            let a = (mx + md + mn) / 3.0;
            pixels.push(if shift < 0.0 { [mx, md, mn, a] } else { [mn, md, mx, a] });
        }
    }
    Ok(ImageBuffer { width: size, height: size, pixels })
}

/// `CompositorNodeBokehBlur` constant-size CPU path (`node_composite_bokeh_blur.cc:144-182`).
pub fn blender_bokeh_blur(
    img: &ImageBuffer,
    bokeh: &ImageBuffer,
    size: f32,
    mask: Option<&[f32]>,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    check_image(bokeh)?;
    let radius = (size as i32).max(0);
    if radius == 0 {
        return Ok(img.clone());
    }
    let ks = (radius * 2 + 1) as usize;
    let mut kernel = vec![[0.0f32; 4]; ks * ks];
    let ksf = ks as f32;
    for ky in 0..ks {
        for kx in 0..ks {
            let u = 1.0 - (kx as f32 + 0.5) / ksf;
            let v = 1.0 - (ky as f32 + 0.5) / ksf;
            kernel[ky * ks + kx] = sample_image(bokeh, u, v, InterpMode::Bilinear, ExtensionMode::Extend, ExtensionMode::Extend);
        }
    }
    let (w, h) = (img.width as i32, img.height as i32);
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            if let Some(m) = mask {
                if m[idx] == 0.0 {
                    pixels.push(img.pixels[idx]);
                    continue;
                }
            }
            let mut acc_c = [0.0f32; 4];
            let mut acc_w = [0.0f32; 4];
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let wt = kernel[(dy + radius) as usize * ks + (dx + radius) as usize];
                    let p = load_ext(img, x + dx, y + dy);
                    for ch in 0..4 {
                        acc_c[ch] += p[ch] * wt[ch];
                        acc_w[ch] += wt[ch];
                    }
                }
            }
            let mut out = [0.0f32; 4];
            for ch in 0..4 {
                out[ch] = if acc_w[ch] != 0.0 { acc_c[ch] / acc_w[ch] } else { 0.0 };
            }
            pixels.push(out);
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeLensdist` Horizontal (`node_composite_lens_distortion.cc:359-385`).
pub fn blender_lens_distortion_horizontal(img: &ImageBuffer, dispersion: f32) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let disp_in = dispersion.clamp(0.0, 1.0);
    if disp_in == 0.0 {
        return Ok(img.clone());
    }
    let disp = (disp_in * 5.0) / img.width as f32;
    let (w, h) = (img.width, img.height);
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let nu = (x as f32 + 0.5) / w as f32;
            let nv = (y as f32 + 0.5) / h as f32;
            let r = sample_image(img, nu + disp, nv, InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip);
            let g = img.pixels[(y * w + x) as usize];
            let b = sample_image(img, nu - disp, nv, InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip);
            pixels.push([r[0], g[1], b[2], (r[3] + g[3] + b[3]) / 3.0]);
        }
    }
    Ok(ImageBuffer { width: w, height: h, pixels })
}

/// `CompositorNodeLensdist` Radial (`jitter = false`, `node_composite_lens_distortion.cc:108-295, 433-489`).
pub fn blender_lens_distortion_radial(
    img: &ImageBuffer,
    distortion: f32,
    dispersion: f32,
    fit: bool,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let gd = distortion.clamp(-0.999, 1.0);
    let disp_in = dispersion.clamp(0.0, 1.0);
    if gd == 0.0 && disp_in == 0.0 {
        return Ok(img.clone());
    }
    let disp = disp_in / 4.0;
    let rd = (gd + disp).clamp(-0.999, 1.0);
    let bd = (gd - disp).clamp(-0.999, 1.0);
    let cd = [rd * 4.0, gd * 4.0, bd * 4.0];
    let max_d = rd.max(gd).max(bd);
    let scale = if fit && max_d > 0.0 { 1.0 / (1.0 + 2.0 * max_d) } else { 1.0 / (1.0 + max_d) };
    let dscale = |d: f32, r2: f32| 1.0 / (1.0 + (1.0 - d * r2).max(0.0).sqrt());
    let steps_h = |dist: f32| (dist + 1.0) as i32;
    let (w, h) = (img.width, img.height);
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let ux = scale * (x as f32 + 0.5 - cx) / cx;
            let uy = scale * (y as f32 + 0.5 - cy) / cy;
            let r2 = ux * ux + uy * uy;
            if cd[0] * r2 > 1.0 || cd[1] * r2 > 1.0 || cd[2] * r2 > 1.0 {
                pixels.push([0.0; 4]);
                continue;
            }
            let sr = dscale(cd[0], r2);
            let sg = dscale(cd[1], r2);
            let sb = dscale(cd[2], r2);
            let dr = ((ux * (sr - sg) * w as f32).powi(2) + (uy * (sr - sg) * h as f32).powi(2)).sqrt();
            let db = ((ux * (sg - sb) * w as f32).powi(2) + (uy * (sg - sb) * h as f32).powi(2)).sqrt();
            let steps_r = steps_h(dr);
            let steps_b = steps_h(db);
            let mut acc = [0.0f32; 4];
            let mut integrate = |start: usize, end: usize, steps: i32| {
                let da = cd[end] - cd[start];
                for i in 0..steps {
                    let inc = (i as f32 + 0.5) / steps as f32;
                    let s = dscale(cd[start] + inc * da, r2);
                    let u = ux * s + 0.5;
                    let v = uy * s + 0.5;
                    let c = sample_image(img, u, v, InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip);
                    acc[start] += (1.0 - inc) * c[start];
                    acc[end] += inc * c[end];
                    acc[3] += c[3];
                }
            };
            integrate(0, 1, steps_r);
            integrate(1, 2, steps_b);
            let nsteps = [steps_r as f32, (steps_r + steps_b) as f32, steps_b as f32, (steps_r + steps_b) as f32];
            pixels.push([
                acc[0] * 2.0 / nsteps[0],
                acc[1] * 2.0 / nsteps[1],
                acc[2] * 2.0 / nsteps[2],
                acc[3] / nsteps[3],
            ]);
        }
    }
    Ok(ImageBuffer { width: w, height: h, pixels })
}

/// Exact affine domain realization matching `Scale`, `Rotate`, and `Transform`
/// (`realize_on_domain_operation.cc:40-101, 240-254`).
pub fn blender_transform(
    img: &ImageBuffer,
    tx: f32,
    ty: f32,
    angle_rad: f32,
    scale_x: f32,
    scale_y: f32,
    interp: InterpMode,
    ext_x: ExtensionMode,
    ext_y: ExtensionMode,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let (s, c) = angle_rad.sin_cos();
    let (w, h) = (img.width, img.height);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    // Column-major 2x2 linear part R * S:
    let a = c * scale_x;
    let b = -s * scale_y;
    let d = s * scale_x;
    let e = c * scale_y;
    let det = a * e - b * d;
    if det.abs() < 1e-12 {
        return Err("Degenerate transform matrix".into());
    }
    let inv_a = e / det;
    let inv_b = -b / det;
    let inv_d = -d / det;
    let inv_e = a / det;
    let corr = if interp == InterpMode::Nearest { f32::EPSILON * 10e3 } else { 0.0 };
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let ox = x as f32 + 0.5 - cx - tx;
            let oy = y as f32 + 0.5 - cy - ty;
            let ix = inv_a * ox + inv_b * oy + cx - corr;
            let iy = inv_d * ox + inv_e * oy + cy - corr;
            pixels.push(sample_image(img, ix / w as f32, iy / h as f32, interp, ext_x, ext_y));
        }
    }
    Ok(ImageBuffer { width: w, height: h, pixels })
}

pub fn blender_scale_relative(
    img: &ImageBuffer,
    sx: f32,
    sy: f32,
    interp: InterpMode,
    ext_x: ExtensionMode,
    ext_y: ExtensionMode,
) -> Result<ImageBuffer, String> {
    blender_transform(img, 0.0, 0.0, 0.0, sx, sy, interp, ext_x, ext_y)
}

pub fn blender_rotate(
    img: &ImageBuffer,
    angle_rad: f32,
    interp: InterpMode,
    ext_x: ExtensionMode,
    ext_y: ExtensionMode,
) -> Result<ImageBuffer, String> {
    blender_transform(img, 0.0, 0.0, angle_rad, 1.0, 1.0, interp, ext_x, ext_y)
}

/// `CompositorNodeTonemap` — `RH_SIMPLE` (`node_composite_tone_map.cc:186-254`).
pub fn blender_tonemap_simple(
    img: &ImageBuffer,
    key: f32,
    balance: f32,
    gamma: f32,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    const LUM: [f32; 3] = [0.2126, 0.7152, 0.0722];
    let log_sum: f64 = img
        .pixels
        .iter()
        .map(|p| (p[0] * LUM[0] + p[1] * LUM[1] + p[2] * LUM[2]).max(1e-5).ln() as f64)
        .sum();
    let avg_log = (log_sum / img.pixels.len() as f64) as f32;
    let geom_mean = avg_log.exp();
    let lum_scale = if geom_mean != 0.0 { key.max(0.0) / geom_mean } else { 0.0 };
    let bal = balance.max(0.0);
    let inv_gamma = if gamma.max(0.0) != 0.0 { 1.0 / gamma.max(0.0) } else { 0.0 };
    let pixels = img
        .pixels
        .iter()
        .map(|&p| {
            let mut out = [0.0f32; 4];
            for ch in 0..3 {
                let sc = p[ch] * lum_scale;
                let den = bal + sc;
                let mut tm = if den != 0.0 { sc / den } else { 0.0 };
                if inv_gamma != 0.0 {
                    tm = tm.max(0.0).powf(inv_gamma);
                }
                out[ch] = tm;
            }
            out[3] = p[3];
            out
        })
        .collect();
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeTonemap` — `RD_PHOTORECEPTOR` (`node_composite_tone_map.cc:305-434`).
pub fn blender_tonemap_photoreceptor(
    img: &ImageBuffer,
    intensity_in: f32,
    contrast_in: f32,
    light_adaptation_in: f32,
    chromatic_adaptation_in: f32,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    const LUM: [f32; 3] = [0.2126, 0.7152, 0.0722];
    let n = img.pixels.len() as f64;
    let mut sum_rgb = [0.0f64; 3];
    let mut sum_log = 0.0f64;
    let mut min_l = f32::INFINITY;
    let mut max_l = f32::NEG_INFINITY;
    for p in &img.pixels {
        for ch in 0..3 {
            sum_rgb[ch] += p[ch] as f64;
        }
        let l = p[0] * LUM[0] + p[1] * LUM[1] + p[2] * LUM[2];
        sum_log += l.max(1e-5).ln() as f64;
        min_l = min_l.min(l);
        max_l = max_l.max(l);
    }
    let mean_rgb = [(sum_rgb[0] / n) as f32, (sum_rgb[1] / n) as f32, (sum_rgb[2] / n) as f32];
    let mean_l = mean_rgb[0] * LUM[0] + mean_rgb[1] * LUM[1] + mean_rgb[2] * LUM[2];
    let ca = chromatic_adaptation_in.clamp(0.0, 1.0);
    let la = light_adaptation_in.clamp(0.0, 1.0);
    let global_adapt = [
        mean_l * (1.0 - ca) + mean_rgb[0] * ca,
        mean_l * (1.0 - ca) + mean_rgb[1] * ca,
        mean_l * (1.0 - ca) + mean_rgb[2] * ca,
    ];
    let contrast = if contrast_in.max(0.0) != 0.0 {
        contrast_in.max(0.0)
    } else {
        let log_max = max_l.max(1e-5).ln();
        let log_min = min_l.max(1e-5).ln();
        if log_max == log_min {
            1.0
        } else {
            let avg_log = (sum_log / n) as f32;
            let lum_key = (log_max - avg_log) / (log_max - log_min);
            0.3 + 0.7 * lum_key.powf(1.4)
        }
    };
    let intensity = (-intensity_in).exp();
    let pixels = img
        .pixels
        .iter()
        .map(|&p| {
            let l = p[0] * LUM[0] + p[1] * LUM[1] + p[2] * LUM[2];
            let mut out = [0.0f32; 4];
            for ch in 0..3 {
                let local = l * (1.0 - ca) + p[ch] * ca;
                let adapt = global_adapt[ch] * (1.0 - la) + local * la;
                let semi = (intensity * adapt).powf(contrast);
                let den = p[ch] + semi;
                out[ch] = if den != 0.0 { p[ch] / den } else { 0.0 };
            }
            out[3] = p[3];
            out
        })
        .collect();
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeMapUV` (`node_composite_map_uv.cc:201-228`).
pub fn blender_map_uv(
    img: &ImageBuffer,
    uv: &ImageBuffer,
    interp: InterpMode,
    ext_x: ExtensionMode,
    ext_y: ExtensionMode,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    check_image(uv)?;
    let pixels = uv
        .pixels
        .iter()
        .map(|&u| {
            let c = sample_image(img, u[0], u[1], interp, ext_x, ext_y);
            let a = u[2];
            [c[0] * a, c[1] * a, c[2] * a, c[3] * a]
        })
        .collect();
    Ok(ImageBuffer { width: uv.width, height: uv.height, pixels })
}

fn jfa_pass(input: &[[i32; 2]], w: i32, h: i32, step: i32) -> Vec<[i32; 2]> {
    let mut out = vec![[-1, -1]; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut best = [0, 0];
            let mut best_d2 = f32::MAX;
            for j in -1..=1 {
                for i in -1..=1 {
                    let nx = x + i * step;
                    let ny = y + j * step;
                    if nx < 0 || nx >= w || ny < 0 || ny >= h {
                        continue;
                    }
                    let seed = input[(ny * w + nx) as usize];
                    if seed == [-1, -1] {
                        continue;
                    }
                    let dx = seed[0] as f32 - x as f32;
                    let dy = seed[1] as f32 - y as f32;
                    let d2 = dx * dx + dy * dy;
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best = seed;
                    }
                }
            }
            out[(y * w + x) as usize] = if best_d2 != f32::MAX { best } else { [-1, -1] };
        }
    }
    out
}

pub(crate) fn run_jfa(seed: &[[i32; 2]], w: i32, h: i32) -> Vec<[i32; 2]> {
    let mut cur = jfa_pass(seed, w, h, 1);
    let mut step = (w.max(h) as u32).next_power_of_two() as i32 / 2;
    while step != 0 {
        cur = jfa_pass(&cur, w, h, step);
        step /= 2;
    }
    cur
}

/// `CompositorNodeDoubleEdgeMask` (`node_composite_double_edge_mask.cc:119-290`).
pub fn blender_double_edge_mask(
    outer_mask: &[f32],
    inner_mask: &[f32],
    width: u32,
    height: u32,
    image_edges: bool,
    only_inside_outer: bool,
) -> Result<ImageBuffer, String> {
    let n = (width as usize).checked_mul(height as usize).ok_or("DoubleEdgeMask overflow")?;
    if n == 0 || outer_mask.len() != n || inner_mask.len() != n {
        return Err("DoubleEdgeMask dimension mismatch".into());
    }
    let (w, h) = (width as i32, height as i32);
    let include_all_inner = !only_inside_outer;
    let mut inner_bnd = vec![[-1, -1]; n];
    let mut outer_bnd = vec![[-1, -1]; n];
    for y in 0..h {
        for x in 0..w {
            let mut hi = false;
            let mut ho = false;
            for j in -1..=1 {
                for i in -1..=1 {
                    if i == 0 && j == 0 {
                        continue;
                    }
                    let ix = (x + i).clamp(0, w - 1);
                    let iy = (y + j).clamp(0, h - 1);
                    if inner_mask[(iy * w + ix) as usize] == 0.0 {
                        hi = true;
                    }
                    let ox = x + i;
                    let oy = y + j;
                    let ov = if ox < 0 || ox >= w || oy < 0 || oy >= h {
                        if image_edges { 0.0 } else { 1.0 }
                    } else {
                        outer_mask[(oy * w + ox) as usize]
                    };
                    if ov == 0.0 {
                        ho = true;
                    }
                    if hi && ho {
                        break;
                    }
                }
            }
            let idx = (y * w + x) as usize;
            let is_in = inner_mask[idx] > 0.0;
            let is_out = outer_mask[idx] > 0.0;
            if is_in && hi && (is_out || include_all_inner) {
                inner_bnd[idx] = [x, y];
            }
            if is_out && !is_in && ho {
                outer_bnd[idx] = [x, y];
            }
        }
    }
    let fi = run_jfa(&inner_bnd, w, h);
    let fo = run_jfa(&outer_bnd, w, h);
    let mut pixels = Vec::with_capacity(n);
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            let g = if inner_mask[idx] != 0.0 {
                1.0
            } else if outer_mask[idx] == 0.0 {
                0.0
            } else {
                let ib = fi[idx];
                let ob = fo[idx];
                let di = ((x as f32 - ib[0] as f32).powi(2) + (y as f32 - ib[1] as f32).powi(2)).sqrt();
                let do_ = ((x as f32 - ob[0] as f32).powi(2) + (y as f32 - ob[1] as f32).powi(2)).sqrt();
                do_ / (do_ + di)
            };
            pixels.push([g, g, g, 1.0]);
        }
    }
    Ok(ImageBuffer { width, height, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w271_c_unit_checks() {
        let img = ImageBuffer::solid(4, 4, [0.4, 0.5, 0.6, 1.0]);
        let kc = blender_kuwahara_classic(&img, 1.0).unwrap();
        assert!((kc.pixels[5][0] - 0.4).abs() < 1e-6);
        let ka = blender_kuwahara_anisotropic(&img, 2.0, 1, 0.5, 1.0).unwrap();
        assert!((ka.pixels[5][1] - 0.5).abs() < 1e-5);
        let bk = blender_bokeh_image(16, 5, 0.0, 0.0, 0.0, 0.0).unwrap();
        assert_eq!(bk.pixels.len(), 256);
        assert!(bk.pixels[8 * 16 + 8][0] > 0.9);
        let bb = blender_bokeh_blur(&img, &bk, 1.0, None).unwrap();
        assert!((bb.pixels[5][2] - 0.6).abs() < 1e-5);
        let tr = blender_transform(&img, 0.0, 0.0, 0.0, 1.0, 1.0, InterpMode::Bilinear, ExtensionMode::Extend, ExtensionMode::Extend).unwrap();
        assert!((tr.pixels[5][0] - 0.4).abs() < 1e-6);
        let tm = blender_tonemap_simple(&img, 0.18, 1.0, 1.0).unwrap();
        assert!(tm.pixels[0][0] > 0.0 && tm.pixels[0][0] < 1.0);
        let tp = blender_tonemap_photoreceptor(&img, 0.0, 0.0, 0.5, 0.5).unwrap();
        assert!(tp.pixels[0][1] > 0.0 && tp.pixels[0][1] < 1.0);
    }
}

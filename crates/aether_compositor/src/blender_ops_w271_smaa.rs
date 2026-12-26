//! Pure-Rust Blender 5.2.2 LTS SMAA anti-aliasing ported directly from:
//! - `compositor/algorithms/intern/smaa.cc` (MIT / GPL-2.0-or-later)
//! - `compositor/cached_resources/intern/smaa_precomputed_textures.cc`
//! - `nodes/composite/nodes/node_composite_anti_aliasing.cc`
//! - `nodes/composite/nodes/node_composite_depth_combine.cc` (`Anti-Alias = true`)
//!
//! Embedded lookup tables `smaa_area.bin` (160x560 RG8) and `smaa_search.bin` (64x16 R8)
//! are extracted verbatim from MIT-licensed `blenlib/intern/smaa_textures.cc` (Jimenez et al. 2013).
use crate::blender_ops_w269::ExtensionMode;
use crate::blender_ops_w271_c::{sample_image, InterpMode};
use crate::{check_image, ImageBuffer};

const SMAA_AREA_BYTES: &[u8; 160 * 560 * 2] = include_bytes!("smaa_area.bin");
const SMAA_SEARCH_BYTES: &[u8; 64 * 16] = include_bytes!("smaa_search.bin");

const MAX_SEARCH_STEPS: f32 = 16.0;
const MAX_SEARCH_STEPS_DIAG: f32 = 8.0;
const AREATEX_MAX_DIST: f32 = 16.0;
const AREATEX_MAX_DIST_DIAG: f32 = 20.0;
const AREATEX_PX_X: f32 = 1.0 / 160.0;
const AREATEX_PX_Y: f32 = 1.0 / 560.0;
const AREATEX_SUBTEX_SIZE: f32 = 1.0 / 7.0;
const SEARCHTEX_W: f32 = 66.0;
const SEARCHTEX_H: f32 = 33.0;
const SEARCHTEX_PACKED_W: f32 = 64.0;
const SEARCHTEX_PACKED_H: f32 = 16.0;

#[inline]
fn step(edge: f32, x: f32) -> f32 {
    if x < edge { 0.0 } else { 1.0 }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a * (1.0 - t) + b * t
}

#[inline]
fn sample_ext_b(img: &ImageBuffer, u: f32, v: f32) -> [f32; 4] {
    sample_image(img, u, v, InterpMode::Bilinear, ExtensionMode::Extend, ExtensionMode::Extend)
}

#[inline]
fn sample_ext_n(img: &ImageBuffer, u: f32, v: f32) -> [f32; 4] {
    sample_image(img, u, v, InterpMode::Nearest, ExtensionMode::Extend, ExtensionMode::Extend)
}

#[inline]
fn sample_off_b(img: &ImageBuffer, u: f32, v: f32, ox: i32, oy: i32) -> [f32; 4] {
    sample_ext_b(img, u + ox as f32 / img.width as f32, v + oy as f32 / img.height as f32)
}

#[inline]
fn sample_off_n(img: &ImageBuffer, u: f32, v: f32, ox: i32, oy: i32) -> [f32; 4] {
    sample_ext_n(img, u + ox as f32 / img.width as f32, v + oy as f32 / img.height as f32)
}

#[inline]
fn sample_area_lut(u: f32, v: f32) -> [f32; 2] {
    let tx = u * 160.0 - 0.5;
    let ty = v * 560.0 - 0.5;
    let xf = tx.floor();
    let yf = ty.floor();
    let x1 = (xf as i32).clamp(0, 159);
    let y1 = (yf as i32).clamp(0, 559);
    let x2 = (xf as i32 + 1).clamp(0, 159);
    let y2 = (yf as i32 + 1).clamp(0, 559);
    let fx = tx - xf;
    let fy = ty - yf;
    let fetch = |x: i32, y: i32| -> [f32; 2] {
        let i = (y as usize * 160 + x as usize) * 2;
        [SMAA_AREA_BYTES[i] as f32 / 255.0, SMAA_AREA_BYTES[i + 1] as f32 / 255.0]
    };
    let p00 = fetch(x1, y1);
    let p10 = fetch(x2, y1);
    let p01 = fetch(x1, y2);
    let p11 = fetch(x2, y2);
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    [
        p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11,
        p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11,
    ]
}

#[inline]
fn sample_search_lut(u: f32, v: f32) -> f32 {
    let tx = u * 64.0 - 0.5;
    let ty = v * 16.0 - 0.5;
    let xf = tx.floor();
    let yf = ty.floor();
    let x1 = (xf as i32).clamp(0, 63);
    let y1 = (yf as i32).clamp(0, 15);
    let x2 = (xf as i32 + 1).clamp(0, 63);
    let y2 = (yf as i32 + 1).clamp(0, 15);
    let fx = tx - xf;
    let fy = ty - yf;
    let fetch = |x: i32, y: i32| SMAA_SEARCH_BYTES[y as usize * 64 + x as usize] as f32 / 255.0;
    let p00 = fetch(x1, y1);
    let p10 = fetch(x2, y1);
    let p01 = fetch(x1, y2);
    let p11 = fetch(x2, y2);
    p00 * (1.0 - fx) * (1.0 - fy) + p10 * fx * (1.0 - fy) + p01 * (1.0 - fx) * fy + p11 * fx * fy
}

#[inline]
fn decode_diag2(e: [f32; 2]) -> [f32; 2] {
    [(e[0] * (5.0 * e[0] - 5.0 * 0.75).abs()).round(), e[1].round()]
}

#[inline]
fn decode_diag4(e: [f32; 4]) -> [f32; 4] {
    [
        (e[0] * (5.0 * e[0] - 5.0 * 0.75).abs()).round(),
        e[1].round(),
        (e[2] * (5.0 * e[2] - 5.0 * 0.75).abs()).round(),
        e[3].round(),
    ]
}

fn search_diag1(edges: &ImageBuffer, u: f32, v: f32, dx: f32, dy: f32) -> (f32, f32, [f32; 2]) {
    let (mut cx, mut cy, mut cz, mut cw) = (u, v, -1.0f32, 1.0f32);
    let (tx, ty) = (1.0 / edges.width as f32, 1.0 / edges.height as f32);
    let mut e = [0.0f32; 2];
    while cz < MAX_SEARCH_STEPS_DIAG - 1.0 && cw > 0.9 {
        cx += tx * dx;
        cy += ty * dy;
        cz += 1.0;
        let s = sample_ext_n(edges, cx, cy);
        e = [s[0], s[1]];
        cw = 0.5 * (e[0] + e[1]);
    }
    (cz, cw, e)
}

fn search_diag2(edges: &ImageBuffer, u: f32, v: f32, dx: f32, dy: f32) -> (f32, f32, [f32; 2]) {
    let (mut cx, mut cy, mut cz, mut cw) = (u + 0.25 / edges.width as f32, v, -1.0f32, 1.0f32);
    let (tx, ty) = (1.0 / edges.width as f32, 1.0 / edges.height as f32);
    let mut e = [0.0f32; 2];
    while cz < MAX_SEARCH_STEPS_DIAG - 1.0 && cw > 0.9 {
        cx += tx * dx;
        cy += ty * dy;
        cz += 1.0;
        let s = sample_ext_b(edges, cx, cy);
        e = decode_diag2([s[0], s[1]]);
        cw = 0.5 * (e[0] + e[1]);
    }
    (cz, cw, e)
}

fn area_diag(dx: f32, dy: f32, e0: f32, e1: f32, offset: f32) -> [f32; 2] {
    let u = (AREATEX_MAX_DIST_DIAG * e0 + dx) * AREATEX_PX_X + 0.5 * AREATEX_PX_X + 0.5;
    let v = (AREATEX_MAX_DIST_DIAG * e1 + dy) * AREATEX_PX_Y + 0.5 * AREATEX_PX_Y + AREATEX_SUBTEX_SIZE * offset;
    sample_area_lut(u, v)
}

fn area_ortho(dx: f32, dy: f32, e1: f32, e2: f32, offset: f32) -> [f32; 2] {
    let u = (AREATEX_MAX_DIST * (4.0 * e1).round() + dx) * AREATEX_PX_X + 0.5 * AREATEX_PX_X;
    let v = (AREATEX_MAX_DIST * (4.0 * e2).round() + dy) * AREATEX_PX_Y + 0.5 * AREATEX_PX_Y + AREATEX_SUBTEX_SIZE * offset;
    sample_area_lut(u, v)
}

fn search_length(e0: f32, e1: f32, offset: f32) -> f32 {
    let sx = (SEARCHTEX_W * 0.5 - 1.0) / SEARCHTEX_PACKED_W;
    let sy = (SEARCHTEX_H * -1.0 + 1.0) / SEARCHTEX_PACKED_H;
    let bx = (SEARCHTEX_W * offset + 0.5) / SEARCHTEX_PACKED_W;
    let by = (SEARCHTEX_H - 0.5) / SEARCHTEX_PACKED_H;
    sample_search_lut(sx * e0 + bx, sy * e1 + by)
}

fn search_x_left(edges: &ImageBuffer, mut u: f32, v: f32, end: f32) -> f32 {
    let mut e = [0.0f32, 1.0f32];
    let step_x = 2.0 / edges.width as f32;
    while u > end && e[1] > 0.8281 && e[0] == 0.0 {
        let s = sample_ext_b(edges, u, v);
        e = [s[0], s[1]];
        u -= step_x;
    }
    let off = -(255.0 / 127.0) * search_length(e[0], e[1], 0.0) + 3.25;
    u + off / edges.width as f32
}

fn search_x_right(edges: &ImageBuffer, mut u: f32, v: f32, end: f32) -> f32 {
    let mut e = [0.0f32, 1.0f32];
    let step_x = 2.0 / edges.width as f32;
    while u < end && e[1] > 0.8281 && e[0] == 0.0 {
        let s = sample_ext_b(edges, u, v);
        e = [s[0], s[1]];
        u += step_x;
    }
    let off = -(255.0 / 127.0) * search_length(e[0], e[1], 0.5) + 3.25;
    u - off / edges.width as f32
}

fn search_y_up(edges: &ImageBuffer, u: f32, mut v: f32, end: f32) -> f32 {
    let mut e = [1.0f32, 0.0f32];
    let step_y = 2.0 / edges.height as f32;
    while v > end && e[0] > 0.8281 && e[1] == 0.0 {
        let s = sample_ext_b(edges, u, v);
        e = [s[0], s[1]];
        v -= step_y;
    }
    let off = -(255.0 / 127.0) * search_length(e[1], e[0], 0.0) + 3.25;
    v + off / edges.height as f32
}

fn search_y_down(edges: &ImageBuffer, u: f32, mut v: f32, end: f32) -> f32 {
    let mut e = [1.0f32, 0.0f32];
    let step_y = 2.0 / edges.height as f32;
    while v < end && e[0] > 0.8281 && e[1] == 0.0 {
        let s = sample_ext_b(edges, u, v);
        e = [s[0], s[1]];
        v += step_y;
    }
    let off = -(255.0 / 127.0) * search_length(e[1], e[0], 0.5) + 3.25;
    v - off / edges.height as f32
}

fn calc_diag_weights(edges: &ImageBuffer, u: f32, v: f32, e: [f32; 2]) -> [f32; 2] {
    let wf = edges.width as f32;
    let hf = edges.height as f32;
    let mut wx = 0.0f32;
    let mut wy = 0.0f32;

    let (dx, dz, end) = if e[0] > 0.0 {
        let (nx, nz, en) = search_diag1(edges, u, v, -1.0, 1.0);
        (nx + if en[1] > 0.9 { 1.0 } else { 0.0 }, nz, en)
    } else {
        (0.0, 0.0, [0.0, 0.0])
    };
    let _ = end;
    let (dy, dw, _) = search_diag1(edges, u, v, 1.0, -1.0);
    if dx + dy > 2.0 {
        let lx = u + (-dx + 0.25) / wf;
        let ly = v + dx / hf;
        let rx = u + dy / wf;
        let ry = v + (-dy - 0.25) / hf;
        let le = sample_off_b(edges, lx, ly, -1, 0);
        let re = sample_off_b(edges, rx, ry, 1, 0);
        let dec = decode_diag4([le[0], le[1], re[0], re[1]]);
        let (cx, cy, cz, cw) = (dec[1], dec[0], dec[3], dec[2]);
        let mut cc0 = 2.0 * cx + cy;
        let mut cc1 = 2.0 * cz + cw;
        cc0 = lerp(cc0, 0.0, step(0.9, dz));
        cc1 = lerp(cc1, 0.0, step(0.9, dw));
        let a = area_diag(dx, dy, cc0, cc1, 0.0);
        wx += a[0];
        wy += a[1];
    }

    let (dx, dz, _) = search_diag2(edges, u, v, -1.0, -1.0);
    let (dy, dw) = if sample_off_n(edges, u, v, 1, 0)[0] > 0.0 {
        let (px, pw, en) = search_diag2(edges, u, v, 1.0, 1.0);
        (px + if en[1] > 0.9 { 1.0 } else { 0.0 }, pw)
    } else {
        (0.0, 0.0)
    };
    if dx + dy > 2.0 {
        let lx = u - dx / wf;
        let ly = v - dx / hf;
        let rx = u + dy / wf;
        let ry = v + dy / hf;
        let cx = sample_off_b(edges, lx, ly, -1, 0)[1];
        let cy = sample_off_b(edges, lx, ly, 0, -1)[0];
        let le = sample_off_b(edges, rx, ry, 1, 0);
        let cz = le[1];
        let cw = le[0];
        let mut cc0 = 2.0 * cx + cy;
        let mut cc1 = 2.0 * cz + cw;
        cc0 = lerp(cc0, 0.0, step(0.9, dz));
        cc1 = lerp(cc1, 0.0, step(0.9, dw));
        let a = area_diag(dx, dy, cc0, cc1, 0.0);
        wx += a[1];
        wy += a[0];
    }
    [wx, wy]
}

fn smaa_core(
    input: &ImageBuffer,
    luma_coeffs: [f32; 3],
    threshold: f32,
    lca_factor: f32,
    corner_rounding: i32,
    is_scalar: bool,
) -> ImageBuffer {
    let (w, h) = (input.width, input.height);
    let (wf, hf) = (w as f32, h as f32);
    let luma = |p: [f32; 4]| p[0] * luma_coeffs[0] + p[1] * luma_coeffs[1] + p[2] * luma_coeffs[2];

    // Pass 1: Edge detection
    let mut edge_px = vec![[0.0f32; 4]; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / wf;
            let v = (y as f32 + 0.5) / hf;
            let l = luma(sample_ext_n(input, u, v));
            let l_l = luma(sample_ext_n(input, u - 1.0 / wf, v));
            let l_t = luma(sample_ext_n(input, u, v - 1.0 / hf));
            let d0 = (l - l_l).abs();
            let d1 = (l - l_t).abs();
            let mut e0 = step(threshold, d0);
            let mut e1 = step(threshold, d1);
            if e0 + e1 == 0.0 {
                continue;
            }
            let l_r = luma(sample_ext_n(input, u + 1.0 / wf, v));
            let l_b = luma(sample_ext_n(input, u, v + 1.0 / hf));
            let d2 = (l - l_r).abs();
            let d3 = (l - l_b).abs();
            let mut md0 = d0.max(d2);
            let mut md1 = d1.max(d3);
            let l_ll = luma(sample_ext_n(input, u - 2.0 / wf, v));
            let l_tt = luma(sample_ext_n(input, u, v - 2.0 / hf));
            md0 = md0.max((l_l - l_ll).abs());
            md1 = md1.max((l_t - l_tt).abs());
            let final_d = md0.max(md1);
            e0 *= step(final_d, lca_factor * d0);
            e1 *= step(final_d, lca_factor * d1);
            edge_px[(y * w + x) as usize] = [e0, e1, 0.0, 1.0];
        }
    }
    let edges = ImageBuffer { width: w, height: h, pixels: edge_px };

    // Pass 2: Blending weights
    let mut weight_px = vec![[0.0f32; 4]; (w * h) as usize];
    let cr_scale = 1.0 - corner_rounding as f32 / 100.0;
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / wf;
            let v = (y as f32 + 0.5) / hf;
            let px_x = u * wf;
            let px_y = v * hf;
            let o0x = u - 0.25 / wf;
            let o0y = v - 0.125 / hf;
            let o0z = u + 1.25 / wf;
            let o0w = v - 0.125 / hf;
            let o1x = u - 0.125 / wf;
            let o1y = v - 0.25 / hf;
            let o1z = u - 0.125 / wf;
            let o1w = v + 1.25 / hf;
            let o2x = o0x - 2.0 * MAX_SEARCH_STEPS / wf;
            let o2y = o0z + 2.0 * MAX_SEARCH_STEPS / wf;
            let o2z = o1y - 2.0 * MAX_SEARCH_STEPS / hf;
            let o2w = o1w + 2.0 * MAX_SEARCH_STEPS / hf;

            let es = sample_ext_n(&edges, u, v);
            let mut ex = es[0];
            let ey = es[1];
            let mut wt = [0.0f32; 4];

            if ey > 0.0 {
                let diag = calc_diag_weights(&edges, u, v, [ex, ey]);
                wt[0] = diag[0];
                wt[1] = diag[1];
                if wt[0] == -wt[1] {
                    let cx = search_x_left(&edges, o0x, o0y, o2x);
                    let cy = o1y;
                    let e1 = sample_ext_b(&edges, cx, cy)[0];
                    let cz = search_x_right(&edges, o0z, o0w, o2y);
                    let dx = (wf * cx - px_x).round().abs();
                    let dy = (wf * cz - px_x).round().abs();
                    let e2 = sample_off_b(&edges, cz, cy, 1, 0)[0];
                    let a = area_ortho(dx.sqrt(), dy.sqrt(), e1, e2, 0.0);
                    let mut cw = a;
                    let lr0 = step(dx, dy);
                    let lr1 = step(dy, dx);
                    let r0 = cr_scale * lr0 / (lr0 + lr1);
                    let r1 = cr_scale * lr1 / (lr0 + lr1);
                    let fx = (1.0 - r0 * sample_off_b(&edges, cx, v, 0, 1)[0] - r1 * sample_off_b(&edges, cz, v, 1, 1)[0]).clamp(0.0, 1.0);
                    let fy = (1.0 - r0 * sample_off_b(&edges, cx, v, 0, -2)[0] - r1 * sample_off_b(&edges, cz, v, 1, -2)[0]).clamp(0.0, 1.0);
                    cw[0] *= fx;
                    cw[1] *= fy;
                    wt[0] = cw[0];
                    wt[1] = cw[1];
                } else {
                    ex = 0.0;
                }
            }
            if ex > 0.0 {
                let cy = search_y_up(&edges, o1x, o1y, o2z);
                let cx = o0x;
                let e1 = sample_ext_b(&edges, cx, cy)[1];
                let cz = search_y_down(&edges, o1z, o1w, o2w);
                let dx = (hf * cy - px_y).round().abs();
                let dy = (hf * cz - px_y).round().abs();
                let e2 = sample_off_b(&edges, cx, cz, 0, 1)[1];
                let a = area_ortho(dx.sqrt(), dy.sqrt(), e1, e2, 0.0);
                let mut cw = a;
                let lr0 = step(dx, dy);
                let lr1 = step(dy, dx);
                let r0 = cr_scale * lr0 / (lr0 + lr1);
                let r1 = cr_scale * lr1 / (lr0 + lr1);
                let fx = (1.0 - r0 * sample_off_b(&edges, u, cy, 1, 0)[1] - r1 * sample_off_b(&edges, u, cz, 1, 1)[1]).clamp(0.0, 1.0);
                let fy = (1.0 - r0 * sample_off_b(&edges, u, cy, -2, 0)[1] - r1 * sample_off_b(&edges, u, cz, -2, 1)[1]).clamp(0.0, 1.0);
                cw[0] *= fx;
                cw[1] *= fy;
                wt[2] = cw[0];
                wt[3] = cw[1];
            }
            weight_px[(y * w + x) as usize] = wt;
        }
    }
    let weights = ImageBuffer { width: w, height: h, pixels: weight_px };

    // Pass 3: Neighborhood blending
    let mut out_px = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / wf;
            let v = (y as f32 + 0.5) / hf;
            let ax = sample_ext_b(&weights, u + 1.0 / wf, v)[3];
            let ay = sample_ext_b(&weights, u, v + 1.0 / hf)[1];
            let az = sample_ext_b(&weights, u, v)[2];
            let aw = sample_ext_b(&weights, u, v)[0];
            let c = if ax + ay + az + aw < 1e-5 {
                sample_ext_b(input, u, v)
            } else {
                let horiz = ax.max(az) > ay.max(aw);
                let (ox, oy, oz, ow, bx, by) = if horiz {
                    (ax, 0.0, az, 0.0, ax, az)
                } else {
                    (0.0, ay, 0.0, aw, ay, aw)
                };
                let bsum = bx + by;
                let (wx, wy) = (bx / bsum, by / bsum);
                let c1 = sample_ext_b(input, u + ox / wf, v + oy / hf);
                let c2 = sample_ext_b(input, u - oz / wf, v - ow / hf);
                [
                    wx * c1[0] + wy * c2[0],
                    wx * c1[1] + wy * c2[1],
                    wx * c1[2] + wy * c2[2],
                    wx * c1[3] + wy * c2[3],
                ]
            };
            out_px.push(if is_scalar { [c[0], c[0], c[0], 1.0] } else { c });
        }
    }
    ImageBuffer { width: w, height: h, pixels: out_px }
}

/// Internal SMAA 1x for scalar float masks (used by `CompositorNodeCornerPin`, `COM_algorithm_smaa.hh:16-21`).
pub(crate) fn smaa_float(mask: &ImageBuffer) -> ImageBuffer {
    smaa_core(mask, [1.0, 0.0, 0.0], 0.1, 2.0, 25, true)
}

/// `CompositorNodeAntiAliasing` (`node_composite_anti_aliasing.cc:53-85`).
pub fn blender_anti_aliasing(
    img: &ImageBuffer,
    threshold: f32,
    contrast_limit: f32,
    corner_rounding: f32,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let t = threshold.clamp(0.0, 1.0) * 0.5;
    let lca = contrast_limit.max(0.0);
    let cr = (corner_rounding.clamp(0.0, 1.0) * 100.0) as i32;
    Ok(smaa_core(img, [0.2126, 0.7152, 0.0722], t, lca, cr, false))
}

/// `CompositorNodeZcombine` with `Anti-Alias = true` (`node_composite_depth_combine.cc:229-350`).
pub fn blender_z_combine_aa(
    a: &ImageBuffer,
    depth_a: &[f32],
    b: &ImageBuffer,
    depth_b: &[f32],
    use_alpha: bool,
) -> Result<(ImageBuffer, ImageBuffer), String> {
    check_image(a)?;
    check_image(b)?;
    if a.width != b.width || a.height != b.height || depth_a.len() != a.pixels.len() || depth_b.len() != b.pixels.len() {
        return Err("ZCombine AA dimension mismatch".into());
    }
    let mask_px: Vec<[f32; 4]> = depth_a
        .iter()
        .zip(depth_b.iter())
        .map(|(&za, &zb)| {
            let m = if za < zb { 1.0 } else { 0.0 };
            [m, 0.0, 0.0, 1.0]
        })
        .collect();
    let mask_buf = ImageBuffer { width: a.width, height: a.height, pixels: mask_px };
    let aa_mask = smaa_core(&mask_buf, [1.0, 0.0, 0.0], 0.1, 2.0, 25, true);

    let mut img_px = Vec::with_capacity(a.pixels.len());
    let mut z_px = Vec::with_capacity(a.pixels.len());
    for i in 0..a.pixels.len() {
        let ca = a.pixels[i];
        let cb = b.pixels[i];
        let mv = aa_mask.pixels[i][0];
        let fg = [lerp(cb[0], ca[0], mv), lerp(cb[1], ca[1], mv), lerp(cb[2], ca[2], mv), lerp(cb[3], ca[3], mv)];
        let bg = [lerp(ca[0], cb[0], mv), lerp(ca[1], cb[1], mv), lerp(ca[2], cb[2], mv), lerp(ca[3], cb[3], mv)];
        let fac = if use_alpha { fg[3] } else { 1.0 };
        let mut out = [lerp(bg[0], fg[0], fac), lerp(bg[1], fg[1], fac), lerp(bg[2], fg[2], fac), lerp(bg[3], fg[3], fac)];
        if use_alpha {
            out[3] = cb[3].max(ca[3]);
        }
        img_px.push(out);
        let cz = depth_a[i].min(depth_b[i]);
        z_px.push([cz, cz, cz, 1.0]);
    }
    Ok((
        ImageBuffer { width: a.width, height: a.height, pixels: img_px },
        ImageBuffer { width: a.width, height: a.height, pixels: z_px },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smaa_solid_and_diagonal_edge() {
        let solid = ImageBuffer::solid(8, 8, [0.3, 0.5, 0.7, 1.0]);
        let aa = blender_anti_aliasing(&solid, 0.2, 2.0, 0.25).unwrap();
        assert!((aa.pixels[20][0] - 0.3).abs() < 1e-6);
        let mut diag = ImageBuffer::solid(16, 16, [0.0, 0.0, 0.0, 1.0]);
        for y in 0..16 {
            for x in 0..16 {
                if x * 2 > y + 2 {
                    diag.pixels[y * 16 + x] = [1.0, 1.0, 1.0, 1.0];
                }
            }
        }
        let aa_d = blender_anti_aliasing(&diag, 0.2, 2.0, 0.25).unwrap();
        assert!(aa_d.pixels.iter().any(|p| p[0] > 0.01 && p[0] < 0.99));
    }
}

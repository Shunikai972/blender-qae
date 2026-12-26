//! Pure-Rust Blender 5.2.2 LTS compositor Lot A (wave 271) ported directly from:
//! - `nodes/composite/nodes/node_composite_blur.cc`
//! - `blenlib/intern/math_filter.cc`
//! - `compositor/cached_resources/intern/symmetric_separable_blur_weights.cc`
//! - `compositor/cached_resources/intern/symmetric_blur_weights.cc`
//! - `compositor/algorithms/intern/symmetric_separable_blur.cc`
//! - `compositor/algorithms/intern/recursive_gaussian_blur.cc`
//! - `compositor/algorithms/intern/deriche_gaussian_blur.cc`
//! - `compositor/cached_resources/intern/deriche_gaussian_coefficients.cc`
//! - `compositor/algorithms/intern/van_vliet_gaussian_blur.cc`
//! - `compositor/cached_resources/intern/van_vliet_gaussian_coefficients.cc`
//! - `nodes/composite/nodes/node_composite_convolve.cc` & `compositor/algorithms/intern/convolve.cc`
//! - `nodes/composite/nodes/node_composite_bilateral_blur.cc`
//! - `nodes/composite/nodes/node_composite_mask_to_sdf.cc` & `compositor/algorithms/intern/jump_flooding.cc`
//! - `nodes/composite/nodes/node_composite_depth_combine.cc`
use crate::{check_image, ImageBuffer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlurType {
    Flat,
    Tent,
    Quadratic,
    Cubic,
    Gauss,
    FastGauss,
    Catrom,
    Mitch,
}

#[inline]
fn filt_quadratic(mut x: f32) -> f32 {
    if x < 0.0 {
        x = -x;
    }
    if x < 0.5 {
        0.75 - x * x
    } else if x < 1.5 {
        0.50 * (x - 1.5) * (x - 1.5)
    } else {
        0.0
    }
}

#[inline]
fn filt_cubic(mut x: f32) -> f32 {
    let x2 = x * x;
    if x < 0.0 {
        x = -x;
    }
    if x < 1.0 {
        0.5 * x * x2 - x2 + 2.0 / 3.0
    } else if x < 2.0 {
        let d = 2.0 - x;
        d * d * d / 6.0
    } else {
        0.0
    }
}

#[inline]
fn filt_catrom(mut x: f32) -> f32 {
    let x2 = x * x;
    if x < 0.0 {
        x = -x;
    }
    if x < 1.0 {
        1.5 * x2 * x - 2.5 * x2 + 1.0
    } else if x < 2.0 {
        -0.5 * x2 * x + 2.5 * x2 - 4.0 * x + 2.0
    } else {
        0.0
    }
}

#[inline]
fn filt_mitchell(x: f32) -> f32 {
    let b = 1.0_f32 / 3.0;
    let c = 1.0_f32 / 3.0;
    let p0 = (6.0 - 2.0 * b) / 6.0;
    let p2 = (-18.0 + 12.0 * b + 6.0 * c) / 6.0;
    let p3 = (12.0 - 9.0 * b - 6.0 * c) / 6.0;
    let q0 = (8.0 * b + 24.0 * c) / 6.0;
    let q1 = (-12.0 * b - 48.0 * c) / 6.0;
    let q2 = (6.0 * b + 30.0 * c) / 6.0;
    let q3 = (-b - 6.0 * c) / 6.0;
    if x < -2.0 {
        0.0
    } else if x < -1.0 {
        q0 - x * (q1 - x * (q2 - x * q3))
    } else if x < 0.0 {
        p0 + x * x * (p2 - x * p3)
    } else if x < 1.0 {
        p0 + x * x * (p2 + x * p3)
    } else if x < 2.0 {
        q0 + x * (q1 + x * (q2 + x * q3))
    } else {
        0.0
    }
}

/// Exact Blender `math::filter_kernel_value` (`blenlib/intern/math_filter.cc:93-127`).
pub fn filter_kernel_value(kernel: BlurType, x: f32) -> f32 {
    const SCALE: f32 = 1.6;
    let x = x.abs();
    match kernel {
        BlurType::Flat => if x > 1.0 { 0.0 } else { 1.0 },
        BlurType::Tent => if x > 1.0 { 0.0 } else { 1.0 - x },
        BlurType::Quadratic => filt_quadratic(x * SCALE),
        BlurType::Cubic => filt_cubic(x * SCALE),
        BlurType::Catrom => filt_catrom(x * SCALE),
        BlurType::Gauss | BlurType::FastGauss => {
            const TWO_SCALE2: f32 = 2.0 * SCALE * SCALE;
            let xs = x * (3.0 * SCALE);
            1.0 / (std::f32::consts::PI * TWO_SCALE2).sqrt() * (-xs * xs / TWO_SCALE2).exp()
        }
        BlurType::Mitch => filt_mitchell(x * SCALE),
    }
}

pub(crate) fn symmetric_separable_weights(kernel: BlurType, radius: f32) -> Vec<f32> {
    let len = radius.ceil() as usize + 1;
    let mut w = vec![0.0f32; len];
    let center = filter_kernel_value(kernel, 0.0);
    w[0] = center;
    let mut sum = center;
    let scale = if radius > 0.0 { 1.0 / radius } else { 0.0 };
    for (i, slot) in w.iter_mut().enumerate().skip(1) {
        let wt = filter_kernel_value(kernel, i as f32 * scale);
        *slot = wt;
        sum += wt * 2.0;
    }
    for slot in &mut w {
        *slot /= sum;
    }
    w
}

fn symmetric_2d_weights(kernel: BlurType, rx: f32, ry: f32) -> (usize, usize, Vec<f32>) {
    let sx = if rx > 0.0 { 1.0 / rx } else { 0.0 };
    let sy = if ry > 0.0 { 1.0 / ry } else { 0.0 };
    let wx = rx.ceil() as usize + 1;
    let wy = ry.ceil() as usize + 1;
    let mut w = vec![0.0f32; wx * wy];
    let cw = filter_kernel_value(kernel, 0.0);
    w[0] = cw;
    let mut sum = cw;
    for x in 1..wx {
        let wt = filter_kernel_value(kernel, x as f32 * sx);
        w[x] = wt;
        sum += wt * 2.0;
    }
    for y in 1..wy {
        let wt = filter_kernel_value(kernel, y as f32 * sy);
        w[y * wx] = wt;
        sum += wt * 2.0;
    }
    for y in 1..wy {
        for x in 1..wx {
            let d = ((x as f32 * sx).powi(2) + (y as f32 * sy).powi(2)).sqrt();
            let wt = filter_kernel_value(kernel, d);
            w[y * wx + x] = wt;
            sum += wt * 4.0;
        }
    }
    for slot in &mut w {
        *slot /= sum;
    }
    (wx, wy, w)
}

#[inline]
fn load_ext(img: &ImageBuffer, x: i32, y: i32) -> [f32; 4] {
    let cx = x.clamp(0, img.width as i32 - 1) as u32;
    let cy = y.clamp(0, img.height as i32 - 1) as u32;
    img.pixels[(cy * img.width + cx) as usize]
}

fn pad_zero_horiz(img: &ImageBuffer, pad_x: usize) -> ImageBuffer {
    if pad_x == 0 {
        return img.clone();
    }
    let nw = img.width + 2 * pad_x as u32;
    let h = img.height;
    let mut pixels = vec![[0.0f32; 4]; (nw * h) as usize];
    for y in 0..h {
        let src_start = (y * img.width) as usize;
        let dst_start = (y * nw) as usize + pad_x;
        pixels[dst_start..dst_start + img.width as usize]
            .copy_from_slice(&img.pixels[src_start..src_start + img.width as usize]);
    }
    ImageBuffer { width: nw, height: h, pixels }
}

fn pad_zero_2d(img: &ImageBuffer, px: usize, py: usize) -> ImageBuffer {
    if px == 0 && py == 0 {
        return img.clone();
    }
    let nw = img.width + 2 * px as u32;
    let nh = img.height + 2 * py as u32;
    let mut pixels = vec![[0.0f32; 4]; (nw * nh) as usize];
    for y in 0..img.height {
        let src_start = (y * img.width) as usize;
        let dst_start = ((y + py as u32) * nw + px as u32) as usize;
        pixels[dst_start..dst_start + img.width as usize]
            .copy_from_slice(&img.pixels[src_start..src_start + img.width as usize]);
    }
    ImageBuffer { width: nw, height: nh, pixels }
}

/// Horizontal blur pass storing result transposed (`symmetric_separable_blur.cc:24-53`).
fn separable_pass_transposed(img: &ImageBuffer, kernel: BlurType, radius: f32) -> ImageBuffer {
    let weights = symmetric_separable_weights(kernel, radius);
    let (w, h) = (img.width as i32, img.height as i32);
    let mut pixels = vec![[0.0f32; 4]; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let c0 = load_ext(img, x, y);
            let w0 = weights[0];
            let mut acc = [c0[0] * w0, c0[1] * w0, c0[2] * w0, c0[3] * w0];
            for (i, &wt) in weights.iter().enumerate().skip(1) {
                let pr = load_ext(img, x + i as i32, y);
                let pl = load_ext(img, x - i as i32, y);
                for ch in 0..4 {
                    acc[ch] += pr[ch] * wt;
                    acc[ch] += pl[ch] * wt;
                }
            }
            pixels[(x * h + y) as usize] = acc;
        }
    }
    ImageBuffer { width: img.height, height: img.width, pixels }
}

fn symmetric_separable_blur(
    img: &ImageBuffer,
    rx: f32,
    ry: f32,
    kernel: BlurType,
    extend_bounds: bool,
) -> ImageBuffer {
    if extend_bounds {
        let px = rx.ceil() as usize;
        let py = ry.ceil() as usize;
        let p1 = pad_zero_horiz(img, px);
        let hpass = separable_pass_transposed(&p1, kernel, rx);
        let p2 = pad_zero_horiz(&hpass, py);
        separable_pass_transposed(&p2, kernel, ry)
    } else {
        let hpass = separable_pass_transposed(img, kernel, rx);
        separable_pass_transposed(&hpass, kernel, ry)
    }
}

fn symmetric_2d_blur(
    img: &ImageBuffer,
    rx: f32,
    ry: f32,
    kernel: BlurType,
    extend_bounds: bool,
) -> ImageBuffer {
    let src = if extend_bounds {
        pad_zero_2d(img, rx.ceil() as usize, ry.ceil() as usize)
    } else {
        img.clone()
    };
    let (wx, wy, weights) = symmetric_2d_weights(kernel, rx, ry);
    let (w, h) = (src.width as i32, src.height as i32);
    let mut pixels = vec![[0.0f32; 4]; src.pixels.len()];
    for y in 0..h {
        for x in 0..w {
            let c0 = load_ext(&src, x, y);
            let w0 = weights[0];
            let mut acc = [c0[0] * w0, c0[1] * w0, c0[2] * w0, c0[3] * w0];
            for dx in 1..wx {
                let wt = weights[dx];
                let p1 = load_ext(&src, x + dx as i32, y);
                let p2 = load_ext(&src, x - dx as i32, y);
                for ch in 0..4 {
                    acc[ch] += p1[ch] * wt;
                    acc[ch] += p2[ch] * wt;
                }
            }
            for dy in 1..wy {
                let wt = weights[dy * wx];
                let p1 = load_ext(&src, x, y + dy as i32);
                let p2 = load_ext(&src, x, y - dy as i32);
                for ch in 0..4 {
                    acc[ch] += p1[ch] * wt;
                    acc[ch] += p2[ch] * wt;
                }
            }
            for dy in 1..wy {
                for dx in 1..wx {
                    let wt = weights[dy * wx + dx];
                    let p1 = load_ext(&src, x + dx as i32, y + dy as i32);
                    let p2 = load_ext(&src, x - dx as i32, y + dy as i32);
                    let p3 = load_ext(&src, x + dx as i32, y - dy as i32);
                    let p4 = load_ext(&src, x - dx as i32, y - dy as i32);
                    for ch in 0..4 {
                        acc[ch] += p1[ch] * wt;
                        acc[ch] += p2[ch] * wt;
                        acc[ch] += p3[ch] * wt;
                        acc[ch] += p4[ch] * wt;
                    }
                }
            }
            pixels[(y * w + x) as usize] = acc;
        }
    }
    ImageBuffer { width: src.width, height: src.height, pixels }
}

struct DericheCoeffs {
    causal_ff: [f32; 4],
    non_causal_ff: [f32; 4],
    fb: [f32; 4],
    causal_bnd: f32,
    non_causal_bnd: f32,
}

fn deriche_coeffs(sigma: f32) -> DericheCoeffs {
    const A0: f64 = 1.6797292232361107;
    const A1: f64 = 3.7348298269103580;
    const B0: f64 = 1.7831906544515104;
    const B1: f64 = 1.7228297663338028;
    const C0: f64 = -0.6802783501806897;
    const C1: f64 = -0.2598300478959625;
    const W0: f64 = 0.6318113174569493;
    const W1: f64 = 1.9969276832487770;
    let s = sigma as f64;
    let eb0 = (-B0 / s).exp();
    let eb1 = (-B1 / s).exp();
    let eb02 = (-2.0 * (B0 / s)).exp();
    let eb12 = (-2.0 * (B1 / s)).exp();
    let eb0b1 = (-(B0 / s) - (B1 / s)).exp();
    let (sw0, cw0) = (W0 / s).sin_cos();
    let (sw1, cw1) = (W1 / s).sin_cos();

    let n0 = A0 + C0;
    let n1 = eb1 * (C1 * sw1 - (C0 + 2.0 * A0) * cw1)
        + eb0 * (A1 * sw0 - (2.0 * C0 + A0) * cw0);
    let n2 = 2.0 * eb0b1 * ((A0 + C0) * cw1 * cw0 - cw1 * A1 * sw0 - cw0 * C1 * sw1)
        + C0 * eb02
        + A0 * eb12;
    let n3 = (-(B1 / s) - 2.0 * (B0 / s)).exp() * (C1 * sw1 - cw1 * C0)
        + (-(B0 / s) - 2.0 * (B1 / s)).exp() * (A1 * sw0 - cw0 * A0);

    let d1 = -2.0 * eb0 * cw0 - 2.0 * eb1 * cw1;
    let d2 = 4.0 * cw1 * cw0 * eb0b1 + eb12 + eb02;
    let d3 = -2.0 * cw0 * (-(B0 / s) - 2.0 * (B1 / s)).exp()
        - 2.0 * cw1 * (-(B1 / s) - 2.0 * (B0 / s)).exp();
    let d4 = (-2.0 * (B0 / s) - 2.0 * (B1 / s)).exp();
    let fb = [d1, d2, d3, d4];
    let fb_sum = 1.0 + d1 + d2 + d3 + d4;
    let raw_ff_sum = n0 + n1 + n2 + n3;
    // Note Blender stores normalization scale as float before dividing double4.
    let norm = (2.0 * (raw_ff_sum / fb_sum) - n0) as f32 as f64;
    let cff = [n0 / norm, n1 / norm, n2 / norm, n3 / norm];
    let ncff = [
        cff[1] - fb[0] * cff[0],
        cff[2] - fb[1] * cff[0],
        cff[3] - fb[2] * cff[0],
        -fb[3] * cff[0],
    ];
    let cb = (cff[0] + cff[1] + cff[2] + cff[3]) / fb_sum;
    let ncb = (ncff[0] + ncff[1] + ncff[2] + ncff[3]) / fb_sum;
    DericheCoeffs {
        causal_ff: cff.map(|v| v as f32),
        non_causal_ff: ncff.map(|v| v as f32),
        fb: fb.map(|v| v as f32),
        causal_bnd: cb as f32,
        non_causal_bnd: ncb as f32,
    }
}

fn deriche_pass_transposed(img: &ImageBuffer, sigma: f32) -> ImageBuffer {
    let c = deriche_coeffs(sigma);
    let (w, h) = (img.width as usize, img.height as usize);
    let mut causal = vec![[0.0f32; 4]; w * h];
    let mut non_causal = vec![[0.0f32; 4]; w * h];
    for y in 0..h {
        for is_causal in [true, false] {
            let ff = if is_causal { c.causal_ff } else { c.non_causal_ff };
            let bnd = if is_causal { c.causal_bnd } else { c.non_causal_bnd };
            let bx = if is_causal { 0 } else { w - 1 };
            let in_bnd = img.pixels[y * w + bx];
            let out_bnd = in_bnd.map(|v| v * bnd);
            let mut ins = [in_bnd; 5];
            let mut outs = [out_bnd; 5];
            let first_in = if is_causal { 0 } else { 1 };
            for x in 0..w {
                let tx = if is_causal { x } else { w - 1 - x };
                ins[0] = img.pixels[y * w + tx];
                let mut cur = [0.0f32; 4];
                for i in 0..4 {
                    for ch in 0..4 {
                        cur[ch] += ff[i] * ins[first_in + i][ch];
                        cur[ch] -= c.fb[i] * outs[i + 1][ch];
                    }
                }
                outs[0] = cur;
                if is_causal {
                    causal[y * w + tx] = cur;
                } else {
                    non_causal[y * w + tx] = cur;
                }
                for i in (1..=4).rev() {
                    ins[i] = ins[i - 1];
                    outs[i] = outs[i - 1];
                }
            }
        }
    }
    let mut pixels = vec![[0.0f32; 4]; w * h];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let mut s = [0.0f32; 4];
            for ch in 0..4 {
                s[ch] = causal[idx][ch] + non_causal[idx][ch];
            }
            pixels[x * h + y] = s;
        }
    }
    ImageBuffer { width: img.height, height: img.width, pixels }
}

#[derive(Clone, Copy)]
struct C64 {
    re: f64,
    im: f64,
}

impl C64 {
    fn new(re: f64, im: f64) -> Self { Self { re, im } }
    fn conj(self) -> Self { Self { re: self.re, im: -self.im } }
    fn norm_sq(self) -> f64 { self.re * self.re + self.im * self.im }
    fn abs(self) -> f64 { self.norm_sq().sqrt() }
    fn arg(self) -> f64 { self.im.atan2(self.re) }
    fn polar(r: f64, t: f64) -> Self { Self { re: r * t.cos(), im: r * t.sin() } }
    fn add(self, o: Self) -> Self { Self { re: self.re + o.re, im: self.im + o.im } }
    fn sub(self, o: Self) -> Self { Self { re: self.re - o.re, im: self.im - o.im } }
    fn mul(self, o: Self) -> Self {
        Self { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }
    fn div(self, o: Self) -> Self {
        let d = o.norm_sq();
        Self { re: (self.re * o.re + self.im * o.im) / d, im: (self.im * o.re - self.re * o.im) / d }
    }
    fn inv(self) -> Self {
        let d = self.norm_sq();
        Self { re: self.re / d, im: -self.im / d }
    }
    fn eq(self, o: Self) -> bool { self.re == o.re && self.im == o.im }
}

struct VanVlietCoeffs {
    f1_fb: [f32; 2],
    f1_cff: [f32; 2],
    f1_ncff: [f32; 2],
    f2_fb: [f32; 2],
    f2_cff: [f32; 2],
    f2_ncff: [f32; 2],
    f1_cb: f32,
    f1_ncb: f32,
    f2_cb: f32,
    f2_ncb: f32,
}

fn van_vliet_coeffs(sigma: f32) -> VanVlietCoeffs {
    let poles = [
        C64::new(1.12075, 1.27788),
        C64::new(1.12075, -1.27788),
        C64::new(1.76952, 0.46611),
        C64::new(1.76952, -0.46611),
    ];
    let ref_var = (sigma as f64) * (sigma as f64);
    let mut scale = sigma as f64 / 2.0;
    for _ in 0..10 {
        let mut var = C64::new(0.0, 0.0);
        for &p in &poles {
            let mag = p.abs().powf(1.0 / scale);
            let ph = p.arg() / scale;
            let m1 = C64::polar(mag, ph);
            let diff = C64::new(mag, 0.0).sub(C64::polar(1.0, ph));
            let m2 = diff.mul(diff).inv();
            var = var.add(m1.mul(m2).mul(C64::new(2.0, 0.0)));
        }
        if (ref_var - var.re).abs() < 1e-7 {
            break;
        }
        let mut dvar = C64::new(0.0, 0.0);
        for &p in &poles {
            let mag = p.abs().powf(1.0 / scale);
            let ph = p.arg() / scale;
            let e = C64::polar(1.0, ph);
            let m1 = C64::polar(mag, ph);
            let m2 = C64::new(mag, 0.0).add(e);
            let m3 = C64::new(p.abs().ln(), -p.arg());
            let d = C64::new(mag, 0.0).sub(e);
            let den = d.mul(d).mul(d).mul(C64::new(scale * scale, 0.0));
            dvar = dvar.add(m1.mul(m2).mul(m3).mul(C64::new(2.0, 0.0)).div(den));
        }
        scale -= (var.re - ref_var) / dvar.re;
    }
    let nc = poles.map(|p| C64::polar(p.abs().powf(1.0 / scale), p.arg() / scale));
    let cp = nc.map(|p| p.inv());
    let mut gain = C64::new(1.0, 0.0);
    for &p in &nc {
        gain = gain.div(p);
    }
    let b4 = gain;
    let b3 = gain.mul(C64::new(-1.0, 0.0)).mul(nc[0].add(nc[1]).add(nc[2]).add(nc[3]));
    let b2 = gain.mul(
        nc[1].mul(nc[0])
            .add(nc[2].mul(nc[0]))
            .add(nc[2].mul(nc[1]))
            .add(nc[3].mul(nc[0]))
            .add(nc[3].mul(nc[1]))
            .add(nc[3].mul(nc[2])),
    );
    let b1 = gain.mul(C64::new(-1.0, 0.0)).mul(
        nc[2].mul(nc[1]).mul(nc[0])
            .add(nc[3].mul(nc[1]).mul(nc[0]))
            .add(nc[3].mul(nc[2]).mul(nc[0]))
            .add(nc[3].mul(nc[2]).mul(nc[1])),
    );
    let ff_gain = 1.0 + b1.re + b2.re + b3.re + b4.re;
    let residue = |target: C64| {
        let tinv = target.inv();
        let mut r = C64::new(1.0, 0.0);
        for &p in &cp {
            if !p.eq(target) && !p.eq(target.conj()) {
                r = r.mul(C64::new(1.0, 0.0).sub(p.mul(tinv)));
            }
        }
        C64::new(ff_gain, 0.0).div(r)
    };
    let transfer = |target: C64| {
        let mut r = C64::new(1.0, 0.0);
        for &p in &cp {
            r = r.mul(C64::new(1.0, 0.0).sub(p.mul(target)));
        }
        C64::new(ff_gain, 0.0).div(r)
    };
    let sos = |pole: C64| {
        let pr = residue(pole).mul(transfer(pole));
        let pinv = pole.inv();
        let fb = [-2.0 * pole.re, pole.norm_sq()];
        let c1 = pr.im / pinv.im;
        let c0 = pr.re - c1 * pinv.re;
        let cff = [c0, c1];
        let ncff = [c1 - c0 * fb[0], -c0 * fb[1]];
        let cb = (cff[0] + cff[1]) / (1.0 + fb[0] + fb[1]);
        let ncb = (ncff[0] + ncff[1]) / (1.0 + fb[0] + fb[1]);
        (fb, cff, ncff, cb, ncb)
    };
    let (f1_fb, f1_cff, f1_ncff, f1_cb, f1_ncb) = sos(cp[0]);
    let (f2_fb, f2_cff, f2_ncff, f2_cb, f2_ncb) = sos(cp[2]);
    VanVlietCoeffs {
        f1_fb: f1_fb.map(|v| v as f32),
        f1_cff: f1_cff.map(|v| v as f32),
        f1_ncff: f1_ncff.map(|v| v as f32),
        f2_fb: f2_fb.map(|v| v as f32),
        f2_cff: f2_cff.map(|v| v as f32),
        f2_ncff: f2_ncff.map(|v| v as f32),
        f1_cb: f1_cb as f32,
        f1_ncb: f1_ncb as f32,
        f2_cb: f2_cb as f32,
        f2_ncb: f2_ncb as f32,
    }
}

fn van_vliet_pass_transposed(img: &ImageBuffer, sigma: f32) -> ImageBuffer {
    let c = van_vliet_coeffs(sigma);
    let (w, h) = (img.width as usize, img.height as usize);
    let mut sum_buf = vec![[0.0f32; 4]; w * h];
    for y in 0..h {
        for inv in 0..4 {
            let is_causal = inv % 2 == 0;
            let is_first = inv < 2;
            let (fb, ff, bnd) = match (is_first, is_causal) {
                (true, true) => (c.f1_fb, c.f1_cff, c.f1_cb),
                (true, false) => (c.f1_fb, c.f1_ncff, c.f1_ncb),
                (false, true) => (c.f2_fb, c.f2_cff, c.f2_cb),
                (false, false) => (c.f2_fb, c.f2_ncff, c.f2_ncb),
            };
            let bx = if is_causal { 0 } else { w - 1 };
            let in_bnd = img.pixels[y * w + bx];
            let out_bnd = in_bnd.map(|v| v * bnd);
            let mut ins = [in_bnd; 3];
            let mut outs = [out_bnd; 3];
            let first_in = if is_causal { 0 } else { 1 };
            for x in 0..w {
                let tx = if is_causal { x } else { w - 1 - x };
                ins[0] = img.pixels[y * w + tx];
                let mut cur = [0.0f32; 4];
                for i in 0..2 {
                    for ch in 0..4 {
                        cur[ch] += ff[i] * ins[first_in + i][ch];
                        cur[ch] -= fb[i] * outs[i + 1][ch];
                    }
                }
                outs[0] = cur;
                let dst = &mut sum_buf[tx * h + y];
                for ch in 0..4 {
                    dst[ch] += cur[ch];
                }
                for i in (1..=2).rev() {
                    ins[i] = ins[i - 1];
                    outs[i] = outs[i - 1];
                }
            }
        }
    }
    ImageBuffer { width: img.height, height: img.width, pixels: sum_buf }
}

/// `CompositorNodeBlur` (`node_composite_blur.cc:120-443`).
pub fn blender_blur(
    img: &ImageBuffer,
    size_x: f32,
    size_y: f32,
    blur_type: BlurType,
    extend_bounds: bool,
    separable: bool,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    if !size_x.is_finite() || !size_y.is_finite() {
        return Err("Non-finite blur size".into());
    }
    let rx = size_x.max(0.0);
    let ry = size_y.max(0.0);
    if rx == 0.0 && ry == 0.0 {
        return Ok(img.clone());
    }
    if blur_type == BlurType::FastGauss {
        let sx = rx.max(1.0) / 3.0;
        let sy = ry.max(1.0) / 3.0;
        let smax = sx.max(sy);
        if smax < 3.0 {
            return Ok(symmetric_separable_blur(img, rx, ry, BlurType::Gauss, extend_bounds));
        }
        if smax < 32.0 {
            if extend_bounds {
                let px = (sx * 3.0).ceil() as usize;
                let py = (sy * 3.0).ceil() as usize;
                let p1 = pad_zero_horiz(img, px);
                let hpass = deriche_pass_transposed(&p1, sx);
                let p2 = pad_zero_horiz(&hpass, py);
                return Ok(deriche_pass_transposed(&p2, sy));
            }
            let hpass = deriche_pass_transposed(img, sx);
            return Ok(deriche_pass_transposed(&hpass, sy));
        }
        if extend_bounds {
            let px = (sx * 3.0).ceil() as usize;
            let py = (sy * 3.0).ceil() as usize;
            let p1 = pad_zero_horiz(img, px);
            let hpass = van_vliet_pass_transposed(&p1, sx);
            let p2 = pad_zero_horiz(&hpass, py);
            return Ok(van_vliet_pass_transposed(&p2, sy));
        }
        let hpass = van_vliet_pass_transposed(img, sx);
        return Ok(van_vliet_pass_transposed(&hpass, sy));
    }
    let use_sep = separable || blur_type == BlurType::Gauss;
    if use_sep {
        Ok(symmetric_separable_blur(img, rx, ry, blur_type, extend_bounds))
    } else {
        Ok(symmetric_2d_blur(img, rx, ry, blur_type, extend_bounds))
    }
}

/// `CompositorNodeConvolve` with float kernel (`compositor/algorithms/intern/convolve.cc:154-262`).
/// Equivalent to Blender's zero-padded FFT circular convolution in `f64` sum normalization.
pub fn blender_convolve_float(
    img: &ImageBuffer,
    kernel_w: u32,
    kernel_h: u32,
    kernel: &[f32],
    normalize_kernel: bool,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    let kw = kernel_w as usize;
    let kh = kernel_h as usize;
    if kw == 0 || kh == 0 || kernel.len() != kw * kh || kernel.iter().any(|v| !v.is_finite()) {
        return Err("Invalid convolution kernel".into());
    }
    let kcx = (kw / 2) as i32;
    let kcy = (kh / 2) as i32;
    let (w, h) = (img.width as i32, img.height as i32);
    // Sum kernel in f64 matching convolve.cc:172-206.
    // Note: kernel values exceeding image spatial_size are ignored only if kernel > spatial_size,
    // which never happens because spatial_size >= max(image_size, kernel_size) * 2 - 1.
    let sum: f64 = kernel.iter().map(|&v| v as f64).sum();
    let sum_f = sum as f32;
    let norm = if normalize_kernel && sum_f != 0.0 { sum_f } else { 1.0 };
    let mut pixels = vec![[0.0f32; 4]; img.pixels.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 4];
            for ky in 0..kh as i32 {
                let sy = y + ky - kcy;
                if sy < 0 || sy >= h {
                    continue;
                }
                for kx in 0..kw as i32 {
                    let sx = x + kx - kcx;
                    if sx < 0 || sx >= w {
                        continue;
                    }
                    let kv = kernel[ky as usize * kw + kx as usize];
                    let p = img.pixels[(sy * w + sx) as usize];
                    for ch in 0..4 {
                        acc[ch] += p[ch] * kv;
                    }
                }
            }
            pixels[(y * w + x) as usize] = acc.map(|v| v / norm);
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeConvolve` with RGBA color kernel (`convolve.cc:184-237`).
pub fn blender_convolve_color(
    img: &ImageBuffer,
    kernel: &ImageBuffer,
    normalize_kernel: bool,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    check_image(kernel)?;
    let (kw, kh) = (kernel.width as usize, kernel.height as usize);
    let kcx = (kw / 2) as i32;
    let kcy = (kh / 2) as i32;
    let (w, h) = (img.width as i32, img.height as i32);
    let mut sum = [0.0f64; 4];
    for p in &kernel.pixels {
        for ch in 0..4 {
            sum[ch] += p[ch] as f64;
        }
    }
    let norm = sum.map(|s| {
        let sf = s as f32;
        if normalize_kernel && sf != 0.0 { sf } else { 1.0 }
    });
    let mut pixels = vec![[0.0f32; 4]; img.pixels.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 4];
            for ky in 0..kh as i32 {
                let sy = y + ky - kcy;
                if sy < 0 || sy >= h {
                    continue;
                }
                for kx in 0..kw as i32 {
                    let sx = x + kx - kcx;
                    if sx < 0 || sx >= w {
                        continue;
                    }
                    let kv = kernel.pixels[ky as usize * kw + kx as usize];
                    let p = img.pixels[(sy * w + sx) as usize];
                    for ch in 0..4 {
                        acc[ch] += p[ch] * kv[ch];
                    }
                }
            }
            let mut out = [0.0f32; 4];
            for ch in 0..4 {
                out[ch] = acc[ch] / norm[ch];
            }
            pixels[(y * w + x) as usize] = out;
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

/// `CompositorNodeBilateralblur` (`node_composite_bilateral_blur.cc:108-150`).
pub fn blender_bilateral_blur(
    img: &ImageBuffer,
    determinator: &ImageBuffer,
    size: i32,
    threshold: f32,
) -> Result<ImageBuffer, String> {
    check_image(img)?;
    check_image(determinator)?;
    if img.width != determinator.width || img.height != determinator.height {
        return Err("BilateralBlur dimension mismatch".into());
    }
    let radius = size.max(0);
    let thr = threshold.max(0.0);
    if radius == 0 || thr == 0.0 {
        return Ok(img.clone());
    }
    let (w, h) = (img.width as i32, img.height as i32);
    let mut pixels = Vec::with_capacity(img.pixels.len());
    for y in 0..h {
        for x in 0..w {
            let cd = determinator.pixels[(y * w + x) as usize];
            let mut acc_w = 0.0f32;
            let mut acc_c = [0.0f32; 4];
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let d = load_ext(determinator, x + dx, y + dy);
                    let diff = ((cd[0] - d[0]).abs() + (cd[1] - d[1]).abs() + (cd[2] - d[2]).abs())
                        / 3.0;
                    if diff < thr {
                        acc_w += 1.0;
                        let p = load_ext(img, x + dx, y + dy);
                        for ch in 0..4 {
                            acc_c[ch] += p[ch];
                        }
                    }
                }
            }
            if acc_w != 0.0 {
                pixels.push(acc_c.map(|v| v / acc_w));
            } else {
                pixels.push([0.0, 0.0, 0.0, 1.0]);
            }
        }
    }
    Ok(ImageBuffer { width: img.width, height: img.height, pixels })
}

fn jump_flooding_pass(input: &[[i32; 2]], w: i32, h: i32, step: i32) -> Vec<[i32; 2]> {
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

/// `CompositorNodeMaskToSDF` (`node_composite_mask_to_sdf.cc` + `jump_flooding.cc`).
/// Returns `(sdf_image, nearest_pixel_coords)`.
pub fn blender_mask_to_sdf(mask: &[bool], width: u32, height: u32) -> Result<(ImageBuffer, Vec<[i32; 2]>), String> {
    let n = (width as usize).checked_mul(height as usize).ok_or("Mask overflow")?;
    if n == 0 || n != mask.len() {
        return Err("Invalid mask dimensions".into());
    }
    let (w, h) = (width as i32, height as i32);
    let load_b = |x: i32, y: i32| -> bool {
        let cx = x.clamp(0, w - 1);
        let cy = y.clamp(0, h - 1);
        mask[(cy * w + cx) as usize]
    };
    let mut boundary = vec![[-1, -1]; n];
    for y in 0..h {
        for x in 0..w {
            let mut has_unmasked = false;
            'outer: for j in -1..=1 {
                for i in -1..=1 {
                    if i == 0 && j == 0 {
                        continue;
                    }
                    if !load_b(x + i, y + j) {
                        has_unmasked = true;
                        break 'outer;
                    }
                }
            }
            let is_bnd = mask[(y * w + x) as usize] && has_unmasked;
            if is_bnd {
                boundary[(y * w + x) as usize] = [x, y];
            }
        }
    }
    // 1+JFA variant from jump_flooding.cc:115-139.
    let mut cur = jump_flooding_pass(&boundary, w, h, 1);
    let max_dim = w.max(h) as u32;
    let p2 = max_dim.next_power_of_two() as i32;
    let mut step = p2 / 2;
    while step != 0 {
        cur = jump_flooding_pass(&cur, w, h, step);
        step /= 2;
    }
    let mut pixels = Vec::with_capacity(n);
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            let closest = cur[idx];
            let dx = x as f32 - closest[0] as f32;
            let dy = y as f32 - closest[1] as f32;
            let dist = (dx * dx + dy * dy).sqrt();
            let sd = if mask[idx] { -dist } else { dist };
            pixels.push([sd, sd, sd, 1.0]);
        }
    }
    Ok((ImageBuffer { width, height, pixels }, cur))
}

/// `CompositorNodeZcombine` non-anti-aliased CPU path (`node_composite_depth_combine.cc:184-227`).
/// Returns `(combined_image, combined_depth_image)`.
pub fn blender_z_combine_simple(
    a: &ImageBuffer,
    depth_a: &[f32],
    b: &ImageBuffer,
    depth_b: &[f32],
    use_alpha: bool,
) -> Result<(ImageBuffer, ImageBuffer), String> {
    check_image(a)?;
    check_image(b)?;
    if a.width != b.width || a.height != b.height || depth_a.len() != a.pixels.len() || depth_b.len() != b.pixels.len() {
        return Err("ZCombine dimension mismatch".into());
    }
    let mut img_px = Vec::with_capacity(a.pixels.len());
    let mut z_px = Vec::with_capacity(a.pixels.len());
    for i in 0..a.pixels.len() {
        let ca = a.pixels[i];
        let cb = b.pixels[i];
        let za = depth_a[i];
        let zb = depth_b[i];
        let (fg, bg) = if za < zb { (ca, cb) } else { (cb, ca) };
        let fac = if use_alpha { fg[3] } else { 1.0 };
        let mut out = [
            bg[0] * (1.0 - fac) + fg[0] * fac,
            bg[1] * (1.0 - fac) + fg[1] * fac,
            bg[2] * (1.0 - fac) + fg[2] * fac,
            bg[3] * (1.0 - fac) + fg[3] * fac,
        ];
        if use_alpha {
            out[3] = cb[3].max(ca[3]);
        }
        img_px.push(out);
        let cz = za.min(zb);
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
    fn w271_a_unit_checks() {
        let img = ImageBuffer::solid(4, 4, [0.4, 0.5, 0.6, 1.0]);
        for bt in [BlurType::Flat, BlurType::Tent, BlurType::Gauss, BlurType::FastGauss] {
            let b = blender_blur(&img, 2.0, 2.0, bt, false, true).unwrap();
            for ch in 0..4 {
                assert!((b.pixels[5][ch] - img.pixels[5][ch]).abs() < 1e-5);
            }
        }
        let d = blender_blur(&ImageBuffer::solid(16, 16, [0.3, 0.6, 0.9, 1.0]), 12.0, 12.0, BlurType::FastGauss, false, true).unwrap();
        assert!((d.pixels[100][0] - 0.3).abs() < 1e-4);
        let vv = blender_blur(&ImageBuffer::solid(16, 16, [0.3, 0.6, 0.9, 1.0]), 99.0, 99.0, BlurType::FastGauss, false, true).unwrap();
        assert!((vv.pixels[100][1] - 0.6).abs() < 1e-4);
        let id = blender_convolve_float(&img, 3, 3, &[0., 0., 0., 0., 1., 0., 0., 0., 0.], true).unwrap();
        assert_eq!(id.pixels[5], img.pixels[5]);
        let bil = blender_bilateral_blur(&img, &img, 1, 0.1).unwrap();
        assert!((bil.pixels[5][0] - 0.4).abs() < 1e-6);
        let mut mask = vec![false; 16];
        mask[5] = true;
        mask[6] = true;
        let (sdf, _) = blender_mask_to_sdf(&mask, 4, 4).unwrap();
        assert_eq!(sdf.pixels[5][0], 0.0);
        assert!((sdf.pixels[4][0] - 1.0).abs() < 1e-6);
        let (zc, zd) = blender_z_combine_simple(&img, &[1.0; 16], &ImageBuffer::solid(4, 4, [0.9; 4]), &[2.0; 16], false).unwrap();
        assert_eq!(zc.pixels[0], img.pixels[0]);
        assert_eq!(zd.pixels[0][0], 1.0);
    }
}

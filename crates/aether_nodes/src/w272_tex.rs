#![forbid(unsafe_code)]
//! Wave 272 Lot D: Pure-Rust Blender 5.2.2 LTS legacy `TextureNode*` procedural & color/math
//! evaluators ported directly from `upstream/blender/source/blender/nodes/texture/nodes/`:
//! - `TextureNodeChecker`, `TextureNodeBricks`, `TextureNodeDistance`, `TextureNodeInvert`,
//!   `TextureNodeMath`, `TextureNodeMixRGB`, `TextureNodeRGBToBW`, `TextureNodeHueSaturation`,
//!   `TextureNodeCombineColor`, `TextureNodeSeparateColor`, `TextureNodeCompose`,
//!   `TextureNodeDecompose`, `TextureNodeValToRGB`, `TextureNodeTranslate`, `TextureNodeScale`,
//!   `TextureNodeRotate`, `TextureNodeCoordinates`, `TextureNodeValToNor`.

use crate::CatalogValue as V;
use std::collections::BTreeMap;

type P = BTreeMap<String, V>;

/// `TextureNodeChecker` (`node_texture_checker.cc`).
pub fn tex_checker(co: [f32; 3], color1: [f32; 4], color2: [f32; 4], size: f32) -> [f32; 4] {
    let xi = (0.00001f32 + co[0] / size).floor().abs() as i32;
    let yi = (0.00001f32 + co[1] / size).floor().abs() as i32;
    let zi = (0.00001f32 + co[2] / size).floor().abs() as i32;
    let eq_xy = (xi % 2) == (yi % 2);
    let z_odd = (zi % 2) != 0;
    if eq_xy == z_odd { color1 } else { color2 }
}

fn brick_noise(mut n: i32) -> f32 {
    n = (n >> 13) ^ n;
    let nn = n
        .wrapping_mul(n.wrapping_mul(n).wrapping_mul(60493).wrapping_add(19990303))
        .wrapping_add(1376312589)
        & 0x7fff_ffff;
    0.5 * (nn as f32 / 1_073_741_824.0)
}

/// `TextureNodeBricks` (`node_texture_bricks.cc`).
#[allow(clippy::too_many_arguments)]
pub fn tex_bricks(
    co: [f32; 3],
    bricks1: [f32; 4],
    bricks2: [f32; 4],
    mortar: [f32; 4],
    thickness: f32,
    bias: f32,
    brick_width: f32,
    row_height: f32,
    offset_amount: f32,
    offset_freq: i32,
    squash_amount: f32,
    squash_freq: i32,
) -> [f32; 4] {
    let x = co[0];
    let y = co[1];
    let rownum = (y / row_height).floor() as i32;
    let mut bw = brick_width;
    let mut off = 0.0f32;
    if offset_freq != 0 && squash_freq != 0 {
        bw *= if (rownum % squash_freq) != 0 { 1.0 } else { squash_amount };
        off = if (rownum % offset_freq) != 0 { 0.0 } else { bw * offset_amount };
    }
    let bricknum = ((x + off) / bw).floor() as i32;
    let ins_x = (x + off) - bw * bricknum as f32;
    let ins_y = y - row_height * rownum as f32;
    let tint = (brick_noise((rownum << 16).wrapping_add(bricknum & 0xFFFF)) + bias).clamp(0.0, 1.0);
    if ins_x < thickness || ins_y < thickness || ins_x > (bw - thickness) || ins_y > (row_height - thickness) {
        mortar
    } else {
        // MA_RAMP_BLEND: Linear mix keeping alpha of bricks1
        [
            (1.0 - tint) * bricks1[0] + tint * bricks2[0],
            (1.0 - tint) * bricks1[1] + tint * bricks2[1],
            (1.0 - tint) * bricks1[2] + tint * bricks2[2],
            bricks1[3],
        ]
    }
}

/// `TextureNodeDistance` (`node_texture_distance.cc`).
pub fn tex_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// `TextureNodeInvert` (`node_texture_invert.cc`).
pub fn tex_invert(c: [f32; 4]) -> [f32; 4] {
    [1.0 - c[0], 1.0 - c[1], 1.0 - c[2], c[3]]
}

fn wrapf(val: f32, max: f32, min: f32) -> f32 {
    let range = max - min;
    if range != 0.0 {
        val - range * ((val - min) / range).floor()
    } else {
        min
    }
}

fn pingpongf(a: f32, b: f32) -> f32 {
    if b != 0.0 {
        let two_b = b * 2.0;
        let x = a - b;
        let wrapped = x - two_b * (x / two_b).floor();
        (wrapped - b).abs()
    } else {
        0.0
    }
}

fn smoothminf(a: f32, b: f32, c: f32) -> f32 {
    if c != 0.0 {
        let h = ((c - (a - b).abs()).max(0.0)) / c;
        a.min(b) - h * h * h * c * (1.0 / 6.0)
    } else {
        a.min(b)
    }
}

/// `TextureNodeMath` (`node_texture_math.cc`).
pub fn tex_math(op: &str, a: f32, b: f32, c: f32, use_clamp: bool) -> Result<f32, String> {
    let mut out = match op {
        "ADD" => a + b,
        "SUBTRACT" => a - b,
        "MULTIPLY" => a * b,
        "DIVIDE" => if b == 0.0 { 0.0 } else { a / b },
        "SINE" => a.sin(),
        "COSINE" => a.cos(),
        "TANGENT" => a.tan(),
        "SINH" => a.sinh(),
        "COSH" => a.cosh(),
        "TANH" => a.tanh(),
        "ARCSINE" => if (-1.0..=1.0).contains(&a) { a.asin() } else { 0.0 },
        "ARCCOSINE" => if (-1.0..=1.0).contains(&a) { a.acos() } else { 0.0 },
        "ARCTANGENT" => a.atan(),
        "POWER" => {
            if a >= 0.0 {
                a.powf(b)
            } else {
                let m = b % 1.0;
                if m > 0.999 || m < 0.001 {
                    a.powf((b + 0.5).floor())
                } else {
                    0.0
                }
            }
        }
        "LOGARITHM" => if a > 0.0 && b > 0.0 { a.ln() / b.ln() } else { 0.0 },
        "MINIMUM" => a.min(b),
        "MAXIMUM" => a.max(b),
        "ROUND" => (if a < 0.0 { (a - 0.5) as i32 } else { (a + 0.5) as i32 }) as f32,
        "LESS_THAN" => if a < b { 1.0 } else { 0.0 },
        "GREATER_THAN" => if a > b { 1.0 } else { 0.0 },
        "MODULO" => if b == 0.0 { 0.0 } else { a % b },
        "FLOORED_MODULO" => if b == 0.0 { 0.0 } else { a - (a / b).floor() * b },
        "ABSOLUTE" => a.abs(),
        "RADIANS" => a.to_radians(),
        "DEGREES" => a.to_degrees(),
        "ARCTAN2" => a.atan2(b),
        "SIGN" => if a > 0.0 { 1.0 } else if a < 0.0 { -1.0 } else { 0.0 },
        "EXPONENT" => a.exp(),
        "FLOOR" => a.floor(),
        "CEIL" => a.ceil(),
        "FRACTION" => a - a.floor(),
        "SQRT" => if a > 0.0 { a.sqrt() } else { 0.0 },
        "INVERSE_SQRT" => if a > 0.0 { 1.0 / a.sqrt() } else { 0.0 },
        "TRUNC" => if a > 0.0 { a.floor() } else { a.ceil() },
        "SNAP" => if b == 0.0 { 0.0 } else { (a / b).floor() * b },
        "WRAP" => wrapf(a, b, c),
        "PINGPONG" => pingpongf(a, b),
        "COMPARE" => if (a - b).abs() <= c.max(1e-5) { 1.0 } else { 0.0 },
        "MULTIPLY_ADD" => a * b + c,
        "SMOOTH_MIN" => smoothminf(a, b, c),
        "SMOOTH_MAX" => -smoothminf(-a, -b, c),
        _ => return Err(format!("unsupported TextureNodeMath op {op}")),
    };
    if use_clamp {
        out = out.clamp(0.0, 1.0);
    }
    Ok(out)
}

/// `TextureNodeMixRGB` (`node_texture_mixRgb.cc`).
pub fn tex_mix_rgb(blend: &str, fac: f32, c1: [f32; 4], c2: [f32; 4], use_alpha: bool) -> [f32; 4] {
    let f = (if use_alpha { fac * c2[3] } else { fac }).clamp(0.0, 1.0);
    let mf = 1.0 - f;
    let rgb = match blend {
        "ADD" => [c1[0] + f * c2[0], c1[1] + f * c2[1], c1[2] + f * c2[2]],
        "SUBTRACT" => [c1[0] - f * c2[0], c1[1] - f * c2[1], c1[2] - f * c2[2]],
        "MULTIPLY" => [
            c1[0] * (mf + f * c2[0]),
            c1[1] * (mf + f * c2[1]),
            c1[2] * (mf + f * c2[2]),
        ],
        "SCREEN" => [
            1.0 - (mf + f * (1.0 - c2[0])) * (1.0 - c1[0]),
            1.0 - (mf + f * (1.0 - c2[1])) * (1.0 - c1[1]),
            1.0 - (mf + f * (1.0 - c2[2])) * (1.0 - c1[2]),
        ],
        "DIVIDE" => [0, 1, 2].map(|i| if c2[i] != 0.0 { mf * c1[i] + f * (c1[i] / c2[i]) } else { c1[i] }),
        "DIFFERENCE" => [0, 1, 2].map(|i| mf * c1[i] + f * (c1[i] - c2[i]).abs()),
        "DARKEN" => [0, 1, 2].map(|i| c1[i].min(c2[i]) * f + c1[i] * mf),
        "LIGHTEN" => [0, 1, 2].map(|i| c1[i].max(c2[i]) * f + c1[i] * mf),
        "OVERLAY" => [0, 1, 2].map(|i| {
            if c1[i] < 0.5 {
                c1[i] * (mf + 2.0 * f * c2[i])
            } else {
                1.0 - (mf + 2.0 * f * (1.0 - c2[i])) * (1.0 - c1[i])
            }
        }),
        _ => [0, 1, 2].map(|i| mf * c1[i] + f * c2[i]), // MIX
    };
    [rgb[0], rgb[1], rgb[2], c1[3]]
}

/// `TextureNodeRGBToBW` (`node_texture_valToRgb.cc`, Blender Linear Rec.709 luminance).
pub fn tex_rgb_to_bw(c: [f32; 4]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> [f32; 3] {
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    let d = hi - lo;
    let h = if d == 0.0 {
        0.0
    } else if hi == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if hi == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s = if hi > 0.0 { d / hi } else { 0.0 };
    [h, s, hi]
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h6 = h * 6.0;
    let r = ((h6 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
    let g = (2.0 - (h6 - 2.0).abs()).clamp(0.0, 1.0);
    let b = (2.0 - (h6 - 4.0).abs()).clamp(0.0, 1.0);
    [
        ((r - 1.0) * s + 1.0) * v,
        ((g - 1.0) * s + 1.0) * v,
        ((b - 1.0) * s + 1.0) * v,
    ]
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    let h6 = h * 6.0;
    let r = ((h6 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
    let g = (2.0 - (h6 - 2.0).abs()).clamp(0.0, 1.0);
    let b = (2.0 - (h6 - 4.0).abs()).clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    [
        (r - 0.5) * c + l,
        (g - 0.5) * c + l,
        (b - 0.5) * c + l,
    ]
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> [f32; 3] {
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    let d = hi - lo;
    let l = 0.5 * (hi + lo);
    let h = if d == 0.0 {
        0.0
    } else if hi == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if hi == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s = if d == 0.0 {
        0.0
    } else if l > 0.5 {
        d / (2.0 - hi - lo)
    } else {
        d / (hi + lo)
    };
    [h, s, l]
}

/// `TextureNodeHueSaturation` (`node_texture_hueSatVal.cc`).
/// Note: input `hue` is in `[-0.5, 0.5]`, shifted by `+0.5` before applying `hsv[0] += hue - 0.5`.
pub fn tex_hue_saturation(hue: f32, sat: f32, val: f32, fac: f32, c: [f32; 4]) -> [f32; 4] {
    let h_shifted = hue + 0.5;
    if fac != 0.0 && (h_shifted != 0.5 || sat != 1.0 || val != 1.0) {
        let mut hsv = rgb_to_hsv(c[0], c[1], c[2]);
        hsv[0] += h_shifted - 0.5;
        if hsv[0] > 1.0 {
            hsv[0] -= 1.0;
        } else if hsv[0] < 0.0 {
            hsv[0] += 1.0;
        }
        hsv[1] = (hsv[1] * sat).clamp(0.0, 1.0);
        hsv[2] = (hsv[2] * val).clamp(0.0, 1.0);
        let rgb = hsv_to_rgb(hsv[0], hsv[1], hsv[2]);
        let mf = 1.0 - fac;
        [
            mf * c[0] + fac * rgb[0],
            mf * c[1] + fac * rgb[1],
            mf * c[2] + fac * rgb[2],
            c[3],
        ]
    } else {
        c
    }
}

/// `TextureNodeCombineColor` (`node_texture_combine_color.cc`).
pub fn tex_combine_color(mode: &str, c: [f32; 4]) -> Result<[f32; 4], String> {
    let rgb = match mode {
        "RGB" => [c[0], c[1], c[2]],
        "HSV" => hsv_to_rgb(c[0], c[1], c[2]),
        "HSL" => hsl_to_rgb(c[0], c[1], c[2]),
        _ => return Err(format!("invalid TextureNodeCombineColor mode {mode}")),
    };
    Ok([rgb[0], rgb[1], rgb[2], c[3]])
}

/// `TextureNodeSeparateColor` (`node_texture_separate_color.cc`).
pub fn tex_separate_color(mode: &str, c: [f32; 4]) -> Result<[f32; 4], String> {
    let out = match mode {
        "RGB" => [c[0], c[1], c[2]],
        "HSV" => rgb_to_hsv(c[0], c[1], c[2]),
        "HSL" => rgb_to_hsl(c[0], c[1], c[2]),
        _ => return Err(format!("invalid TextureNodeSeparateColor mode {mode}")),
    };
    Ok([out[0], out[1], out[2], c[3]])
}

/// Legacy `TextureNodeCompose` (RGBA pack helper; removed from registration in Blender 5.2.2 LTS).
pub fn tex_compose(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
    [r, g, b, a]
}

/// Legacy `TextureNodeDecompose` (RGBA unpack helper; removed from registration in Blender 5.2.2 LTS).
pub fn tex_decompose(c: [f32; 4]) -> [f32; 4] {
    c
}

/// `TextureNodeValToRGB` (`BKE_colorband_evaluate`, linear interpolation).
pub fn tex_val_to_rgb(fac: f32, stops: &[(f32, [f32; 4])]) -> [f32; 4] {
    if stops.is_empty() {
        return [0.0, 0.0, 0.0, 1.0];
    }
    if fac <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let (p0, c0) = w[0];
        let (p1, c1) = w[1];
        if fac <= p1 {
            let span = p1 - p0;
            let t = if span > 0.0 { (fac - p0) / span } else { 0.0 };
            return [
                c0[0] + (c1[0] - c0[0]) * t,
                c0[1] + (c1[1] - c0[1]) * t,
                c0[2] + (c1[2] - c0[2]) * t,
                c0[3] + (c1[3] - c0[3]) * t,
            ];
        }
    }
    stops.last().unwrap().1
}

/// `TextureNodeTranslate` (`node_texture_translate.cc`): shifts sample coordinate by `+offset`.
pub fn tex_translate_co(co: [f32; 3], offset: [f32; 3]) -> [f32; 3] {
    [co[0] + offset[0], co[1] + offset[1], co[2] + offset[2]]
}

/// `TextureNodeScale` (`node_texture_scale.cc`): multiplies sample coordinate by `scale`.
pub fn tex_scale_co(co: [f32; 3], scale: [f32; 3]) -> [f32; 3] {
    [co[0] * scale[0], co[1] * scale[1], co[2] * scale[2]]
}

/// `TextureNodeRotate` (`node_texture_rotate.cc`): Rodrigues rotation in turns (`2*pi*turns`).
pub fn tex_rotate_co(co: [f32; 3], turns: f32, axis: [f32; 3]) -> [f32; 3] {
    let a = turns * std::f32::consts::TAU;
    let cos_a = a.cos();
    let sin_a = a.sin();
    let dot = co[0] * axis[0] + co[1] * axis[1] + co[2] * axis[2];
    let cp = [
        axis[1] * co[2] - axis[2] * co[1],
        axis[2] * co[0] - axis[0] * co[2],
        axis[0] * co[1] - axis[1] * co[0],
    ];
    [
        axis[0] * dot * (1.0 - cos_a) + co[0] * cos_a + cp[0] * sin_a,
        axis[1] * dot * (1.0 - cos_a) + co[1] * cos_a + cp[1] * sin_a,
        axis[2] * dot * (1.0 - cos_a) + co[2] * cos_a + cp[2] * sin_a,
    ]
}

/// `TextureNodeCoordinates` (`node_texture_coord.cc`).
pub fn tex_coordinates(co: [f32; 3]) -> [f32; 3] {
    co
}

/// `TextureNodeValToNor` (`node_texture_valToNor.cc`): forward finite differences `[v(p) - v(p + nabla*e_i)]`.
pub fn tex_val_to_nor<F>(co: [f32; 3], nabla: f32, mut f: F) -> [f32; 3]
where
    F: FnMut([f32; 3]) -> f32,
{
    let val = f(co);
    let nx = f([co[0] + nabla, co[1], co[2]]);
    let ny = f([co[0], co[1] + nabla, co[2]]);
    let nz = f([co[0], co[1], co[2] + nabla]);
    [val - nx, val - ny, val - nz]
}

fn f32_in(p: &P, k: &str, d: f32) -> f32 {
    match p.get(k) {
        Some(V::Float(x)) => *x as f32,
        Some(V::Int(x)) => *x as f32,
        _ => d,
    }
}

fn v3_in(p: &P, k: &str, d: [f32; 3]) -> [f32; 3] {
    match p.get(k) {
        Some(V::Vec3(v)) => [v[0] as f32, v[1] as f32, v[2] as f32],
        _ => d,
    }
}

fn c_in(p: &P, k: &str, d: [f32; 4]) -> [f32; 4] {
    match p.get(k) {
        Some(V::Color(c)) => *c,
        _ => d,
    }
}

fn s_in<'a>(p: &'a P, k: &str, d: &'a str) -> &'a str {
    match p.get(k) {
        Some(V::Text(s)) => s.as_str(),
        _ => d,
    }
}

pub(crate) fn route(bl_idname: &str, p: &P) -> Option<V> {
    let co = v3_in(p, "Coordinates", [0.0; 3]);
    Some(match bl_idname {
        "TextureNodeChecker" => V::Color(tex_checker(
            co,
            c_in(p, "Color1", [1.0, 0.0, 0.0, 1.0]),
            c_in(p, "Color2", [1.0, 1.0, 1.0, 1.0]),
            f32_in(p, "Size", 0.5),
        )),
        "TextureNodeBricks" => V::Color(tex_bricks(
            co,
            c_in(p, "Bricks 1", [0.596, 0.282, 0.0, 1.0]),
            c_in(p, "Bricks 2", [0.632, 0.504, 0.05, 1.0]),
            c_in(p, "Mortar", [0.0, 0.0, 0.0, 1.0]),
            f32_in(p, "Thickness", 0.02),
            f32_in(p, "Bias", 0.0),
            f32_in(p, "Brick Width", 0.5),
            f32_in(p, "Row Height", 0.25),
            f32_in(p, "Offset", 0.5),
            f32_in(p, "Offset Frequency", 2.0) as i32,
            f32_in(p, "Squash", 1.0),
            f32_in(p, "Squash Frequency", 2.0) as i32,
        )),
        "TextureNodeDistance" => V::Float(tex_distance(
            v3_in(p, "Coordinate 1", [0.0; 3]),
            v3_in(p, "Coordinate 2", [0.0; 3]),
        ) as f64),
        "TextureNodeInvert" => V::Color(tex_invert(c_in(p, "Color", [0.0, 0.0, 0.0, 1.0]))),
        "TextureNodeMath" => {
            let op = s_in(p, "Operation", "ADD");
            let clamp = matches!(p.get("Use Clamp"), Some(V::Bool(true)));
            match tex_math(
                op,
                f32_in(p, "Value", 0.5),
                f32_in(p, "Value_001", 0.5),
                f32_in(p, "Value_002", 0.0),
                clamp,
            ) {
                Ok(v) => V::Float(v as f64),
                Err(e) => V::InvalidInput(e),
            }
        }
        "TextureNodeMixRGB" => V::Color(tex_mix_rgb(
            s_in(p, "Blend Type", "MIX"),
            f32_in(p, "Factor", 0.5),
            c_in(p, "Color1", [0.5, 0.5, 0.5, 1.0]),
            c_in(p, "Color2", [0.5, 0.5, 0.5, 1.0]),
            matches!(p.get("Use Alpha"), Some(V::Bool(true))),
        )),
        "TextureNodeRGBToBW" => V::Float(tex_rgb_to_bw(c_in(p, "Color", [0.5, 0.5, 0.5, 1.0])) as f64),
        "TextureNodeHueSaturation" => V::Color(tex_hue_saturation(
            f32_in(p, "Hue", 0.0),
            f32_in(p, "Saturation", 1.0),
            f32_in(p, "Value", 1.0),
            f32_in(p, "Factor", 1.0),
            c_in(p, "Color", [0.8, 0.8, 0.8, 1.0]),
        )),
        "TextureNodeCombineColor" => {
            let c = [
                f32_in(p, "Red", 0.0),
                f32_in(p, "Green", 0.0),
                f32_in(p, "Blue", 0.0),
                f32_in(p, "Alpha", 1.0),
            ];
            match tex_combine_color(s_in(p, "Mode", "RGB"), c) {
                Ok(v) => V::Color(v),
                Err(e) => V::InvalidInput(e),
            }
        }
        "TextureNodeSeparateColor" => {
            let c = c_in(p, "Color", [0.0, 0.0, 0.0, 1.0]);
            match tex_separate_color(s_in(p, "Mode", "RGB"), c) {
                Ok(v) => {
                    let i = match s_in(p, "Output", "Red") {
                        "Green" | "Saturation" => 1,
                        "Blue" | "Value" | "Lightness" => 2,
                        "Alpha" => 3,
                        _ => 0,
                    };
                    V::Float(v[i] as f64)
                }
                Err(e) => V::InvalidInput(e),
            }
        }
        "TextureNodeCompose" => V::Color(tex_compose(
            f32_in(p, "Red", 0.0),
            f32_in(p, "Green", 0.0),
            f32_in(p, "Blue", 0.0),
            f32_in(p, "Alpha", 1.0),
        )),
        "TextureNodeDecompose" => {
            let c = tex_decompose(c_in(p, "Color", [0.0, 0.0, 0.0, 1.0]));
            let i = match s_in(p, "Output", "Red") {
                "Green" => 1,
                "Blue" => 2,
                "Alpha" => 3,
                _ => 0,
            };
            V::Float(c[i] as f64)
        }
        "TextureNodeValToRGB" => {
            let fac = f32_in(p, "Fac", 0.5);
            let c = tex_val_to_rgb(fac, &[(0.0, [0.0, 0.0, 0.0, 1.0]), (1.0, [1.0, 1.0, 1.0, 1.0])]);
            V::Color(c)
        }
        "TextureNodeTranslate" => {
            let n = tex_translate_co(co, v3_in(p, "Offset", [0.0; 3]));
            V::Vec3([n[0] as f64, n[1] as f64, n[2] as f64])
        }
        "TextureNodeScale" => {
            let n = tex_scale_co(co, v3_in(p, "Scale", [1.0; 3]));
            V::Vec3([n[0] as f64, n[1] as f64, n[2] as f64])
        }
        "TextureNodeRotate" => {
            let n = tex_rotate_co(co, f32_in(p, "Turns", 0.0), v3_in(p, "Axis", [0.0, 0.0, 1.0]));
            V::Vec3([n[0] as f64, n[1] as f64, n[2] as f64])
        }
        "TextureNodeCoordinates" => {
            let n = tex_coordinates(co);
            V::Vec3([n[0] as f64, n[1] as f64, n[2] as f64])
        }
        "TextureNodeValToNor" => {
            let nabla = f32_in(p, "Nabla", 0.025);
            let n = tex_val_to_nor(co, nabla, |q| tex_distance(q, [0.0; 3]));
            V::Vec3([n[0] as f64, n[1] as f64, n[2] as f64])
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_nodes_basic_exact() {
        let c1 = [1.0, 0.0, 0.0, 1.0];
        let c2 = [0.0, 0.0, 1.0, 1.0];
        assert_eq!(tex_checker([0.1, 0.1, 0.0], c1, c2, 0.5), c2);
        assert_eq!(tex_checker([0.6, 0.1, 0.0], c1, c2, 0.5), c1);
        assert_eq!(tex_invert([0.2, 0.3, 0.4, 0.5]), [0.8, 0.7, 0.6, 0.5]);
        assert!((tex_distance([0.0, 0.0, 0.0], [3.0, 4.0, 0.0]) - 5.0).abs() < 1e-6);
        assert!((tex_rgb_to_bw([1.0, 1.0, 1.0, 1.0]) - 1.0).abs() < 1e-6);
        assert!((tex_math("FLOORED_MODULO", -1.3, 0.5, 0.0, false).unwrap() - 0.2).abs() < 1e-6);
        let r = tex_rotate_co([1.0, 0.0, 0.0], 0.25, [0.0, 0.0, 1.0]);
        assert!(r[0].abs() < 1e-6 && (r[1] - 1.0).abs() < 1e-6);
    }
}


#![forbid(unsafe_code)]
//! Wave 278: Pure-Rust Blender 5.2.2 LTS (`d13f752e3b9c`) remaining `TextureNode*`
//! procedural, curve, coordinate, output, group, image, texture, and viewer kernels
//! ported directly from:
//! - `upstream/blender/source/blender/blenlib/intern/noise_c.cc`
//! - `upstream/blender/source/blender/render/intern/texture_procedural.cc`
//! - `upstream/blender/source/blender/render/intern/texture_common.h`
//! - `upstream/blender/source/blender/blenkernel/intern/colortools.cc`
//! - `upstream/blender/source/blender/nodes/texture/nodes/node_texture_*.cc`

use crate::w278_tex_tables::{HASHPNTF, HASHVECTF, HASH_512, PERLIN_DATA_UB, PERLIN_DATA_V3};
use crate::CatalogValue as V;
use std::collections::BTreeMap;

type P = BTreeMap<String, V>;

const CM_RESOL: usize = 32;
const CM_TABLE: usize = 256;
const CM_TABLEDIV: f32 = 1.0 / 256.0;

#[inline]
fn lerp(t: f32, a: f32, b: f32) -> f32 {
    a + t * (b - a)
}

#[inline]
fn npfade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn grad_new(hash_val: u8, x: f32, y: f32, z: f32) -> f32 {
    let h = hash_val & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if (h & 1) == 0 { u } else { -u }) + (if (h & 2) == 0 { v } else { -v })
}

#[inline]
fn hash_pnt(x: i32, y: i32, z: i32) -> [f32; 3] {
    let hz = HASH_512[(z & 255) as usize] as i32;
    let hy = HASH_512[((hz + y) & 255) as usize] as i32;
    let idx = 3 * HASH_512[((hy + x) & 255) as usize] as usize;
    [HASHPNTF[idx], HASHPNTF[idx + 1], HASHPNTF[idx + 2]]
}

/// `newPerlin` (`noise_c.cc:282`).
fn new_perlin(mut x: f32, mut y: f32, mut z: f32) -> f32 {
    let u0 = x.floor();
    let v0 = y.floor();
    let w0 = z.floor();
    let xi = (u0 as i32) & 255;
    let yi = (v0 as i32) & 255;
    let zi = (w0 as i32) & 255;
    x -= u0;
    y -= v0;
    z -= w0;
    let u = npfade(x);
    let v = npfade(y);
    let w = npfade(z);
    let a = HASH_512[xi as usize] as usize + yi as usize;
    let aa = HASH_512[a] as usize + zi as usize;
    let ab = HASH_512[a + 1] as usize + zi as usize;
    let b = HASH_512[(xi + 1) as usize] as usize + yi as usize;
    let ba = HASH_512[b] as usize + zi as usize;
    let bb = HASH_512[b + 1] as usize + zi as usize;
    lerp(
        w,
        lerp(
            v,
            lerp(u, grad_new(HASH_512[aa], x, y, z), grad_new(HASH_512[ba], x - 1.0, y, z)),
            lerp(u, grad_new(HASH_512[ab], x, y - 1.0, z), grad_new(HASH_512[bb], x - 1.0, y - 1.0, z)),
        ),
        lerp(
            v,
            lerp(u, grad_new(HASH_512[aa + 1], x, y, z - 1.0), grad_new(HASH_512[ba + 1], x - 1.0, y, z - 1.0)),
            lerp(u, grad_new(HASH_512[ab + 1], x, y - 1.0, z - 1.0), grad_new(HASH_512[bb + 1], x - 1.0, y - 1.0, z - 1.0)),
        ),
    )
}

fn new_perlin_u(x: f32, y: f32, z: f32) -> f32 {
    0.5 + 0.5 * new_perlin(x, y, z)
}

/// `orgBlenderNoise` (`noise_c.cc:331`).
fn org_blender_noise(x: f32, y: f32, z: f32) -> f32 {
    let fx = x.floor();
    let fy = y.floor();
    let fz = z.floor();
    let ox = x - fx;
    let oy = y - fy;
    let oz = z - fz;
    let ix = fx as i32;
    let iy = fy as i32;
    let iz = fz as i32;
    let jx = ox - 1.0;
    let jy = oy - 1.0;
    let jz = oz - 1.0;

    let cn1 = 1.0 - 3.0 * (ox * ox) + 2.0 * (ox * ox) * ox;
    let cn2 = 1.0 - 3.0 * (oy * oy) + 2.0 * (oy * oy) * oy;
    let cn3 = 1.0 - 3.0 * (oz * oz) + 2.0 * (oz * oz) * oz;
    let cn4 = 1.0 - 3.0 * (jx * jx) - 2.0 * (jx * jx) * jx;
    let cn5 = 1.0 - 3.0 * (jy * jy) - 2.0 * (jy * jy) * jy;
    let cn6 = 1.0 - 3.0 * (jz * jz) - 2.0 * (jz * jz) * jz;

    let b00 = HASH_512[HASH_512[(ix & 255) as usize] as usize + (iy & 255) as usize] as usize;
    let b10 = HASH_512[HASH_512[((ix + 1) & 255) as usize] as usize + (iy & 255) as usize] as usize;
    let b01 = HASH_512[HASH_512[(ix & 255) as usize] as usize + ((iy + 1) & 255) as usize] as usize;
    let b11 = HASH_512[HASH_512[((ix + 1) & 255) as usize] as usize + ((iy + 1) & 255) as usize] as usize;

    let b20 = (iz & 255) as usize;
    let b21 = ((iz + 1) & 255) as usize;

    let dot_h = |idx: usize, dx: f32, dy: f32, dz: f32| -> f32 {
        let base = 3 * HASH_512[idx] as usize;
        HASHVECTF[base] * dx + HASHVECTF[base + 1] * dy + HASHVECTF[base + 2] * dz
    };

    let mut n = 0.5f32;
    n += (cn1 * cn2 * cn3) * dot_h(b20 + b00, ox, oy, oz);
    n += (cn1 * cn2 * cn6) * dot_h(b21 + b00, ox, oy, jz);
    n += (cn1 * cn5 * cn3) * dot_h(b20 + b01, ox, jy, oz);
    n += (cn1 * cn5 * cn6) * dot_h(b21 + b01, ox, jy, jz);
    n += (cn4 * cn2 * cn3) * dot_h(b20 + b10, jx, oy, oz);
    n += (cn4 * cn2 * cn6) * dot_h(b21 + b10, jx, oy, jz);
    n += (cn4 * cn5 * cn3) * dot_h(b20 + b11, jx, jy, oz);
    n += (cn4 * cn5 * cn6) * dot_h(b21 + b11, jx, jy, jz);
    n.clamp(0.0, 1.0)
}

fn org_blender_noise_s(x: f32, y: f32, z: f32) -> f32 {
    2.0 * org_blender_noise(x, y, z) - 1.0
}

/// `noise3_perlin` (`noise_c.cc:764`).
fn org_perlin_noise(x: f32, y: f32, z: f32) -> f32 {
    let setup = |val: f32| -> (usize, usize, f32, f32) {
        let t = val + 10000.0;
        let b0 = (t as i32 & 255) as usize;
        let b1 = (b0 + 1) & 255;
        let r0 = t - t.floor();
        (b0, b1, r0, r0 - 1.0)
    };
    let (bx0, bx1, rx0, rx1) = setup(x);
    let (by0, by1, ry0, ry1) = setup(y);
    let (bz0, bz1, rz0, rz1) = setup(z);

    let i = PERLIN_DATA_UB[bx0] as usize;
    let j = PERLIN_DATA_UB[bx1] as usize;
    let b00 = PERLIN_DATA_UB[i + by0] as usize;
    let b10 = PERLIN_DATA_UB[j + by0] as usize;
    let b01 = PERLIN_DATA_UB[i + by1] as usize;
    let b11 = PERLIN_DATA_UB[j + by1] as usize;

    let scurve = |t: f32| t * t * (3.0 - 2.0 * t);
    let val_at = |idx: usize, rx: f32, ry: f32, rz: f32| {
        let q = PERLIN_DATA_V3[idx];
        rx * q[0] + ry * q[1] + rz * q[2]
    };

    let sx = scurve(rx0);
    let sy = scurve(ry0);
    let sz = scurve(rz0);

    let a0 = lerp(sx, val_at(b00 + bz0, rx0, ry0, rz0), val_at(b10 + bz0, rx1, ry0, rz0));
    let b0 = lerp(sx, val_at(b01 + bz0, rx0, ry1, rz0), val_at(b11 + bz0, rx1, ry1, rz0));
    let c = lerp(sy, a0, b0);

    let a1 = lerp(sx, val_at(b00 + bz1, rx0, ry0, rz1), val_at(b10 + bz1, rx1, ry0, rz1));
    let b1 = lerp(sx, val_at(b01 + bz1, rx0, ry1, rz1), val_at(b11 + bz1, rx1, ry1, rz1));
    let d = lerp(sy, a1, b1);

    1.5 * lerp(sz, c, d)
}

fn org_perlin_noise_u(x: f32, y: f32, z: f32) -> f32 {
    0.5 + 0.5 * org_perlin_noise(x, y, z)
}

/// `BLI_noise_voronoi` (`noise_c.cc:917`).
pub fn bli_noise_voronoi(x: f32, y: f32, z: f32, me: f32, dtype: i32) -> ([f32; 4], [f32; 12]) {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let zi = z.floor() as i32;
    let mut da = [1e10f32; 4];
    let mut pa = [0.0f32; 12];
    for xx in (xi - 1)..=(xi + 1) {
        for yy in (yi - 1)..=(yi + 1) {
            for zz in (zi - 1)..=(zi + 1) {
                let p = hash_pnt(xx, yy, zz);
                let xd = x - (p[0] + xx as f32);
                let yd = y - (p[1] + yy as f32);
                let zd = z - (p[2] + zz as f32);
                let d = match dtype {
                    1 => xd * xd + yd * yd + zd * zd,
                    2 => xd.abs() + yd.abs() + zd.abs(),
                    3 => xd.abs().max(yd.abs()).max(zd.abs()),
                    4 => {
                        let s = xd.abs().sqrt() + yd.abs().sqrt() + zd.abs().sqrt();
                        s * s
                    }
                    5 => {
                        let (ax, ay, az) = (xd * xd, yd * yd, zd * zd);
                        (ax * ax + ay * ay + az * az).sqrt().sqrt()
                    }
                    6 => (xd.abs().powf(me) + yd.abs().powf(me) + zd.abs().powf(me)).powf(1.0 / me),
                    _ => (xd * xd + yd * yd + zd * zd).sqrt(),
                };
                let px = p[0] + xx as f32;
                let py = p[1] + yy as f32;
                let pz = p[2] + zz as f32;
                if d < da[0] {
                    da[3] = da[2]; da[2] = da[1]; da[1] = da[0]; da[0] = d;
                    pa[9] = pa[6]; pa[10] = pa[7]; pa[11] = pa[8];
                    pa[6] = pa[3]; pa[7] = pa[4]; pa[8] = pa[5];
                    pa[3] = pa[0]; pa[4] = pa[1]; pa[5] = pa[2];
                    pa[0] = px; pa[1] = py; pa[2] = pz;
                } else if d < da[1] {
                    da[3] = da[2]; da[2] = da[1]; da[1] = d;
                    pa[9] = pa[6]; pa[10] = pa[7]; pa[11] = pa[8];
                    pa[6] = pa[3]; pa[7] = pa[4]; pa[8] = pa[5];
                    pa[3] = px; pa[4] = py; pa[5] = pz;
                } else if d < da[2] {
                    da[3] = da[2]; da[2] = d;
                    pa[9] = pa[6]; pa[10] = pa[7]; pa[11] = pa[8];
                    pa[6] = px; pa[7] = py; pa[8] = pz;
                } else if d < da[3] {
                    da[3] = d;
                    pa[9] = px; pa[10] = py; pa[11] = pz;
                }
            }
        }
    }
    (da, pa)
}

fn voronoi_feat(x: f32, y: f32, z: f32, which: i32) -> f32 {
    let (da, _) = bli_noise_voronoi(x, y, z, 1.0, 0);
    match which {
        3 => da[0],
        4 => da[1],
        5 => da[2],
        6 => da[3],
        7 => da[1] - da[0],
        8 => (10.0 * (da[1] - da[0])).min(1.0),
        _ => da[0],
    }
}

/// `BLI_cellNoiseU` (`noise_c.cc:1113`).
fn cell_noise_u(mut x: f32, mut y: f32, mut z: f32) -> f32 {
    x = (x + 0.000001) * 1.00001;
    y = (y + 0.000001) * 1.00001;
    z = (z + 0.000001) * 1.00001;
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let zi = z.floor() as i32;
    let mut n = (xi.wrapping_add(yi.wrapping_mul(1301)).wrapping_add(zi.wrapping_mul(314159))) as u32;
    n ^= n << 13;
    let m = n
        .wrapping_mul(n.wrapping_mul(n).wrapping_mul(15731).wrapping_add(789221))
        .wrapping_add(1376312589);
    m as f32 / 4_294_967_296.0
}

fn cell_noise_s(x: f32, y: f32, z: f32) -> f32 {
    2.0 * cell_noise_u(x, y, z) - 1.0
}

fn cell_v3(mut x: f32, mut y: f32, mut z: f32) -> [f32; 3] {
    x = (x + 0.000001) * 1.00001;
    y = (y + 0.000001) * 1.00001;
    z = (z + 0.000001) * 1.00001;
    hash_pnt(x.floor() as i32, y.floor() as i32, z.floor() as i32)
}

fn basis_unsigned(noisebasis: i32, x: f32, y: f32, z: f32) -> f32 {
    match noisebasis {
        1 => org_perlin_noise_u(x, y, z),
        2 => new_perlin_u(x, y, z),
        3..=8 => voronoi_feat(x, y, z, noisebasis),
        14 => cell_noise_u(x, y, z),
        _ => org_blender_noise(x, y, z),
    }
}

fn basis_signed(noisebasis: i32, x: f32, y: f32, z: f32) -> f32 {
    match noisebasis {
        1 => org_perlin_noise(x, y, z),
        2 => new_perlin(x, y, z),
        3..=8 => 2.0 * voronoi_feat(x, y, z, noisebasis) - 1.0,
        14 => cell_noise_s(x, y, z),
        _ => org_blender_noise_s(x, y, z),
    }
}

/// `BLI_noise_generic_noise` (`noise_c.cc:1155`).
pub fn bli_generic_noise(noisesize: f32, mut x: f32, mut y: f32, mut z: f32, hard: bool, noisebasis: i32) -> f32 {
    if !matches!(noisebasis, 1 | 2 | 3..=8 | 14) {
        x += 1.0;
        y += 1.0;
        z += 1.0;
    }
    if noisesize != 0.0 {
        let inv = 1.0 / noisesize;
        x *= inv;
        y *= inv;
        z *= inv;
    }
    let v = basis_unsigned(noisebasis, x, y, z);
    if hard { (2.0 * v - 1.0).abs() } else { v }
}

/// `BLI_noise_generic_turbulence` (`noise_c.cc:1212`).
pub fn bli_generic_turbulence(
    noisesize: f32,
    mut x: f32,
    mut y: f32,
    mut z: f32,
    oct: i32,
    hard: bool,
    noisebasis: i32,
) -> f32 {
    if !matches!(noisebasis, 1 | 2 | 3..=8 | 14) {
        x += 1.0;
        y += 1.0;
        z += 1.0;
    }
    if noisesize != 0.0 {
        let inv = 1.0 / noisesize;
        x *= inv;
        y *= inv;
        z *= inv;
    }
    let mut sum = 0.0f32;
    let mut amp = 1.0f32;
    let mut fscale = 1.0f32;
    for _ in 0..=oct {
        let mut t = basis_unsigned(noisebasis, fscale * x, fscale * y, fscale * z);
        if hard {
            t = (2.0 * t - 1.0).abs();
        }
        sum += t * amp;
        amp *= 0.5;
        fscale *= 2.0;
    }
    let p = 1u32 << (oct as u32);
    sum * (p as f32 / ((1u32 << ((oct + 1) as u32)) - 1) as f32)
}

/// `MA_RAMP_BLEND` (`material.cc:1896`).
#[inline]
pub fn ramp_blend(c1: [f32; 4], fac: f32, c2: [f32; 4]) -> [f32; 4] {
    let facm = 1.0 - fac;
    [
        facm * c1[0] + fac * c2[0],
        facm * c1[1] + fac * c2[1],
        facm * c1[2] + fac * c2[2],
        facm * c1[3] + fac * c2[3],
    ]
}

/// `BRICONT` (`texture_common.h:15`).
#[inline]
pub fn bricont(mut tin: f32, bright: f32, contrast: f32, no_clamp: bool) -> f32 {
    tin = (tin - 0.5) * contrast + bright - 0.5;
    if !no_clamp {
        tin = tin.clamp(0.0, 1.0);
    }
    tin
}

/// `TextureNodeOutput` evaluation as returned by `bpy.types.Texture.evaluate(co)` (`node_texture_output.cc:49`).
pub fn tex_output_eval(rgba: [f32; 4]) -> [f32; 4] {
    let tin = (rgba[0] + rgba[1] + rgba[2]) / 3.0;
    [rgba[0], rgba[1], rgba[2], tin]
}

/// `TextureNodeAt` (`node_texture_at.cc`): rewrites coordinate passed to upstream evaluator.
pub fn tex_at<F: FnOnce([f32; 3]) -> [f32; 4]>(new_co: [f32; 3], eval: F) -> [f32; 4] {
    eval(new_co)
}

/// `TextureNodeTexBlend` (`texture_procedural.cc:55`).
pub fn tex_blend(co: [f32; 3], stype: i32, flip: bool, col1: [f32; 4], col2: [f32; 4]) -> [f32; 4] {
    let (x, y) = if flip { (co[1], co[0]) } else { (co[0], co[1]) };
    let tin = match stype {
        0 => (1.0 + x) * 0.5, // TEX_LIN
        1 => {
            let v = (1.0 + x) * 0.5;
            if v < 0.0 { 0.0 } else { v * v } // TEX_QUAD
        }
        2 => {
            let v = (1.0 + x) * 0.5;
            if v <= 0.0 {
                0.0
            } else if v >= 1.0 {
                1.0
            } else {
                let t = v * v;
                3.0 * t - 2.0 * t * v
            } // TEX_EASE
        }
        3 => (2.0 + x + y) * 0.25, // TEX_DIAG
        6 => y.atan2(x) / std::f32::consts::TAU + 0.5, // TEX_RAD
        _ => {
            let v = (1.0 - (x * x + y * y + co[2] * co[2]).sqrt()).max(0.0);
            if stype == 5 { v * v } else { v } // TEX_HALO / TEX_SPHERE
        }
    };
    ramp_blend(col1, tin, col2)
}

/// `TextureNodeTexClouds` (`texture_procedural.cc:117`).
#[allow(clippy::too_many_arguments)]
pub fn tex_clouds(
    co: [f32; 3],
    size: f32,
    depth: i32,
    hard: bool,
    noisebasis: i32,
    is_color: bool,
    col1: [f32; 4],
    col2: [f32; 4],
) -> [f32; 4] {
    let t0 = bli_generic_turbulence(size, co[0], co[1], co[2], depth, hard, noisebasis);
    if is_color {
        let t1 = bli_generic_turbulence(size, co[1], co[0], co[2], depth, hard, noisebasis);
        let t2 = bli_generic_turbulence(size, co[1], co[2], co[0], depth, hard, noisebasis);
        [t0, t1, t2, 1.0]
    } else {
        ramp_blend(col1, t0, col2)
    }
}

fn tex_sin(a: f32) -> f32 {
    0.5 + 0.5 * a.sin()
}

fn tex_saw(mut a: f32) -> f32 {
    let b = std::f32::consts::TAU;
    let n = (a / b) as i32;
    a -= n as f32 * b;
    if a < 0.0 {
        a += b;
    }
    a / b
}

fn tex_tri(a: f32) -> f32 {
    let b = std::f32::consts::TAU;
    let x = a * (1.0 / b);
    1.0 - 2.0 * ((x + 0.5).floor() - x).abs()
}

fn eval_wave(wf: i32, a: f32) -> f32 {
    match wf {
        1 => tex_saw(a),
        2 => tex_tri(a),
        _ => tex_sin(a),
    }
}

/// `TextureNodeTexWood` (`texture_procedural.cc:188`; default `stype = TEX_BANDNOISE = 2` in `node_texture_proc.cc:243`).
#[allow(clippy::too_many_arguments)]
pub fn tex_wood(
    co: [f32; 3],
    size: f32,
    turbul: f32,
    noisebasis: i32,
    wf: i32,
    wt: i32,
    hard: bool,
    col1: [f32; 4],
    col2: [f32; 4],
) -> [f32; 4] {
    let (x, y, z) = (co[0], co[1], co[2]);
    let wi = match wt {
        0 => eval_wave(wf, (x + y + z) * 10.0),
        1 => eval_wave(wf, (x * x + y * y + z * z).sqrt() * 20.0),
        2 => {
            let n = turbul * bli_generic_noise(size, x, y, z, hard, noisebasis);
            eval_wave(wf, (x + y + z) * 10.0 + n)
        }
        3 => {
            let n = turbul * bli_generic_noise(size, x, y, z, hard, noisebasis);
            eval_wave(wf, (x * x + y * y + z * z).sqrt() * 20.0 + n)
        }
        _ => 0.0,
    };
    ramp_blend(col1, wi, col2)
}

/// `TextureNodeTexMarble` (`texture_procedural.cc:239`).
#[allow(clippy::too_many_arguments)]
pub fn tex_marble(
    co: [f32; 3],
    size: f32,
    turbul: f32,
    depth: i32,
    noisebasis: i32,
    wf: i32,
    mt: i32,
    hard: bool,
    col1: [f32; 4],
    col2: [f32; 4],
) -> [f32; 4] {
    let (x, y, z) = (co[0], co[1], co[2]);
    let n = 5.0 * (x + y + z);
    let mut mi = n + turbul * bli_generic_turbulence(size, x, y, z, depth, hard, noisebasis);
    mi = eval_wave(wf, mi);
    if mt == 1 {
        mi = mi.sqrt();
    } else if mt == 2 {
        mi = mi.sqrt().sqrt();
    }
    ramp_blend(col1, mi, col2)
}

/// `TextureNodeTexMagic` (`texture_procedural.cc:290`).
pub fn tex_magic(co: [f32; 3], depth: i32, turbul_in: f32) -> [f32; 4] {
    let mut turb = turbul_in / 5.0;
    let mut x = ((co[0] + co[1] + co[2]) * 5.0).sin();
    let mut y = ((-co[0] + co[1] - co[2]) * 5.0).cos();
    let mut z = -((-co[0] - co[1] + co[2]) * 5.0).cos();
    if depth > 0 {
        x *= turb; y *= turb; z *= turb;
        y = -(x - y + z).cos() * turb;
        if depth > 1 {
            x = (x - y - z).cos() * turb;
            if depth > 2 {
                z = (-x - y - z).sin() * turb;
                if depth > 3 {
                    x = -(-x + y - z).cos() * turb;
                    if depth > 4 {
                        y = -(-x + y + z).sin() * turb;
                        if depth > 5 {
                            y = -(-x + y + z).cos() * turb;
                            if depth > 6 {
                                x = (x + y + z).cos() * turb;
                                if depth > 7 {
                                    z = (x + y - z).sin() * turb;
                                    if depth > 8 {
                                        x = -(-x - y + z).cos() * turb;
                                        if depth > 9 {
                                            y = -(x - y + z).sin() * turb;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if turb != 0.0 {
        turb *= 2.0;
        x /= turb;
        y /= turb;
        z /= turb;
    }
    [0.5 - x, 0.5 - y, 0.5 - z, 1.0]
}

/// `TextureNodeTexStucci` (`texture_procedural.cc:366`).
#[allow(clippy::too_many_arguments)]
pub fn tex_stucci(
    co: [f32; 3],
    size: f32,
    turbul: f32,
    noisebasis: i32,
    stype: i32,
    hard: bool,
    col1: [f32; 4],
    col2: [f32; 4],
) -> [f32; 4] {
    let b2 = bli_generic_noise(size, co[0], co[1], co[2], hard, noisebasis);
    let mut ofs = turbul / 200.0;
    if stype != 0 {
        ofs *= b2 * b2;
    }
    let mut tin = bli_generic_noise(size, co[0], co[1], co[2] + ofs, hard, noisebasis);
    if stype == 2 {
        tin = 1.0 - tin;
    }
    tin = tin.max(0.0);
    ramp_blend(col1, tin, col2)
}

/// `TextureNodeTexMusgrave` (`texture_procedural.cc:403` + `noise_c.cc:1274-1606`).
#[allow(clippy::too_many_arguments)]
pub fn tex_musgrave(
    co: [f32; 3],
    size: f32,
    h: f32,
    lacunarity: f32,
    octaves: f32,
    offset: f32,
    gain: f32,
    outscale: f32,
    noisebasis: i32,
    stype: i32,
    col1: [f32; 4],
    col2: [f32; 4],
) -> [f32; 4] {
    let mut x = co[0] / size;
    let mut y = co[1] / size;
    let mut z = co[2] / size;
    let pwhl = lacunarity.powf(-h);
    let n_oct = octaves as i32;
    let rmd = octaves - octaves.floor();
    let val = match stype {
        // TEX_MFRACTAL = 0
        0 => {
            let mut value = 1.0f32;
            let mut pwr = 1.0f32;
            for _ in 0..n_oct {
                value *= pwr * basis_signed(noisebasis, x, y, z) + 1.0;
                pwr *= pwhl;
                x *= lacunarity; y *= lacunarity; z *= lacunarity;
            }
            if rmd != 0.0 {
                value *= rmd * basis_signed(noisebasis, x, y, z) * pwr + 1.0;
            }
            value
        }
        // TEX_RIDGEDMF = 1
        1 => {
            let mut signal = (offset - basis_signed(noisebasis, x, y, z).abs()).powi(2);
            let mut result = signal;
            let mut pwr = pwhl;
            for _ in 1..n_oct {
                x *= lacunarity; y *= lacunarity; z *= lacunarity;
                let weight = (signal * gain).clamp(0.0, 1.0);
                signal = offset - basis_signed(noisebasis, x, y, z).abs();
                signal = signal * signal * weight;
                result += signal * pwr;
                pwr *= pwhl;
            }
            result
        }
        // TEX_HYBRIDMF = 2
        2 => {
            let mut result = basis_signed(noisebasis, x, y, z) + offset;
            let mut weight = gain * result;
            x *= lacunarity; y *= lacunarity; z *= lacunarity;
            let mut pwr = pwhl;
            let mut i = 1;
            while weight > 0.001 && i < n_oct {
                weight = weight.min(1.0);
                let signal = (basis_signed(noisebasis, x, y, z) + offset) * pwr;
                pwr *= pwhl;
                result += weight * signal;
                weight *= gain * signal;
                x *= lacunarity; y *= lacunarity; z *= lacunarity;
                i += 1;
            }
            if rmd != 0.0 {
                result += rmd * ((basis_signed(noisebasis, x, y, z) + offset) * pwr);
            }
            result
        }
        // TEX_FBM = 3 (`DNA_texture_types.h:87`)
        3 => {
            let mut value = 0.0f32;
            let mut pwr = 1.0f32;
            for _ in 0..n_oct {
                value += basis_signed(noisebasis, x, y, z) * pwr;
                pwr *= pwhl;
                x *= lacunarity; y *= lacunarity; z *= lacunarity;
            }
            if rmd != 0.0 {
                value += rmd * basis_signed(noisebasis, x, y, z) * pwr;
            }
            value
        }
        // TEX_HTERRAIN = 4 (`DNA_texture_types.h:88`)
        4 => {
            let mut value = offset + basis_signed(noisebasis, x, y, z);
            x *= lacunarity; y *= lacunarity; z *= lacunarity;
            let mut pwr = pwhl;
            for _ in 1..n_oct {
                let inc = (basis_signed(noisebasis, x, y, z) + offset) * pwr * value;
                value += inc;
                pwr *= pwhl;
                x *= lacunarity; y *= lacunarity; z *= lacunarity;
            }
            if rmd != 0.0 {
                value += rmd * (basis_signed(noisebasis, x, y, z) + offset) * pwr * value;
            }
            value
        }
        _ => 0.0,
    };
    ramp_blend(col1, outscale * val, col2)
}

/// `TextureNodeTexDistNoise` (`texture_procedural.cc:473` + `noise_c.cc:1608`).
#[allow(clippy::too_many_arguments)]
pub fn tex_dist_noise(
    co: [f32; 3],
    size: f32,
    distortion: f32,
    nbas1: i32,
    nbas2: i32,
    col1: [f32; 4],
    col2: [f32; 4],
) -> [f32; 4] {
    let x = co[0] / size;
    let y = co[1] / size;
    let z = co[2] / size;
    let rv0 = basis_signed(nbas1, x + 13.5, y + 13.5, z + 13.5) * distortion;
    let rv1 = basis_signed(nbas1, x, y, z) * distortion;
    let rv2 = basis_signed(nbas1, x - 13.5, y - 13.5, z - 13.5) * distortion;
    let tin = basis_signed(nbas2, x + rv0, y + rv1, z + rv2);
    ramp_blend(col1, tin, col2)
}

/// `TextureNodeTexVoronoi` (`texture_procedural.cc:491`).
#[allow(clippy::too_many_arguments)]
pub fn tex_voronoi(
    co: [f32; 3],
    size: f32,
    w: [f32; 4],
    outscale: f32,
    mexp: f32,
    distm: i32,
    coltype: i32,
    col1: [f32; 4],
    col2: [f32; 4],
) -> [f32; 4] {
    let x = co[0] / size;
    let y = co[1] / size;
    let z = co[2] / size;
    let aw = [w[0].abs(), w[1].abs(), w[2].abs(), w[3].abs()];
    let mut sc = aw[0] + aw[1] + aw[2] + aw[3];
    if sc != 0.0 {
        sc = outscale / sc;
    }
    let (da, pa) = bli_noise_voronoi(x, y, z, mexp, distm);
    let tin = sc * (w[0] * da[0] + w[1] * da[1] + w[2] * da[2] + w[3] * da[3]).abs();
    if matches!(coltype, 1 | 2 | 3) {
        let mut rgb = [0.0f32; 3];
        for k in 0..4 {
            let ca = cell_v3(pa[k * 3], pa[k * 3 + 1], pa[k * 3 + 2]);
            rgb[0] += aw[k] * ca[0];
            rgb[1] += aw[k] * ca[1];
            rgb[2] += aw[k] * ca[2];
        }
        let mul = if coltype == 2 || coltype == 3 {
            let t1 = ((da[1] - da[0]) * 10.0).min(1.0);
            t1 * if coltype == 3 { tin } else { sc }
        } else {
            sc
        };
        [rgb[0] * mul, rgb[1] * mul, rgb[2] * mul, 1.0]
    } else {
        ramp_blend(col1, tin, col2)
    }
}

/// `TextureNodeTexNoise` (`texture_procedural.cc:559`).
/// Note: Blender's `texnoise` draws from a global `clock()`-seeded `BLI_rng_thread_rand`
/// independent of sample coordinates; this function reproduces the exact bit-extraction formula.
pub fn tex_noise_from_rand(depth: i32, ran: i32, col1: [f32; 4], col2: [f32; 4]) -> [f32; 4] {
    let mut div = 3.0f32;
    let mut shift = 29i32;
    let mut val = (ran >> shift) & 3;
    let mut loops = depth;
    while loops > 0 {
        shift -= 2;
        val *= (ran >> shift) & 3;
        div *= 3.0;
        loops -= 1;
    }
    let tin = val as f32 / div;
    ramp_blend(col1, tin, col2)
}

/// Curve point descriptor for `CurveMapping` (`colortools.cc`).
#[derive(Debug, Clone, Copy)]
pub struct CurvePt {
    pub x: f32,
    pub y: f32,
    pub is_vector: bool,
}

#[derive(Debug, Clone, Copy)]
struct Bez2 {
    vec: [[f32; 2]; 3],
    h1: u8, // 0 = auto, 1 = vector
    h2: u8,
}

fn calc_handle(b: &mut Bez2, prev: Option<[f32; 2]>, next: Option<[f32; 2]>) {
    let p2 = b.vec[1];
    let p1 = prev.unwrap_or_else(|| {
        let p3 = next.unwrap();
        [2.0 * p2[0] - p3[0], 2.0 * p2[1] - p3[1]]
    });
    let p3 = next.unwrap_or_else(|| [2.0 * p2[0] - p1[0], 2.0 * p2[1] - p1[1]]);
    let dvec_a = [p2[0] - p1[0], p2[1] - p1[1]];
    let dvec_b = [p3[0] - p2[0], p3[1] - p2[1]];
    let mut len_a = (dvec_a[0] * dvec_a[0] + dvec_a[1] * dvec_a[1]).sqrt();
    let mut len_b = (dvec_b[0] * dvec_b[0] + dvec_b[1] * dvec_b[1]).sqrt();
    if len_a == 0.0 { len_a = 1.0; }
    if len_b == 0.0 { len_b = 1.0; }
    if b.h1 == 0 || b.h2 == 0 {
        let tvec = [dvec_b[0] / len_b + dvec_a[0] / len_a, dvec_b[1] / len_b + dvec_a[1] / len_a];
        let len = (tvec[0] * tvec[0] + tvec[1] * tvec[1]).sqrt() * 2.5614;
        if len != 0.0 {
            if b.h1 == 0 {
                let s = len_a / len;
                b.vec[0] = [p2[0] - tvec[0] * s, p2[1] - tvec[1] * s];
            }
            if b.h2 == 0 {
                let s = len_b / len;
                b.vec[2] = [p2[0] + tvec[0] * s, p2[1] + tvec[1] * s];
            }
        }
    }
    if b.h1 == 1 {
        b.vec[0] = [p2[0] - dvec_a[0] / 3.0, p2[1] - dvec_a[1] / 3.0];
    }
    if b.h2 == 1 {
        b.vec[2] = [p2[0] + dvec_b[0] / 3.0, p2[1] + dvec_b[1] / 3.0];
    }
}

fn correct_bezpart(v1: [f32; 2], v2: &mut [f32; 2], v3: &mut [f32; 2], v4: [f32; 2]) {
    let h1 = [v1[0] - v2[0], v1[1] - v2[1]];
    let h2 = [v4[0] - v3[0], v4[1] - v3[1]];
    let len = v4[0] - v1[0];
    let len1 = h1[0].abs();
    let len2 = h2[0].abs();
    if len1 + len2 == 0.0 {
        return;
    }
    if len1 + len2 > len {
        let fac = len / (len1 + len2);
        *v2 = [v1[0] - fac * h1[0], v1[1] - fac * h1[1]];
        *v3 = [v4[0] - fac * h2[0], v4[1] - fac * h2[1]];
    }
}

fn eval_bezier_segment(q0: f32, q1: f32, q2: f32, q3: f32, t: f32) -> f32 {
    let rt = 1.0 - t;
    rt * rt * rt * q0 + 3.0 * rt * rt * t * q1 + 3.0 * rt * t * t * q2 + t * t * t * q3
}

/// Precomputed lookup table matching Blender `CurveMap` (`colortools.cc:732-962`).
#[derive(Debug, Clone)]
pub struct CurveTable {
    mintable: f32,
    range: f32,
    table: Vec<[f32; 2]>,
    ext_in: [f32; 2],
    ext_out: [f32; 2],
}

impl CurveTable {
    pub fn build(pts: &[CurvePt], clip_min: f32, clip_max: f32) -> Self {
        let mut sorted = pts.to_vec();
        sorted.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut mintable = clip_min;
        let mut maxtable = clip_max;
        let mut bezt: Vec<Bez2> = if sorted.len() >= 2 {
            sorted
                .iter()
                .map(|p| {
                    mintable = mintable.min(p.x);
                    maxtable = maxtable.max(p.x);
                    let h = if p.is_vector { 1 } else { 0 };
                    Bez2 { vec: [[0.0, 0.0], [p.x, p.y], [0.0, 0.0]], h1: h, h2: h }
                })
                .collect()
        } else {
            mintable = 0.0;
            maxtable = 0.0;
            vec![
                Bez2 { vec: [[0.0; 2]; 3], h1: 0, h2: 0 },
                Bez2 { vec: [[0.0; 2]; 3], h1: 0, h2: 0 },
            ]
        };
        let n = bezt.len();
        for a in 0..n {
            let prev = if a > 0 { Some(bezt[a - 1].vec[1]) } else { None };
            let next = if a + 1 < n { Some(bezt[a + 1].vec[1]) } else { None };
            let mut cur = bezt[a];
            calc_handle(&mut cur, prev, next);
            bezt[a] = cur;
        }
        if n > 2 {
            if bezt[0].h2 == 0 {
                let dx = bezt[0].vec[2][0] - bezt[0].vec[1][0];
                let dy = bezt[0].vec[2][1] - bezt[0].vec[1][1];
                let hlen = (dx * dx + dy * dy).sqrt();
                let vx = bezt[1].vec[0][0].max(bezt[0].vec[1][0]) - bezt[0].vec[1][0];
                let vy = bezt[1].vec[0][1] - bezt[0].vec[1][1];
                let nlen = (vx * vx + vy * vy).sqrt();
                if nlen > f32::EPSILON {
                    let s = hlen / nlen;
                    bezt[0].vec[2] = [bezt[0].vec[1][0] + vx * s, bezt[0].vec[1][1] + vy * s];
                    bezt[0].vec[0] = [bezt[0].vec[1][0] - vx * s, bezt[0].vec[1][1] - vy * s];
                }
            }
            let a = n - 1;
            if bezt[a].h2 == 0 {
                let dx = bezt[a].vec[0][0] - bezt[a].vec[1][0];
                let dy = bezt[a].vec[0][1] - bezt[a].vec[1][1];
                let hlen = (dx * dx + dy * dy).sqrt();
                let vx = bezt[a - 1].vec[2][0].min(bezt[a].vec[1][0]) - bezt[a].vec[1][0];
                let vy = bezt[a - 1].vec[2][1] - bezt[a].vec[1][1];
                let nlen = (vx * vx + vy * vy).sqrt();
                if nlen > f32::EPSILON {
                    let s = hlen / nlen;
                    bezt[a].vec[0] = [bezt[a].vec[1][0] + vx * s, bezt[a].vec[1][1] + vy * s];
                    bezt[a].vec[2] = [bezt[a].vec[1][0] - vx * s, bezt[a].vec[1][1] - vy * s];
                }
            }
        }
        let mut allpoints = Vec::with_capacity((n - 1) * CM_RESOL);
        for a in 0..(n - 1) {
            let p0 = bezt[a].vec[1];
            let mut h0 = bezt[a].vec[2];
            let mut h1 = bezt[a + 1].vec[0];
            let p1 = bezt[a + 1].vec[1];
            correct_bezpart(p0, &mut h0, &mut h1, p1);
            for k in 0..CM_RESOL {
                let t = k as f32 / (CM_RESOL - 1) as f32;
                allpoints.push([
                    eval_bezier_segment(p0[0], h0[0], h1[0], p1[0], t),
                    eval_bezier_segment(p0[1], h0[1], h1[1], p1[1], t),
                ]);
            }
        }
        let ein = [bezt[0].vec[0][0] - bezt[0].vec[1][0], bezt[0].vec[0][1] - bezt[0].vec[1][1]];
        let ein_r = (ein[0] * ein[0] + ein[1] * ein[1]).sqrt();
        let eout = [bezt[n - 1].vec[1][0] - bezt[n - 1].vec[2][0], bezt[n - 1].vec[1][1] - bezt[n - 1].vec[2][1]];
        let eout_r = (eout[0] * eout[0] + eout[1] * eout[1]).sqrt();

        let span = CM_TABLEDIV * (maxtable - mintable);
        let range = 1.0 / span;
        let last_idx = allpoints.len() - 1;
        let mut p_idx = 0usize;
        let mut table = Vec::with_capacity(CM_TABLE + 1);
        for a in 0..=CM_TABLE {
            let cur_x = mintable + span * a as f32;
            while cur_x >= allpoints[p_idx][0] && p_idx != last_idx {
                p_idx += 1;
            }
            let y = if p_idx == 0 || (p_idx == last_idx && cur_x >= allpoints[p_idx][0]) {
                if (cur_x - allpoints[p_idx][0]).abs() < 1e-6 {
                    allpoints[p_idx][1]
                } else if cur_x <= allpoints[0][0] {
                    allpoints[0][1]
                } else {
                    allpoints[last_idx][1]
                }
            } else {
                let d = allpoints[p_idx][0] - allpoints[p_idx - 1][0];
                let fac1 = if d > f32::EPSILON { (allpoints[p_idx][0] - cur_x) / d } else { 0.0 };
                fac1 * allpoints[p_idx - 1][1] + (1.0 - fac1) * allpoints[p_idx][1]
            };
            table.push([cur_x, y]);
        }
        Self {
            mintable,
            range,
            table,
            ext_in: [ein[0] / ein_r, ein[1] / ein_r],
            ext_out: [eout[0] / eout_r, eout[1] / eout_r],
        }
    }

    pub fn eval(&self, value: f32, extrapolate: bool) -> f32 {
        let fi = (value - self.mintable) * self.range;
        if fi < 0.0 || fi > CM_TABLE as f32 {
            if value <= self.table[0][0] {
                if !extrapolate {
                    return self.table[0][1];
                }
                if self.ext_in[0] == 0.0 {
                    return self.table[0][1] + self.ext_in[1] * 10000.0;
                }
                return self.table[0][1] + self.ext_in[1] * (value - self.table[0][0]) / self.ext_in[0];
            } else {
                let last = self.table[CM_TABLE];
                if !extrapolate {
                    return last[1];
                }
                if self.ext_out[0] == 0.0 {
                    return last[1] - self.ext_out[1] * 10000.0;
                }
                return last[1] + self.ext_out[1] * (value - last[0]) / self.ext_out[0];
            }
        }
        let i = fi as usize;
        if i >= CM_TABLE {
            return self.table[CM_TABLE][1];
        }
        let t = fi - i as f32;
        (1.0 - t) * self.table[i][1] + t * self.table[i + 1][1]
    }
}

/// `TextureNodeCurveRGB` (`node_texture_curves.cc:84` + `BKE_curvemapping_evaluateRGBF`).
pub fn tex_curve_rgb(c: [f32; 4], curves: &[CurveTable; 4], extrapolate: bool) -> [f32; 4] {
    [
        curves[0].eval(curves[3].eval(c[0], extrapolate), extrapolate),
        curves[1].eval(curves[3].eval(c[1], extrapolate), extrapolate),
        curves[2].eval(curves[3].eval(c[2], extrapolate), extrapolate),
        c[3],
    ]
}

/// `TextureNodeCurveTime` (`node_texture_curves.cc:22`; Blender `multitex` passes `cfra = 1.0`).
pub fn tex_curve_time(cfra: f32, start: i32, end: i32, curve: &CurveTable) -> f32 {
    let fac = if start < end {
        (cfra - start as f32) / (end - start) as f32
    } else {
        0.0
    };
    curve.eval(fac, true).clamp(0.0, 1.0)
}

/// `TextureNodeImage` (`node_texture_image.cc:26`).
pub fn tex_image_sample(co: [f32; 3], width: i32, height: i32, pixels: &[[f32; 4]]) -> [f32; 4] {
    if width <= 0 || height <= 0 || pixels.len() < (width * height) as usize {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let xsize = (width / 2) as f32;
    let ysize = (height / 2) as f32;
    if xsize == 0.0 || ysize == 0.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let mut px = ((co[0] + 1.0) * xsize) as i32;
    let mut py = ((co[1] + 1.0) * ysize) as i32;
    while px < 0 { px += width; }
    while py < 0 { py += height; }
    while px >= width { px -= width; }
    while py >= height { py -= height; }
    pixels[(py * width + px) as usize]
}

/// `TextureNodeTexture` (`node_texture_texture.cc:33`).
pub fn tex_texture_wrap(col1: [f32; 4], col2: [f32; 4], tin: f32, is_rgb: Option<[f32; 4]>) -> [f32; 4] {
    is_rgb.unwrap_or_else(|| ramp_blend(col1, tin, col2))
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

pub(crate) fn route(bl_idname: &str, p: &P) -> Option<V> {
    let co = v3_in(p, "Coordinates", [0.0; 3]);
    let c1 = c_in(p, "Color 1", [0.0, 0.0, 0.0, 1.0]);
    let c2 = c_in(p, "Color 2", [1.0, 1.0, 1.0, 1.0]);
    let size = f32_in(p, "Size", 0.25);
    let turbul = f32_in(p, "Turbulence", 5.0);
    let depth = f32_in(p, "Depth", 2.0) as i32;
    let noisebasis = f32_in(p, "Noise Basis", 0.0) as i32;
    let hard = matches!(p.get("Hard"), Some(V::Bool(true)));
    Some(match bl_idname {
        "TextureNodeOutput" => V::Color(tex_output_eval(c_in(p, "Color", [0.0, 0.0, 0.0, 1.0]))),
        "TextureNodeAt" => V::Color(c_in(p, "Texture", [0.0, 0.0, 0.0, 1.0])),
        "TextureNodeCurveRGB" => {
            let id_tbl = CurveTable::build(&[CurvePt { x: 0.0, y: 0.0, is_vector: false }, CurvePt { x: 1.0, y: 1.0, is_vector: false }], 0.0, 1.0);
            let tbls = [id_tbl.clone(), id_tbl.clone(), id_tbl.clone(), id_tbl];
            V::Color(tex_curve_rgb(c_in(p, "Color", [0.0, 0.0, 0.0, 1.0]), &tbls, true))
        }
        "TextureNodeCurveTime" => {
            let tbl = CurveTable::build(&[CurvePt { x: 0.0, y: 0.0, is_vector: false }, CurvePt { x: 1.0, y: 1.0, is_vector: false }], 0.0, 1.0);
            let cfra = f32_in(p, "Frame", 1.0);
            let start = f32_in(p, "Start", 1.0) as i32;
            let end = f32_in(p, "End", 250.0) as i32;
            V::Float(tex_curve_time(cfra, start, end, &tbl) as f64)
        }
        "TextureNodeTexBlend" => V::Color(tex_blend(co, f32_in(p, "Type", 0.0) as i32, false, c1, c2)),
        "TextureNodeTexClouds" => V::Color(tex_clouds(co, size, depth, hard, noisebasis, false, c1, c2)),
        "TextureNodeTexDistNoise" => V::Color(tex_dist_noise(co, size, f32_in(p, "Distortion", 1.0), noisebasis, f32_in(p, "Noise Basis 2", 0.0) as i32, c1, c2)),
        "TextureNodeTexMagic" => V::Color(tex_magic(co, depth, turbul)),
        "TextureNodeTexMarble" => V::Color(tex_marble(co, size, turbul, depth, noisebasis, 0, 0, hard, c1, c2)),
        "TextureNodeTexMusgrave" => V::Color(tex_musgrave(
            co,
            size,
            f32_in(p, "H", 1.0),
            f32_in(p, "Lacunarity", 2.0),
            f32_in(p, "Octaves", 2.0),
            f32_in(p, "Offset", 1.0),
            f32_in(p, "Gain", 1.0),
            f32_in(p, "iScale", 1.0),
            noisebasis,
            f32_in(p, "Type", 0.0) as i32,
            c1,
            c2,
        )),
        "TextureNodeTexNoise" => V::Color(tex_noise_from_rand(depth, f32_in(p, "Rand", 0.0) as i32, c1, c2)),
        "TextureNodeTexStucci" => V::Color(tex_stucci(co, size, turbul, noisebasis, 0, hard, c1, c2)),
        "TextureNodeTexVoronoi" => V::Color(tex_voronoi(
            co,
            size,
            [f32_in(p, "W1", 1.0), f32_in(p, "W2", 0.0), f32_in(p, "W3", 0.0), f32_in(p, "W4", 0.0)],
            f32_in(p, "iScale", 1.0),
            2.5,
            0,
            0,
            c1,
            c2,
        )),
        "TextureNodeTexWood" => V::Color(tex_wood(co, size, turbul, noisebasis, 0, 2, hard, c1, c2)),
        "TextureNodeViewer" => V::Color(c_in(p, "Color", [1.0, 0.0, 0.0, 1.0])),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w278_tex_smoke() {
        let c1 = [0.0, 0.0, 0.0, 1.0];
        let c2 = [1.0, 1.0, 1.0, 1.0];
        let o = tex_output_eval([0.3, 0.6, 0.9, 1.0]);
        assert_eq!([o[0], o[1], o[2]], [0.3, 0.6, 0.9]);
        assert!((o[3] - 0.6).abs() < 1e-6);
        let b = tex_blend([0.0, 0.0, 0.0], 0, false, c1, c2);
        assert!((b[0] - 0.5).abs() < 1e-6);
        // Musgrave stype=3 is TEX_FBM (0 octaves -> 0.0); stype=4 is TEX_HTERRAIN (offset + noise).
        let fbm0 = tex_musgrave([0.2, 0.3, 0.4], 0.5, 1.0, 2.0, 0.0, 1.0, 1.0, 1.0, 0, 3, c1, c2);
        assert_eq!(fbm0[0], 0.0);
        let ht0 = tex_musgrave([0.2, 0.3, 0.4], 0.5, 1.0, 2.0, 0.0, 1.0, 1.0, 1.0, 0, 4, c1, c2);
        assert_ne!(ht0[0], 0.0);
        let id = CurveTable::build(&[CurvePt { x: 0.0, y: 0.0, is_vector: false }, CurvePt { x: 1.0, y: 1.0, is_vector: false }], 0.0, 1.0);
        assert!((id.eval(0.37, true) - 0.37).abs() < 1e-5);
        assert_eq!(tex_image_sample([0.0, 0.0, 0.0], 2, 2, &[[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 0.0, 1.0]]), [1.0, 1.0, 0.0, 1.0]);
    }
}

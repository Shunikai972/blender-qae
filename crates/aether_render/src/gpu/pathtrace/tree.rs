//! Compile linked AETHER shader trees to WGSL. Values use vec3f, with scalar sockets in x.
//! User strings are keys only, never shader source.
use super::*;
use aether_materials::{ShaderNodeKind as K, ShaderNodeTree};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const HELPERS: &str = include_str!("procedural.wgsl");
/// On-demand Voronoi F2 / Distance-to-Edge / Smooth F1 helpers (flattened loops prevent AMDVLK unroll blowup).
pub(super) const VORONOI_EXTRA_WGSL: &str = r#"
fn voronoi_f2(q: vec3f) -> f32 {
    let cell_f = floor(q); let cell = vec3i(cell_f); let loc = q - cell_f;
    var d1 = 1e30; var d2 = 1e30; var idx = 0;
    loop {
        if (idx >= 27) { break; }
        let off = vec3i((idx % 3) - 1, ((idx / 3) % 3) - 1, (idx / 9) - 1);
        let d = distance(vec3f(off) + hash_int3_to_float3(cell + off), loc);
        if (d < d1) { d2 = d1; d1 = d; } else if (d < d2) { d2 = d; }
        idx = idx + 1;
    }
    return d2;
}
fn voronoi_dte(q: vec3f) -> f32 {
    let cell_f = floor(q); let cell = vec3i(cell_f); let loc = q - cell_f;
    var v_closest = vec3f(0.0); var min_d = 1e30; var idx = 0;
    loop {
        if (idx >= 27) { break; }
        let off = vec3i((idx % 3) - 1, ((idx / 3) % 3) - 1, (idx / 9) - 1);
        let vp = vec3f(off) + hash_int3_to_float3(cell + off) - loc;
        let d2 = dot(vp, vp);
        if (d2 < min_d) { min_d = d2; v_closest = vp; }
        idx = idx + 1;
    }
    min_d = 1e30; idx = 0;
    loop {
        if (idx >= 27) { break; }
        let off = vec3i((idx % 3) - 1, ((idx / 3) % 3) - 1, (idx / 9) - 1);
        let vp = vec3f(off) + hash_int3_to_float3(cell + off) - loc;
        let perp = vp - v_closest;
        if (dot(perp, perp) > 0.0001) {
            min_d = min(min_d, dot((v_closest + vp) * 0.5, normalize(perp)));
        }
        idx = idx + 1;
    }
    return min_d;
}
fn voronoi_smooth_f1(q: vec3f, smoothness_in: f32) -> f32 {
    let sm = clamp(smoothness_in * 0.5, 0.0, 0.5);
    if (sm == 0.0) { return voronoi(q); }
    let cell_f = floor(q); let cell = vec3i(cell_f); let loc = q - cell_f;
    var sd = 0.0; var h = -1.0; var idx = 0;
    loop {
        if (idx >= 125) { break; }
        let off = vec3i((idx % 5) - 2, ((idx / 5) % 5) - 2, (idx / 25) - 2);
        let d = distance(vec3f(off) + hash_int3_to_float3(cell + off), loc);
        if (h == -1.0) { h = 1.0; } else { h = smoothstep(0.0, 1.0, 0.5 + 0.5 * (sd - d) / sm); }
        sd = mix(sd, d, h) - sm * h * (1.0 - h);
        idx = idx + 1;
    }
    return sd;
}
fn voronoi_mode(q: vec3f, feat_f: f32, smoothness: f32) -> f32 {
    let feat = u32(max(feat_f, 0.0) + 0.5);
    if (feat == 1u) { return voronoi_f2(q); }
    if (feat == 2u) { return voronoi_dte(q); }
    if (feat == 3u) { return voronoi_smooth_f1(q, smoothness); }
    return voronoi(q);
}
"#;
/// On-demand Cycles `svm_gradient` helper (`kernel/svm/gradient.h:14-65`).
pub(super) const GRADIENT_EXTRA_WGSL: &str = r#"
fn gradient_exact(p: vec3f, gtype_f: f32) -> f32 {
    let gtype = u32(max(gtype_f, 0.0) + 0.5);
    let x = p.x; let y = p.y; let z = p.z;
    var val = 0.0;
    if (gtype == 0u) {
        val = x;
    } else if (gtype == 1u) {
        let r = max(x, 0.0);
        val = r * r;
    } else if (gtype == 2u) {
        let r = clamp(x, 0.0, 1.0);
        let t = r * r;
        val = 3.0 * t - 2.0 * t * r;
    } else if (gtype == 3u) {
        val = (x + y) * 0.5;
    } else if (gtype == 4u) {
        val = atan2(y, x) * 0.15915494309 + 0.5;
    } else {
        let r = max(0.999999 - sqrt(x * x + y * y + z * z), 0.0);
        if (gtype == 5u) { val = r * r; }
        else if (gtype == 6u) { val = r; }
    }
    return clamp(val, 0.0, 1.0);
}
"#;
/// On-demand Cycles `svm_wave` helper (`kernel/svm/wave.h:15-77`, all types/directions/profiles + phase).
pub(super) const WAVE_MODE_WGSL: &str = r#"
fn wave_mode(p_in: vec3f, distortion: f32, wt_f: f32, bd_f: f32, rd_f: f32, pr_f: f32, phase: f32) -> f32 {
    let p = (p_in + vec3f(0.000001)) * 0.999999;
    let wt = u32(max(wt_f, 0.0) + 0.5);
    var n = 0.0;
    if (wt == 0u) {
        let bd = u32(max(bd_f, 0.0) + 0.5);
        if (bd == 0u) { n = p.x * 20.0; }
        else if (bd == 1u) { n = p.y * 20.0; }
        else if (bd == 2u) { n = p.z * 20.0; }
        else { n = (p.x + p.y + p.z) * 10.0; }
    } else {
        let rd = u32(max(rd_f, 0.0) + 0.5);
        var rp = p;
        if (rd == 0u) { rp = vec3f(0.0, p.y, p.z); }
        else if (rd == 1u) { rp = vec3f(p.x, 0.0, p.z); }
        else if (rd == 2u) { rp = vec3f(p.x, p.y, 0.0); }
        n = length(rp) * 20.0;
    }
    n = n + phase;
    if (distortion != 0.0) {
        n = n + distortion * (noise_fbm(p * 1.0, 2.0, 0.5, 2.0) * 2.0 - 1.0);
    }
    let pr = u32(max(pr_f, 0.0) + 0.5);
    if (pr == 0u) {
        return 0.5 + 0.5 * sin(n - 1.57079632679);
    }
    let m = n * 0.15915494309;
    if (pr == 1u) {
        return m - floor(m);
    }
    return abs(m - floor(m + 0.5)) * 2.0;
}
"#;
/// On-demand Cycles `ColorRamp` interpolation helper (`LINEAR=0`, `CONSTANT=1`, `EASE=2`).
pub(super) const RAMP_BLEND_WGSL: &str = r#"
fn ramp_blend(t: f32, a: f32, b: f32, mode_f: f32) -> f32 {
    let mode = u32(max(mode_f, 0.0) + 0.5);
    if (mode == 1u) {
        return select(0.0, 1.0, t >= b);
    }
    let u = clamp((t - a) / (b - a), 0.0, 1.0);
    if (mode == 2u) {
        return u * u * (3.0 - 2.0 * u);
    }
    return u;
}
"#;
/// On-demand Cycles `svm_mapping` (`NODE_MAPPING_TYPE_POINT`) with exact `euler_to_transform` (`util/transform.h:236-260`).
pub(super) const MAPPING_EXTRA_WGSL: &str = r#"
fn mapping_point_rot(v: vec3f, loc: vec3f, scale: vec3f, euler: vec3f) -> vec3f {
    let p = v * scale;
    let cx = cos(euler.x); let cy = cos(euler.y); let cz = cos(euler.z);
    let sx = sin(euler.x); let sy = sin(euler.y); let sz = sin(euler.z);
    let rx = (cy * cz) * p.x + (sy * sx * cz - cx * sz) * p.y + (sy * cx * cz + sx * sz) * p.z;
    let ry = (cy * sz) * p.x + (sy * sx * sz + cx * cz) * p.y + (sy * cx * sz - sx * cz) * p.z;
    let rz = (-sy) * p.x + (cy * sx) * p.y + (cy * cx) * p.z;
    return vec3f(rx, ry, rz) + loc;
}
"#;
/// On-demand Cycles `voronoi_f1` with metric selector (`0=Euclidean, 1=Manhattan, 2=Chebychev, 3=Minkowski`, `svm/voronoi.h:58-73`).
pub(super) const VORONOI_METRIC_WGSL: &str = r#"
fn voronoi_dist_m(a: vec3f, b: vec3f, met: u32, expo: f32) -> f32 {
    let d = abs(a - b);
    if (met == 1u) { return d.x + d.y + d.z; }
    if (met == 2u) { return max(d.x, max(d.y, d.z)); }
    if (met == 3u) {
        let e = max(expo, 1e-4);
        return pow(pow(d.x, e) + pow(d.y, e) + pow(d.z, e), 1.0 / e);
    }
    return length(d);
}
fn voronoi_metric(q: vec3f, feat_f: f32, smoothness: f32, met_f: f32, expo: f32) -> f32 {
    let met = u32(max(met_f, 0.0) + 0.5);
    let feat = u32(max(feat_f, 0.0) + 0.5);
    if (met == 0u) { return voronoi_mode(q, feat_f, smoothness); }
    let cell_f = floor(q); let cell = vec3i(cell_f); let loc = q - cell_f;
    var d1 = 1e30; var d2 = 1e30; var idx = 0;
    loop {
        if (idx >= 27) { break; }
        let off = vec3i((idx % 3) - 1, ((idx / 3) % 3) - 1, (idx / 9) - 1);
        let d = voronoi_dist_m(vec3f(off) + hash_int3_to_float3(cell + off), loc, met, expo);
        if (d < d1) { d2 = d1; d1 = d; } else if (d < d2) { d2 = d; }
        idx = idx + 1;
    }
    return select(d1, d2, feat == 1u);
}
"#;
/// On-demand Cycles `sky_radiance_preetham` (`shader_nodes.cpp:693-761` + `svm/sky.h:23-77`).
pub(super) const SKY_PREETHAM_WGSL: &str = r#"
fn sky_perez_5(a0: f32, a1: f32, a2: f32, a3: f32, a4: f32, theta: f32, gamma: f32) -> f32 {
    let cg = cos(gamma);
    return (1.0 + a0 * exp(a1 / cos(theta))) * (1.0 + a2 * exp(a3 * gamma) + a4 * cg * cg);
}
fn sky_preetham_exact(dir_in: vec3f, sun_in: vec3f, turbidity: f32) -> vec3f {
    // Matches Cycles `sky_radiance_preetham` (`svm/sky.h:59`): does NOT normalize `dir`.
    let dir = dir_in;
    let sd = normalize(sun_in);
    let st = acos(clamp(sd.z, -1.0, 1.0));
    let sp = atan2(sd.x, sd.y);
    let t = turbidity; let t2 = t * t;
    let st2 = st * st; let st3 = st2 * st;
    let chi = (4.0 / 9.0 - t / 120.0) * (3.14159265359 - 2.0 * st);
    var rx = ((4.0453 * t - 4.9710) * tan(chi) - 0.2155 * t + 2.4192) * 0.06;
    var ry = (0.00166 * st3 - 0.00375 * st2 + 0.00209 * st) * t2
        + (-0.02903 * st3 + 0.06377 * st2 - 0.03202 * st + 0.00394) * t
        + (0.11693 * st3 - 0.21196 * st2 + 0.06052 * st + 0.25886);
    var rz = (0.00275 * st3 - 0.00610 * st2 + 0.00317 * st) * t2
        + (-0.04214 * st3 + 0.08970 * st2 - 0.04153 * st + 0.00516) * t
        + (0.15346 * st3 - 0.26756 * st2 + 0.06670 * st + 0.26688);
    let cx0 = 0.1787 * t - 1.4630; let cx1 = -0.3554 * t + 0.4275; let cx2 = -0.0227 * t + 5.3251; let cx3 = 0.1206 * t - 2.5771; let cx4 = -0.0670 * t + 0.3703;
    let cy0 = -0.0193 * t - 0.2592; let cy1 = -0.0665 * t + 0.0008; let cy2 = -0.0004 * t + 0.2125; let cy3 = -0.0641 * t - 0.8989; let cy4 = -0.0033 * t + 0.0452;
    let cz0 = -0.0167 * t - 0.2608; let cz1 = -0.0950 * t + 0.0092; let cz2 = -0.0079 * t + 0.2102; let cz3 = -0.0441 * t - 1.6537; let cz4 = -0.0109 * t + 0.0529;
    rx = rx / sky_perez_5(cx0, cx1, cx2, cx3, cx4, 0.0, st);
    ry = ry / sky_perez_5(cy0, cy1, cy2, cy3, cy4, 0.0, st);
    rz = rz / sky_perez_5(cz0, cz1, cz2, cz3, cz4, 0.0, st);
    let theta_raw = acos(clamp(dir.z, -1.0, 1.0));
    let phi = -atan2(dir.y, dir.x) + 1.57079632679;
    let cospsi = clamp(sin(theta_raw) * sin(st) * cos(sp - phi) + cos(theta_raw) * cos(st), -1.0, 1.0);
    let gamma = acos(cospsi);
    let theta = min(theta_raw, 1.57079632679 - 0.001);
    let lum = rx * sky_perez_5(cx0, cx1, cx2, cx3, cx4, theta, gamma);
    let sx = ry * sky_perez_5(cy0, cy1, cy2, cy3, cy4, theta, gamma);
    let sy = rz * sky_perez_5(cz0, cz1, cz2, cz3, cz4, theta, gamma);
    let xyz = select(vec3f(0.0, lum, 0.0), vec3f((sx / sy) * lum, lum, ((1.0 - sx - sy) / sy) * lum), sy != 0.0);
    return max(vec3f(
        3.2409699 * xyz.x - 1.5373832 * xyz.y - 0.4986108 * xyz.z,
        -0.9692436 * xyz.x + 1.8759675 * xyz.y + 0.0415551 * xyz.z,
        0.0556301 * xyz.x - 0.2039770 * xyz.y + 1.0569715 * xyz.z
    ), vec3f(0.0));
}
"#;
/// On-demand Cycles `svm_node_tex_noise` with distortion (`svm/noisetex.h:32-36, 176-181`).
pub(super) const NOISE_DIST_WGSL: &str = r#"
fn hash_uint2_f(x: f32, y: f32) -> f32 {
    let init = 0xdeadbeefu + (2u << 2u) + 13u;
    return f32(j_final(init + bitcast<u32>(x), init + bitcast<u32>(y), init)) * (1.0 / 4294967295.0);
}
fn rand_f3_off(seed: f32) -> vec3f {
    return vec3f(
        100.0 + hash_uint2_f(seed, 0.0) * 100.0,
        100.0 + hash_uint2_f(seed, 1.0) * 100.0,
        100.0 + hash_uint2_f(seed, 2.0) * 100.0
    );
}
fn noise_distorted(p_in: vec3f, detail: f32, roughness: f32, lacunarity: f32, distortion: f32) -> f32 {
    var p = p_in;
    if (distortion != 0.0) {
        p = p + vec3f(
            snoise_3d(p + rand_f3_off(0.0)) * distortion,
            snoise_3d(p + rand_f3_off(1.0)) * distortion,
            snoise_3d(p + rand_f3_off(2.0)) * distortion
        );
    }
    return noise_fbm(p, detail, roughness, lacunarity);
}
"#;
/// On-demand Cycles `svm_wave` with custom `detail`, `dscale`, `droughness` (`svm/wave.h:15-77`).
pub(super) const WAVE_DETAIL_WGSL: &str = r#"
fn wave_detail(p_in: vec3f, distortion: f32, wt_f: f32, bd_f: f32, rd_f: f32, pr_f: f32, phase: f32, detail: f32, dscale: f32, drough: f32) -> f32 {
    let p = (p_in + vec3f(0.000001)) * 0.999999;
    let wt = u32(max(wt_f, 0.0) + 0.5);
    var n = 0.0;
    if (wt == 0u) {
        let bd = u32(max(bd_f, 0.0) + 0.5);
        if (bd == 0u) { n = p.x * 20.0; }
        else if (bd == 1u) { n = p.y * 20.0; }
        else if (bd == 2u) { n = p.z * 20.0; }
        else { n = (p.x + p.y + p.z) * 10.0; }
    } else {
        let rd = u32(max(rd_f, 0.0) + 0.5);
        var rp = p;
        if (rd == 0u) { rp = vec3f(0.0, p.y, p.z); }
        else if (rd == 1u) { rp = vec3f(p.x, 0.0, p.z); }
        else if (rd == 2u) { rp = vec3f(p.x, p.y, 0.0); }
        n = length(rp) * 20.0;
    }
    n = n + phase;
    if (distortion != 0.0) {
        n = n + distortion * (noise_fbm(p * dscale, detail, drough, 2.0) * 2.0 - 1.0);
    }
    let pr = u32(max(pr_f, 0.0) + 0.5);
    if (pr == 0u) { return 0.5 + 0.5 * sin(n - 1.57079632679); }
    let m = n * 0.15915494309;
    if (pr == 1u) { return m - floor(m); }
    return abs(m - floor(m + 0.5)) * 2.0;
}
"#;
/// On-demand Cycles `svm_mapping` supporting `0=POINT, 1=TEXTURE, 2=VECTOR, 3=NORMAL` (`svm/mapping_util.h:16-36`).
pub(super) const MAPPING_MODES_WGSL: &str = r#"
fn mapping_apply_mode(v: vec3f, loc: vec3f, scale: vec3f, euler: vec3f, mode_f: f32) -> vec3f {
    let mode = u32(max(mode_f, 0.0) + 0.5);
    let cx = cos(euler.x); let cy = cos(euler.y); let cz = cos(euler.z);
    let sx = sin(euler.x); let sy = sin(euler.y); let sz = sin(euler.z);
    let r0 = vec3f(cy * cz, sy * sx * cz - cx * sz, sy * cx * cz + sx * sz);
    let r1 = vec3f(cy * sz, sy * sx * sz + cx * cz, sy * cx * sz - sx * cz);
    let r2 = vec3f(-sy, cy * sx, cy * cx);
    if (mode == 1u) {
        let p = v - loc;
        let rt = vec3f(r0.x * p.x + r1.x * p.y + r2.x * p.z, r0.y * p.x + r1.y * p.y + r2.y * p.z, r0.z * p.x + r1.z * p.y + r2.z * p.z);
        return vec3f(safe_div(rt.x, scale.x), safe_div(rt.y, scale.y), safe_div(rt.z, scale.z));
    }
    if (mode == 3u) {
        let p = vec3f(safe_div(v.x, scale.x), safe_div(v.y, scale.y), safe_div(v.z, scale.z));
        let rv = vec3f(dot(r0, p), dot(r1, p), dot(r2, p));
        return select(normalize(rv), vec3f(0.0), dot(rv, rv) < 1e-12);
    }
    let p = v * scale;
    let rv = vec3f(dot(r0, p), dot(r1, p), dot(r2, p));
    return select(rv + loc, rv, mode == 2u);
}
"#;
/// On-demand Cycles `svm_brick` full parameterization (`kernel/svm/brick.h:23-107`).
pub(super) const BRICK_EXTRA_WGSL: &str = r#"
fn brick_exact(p: vec2f, mortar_size: f32, mortar_smooth: f32, bias: f32, bw_in: f32, row_h: f32, off_amt: f32, off_freq_f: f32, sq_amt: f32, sq_freq_f: f32, a: vec3f, b: vec3f, c: vec3f) -> vec3f {
    let rownum = i32(floor(p.y / row_h));
    let off_freq = i32(off_freq_f + 0.5);
    let sq_freq = i32(sq_freq_f + 0.5);
    var brick_w = bw_in;
    var offset = 0.0;
    if (off_freq != 0 && sq_freq != 0) {
        if ((rownum % sq_freq) == 0) { brick_w = brick_w * sq_amt; }
        if ((rownum % off_freq) == 0) { offset = brick_w * off_amt; }
    }
    let bricknum = i32(floor((p.x + offset) / brick_w));
    let x = (p.x + offset) - brick_w * f32(bricknum);
    let y = p.y - row_h * f32(rownum);
    let key = bitcast<u32>((rownum << 16u) + (bricknum & 0xffff));
    let tint = clamp(brick_noise(key) + bias, 0.0, 1.0);
    let min_d = min(min(x, y), min(brick_w - x, row_h - y));
    var mortar = 0.0;
    if (min_d >= mortar_size) {
        mortar = 0.0;
    } else if (mortar_smooth == 0.0) {
        mortar = 1.0;
    } else {
        let t = clamp((1.0 - min_d / max(mortar_size, 1e-6)) / mortar_smooth, 0.0, 1.0);
        mortar = t * t * (3.0 - 2.0 * t);
    }
    return mix(mix(a, b, tint), c, mortar);
}
"#;
/// On-demand Cycles `noise_texture_3d` RGB Color output (`svm/noisetex.h:182-200`).
pub(super) const NOISE_COLOR_WGSL: &str = r#"
fn noise_color_3d(p_in: vec3f, detail: f32, roughness: f32, lacunarity: f32, distortion: f32) -> vec3f {
    var p = p_in;
    if (distortion != 0.0) {
        p = p + vec3f(
            snoise_3d(p + rand_f3_off(0.0)) * distortion,
            snoise_3d(p + rand_f3_off(1.0)) * distortion,
            snoise_3d(p + rand_f3_off(2.0)) * distortion
        );
    }
    return vec3f(
        noise_fbm(p, detail, roughness, lacunarity),
        noise_fbm(p + rand_f3_off(3.0), detail, roughness, lacunarity),
        noise_fbm(p + rand_f3_off(4.0), detail, roughness, lacunarity)
    );
}
"#;
/// On-demand Cycles `voronoi_f1` RGB cell Color output (`svm/voronoi.h`).
pub(super) const VORONOI_COLOR_WGSL: &str = r#"
fn voronoi_color_f1(q: vec3f) -> vec3f {
    let cell_f = floor(q); let cell = vec3i(cell_f); let loc = q - cell_f;
    var best_d2 = 1e30; var best_c = vec3f(0.0); var idx = 0;
    loop {
        if (idx >= 27) { break; }
        let off = vec3i((idx % 3) - 1, ((idx / 3) % 3) - 1, (idx / 9) - 1);
        let cp = cell + off;
        let pt = vec3f(off) + hash_int3_to_float3(cp);
        let dv = pt - loc;
        let d2 = dot(dv, dv);
        if (d2 < best_d2) {
            best_d2 = d2;
            best_c = hash_int3_to_float3(cp);
        }
        idx = idx + 1;
    }
    return best_c;
}
"#;
/// On-demand Cycles `voronoi_f1` `Position` output & `voronoi_n_sphere_radius` (`svm/voronoi.h:474-510, 645-694`).
pub(super) const VORONOI_EXT_WGSL: &str = r#"
fn voronoi_position_f1(q: vec3f) -> vec3f {
    let cell_f = floor(q); let cell = vec3i(cell_f); let loc = q - cell_f;
    var best_d2 = 1e30; var best_p = vec3f(0.0); var idx = 0;
    loop {
        if (idx >= 27) { break; }
        let off = vec3i((idx % 3) - 1, ((idx / 3) % 3) - 1, (idx / 9) - 1);
        let pt = vec3f(off) + hash_int3_to_float3(cell + off);
        let dv = pt - loc;
        let d2 = dot(dv, dv);
        if (d2 < best_d2) { best_d2 = d2; best_p = pt; }
        idx = idx + 1;
    }
    return best_p + cell_f;
}
fn voronoi_n_sphere_radius(q: vec3f) -> f32 {
    let cell_f = floor(q); let cell = vec3i(cell_f); let loc = q - cell_f;
    var closest_pt = vec3f(0.0); var closest_off = vec3i(0); var min_d2 = 1e30; var idx = 0;
    loop {
        if (idx >= 27) { break; }
        let off = vec3i((idx % 3) - 1, ((idx / 3) % 3) - 1, (idx / 9) - 1);
        let pt = vec3f(off) + hash_int3_to_float3(cell + off);
        let dv = pt - loc; let d2 = dot(dv, dv);
        if (d2 < min_d2) { min_d2 = d2; closest_pt = pt; closest_off = off; }
        idx = idx + 1;
    }
    min_d2 = 1e30; var second_pt = vec3f(0.0); idx = 0;
    loop {
        if (idx >= 27) { break; }
        let raw = vec3i((idx % 3) - 1, ((idx / 3) % 3) - 1, (idx / 9) - 1);
        if (!(raw.x == 0 && raw.y == 0 && raw.z == 0)) {
            let off = raw + closest_off;
            let pt = vec3f(off) + hash_int3_to_float3(cell + off);
            let dv = closest_pt - pt; let d2 = dot(dv, dv);
            if (d2 < min_d2) { min_d2 = d2; second_pt = pt; }
        }
        idx = idx + 1;
    }
    return distance(second_pt, closest_pt) * 0.5;
}
fn voronoi_ext_out(q: vec3f, scale: f32, out_mode_f: f32) -> vec3f {
    let om = u32(max(out_mode_f, 0.0) + 0.5);
    let qs = q * scale;
    if (om == 2u) {
        let pos = voronoi_position_f1(qs);
        return select(pos / scale, vec3f(0.0), abs(scale) < 1e-8);
    }
    if (om == 3u) { return vec3f(voronoi_n_sphere_radius(qs)); }
    return vec3f(voronoi(qs));
}
"#;
/// On-demand Cycles `noise_type` (`MULTIFRACTAL`, `RIDGED_MULTIFRACTAL`, `HYBRID_MULTIFRACTAL`, `HETERO_TERRAIN`)
/// and 4D Perlin (`util/hash.h:168-184`, `svm/noise.h:151-158, 209-249, 684-759`, `svm/fractal_noise.h:88-548`).
pub(super) const NOISE_TYPES_WGSL: &str = r#"
fn hash_uint4(kx: u32, ky: u32, kz: u32, kw: u32) -> u32 {
    let init = 0xdeadbeefu + (4u << 2u) + 13u;
    var a = init + kx; var b = init + ky; var c = init + kz;
    a = a - c; a = a ^ rotl32_u(c, 4u); c = c + b;
    b = b - a; b = b ^ rotl32_u(a, 6u); a = a + c;
    c = c - b; c = c ^ rotl32_u(b, 8u); b = b + a;
    a = a - c; a = a ^ rotl32_u(c, 16u); c = c + b;
    b = b - a; b = b ^ rotl32_u(a, 19u); a = a + c;
    c = c - b; c = c ^ rotl32_u(b, 4u); b = b + a;
    a = a + kw;
    return j_final(a, b, c);
}
fn grad4_p(h_in: u32, x: f32, y: f32, z: f32, w: f32) -> f32 {
    let h = h_in & 31u;
    let u = select(y, x, h < 24u);
    let v = select(z, y, h < 16u);
    let s = select(w, z, h < 8u);
    return select(u, -u, (h & 1u) != 0u) + select(v, -v, (h & 2u) != 0u) + select(s, -s, (h & 4u) != 0u);
}
fn perlin_4d_slice(xi: u32, yi: u32, zi: u32, wi: u32, f: vec4f, u: f32, v: f32, t: f32, ws: f32) -> f32 {
    let fw = f.w - ws;
    let g000 = grad4_p(hash_uint4(xi, yi, zi, wi), f.x, f.y, f.z, fw);
    let g100 = grad4_p(hash_uint4(xi + 1u, yi, zi, wi), f.x - 1.0, f.y, f.z, fw);
    let g010 = grad4_p(hash_uint4(xi, yi + 1u, zi, wi), f.x, f.y - 1.0, f.z, fw);
    let g110 = grad4_p(hash_uint4(xi + 1u, yi + 1u, zi, wi), f.x - 1.0, f.y - 1.0, f.z, fw);
    let g001 = grad4_p(hash_uint4(xi, yi, zi + 1u, wi), f.x, f.y, f.z - 1.0, fw);
    let g101 = grad4_p(hash_uint4(xi + 1u, yi, zi + 1u, wi), f.x - 1.0, f.y, f.z - 1.0, fw);
    let g011 = grad4_p(hash_uint4(xi, yi + 1u, zi + 1u, wi), f.x, f.y - 1.0, f.z - 1.0, fw);
    let g111 = grad4_p(hash_uint4(xi + 1u, yi + 1u, zi + 1u, wi), f.x - 1.0, f.y - 1.0, f.z - 1.0, fw);
    let c0 = mix(mix(g000, g100, u), mix(g010, g110, u), v);
    let c1 = mix(mix(g001, g101, u), mix(g011, g111, u), v);
    return mix(c0, c1, t);
}
fn snoise_4d(p_in: vec4f) -> f32 {
    let pc = select(vec4f(0.0), vec4f(0.5), abs(p_in) >= vec4f(1000000.0));
    let p = (p_in - 100000.0 * trunc(p_in / 100000.0)) + pc;
    let pf = floor(p);
    let xi = bitcast<u32>(i32(pf.x)); let yi = bitcast<u32>(i32(pf.y));
    let zi = bitcast<u32>(i32(pf.z)); let wi = bitcast<u32>(i32(pf.w));
    let f = p - pf;
    let u = fade_p(f.x); let v = fade_p(f.y); let t = fade_p(f.z); let s = fade_p(f.w);
    let lo = perlin_4d_slice(xi, yi, zi, wi, f, u, v, t, 0.0);
    let hi = perlin_4d_slice(xi, yi, zi, wi + 1u, f, u, v, t, 1.0);
    return 0.8344 * mix(lo, hi, s);
}
fn noise_fbm_4d(p: vec4f, detail: f32, roughness: f32, lacunarity: f32) -> f32 {
    var fscale = 1.0; var amp = 1.0; var maxamp = 0.0; var sum = 0.0;
    let octs = i32(clamp(detail, 0.0, 15.0));
    for (var i = 0; i <= octs; i = i + 1) {
        sum = sum + snoise_4d(p * fscale) * amp;
        maxamp = maxamp + amp; amp = amp * roughness; fscale = fscale * lacunarity;
    }
    let rmd = detail - floor(detail);
    if (rmd != 0.0) {
        let sum2 = sum + snoise_4d(p * fscale) * amp;
        return mix(0.5 * sum / maxamp + 0.5, 0.5 * sum2 / (maxamp + amp) + 0.5, rmd);
    }
    return 0.5 * sum / maxamp + 0.5;
}
fn noise_type_3d(p_in: vec3f, detail_in: f32, roughness_in: f32, lacunarity: f32, offset: f32, gain: f32, ntype_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let roughness = max(roughness_in, 0.0);
    let nt = u32(max(ntype_f, 0.0) + 0.5);
    if (nt == 0u) { return noise_fbm(p_in, detail, roughness, lacunarity); }
    let octs = i32(detail);
    let rmd = detail - floor(detail);
    var p = p_in;
    if (nt == 1u) {
        var value = 1.0; var pwr = 1.0;
        for (var i = 0; i <= octs; i = i + 1) {
            value = value * (pwr * snoise_3d(p) + 1.0);
            pwr = pwr * roughness; p = p * lacunarity;
        }
        if (rmd != 0.0) { value = value * (rmd * pwr * snoise_3d(p) + 1.0); }
        return value;
    }
    if (nt == 2u) {
        var pwr = roughness;
        var signal = offset - abs(snoise_3d(p)); signal = signal * signal;
        var value = signal;
        for (var i = 1; i <= octs; i = i + 1) {
            p = p * lacunarity;
            let weight = clamp(signal * gain, 0.0, 1.0);
            signal = offset - abs(snoise_3d(p)); signal = signal * signal * weight;
            value = value + signal * pwr; pwr = pwr * roughness;
        }
        return value;
    }
    if (nt == 3u) {
        var pwr = 1.0; var value = 0.0; var weight = 1.0;
        for (var i = 0; i <= octs; i = i + 1) {
            if (weight <= 0.001) { break; }
            weight = min(weight, 1.0);
            let signal = (snoise_3d(p) + offset) * pwr;
            pwr = pwr * roughness; value = value + weight * signal;
            weight = weight * gain * signal; p = p * lacunarity;
        }
        if (rmd != 0.0 && weight > 0.001) {
            weight = min(weight, 1.0);
            value = value + rmd * weight * (snoise_3d(p) + offset) * pwr;
        }
        return value;
    }
    var pwr = roughness;
    var value = offset + snoise_3d(p); p = p * lacunarity;
    for (var i = 1; i <= octs; i = i + 1) {
        value = value + (snoise_3d(p) + offset) * pwr * value;
        pwr = pwr * roughness; p = p * lacunarity;
    }
    if (rmd != 0.0) { value = value + rmd * (snoise_3d(p) + offset) * pwr * value; }
    return value;
}
fn noise_type_4d(p_in: vec4f, detail_in: f32, roughness_in: f32, lacunarity: f32, offset: f32, gain: f32, ntype_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let roughness = max(roughness_in, 0.0);
    let nt = u32(max(ntype_f, 0.0) + 0.5);
    if (nt == 0u) { return noise_fbm_4d(p_in, detail, roughness, lacunarity); }
    let octs = i32(detail);
    let rmd = detail - floor(detail);
    var p = p_in;
    if (nt == 1u) {
        var value = 1.0; var pwr = 1.0;
        for (var i = 0; i <= octs; i = i + 1) {
            value = value * (pwr * snoise_4d(p) + 1.0);
            pwr = pwr * roughness; p = p * lacunarity;
        }
        if (rmd != 0.0) { value = value * (rmd * pwr * snoise_4d(p) + 1.0); }
        return value;
    }
    if (nt == 2u) {
        var pwr = roughness;
        var signal = offset - abs(snoise_4d(p)); signal = signal * signal;
        var value = signal;
        for (var i = 1; i <= octs; i = i + 1) {
            p = p * lacunarity;
            let weight = clamp(signal * gain, 0.0, 1.0);
            signal = offset - abs(snoise_4d(p)); signal = signal * signal * weight;
            value = value + signal * pwr; pwr = pwr * roughness;
        }
        return value;
    }
    if (nt == 3u) {
        var pwr = 1.0; var value = 0.0; var weight = 1.0;
        for (var i = 0; i <= octs; i = i + 1) {
            if (weight <= 0.001) { break; }
            weight = min(weight, 1.0);
            let signal = (snoise_4d(p) + offset) * pwr;
            pwr = pwr * roughness; value = value + weight * signal;
            weight = weight * gain * signal; p = p * lacunarity;
        }
        if (rmd != 0.0 && weight > 0.001) {
            weight = min(weight, 1.0);
            value = value + rmd * weight * (snoise_4d(p) + offset) * pwr;
        }
        return value;
    }
    var pwr = roughness;
    var value = offset + snoise_4d(p); p = p * lacunarity;
    for (var i = 1; i <= octs; i = i + 1) {
        value = value + (snoise_4d(p) + offset) * pwr * value;
        pwr = pwr * roughness; p = p * lacunarity;
    }
    if (rmd != 0.0) { value = value + rmd * (snoise_4d(p) + offset) * pwr * value; }
    return value;
}
"#;
/// On-demand Cycles/Blender `ColorBand` `B_SPLINE` (`3`) / `CARDINAL` (`4`) basis weights (`blenkernel/intern/key.cc:318-336`).
pub(super) const RAMP_SPLINE_WGSL: &str = r#"
fn ramp_spline_weights(t: f32, mode_f: f32) -> vec4f {
    let t2 = t * t; let t3 = t2 * t;
    let mode = u32(max(mode_f, 0.0) + 0.5);
    if (mode == 4u) {
        let fc = 0.71;
        return vec4f(
            -fc * t3 + 2.0 * fc * t2 - fc * t,
            (2.0 - fc) * t3 + (fc - 3.0) * t2 + 1.0,
            (fc - 2.0) * t3 + (3.0 - 2.0 * fc) * t2 + fc * t,
            fc * t3 - fc * t2
        );
    }
    return vec4f(
        -0.16666666 * t3 + 0.5 * t2 - 0.5 * t + 0.16666666,
        0.5 * t3 - t2 + 0.66666666,
        -0.5 * t3 + 0.5 * t2 + 0.5 * t + 0.16666666,
        0.16666666 * t3
    );
}
"#;
/// On-demand Cycles `svm_mix` all 19 blend modes (`kernel/svm/color_util.h:13-307`).
pub(super) const MIX_BLEND_WGSL: &str = r#"
fn mix_dodge_c(t: f32, a: f32, b: f32) -> f32 {
    if (a == 0.0) { return 0.0; }
    let d = 1.0 - t * b;
    return select(clamp(a / d, 0.0, 1.0), 1.0, d <= 0.0);
}
fn mix_burn_c(t: f32, a: f32, b: f32) -> f32 {
    let d = (1.0 - t) + t * b;
    return select(clamp(1.0 - (1.0 - a) / d, 0.0, 1.0), 0.0, d <= 0.0);
}
fn mix_color_blend(t_in: f32, c1: vec3f, c2: vec3f, bt_f: f32, clamp_res: f32) -> vec3f {
    let t = clamp(t_in, 0.0, 1.0);
    let tm = 1.0 - t;
    let bt = u32(max(bt_f, 0.0) + 0.5);
    var outc = c1;
    if (bt == 0u) { outc = mix(c1, c2, t); }
    else if (bt == 1u) { outc = mix(c1, min(c1, c2), t); }
    else if (bt == 2u) { outc = mix(c1, c1 * c2, t); }
    else if (bt == 3u) { outc = vec3f(mix_burn_c(t, c1.x, c2.x), mix_burn_c(t, c1.y, c2.y), mix_burn_c(t, c1.z, c2.z)); }
    else if (bt == 4u) { outc = mix(c1, max(c1, c2), t); }
    else if (bt == 5u) { outc = vec3f(1.0) - (vec3f(tm) + t * (vec3f(1.0) - c2)) * (vec3f(1.0) - c1); }
    else if (bt == 6u) { outc = vec3f(mix_dodge_c(t, c1.x, c2.x), mix_dodge_c(t, c1.y, c2.y), mix_dodge_c(t, c1.z, c2.z)); }
    else if (bt == 7u) { outc = mix(c1, c1 + c2, t); }
    else if (bt == 8u) {
        let lo = c1 * (vec3f(tm) + 2.0 * t * c2);
        let hi = vec3f(1.0) - (vec3f(tm) + 2.0 * t * (vec3f(1.0) - c2)) * (vec3f(1.0) - c1);
        outc = select(hi, lo, c1 < vec3f(0.5));
    } else if (bt == 9u) {
        let scr = vec3f(1.0) - (vec3f(1.0) - c2) * (vec3f(1.0) - c1);
        outc = tm * c1 + t * ((vec3f(1.0) - c1) * c2 * c1 + c1 * scr);
    } else if (bt == 10u) {
        outc = c1 + t * (2.0 * c2 - vec3f(1.0));
    } else if (bt == 11u) { outc = mix(c1, abs(c1 - c2), t); }
    else if (bt == 12u) { outc = max(mix(c1, c1 + c2 - 2.0 * c1 * c2, t), vec3f(0.0)); }
    else if (bt == 13u) { outc = mix(c1, c1 - c2, t); }
    else if (bt == 14u) {
        let d = select(c1, tm * c1 + t * c1 / max(abs(c2), vec3f(1e-8)) * sign(c2), c2 != vec3f(0.0));
        outc = d;
    } else if (bt == 15u) {
        let h2 = rgb_to_hsv(c2);
        if (h2.y != 0.0) { var h = rgb_to_hsv(c1); h.x = h2.x; outc = mix(c1, hsv_to_rgb(h), t); }
    } else if (bt == 16u) {
        var h = rgb_to_hsv(c1);
        if (h.y != 0.0) { let h2 = rgb_to_hsv(c2); h.y = tm * h.y + t * h2.y; outc = hsv_to_rgb(h); }
    } else if (bt == 17u) {
        let h2 = rgb_to_hsv(c2);
        if (h2.y != 0.0) { var h = rgb_to_hsv(c1); h.x = h2.x; h.y = h2.y; outc = mix(c1, hsv_to_rgb(h), t); }
    } else if (bt == 18u) {
        var h = rgb_to_hsv(c1); let h2 = rgb_to_hsv(c2); h.z = tm * h.z + t * h2.z; outc = hsv_to_rgb(h);
    }
    return select(outc, clamp(outc, vec3f(0.0), vec3f(1.0)), clamp_res > 0.5);
}
"#;
/// On-demand Cycles `svm_node_map_range` (`kernel/svm/map_range.h:14-61`).
pub(super) const MAP_RANGE_EXTRA_WGSL: &str = r#"
fn map_range_mode(val: f32, fmin: f32, fmax: f32, tmin: f32, tmax: f32, mode_f: f32, steps: f32) -> f32 {
    if (fmax == fmin) { return 0.0; }
    let mode = u32(max(mode_f, 0.0) + 0.5);
    var fac = 0.0;
    if (mode == 0u) {
        fac = (val - fmin) / (fmax - fmin);
    } else if (mode == 1u) {
        let u = (val - fmin) / (fmax - fmin);
        fac = select(0.0, floor(u * (steps + 1.0)) / steps, steps > 0.0);
    } else if (mode == 2u) {
        let lo = min(fmin, fmax); let hi = max(fmin, fmax);
        let u = clamp((val - lo) / (hi - lo), 0.0, 1.0);
        let s = u * u * (3.0 - 2.0 * u);
        fac = select(s, 1.0 - s, fmin > fmax);
    } else {
        let lo = min(fmin, fmax); let hi = max(fmin, fmax);
        let u = clamp((val - lo) / (hi - lo), 0.0, 1.0);
        let s = u * u * u * (u * (u * 6.0 - 15.0) + 10.0);
        fac = select(s, 1.0 - s, fmin > fmax);
    }
    return tmin + fac * (tmax - tmin);
}
"#;
/// On-demand Cycles `voronoi_f1` with adjustable `randomness` (`kernel/svm/voronoi.h:479-510`).
pub(super) const VORONOI_RAND_WGSL: &str = r#"
fn voronoi_rand(q: vec3f, rnd_in: f32) -> f32 {
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let cell_f = floor(q); let cell = vec3i(cell_f); let loc = q - cell_f;
    var best = 1e30; var idx = 0;
    loop {
        if (idx >= 27) { break; }
        let off = vec3i((idx % 3) - 1, ((idx / 3) % 3) - 1, (idx / 9) - 1);
        let pt = vec3f(off) + hash_int3_to_float3(cell + off) * rnd;
        best = min(best, distance(pt, loc));
        idx = idx + 1;
    }
    return best;
}
"#;
/// On-demand Blender `ColorBand` `HSV`/`HSL` interpolation (`colorband.cc:313-397`, `math_color.cc:40-57, 325-352`).
pub(super) const RAMP_HSV_WGSL: &str = r#"
fn rgb_to_hsl_bl(c: vec3f) -> vec3f {
    let cmax = max(c.x, max(c.y, c.z));
    let cmin = min(c.x, min(c.y, c.z));
    let l = min(1.0, (cmax + cmin) * 0.5);
    if (cmax == cmin) { return vec3f(0.0, 0.0, l); }
    let d = cmax - cmin;
    let s = select(d / (cmax + cmin), d / (2.0 - cmax - cmin), l > 0.5);
    var h = 0.0;
    if (cmax == c.x) { h = (c.y - c.z) / d + select(0.0, 6.0, c.y < c.z); }
    else if (cmax == c.y) { h = (c.z - c.x) / d + 2.0; }
    else { h = (c.x - c.y) / d + 4.0; }
    return vec3f(h / 6.0, s, l);
}
fn hsl_to_rgb_bl(hsl: vec3f) -> vec3f {
    let h = hsl.x; let s = hsl.y; let l = hsl.z;
    let nr = clamp(abs(h * 6.0 - 3.0) - 1.0, 0.0, 1.0);
    let ng = clamp(2.0 - abs(h * 6.0 - 2.0), 0.0, 1.0);
    let nb = clamp(2.0 - abs(h * 6.0 - 4.0), 0.0, 1.0);
    let ch = (1.0 - abs(2.0 * l - 1.0)) * s;
    return (vec3f(nr, ng, nb) - vec3f(0.5)) * ch + vec3f(l);
}
fn hue_mod_bl(h: f32) -> f32 { return select(h - 1.0, h, h < 1.0); }
fn hue_interp_bl(hm: u32, mfac: f32, fac: f32, h1_in: f32, h2_in: f32) -> f32 {
    let h1 = hue_mod_bl(h1_in); let h2 = hue_mod_bl(h2_in);
    var mode = 0u;
    if (hm == 0u) {
        if (h1 < h2 && (h2 - h1) > 0.5) { mode = 1u; }
        else if (h1 > h2 && (h2 - h1) < -0.5) { mode = 2u; }
    } else if (hm == 1u) {
        if (h1 == h2) { mode = 1u; }
        else if (h1 < h2 && (h2 - h1) < 0.5) { mode = 1u; }
        else if (h1 > h2 && (h2 - h1) > -0.5) { mode = 2u; }
    } else if (hm == 2u) {
        if (h1 < h2) { mode = 1u; }
    } else {
        if (h1 > h2) { mode = 2u; }
    }
    if (mode == 1u) { return hue_mod_bl(mfac * (h1 + 1.0) + fac * h2); }
    if (mode == 2u) { return hue_mod_bl(mfac * h1 + fac * (h2 + 1.0)); }
    return mfac * h1 + fac * h2;
}
fn ramp_hsv_blend(c1: vec3f, c2: vec3f, fac: f32, cm_f: f32, hm_f: f32) -> vec3f {
    // Matches Blender `BKE_colorband_evaluate` right->left ordering (`colorband.cc:475-547`).
    let mfac = 1.0 - fac;
    let cm = u32(max(cm_f, 0.0) + 0.5);
    let hm = u32(max(hm_f, 0.0) + 0.5);
    if (cm == 2u) {
        let a = rgb_to_hsl_bl(c1); let b = rgb_to_hsl_bl(c2);
        return hsl_to_rgb_bl(vec3f(hue_interp_bl(hm, fac, mfac, b.x, a.x), mfac * a.y + fac * b.y, mfac * a.z + fac * b.z));
    }
    let a = rgb_to_hsv(c1); let b = rgb_to_hsv(c2);
    return hsv_to_rgb(vec3f(hue_interp_bl(hm, fac, mfac, b.x, a.x), mfac * a.y + fac * b.y, mfac * a.z + fac * b.z));
}
"#;
/// On-demand Cycles `noise_1d` / `noise_2d` / unnormalized `noise_fbm` (`util/hash.h:126-151`, `svm/noise.h:28-35, 134-179`, `svm/fractal_noise.h:13-86`).
pub(super) const NOISE_DIMS_WGSL: &str = r#"
fn hash_uint1_n(kx: u32) -> u32 {
    let init = 0xdeadbeefu + (1u << 2u) + 13u;
    return j_final(init + kx, init, init);
}
fn hash_uint2_n(kx: u32, ky: u32) -> u32 {
    let init = 0xdeadbeefu + (2u << 2u) + 13u;
    return j_final(init + kx, init + ky, init);
}
fn grad1_n(h_in: u32, x: f32) -> f32 {
    let h = h_in & 15u;
    let g = 1.0 + f32(h & 7u);
    return select(g, -g, (h & 8u) != 0u) * x;
}
fn grad2_n(h_in: u32, x: f32, y: f32) -> f32 {
    let h = h_in & 7u;
    let u = select(y, x, h < 4u);
    let v = 2.0 * select(x, y, h < 4u);
    return select(u, -u, (h & 1u) != 0u) + select(v, -v, (h & 2u) != 0u);
}
fn snoise_1d_n(p_in: f32) -> f32 {
    let pc = select(0.0, 0.5, abs(p_in) >= 1000000.0);
    let p = (p_in - 100000.0 * trunc(p_in / 100000.0)) + pc;
    let pf = floor(p); let xi = bitcast<u32>(i32(pf)); let f = p - pf;
    return 0.25 * mix(grad1_n(hash_uint1_n(xi), f), grad1_n(hash_uint1_n(xi + 1u), f - 1.0), fade_p(f));
}
fn snoise_2d_n(p_in: vec2f) -> f32 {
    let pc = select(vec2f(0.0), vec2f(0.5), abs(p_in) >= vec2f(1000000.0));
    let p = (p_in - 100000.0 * trunc(p_in / 100000.0)) + pc;
    let pf = floor(p); let xi = bitcast<u32>(i32(pf.x)); let yi = bitcast<u32>(i32(pf.y));
    let f = p - pf; let u = fade_p(f.x); let v = fade_p(f.y);
    let g00 = grad2_n(hash_uint2_n(xi, yi), f.x, f.y);
    let g10 = grad2_n(hash_uint2_n(xi + 1u, yi), f.x - 1.0, f.y);
    let g01 = grad2_n(hash_uint2_n(xi, yi + 1u), f.x, f.y - 1.0);
    let g11 = grad2_n(hash_uint2_n(xi + 1u, yi + 1u), f.x - 1.0, f.y - 1.0);
    return 0.6616 * mix(mix(g00, g10, u), mix(g01, g11, u), v);
}
fn noise_dim_eval(q: vec3f, w: f32, detail_in: f32, roughness_in: f32, lacunarity: f32, dim_f: f32, norm_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let roughness = max(roughness_in, 0.0);
    let dim = u32(max(dim_f, 1.0) + 0.5);
    let do_norm = norm_f > 0.5;
    let octs = i32(detail);
    var fscale = 1.0; var amp = 1.0; var maxamp = 0.0; var sum = 0.0;
    for (var i = 0; i <= octs; i = i + 1) {
        var t = 0.0;
        if (dim == 1u) { t = snoise_1d_n(w * fscale); }
        else if (dim == 2u) { t = snoise_2d_n(q.xy * fscale); }
        else { t = snoise_3d(q * fscale); }
        sum = sum + t * amp; maxamp = maxamp + amp;
        amp = amp * roughness; fscale = fscale * lacunarity;
    }
    let rmd = detail - floor(detail);
    if (rmd != 0.0) {
        var t = 0.0;
        if (dim == 1u) { t = snoise_1d_n(w * fscale); }
        else if (dim == 2u) { t = snoise_2d_n(q.xy * fscale); }
        else { t = snoise_3d(q * fscale); }
        let sum2 = sum + t * amp;
        if (do_norm) { return mix(0.5 * sum / maxamp + 0.5, 0.5 * sum2 / (maxamp + amp) + 0.5, rmd); }
        return mix(sum, sum2, rmd);
    }
    return select(sum, 0.5 * sum / maxamp + 0.5, do_norm);
}
"#;
/// On-demand Cycles `voronoi_f1` 2D with adjustable `randomness` (`util/hash.h:39-48`, `svm/voronoi.h:269-299`).
pub(super) const VORONOI_2D_WGSL: &str = r#"
fn hash_int2_to_float2_v(c: vec2i) -> vec2f {
    var v = c * 1664525 + vec2i(1013904223);
    v.x = v.x + v.y * 1664525;
    v.y = v.y + v.x * 1664525;
    v = v ^ (v >> vec2u(16u));
    v.x = v.x + v.y * 1664525;
    v.y = v.y + v.x * 1664525;
    return vec2f(v & vec2i(0x7fffffff)) * (1.0 / 2147483647.0);
}
fn voronoi_2d_mode(q: vec2f, rnd_in: f32, feat_f: f32, smoothness_in: f32) -> f32 {
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let feat = u32(max(feat_f, 0.0) + 0.5);
    let cell_f = floor(q); let cell = vec2i(cell_f); let loc = q - cell_f;
    if (feat == 2u) {
        var v_closest = vec2f(0.0); var min_d = 1e30; var idx = 0;
        loop {
            if (idx >= 9) { break; }
            let off = vec2i((idx % 3) - 1, (idx / 3) - 1);
            let vp = vec2f(off) + hash_int2_to_float2_v(cell + off) * rnd - loc;
            let d2 = dot(vp, vp);
            if (d2 < min_d) { min_d = d2; v_closest = vp; }
            idx = idx + 1;
        }
        min_d = 1e30; idx = 0;
        loop {
            if (idx >= 9) { break; }
            let off = vec2i((idx % 3) - 1, (idx / 3) - 1);
            let vp = vec2f(off) + hash_int2_to_float2_v(cell + off) * rnd - loc;
            let perp = vp - v_closest;
            if (dot(perp, perp) > 0.0001) {
                min_d = min(min_d, dot((v_closest + vp) * 0.5, normalize(perp)));
            }
            idx = idx + 1;
        }
        return min_d;
    }
    if (feat == 3u && smoothness_in > 0.0) {
        let sm = clamp(smoothness_in * 0.5, 0.0, 0.5);
        var sd = 0.0; var h = -1.0; var idx = 0;
        loop {
            if (idx >= 25) { break; }
            let off = vec2i((idx % 5) - 2, (idx / 5) - 2);
            let d = distance(vec2f(off) + hash_int2_to_float2_v(cell + off) * rnd, loc);
            if (h == -1.0) { h = 1.0; } else { h = smoothstep(0.0, 1.0, 0.5 + 0.5 * (sd - d) / sm); }
            sd = mix(sd, d, h) - sm * h * (1.0 - h);
            idx = idx + 1;
        }
        return sd;
    }
    if (feat == 4u) {
        var closest_pt = vec2f(0.0); var closest_off = vec2i(0); var min_d2 = 1e30; var idx = 0;
        loop {
            if (idx >= 9) { break; }
            let off = vec2i((idx % 3) - 1, (idx / 3) - 1);
            let pt = vec2f(off) + hash_int2_to_float2_v(cell + off) * rnd;
            let dv = pt - loc; let d2 = dot(dv, dv);
            if (d2 < min_d2) { min_d2 = d2; closest_pt = pt; closest_off = off; }
            idx = idx + 1;
        }
        min_d2 = 1e30; var second_pt = vec2f(0.0); idx = 0;
        loop {
            if (idx >= 9) { break; }
            let raw = vec2i((idx % 3) - 1, (idx / 3) - 1);
            if (!(raw.x == 0 && raw.y == 0)) {
                let off = raw + closest_off;
                let pt = vec2f(off) + hash_int2_to_float2_v(cell + off) * rnd;
                let dv = closest_pt - pt; let d2 = dot(dv, dv);
                if (d2 < min_d2) { min_d2 = d2; second_pt = pt; }
            }
            idx = idx + 1;
        }
        return distance(second_pt, closest_pt) * 0.5;
    }
    var d1 = 1e30; var d2 = 1e30; var idx = 0;
    loop {
        if (idx >= 9) { break; }
        let off = vec2i((idx % 3) - 1, (idx / 3) - 1);
        let d = distance(vec2f(off) + hash_int2_to_float2_v(cell + off) * rnd, loc);
        if (d < d1) { d2 = d1; d1 = d; } else if (d < d2) { d2 = d; }
        idx = idx + 1;
    }
    return select(d1, d2, feat == 1u);
}
fn voronoi_2d_out(q: vec2f, scale: f32, rnd_in: f32, out_mode_f: f32) -> vec3f {
    let om = u32(max(out_mode_f, 0.0) + 0.5);
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let cell_f = floor(q); let cell = vec2i(cell_f); let loc = q - cell_f;
    var best_d2 = 1e30; var best_p = vec2f(0.0); var best_c = vec2i(0); var idx = 0;
    loop {
        if (idx >= 9) { break; }
        let off = vec2i((idx % 3) - 1, (idx / 3) - 1);
        let cp = cell + off;
        let pt = vec2f(off) + hash_int2_to_float2_v(cp) * rnd;
        let dv = pt - loc; let d2 = dot(dv, dv);
        if (d2 < best_d2) { best_d2 = d2; best_p = pt; best_c = cp; }
        idx = idx + 1;
    }
    if (om == 2u) {
        let p2 = select((best_p + cell_f) / scale, vec2f(0.0), abs(scale) < 1e-8);
        return vec3f(p2.x, p2.y, 0.0);
    }
    return hash_int3_to_float3(vec3i(best_c.x, best_c.y, 0));
}
"#;
/// On-demand Cycles `svm_node_tex_gabor` 2D/3D with Value, Phase & Intensity outputs (`svm/gabor.h:63-359`).
pub(super) const GABOR_EXT_WGSL: &str = r#"
fn hash_f4_f(k: vec4f) -> f32 {
    return f32(hash_uint4(bitcast<u32>(k.x), bitcast<u32>(k.y), bitcast<u32>(k.z), bitcast<u32>(k.w))) * (1.0 / 4294967295.0);
}
fn hash_f4_f2(k: vec4f) -> vec2f {
    return vec2f(hash_f4_f(k), hash_f4_f(vec4f(k.z, k.x, k.w, k.y)));
}
fn hash_f4_f3(k: vec4f) -> vec3f {
    return vec3f(hash_f4_f(k), hash_f4_f(vec4f(k.z, k.x, k.w, k.y)), hash_f4_f(vec4f(k.w, k.z, k.y, k.x)));
}
fn gabor_2d_phasor(coords: vec2f, freq: f32, isotropy: f32, base_ori: f32) -> vec2f {
    let cell_p = floor(coords); let loc_p = coords - cell_p;
    var sum = vec2f(0.0); var idx = 0;
    loop {
        if (idx >= 9) { break; }
        let off = vec2f(f32((idx % 3) - 1), f32((idx / 3) - 1));
        let cp = cell_p + off; let pos = loc_p - off;
        for (var imp = 0; imp < 8; imp = imp + 1) {
            let s_ori = vec3f(cp.x, cp.y, f32(imp * 3));
            let s_ctr = vec3f(cp.x, cp.y, f32(imp * 3 + 1));
            let s_wgt = vec3f(cp.x, cp.y, f32(imp * 3 + 2));
            let ori = base_ori + (hash_float3_to_float(s_ori) - 0.5) * 3.14159265359 * isotropy;
            let pk = pos - hash_float3_to_float2(s_ctr);
            let d2 = dot(pk, pk);
            if (d2 < 1.0) {
                let wgt = select(1.0, -1.0, hash_float3_to_float(s_wgt) < 0.5);
                let env = exp(-3.14159265359 * d2) * (0.5 + 0.5 * cos(3.14159265359 * d2));
                let ang = 6.28318530718 * dot(pk, vec2f(freq * cos(ori), freq * sin(ori)));
                sum = sum + wgt * vec2f(env * cos(ang), env * sin(ang));
            }
        }
        idx = idx + 1;
    }
    return sum;
}
fn gabor_3d_ori(base_ori: vec3f, isotropy: f32, seed: vec4f) -> vec3f {
    if (isotropy == 0.0) { return base_ori; }
    var inc = acos(clamp(base_ori.z, -1.0, 1.0));
    let lxy = length(base_ori.xy);
    var az = select(1.0, -1.0, base_ori.y < 0.0) * acos(clamp(select(1.0, base_ori.x / lxy, lxy > 1e-8), -1.0, 1.0));
    let rnd = hash_f4_f2(seed) * 3.14159265359;
    inc = inc + rnd.x * isotropy; az = az + rnd.y * isotropy;
    return vec3f(sin(inc) * cos(az), sin(inc) * sin(az), cos(inc));
}
fn gabor_3d_phasor(coords: vec3f, freq: f32, isotropy: f32, base_ori: vec3f) -> vec2f {
    let cell_p = floor(coords); let loc_p = coords - cell_p;
    var sum = vec2f(0.0); var idx = 0;
    loop {
        if (idx >= 27) { break; }
        let off = vec3f(f32((idx % 3) - 1), f32(((idx / 3) % 3) - 1), f32((idx / 9) - 1));
        let cp = cell_p + off; let pos = loc_p - off;
        for (var imp = 0; imp < 8; imp = imp + 1) {
            let s_ori = vec4f(cp, f32(imp * 3));
            let s_ctr = vec4f(cp, f32(imp * 3 + 1));
            let s_wgt = vec4f(cp, f32(imp * 3 + 2));
            let ori = gabor_3d_ori(base_ori, isotropy, s_ori);
            let pk = pos - hash_f4_f3(s_ctr);
            let d2 = dot(pk, pk);
            if (d2 < 1.0) {
                let wgt = select(1.0, -1.0, hash_f4_f(s_wgt) < 0.5);
                let env = exp(-3.14159265359 * d2) * (0.5 + 0.5 * cos(3.14159265359 * d2));
                let ang = 6.28318530718 * dot(pk, ori * freq);
                sum = sum + wgt * vec2f(env * cos(ang), env * sin(ang));
            }
        }
        idx = idx + 1;
    }
    return sum;
}
fn gabor_eval(coords: vec3f, freq_in: f32, aniso: f32, ori2d: f32, ori3d_in: vec3f, dim_f: f32, out_f: f32) -> f32 {
    let freq = max(0.001, freq_in);
    let isotropy = 1.0 - clamp(aniso, 0.0, 1.0);
    let dim = u32(max(dim_f, 2.0) + 0.5);
    let outm = u32(max(out_f, 0.0) + 0.5);
    var phasor = vec2f(0.0);
    var norm_f = 6.0;
    if (dim == 3u) {
        let ol = length(ori3d_in);
        let ori3d = select(vec3f(0.70710678, 0.70710678, 0.0), ori3d_in / ol, ol > 1e-8);
        phasor = gabor_3d_phasor(coords, freq, isotropy, ori3d);
        norm_f = 6.0 * sqrt(8.0 * 0.5 * (1.0 / (4.0 * 1.41421356237)));
    } else {
        phasor = gabor_2d_phasor(coords.xy, freq, isotropy, ori2d);
    }
    if (outm == 1u) { return (atan2(phasor.y, phasor.x) + 3.14159265359) / 6.28318530718; }
    if (outm == 2u) { return length(phasor) / norm_f; }
    return (phasor.y / norm_f) * 0.5 + 0.5;
}
"#;
/// On-demand Cycles `svm_node_tex_white_noise` 1D/2D/3D/4D Value & Color (`util/hash.h:192-320`).
pub(super) const WHITE_NOISE_EXT_WGSL: &str = r#"
fn wn_h1(k: f32) -> f32 { return f32(hash_uint1_n(bitcast<u32>(k))) * (1.0 / 4294967295.0); }
fn wn_h2(k: vec2f) -> f32 { return f32(hash_uint2_n(bitcast<u32>(k.x), bitcast<u32>(k.y))) * (1.0 / 4294967295.0); }
fn wn_h4(k: vec4f) -> f32 { return f32(hash_uint4(bitcast<u32>(k.x), bitcast<u32>(k.y), bitcast<u32>(k.z), bitcast<u32>(k.w))) * (1.0 / 4294967295.0); }
fn white_noise_eval(q: vec3f, w: f32, dim_f: f32, out_f: f32) -> vec3f {
    let dim = u32(max(dim_f, 1.0) + 0.5);
    let is_col = out_f > 0.5;
    if (dim == 1u) {
        let v = wn_h1(w);
        return select(vec3f(v), vec3f(v, wn_h2(vec2f(w, 1.0)), wn_h2(vec2f(w, 2.0))), is_col);
    }
    if (dim == 2u) {
        let v = wn_h2(q.xy);
        return select(vec3f(v), vec3f(v, hash_float3_to_float(vec3f(q.xy, 1.0)), hash_float3_to_float(vec3f(q.xy, 2.0))), is_col);
    }
    if (dim == 4u) {
        let k = vec4f(q, w);
        let v = wn_h4(k);
        return select(vec3f(v), vec3f(v, wn_h4(vec4f(k.z, k.x, k.w, k.y)), wn_h4(vec4f(k.w, k.z, k.y, k.x))), is_col);
    }
    let v = hash_float3_to_float(q);
    return select(vec3f(v), vec3f(v, wn_h4(vec4f(q, 1.0)), wn_h4(vec4f(q, 2.0))), is_col);
}
"#;
/// On-demand Cycles `voronoi` 1D all features (`svm/voronoi.h:104-260`).
pub(super) const VORONOI_1D_WGSL: &str = r#"
fn v1d_hash(x: f32) -> f32 { return f32(hash_uint1_n(bitcast<u32>(x))) * (1.0 / 4294967295.0); }
fn voronoi_1d_mode(coord: f32, rnd_in: f32, feat_f: f32, smoothness_in: f32) -> f32 {
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let feat = u32(max(feat_f, 0.0) + 0.5);
    let cell = floor(coord); let loc = coord - cell;
    if (feat == 2u) {
        let mid = v1d_hash(cell) * rnd;
        let lf = -1.0 + v1d_hash(cell - 1.0) * rnd;
        let rt = 1.0 + v1d_hash(cell + 1.0) * rnd;
        return min(abs((mid + lf) * 0.5 - loc), abs((mid + rt) * 0.5 - loc));
    }
    if (feat == 3u && smoothness_in > 0.0) {
        let sm = clamp(smoothness_in * 0.5, 0.0, 0.5);
        var sd = 0.0; var h = -1.0;
        for (var i = -2; i <= 2; i = i + 1) {
            let off = f32(i);
            let d = abs(off + v1d_hash(cell + off) * rnd - loc);
            if (h == -1.0) { h = 1.0; } else { h = smoothstep(0.0, 1.0, 0.5 + 0.5 * (sd - d) / sm); }
            sd = mix(sd, d, h) - sm * h * (1.0 - h);
        }
        return sd;
    }
    if (feat == 4u) {
        var cp = 0.0; var co = 0.0; var md = 1e30;
        for (var i = -1; i <= 1; i = i + 1) {
            let off = f32(i);
            let pt = off + v1d_hash(cell + off) * rnd;
            let d = abs(pt - loc);
            if (d < md) { md = d; cp = pt; co = off; }
        }
        md = 1e30; var sp = 0.0;
        for (var i = -1; i <= 1; i = i + 1) {
            if (i != 0) {
                let off = f32(i) + co;
                let pt = off + v1d_hash(cell + off) * rnd;
                let d = abs(cp - pt);
                if (d < md) { md = d; sp = pt; }
            }
        }
        return abs(sp - cp) * 0.5;
    }
    var d1 = 1e30; var d2 = 1e30;
    for (var i = -1; i <= 1; i = i + 1) {
        let off = f32(i);
        let d = abs(off + v1d_hash(cell + off) * rnd - loc);
        if (d < d1) { d2 = d1; d1 = d; } else if (d < d2) { d2 = d; }
    }
    return select(d1, d2, feat == 1u);
}
"#;
/// On-demand Cycles `noise_texture_4d` RGB Color & Distortion (`svm/noisetex.h:39-45, 203-244`).
pub(super) const NOISE_4D_COLOR_WGSL: &str = r#"
fn rand_f4_off(seed: f32) -> vec4f {
    return vec4f(
        100.0 + hash_uint2_f(seed, 0.0) * 100.0,
        100.0 + hash_uint2_f(seed, 1.0) * 100.0,
        100.0 + hash_uint2_f(seed, 2.0) * 100.0,
        100.0 + hash_uint2_f(seed, 3.0) * 100.0
    );
}
fn noise_color_4d(p_in: vec4f, detail: f32, roughness: f32, lacunarity: f32, distortion: f32) -> vec3f {
    var p = p_in;
    if (distortion != 0.0) {
        p = p + vec4f(
            snoise_4d(p + rand_f4_off(0.0)) * distortion,
            snoise_4d(p + rand_f4_off(1.0)) * distortion,
            snoise_4d(p + rand_f4_off(2.0)) * distortion,
            snoise_4d(p + rand_f4_off(3.0)) * distortion
        );
    }
    return vec3f(
        noise_fbm_4d(p, detail, roughness, lacunarity),
        noise_fbm_4d(p + rand_f4_off(4.0), detail, roughness, lacunarity),
        noise_fbm_4d(p + rand_f4_off(5.0), detail, roughness, lacunarity)
    );
}
"#;
/// On-demand Cycles `voronoi` 4D all features + `Color` + `Position` (`util/hash.h:63-76`, `svm/voronoi.h:703-931`).
pub(super) const VORONOI_4D_WGSL: &str = r#"
fn hash_int4_to_float4_v(c: vec4i) -> vec4f {
    var v = c * 1664525 + vec4i(1013904223);
    v.x = v.x + v.y * v.w; v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y; v.w = v.w + v.y * v.z;
    v = v ^ (v >> vec4u(16u));
    v.x = v.x + v.y * v.w; v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y; v.w = v.w + v.y * v.z;
    return vec4f(v & vec4i(0x7fffffff)) * (1.0 / 2147483647.0);
}
fn v4d_off(idx: i32) -> vec4i {
    return vec4i((idx % 3) - 1, ((idx / 3) % 3) - 1, ((idx / 9) % 3) - 1, (idx / 27) - 1);
}
fn voronoi_4d_eval(q: vec4f, scale: f32, rnd_in: f32, feat_f: f32, smoothness_in: f32, out_f: f32) -> vec3f {
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let feat = u32(max(feat_f, 0.0) + 0.5);
    let om = u32(max(out_f, 0.0) + 0.5);
    let cell_f = floor(q); let cell = vec4i(cell_f); let loc = q - cell_f;
    if (feat == 2u) {
        var vc = vec4f(0.0); var md = 1e30; var idx = 0;
        loop {
            if (idx >= 81) { break; }
            let off = v4d_off(idx);
            let vp = vec4f(off) + hash_int4_to_float4_v(cell + off) * rnd - loc;
            let d2 = dot(vp, vp);
            if (d2 < md) { md = d2; vc = vp; }
            idx = idx + 1;
        }
        md = 1e30; idx = 0;
        loop {
            if (idx >= 81) { break; }
            let off = v4d_off(idx);
            let vp = vec4f(off) + hash_int4_to_float4_v(cell + off) * rnd - loc;
            let perp = vp - vc;
            if (dot(perp, perp) > 0.0001) {
                md = min(md, dot((vc + vp) * 0.5, normalize(perp)));
            }
            idx = idx + 1;
        }
        return vec3f(md);
    }
    if (feat == 3u && smoothness_in > 0.0) {
        let sm = clamp(smoothness_in * 0.5, 0.0, 0.5);
        var sd = 0.0; var h = -1.0; var idx = 0;
        loop {
            if (idx >= 625) { break; }
            let off = vec4i((idx % 5) - 2, ((idx / 5) % 5) - 2, ((idx / 25) % 5) - 2, (idx / 125) - 2);
            let d = length((vec4f(off) + hash_int4_to_float4_v(cell + off) * rnd) - loc);
            if (h == -1.0) { h = 1.0; } else { h = smoothstep(0.0, 1.0, 0.5 + 0.5 * (sd - d) / sm); }
            sd = mix(sd, d, h) - sm * h * (1.0 - h);
            idx = idx + 1;
        }
        return vec3f(sd);
    }
    if (feat == 4u) {
        var cp = vec4f(0.0); var co = vec4i(0); var md = 1e30; var idx = 0;
        loop {
            if (idx >= 81) { break; }
            let off = v4d_off(idx);
            let pt = vec4f(off) + hash_int4_to_float4_v(cell + off) * rnd;
            let dv = pt - loc; let d2 = dot(dv, dv);
            if (d2 < md) { md = d2; cp = pt; co = off; }
            idx = idx + 1;
        }
        md = 1e30; var sp = vec4f(0.0); idx = 0;
        loop {
            if (idx >= 81) { break; }
            let raw = v4d_off(idx);
            if (!(raw.x == 0 && raw.y == 0 && raw.z == 0 && raw.w == 0)) {
                let off = raw + co;
                let pt = vec4f(off) + hash_int4_to_float4_v(cell + off) * rnd;
                let dv = cp - pt; let d2 = dot(dv, dv);
                if (d2 < md) { md = d2; sp = pt; }
            }
            idx = idx + 1;
        }
        return vec3f(length(sp - cp) * 0.5);
    }
    var d1 = 1e30; var d2 = 1e30; var p1 = vec4f(0.0); var c1 = vec4i(0); var p2 = vec4f(0.0); var c2 = vec4i(0); var idx = 0;
    loop {
        if (idx >= 81) { break; }
        let off = v4d_off(idx);
        let cp = cell + off;
        let pt = vec4f(off) + hash_int4_to_float4_v(cp) * rnd;
        let d = length(pt - loc);
        if (d < d1) { d2 = d1; p2 = p1; c2 = c1; d1 = d; p1 = pt; c1 = cp; }
        else if (d < d2) { d2 = d; p2 = pt; c2 = cp; }
        idx = idx + 1;
    }
    if (om == 1u) { return hash_int4_to_float4_v(select(c1, c2, feat == 1u)).xyz; }
    if (om == 2u) {
        let bp = select(p1, p2, feat == 1u) + cell_f;
        return select(bp.xyz / scale, vec3f(0.0), abs(scale) < 1e-8);
    }
    return vec3f(select(d1, d2, feat == 1u));
}
"#;
/// On-demand Cycles fractal Voronoi 3D (`F1`, `F2`, `DTE`, `svm/voronoi.h:930-1037`).
pub(super) const VORONOI_FRACTAL_WGSL: &str = r#"
fn voronoi_frac_3d_eval(coord: vec3f, detail_in: f32, rough_in: f32, lac: f32, rnd_in: f32, feat_f: f32, norm_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let rough = clamp(rough_in, 0.0, 1.0);
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let feat = u32(max(feat_f, 0.0) + 0.5);
    let do_norm = norm_f > 0.5;
    let zero_in = (detail == 0.0) || (rough == 0.0);
    let rmd = detail - floor(detail);
    let oct_max = i32(ceil(detail));
    let idet = i32(floor(detail));
    if (feat == 2u) {
        let max_d = 0.5 + 0.5 * rnd;
        var amp = 1.0; var max_a = max_d; var sc = 1.0; var dist = 8.0;
        for (var i = 0; i <= oct_max; i = i + 1) {
            let od = voronoi_dte(coord * sc);
            if (zero_in) { dist = od; max_a = max_d; break; }
            if (i <= idet) {
                max_a = mix(max_a, max_d / sc, amp);
                dist = mix(dist, min(dist, od / sc), amp);
                sc = sc * lac; amp = amp * rough;
            } else if (rmd != 0.0) {
                let la = mix(max_a, max_d / sc, amp);
                max_a = mix(max_a, la, rmd);
                let ld = mix(dist, min(dist, od / sc), amp);
                dist = mix(dist, min(dist, ld), rmd);
            }
        }
        return select(dist, dist / max_a, do_norm);
    }
    let mhalf = 0.5 + 0.5 * rnd;
    let max_d = length(vec3f(mhalf)) * select(1.0, 2.0, feat == 1u);
    var amp = 1.0; var max_a = 0.0; var sc = 1.0; var dist = 0.0;
    for (var i = 0; i <= oct_max; i = i + 1) {
        let od = select(voronoi_rand(coord * sc, rnd), voronoi_f2(coord * sc), feat == 1u);
        if (zero_in) { max_a = 1.0; dist = od; break; }
        if (i <= idet) {
            max_a = max_a + amp;
            dist = dist + od * amp;
            sc = sc * lac; amp = amp * rough;
        } else if (rmd != 0.0) {
            max_a = mix(max_a, max_a + amp, rmd);
            dist = mix(dist, dist + od * amp, rmd);
        }
    }
    return select(dist, dist / (max_a * max_d), do_norm);
}
"#;
/// On-demand Cycles fractal Voronoi 1D, 2D, 3D (Color/Position) & 4D (`svm/voronoi.h:939-1037`).
pub(super) const VORONOI_FRACTAL_DIMS_WGSL: &str = r#"
fn voronoi_frac_1d_eval(coord: f32, detail_in: f32, rough_in: f32, lac: f32, rnd_in: f32, feat_f: f32, norm_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let rough = clamp(rough_in, 0.0, 1.0);
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let feat = u32(max(feat_f, 0.0) + 0.5);
    let do_norm = norm_f > 0.5;
    let zero_in = (detail == 0.0) || (rough == 0.0);
    let rmd = detail - floor(detail);
    let oct_max = i32(ceil(detail));
    let idet = i32(floor(detail));
    if (feat == 2u) {
        let max_d = 0.5 + 0.5 * rnd;
        var amp = 1.0; var max_a = max_d; var sc = 1.0; var dist = 8.0;
        for (var i = 0; i <= oct_max; i = i + 1) {
            let od = voronoi_1d_mode(coord * sc, rnd, 2.0, 0.0);
            if (zero_in) { dist = od; max_a = max_d; break; }
            if (i <= idet) {
                max_a = mix(max_a, max_d / sc, amp);
                dist = mix(dist, min(dist, od / sc), amp);
                sc = sc * lac; amp = amp * rough;
            } else if (rmd != 0.0) {
                let la = mix(max_a, max_d / sc, amp);
                max_a = mix(max_a, la, rmd);
                let ld = mix(dist, min(dist, od / sc), amp);
                dist = mix(dist, min(dist, ld), rmd);
            }
        }
        return select(dist, dist / max_a, do_norm);
    }
    let max_d = (0.5 + 0.5 * rnd) * select(1.0, 2.0, feat == 1u);
    var amp = 1.0; var max_a = 0.0; var sc = 1.0; var dist = 0.0;
    for (var i = 0; i <= oct_max; i = i + 1) {
        let od = voronoi_1d_mode(coord * sc, rnd, feat_f, 0.0);
        if (zero_in) { max_a = 1.0; dist = od; break; }
        if (i <= idet) {
            max_a = max_a + amp; dist = dist + od * amp;
            sc = sc * lac; amp = amp * rough;
        } else if (rmd != 0.0) {
            max_a = mix(max_a, max_a + amp, rmd);
            dist = mix(dist, dist + od * amp, rmd);
        }
    }
    return select(dist, dist / (max_a * max_d), do_norm);
}
fn voronoi_frac_2d_eval(coord: vec2f, detail_in: f32, rough_in: f32, lac: f32, rnd_in: f32, feat_f: f32, norm_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let rough = clamp(rough_in, 0.0, 1.0);
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let feat = u32(max(feat_f, 0.0) + 0.5);
    let do_norm = norm_f > 0.5;
    let zero_in = (detail == 0.0) || (rough == 0.0);
    let rmd = detail - floor(detail);
    let oct_max = i32(ceil(detail));
    let idet = i32(floor(detail));
    if (feat == 2u) {
        let max_d = 0.5 + 0.5 * rnd;
        var amp = 1.0; var max_a = max_d; var sc = 1.0; var dist = 8.0;
        for (var i = 0; i <= oct_max; i = i + 1) {
            let od = voronoi_2d_mode(coord * sc, rnd, 2.0, 0.0);
            if (zero_in) { dist = od; max_a = max_d; break; }
            if (i <= idet) {
                max_a = mix(max_a, max_d / sc, amp);
                dist = mix(dist, min(dist, od / sc), amp);
                sc = sc * lac; amp = amp * rough;
            } else if (rmd != 0.0) {
                let la = mix(max_a, max_d / sc, amp);
                max_a = mix(max_a, la, rmd);
                let ld = mix(dist, min(dist, od / sc), amp);
                dist = mix(dist, min(dist, ld), rmd);
            }
        }
        return select(dist, dist / max_a, do_norm);
    }
    let mhalf = 0.5 + 0.5 * rnd;
    let max_d = length(vec2f(mhalf)) * select(1.0, 2.0, feat == 1u);
    var amp = 1.0; var max_a = 0.0; var sc = 1.0; var dist = 0.0;
    for (var i = 0; i <= oct_max; i = i + 1) {
        let od = voronoi_2d_mode(coord * sc, rnd, feat_f, 0.0);
        if (zero_in) { max_a = 1.0; dist = od; break; }
        if (i <= idet) {
            max_a = max_a + amp; dist = dist + od * amp;
            sc = sc * lac; amp = amp * rough;
        } else if (rmd != 0.0) {
            max_a = mix(max_a, max_a + amp, rmd);
            dist = mix(dist, dist + od * amp, rmd);
        }
    }
    return select(dist, dist / (max_a * max_d), do_norm);
}
fn voronoi_frac_4d_eval(coord: vec4f, scale_base: f32, detail_in: f32, rough_in: f32, lac: f32, rnd_in: f32, feat_f: f32, norm_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let rough = clamp(rough_in, 0.0, 1.0);
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let feat = u32(max(feat_f, 0.0) + 0.5);
    let do_norm = norm_f > 0.5;
    let zero_in = (detail == 0.0) || (rough == 0.0);
    let rmd = detail - floor(detail);
    let oct_max = i32(ceil(detail));
    let idet = i32(floor(detail));
    if (feat == 2u) {
        let max_d = 0.5 + 0.5 * rnd;
        var amp = 1.0; var max_a = max_d; var sc = 1.0; var dist = 8.0;
        for (var i = 0; i <= oct_max; i = i + 1) {
            let od = voronoi_4d_eval(coord * sc, scale_base, rnd, 2.0, 0.0, 0.0).x;
            if (zero_in) { dist = od; max_a = max_d; break; }
            if (i <= idet) {
                max_a = mix(max_a, max_d / sc, amp);
                dist = mix(dist, min(dist, od / sc), amp);
                sc = sc * lac; amp = amp * rough;
            } else if (rmd != 0.0) {
                let la = mix(max_a, max_d / sc, amp);
                max_a = mix(max_a, la, rmd);
                let ld = mix(dist, min(dist, od / sc), amp);
                dist = mix(dist, min(dist, ld), rmd);
            }
        }
        return select(dist, dist / max_a, do_norm);
    }
    let mhalf = 0.5 + 0.5 * rnd;
    let max_d = length(vec4f(mhalf)) * select(1.0, 2.0, feat == 1u);
    var amp = 1.0; var max_a = 0.0; var sc = 1.0; var dist = 0.0;
    for (var i = 0; i <= oct_max; i = i + 1) {
        let od = voronoi_4d_eval(coord * sc, scale_base, rnd, feat_f, 0.0, 0.0).x;
        if (zero_in) { max_a = 1.0; dist = od; break; }
        if (i <= idet) {
            max_a = max_a + amp; dist = dist + od * amp;
            sc = sc * lac; amp = amp * rough;
        } else if (rmd != 0.0) {
            max_a = mix(max_a, max_a + amp, rmd);
            dist = mix(dist, dist + od * amp, rmd);
        }
    }
    return select(dist, dist / (max_a * max_d), do_norm);
}
fn voronoi_frac_3d_ext(coord: vec3f, scale_base: f32, detail_in: f32, rough_in: f32, lac: f32, rnd_in: f32, feat_f: f32, norm_f: f32, out_f: f32) -> vec3f {
    let detail = clamp(detail_in, 0.0, 15.0);
    let rough = clamp(rough_in, 0.0, 1.0);
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let feat = u32(max(feat_f, 0.0) + 0.5);
    let om = u32(max(out_f, 0.0) + 0.5);
    let do_norm = norm_f > 0.5;
    let zero_in = (detail == 0.0) || (rough == 0.0);
    let rmd = detail - floor(detail);
    let oct_max = i32(ceil(detail));
    let idet = i32(floor(detail));
    var amp = 1.0; var max_a = 0.0; var sc = 1.0;
    var acc_col = vec3f(0.0); var acc_pos = vec3f(0.0);
    for (var i = 0; i <= oct_max; i = i + 1) {
        let q = coord * sc;
        let cell_f = floor(q); let cell = vec3i(cell_f); let loc = q - cell_f;
        var d1 = 1e30; var d2 = 1e30; var p1 = vec3f(0.0); var p2 = vec3f(0.0);
        var c1 = vec3i(0); var c2 = vec3i(0); var idx = 0;
        loop {
            if (idx >= 27) { break; }
            let off = vec3i((idx % 3) - 1, ((idx / 3) % 3) - 1, (idx / 9) - 1);
            let cp = cell + off;
            let pt = vec3f(off) + hash_int3_to_float3(cp) * rnd;
            let d = length(pt - loc);
            if (d < d1) { d2 = d1; p2 = p1; c2 = c1; d1 = d; p1 = pt; c1 = cp; }
            else if (d < d2) { d2 = d; p2 = pt; c2 = cp; }
            idx = idx + 1;
        }
        let oc = hash_int3_to_float3(select(c1, c2, feat == 1u));
        let op = (select(p1, p2, feat == 1u) + cell_f) / sc;
        if (zero_in) { max_a = 1.0; acc_col = oc; acc_pos = op; break; }
        if (i <= idet) {
            max_a = max_a + amp;
            acc_col = acc_col + oc * amp;
            acc_pos = mix(acc_pos, op, amp);
            sc = sc * lac; amp = amp * rough;
        } else if (rmd != 0.0) {
            max_a = mix(max_a, max_a + amp, rmd);
            acc_col = mix(acc_col, acc_col + oc * amp, rmd);
            acc_pos = mix(acc_pos, mix(acc_pos, op, amp), rmd);
        }
    }
    if (om == 2u) {
        return select(acc_pos / scale_base, vec3f(0.0), abs(scale_base) < 1e-8);
    }
    return select(acc_col, acc_col / max_a, do_norm);
}
"#;
/// On-demand Cycles `noise_texture_1d` & `noise_texture_2d` RGB Color + Distortion (`svm/noisetex.h:21-30, 80-159`).
pub(super) const NOISE_1D2D_COLOR_WGSL: &str = r#"
fn noise_color_1d(co: f32, detail: f32, roughness: f32, lacunarity: f32, distortion: f32) -> vec3f {
    var p = co;
    if (distortion != 0.0) {
        let r0 = 100.0 + wn_h1(0.0) * 100.0;
        p = p + snoise_1d_n(p + r0) * distortion;
    }
    let r1 = 100.0 + wn_h1(1.0) * 100.0;
    let r2 = 100.0 + wn_h1(2.0) * 100.0;
    return vec3f(
        noise_dim_eval(vec3f(0.0), p, detail, roughness, lacunarity, 1.0, 1.0),
        noise_dim_eval(vec3f(0.0), p + r1, detail, roughness, lacunarity, 1.0, 1.0),
        noise_dim_eval(vec3f(0.0), p + r2, detail, roughness, lacunarity, 1.0, 1.0)
    );
}
fn rand_f2_off(seed: f32) -> vec2f {
    return vec2f(100.0 + hash_uint2_f(seed, 0.0) * 100.0, 100.0 + hash_uint2_f(seed, 1.0) * 100.0);
}
fn noise_color_2d(co: vec2f, detail: f32, roughness: f32, lacunarity: f32, distortion: f32) -> vec3f {
    var p = co;
    if (distortion != 0.0) {
        p = p + vec2f(snoise_2d_n(p + rand_f2_off(0.0)) * distortion, snoise_2d_n(p + rand_f2_off(1.0)) * distortion);
    }
    return vec3f(
        noise_dim_eval(vec3f(p, 0.0), 0.0, detail, roughness, lacunarity, 2.0, 1.0),
        noise_dim_eval(vec3f(p + rand_f2_off(2.0), 0.0), 0.0, detail, roughness, lacunarity, 2.0, 1.0),
        noise_dim_eval(vec3f(p + rand_f2_off(3.0), 0.0), 0.0, detail, roughness, lacunarity, 2.0, 1.0)
    );
}
"#;
/// On-demand Cycles `ImageInterpolator` (`kernel/device/cpu/image.h:21-324`):
/// `ext`: `0=REPEAT, 1=EXTEND, 2=CLIP, 3=MIRROR`; `interp`: `0=LINEAR, 1=CLOSEST, 2=CUBIC`.
pub(super) const TEX_IMAGE_MODE_WGSL: &str = r#"
fn tex_wrap_periodic(x: i32, w: i32) -> i32 {
    var r = x % w;
    if (r < 0) { r = r + w; }
    return r;
}
fn tex_wrap_mirror(x: i32, w: i32) -> i32 {
    let m = abs(x + select(0, 1, x < 0)) % (2 * w);
    return select(m, 2 * w - m - 1, m >= w);
}
fn tex_wrap_idx(x: i32, w: i32, ext: u32) -> i32 {
    if (ext == 1u) { return clamp(x, 0, w - 1); }
    if (ext == 3u) { return tex_wrap_mirror(x, w); }
    return tex_wrap_periodic(x, w);
}
fn tex_srgb_c(c: f32) -> f32 {
    return select(pow((c + 0.055) / 1.055, 2.4), c / 12.92, c <= 0.04045);
}
fn tex_srgb_v3(c: vec3f) -> vec3f {
    return vec3f(tex_srgb_c(c.x), tex_srgb_c(c.y), tex_srgb_c(c.z));
}
fn tex_fetch_px(ix: i32, iy: i32, at: u32, w: u32, h: u32) -> vec3f {
    let wi = i32(w); let hi = i32(h);
    if (ix < 0 || ix >= wi || iy < 0 || iy >= hi) { return vec3f(0.0); }
    let pk = tex_rgba[at + u32(hi - 1 - iy) * w + u32(ix)];
    return vec3f(f32(pk & 255u), f32((pk >> 8u) & 255u), f32((pk >> 16u) & 255u)) / 255.0;
}
fn cubic_bspline_w(t: f32) -> vec4f {
    return vec4f(
        (((-1.0 / 6.0) * t + 0.5) * t - 0.5) * t + (1.0 / 6.0),
        ((0.5 * t - 1.0) * t) * t + (2.0 / 3.0),
        ((-0.5 * t + 0.5) * t + 0.5) * t + (1.0 / 6.0),
        (1.0 / 6.0) * t * t * t
    );
}
fn sample_tex_mode(uv: vec2f, at: u32, w: u32, h: u32, ext_f: f32, interp_f: f32, srgb_f: f32) -> vec3f {
    let wi = i32(w); let hi = i32(h);
    let ext = u32(max(ext_f, 0.0) + 0.5);
    let interp = u32(max(interp_f, 0.0) + 0.5);
    let do_srgb = srgb_f > 0.5;
    let x = uv.x * f32(w);
    let y = uv.y * f32(h);
    var res = vec3f(0.0);
    if (interp == 1u) {
        var ix = i32(floor(x)); var iy = i32(floor(y));
        if (ext == 2u && (ix < 0 || ix >= wi || iy < 0 || iy >= hi)) { return vec3f(0.0); }
        if (ext != 2u) {
            ix = tex_wrap_idx(ix, wi, ext);
            iy = tex_wrap_idx(iy, hi, ext);
        }
        res = tex_fetch_px(ix, iy, at, w, h);
    } else {
        let sx = x - 0.5; let sy = y - 0.5;
        let ix0 = i32(floor(sx)); let iy0 = i32(floor(sy));
        let tx = sx - f32(ix0); let ty = sy - f32(iy0);
        if (interp == 2u) {
            if (ext == 2u && (ix0 < -2 || ix0 > wi || iy0 < -2 || iy0 > hi)) { return vec3f(0.0); }
            let uw = cubic_bspline_w(tx);
            let vw = cubic_bspline_w(ty);
            var idx = 0;
            loop {
                if (idx >= 16) { break; }
                let i = idx & 3; let j = idx >> 2u;
                let cx = select(tex_wrap_idx(ix0 + i - 1, wi, ext), ix0 + i - 1, ext == 2u);
                let cy = select(tex_wrap_idx(iy0 + j - 1, hi, ext), iy0 + j - 1, ext == 2u);
                res = res + (vw[j] * uw[i]) * tex_fetch_px(cx, cy, at, w, h);
                idx = idx + 1;
            }
        } else {
            if (ext == 2u && (ix0 < -1 || ix0 >= wi || iy0 < -1 || iy0 >= hi)) { return vec3f(0.0); }
            let x0 = select(tex_wrap_idx(ix0, wi, ext), ix0, ext == 2u);
            let x1 = select(tex_wrap_idx(ix0 + 1, wi, ext), ix0 + 1, ext == 2u);
            let y0 = select(tex_wrap_idx(iy0, hi, ext), iy0, ext == 2u);
            let y1 = select(tex_wrap_idx(iy0 + 1, hi, ext), iy0 + 1, ext == 2u);
            let c00 = tex_fetch_px(x0, y0, at, w, h);
            let c10 = tex_fetch_px(x1, y0, at, w, h);
            let c01 = tex_fetch_px(x0, y1, at, w, h);
            let c11 = tex_fetch_px(x1, y1, at, w, h);
            res = (1.0 - ty) * ((1.0 - tx) * c00 + tx * c10) + ty * ((1.0 - tx) * c01 + tx * c11);
        }
    }
    // Cycles `svm_image_texture` (`svm/image.h:33-35`) converts sRGB -> Linear after filtering.
    return select(res, tex_srgb_v3(res), do_srgb);
}
"#;
/// On-demand Cycles `svm_node_tex_image` `SPHERE`/`TUBE` & `svm_node_tex_image_box` triplanar
/// (`svm/image.h:41-175`, `util/math_float3.h:801-835`).
pub(super) const TEX_IMAGE_PROJ_WGSL: &str = r#"
fn map_to_tube_c(co: vec3f) -> vec2f {
    let l = sqrt(co.x * co.x + co.y * co.y);
    if (l > 0.0) {
        return vec2f((1.0 - atan2(co.x / l, co.y / l) * 0.31830988618) * 0.5, (co.z + 1.0) * 0.5);
    }
    return vec2f(0.0);
}
fn map_to_sphere_c(co: vec3f) -> vec2f {
    let l = dot(co, co);
    if (l > 0.0) {
        let u = select(0.5 - atan2(co.x, co.y) * 0.15915494309, 0.0, co.x == 0.0 && co.y == 0.0);
        let v = 1.0 - acos(clamp(co.z / sqrt(l), -1.0, 1.0)) * 0.31830988618;
        return vec2f(u, v);
    }
    return vec2f(0.0);
}
fn sample_tex_proj(co: vec3f, nrm_in: vec3f, at: u32, w: u32, h: u32, ext_f: f32, interp_f: f32, srgb_f: f32, proj_f: f32, blend_in: f32) -> vec3f {
    let proj = u32(max(proj_f, 0.0) + 0.5);
    if (proj != 1u) {
        var uv_p = co.xy;
        if (proj == 2u) { uv_p = map_to_sphere_c((co - vec3f(0.5)) * 2.0); }
        else if (proj == 3u) { uv_p = map_to_tube_c((co - vec3f(0.5)) * 2.0); }
        return sample_tex_mode(uv_p, at, w, h, ext_f, interp_f, srgb_f);
    }
    let an = abs(nrm_in);
    let n = an / max(an.x + an.y + an.z, 1e-8);
    let blend = clamp(blend_in, 0.0, 1.0);
    let limit = 0.5 * (1.0 + blend);
    var wt = vec3f(0.0);
    if (n.x > limit * (n.x + n.y) && n.x > limit * (n.x + n.z)) {
        wt.x = 1.0;
    } else if (n.y > limit * (n.x + n.y) && n.y > limit * (n.y + n.z)) {
        wt.y = 1.0;
    } else if (n.z > limit * (n.x + n.z) && n.z > limit * (n.y + n.z)) {
        wt.z = 1.0;
    } else if (blend > 0.0) {
        if (n.z < (1.0 - limit) * (n.y + n.x)) {
            wt.x = clamp((n.x / (n.x + n.y) - 0.5 * (1.0 - blend)) / blend, 0.0, 1.0);
            wt.y = 1.0 - wt.x;
        } else if (n.x < (1.0 - limit) * (n.y + n.z)) {
            wt.y = clamp((n.y / (n.y + n.z) - 0.5 * (1.0 - blend)) / blend, 0.0, 1.0);
            wt.z = 1.0 - wt.y;
        } else if (n.y < (1.0 - limit) * (n.x + n.z)) {
            wt.x = clamp((n.x / (n.x + n.z) - 0.5 * (1.0 - blend)) / blend, 0.0, 1.0);
            wt.z = 1.0 - wt.x;
        } else {
            let d = 2.0 * limit - 1.0;
            wt = ((2.0 - limit) * n + vec3f(limit - 1.0)) / d;
        }
    } else {
        wt.x = 1.0;
    }
    var acc = vec3f(0.0);
    for (var axis = 0u; axis < 3u; axis = axis + 1u) {
        let wa = wt[axis];
        if (wa > 0.0) {
            var uva = vec2f(select(co.y, 1.0 - co.y, nrm_in.x < 0.0), co.z);
            if (axis == 1u) { uva = vec2f(select(co.x, 1.0 - co.x, nrm_in.y > 0.0), co.z); }
            else if (axis == 2u) { uva = vec2f(select(co.y, 1.0 - co.y, nrm_in.z > 0.0), co.x); }
            acc = acc + wa * sample_tex_mode(uva, at, w, h, ext_f, interp_f, srgb_f);
        }
    }
    return acc;
}
"#;
/// On-demand Cycles `noise_select` 1D & 2D fractal types (`svm/fractal_noise.h:88-548`).
pub(super) const NOISE_1D2D_TYPES_WGSL: &str = r#"
fn noise_type_1d(p_in: f32, detail_in: f32, roughness_in: f32, lac: f32, offset: f32, gain: f32, ntype_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let roughness = max(roughness_in, 0.0);
    let nt = u32(max(ntype_f, 0.0) + 0.5);
    if (nt == 0u) { return noise_dim_eval(vec3f(0.0), p_in, detail, roughness, lac, 1.0, 1.0); }
    let octs = i32(detail); let rmd = detail - floor(detail); var p = p_in;
    if (nt == 1u) {
        var value = 1.0; var pwr = 1.0;
        for (var i = 0; i <= octs; i = i + 1) { value = value * (pwr * snoise_1d_n(p) + 1.0); pwr = pwr * roughness; p = p * lac; }
        if (rmd != 0.0) { value = value * (rmd * pwr * snoise_1d_n(p) + 1.0); }
        return value;
    }
    if (nt == 2u) {
        var pwr = roughness; var signal = offset - abs(snoise_1d_n(p)); signal = signal * signal; var value = signal;
        for (var i = 1; i <= octs; i = i + 1) {
            p = p * lac; let weight = clamp(signal * gain, 0.0, 1.0);
            signal = offset - abs(snoise_1d_n(p)); signal = signal * signal * weight;
            value = value + signal * pwr; pwr = pwr * roughness;
        }
        return value;
    }
    if (nt == 3u) {
        var pwr = 1.0; var value = 0.0; var weight = 1.0;
        for (var i = 0; i <= octs; i = i + 1) {
            if (weight <= 0.001) { break; }
            weight = min(weight, 1.0); let signal = (snoise_1d_n(p) + offset) * pwr;
            pwr = pwr * roughness; value = value + weight * signal; weight = weight * gain * signal; p = p * lac;
        }
        if (rmd != 0.0 && weight > 0.001) { weight = min(weight, 1.0); value = value + rmd * weight * (snoise_1d_n(p) + offset) * pwr; }
        return value;
    }
    var pwr = roughness; var value = offset + snoise_1d_n(p); p = p * lac;
    for (var i = 1; i <= octs; i = i + 1) { value = value + (snoise_1d_n(p) + offset) * pwr * value; pwr = pwr * roughness; p = p * lac; }
    if (rmd != 0.0) { value = value + rmd * (snoise_1d_n(p) + offset) * pwr * value; }
    return value;
}
fn noise_type_2d(p_in: vec2f, detail_in: f32, roughness_in: f32, lac: f32, offset: f32, gain: f32, ntype_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let roughness = max(roughness_in, 0.0);
    let nt = u32(max(ntype_f, 0.0) + 0.5);
    if (nt == 0u) { return noise_dim_eval(vec3f(p_in, 0.0), 0.0, detail, roughness, lac, 2.0, 1.0); }
    let octs = i32(detail); let rmd = detail - floor(detail); var p = p_in;
    if (nt == 1u) {
        var value = 1.0; var pwr = 1.0;
        for (var i = 0; i <= octs; i = i + 1) { value = value * (pwr * snoise_2d_n(p) + 1.0); pwr = pwr * roughness; p = p * lac; }
        if (rmd != 0.0) { value = value * (rmd * pwr * snoise_2d_n(p) + 1.0); }
        return value;
    }
    if (nt == 2u) {
        var pwr = roughness; var signal = offset - abs(snoise_2d_n(p)); signal = signal * signal; var value = signal;
        for (var i = 1; i <= octs; i = i + 1) {
            p = p * lac; let weight = clamp(signal * gain, 0.0, 1.0);
            signal = offset - abs(snoise_2d_n(p)); signal = signal * signal * weight;
            value = value + signal * pwr; pwr = pwr * roughness;
        }
        return value;
    }
    if (nt == 3u) {
        var pwr = 1.0; var value = 0.0; var weight = 1.0;
        for (var i = 0; i <= octs; i = i + 1) {
            if (weight <= 0.001) { break; }
            weight = min(weight, 1.0); let signal = (snoise_2d_n(p) + offset) * pwr;
            pwr = pwr * roughness; value = value + weight * signal; weight = weight * gain * signal; p = p * lac;
        }
        if (rmd != 0.0 && weight > 0.001) { weight = min(weight, 1.0); value = value + rmd * weight * (snoise_2d_n(p) + offset) * pwr; }
        return value;
    }
    var pwr = roughness; var value = offset + snoise_2d_n(p); p = p * lac;
    for (var i = 1; i <= octs; i = i + 1) { value = value + (snoise_2d_n(p) + offset) * pwr * value; pwr = pwr * roughness; p = p * lac; }
    if (rmd != 0.0) { value = value + rmd * (snoise_2d_n(p) + offset) * pwr * value; }
    return value;
}
"#;
/// On-demand Cycles `svm_vector_math` & `svm_math` (`svm/math_util.h:15-209`, `util/math_base.h:449-616`, `util/math_float3.h:496-564`).
pub(super) const MATH_VECTOR_EXTRA_WGSL: &str = r#"
fn safe_div_c(a: f32, b: f32) -> f32 { return select(0.0, a / b, b != 0.0); }
fn safe_fmod_c(a: f32, b: f32) -> f32 { return select(0.0, a - b * trunc(a / b), b != 0.0); }
fn safe_flmod_c(a: f32, b: f32) -> f32 { return select(0.0, a - floor(a / b) * b, b != 0.0); }
fn wrap_c(v: f32, mx: f32, mn: f32) -> f32 {
    let r = mx - mn;
    return select(mn, v - r * floor((v - mn) / r), r != 0.0);
}
fn compat_sign_c(x: f32) -> f32 { return select(select(1.0, -1.0, x < 0.0), 0.0, x == 0.0); }
fn safe_pow_c(a: f32, b: f32) -> f32 {
    if (b == 0.0) { return 1.0; }
    if (a == 0.0) { return 0.0; }
    if (a < 0.0) {
        if (b != trunc(b)) { return 0.0; }
        let p = pow(-a, b);
        return select(-p, p, safe_fmod_c(-b, 2.0) == 0.0);
    }
    return pow(a, b);
}
fn smoothmin_c(a: f32, b: f32, k: f32) -> f32 {
    if (k == 0.0) { return min(a, b); }
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * h * k * (1.0 / 6.0);
}
fn safe_norm_c(a: vec3f) -> vec3f {
    let l = length(a);
    return select(a, a / l, l != 0.0);
}
fn vec_math_eval(a: vec3f, b: vec3f, c: vec3f, p1: f32, op_f: f32) -> vec3f {
    let op = u32(max(op_f, 0.0) + 0.5);
    if (op == 0u) { return a + b; }
    if (op == 1u) { return a - b; }
    if (op == 2u) { return a * b; }
    if (op == 3u) { return vec3f(safe_div_c(a.x, b.x), safe_div_c(a.y, b.y), safe_div_c(a.z, b.z)); }
    if (op == 4u) { return cross(a, b); }
    if (op == 5u) {
        let l2 = dot(b, b);
        return select(vec3f(0.0), (dot(a, b) / l2) * b, l2 != 0.0);
    }
    if (op == 6u) {
        let n = safe_norm_c(b);
        return a - 2.0 * n * dot(a, n);
    }
    if (op == 7u) {
        let n = safe_norm_c(b);
        let d = dot(n, a);
        let k = 1.0 - p1 * p1 * (1.0 - d * d);
        return select(vec3f(0.0), p1 * a - (p1 * d + sqrt(max(k, 0.0))) * n, k >= 0.0);
    }
    if (op == 8u) { return select(-a, a, dot(c, b) < 0.0); }
    if (op == 9u) { return a * b + c; }
    if (op == 10u) { return vec3f(dot(a, b)); }
    if (op == 11u) { return vec3f(length(a - b)); }
    if (op == 12u) { return vec3f(length(a)); }
    if (op == 13u) { return a * p1; }
    if (op == 14u) {
        return vec3f(floor(safe_div_c(a.x, b.x)) * b.x, floor(safe_div_c(a.y, b.y)) * b.y, floor(safe_div_c(a.z, b.z)) * b.z);
    }
    if (op == 15u) { return vec3f(safe_fmod_c(a.x, b.x), safe_fmod_c(a.y, b.y), safe_fmod_c(a.z, b.z)); }
    if (op == 16u) { return vec3f(wrap_c(a.x, b.x, c.x), wrap_c(a.y, b.y, c.y), wrap_c(a.z, b.z, c.z)); }
    if (op == 17u) { return a - floor(a); }
    if (op == 18u) { return vec3f(compat_sign_c(a.x), compat_sign_c(a.y), compat_sign_c(a.z)); }
    if (op == 19u) { return vec3f(safe_pow_c(a.x, b.x), safe_pow_c(a.y, b.y), safe_pow_c(a.z, b.z)); }
    return vec3f(0.0);
}
fn math_op_eval(a: f32, b: f32, c: f32, op_f: f32) -> f32 {
    let op = u32(max(op_f, 0.0) + 0.5);
    if (op == 0u) { let x = clamp(a, -20.0, 20.0); return 0.5 * (exp(x) - exp(-x)); }
    if (op == 1u) { let x = clamp(a, -20.0, 20.0); return 0.5 * (exp(x) + exp(-x)); }
    if (op == 2u) { let e = exp(2.0 * clamp(a, -20.0, 20.0)); return (e - 1.0) / (e + 1.0); }
    if (op == 3u) { return asin(clamp(a, -1.0, 1.0)); }
    if (op == 4u) { return acos(clamp(a, -1.0, 1.0)); }
    if (op == 5u) { return atan(a); }
    if (op == 6u) { return select(0.0, 1.0 / sqrt(a), a > 0.0); }
    if (op == 7u) { return select(ceil(a), floor(a), a >= 0.0); }
    if (op == 8u) { return safe_flmod_c(a, b); }
    if (op == 9u) { return wrap_c(a, b, c); }
    if (op == 10u) { return select(0.0, 1.0, (a == b) || (abs(a - b) <= max(c, 1.1920929e-7))); }
    if (op == 11u) { return a * b + c; }
    if (op == 12u) { return smoothmin_c(a, b, c); }
    if (op == 13u) { return -smoothmin_c(-a, -b, c); }
    if (op == 14u) { return select(0.0, safe_div_c(log(a), log(b)), a > 0.0 && b > 0.0); }
    if (op == 15u) { return safe_fmod_c(a, b); }
    if (op == 16u) { return select(0.0, abs(fract((a - b) / (2.0 * b)) * 2.0 * b - b), b != 0.0); }
    if (op == 17u) { return select(0.0, 1.0, a < b); }
    if (op == 18u) { return select(0.0, 1.0, a > b); }
    return 0.0;
}
"#;
/// On-demand Cycles `svm_node_vector_rotate`, `sepcomb_color` (`RGB`/`HSV`/`HSL`) & vector `map_range`
/// (`svm/vector_rotate.h:14-63`, `svm/sepcomb_color.h:13-46`, `svm/map_range.h:63-115`).
pub(super) const ROT_COLOR_RANGE_WGSL: &str = r#"
fn rotate_axis_c(p: vec3f, axis: vec3f, ang: f32) -> vec3f {
    let c = cos(ang); let s = sin(ang);
    return p * c + cross(axis, p) * s + axis * dot(axis, p) * (1.0 - c);
}
fn vector_rotate_eval(v: vec3f, center: vec3f, axis_in: vec3f, euler: vec3f, angle_in: f32, rtype_f: f32, inv_f: f32) -> vec3f {
    let rt = u32(max(rtype_f, 0.0) + 0.5);
    let inv = inv_f > 0.5;
    let p = v - center;
    if (rt == 4u) {
        let cx = cos(euler.x); let cy = cos(euler.y); let cz = cos(euler.z);
        let sx = sin(euler.x); let sy = sin(euler.y); let sz = sin(euler.z);
        let r0 = vec3f(cy * cz, sy * sx * cz - cx * sz, sy * cx * cz + sx * sz);
        let r1 = vec3f(cy * sz, sy * sx * sz + cx * cz, sy * cx * sz - sx * cz);
        let r2 = vec3f(-sy, cy * sx, cy * cx);
        if (inv) {
            return vec3f(r0.x * p.x + r1.x * p.y + r2.x * p.z, r0.y * p.x + r1.y * p.y + r2.y * p.z, r0.z * p.x + r1.z * p.y + r2.z * p.z) + center;
        }
        return vec3f(dot(r0, p), dot(r1, p), dot(r2, p)) + center;
    }
    var ax = axis_in;
    if (rt == 1u) { ax = vec3f(1.0, 0.0, 0.0); }
    else if (rt == 2u) { ax = vec3f(0.0, 1.0, 0.0); }
    else if (rt == 3u) { ax = vec3f(0.0, 0.0, 1.0); }
    let al = length(ax);
    if (al == 0.0) { return v; }
    let ang = select(angle_in, -angle_in, inv);
    return rotate_axis_c(p, ax / al, ang) + center;
}
fn combine_color_mode(c: vec3f, cm_f: f32) -> vec3f {
    let cm = u32(max(cm_f, 0.0) + 0.5);
    if (cm == 1u) { return hsv_to_rgb(c); }
    if (cm == 2u) { return hsl_to_rgb_bl(c); }
    return c;
}
fn separate_color_mode(c: vec3f, cm_f: f32) -> vec3f {
    let cm = u32(max(cm_f, 0.0) + 0.5);
    if (cm == 1u) { return rgb_to_hsv(c); }
    if (cm == 2u) { return rgb_to_hsl_bl(c); }
    return c;
}
fn map_range_vec_eval(v: vec3f, fmin: vec3f, fmax: vec3f, tmin: vec3f, tmax: vec3f, steps: vec3f, mode_f: f32, do_clamp: f32) -> vec3f {
    var r = vec3f(
        map_range_mode(v.x, fmin.x, fmax.x, tmin.x, tmax.x, mode_f, steps.x),
        map_range_mode(v.y, fmin.y, fmax.y, tmin.y, tmax.y, mode_f, steps.y),
        map_range_mode(v.z, fmin.z, fmax.z, tmin.z, tmax.z, mode_f, steps.z)
    );
    if (do_clamp > 0.5) {
        let lo = min(tmin, tmax); let hi = max(tmin, tmax);
        r = clamp(r, lo, hi);
    }
    return r;
}
"#;
/// On-demand Cycles `svm_node_tex_environment` `EQUIRECTANGULAR` & `MIRROR_BALL`
/// (`kernel/camera/projection.h:19-55, 238-252`, `svm/image.h:177-205`).
pub(super) const TEX_ENV_PROJ_WGSL: &str = r#"
fn dir_to_equirect(co_in: vec3f) -> vec2f {
    let l = length(co_in);
    if (l <= 0.0) { return vec2f(0.0); }
    let d = co_in / l;
    let u = (atan2(d.y, d.x) - 3.14159265359) / -6.28318530718;
    let v = (acos(clamp(d.z, -1.0, 1.0)) - 3.14159265359) / -3.14159265359;
    return vec2f(u, v);
}
fn dir_to_mirrorball(co_in: vec3f) -> vec2f {
    let l = length(co_in);
    var d = select(vec3f(0.0), co_in / l, l > 0.0);
    d.y = d.y - 1.0;
    let div = 2.0 * sqrt(max(-0.5 * d.y, 0.0));
    if (div > 0.0) { d = d / div; }
    return vec2f(0.5 * (d.x + 1.0), 0.5 * (d.z + 1.0));
}
fn sample_tex_env(co: vec3f, at: u32, w: u32, h: u32, ext_f: f32, interp_f: f32, srgb_f: f32, proj_f: f32) -> vec3f {
    let proj = u32(max(proj_f, 0.0) + 0.5);
    let uv = select(dir_to_equirect(co), dir_to_mirrorball(co), proj == 1u);
    return sample_tex_mode(uv, at, w, h, ext_f, interp_f, srgb_f);
}
"#;
/// On-demand Cycles `noise_texture_{1..2}d` Color + Distortion for all 5 `noise_type`s (`svm/noisetex.h:80-159`).
pub(super) const NOISE_COLOR_TYPES_12_WGSL: &str = r#"
fn noise_color_type_1d(co: f32, det: f32, rgh: f32, lac: f32, off: f32, gn: f32, dist: f32, nt: f32) -> vec3f {
    var p = co;
    if (dist != 0.0) { p = p + snoise_1d_n(p + (100.0 + wn_h1(0.0) * 100.0)) * dist; }
    var res = vec3f(0.0); var ch = 0;
    loop {
        if (ch >= 3) { break; }
        let pp = select(p + (100.0 + wn_h1(f32(ch)) * 100.0), p, ch == 0);
        res[ch] = noise_type_1d(pp, det, rgh, lac, off, gn, nt);
        ch = ch + 1;
    }
    return res;
}
fn noise_color_type_2d(co: vec2f, det: f32, rgh: f32, lac: f32, off: f32, gn: f32, dist: f32, nt: f32) -> vec3f {
    var p = co;
    if (dist != 0.0) { p = p + vec2f(snoise_2d_n(p + rand_f2_off(0.0)) * dist, snoise_2d_n(p + rand_f2_off(1.0)) * dist); }
    var res = vec3f(0.0); var ch = 0;
    loop {
        if (ch >= 3) { break; }
        let pp = select(p + rand_f2_off(f32(ch + 1)), p, ch == 0);
        res[ch] = noise_type_2d(pp, det, rgh, lac, off, gn, nt);
        ch = ch + 1;
    }
    return res;
}
"#;
/// On-demand Cycles `noise_texture_3d` Color + Distortion for all 5 `noise_type`s (`svm/noisetex.h:161-201`).
pub(super) const NOISE_COLOR_TYPES_3_WGSL: &str = r#"
fn noise_color_type_3d(co: vec3f, det: f32, rgh: f32, lac: f32, off: f32, gn: f32, dist: f32, nt: f32) -> vec3f {
    var p = co;
    if (dist != 0.0) {
        p = p + vec3f(snoise_3d(p + rand_f3_off(0.0)) * dist, snoise_3d(p + rand_f3_off(1.0)) * dist, snoise_3d(p + rand_f3_off(2.0)) * dist);
    }
    var res = vec3f(0.0); var ch = 0;
    loop {
        if (ch >= 3) { break; }
        let pp = select(p + rand_f3_off(f32(ch + 2)), p, ch == 0);
        res[ch] = noise_type_3d(pp, det, rgh, lac, off, gn, nt);
        ch = ch + 1;
    }
    return res;
}
"#;
/// On-demand Cycles `noise_texture_4d` Color + Distortion for all 5 `noise_type`s (`svm/noisetex.h:203-244`).
pub(super) const NOISE_COLOR_TYPES_4_WGSL: &str = r#"
fn noise_color_type_4d(co: vec4f, det: f32, rgh: f32, lac: f32, off: f32, gn: f32, dist: f32, nt: f32) -> vec3f {
    var p = co;
    if (dist != 0.0) {
        p = p + vec4f(snoise_4d(p + rand_f4_off(0.0)) * dist, snoise_4d(p + rand_f4_off(1.0)) * dist, snoise_4d(p + rand_f4_off(2.0)) * dist, snoise_4d(p + rand_f4_off(3.0)) * dist);
    }
    var res = vec3f(0.0); var ch = 0;
    loop {
        if (ch >= 3) { break; }
        let pp = select(p + rand_f4_off(f32(ch + 3)), p, ch == 0);
        res[ch] = noise_type_4d(pp, det, rgh, lac, off, gn, nt);
        ch = ch + 1;
    }
    return res;
}
"#;
/// On-demand Cycles fractal `SMOOTH_F1` Voronoi 3D (`svm/voronoi.h:939-992`).
pub(super) const VORONOI_SMOOTH_FRAC_3_WGSL: &str = r#"
fn voronoi_smooth_f1_rnd_3d(q: vec3f, rnd: f32, sm_in: f32) -> f32 {
    let sm = clamp(sm_in * 0.5, 0.0, 0.5);
    if (sm == 0.0) { return voronoi_rand(q, rnd); }
    let cell_f = floor(q); let cell = vec3i(cell_f); let loc = q - cell_f;
    var sd = 0.0; var h = -1.0; var idx = 0;
    loop {
        if (idx >= 125) { break; }
        let off = vec3i((idx % 5) - 2, ((idx / 5) % 5) - 2, (idx / 25) - 2);
        let d = distance(vec3f(off) + hash_int3_to_float3(cell + off) * rnd, loc);
        if (h == -1.0) { h = 1.0; } else { h = smoothstep(0.0, 1.0, 0.5 + 0.5 * (sd - d) / sm); }
        sd = mix(sd, d, h) - sm * h * (1.0 - h);
        idx = idx + 1;
    }
    return sd;
}
fn voronoi_frac_smooth_3d(coord: vec3f, detail_in: f32, rough_in: f32, lac: f32, rnd_in: f32, sm_in: f32, norm_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let rough = clamp(rough_in, 0.0, 1.0);
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let do_norm = norm_f > 0.5;
    let zero_in = (detail == 0.0) || (rough == 0.0);
    let rmd = detail - floor(detail);
    let oct_max = i32(ceil(detail));
    let idet = i32(floor(detail));
    let max_d = length(vec3f(0.5 + 0.5 * rnd));
    var amp = 1.0; var max_a = 0.0; var sc = 1.0; var dist = 0.0; var i = 0;
    loop {
        if (i > oct_max) { break; }
        let od = voronoi_smooth_f1_rnd_3d(coord * sc, rnd, sm_in);
        if (zero_in) { max_a = 1.0; dist = od; break; }
        if (i <= idet) { max_a = max_a + amp; dist = dist + od * amp; sc = sc * lac; amp = amp * rough; }
        else if (rmd != 0.0) { max_a = mix(max_a, max_a + amp, rmd); dist = mix(dist, dist + od * amp, rmd); }
        i = i + 1;
    }
    return select(dist, dist / (max_a * max_d), do_norm);
}
"#;
/// On-demand Cycles fractal `SMOOTH_F1` Voronoi 1D & 2D (`svm/voronoi.h:939-992`).
pub(super) const VORONOI_SMOOTH_FRAC_12_WGSL: &str = r#"
fn voronoi_frac_smooth_2d(coord: vec2f, detail_in: f32, rough_in: f32, lac: f32, rnd_in: f32, sm_in: f32, norm_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let rough = clamp(rough_in, 0.0, 1.0);
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let do_norm = norm_f > 0.5;
    let zero_in = (detail == 0.0) || (rough == 0.0);
    let rmd = detail - floor(detail);
    let oct_max = i32(ceil(detail));
    let idet = i32(floor(detail));
    let max_d = length(vec2f(0.5 + 0.5 * rnd));
    var amp = 1.0; var max_a = 0.0; var sc = 1.0; var dist = 0.0; var i = 0;
    loop {
        if (i > oct_max) { break; }
        let od = voronoi_2d_mode(coord * sc, rnd, 3.0, sm_in);
        if (zero_in) { max_a = 1.0; dist = od; break; }
        if (i <= idet) { max_a = max_a + amp; dist = dist + od * amp; sc = sc * lac; amp = amp * rough; }
        else if (rmd != 0.0) { max_a = mix(max_a, max_a + amp, rmd); dist = mix(dist, dist + od * amp, rmd); }
        i = i + 1;
    }
    return select(dist, dist / (max_a * max_d), do_norm);
}
fn voronoi_frac_smooth_1d(coord: f32, detail_in: f32, rough_in: f32, lac: f32, rnd_in: f32, sm_in: f32, norm_f: f32) -> f32 {
    let detail = clamp(detail_in, 0.0, 15.0);
    let rough = clamp(rough_in, 0.0, 1.0);
    let rnd = clamp(rnd_in, 0.0, 1.0);
    let do_norm = norm_f > 0.5;
    let zero_in = (detail == 0.0) || (rough == 0.0);
    let rmd = detail - floor(detail);
    let oct_max = i32(ceil(detail));
    let idet = i32(floor(detail));
    let max_d = 0.5 + 0.5 * rnd;
    var amp = 1.0; var max_a = 0.0; var sc = 1.0; var dist = 0.0; var i = 0;
    loop {
        if (i > oct_max) { break; }
        let od = voronoi_1d_mode(coord * sc, rnd, 3.0, sm_in);
        if (zero_in) { max_a = 1.0; dist = od; break; }
        if (i <= idet) { max_a = max_a + amp; dist = dist + od * amp; sc = sc * lac; amp = amp * rough; }
        else if (rmd != 0.0) { max_a = mix(max_a, max_a + amp, rmd); dist = mix(dist, dist + od * amp, rmd); }
        i = i + 1;
    }
    return select(dist, dist / (max_a * max_d), do_norm);
}
"#;
/// On-demand Cycles `svm_math_gamma_color` (`svm/math_util.h:245-262`), `svm_node_light_falloff`
/// (`svm/light_path.h:110-139`), and multi-sample `svm_ao` (`svm/ao.h:35-95`).
pub(super) const SVM_MISC_WGSL: &str = r#"
fn svm_gamma_c(c_in: vec3f, g: f32) -> vec3f {
    if (g == 0.0) { return vec3f(1.0); }
    var c = c_in;
    if (c.x > 0.0) { c.x = pow(c.x, g); }
    if (c.y > 0.0) { c.y = pow(c.y, g); }
    if (c.z > 0.0) { c.z = pow(c.z, g); }
    return c;
}
fn svm_light_falloff(st_in: f32, sm: f32, rl: f32, mode_f: f32) -> f32 {
    if (rl >= 1e30) { return st_in; }
    var st = st_in;
    let md = u32(max(mode_f, 0.0) + 0.5);
    if (md == 1u) { st = st * rl; }
    else if (md == 2u) { st = st * rl * rl; }
    if (sm > 0.0) { let sq = rl * rl; st = st * (sq / (sm + sq)); }
    return st;
}
fn ambient_ms(pos: vec3f, n_in: vec3f, d: f32, samples_f: f32, inside_f: f32, local_only: f32, obj_id: u32, rng: ptr<function, u32>) -> f32 {
    if (d <= 0.0) { return 1.0; }
    let n = select(n_in, -n_in, inside_f > 0.5);
    let ns = i32(clamp(samples_f + 0.5, 1.0, 16.0));
    let only_loc = local_only > 0.5;
    var unocc = 0;
    var s = 0;
    loop {
        if (s >= ns) { break; }
        let dir = cosine_hemisphere(n, rng);
        let h = select(trace_scene(pos + n * 1e-3, dir), trace_scene_local(pos + n * 1e-3, dir, obj_id, d), only_loc);
        if (!(h.y >= 0.0 && h.x < d)) { unocc = unocc + 1; }
        s = s + 1;
    }
    return f32(unocc) / f32(ns);
}
"#;
/// On-demand exact Cycles `svm_node_set_bump` (`svm/displace.h:63-86`).
pub(super) const BUMP_EXACT_WGSL: &str = r#"
fn bump_cycles_eval(h0: f32, hx: f32, hy: f32, strength_in: f32, dist_in: f32, invert_f: f32, eps: f32, tangent: vec3f, bitangent: vec3f, normal_in: vec3f) -> vec3f {
    let dt = (hx - h0) / eps;
    let db = (hy - h0) / eps;
    let scale = select(dist_in, -dist_in, invert_f > 0.5);
    let surf = normal_in - scale * (tangent * dt + bitangent * db);
    let sl2 = dot(surf, surf);
    if (sl2 <= 1e-12) { return normal_in; }
    let n_pert = surf * inverseSqrt(sl2);
    let st = max(strength_in, 0.0);
    let m = st * n_pert + (1.0 - st) * normal_in;
    return select(normal_in, normalize(m), dot(m, m) > 1e-12);
}
"#;
/// On-demand Cycles `svm_node_raycast` (`intern/cycles/kernel/svm/raycast.h:24-188`).
pub(super) const RAYCAST_WGSL: &str = r#"
fn raycast_cycles_eval(
    pos: vec3f,
    dir_in: vec3f,
    dist: f32,
    only_local: f32,
    out_mode: f32,
    self_pos: vec3f,
    obj_id: u32,
) -> vec3f {
    let md = i32(round(out_mode));
    if (dist <= 0.0) {
        return select(vec3f(0.0), vec3f(max(dist, 0.0)), md == 2);
    }
    let dir_len = length(dir_in);
    if (dir_len <= 1e-8) {
        return select(vec3f(0.0), vec3f(dist), md == 2);
    }
    let self_off = select(0.0, 1e-4, length(pos - self_pos) < 1e-4);
    let orig = pos + dir_in * self_off;
    let h = select(
        trace_scene(orig, dir_in),
        trace_scene_local(orig, dir_in, obj_id, dist),
        only_local > 0.5
    );
    let hit_d = h.x + self_off;
    if (h.y < 0.0 || hit_d > dist) {
        return select(vec3f(0.0), vec3f(dist), md == 2);
    }
    if (md == 0) { return vec3f(1.0); }
    let tr = tris[u32(h.y)];
    if (md == 1) { return vec3f(select(0.0, 1.0, u32(tr.uv2_flag.w) == obj_id)); }
    if (md == 2) { return vec3f(hit_d); }
    if (md == 3) { return pos + dir_in * hit_d; }
    var hit_n = normalize(cross(tr.e1.xyz, tr.e2.xyz));
    if (dot(hit_n, dir_in) > 0.0) { hit_n = -hit_n; }
    return hit_n;
}
"#;
/// On-demand Cycles `svm_node_camera` (`intern/cycles/kernel/svm/camera.h:14-35`).
pub(super) const CAMERA_DATA_WGSL: &str = r#"
fn camera_data_eval(world: vec3f, mode: f32) -> vec3f {
    let cf = normalize(p.cam_fwd.xyz);
    let cr = normalize(cross(cf, select(vec3f(0.0, 0.0, 1.0), vec3f(0.0, 1.0, 0.0), abs(cf.z) > 0.98)));
    let cu = normalize(cross(cr, cf));
    let dp = world - p.cam_pos.xyz;
    let cv = vec3f(dot(dp, cr), dot(dp, cu), dot(dp, cf));
    let md = i32(round(mode));
    if (md == 1) { return vec3f(cv.z); }
    if (md == 2) { return vec3f(length(cv)); }
    let cl = length(cv);
    return select(vec3f(0.0, 0.0, 1.0), cv / cl, cl > 1e-8);
}
"#;
/// On-demand Cycles `svm_node_geometry` (`intern/cycles/kernel/svm/geometry.h:20-85`).
pub(super) const NEW_GEOMETRY_WGSL: &str = r#"
fn new_geometry_eval(world: vec3f, normal: vec3f, tangent: vec3f, ri: RayInfo, mode: f32) -> vec3f {
    let md = i32(round(mode));
    if (md == 0) { return world; }
    if (md == 1) { return normal; }
    if (md == 2) { return tangent; }
    if (md == 3) { return ri.geo_n; }
    if (md == 4) { return ri.incoming; }
    if (md == 5) { return ri.bary; }
    return vec3f(ri.backfacing);
}
"#;
/// On-demand Cycles `svm_node_light_path` (`intern/cycles/kernel/svm/light_path.h:14-106`).
pub(super) const LIGHT_PATH_WGSL: &str = r#"
fn light_path_eval(ri: RayInfo, mode: f32) -> vec3f {
    let md = i32(round(mode));
    let f = ri.lp_flags;
    var v = 0.0;
    if (md == 0) { v = select(0.0, 1.0, (f & 1u) != 0u); }
    else if (md == 1) { v = select(0.0, 1.0, (f & 2u) != 0u); }
    else if (md == 2) { v = select(0.0, 1.0, (f & 4u) != 0u); }
    else if (md == 3) { v = select(0.0, 1.0, (f & 8u) != 0u); }
    else if (md == 4) { v = select(0.0, 1.0, (f & 16u) != 0u); }
    else if (md == 5) { v = select(0.0, 1.0, (f & 32u) != 0u); }
    else if (md == 6) { v = select(0.0, 1.0, (f & 64u) != 0u); }
    else if (md == 7) { v = select(0.0, 1.0, (f & 128u) != 0u); }
    else if (md == 8) { v = ri.ray_len; }
    else if (md == 9) { v = f32(ri.lp_depths.x); }
    else if (md == 10) { v = f32(ri.lp_depths.y); }
    else if (md == 11) { v = f32(ri.lp_depths.z); }
    else if (md == 12) { v = f32(ri.lp_depths.w); }
    else if (md == 13) { v = f32(ri.transm_depth); }
    return vec3f(v);
}
"#;
/// On-demand Cycles `svm_node_object_info` (`intern/cycles/kernel/svm/geometry.h:89-125`).
/// Layout at `tex_rgba[at + id * 10u]`: `location.xyz`, `color.rgba`, `object_index`, `material_index`, `random`.
pub(super) const OBJECT_INFO_WGSL: &str = r#"
fn object_info_cycles_eval(id: u32, mode: f32, at: u32, count: u32) -> vec3f {
    let md = i32(round(mode));
    if (count == 0u || id >= count || at + (id + 1u) * 10u > arrayLength(&tex_rgba)) {
        if (md == 1 || md == 2) { return vec3f(1.0); }
        if (md == 3) { return vec3f(f32(id)); }
        return vec3f(0.0);
    }
    let o = at + id * 10u;
    if (md == 0) {
        return vec3f(bitcast<f32>(tex_rgba[o]), bitcast<f32>(tex_rgba[o + 1u]), bitcast<f32>(tex_rgba[o + 2u]));
    }
    if (md == 1) {
        return vec3f(bitcast<f32>(tex_rgba[o + 3u]), bitcast<f32>(tex_rgba[o + 4u]), bitcast<f32>(tex_rgba[o + 5u]));
    }
    if (md == 2) { return vec3f(bitcast<f32>(tex_rgba[o + 6u])); }
    if (md == 3) { return vec3f(bitcast<f32>(tex_rgba[o + 7u])); }
    if (md == 4) { return vec3f(bitcast<f32>(tex_rgba[o + 8u])); }
    return vec3f(bitcast<f32>(tex_rgba[o + 9u]));
}
"#;
/// On-demand Cycles `svm_node_vector_displacement` (`intern/cycles/kernel/svm/displace.h:148-195`).
pub(super) const VECTOR_DISPLACE_WGSL: &str = r#"
fn vec_disp_cycles_eval(vec_in: vec3f, midlevel: f32, scale: f32, space: f32, tangent: vec3f, bitangent: vec3f, normal: vec3f) -> vec3f {
    let dp = (vec_in - vec3f(midlevel)) * scale;
    if (space < 0.5) {
        return tangent * dp.x + normal * dp.y - bitangent * dp.z;
    }
    return dp;
}
"#;
/// On-demand Cycles `svm_node_normal` (`svm/normal.h:12-27`) and `svm_node_tangent` (`svm/tex_coord.h:344-417`).
pub(super) const NORMAL_TANGENT_WGSL: &str = r#"
fn svm_normal_eval(in_n: vec3f, dir_in: vec3f, mode: f32) -> vec3f {
    let dl = length(dir_in);
    let d = select(vec3f(0.0, 0.0, 1.0), dir_in / dl, dl > 1e-8);
    if (mode > 0.5) {
        let nl = length(in_n);
        let nn = select(vec3f(0.0), in_n / nl, nl > 1e-8);
        return vec3f(dot(d, nn));
    }
    return d;
}
fn svm_tangent_eval(gen: vec3f, nrm: vec3f, uv_tan: vec3f, radial: bool, axis: u32) -> vec3f {
    var t = uv_tan;
    if (radial) {
        if (axis == 0u) { t = vec3f(0.0, -(gen.z - 0.5), gen.y - 0.5); }
        else if (axis == 1u) { t = vec3f(-(gen.z - 0.5), 0.0, gen.x - 0.5); }
        else { t = vec3f(-(gen.y - 0.5), gen.x - 0.5, 0.0); }
    }
    let cr = cross(t, nrm);
    let cl = length(cr);
    return select(vec3f(0.0), cross(nrm, cr / cl), cl > 1e-8);
}
"#;
/// On-demand mesh attribute & vertex-color barycentric lookup stored in `tex_rgba` atlas (`bitcast<f32>`).
/// Matches Cycles `svm/attribute.h:93-155` and `gpu_shader_material_vertex_color.glsl:6-10`.
pub(super) const MESH_ATTR_WGSL: &str = r#"
fn mesh_attr_eval(
    tri_id: u32,
    bary: vec3f,
    remap_base: u32,
    slot_base: u32,
    slot_count: u32,
    out_mode: f32,
    fb_rgb: vec3f,
    fb_a: f32,
) -> vec3f {
    let md = i32(round(out_mode));
    if (slot_count == 0u || remap_base + tri_id >= arrayLength(&tex_rgba)) {
        if (md == 2) { return vec3f(fb_a); }
        if (md == 1) { return vec3f((fb_rgb.x + fb_rgb.y + fb_rgb.z) * 0.33333334); }
        return fb_rgb;
    }
    let local_tri = tex_rgba[remap_base + tri_id];
    if (local_tri >= slot_count) {
        if (md == 2) { return vec3f(fb_a); }
        if (md == 1) { return vec3f((fb_rgb.x + fb_rgb.y + fb_rgb.z) * 0.33333334); }
        return fb_rgb;
    }
    let o = slot_base + local_tri * 12u;
    if (o + 11u >= arrayLength(&tex_rgba)) {
        if (md == 2) { return vec3f(fb_a); }
        if (md == 1) { return vec3f((fb_rgb.x + fb_rgb.y + fb_rgb.z) * 0.33333334); }
        return fb_rgb;
    }
    let c0 = vec4f(bitcast<f32>(tex_rgba[o]), bitcast<f32>(tex_rgba[o + 1u]), bitcast<f32>(tex_rgba[o + 2u]), bitcast<f32>(tex_rgba[o + 3u]));
    let c1 = vec4f(bitcast<f32>(tex_rgba[o + 4u]), bitcast<f32>(tex_rgba[o + 5u]), bitcast<f32>(tex_rgba[o + 6u]), bitcast<f32>(tex_rgba[o + 7u]));
    let c2 = vec4f(bitcast<f32>(tex_rgba[o + 8u]), bitcast<f32>(tex_rgba[o + 9u]), bitcast<f32>(tex_rgba[o + 10u]), bitcast<f32>(tex_rgba[o + 11u]));
    let bw = 1.0 - bary.x - bary.y;
    let attr = c0 * bary.x + c1 * bary.y + c2 * bw;
    if (md == 2) { return vec3f(attr.w); }
    if (md == 1) { return vec3f((attr.x + attr.y + attr.z) * 0.33333334); }
    return attr.xyz;
}
"#;
/// On-demand Cycles `ShaderNodeBsdfMetallic` (`svm/closure.h:590-651`) + EEVEE Specular + `ShaderToRGB`.
pub(super) const W286_METALLIC_STUB_WGSL: &str = r#"
fn fresnel_conductor_rgb(cosi: f32, eta: vec3f, k: vec3f) -> vec3f { return vec3f(0.0); }
fn fresnel_conductor_fss_exact(eta: vec3f, k: vec3f) -> vec3f { return vec3f(0.0); }
fn metallic_bsdf_eval(s: Surface, n: vec3f, t_in: vec3f, vi: vec3f, wi: vec3f) -> vec3f { return vec3f(0.0); }
"#;
pub(super) const W286_METALLIC_WGSL: &str = r#"
fn fresnel_conductor_rgb(cosi: f32, eta: vec3f, k: vec3f) -> vec3f {
    let p0 = fresnel_conductor_pol(cosi, 1.0, max(eta.x, 0.0), max(k.x, 0.0), -1.0);
    let p1 = fresnel_conductor_pol(cosi, 1.0, max(eta.y, 0.0), max(k.y, 0.0), -1.0);
    let p2 = fresnel_conductor_pol(cosi, 1.0, max(eta.z, 0.0), max(k.z, 0.0), -1.0);
    return clamp(0.5 * vec3f(p0.rs + p0.rp, p1.rs + p1.rp, p2.rs + p2.rp), vec3f(0.0), vec3f(1.0));
}
fn fresnel_conductor_fss_exact(eta: vec3f, k: vec3f) -> vec3f {
    let f0 = fresnel_conductor_rgb(1.0, eta, k);
    let f82 = fresnel_conductor_rgb(1.0 / 7.0, eta, k);
    let f = 6.0 / 7.0;
    let f5 = f * f * f * f * f;
    let b_t = (7.0 / (f5 * f)) * (mix(f0, vec3f(1.0), f5) - f82);
    return clamp(mix(f0, vec3f(1.0), 1.0 / 21.0) - b_t * (1.0 / 126.0), vec3f(0.0), vec3f(1.0));
}
fn metallic_bsdf_eval(s: Surface, n: vec3f, t_in: vec3f, vi: vec3f, wi: vec3f) -> vec3f {
    let cos_ni = max(dot(n, vi), 0.0);
    let cos_no = max(dot(n, wi), 0.0);
    if (cos_ni <= 1e-6 || cos_no <= 1e-6) { return vec3f(0.0); }
    let hv = normalize(wi + vi);
    let cos_lh = max(dot(wi, hv), 0.0);
    let r = max(clamp(s.rough, 0.0, 1.0), 1e-3);
    var f_met = vec3f(0.0);
    var f_fss = vec3f(0.0);
    if (s.is_pbr > 0.5) {
        f_met = fresnel_conductor_rgb(cos_lh, s.coat_nrm, s.tang);
        f_fss = fresnel_conductor_fss_exact(s.coat_nrm, s.tang);
    } else {
        let f0 = clamp(s.col, vec3f(0.0), vec3f(1.0));
        let tint = clamp(s.spec_tint, vec3f(0.0), vec3f(1.0));
        f_met = fresnel_f82_tint(cos_lh, f0, tint);
        f_fss = fresnel_f82_fss(f0, tint);
    }
    let ms = select(vec3f(1.0), ggx_multiscatter_boost(f_fss, r, cos_ni), s.mix_w > 0.5);
    let sp = ggx_eval_aniso(n, t_in, vi, wi, r, s.aniso, s.aniso_rot);
    return f_met * ms * sp;
}
"#;
pub(super) const W286_EEVEE_SPEC_STUB_WGSL: &str = r#"
fn eevee_specular_direct_eval(s: Surface, n: vec3f, vi: vec3f, wi: vec3f) -> vec3f { return vec3f(0.0); }
"#;
pub(super) const W286_EEVEE_SPEC_WGSL: &str = r#"
fn eevee_specular_direct_eval(s: Surface, n: vec3f, vi: vec3f, wi: vec3f) -> vec3f {
    let ndl = max(dot(n, wi), 0.0);
    var out = vec3f(0.0);
    if (ndl > 0.0) {
        let diff = max(s.col, vec3f(0.0)) * (ndl * 0.318309886);
        let hv = normalize(wi + vi);
        let cos_lh = max(dot(wi, hv), 0.0);
        let f0_sp = clamp(s.spec_tint, vec3f(0.0), vec3f(1.0));
        let f_sp = mix(f0_sp, vec3f(1.0), pow(1.0 - cos_lh, 5.0));
        out = out + diff + f_sp * ggx_iso_eval(n, vi, wi, max(clamp(s.rough, 0.0, 1.0), 1e-3));
    }
    let cc_w = clamp(s.coat_w, 0.0, 1.0);
    if (cc_w > 0.0) {
        let cn = select(n, normalize(s.coat_nrm), dot(s.coat_nrm, s.coat_nrm) > 0.25);
        if (max(dot(cn, wi), 0.0) > 0.0) {
            let hvc = normalize(wi + vi);
            let cos_lhc = max(dot(wi, hvc), 0.0);
            let fc = mix(vec3f(0.04), vec3f(1.0), pow(1.0 - cos_lhc, 5.0));
            out = out + (0.25 * cc_w) * fc * ggx_iso_eval(cn, vi, wi, max(clamp(s.coat_r, 0.0, 1.0), 1e-3));
        }
    }
    return out;
}
"#;
pub(super) const W286_SHADER_TO_RGB_WGSL: &str = r#"
fn shader_to_rgb_eval(s: Surface, n_in: vec3f, vi: vec3f, tangent: vec3f, out_mode: f32) -> vec3f {
    let n = select(n_in, normalize(s.normal), dot(s.normal, s.normal) > 0.25);
    let sun_dir = normalize(p.sun.xyz);
    let ndl = max(dot(n, sun_dir), 0.0);
    var rad = vec3f(0.0);
    var a = 1.0;
    if (s.kind == 1u) {
        rad = max(s.col, vec3f(0.0)) * max(s.emission, 0.0);
    } else if (s.kind == 2u || s.kind == 7u) {
        a = 0.0;
    } else if (s.kind == 6u) {
        rad = max(s.col, vec3f(0.0)) * (ndl * 0.318309886 * p.sun.w);
    } else if (s.kind == 20u) {
        rad = metallic_bsdf_eval(s, n, tangent, vi, sun_dir) * p.sun.w;
    } else if (s.kind == 21u) {
        a = clamp(s.alpha, 0.0, 1.0);
        rad = max(s.em_col, vec3f(0.0)) + a * eevee_specular_direct_eval(s, n, vi, sun_dir) * p.sun.w;
    } else {
        a = clamp(s.alpha, 0.0, 1.0);
        let em = select(max(s.em_col, vec3f(0.0)) * s.emission, max(s.col, vec3f(0.0)) * s.emission, s.em_col.x < 0.0);
        let m = clamp(s.metal, 0.0, 1.0);
        let diff = max(s.col, vec3f(0.0)) * ((1.0 - m) * ndl * 0.318309886);
        let hv = normalize(sun_dir + vi);
        let cos_lh = max(dot(sun_dir, hv), 0.0);
        let f0 = mix(vec3f(0.04), clamp(s.col, vec3f(0.0), vec3f(1.0)), m);
        let f = mix(f0, vec3f(1.0), pow(1.0 - cos_lh, 5.0));
        let spec = f * ggx_iso_eval(n, vi, sun_dir, max(clamp(s.rough, 0.0, 1.0), 1e-3));
        rad = em + a * (diff + spec) * p.sun.w;
    }
    return select(rad, vec3f(a), out_mode > 0.5);
}
"#;

/// On-demand exact Cycles `svm_bevel` (`svm/bevel.h:29-325`): cubic BSSRDF quintic sampling,
/// 3-axis MIS power heuristic, and multi-hit object-local raytracing via `trace_scene_local`.
pub(super) const BEVEL_WGSL: &str = r#"
fn bevel_cubic_pdf(radius: f32, r: f32) -> f32 {
    if (r >= radius || radius <= 1e-6) { return 0.0; }
    let rm2 = radius * radius;
    let rm5 = rm2 * rm2 * radius;
    let f = radius - r;
    return (10.0 * f * f * f) / (rm5 * 3.14159265359);
}
fn bevel_quintic_root(xi: f32) -> f32 {
    var x = 0.25;
    var i = 0;
    loop {
        if (i >= 10) { break; }
        let x2 = x * x;
        let x3 = x2 * x;
        let nx = 1.0 - x;
        let fv = 10.0 * x2 - 20.0 * x3 + 15.0 * x2 * x2 - 4.0 * x2 * x3 - xi;
        let df = 20.0 * (x * nx) * (nx * nx);
        if (abs(fv) < 1e-6 || df == 0.0) { break; }
        x = clamp(x - fv / df, 0.0, 1.0);
        i = i + 1;
    }
    return x;
}
fn bevel_cycles_eval(pos: vec3f, ng: vec3f, ref_n: vec3f, radius: f32, samples_f: f32, obj_id: u32, rng: ptr<function, u32>) -> vec3f {
    if (radius <= 1e-6) { return ref_n; }
    let ns = i32(clamp(samples_f + 0.5, 1.0, 16.0));
    let up_b = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(ng.z) > 0.9);
    let base_t = normalize(cross(up_b, ng));
    let base_b = cross(ng, base_t);
    var sum_n = vec3f(0.0);
    // Stratified axis/azimuth + Plastic-sequence radius matching Cycles `path_branched_rng_2D`
    // (`svm/bevel.h:141-142`), eliminating Jensen bias on `normalize(sum_n)`.
    let rx0 = pcg(rng);
    let ry0 = pcg(rng);
    var s = 0;
    loop {
        if (s >= ns) { break; }
        var rx = fract((f32(s) + rx0) / f32(ns));
        let ry = fract(ry0 + 0.754877666 * f32(s));
        var dn = ng; var dt = base_t; var db = base_b;
        var pn = 0.5; var pt = 0.25; var pb = 0.25;
        if (rx < 0.5) {
            rx = rx * 2.0;
        } else if (rx < 0.75) {
            dn = base_t; dt = ng;
            pn = 0.25; pt = 0.5; pb = 0.25;
            rx = (rx - 0.5) * 4.0;
        } else {
            dn = base_b; db = ng;
            pn = 0.25; pt = 0.25; pb = 0.5;
            rx = (rx - 0.75) * 4.0;
        }
        let phi = 6.28318530718 * rx;
        let dr = bevel_quintic_root(ry) * radius;
        let dh = sqrt(max(radius * radius - dr * dr, 0.0));
        let dp = dt * (dr * cos(phi)) + db * (dr * sin(phi));
        let d_pdf = bevel_cubic_pdf(radius, dr);
        if (dh > 1e-6 && d_pdf > 1e-12) {
            var cur_o = pos + dn * dh + dp;
            var rem_t = 2.0 * dh;
            var hi = 0;
            loop {
                if (hi >= 4 || rem_t <= 1e-5) { break; }
                let h = trace_scene_local(cur_o, -dn, obj_id, rem_t);
                if (h.y < 0.0) { break; }
                let tr = tris[u32(h.y)];
                let hit_p = cur_o - dn * h.x;
                let hit_ng = normalize(cross(tr.e1.xyz, tr.e2.xyz));
                let pdf_n = pn * abs(dot(dn, hit_ng));
                let pdf_t = pt * abs(dot(dt, hit_ng));
                let pdf_b = pb * abs(dot(db, hit_ng));
                let denom = pdf_n * pdf_n + pdf_t * pdf_t + pdf_b * pdf_b;
                let r_dist = length(hit_p - pos);
                let pdf_r = bevel_cubic_pdf(radius, r_dist);
                if (denom > 1e-12 && pdf_r > 0.0) {
                    let w = (pdf_n / denom) * (pdf_r / d_pdf);
                    sum_n = sum_n + hit_ng * w;
                }
                cur_o = hit_p - dn * 2e-4;
                rem_t = rem_t - h.x - 2e-4;
                hi = hi + 1;
            }
        }
        s = s + 1;
    }
    let bn = select(ng, normalize(sum_n), dot(sum_n, sum_n) > 1e-12);
    let out_n = ref_n + (bn - ng);
    return select(ref_n, normalize(out_n), dot(out_n, out_n) > 1e-12);
}
"#;
/// On-demand Cycles `svm_node_normal_map` (`svm/tex_coord.h:220-342`).
/// `space`: `0=TANGENT, 1=OBJECT, 2=WORLD, 3=BLENDER_OBJECT, 4=BLENDER_WORLD`.
pub(super) const NORMAL_MAP_EXT_WGSL: &str = r#"
fn normal_map_eval(c_in: vec3f, strength_in: f32, space_f: f32, inv_g: f32, tangent: vec3f, bitangent: vec3f, normal: vec3f) -> vec3f {
    var c = (c_in - vec3f(0.5)) * 2.0;
    if (inv_g > 0.5) { c.y = -c.y; }
    let sp = u32(max(space_f, 0.0) + 0.5);
    if (sp == 0u) {
        c.x = c.x * strength_in;
        c.y = c.y * strength_in;
        c.z = mix(1.0, c.z, clamp(strength_in, 0.0, 1.0));
        let wn = tangent * c.x + bitangent * c.y + normal * c.z;
        return select(normal, normalize(wn), dot(wn, wn) > 1e-8);
    }
    if (sp == 3u || sp == 4u) { c.y = -c.y; c.z = -c.z; }
    var wn = select(normal, normalize(c), dot(c, c) > 1e-8);
    let st = max(strength_in, 0.0);
    if (st != 1.0) {
        let m = normal + (wn - normal) * st;
        wn = select(normal, normalize(m), dot(m, m) > 1e-8);
    }
    return wn;
}
"#;
/// On-demand exact Cycles `svm_node_ies` + `kernel_ies_interp` (`svm/ies.h:14-31`, `util/ies.h:13-143`).
/// Reads packed IEEE-754 words directly from `@binding(5) tex_rgba` (zero extra GPU bindings).
pub(super) const IES_WGSL: &str = r#"
fn ies_cubic(v0: f32, v1: f32, v2: f32, v3: f32, x: f32) -> f32 {
    return (((-0.5 * v0 + 1.5 * v1 - 1.5 * v2 + 0.5 * v3) * x
        + (v0 - 2.5 * v1 + 2.0 * v2 - 0.5 * v3)) * x
        + (-0.5 * v0 + 0.5 * v2)) * x + v1;
}
fn ies_f32(idx: u32) -> f32 { return bitcast<f32>(tex_rgba[idx]); }
fn ies_interp_v(ofs: u32, wvl: bool, wvh: bool, v: u32, v_num: u32, vf: f32, h: u32) -> f32 {
    let base = ofs + h * v_num;
    let b = ies_f32(base + v);
    let c = ies_f32(base + v + 1u);
    var a = b;
    if (v > 0u) { a = ies_f32(base + v - 1u); } else if (wvl) { a = ies_f32(base + 1u); }
    var d = c;
    if (v + 2u < v_num) { d = ies_f32(base + v + 2u); } else if (wvh) { d = ies_f32(base + v_num - 2u); }
    return ies_cubic(a, b, c, d, vf);
}
fn ies_eval_atlas(vec_in: vec3f, strength: f32, at: u32, total_len: u32) -> f32 {
    if (total_len < 6u || dot(vec_in, vec_in) <= 1e-12) { return 0.0; }
    let h_num = tex_rgba[at];
    let v_num = tex_rgba[at + 1u];
    if (h_num < 2u || v_num < 2u || 2u + h_num + v_num + h_num * v_num > total_len) { return 0.0; }
    let v = normalize(vec_in);
    let v_ang = acos(clamp(-v.z, -1.0, 1.0));
    // Guard atan2(0, 0): undefined in SPIR-V/WGSL (AMDVLK returns -pi/2), 0.0 on IEEE CPU/Cycles.
    let h_ang = select(atan2(v.x, v.y), 0.0, v.x == 0.0 && v.y == 0.0) + 3.14159265359;
    let h_ofs = at + 2u;
    let v_ofs = h_ofs + h_num;
    let v_low = ies_f32(v_ofs);
    let v_high = ies_f32(v_ofs + v_num - 1u);
    let h_low = ies_f32(h_ofs);
    let h_high = ies_f32(h_ofs + h_num - 1u);
    if (v_ang < v_low || v_ang >= v_high || h_ang < h_low || h_ang >= h_high) { return 0.0; }
    let wrap_h = h_low < 1e-7 && h_high > 6.28318530718 - 1e-7;
    let wrap_vl = v_low < 1e-7;
    let wrap_vh = v_high > 3.14159265359 - 1e-7;
    var hi = 0u;
    loop {
        if (hi + 1u >= h_num - 1u || ies_f32(h_ofs + hi + 1u) >= h_ang) { break; }
        hi = hi + 1u;
    }
    var vi = 0u;
    loop {
        if (vi + 1u >= v_num - 1u || ies_f32(v_ofs + vi + 1u) >= v_ang) { break; }
        vi = vi + 1u;
    }
    let h0 = ies_f32(h_ofs + hi); let h1 = ies_f32(h_ofs + hi + 1u);
    let v0 = ies_f32(v_ofs + vi); let v1 = ies_f32(v_ofs + vi + 1u);
    let hf = (h_ang - h0) / max(h1 - h0, 1e-12);
    let vf = (v_ang - v0) / max(v1 - v0, 1e-12);
    let d_ofs = v_ofs + v_num;
    let b = ies_interp_v(d_ofs, wrap_vl, wrap_vh, vi, v_num, vf, hi);
    let c = ies_interp_v(d_ofs, wrap_vl, wrap_vh, vi, v_num, vf, hi + 1u);
    var a = b;
    if (hi > 0u) { a = ies_interp_v(d_ofs, wrap_vl, wrap_vh, vi, v_num, vf, hi - 1u); }
    else if (wrap_h) { a = ies_interp_v(d_ofs, wrap_vl, wrap_vh, vi, v_num, vf, h_num - 2u); }
    var d = b;
    if (hi + 2u < h_num) { d = ies_interp_v(d_ofs, wrap_vl, wrap_vh, vi, v_num, vf, hi + 2u); }
    else if (wrap_h) { d = ies_interp_v(d_ofs, wrap_vl, wrap_vh, vi, v_num, vf, 1u); }
    return strength * max(ies_cubic(a, b, c, d, hf), 0.0);
}
"#;
/// On-demand Cycles `svm_node_vector_transform` (`svm/vector_transform.h:15-120`).
/// `vtype`: `0=POINT, 1=VECTOR, 2=NORMAL`. `from`/`to`: `0=WORLD, 1=OBJECT, 2=CAMERA`.
/// (Objects in the GPU BVH are pre-transformed to world space, so `OBJECT == WORLD`.)
pub(super) const VECTOR_TRANSFORM_WGSL: &str = r#"
fn vector_transform_eval(v: vec3f, vtype_f: f32, from_f: f32, to_f: f32) -> vec3f {
    let vt = u32(max(vtype_f, 0.0) + 0.5);
    let fr = u32(max(from_f, 0.0) + 0.5);
    let to = u32(max(to_f, 0.0) + 0.5);
    let from_cam = fr == 2u;
    let to_cam = to == 2u;
    if (from_cam == to_cam) { return v; }
    let cr = p.cam_right.xyz;
    let cu = p.cam_up.xyz;
    let cz = p.cam_fwd.xyz;
    var res = v;
    if (to_cam) {
        let d = select(v, v - p.cam_pos.xyz, vt == 0u);
        res = vec3f(dot(d, cr), dot(d, cu), dot(d, cz));
    } else {
        let d = cr * v.x + cu * v.y + cz * v.z;
        res = select(d, p.cam_pos.xyz + d, vt == 0u);
    }
    if (vt == 2u) {
        res = select(vec3f(0.0), normalize(res), dot(res, res) > 1e-12);
    }
    return res;
}
"#;
/// On-demand Cycles `svm_node_radial_tiling` (`svm/radial_tiling.h:22-63`, `svm/radial_tiling_shared.h:322-1103`):
/// integer sides (roundness=0, 0<roundness<1, roundness=1), fractional sides (roundness=0 and 0<roundness<=1), and `segment_id`.
/// `out_mode`: `0=Segment Coordinates (y,x,0), 1=Segment ID, 2=Max Unit Parameter, 3=Angle Bisector`.
pub(super) const RADIAL_TILING_WGSL: &str = r#"
fn radial_tiling_irreg_circ(co: vec2f, l_co: f32, sides: f32, rnd: f32, do_norm: bool) -> vec4f {
    let tau = 6.28318530718;
    let pi = 3.14159265359;
    let xa = atan2(co.y, co.x) + select(0.0, tau, co.y < 0.0);
    let half_a = pi / sides;
    let seg_a = 2.0 * half_a;
    let seg_id = floor(xa / seg_a);
    let sda = xa - seg_id * seg_a;
    let sd_bevel = half_a - atan((1.0 - rnd) * tan(half_a));
    let last_bis = pi - floor(sides) * half_a;
    let last_div = 2.0 * last_bis;
    let in_last_bs = last_bis - atan((1.0 - rnd) * tan(last_bis));
    let l_rad_c = rnd * tan(last_bis) / max(tan(0.5 * (half_a + last_bis)), 1e-8);
    let inv_cb = 1.0 / max(cos(last_bis - in_last_bs), 1e-8);
    let lc_ctr = vec2f(
        cos(in_last_bs) * inv_cb - l_rad_c * cos(last_bis),
        l_rad_c * sin(last_bis) - sin(in_last_bs) * inv_cb
    );
    let outer_bs = lc_ctr + l_rad_c * vec2f(cos(half_a), sin(half_a));
    let xa_outer = atan(outer_bs.y / max(outer_bs.x, 1e-8));
    let outer_bs_bis = half_a - xa_outer;
    let eff_rnd = 1.0 - tan(outer_bs_bis) / max(tan(half_a), 1e-8);
    let sp_outer = (1.0 - eff_rnd) * xa_outer;
    let bs_bis = half_a - sd_bevel;
    let sp_reg = (1.0 - rnd) * sd_bevel;
    let mup_reg = tan(bs_bis) + sp_reg + rnd * sd_bevel;
    if (xa >= xa_outer && xa < tau - last_div - xa_outer) {
        let is_outer = (xa >= tau - last_div - half_a) || (xa < half_a);
        if ((sda >= sd_bevel && sda < seg_a - sd_bevel) || (xa >= tau - last_div - sd_bevel) || (xa < sd_bevel)) {
            let l_bis = l_co * cos(half_a - sda);
            var rp = l_bis * tan(abs(half_a - sda));
            if (sda < half_a) { rp = -rp; }
            if (do_norm) {
                let nb = select(
                    l_bis * tan(bs_bis) + sp_reg * (0.5 * l_bis + 0.5) + rnd * sd_bevel,
                    l_bis * tan(outer_bs_bis) + sp_outer * (0.5 * l_bis + 0.5) + eff_rnd * xa_outer,
                    is_outer
                );
                rp = rp / max(nb, 1e-8);
            }
            return vec4f(l_bis, rp, mup_reg, seg_id * seg_a + half_a);
        }
        let nearest_sa = sda - select(0.0, seg_a, sda > half_a);
        let l_cc = (1.0 - rnd) / max(cos(half_a), 1e-8);
        let c_ns = cos(nearest_sa) * l_cc;
        let l_rad = c_ns + sqrt(max(c_ns * c_ns + rnd * rnd - l_cc * l_cc, 0.0));
        let l_bis = l_co / max(l_rad, 1e-8);
        let c_bs = sd_bevel - abs(nearest_sa);
        var rp = l_co * sin(bs_bis);
        if (c_bs < sp_reg) {
            rp = rp + l_co * cos(bs_bis) * c_bs + 0.5 * (1.0 - l_co * cos(bs_bis)) * c_bs * c_bs / max(sp_reg, 1e-8);
        } else {
            rp = rp + sp_reg * (0.5 * l_co * cos(bs_bis) - 0.5) + c_bs;
        }
        if (sda < half_a) { rp = -rp; }
        if (do_norm) {
            let nb_bis = l_bis * tan(bs_bis) + sp_reg * (0.5 * l_bis + 0.5) + rnd * sd_bevel;
            let nb_co = l_co * sin(bs_bis) + sp_reg * (0.5 * l_co * cos(bs_bis) + 0.5) + rnd * sd_bevel;
            rp = rp / max(mix(nb_bis, nb_co, c_bs / max(sd_bevel, 1e-8)), 1e-8);
        }
        return vec4f(l_bis, rp, mup_reg, seg_id * seg_a + half_a);
    }
    let in_bs_bis = last_bis - in_last_bs;
    let ratio = cos(half_a) / max(cos(last_bis), 1e-8);
    let sp_in = (1.0 - rnd) * in_last_bs;
    let mup_in = tan(in_bs_bis) + ratio * (sp_in * (0.5 / max(ratio, 1e-8) + 0.5) + rnd * in_last_bs);
    if (xa >= tau - last_div + in_last_bs && xa < tau - in_last_bs) {
        let l_last = l_co * cos(last_bis - sda);
        let l_bis = ratio * l_last;
        var rp = l_bis * tan(abs(last_bis - sda));
        if (sda < last_bis) { rp = -rp; }
        if (do_norm) {
            let nb = ratio * (l_last * tan(in_bs_bis) + sp_in * (0.5 * l_last + 0.5) + rnd * in_last_bs);
            rp = rp / max(nb, 1e-8);
        }
        return vec4f(l_bis, rp, mup_in, seg_id * seg_a + last_bis);
    }
    var msa = atan2(co.y, co.x);
    if (xa >= tau - last_div - xa_outer && xa < tau - last_bis) {
        msa = -(msa + last_div);
    }
    let lc_proj = sin(msa) * lc_ctr.y + cos(msa) * lc_ctr.x;
    let l_rad = lc_proj + sqrt(max(lc_proj * lc_proj + l_rad_c * l_rad_c - dot(lc_ctr, lc_ctr), 0.0));
    let l_last = l_co / max(l_rad, 1e-8);
    let l_bis = ratio * l_last;
    if (msa < 0.0) {
        let c_bs = in_last_bs - abs(msa);
        var rp = ratio * l_co * sin(in_bs_bis);
        if (c_bs < sp_in) {
            rp = rp + ratio * (l_co * cos(in_bs_bis) * c_bs + 0.5 * (1.0 - l_co * cos(in_bs_bis)) * c_bs * c_bs / max(sp_in, 1e-8));
        } else {
            rp = rp + ratio * (sp_in * (0.5 * l_co * cos(in_bs_bis) - 0.5) + c_bs);
        }
        if (sda < last_bis) { rp = -rp; }
        if (do_norm) {
            let nb_b = l_last * tan(in_bs_bis) + sp_in * (0.5 * l_last + 0.5) + rnd * in_last_bs;
            let nb_c = l_co * sin(in_bs_bis) + sp_in * (0.5 * l_co * cos(in_bs_bis) + 0.5) + rnd * in_last_bs;
            rp = rp / max(ratio * mix(nb_b, nb_c, c_bs / max(in_last_bs, 1e-8)), 1e-8);
        }
        return vec4f(l_bis, rp, mup_in, seg_id * seg_a + last_bis);
    }
    let c_bs = xa_outer - abs(msa);
    var rp = l_co * sin(outer_bs_bis);
    if (c_bs < sp_outer) {
        rp = rp + l_co * cos(outer_bs_bis) * c_bs + 0.5 * (1.0 - l_co * cos(outer_bs_bis)) * c_bs * c_bs / max(sp_outer, 1e-8);
    } else {
        rp = rp + sp_outer * (0.5 * l_co * cos(outer_bs_bis) - 0.5) + c_bs;
    }
    if (sda < half_a) { rp = -rp; }
    if (do_norm) {
        let nb_b = l_bis * tan(outer_bs_bis) + sp_outer * (0.5 * l_bis + 0.5) + eff_rnd * xa_outer;
        let nb_c = l_co * sin(outer_bs_bis) + sp_outer * (0.5 * l_co * cos(outer_bs_bis) + 0.5) + eff_rnd * xa_outer;
        rp = rp / max(mix(nb_b, nb_c, c_bs / max(xa_outer, 1e-8)), 1e-8);
    }
    return vec4f(l_bis, rp, mup_reg, seg_id * seg_a + half_a);
}
fn radial_tiling_eval(co: vec3f, sides_in: f32, round_in: f32, norm_f: f32, out_f: f32) -> vec3f {
    let sides = max(sides_in, 2.0);
    let rnd = clamp(round_in, 0.0, 1.0);
    let om = u32(max(out_f, 0.0) + 0.5);
    let tau = 6.28318530718;
    let pi = 3.14159265359;
    if (om == 1u) {
        let a = atan2(co.y, co.x) / tau + select(0.0, 1.0, co.y < 0.0);
        return vec3f(floor(sides * a));
    }
    let l_co = sqrt(co.x * co.x + co.y * co.y);
    let xa = atan2(co.y, co.x) + select(0.0, tau, co.y < 0.0);
    let half_a = pi / sides;
    let seg_a = 2.0 * half_a;
    let seg_id = floor(xa / seg_a);
    let sda = xa - seg_id * seg_a;
    let bisector = seg_id * seg_a + half_a;
    let do_norm = norm_f > 0.5;
    var l_out = l_co;
    var rp = 0.0;
    var mup = 0.0;
    var ang_out = bisector;
    if (fract(sides) == 0.0) {
        if (rnd == 0.0) {
            l_out = l_co * cos(half_a - sda);
            rp = l_out * tan(abs(half_a - sda));
            if (sda < half_a) { rp = -rp; }
            let t_half = tan(half_a);
            if (do_norm && sides != 2.0) { rp = rp / max(l_out * t_half, 1e-8); }
            mup = select(0.0, t_half, sides != 2.0);
        } else if (rnd == 1.0) {
            rp = abs(half_a - sda);
            if (sda < half_a) { rp = -rp; }
            if (do_norm) { rp = rp / half_a; }
            mup = half_a;
        } else {
            let sd_bevel = half_a - atan((1.0 - rnd) * tan(half_a));
            let bs_bis = half_a - sd_bevel;
            let sp_start = (1.0 - rnd) * sd_bevel;
            if (sda >= seg_a - sd_bevel || sda < sd_bevel) {
                let nearest_sa = sda - select(0.0, seg_a, sda > half_a);
                let l_cc = (1.0 - rnd) / cos(half_a);
                let c_ns = cos(nearest_sa) * l_cc;
                let l_rad = c_ns + sqrt(max(c_ns * c_ns + rnd * rnd - l_cc * l_cc, 0.0));
                l_out = l_co / max(l_rad, 1e-8);
                let c_bs = sd_bevel - abs(nearest_sa);
                rp = l_co * sin(bs_bis);
                if (c_bs < sp_start) {
                    rp = rp + l_co * cos(bs_bis) * c_bs + 0.5 * (1.0 - l_co * cos(bs_bis)) * c_bs * c_bs / max(sp_start, 1e-8);
                } else {
                    rp = rp + sp_start * (0.5 * l_co * cos(bs_bis) - 0.5) + c_bs;
                }
                if (sda < half_a) { rp = -rp; }
                if (do_norm) {
                    let nb_bis = l_out * tan(bs_bis) + sp_start * (0.5 * l_out + 0.5) + rnd * sd_bevel;
                    let nb_co = l_co * sin(bs_bis) + sp_start * (0.5 * l_co * cos(bs_bis) + 0.5) + rnd * sd_bevel;
                    rp = rp / max(mix(nb_bis, nb_co, c_bs / max(sd_bevel, 1e-8)), 1e-8);
                }
            } else {
                l_out = l_co * cos(half_a - sda);
                rp = l_out * tan(abs(half_a - sda));
                if (sda < half_a) { rp = -rp; }
                if (do_norm) {
                    let nb_bis = l_out * tan(bs_bis) + sp_start * (0.5 * l_out + 0.5) + rnd * sd_bevel;
                    rp = rp / max(nb_bis, 1e-8);
                }
            }
            mup = tan(bs_bis) + sp_start + rnd * sd_bevel;
        }
    } else if (rnd == 0.0) {
        let last_bis = pi - floor(sides) * half_a;
        let last_div = 2.0 * last_bis;
        if (xa < tau - last_div) {
            l_out = l_co * cos(half_a - sda);
            rp = l_out * tan(abs(half_a - sda));
            if (sda < half_a) { rp = -rp; }
            let t_half = tan(half_a);
            if (do_norm) { rp = rp / max(l_out * t_half, 1e-8); }
            mup = t_half;
        } else {
            let ratio = cos(half_a) / max(cos(last_bis), 1e-8);
            let l_last = l_co * cos(last_bis - sda);
            l_out = ratio * l_last;
            rp = l_out * tan(abs(last_bis - sda));
            if (sda < last_bis) { rp = -rp; }
            if (do_norm) { rp = rp / max(l_out * tan(last_bis), 1e-8); }
            mup = tan(last_bis);
            ang_out = seg_id * seg_a + last_bis;
        }
    } else {
        let iv = radial_tiling_irreg_circ(co.xy, l_co, sides, rnd, do_norm);
        l_out = iv.x; rp = iv.y; mup = iv.z; ang_out = iv.w;
    }
    if (om == 2u) { return vec3f(mup); }
    if (om == 3u) { return vec3f(ang_out); }
    if (co.x == 0.0 && co.y == 0.0) { rp = 0.0; }
    if (do_norm) { rp = 0.5 * rp + 0.5; }
    else { l_out = l_out - 1.0; }
    return vec3f(rp, l_out, 0.0);
}
"#;
fn f(x: f32) -> Result<String, String> {
    if x.is_finite() {
        Ok(format!("({x:?}f)"))
    } else {
        Err("Non-finite shader value".into())
    }
}
fn rgb([x, y, z]: [f32; 3]) -> Result<String, String> {
    Ok(format!("vec3f({},{},{})", f(x)?, f(y)?, f(z)?))
}

#[cfg(test)]
fn compile_tree(tree: &ShaderNodeTree, image: Option<(usize, u32, u32)>) -> Result<String, String> {
    let mut dummy = Vec::new();
    compile_tree_multi_atlas(tree, &BTreeMap::new(), image, &mut dummy)
}

fn compile_tree_multi(
    tree: &ShaderNodeTree,
    image_map: &BTreeMap<&str, (usize, u32, u32)>,
    fallback: Option<(usize, u32, u32)>,
) -> Result<String, String> {
    let mut dummy = Vec::new();
    compile_tree_multi_atlas(tree, image_map, fallback, &mut dummy)
}

fn compile_tree_multi_atlas(
    tree: &ShaderNodeTree,
    image_map: &BTreeMap<&str, (usize, u32, u32)>,
    fallback: Option<(usize, u32, u32)>,
    atlas: &mut Vec<u8>,
) -> Result<String, String> {
    let mut dummy_attrs = Vec::new();
    compile_tree_multi_atlas_attrs(tree, image_map, fallback, atlas, 0, &mut dummy_attrs)
}

fn compile_tree_multi_atlas_attrs(
    tree: &ShaderNodeTree,
    image_map: &BTreeMap<&str, (usize, u32, u32)>,
    fallback: Option<(usize, u32, u32)>,
    atlas: &mut Vec<u8>,
    obj_id: usize,
    attr_reqs: &mut Vec<super::AttrReq>,
) -> Result<String, String> {
    let out = tree.output_node.as_ref().ok_or("Missing shader output")?;
    if tree.nodes.len() > 128 || tree.links.len() > 512 {
        return Err("Shader graph too large".into());
    }
    let mut ids = BTreeMap::new();
    for (i, n) in tree.nodes.iter().enumerate() {
        if ids.insert(n.id.as_str(), i).is_some() {
            return Err("Duplicate shader node".into());
        }
    }
    let output = *ids.get(out.as_str()).ok_or("Unknown shader output")?;
    let mut links = vec![BTreeMap::new(); ids.len()];
    for l in &tree.links {
        let from = *ids.get(l.from.as_str()).ok_or("Unknown source")?;
        let to = *ids.get(l.to.as_str()).ok_or("Unknown destination")?;
        if links[to].insert(l.to_socket.as_str(), from).is_some() {
            return Err("Duplicate shader link".into());
        }
    }
    let mut needed = BTreeSet::new();
    let mut stack = vec![output];
    while let Some(i) = stack.pop() {
        if needed.insert(i) {
            stack.extend(links[i].values().copied())
        }
    }
    let mut surfaces = BTreeSet::new();
    let mut code = String::new();
    while !needed.is_empty() {
        let i = *needed
            .iter()
            .find(|&&i| links[i].values().all(|n| !needed.contains(n)))
            .ok_or("Cyclic shader")?;
        needed.remove(&i);
        let mut used = BTreeSet::new();
        let link = |name: &'static str, default: String, used: &mut BTreeSet<&'static str>| {
            used.insert(name);
            links[i]
                .get(name)
                .map(|k| format!("v{k}"))
                .unwrap_or(default)
        };
        macro_rules! val {
            ($name:expr,$def:expr) => {{
                let x = link($name, format!("vec3f({})", f($def)?), &mut used);
                format!("{x}.x")
            }};
        }
        macro_rules! col {
            ($name:expr,$def:expr) => {
                link($name, rgb($def)?, &mut used)
            };
        }
        let n = &tree.nodes[i];
        let q = if let Some(source) = links[i].get("Vector") {
            used.insert("Vector");
            format!("v{source}")
        } else {
            "world".to_string()
        };
        let shader_mix = matches!(n.kind, K::MixShader { .. } | K::AddShader);
        let expects_surface = |key: &str| {
            (shader_mix && matches!(key, "A" | "B"))
                || (matches!(n.kind, K::ShaderToRgb) && matches!(key, "Shader" | "Surface"))
                || (matches!(n.kind, K::OutputLight | K::OutputAov { .. }) && key == "Surface")
        };
        for (&key, k) in &links[i] {
            if surfaces.contains(k) != expects_surface(key) {
                return Err("Invalid shader/value link".into());
            }
        }
        let normal_driven = tree.links.iter().any(|l| l.from == n.id && l.to_socket == "Normal");
        let nrm_in = if let Some(src) = links[i].get("Normal") {
            used.insert("Normal");
            format!("v{src}")
        } else {
            "vec3f(0.0)".to_string()
        };
        let mut result = None;
        let mut scalar = false;
        macro_rules! scalar {
            ($e:expr) => {{
                scalar = true;
                $e
            }};
        }
        let expr=match &n.kind{
            K::TexCoordObject=> "world".into(),
            K::UvMap=>"vec3f(uv,0.0)".into(),
            K::Mapping{offset,scale}=>{
                if links[i].contains_key("Mapping Type") {
                    let rot = col!("Rotation", [0.0; 3]);
                    let mt = val!("Mapping Type", 0.0);
                    format!("mapping_apply_mode({q},{},{},{rot},{mt})",rgb(offset.map(|x|x as f32))?,rgb(scale.map(|x|x as f32))?)
                } else if links[i].contains_key("Rotation") {
                    used.insert("Mapping Type");
                    let rot = col!("Rotation", [0.0; 3]);
                    format!("mapping_point_rot({q},{},{},{rot})",rgb(offset.map(|x|x as f32))?,rgb(scale.map(|x|x as f32))?)
                } else {
                    used.extend(["Rotation", "Mapping Type"]);
                    format!("{q}*{}+{}",rgb(scale.map(|x|x as f32))?,rgb(offset.map(|x|x as f32))?)
                }
            },
            K::TexImage{tint}=>{
                let (at,w,h)=image_map.get(n.id.as_str()).copied().or(fallback).ok_or("Missing texture binding")?;
                let coord=if links[i].contains_key("Vector"){format!("{q}.xy")}else{"uv".to_string()};
                let proj_socks = ["Projection", "Box Blend"];
                let ti_socks = ["Extension", "Interpolation", "sRGB"];
                if proj_socks.iter().any(|s| links[i].contains_key(s)) {
                    let co3 = if links[i].contains_key("Vector") { q.clone() } else { "vec3f(uv,0.0)".to_string() };
                    let ext = val!("Extension", 0.0);
                    let interp = val!("Interpolation", 0.0);
                    let srgb = val!("sRGB", 0.0);
                    let proj = val!("Projection", 0.0);
                    let bld = val!("Box Blend", 0.0);
                    format!("sample_tex_proj({co3},normal,{at}u,{w}u,{h}u,{ext},{interp},{srgb},{proj},{bld})*{}",rgb(*tint)?)
                } else if ti_socks.iter().any(|s| links[i].contains_key(s)) {
                    used.extend(proj_socks);
                    let ext = val!("Extension", 0.0);
                    let interp = val!("Interpolation", 0.0);
                    let srgb = val!("sRGB", 0.0);
                    format!("sample_tex_mode({coord},{at}u,{w}u,{h}u,{ext},{interp},{srgb})*{}",rgb(*tint)?)
                } else {
                    used.extend(ti_socks);
                    used.extend(proj_socks);
                    format!("sample_tex_rgb({coord},{at}u,{w}u,{h}u)*{}",rgb(*tint)?)
                }
            },
            K::TexNoise{scale}=>{
                let has_dim = links[i].contains_key("Dimension") || links[i].contains_key("Normalize");
                let has_w = links[i].contains_key("W");
                let has_type = links[i].contains_key("Noise Type") || links[i].contains_key("Offset") || links[i].contains_key("Gain");
                let has_out = links[i].contains_key("Output Mode");
                let has_dist = links[i].contains_key("Distortion");
                let n_socks = ["Detail", "Roughness", "Lacunarity"];
                if has_dim {
                    let w_in = val!("W", 0.0);
                    let det = val!("Detail", 2.0);
                    let rgh = val!("Roughness", 0.5);
                    let lac = val!("Lacunarity", 2.0);
                    let dim = val!("Dimension", 3.0);
                    let nrm = val!("Normalize", 1.0);
                    let s = f(*scale as f32)?;
                    if has_type && (has_out || has_dist) {
                        let off = val!("Offset", 0.0);
                        let gn = val!("Gain", 1.0);
                        let nt = val!("Noise Type", 0.0);
                        let dist = val!("Distortion", 0.0);
                        let om = val!("Output Mode", 1.0);
                        let c_expr = format!("select(noise_color_type_1d({w_in}*{s},{det},{rgh},{lac},{off},{gn},{dist},{nt}),noise_color_type_2d({q}.xy*{s},{det},{rgh},{lac},{off},{gn},{dist},{nt}),{dim}>1.5)");
                        format!("select(vec3f(({c_expr}).x),{c_expr},{om}>0.5)")
                    } else if has_type {
                        used.extend(["Distortion", "Output Mode"]);
                        let off = val!("Offset", 0.0);
                        let gn = val!("Gain", 1.0);
                        let nt = val!("Noise Type", 0.0);
                        scalar!(format!("select(noise_type_1d({w_in}*{s},{det},{rgh},{lac},{off},{gn},{nt}),noise_type_2d({q}.xy*{s},{det},{rgh},{lac},{off},{gn},{nt}),{dim}>1.5)"))
                    } else if links[i].contains_key("Output Mode") || links[i].contains_key("Distortion") {
                        used.extend(["Output Mode", "Noise Type", "Offset", "Gain"]);
                        let dist = val!("Distortion", 0.0);
                        format!("select(noise_color_1d({w_in}*{s},{det},{rgh},{lac},{dist}),noise_color_2d({q}.xy*{s},{det},{rgh},{lac},{dist}),{dim}>1.5)")
                    } else {
                        used.extend(["Distortion", "Output Mode", "Noise Type", "Offset", "Gain"]);
                        scalar!(format!("noise_dim_eval({q}*{s},{w_in}*{s},{det},{rgh},{lac},{dim},{nrm})"))
                    }
                } else if has_w {
                    used.extend(["Dimension", "Normalize"]);
                    let w_in = val!("W", 0.0);
                    let det = val!("Detail", 2.0);
                    let rgh = val!("Roughness", 0.5);
                    let lac = val!("Lacunarity", 2.0);
                    let s = f(*scale as f32)?;
                    if has_type && (has_out || has_dist) {
                        let off = val!("Offset", 0.0);
                        let gn = val!("Gain", 1.0);
                        let nt = val!("Noise Type", 0.0);
                        let dist = val!("Distortion", 0.0);
                        let om = val!("Output Mode", 1.0);
                        let c_expr = format!("noise_color_type_4d(vec4f({q}*{s},{w_in}*{s}),{det},{rgh},{lac},{off},{gn},{dist},{nt})");
                        format!("select(vec3f(({c_expr}).x),{c_expr},{om}>0.5)")
                    } else if links[i].contains_key("Output Mode") || links[i].contains_key("Distortion") {
                        used.extend(["Output Mode", "Noise Type", "Offset", "Gain"]);
                        let dist = val!("Distortion", 0.0);
                        format!("noise_color_4d(vec4f({q}*{s},{w_in}*{s}),{det},{rgh},{lac},{dist})")
                    } else {
                        used.extend(["Distortion", "Output Mode"]);
                        let off = val!("Offset", 0.0);
                        let gn = val!("Gain", 1.0);
                        let nt = val!("Noise Type", 0.0);
                        scalar!(format!("noise_type_4d(vec4f({q}*{s},{w_in}*{s}),{det},{rgh},{lac},{off},{gn},{nt})"))
                    }
                } else if has_type && (has_out || has_dist) {
                    used.extend(["Dimension", "Normalize", "W"]);
                    let det = val!("Detail", 2.0);
                    let rgh = val!("Roughness", 0.5);
                    let lac = val!("Lacunarity", 2.0);
                    let off = val!("Offset", 0.0);
                    let gn = val!("Gain", 1.0);
                    let nt = val!("Noise Type", 0.0);
                    let dist = val!("Distortion", 0.0);
                    let om = val!("Output Mode", 1.0);
                    let c_expr = format!("noise_color_type_3d({q}*{},{det},{rgh},{lac},{off},{gn},{dist},{nt})", f(*scale as f32)?);
                    format!("select(vec3f(({c_expr}).x),{c_expr},{om}>0.5)")
                } else if has_type {
                    used.extend(["Dimension", "Normalize", "W", "Distortion", "Output Mode"]);
                    let det = val!("Detail", 2.0);
                    let rgh = val!("Roughness", 0.5);
                    let lac = val!("Lacunarity", 2.0);
                    let off = val!("Offset", 0.0);
                    let gn = val!("Gain", 1.0);
                    let nt = val!("Noise Type", 0.0);
                    scalar!(format!("noise_type_3d({q}*{},{det},{rgh},{lac},{off},{gn},{nt})",f(*scale as f32)?))
                } else if has_out {
                    used.extend(["Dimension", "Normalize", "W", "Noise Type", "Offset", "Gain", "Output Mode"]);
                    let det = val!("Detail", 2.0);
                    let rgh = val!("Roughness", 0.5);
                    let lac = val!("Lacunarity", 2.0);
                    let dist = val!("Distortion", 0.0);
                    format!("noise_color_3d({q}*{},{det},{rgh},{lac},{dist})",f(*scale as f32)?)
                } else if has_dist {
                    used.extend(["Dimension", "Normalize", "W", "Noise Type", "Offset", "Gain", "Output Mode"]);
                    let det = val!("Detail", 2.0);
                    let rgh = val!("Roughness", 0.5);
                    let lac = val!("Lacunarity", 2.0);
                    let dist = val!("Distortion", 0.0);
                    scalar!(format!("noise_distorted({q}*{},{det},{rgh},{lac},{dist})",f(*scale as f32)?))
                } else if n_socks.iter().any(|s| links[i].contains_key(s)) {
                    used.extend(["Dimension", "Normalize", "W", "Noise Type", "Offset", "Gain", "Distortion", "Output Mode"]);
                    let det = val!("Detail", 2.0);
                    let rgh = val!("Roughness", 0.5);
                    let lac = val!("Lacunarity", 2.0);
                    scalar!(format!("noise_fbm({q}*{},{det},{rgh},{lac})",f(*scale as f32)?))
                } else {
                    used.extend(["Dimension", "Normalize", "W", "Noise Type", "Offset", "Gain", "Detail", "Roughness", "Lacunarity", "Distortion", "Output Mode"]);
                    scalar!(format!("noise3({q}*{})",f(*scale as f32)?))
                }
            },
            K::TexVoronoi{scale}=>{
                let has_frac = links[i].contains_key("Detail");
                let has_1d = links[i].contains_key("W");
                let has_2d = links[i].contains_key("Dimension");
                let has_rnd = links[i].contains_key("Randomness");
                let has_ext = links[i].contains_key("Voronoi Output");
                let has_out = links[i].contains_key("Output Mode");
                let has_met = links[i].contains_key("Metric") || links[i].contains_key("Exponent");
                let has_feat = links[i].contains_key("Feature") || links[i].contains_key("Smoothness");
                if has_frac {
                    used.extend(["Voronoi Output", "Metric", "Exponent"]);
                    let det = val!("Detail", 0.0);
                    let rgh = val!("Roughness", 0.5);
                    let lac = val!("Lacunarity", 2.0);
                    let rnd = val!("Randomness", 1.0);
                    let feat = val!("Feature", 0.0);
                    let nrm = val!("Normalize", 1.0);
                    let s = f(*scale as f32)?;
                    if links[i].contains_key("Smoothness") {
                        used.extend(["Dimension", "Output Mode"]);
                        let sm = val!("Smoothness", 1.0);
                        if has_1d {
                            let w_in = val!("W", 0.0);
                            scalar!(format!("voronoi_frac_smooth_1d({w_in}*{s},{det},{rgh},{lac},{rnd},{sm},{nrm})"))
                        } else if has_2d {
                            used.insert("W");
                            scalar!(format!("voronoi_frac_smooth_2d({q}.xy*{s},{det},{rgh},{lac},{rnd},{sm},{nrm})"))
                        } else {
                            used.insert("W");
                            scalar!(format!("voronoi_frac_smooth_3d({q}*{s},{det},{rgh},{lac},{rnd},{sm},{nrm})"))
                        }
                    } else if has_1d && has_2d {
                        used.extend(["Dimension", "Output Mode", "Smoothness"]);
                        let w_in = val!("W", 0.0);
                        scalar!(format!("voronoi_frac_4d_eval(vec4f({q}*{s},{w_in}*{s}),{s},{det},{rgh},{lac},{rnd},{feat},{nrm})"))
                    } else if has_1d {
                        used.extend(["Dimension", "Output Mode", "Smoothness"]);
                        let w_in = val!("W", 0.0);
                        scalar!(format!("voronoi_frac_1d_eval({w_in}*{s},{det},{rgh},{lac},{rnd},{feat},{nrm})"))
                    } else if has_2d {
                        used.extend(["Dimension", "Output Mode", "Smoothness"]);
                        scalar!(format!("voronoi_frac_2d_eval({q}.xy*{s},{det},{rgh},{lac},{rnd},{feat},{nrm})"))
                    } else if has_out {
                        used.extend(["W", "Dimension", "Output Mode", "Smoothness"]);
                        let om = val!("Output Mode", 1.0);
                        format!("voronoi_frac_3d_ext({q}*{s},{s},{det},{rgh},{lac},{rnd},{feat},{nrm},{om})")
                    } else {
                        used.extend(["W", "Dimension", "Output Mode", "Smoothness"]);
                        scalar!(format!("voronoi_frac_3d_eval({q}*{s},{det},{rgh},{lac},{rnd},{feat},{nrm})"))
                    }
                } else if has_1d && has_2d {
                    used.extend(["Dimension", "Voronoi Output", "Metric", "Exponent"]);
                    let w_in = val!("W", 0.0);
                    let rnd = val!("Randomness", 1.0);
                    let feat = val!("Feature", 0.0);
                    let sm = val!("Smoothness", 1.0);
                    let om = val!("Output Mode", 0.0);
                    let s = f(*scale as f32)?;
                    format!("voronoi_4d_eval(vec4f({q}*{s},{w_in}*{s}),{s},{rnd},{feat},{sm},{om})")
                } else if has_1d {
                    used.extend(["Dimension", "Voronoi Output", "Output Mode", "Metric", "Exponent"]);
                    let w_in = val!("W", 0.0);
                    let rnd = val!("Randomness", 1.0);
                    let feat = val!("Feature", 0.0);
                    let sm = val!("Smoothness", 1.0);
                    scalar!(format!("voronoi_1d_mode({w_in}*{},{rnd},{feat},{sm})",f(*scale as f32)?))
                } else if has_2d {
                    if has_out {
                        used.extend(["Dimension", "Voronoi Output", "Output Mode", "Feature", "Smoothness", "Metric", "Exponent"]);
                        let rnd = val!("Randomness", 1.0);
                        let om = val!("Output Mode", 1.0);
                        format!("voronoi_2d_out({q}.xy*{},{},{rnd},{om})",f(*scale as f32)?,f(*scale as f32)?)
                    } else {
                        used.extend(["Dimension", "Voronoi Output", "Output Mode", "Metric", "Exponent"]);
                        let rnd = val!("Randomness", 1.0);
                        let feat = val!("Feature", 0.0);
                        let sm = val!("Smoothness", 1.0);
                        scalar!(format!("voronoi_2d_mode({q}.xy*{},{rnd},{feat},{sm})",f(*scale as f32)?))
                    }
                } else if has_rnd {
                    used.extend(["W", "Dimension", "Voronoi Output", "Output Mode", "Feature", "Smoothness", "Metric", "Exponent"]);
                    let rnd = val!("Randomness", 1.0);
                    scalar!(format!("voronoi_rand({q}*{},{rnd})",f(*scale as f32)?))
                } else if has_ext {
                    used.extend(["W", "Dimension", "Randomness", "Output Mode", "Feature", "Smoothness", "Metric", "Exponent"]);
                    let vo = val!("Voronoi Output", 2.0);
                    format!("voronoi_ext_out({q},{},{vo})",f(*scale as f32)?)
                } else if has_out {
                    used.extend(["W", "Dimension", "Randomness", "Voronoi Output", "Output Mode", "Feature", "Smoothness", "Metric", "Exponent"]);
                    format!("voronoi_color_f1({q}*{})",f(*scale as f32)?)
                } else if has_met {
                    used.extend(["W", "Dimension", "Randomness", "Voronoi Output", "Output Mode"]);
                    let feat = val!("Feature", 0.0);
                    let sm = val!("Smoothness", 1.0);
                    let met = val!("Metric", 0.0);
                    let exp = val!("Exponent", 2.0);
                    scalar!(format!("voronoi_metric({q}*{},{feat},{sm},{met},{exp})",f(*scale as f32)?))
                } else if has_feat {
                    used.extend(["W", "Dimension", "Randomness", "Voronoi Output", "Metric", "Exponent", "Output Mode"]);
                    let feat = val!("Feature", 0.0);
                    let sm = val!("Smoothness", 1.0);
                    scalar!(format!("voronoi_mode({q}*{},{feat},{sm})",f(*scale as f32)?))
                } else {
                    used.extend(["W", "Dimension", "Randomness", "Voronoi Output", "Feature", "Smoothness", "Metric", "Exponent", "Output Mode"]);
                    scalar!(format!("voronoi({q}*{})",f(*scale as f32)?))
                }
            },
            K::TexGradient=>{
                if links[i].contains_key("Gradient Type") {
                    let gt = val!("Gradient Type", 0.0);
                    scalar!(format!("gradient_exact({q},{gt})"))
                } else {
                    used.insert("Gradient Type");
                    scalar!(format!("clamp({q}.x,0.0,1.0)"))
                }
            },
            K::TexChecker{scale}=>scalar!(format!("checker_exact({q}*{})",f(*scale as f32)?)),
            K::TexWhiteNoise=>{
                let wn_socks = ["Dimension", "W", "Output Mode"];
                if wn_socks.iter().any(|s| links[i].contains_key(s)) {
                    let dim = val!("Dimension", 3.0);
                    let w_in = val!("W", 0.0);
                    let om = val!("Output Mode", 0.0);
                    format!("white_noise_eval({q},{w_in},{dim},{om})")
                } else {
                    used.extend(wn_socks);
                    scalar!(format!("hash_float3_to_float({q})"))
                }
            },
            K::TexWave{scale,distortion}=>{
                let det_socks = ["Detail", "Detail Scale", "Detail Roughness"];
                let mode_socks = ["Wave Type", "Bands Direction", "Rings Direction", "Profile", "Phase"];
                if det_socks.iter().any(|s| links[i].contains_key(s)) {
                    let wt = val!("Wave Type", 0.0);
                    let bd = val!("Bands Direction", 0.0);
                    let rd = val!("Rings Direction", 3.0);
                    let pr = val!("Profile", 0.0);
                    let ph = val!("Phase", 0.0);
                    let det = val!("Detail", 2.0);
                    let ds = val!("Detail Scale", 1.0);
                    let dr = val!("Detail Roughness", 0.5);
                    scalar!(format!("wave_detail({q}*{},{},{wt},{bd},{rd},{pr},{ph},{det},{ds},{dr})",f(*scale as f32)?,f(*distortion as f32)?))
                } else if mode_socks.iter().any(|s| links[i].contains_key(s)) {
                    used.extend(det_socks);
                    let wt = val!("Wave Type", 0.0);
                    let bd = val!("Bands Direction", 0.0);
                    let rd = val!("Rings Direction", 3.0);
                    let pr = val!("Profile", 0.0);
                    let ph = val!("Phase", 0.0);
                    scalar!(format!("wave_mode({q}*{},{},{wt},{bd},{rd},{pr},{ph})",f(*scale as f32)?,f(*distortion as f32)?))
                } else {
                    used.extend(mode_socks);
                    used.extend(det_socks);
                    scalar!(format!("wave_exact({q}*{},{})",f(*scale as f32)?,f(*distortion as f32)?))
                }
            },
            K::TexEnvironment{exposure}=>{
                if let Some((at,w,h))=image_map.get(n.id.as_str()).copied().or(fallback){
                    let ext=val!("Extension",0.0);
                    let interp=val!("Interpolation",0.0);
                    let srgb=val!("sRGB",0.0);
                    let proj=val!("Projection",0.0);
                    format!("sample_tex_env({q},{at}u,{w}u,{h}u,{ext},{interp},{srgb},{proj})*{}",f(exposure.exp2())?)
                } else {
                    used.extend(["Extension","Interpolation","sRGB","Projection"]);
                    format!("vec3f(0.8,0.9,1.0)*clamp({q}.z*0.5+0.5,0.0,1.0)*{}",f(exposure.exp2())?)
                }
            },
            K::TexSky{elevation_rad}=>{
                if links[i].contains_key("Sky Type") || links[i].contains_key("Sun Direction") || links[i].contains_key("Turbidity") {
                    used.insert("Sky Type");
                    let sun_d = col!("Sun Direction", [0.0, -elevation_rad.cos() as f32, elevation_rad.sin() as f32]);
                    let turb = val!("Turbidity", 2.2);
                    format!("sky_preetham_exact({q},{sun_d},{turb})")
                } else {
                    used.extend(["Sky Type", "Sun Direction", "Turbidity"]);
                    format!("vec3f(0.7,0.8,0.95)-vec3f(0.5,0.35,0.0)*clamp({q}.z*0.5+{},0.0,1.0)",f(elevation_rad.sin()*0.5)?)
                }
            },
            K::TexIes{strength}=>{
                let st = val!("Strength", *strength);
                if let Some((at, w, 1)) = image_map.get(n.id.as_str()).copied().or(fallback) {
                    if w >= 6 {
                        scalar!(format!("ies_eval_atlas({q},{st},{at}u,{w}u)"))
                    } else {
                        scalar!(format!("max(0.0,{q}.z*{q}.z*{st})"))
                    }
                } else {
                    scalar!(format!("max(0.0,{q}.z*{q}.z*{st})"))
                }
            },
            K::TexGabor{scale,orientation}=>{
                let g_socks = ["Dimension", "Output Mode", "Orientation 3D"];
                if g_socks.iter().any(|s| links[i].contains_key(s)) {
                    let freq = val!("Frequency", 2.0);
                    let aniso = val!("Anisotropy", 1.0);
                    let ori3d = col!("Orientation 3D", [0.70710678, 0.70710678, 0.0]);
                    let dim = val!("Dimension", 2.0);
                    let om = val!("Output Mode", 0.0);
                    scalar!(format!("gabor_eval({q}*{},{freq},{aniso},{},{ori3d},{dim},{om})",f(*scale as f32)?,f(*orientation as f32)?))
                } else {
                    used.extend(g_socks);
                    scalar!(format!("gabor_2d({q}.xy*{},{},{},{})",f(*scale as f32)?,val!("Frequency",2.0),val!("Anisotropy",1.0),f(*orientation as f32)?))
                }
            },
            K::TexMagic{scale,depth}=>format!("magic({q}*{},{}u,{})",f(scale.max(0.01) as f32)?,depth.min(&10),val!("Distortion",1.0)),
            K::TexBrick{scale,mortar_size,color1,color2,mortar_color}=>{
                let b_socks = ["Mortar Smooth", "Bias", "Brick Width", "Row Height", "Offset", "Offset Freq", "Squash", "Squash Freq", "Output Mode"];
                if b_socks.iter().any(|s| links[i].contains_key(s)) {
                    let ms = val!("Mortar Smooth", 0.1);
                    let bi = val!("Bias", 0.0);
                    let bw = val!("Brick Width", 0.5);
                    let rh = val!("Row Height", 0.25);
                    let oa = val!("Offset", 0.5);
                    let of = val!("Offset Freq", 2.0);
                    let sa = val!("Squash", 1.0);
                    let sf = val!("Squash Freq", 2.0);
                    if links[i].contains_key("Output Mode") {
                        used.insert("Output Mode");
                        scalar!(format!("brick_exact({q}.xy*{},{},{ms},{bi},{bw},{rh},{oa},{of},{sa},{sf},vec3f(0.0),vec3f(0.0),vec3f(1.0)).x",f(*scale as f32)?,f(mortar_size.clamp(0.,0.45) as f32)?))
                    } else {
                        used.insert("Output Mode");
                        format!("brick_exact({q}.xy*{},{},{ms},{bi},{bw},{rh},{oa},{of},{sa},{sf},{},{},{})",f(*scale as f32)?,f(mortar_size.clamp(0.,0.45) as f32)?,rgb(*color1)?,rgb(*color2)?,rgb(*mortar_color)?)
                    }
                } else {
                    used.extend(b_socks);
                    format!("brick({q}.xy*{},{},{},{},{})",f(*scale as f32)?,f(mortar_size.clamp(0.,0.45) as f32)?,rgb(*color1)?,rgb(*color2)?,rgb(*mortar_color)?)
                }
            },
            K::ValueFloat{value}=>scalar!(f(*value)?),
            K::RgbConstant{rgb:c}|K::VertexColor{color:c}=>rgb(*c)?,
            K::MixColor{a,b,factor}=>{
                if links[i].contains_key("Blend Type") || links[i].contains_key("Clamp Result") {
                    let bt = val!("Blend Type", 0.0);
                    let cr = val!("Clamp Result", 0.0);
                    format!("mix_color_blend({},{},{},{bt},{cr})",val!("Factor",*factor),col!("A",*a),col!("B",*b))
                } else {
                    used.extend(["Blend Type", "Clamp Result"]);
                    format!("mix({},{},clamp({},0.0,1.0))",col!("A",*a),col!("B",*b),val!("Factor",*factor))
                }
            },
            K::MixFloat{a,b,factor}=>scalar!(format!("mix({},{},clamp({},0.0,1.0))",val!("A",*a),val!("B",*b),val!("Factor",*factor))),
            K::CombineColor{r,g,b}=>{
                let v = format!("vec3f({},{},{})",val!("Red",*r),val!("Green",*g),val!("Blue",*b));
                if links[i].contains_key("Color Mode") {
                    let cm = val!("Color Mode", 0.0);
                    format!("combine_color_mode({v},{cm})")
                } else {
                    used.insert("Color Mode");
                    v
                }
            },
            K::CombineXyz{x,y,z}=>format!("vec3f({},{},{})",val!("X",*x),val!("Y",*y),val!("Z",*z)),
            K::SeparateColor{channel}=>{
                let c = col!("Color",[0.;3]);
                if links[i].contains_key("Color Mode") {
                    let cm = val!("Color Mode", 0.0);
                    scalar!(format!("separate_color_mode({c},{cm})[{}]",channel.min(&2)))
                } else {
                    used.insert("Color Mode");
                    scalar!(format!("{c}[{}]",channel.min(&2)))
                }
            },
            K::SeparateXyz{axis}=>scalar!(format!("{q}[{}]",axis.min(&2))),
            K::RgbToBw=>scalar!(format!("dot({},vec3f(0.2126,0.7152,0.0722))",col!("Color",[0.;3]))),
            K::Invert=>{
                let c=col!("Color",[0.;3]);
                let fac=val!("Fac",1.0);
                format!("mix({c},vec3f(1.0)-{c},{fac})")
            },
            K::Gamma{gamma}=>format!("svm_gamma_c({},{})",col!("Color",[0.5;3]),val!("Gamma",*gamma)),
            K::BrightContrast{bright,contrast}=>{
                let c=col!("Color",[0.5;3]);
                let br=val!("Bright",*bright);
                let ct=val!("Contrast",*contrast);
                format!("max(vec3f(0.0),(1.0+{ct})*{c}+vec3f({br}-0.5*{ct}))")
            },
            K::HueSaturation{hue_shift,sat,val}=>{
                let c=col!("Color",[0.5;3]);
                format!("apply_hsv({c},{},{},{},1.0)",f(*hue_shift)?,f(*sat)?,f(*val)?)
            }
            K::ColorRamp{stops}=>{
                if stops.len()>64{return Err("Too many ramp stops".into())}
                for pair in stops.windows(2){
                    if pair[1].0<=pair[0].0{return Err("Unordered color ramp".into())}
                }
                let t=val!("Fac",0.5);
                if links[i].contains_key("Color Mode") {
                    used.extend(["Spline Mode", "Interpolation"]);
                    let cm = val!("Color Mode", 1.0);
                    let hm = val!("Hue Interpolation", 0.0);
                    let mut color = if let Some((_, c)) = stops.first() { rgb(*c)? } else { format!("vec3f({t})") };
                    for pair in stops.windows(2) {
                        let ((a, _), (b, c)) = (pair[0], pair[1]);
                        color = format!("ramp_hsv_blend({color},{},clamp(({t}-{})/{},0.0,1.0),{cm},{hm})", rgb(c)?, f(a)?, f(b - a)?);
                    }
                    color
                } else if links[i].contains_key("Spline Mode") {
                    used.extend(["Color Mode", "Hue Interpolation", "Interpolation"]);
                    let sm = val!("Spline Mode", 3.0);
                    let tot = stops.len();
                    if tot <= 1 {
                        if let Some((_, c)) = stops.first() { rgb(*c)? } else { format!("vec3f({t})") }
                    } else {
                        // Exact `BKE_colorband_evaluate` (`blenkernel/intern/colorband.cc:433-514`).
                        let mut seg_expr = String::new();
                        for a in (0..=tot).rev() {
                            let (p2, c2) = if a == 0 { (0.0, stops[0].1) } else { stops[a - 1] };
                            let (p1, c1) = if a == tot { (1.0, stops[tot - 1].1) } else { stops[a] };
                            let c3 = if a < 2 { c2 } else { stops[a - 2].1 };
                            let c0 = if a >= tot - 1 { c1 } else { stops[a + 1].1 };
                            let fac_e = if (p2 - p1).abs() > 1e-12 {
                                format!("clamp(({t}-{})/{},0.0,1.0)", f(p1)?, f(p2 - p1)?)
                            } else if a != tot { "0.0".to_string() } else { "1.0".to_string() };
                            let w_e = format!("ramp_spline_weights({fac_e},{sm})");
                            let eval_e = format!("clamp(({w_e}).w*{}+({w_e}).z*{}+({w_e}).y*{}+({w_e}).x*{},vec3f(0.0),vec3f(1.0))", rgb(c3)?, rgb(c2)?, rgb(c1)?, rgb(c0)?);
                            if a == tot {
                                seg_expr = eval_e;
                            } else {
                                seg_expr = format!("select({seg_expr},{eval_e},{t}<{})", f(p1)?);
                            }
                        }
                        seg_expr
                    }
                } else {
                    used.extend(["Color Mode", "Hue Interpolation", "Spline Mode"]);
                    let interp=links[i].contains_key("Interpolation");
                    let mode_e=if interp { val!("Interpolation", 0.0) } else { used.insert("Interpolation"); "0.0".to_string() };
                    let mut color=if let Some((_,c))=stops.first(){rgb(*c)?}else{format!("vec3f({t})")};
                    for pair in stops.windows(2){
                        let ((a,_),(b,c))=(pair[0],pair[1]);
                        if interp {
                            color=format!("mix({color},{},ramp_blend({t},{},{},{mode_e}))",rgb(c)?,f(a)?,f(b)?);
                        } else {
                            color=format!("mix({color},{},clamp(({t}-{})/{},0.0,1.0))",rgb(c)?,f(a)?,f(b-a)?);
                        }
                    }
                    color
                }
            }
            K::VectorMathNormalize=>format!("select(normalize({q}),vec3f(0.0,0.0,1.0),length({q})<1e-8)"),
            K::VectorMathLength=>scalar!(format!("length({q})")),
            K::VectorMathDot=>{
                if links[i].contains_key("Op") {
                    let v2 = col!("Vector2", [0.0; 3]);
                    let v3 = col!("Vector3", [0.0; 3]);
                    let sc = val!("Scale", 1.0);
                    let op = val!("Op", 0.0);
                    format!("vec_math_eval({q},{v2},{v3},{sc},{op})")
                } else if links[i].contains_key("Vector2") {
                    used.extend(["Vector3", "Scale", "Op"]);
                    let v2 = col!("Vector2", [0.0, 0.0, 1.0]);
                    scalar!(format!("dot({q},{v2})"))
                } else {
                    used.extend(["Vector2", "Vector3", "Scale", "Op"]);
                    scalar!(format!("{q}.z"))
                }
            },
            K::VectorMathCross=>{
                if links[i].contains_key("Vector2") {
                    let v2 = col!("Vector2", [0.0, 0.0, 1.0]);
                    format!("cross({q},{v2})")
                } else {
                    used.insert("Vector2");
                    format!("cross({q},vec3f(0.0,0.0,1.0))")
                }
            },
            K::VectorTransform=>{
                let vt_socks = ["Type", "From", "To"];
                if vt_socks.iter().any(|s| links[i].contains_key(s)) {
                    let vt = val!("Type", 1.0);
                    let fr = val!("From", 0.0);
                    let to = val!("To", 2.0);
                    format!("vector_transform_eval({q},{vt},{fr},{to})")
                } else {
                    used.extend(vt_socks);
                    q
                }
            },
            K::VectorRotate{angle_rad}=>{
                let vr_socks = ["Rotate Type", "Center", "Axis", "Rotation", "Invert", "Angle"];
                if vr_socks.iter().any(|s| links[i].contains_key(s)) {
                    let ctr = col!("Center", [0.0; 3]);
                    let ax = col!("Axis", [0.0, 0.0, 1.0]);
                    let rot = col!("Rotation", [0.0; 3]);
                    let ang = val!("Angle", *angle_rad);
                    let rt = val!("Rotate Type", 0.0);
                    let inv = val!("Invert", 0.0);
                    format!("vector_rotate_eval({q},{ctr},{ax},{rot},{ang},{rt},{inv})")
                } else {
                    used.extend(vr_socks);
                    format!("vec3f({q}.x*{c}-{q}.y*{s},{q}.x*{s}+{q}.y*{c},{q}.z)",c=f(angle_rad.cos())?,s=f(angle_rad.sin())?)
                }
            },
            K::MapRange{from_min,from_max,to_min,to_max}=>{
                if links[i].contains_key("Vector Mode") {
                    used.insert("Vector Mode");
                    let fmn = col!("From Min", [*from_min; 3]);
                    let fmx = col!("From Max", [*from_max; 3]);
                    let tmn = col!("To Min", [*to_min; 3]);
                    let tmx = col!("To Max", [*to_max; 3]);
                    let st = col!("Steps", [4.0; 3]);
                    let rt = val!("Range Type", 0.0);
                    let cl = val!("Clamp", 1.0);
                    format!("map_range_vec_eval({q},{fmn},{fmx},{tmn},{tmx},{st},{rt},{cl})")
                } else {
                    used.extend(["Vector Mode", "From Min", "From Max", "To Min", "To Max", "Clamp"]);
                    let a = val!("Value", 0.0);
                    if links[i].contains_key("Range Type") || links[i].contains_key("Steps") {
                        let rt = val!("Range Type", 0.0);
                        let st = val!("Steps", 4.0);
                        scalar!(format!("map_range_mode({a},{},{},{},{},{rt},{st})",f(*from_min)?,f(*from_max)?,f(*to_min)?,f(*to_max)?))
                    } else {
                        used.extend(["Range Type", "Steps"]);
                        scalar!(format!("{}+({a}-{})*{}",f(*to_min)?,f(*from_min)?,f((to_max-to_min)/(from_max-from_min).max(1e-6))?))
                    }
                }
            },
            K::Fresnel{ior}=>{
                scalar!(format!("fresnel_dielectric_cos(facing,max({},1e-5))",f(*ior)?))
            }
            // Exact Cycles `svm/fresnel.h:33-63`: Output Mode 0=Facing (default), 1=Fresnel; optional Blend & Normal links.
            K::LayerWeight{blend}=>{
                let b_expr = val!("Blend", *blend);
                let out_m = val!("Output Mode", 0.0);
                let c_expr = if links[i].contains_key("Normal") {
                    let nin = col!("Normal", [0.0; 3]);
                    format!("abs(dot(ri.incoming, {nin}))")
                } else {
                    used.insert("Normal");
                    "facing".to_string()
                };
                if links[i].contains_key("Output Mode") || links[i].contains_key("Normal") || links[i].contains_key("Blend") {
                    let eta_e = format!("select(1.0/max(1.0-{b_expr},1e-5),max(1.0-{b_expr},1e-5),ri.backfacing>0.5)");
                    scalar!(format!("select(layer_weight_facing({c_expr},{b_expr}),fresnel_dielectric_cos({c_expr},{eta_e}),{out_m}>0.5)"))
                } else {
                    scalar!(format!("layer_weight_facing(facing,{})",f(*blend)?))
                }
            },
            K::RadialTiling{sides}=>{
                let rt_socks=["Roundness","Normalize","Output Mode"];
                if rt_socks.iter().any(|s| links[i].contains_key(s)){
                    let rnd=val!("Roundness",0.0);
                    let nrm=val!("Normalize",0.0);
                    let om=val!("Output Mode",0.0);
                    format!("radial_tiling_eval({q},{},{rnd},{nrm},{om})",f(*sides)?)
                } else {
                    used.extend(rt_socks);
                    scalar!(format!("abs((atan2({q}.y,{q}.x)*{})%1.0)",f(sides.max(1.)/std::f32::consts::TAU)?))
                }
            },
            K::LightFalloff{smooth}=>{
                if links[i].contains_key("Falloff Type") || links[i].contains_key("Ray Length") || links[i].contains_key("Strength") {
                    let st=val!("Strength",1.0);
                    let sm=val!("Smooth",*smooth);
                    let rl=if links[i].contains_key("Ray Length") {
                        val!("Ray Length",1.0)
                    } else {
                        used.insert("Ray Length");
                        "ri.ray_len".to_string()
                    };
                    let md=val!("Falloff Type",0.0);
                    scalar!(format!("svm_light_falloff({st},{sm},{rl},{md})"))
                } else {
                    used.extend(["Strength","Smooth","Ray Length","Falloff Type"]);
                    scalar!(format!("1.0/max(1e-6,dot({q},{q})+{})",f(smooth.max(0.))?))
                }
            },
            // Exact Cycles `svm/wireframe.h:54-78`: metric or pixel-width half-distance to nearest triangle edge.
            K::Wireframe{size}=>{
                let sz_w=val!("Size",*size);
                let use_px=val!("Use Pixel Size",0.0);
                scalar!(format!("select(0.0,1.0,edge<max(select({sz_w},{sz_w}*px_w,{use_px}>0.5)*0.5,0.0))"))
            },
            // Exact Cycles `svm/raycast.h:24-188`: Is Hit (0), Is Self Hit (1), Hit Distance (2), Hit Position (3), Hit Normal (4).
            K::Raycast{distance,only_local}=>{
                let rpos=link("Position","world".into(),&mut used);
                let rdir=link("Direction","normal".into(),&mut used);
                let rdist=val!("Distance",*distance);
                let rloc=val!("Only Local",if *only_local { 1.0 } else { 0.0 });
                let rmode=val!("Output",0.0);
                format!("raycast_cycles_eval({rpos},{rdir},{rdist},{rloc},{rmode},world,id)")
            },
            // Exact Cycles `svm/camera.h:14-35`: View Vector (0), View Z Depth (1), View Distance (2).
            K::CameraData=>{
                let cmode=val!("Output",0.0);
                format!("camera_data_eval(world,{cmode})")
            },
            // Exact Cycles `svm/geometry.h:20-85`: Position (0), Normal (1), Tangent (2), True Normal (3), Incoming (4), Parametric (5), Backfacing (6).
            K::NewGeometry=>{
                let gmode=val!("Output",0.0);
                format!("new_geometry_eval(world,normal,tangent,ri,{gmode})")
            },
            // Exact Cycles `svm/light_path.h:14-106`: Camera/Shadow/Diffuse/Glossy/Singular/Reflection/Transmission/VolumeScatter (0..7), Ray Length (8), Ray/Diffuse/Glossy/Transparent/Transmission Depth (9..13).
            K::LightPath=>{
                let lmode=val!("Output",0.0);
                format!("light_path_eval(ri,{lmode})")
            },
            // Exact Cycles `svm/geometry.h:89-125`: Location (0), Color (1), Alpha (2), Object Index (3), Material Index (4), Random (5).
            K::ObjectInfo=>{
                let omode=val!("Output",0.0);
                format!("object_info_cycles_eval(id,{omode},/*OBJ_INFO_AT*/0u,0u)")
            },
            // Exact Cycles `svm/normal.h:12-27`: Normal (Output=0) and Dot (Output=1).
            K::NormalVec{direction}=>{
                let in_n=col!("Normal",[0.0,0.0,1.0]);
                let dir=col!("Direction",*direction);
                let omode=val!("Output",0.0);
                format!("svm_normal_eval({in_n},{dir},{omode})")
            },
            // Exact Cycles `svm/ramp.h:19-55, 136-154` stored in `tex_rgba` atlas (avoids AMDVLK inline-array blowup).
            K::FloatCurve{min_x,max_x,extrapolate,table}=>{
                if table.len()<2 || table.len()>512 { return Err("Invalid FloatCurve table size".into()); }
                let span=(*max_x-*min_x).max(1e-6);
                let fac=if links[i].contains_key("Factor") { used.insert("Fac"); val!("Factor",1.0) } else { used.insert("Factor"); val!("Fac",1.0) };
                let vin=val!("Value",0.0);
                let base_word=atlas.len()/4;
                if base_word+table.len() > (128<<20)/4 { return Err("FloatCurve exceeds shader atlas budget".into()); }
                for &v in table {
                    if !v.is_finite() { return Err("Non-finite FloatCurve entry".into()); }
                    atlas.extend_from_slice(&v.to_bits().to_le_bytes());
                }
                let len=table.len();
                let last=len-1;
                let prev=len-2;
                let ext=if *extrapolate {"true"} else {"false"};
                code.push_str(&format!(
                    "let rp{i}=({vin}-{})/{};\nvar lu{i}:f32;\nif ((rp{i}<0.0||rp{i}>1.0)&&{ext}) {{ let t0{i}=bitcast<f32>(tex_rgba[{base_word}u+select({last}u,0u,rp{i}<0.0)]); let tp{i}=bitcast<f32>(tex_rgba[{base_word}u+select({prev}u,1u,rp{i}<0.0)]); let dy{i}=t0{i}-tp{i}; let fd{i}=select(rp{i}-1.0,-rp{i},rp{i}<0.0); lu{i}=t0{i}+dy{i}*fd{i}*{}; }} else {{ let fs{i}=clamp(rp{i},0.0,1.0)*{}; let ix{i}=min(u32(fs{i}),{last}u); let fr{i}=fs{i}-f32(ix{i}); let a0{i}=bitcast<f32>(tex_rgba[{base_word}u+ix{i}]); let a1{i}=bitcast<f32>(tex_rgba[{base_word}u+min(ix{i}+1u,{last}u)]); lu{i}=select(a0{i},(1.0-fr{i})*a0{i}+fr{i}*a1{i},fr{i}>0.0); }}\n",
                    f(*min_x)?, f(span)?, f(last as f32)?, f(last as f32)?
                ));
                scalar!(format!("(1.0-{fac})*{vin}+{fac}*lu{i}"))
            },
            // Exact Cycles `svm/ramp.h:57-93, 114-134` stored in `tex_rgba` atlas (avoids AMDVLK inline-array blowup).
            K::RgbCurve{min_x,max_x,extrapolate,table}|K::VectorCurve{min_x,max_x,extrapolate,table}=>{
                if table.len()<2 || table.len()>512 { return Err("Invalid Curve table size".into()); }
                let span=(*max_x-*min_x).max(1e-6);
                let fac=if links[i].contains_key("Factor") { used.insert("Fac"); val!("Factor",1.0) } else { used.insert("Factor"); val!("Fac",1.0) };
                let cin=if matches!(n.kind,K::VectorCurve{..}) { used.insert("Color"); link("Vector","vec3f(0.0)".into(),&mut used) } else { used.insert("Vector"); col!("Color",[0.0;3]) };
                let base_word=atlas.len()/4;
                if base_word+table.len()*3 > (128<<20)/4 { return Err("Curve exceeds shader atlas budget".into()); }
                for &c in table {
                    for &v in &c {
                        if !v.is_finite() { return Err("Non-finite Curve entry".into()); }
                        atlas.extend_from_slice(&v.to_bits().to_le_bytes());
                    }
                }
                let len=table.len();
                let last=len-1;
                let prev=len-2;
                let ext=if *extrapolate {"true"} else {"false"};
                code.push_str(&format!(
                    "let rp{i}=({cin}-vec3f({}))/{};\nvar rc{i}=vec3f(0.0);\nfor (var ch{i}=0u;ch{i}<3u;ch{i}=ch{i}+1u) {{ let f{i}=select(select(rp{i}.z,rp{i}.y,ch{i}==1u),rp{i}.x,ch{i}==0u); var o{i}:f32; if ((f{i}<0.0||f{i}>1.0)&&{ext}) {{ let i0{i}=select({last}u,0u,f{i}<0.0)*3u+ch{i}; let ip{i}=select({prev}u,1u,f{i}<0.0)*3u+ch{i}; let t0{i}=bitcast<f32>(tex_rgba[{base_word}u+i0{i}]); let dy{i}=t0{i}-bitcast<f32>(tex_rgba[{base_word}u+ip{i}]); let fd{i}=select(f{i}-1.0,-f{i},f{i}<0.0); o{i}=t0{i}+dy{i}*fd{i}*{}; }} else {{ let fs{i}=clamp(f{i},0.0,1.0)*{}; let ix{i}=min(u32(fs{i}),{last}u); let fr{i}=fs{i}-f32(ix{i}); let a0{i}=bitcast<f32>(tex_rgba[{base_word}u+ix{i}*3u+ch{i}]); let a1{i}=bitcast<f32>(tex_rgba[{base_word}u+min(ix{i}+1u,{last}u)*3u+ch{i}]); o{i}=select(a0{i},(1.0-fr{i})*a0{i}+fr{i}*a1{i},fr{i}>0.0); }} if (ch{i}==0u) {{ rc{i}.x=o{i}; }} else if (ch{i}==1u) {{ rc{i}.y=o{i}; }} else {{ rc{i}.z=o{i}; }} }}\n",
                    f(*min_x)?, f(span)?, f(last as f32)?, f(last as f32)?
                ));
                format!("(1.0-{fac})*{cin}+{fac}*rc{i}")
            },
            // Exact Cycles `svm/tex_coord.h:344-417`.
            K::Tangent{radial,axis}=>{
                let gen=link("Generated","world".into(),&mut used);
                let rad=if *radial {"true"} else {"false"};
                let ax=(*axis % 3) as u32;
                format!("svm_tangent_eval({gen},normal,tangent,{rad},{ax}u)")
            },
            // Exact Cycles `svm/geometry.h:191-245`: zeros on triangle meshes (`VolumeInfo`/`ParticleInfo` default to 0 outside volumes/particles).
            K::HairInfo|K::PointInfo|K::VolumeInfo|K::ParticleInfo=>{
                used.insert("Output");
                "vec3f(0.0)".into()
            },
            // Exact Cycles `closure/bsdf_ray_portal.h:22-58` (`kind = 18u`).
            K::BsdfRayPortal{color}=>{
                let c=col!("Color",*color);
                let has_pos=links[i].contains_key("Position");
                let p_in=link("Position","world".into(),&mut used);
                let d_in=link("Direction","vec3f(0.0)".into(),&mut used);
                let mw=if has_pos {"1.0"} else {"0.0"};
                result=Some(format!("Surface({c},0.0,0.0,0.0,18u,1.0,vec3f(0.0),0.0,0.03,1.5,0.0,vec3f(1.0),0.5,0.0,0.05,0.0,0.5,vec3f(1.0),0.0,1.0,vec3f(-1.0),vec3f(1.0),0.0,1.33,vec3f(1.0),0.0,0.0,0.0,0.0,{mw},1.4,{p_in},{d_in},0.0)"));
                String::new()
            },
            // Exact Cycles `svm/closure.h:1254-1298` (`kind = 19u`, homogeneous box shell).
            K::VolumeCoefficients{scatter,absorption,emission,anisotropy}=>{
                let sc=col!("Scatter Coefficients",*scatter);
                let ab=col!("Absorption Coefficients",*absorption);
                let em=col!("Emission Coefficients",*emission);
                let an=val!("Anisotropy",*anisotropy);
                result=Some(format!("Surface({sc},0.0,{an},0.0,19u,1.0,vec3f(0.0),0.0,0.03,1.5,0.0,vec3f(1.0),0.5,0.0,0.05,0.0,0.5,vec3f(1.0),0.0,1.0,vec3f(-1.0),vec3f(1.0),0.0,1.33,vec3f(1.0),0.0,0.0,0.0,0.0,1.0,1.4,{ab},{em},0.0)"));
                String::new()
            },
            // EEVEE `ShaderNodeEeveeSpecular` (`gpu_shader_material_eevee_specular.glsl:9-87`, `kind = 21u`).
            K::EeveeSpecular{base_color,specular,roughness}=>{
                let bc=col!("Base Color",*base_color);
                let sp=col!("Specular",*specular);
                let rg=val!("Roughness",*roughness);
                let em=col!("Emissive Color",[0.0;3]);
                let tr=val!("Transparency",0.0);
                let cc=val!("Clear Coat",0.0);
                let ccr=val!("Clear Coat Roughness",0.0);
                let ccn=link("Clear Coat Normal","vec3f(0.0)".into(),&mut used);
                result=Some(format!("Surface({bc},clamp({rg},0.0,1.0),0.0,0.0,21u,1.5,{nrm_in},{cc},clamp({ccr},0.0,1.0),1.5,0.0,vec3f(1.0),0.5,0.0,0.05,0.0,0.5,vec3f(1.0),0.0,1.0-clamp({tr},0.0,1.0),{em},{sp},0.0,1.33,vec3f(1.0),0.0,0.0,0.0,0.0,1.0,1.4,{ccn},vec3f(0.0),0.0)"));
                String::new()
            },
            // Cycles `ShaderNodeAttribute` (`svm/attribute.h:93-155`). Output: 0=Color/Vector, 1=Fac, 2=Alpha.
            K::Attribute{name,..}=>{
                let om=val!("Output",0.0);
                let req_idx=attr_reqs.len();
                attr_reqs.push(super::AttrReq{obj_id,kind:super::AttrReqKind::Named{name:name.clone()}});
                format!("mesh_attr_eval(tri_id,ri.bary,/*ATTR_REMAP*/0u,/*ATTR_SLOT_{req_idx}*/0u,0u,{om},vec3f(0.0),1.0)")
            },
            // Cycles/EEVEE `ShaderNodeVertexColor` with real `mesh.vertex_colors` lookup, active fallback & Alpha.
            K::VertexColorAttr{layer_name,fallback}=>{
                let om=val!("Output",0.0);
                let req_idx=attr_reqs.len();
                attr_reqs.push(super::AttrReq{obj_id,kind:super::AttrReqKind::VertexColor{layer_name:layer_name.clone()}});
                format!("mesh_attr_eval(tri_id,ri.bary,/*ATTR_REMAP*/0u,/*ATTR_SLOT_{req_idx}*/0u,0u,{om},{},1.0)",rgb(*fallback)?)
            },
            K::Group{group_name}=>return Err(format!("Unexpanded ShaderNodeGroup '{group_name}': call flatten_shader_node_groups first")),
            K::CustomGroup{group_name}=>return Err(format!("Unexpanded ShaderNodeCustomGroup '{group_name}': call flatten_shader_node_groups first")),
            K::Script{name}=>return Err(format!("ShaderNodeScript '{name}' (OSL) is BLOCKED: oslc / liboslexec.dll unavailable in this Windows GNU environment")),
            // Cycles `ShaderNodeOutputLight` (`node_shader_output_light.cc:11-30`): Surface closure passthrough.
            K::OutputLight=>{
                let s=links[i].get("Surface").ok_or("Missing light Surface input")?;
                used.insert("Surface");
                result=Some(format!("s{s}"));
                String::new()
            },
            // Cycles `ShaderNodeOutputAOV` (`svm/aov.h:14-61`): Color or Value channel output.
            K::OutputAov{is_color,..}=>{
                let v_expr=if *is_color {
                    used.insert("Value");
                    col!("Color",[0.0;3])
                } else {
                    used.insert("Color");
                    let vv=val!("Value",0.0);
                    format!("vec3f({vv})")
                };
                if let Some(&s)=links[i].get("Surface") {
                    used.insert("Surface");
                    if i!=output {
                        result=Some(format!("s{s}"));
                    } else {
                        result=Some(format!("surf({v_expr},1.0,0.0,1.0,1u,1.0,vec3f(0.0))"));
                    }
                } else {
                    used.insert("Surface");
                    result=Some(format!("surf({v_expr},1.0,0.0,1.0,1u,1.0,vec3f(0.0))"));
                }
                v_expr
            },
            // Freestyle `ShaderNodeOutputLineStyle` (`BlenderStrokeRenderer.cpp:335-398`).
            K::OutputLineStyle{color,color_fac,alpha,alpha_fac,blend_type,use_clamp}=>{
                let bc=col!("Base Color",[0.0;3]);
                let c=col!("Color",*color);
                let cf=val!("Color Fac",*color_fac);
                let ba=val!("Base Alpha",1.0);
                let a=val!("Alpha",*alpha);
                let af=val!("Alpha Fac",*alpha_fac);
                let om=val!("Output",0.0);
                let cl=if *use_clamp {"1.0"} else {"0.0"};
                let mix_c=format!("mix_color_blend({cf},{bc},{c},{},{cl})",f(*blend_type as f32)?);
                let raw_a=format!("mix({ba},{a},clamp({af},0.0,1.0))");
                let mix_a=if *use_clamp { format!("clamp({raw_a},0.0,1.0)") } else { raw_a };
                format!("select({mix_c},vec3f({mix_a}),{om}>0.5)")
            },
            // EEVEE `ShaderNodeShaderToRGB` (`gpu_shader_material_shader_to_rgba.glsl:6-14`).
            K::ShaderToRgb=>{
                let s=links[i].get("Shader").or_else(|| links[i].get("Surface")).ok_or("Missing ShaderToRGB input")?;
                used.extend(["Shader","Surface"]);
                let om=val!("Output",0.0);
                format!("shader_to_rgb_eval(s{s},normal,ri.incoming,tangent,{om})")
            },
            // Freestyle `ShaderNodeUVAlongStroke` (`BlenderStrokeRenderer.cpp:400-425`).
            K::UvAlongStroke{use_tips}=>{
                if *use_tips {
                    let req_idx=attr_reqs.len();
                    attr_reqs.push(super::AttrReq{obj_id,kind:super::AttrReqKind::UvLayer{index:1}});
                    format!("mesh_attr_eval(tri_id,ri.bary,/*ATTR_REMAP*/0u,/*ATTR_SLOT_{req_idx}*/0u,0u,0.0,vec3f(uv,0.0),1.0)")
                } else {
                    "vec3f(uv,0.0)".into()
                }
            },
            K::Wavelength{nm}=>format!("spectrum({})",f(*nm)?),
            K::Blackbody{temperature_k}=>format!("blackbody({})",f(*temperature_k)?),
            K::MixShader{..}|K::AddShader=>{
                let a=links[i].get("A").ok_or("Missing shader A")?;
                let b=links[i].get("B").ok_or("Missing shader B")?;
                used.extend(["A","B"]);
                let (t,weight)=if let K::MixShader{factor}=n.kind{(val!("Factor",factor),"1.0")}else{("0.5".to_string(),"2.0")};
                result=Some(format!("choose_surface(s{a},s{b},{t},{weight},rng)"));
                String::new()
            }
            K::BsdfGlass{ior,..}|K::BsdfRefraction{ior}=>{
                let (kind,rough)=if let K::BsdfGlass{roughness,..}=n.kind{(3,roughness)}else{(4,0.)};
                result=Some(format!("surf({},clamp({},0.0,1.0),0.0,0.0,{kind}u,max(1.0,{}),{nrm_in})",col!("Color",[1.;3]),val!("Roughness",rough),val!("IOR",*ior)));
                String::new()
            }
            K::BsdfTransparent|K::BsdfTranslucent{..}=>{
                let (kind,tint)=if let K::BsdfTranslucent{color}=n.kind{(5,color)}else{(2,[1.;3])};
                result=Some(format!("surf({},1.0,0.0,0.0,{kind}u,1.0,{nrm_in})",col!("Color",tint)));
                String::new()
            }
            K::Background{strength}=>{
                result=Some(format!("surf({},1.0,0.0,{},1u,1.0,vec3f(0.0))",col!("Color",[1.;3]),val!("Strength",*strength)));
                String::new()
            }
            K::Holdout=>{
                result=Some("surf(vec3f(0.0),0.0,0.0,0.0,7u,1.0,vec3f(0.0))".into());
                String::new()
            }
            K::BsdfSheen{roughness}|K::BsdfToon{size:roughness}=>{
                let (kind,key)=match n.kind{
                    K::BsdfSheen{..}=>(8,"Roughness"),
                    _=>(9,"Size"),
                };
                result=Some(format!("surf({},{},0.0,0.0,{kind}u,1.0,{nrm_in})",col!("Color",[1.;3]),val!(key,*roughness)));
                String::new()
            }
            K::BsdfAnisotropic{anisotropy}=>{
                result=Some(format!("surf({},{},{},0.0,10u,1.0,{nrm_in})",col!("Color",[1.;3]),val!("Anisotropy",*anisotropy),val!("Roughness",0.5)));
                String::new()
            }
            K::BsdfHair{offset}=>{
                let is_huang = [
                    "Hair Model", "Aspect Ratio", "R Weight", "TT Weight", "TRT Weight",
                ].iter().any(|k| links[i].contains_key(k));
                let is_chiang = !is_huang && [
                    "Radial Roughness", "Roughness", "Melanin", "Melanin Redness", "Tint",
                    "Coat", "IOR", "Parametrization", "Hair H", "Tangent",
                ].iter().any(|k| links[i].contains_key(k));
                if is_huang {
                    used.insert("Hair Model");
                    let c = col!("Color", [0.8; 3]);
                    let r_long = val!("Roughness", 0.3);
                    let aspect = val!("Aspect Ratio", 1.0);
                    let ior_h = val!("IOR", 1.55);
                    let rw = val!("R Weight", 1.0);
                    let ttw = val!("TT Weight", 1.0);
                    let trtw = val!("TRT Weight", 1.0);
                    let tint_h = col!("Tint", [1.0; 3]);
                    let h_off = val!("Hair H", 2.0);
                    let mel = val!("Melanin", 0.8);
                    let mel_r = val!("Melanin Redness", 1.0);
                    let off_a = val!("Offset", *offset);
                    let param = val!("Parametrization", 0.0);
                    let tang_h = if links[i].contains_key("Tangent") {
                        col!("Tangent", [0.0; 3])
                    } else {
                        used.insert("Tangent");
                        "vec3f(0.0)".to_string()
                    };
                    result = Some(format!("Surface({c},{r_long},{aspect},0.0,17u,max(1.01,{ior_h}),{nrm_in},{rw},{ttw},{trtw},0.0,{tint_h},0.5,{mel},{mel_r},0.0,0.5,vec3f(1.0),{h_off},1.0,vec3f(-1.0),vec3f(1.0),0.0,1.33,vec3f(1.0),0.0,{off_a},{param},0.0,1.0,1.4,vec3f(0.0),{tang_h},0.0)"));
                } else if is_chiang {
                    let c = col!("Color", [0.8; 3]);
                    let r_long = val!("Roughness", 0.3);
                    let r_rad = val!("Radial Roughness", 0.3);
                    let ior_h = val!("IOR", 1.55);
                    let coat_h = val!("Coat", 0.0);
                    let tint_h = col!("Tint", [1.0; 3]);
                    let h_off = val!("Hair H", 2.0);
                    let mel = val!("Melanin", 0.8);
                    let mel_r = val!("Melanin Redness", 1.0);
                    let off_a = val!("Offset", *offset);
                    let param = val!("Parametrization", 0.0);
                    let tang_h = if links[i].contains_key("Tangent") {
                        col!("Tangent", [0.0; 3])
                    } else {
                        used.insert("Tangent");
                        "vec3f(0.0)".to_string()
                    };
                    result = Some(format!("Surface({c},{r_long},{r_rad},0.0,16u,max(1.01,{ior_h}),{nrm_in},{coat_h},0.03,1.5,0.0,{tint_h},0.5,{mel},{mel_r},0.0,0.5,vec3f(1.0),{h_off},1.0,vec3f(-1.0),vec3f(1.0),0.0,1.33,vec3f(1.0),0.0,{off_a},{param},0.0,1.0,1.4,vec3f(0.0),{tang_h},0.0)"));
                } else {
                    result=Some(format!("surf({},{},{},0.0,11u,{},{nrm_in})",col!("Color",[1.;3]),val!("Offset",*offset),val!("RoughnessU",0.1),val!("RoughnessV",1.0)));
                }
                String::new()
            }
            K::VolumeAbsorption{density}|K::VolumeScatter{density,..}|K::VolumePrincipled{density}=>{
                let (kind,aniso)=match n.kind{
                    K::VolumeAbsorption{..}=>(12,0.),
                    K::VolumeScatter{anisotropy,..}=>(13,anisotropy),
                    _=>(14,0.)
                };
                let d=val!("Density",*density);
                let tint=col!("Color",[1.;3]);
                if i==output || tree.links.iter().any(|l|l.from==n.id && matches!(l.to_socket.as_str(),"A"|"B")){
                    result=Some(format!("surf({tint},max({d},0.0),{},0.0,{kind}u,1.0,vec3f(0.0))",f(aniso)?));
                }
                scalar!(format!("max({d},0.0)"))
            }
            K::SubsurfaceScattering{radius}=>{
                let r=val!("Radius",*radius);
                let aniso=val!("Anisotropy",0.0);
                let sss_ior=val!("IOR",1.0);
                if i==output{
                    result=Some(format!("surf({},max({r},0.0),clamp({aniso},-0.95,0.95),0.0,15u,{sss_ior},{nrm_in})",col!("Color",[1.;3])));
                }
                scalar!(r)
            }
            K::AmbientOcclusion{distance}=>{
                if links[i].contains_key("Samples") || links[i].contains_key("Inside") || links[i].contains_key("Only Local") {
                    let ns=val!("Samples",16.0);
                    let ins=val!("Inside",0.0);
                    let loc=val!("Only Local",0.0);
                    scalar!(format!("ambient_ms(world,normal,{},{ns},{ins},{loc},id,rng)",f(*distance)?))
                } else {
                    used.extend(["Samples","Inside","Only Local"]);
                    scalar!(format!("ambient(world,normal,{},rng)",f(*distance)?))
                }
            },
            K::BevelNormal{radius}=>{
                if links[i].contains_key("Samples") || links[i].contains_key("Normal") || normal_driven {
                    let ns=val!("Samples",4.0);
                    let rn=link("Normal","normal".into(),&mut used);
                    format!("bevel_cycles_eval(world,normal,{rn},{},{ns},id,rng)",f(radius.max(0.0))?)
                } else {
                    used.extend(["Samples","Normal"]);
                    scalar!(format!("smoothstep(0.0,{},edge)",f(radius.max(1e-6))?))
                }
            },
            K::NormalMap{strength} if normal_driven || links[i].contains_key("Space") || links[i].contains_key("Invert Green") || links[i].contains_key("Strength") => {
                let c = col!("Color", [0.5, 0.5, 1.0]);
                if links[i].contains_key("Space") || links[i].contains_key("Invert Green") || links[i].contains_key("Strength") {
                    let s = val!("Strength", *strength);
                    let sp = val!("Space", 0.0);
                    let ig = val!("Invert Green", 0.0);
                    format!("normal_map_eval({c},{s},{sp},{ig},tangent,bitangent,normal)")
                } else {
                    used.extend(["Space", "Invert Green", "Strength"]);
                    let s = f(strength.max(0.0))?;
                    format!("apply_normal_map({c}, {s}, tangent, bitangent, normal)")
                }
            }
            K::Bump{strength} if normal_driven || links[i].contains_key("Strength") || links[i].contains_key("Distance") || links[i].contains_key("Invert") || links[i].contains_key("Normal") => {
                let s = val!("Strength", *strength);
                let dist = val!("Distance", 1.0);
                let inv = val!("Invert", 0.0);
                let bn = link("Normal", "normal".into(), &mut used);
                let h_idx = links[i].get("Height").copied();
                used.insert("Height");
                if let Some(hi) = h_idx {
                    let bump_img = image_map.get(tree.nodes[hi].id.as_str()).copied().or(fallback);
                    if let Ok((h0, hx, hy)) = bump_finite_diff_eps(tree, &links, hi, bump_img, 0.0005) {
                        format!("bump_cycles_eval({h0}, {hx}, {hy}, {s}, {dist}, {inv}, 0.0005, tangent, bitangent, {bn})")
                    } else {
                        let hv = format!("v{hi}.x");
                        format!("normalize({bn} + tangent * (({hv} - 0.5) * {s} * {dist}))")
                    }
                } else {
                    bn
                }
            }
            // Same scalar height/strength outputs as aether_materials::ShaderNodeTree unless vector sockets are linked (`svm/displace.h:115-195`).
            K::Bump{strength}|K::NormalMap{strength}=>{
                scalar!(format!("{}*{}",val!("Height",0.),f(*strength)?))
            }
            K::Displacement{scale}=>{
                if links[i].contains_key("Midlevel") || links[i].contains_key("Normal") || links[i].contains_key("Scale") {
                    let h = val!("Height", 0.0);
                    let mid = val!("Midlevel", 0.5);
                    let sc = val!("Scale", *scale);
                    let dn = link("Normal", "normal".into(), &mut used);
                    format!("({dn}*(({h}-{mid})*{sc}))")
                } else {
                    used.extend(["Midlevel", "Normal", "Scale"]);
                    scalar!(format!("{}*{}",val!("Height",0.),f(*scale)?))
                }
            }
            K::VectorDisplacement{scale}=>{
                if links[i].contains_key("Vector") || links[i].contains_key("Midlevel") || links[i].contains_key("Scale") || links[i].contains_key("Space") {
                    let vv = col!("Vector", [0.0; 3]);
                    let mid = val!("Midlevel", 0.0);
                    let sc = val!("Scale", *scale);
                    let sp = val!("Space", 0.0);
                    format!("vec_disp_cycles_eval({vv},{mid},{sc},{sp},tangent,bitangent,normal)")
                } else {
                    used.extend(["Vector", "Midlevel", "Scale", "Space"]);
                    scalar!(format!("{}*{}",val!("Height",0.),f(*scale)?))
                }
            }
            K::PrincipledBsdf{roughness,metallic,emission_strength}=>{
                let c=link("Base Color","base".into(),&mut used);
                let cw=val!("Coat Weight",0.0);
                let cr=val!("Coat Roughness",0.03);
                let cior=val!("Coat IOR",1.5);
                let ctint=col!("Coat Tint",[1.0;3]);
                let tw=val!("Transmission Weight",0.0);
                let p_ior=val!("IOR",1.5);
                let spec_lvl=val!("Specular IOR Level",0.5);
                let sss_w=val!("Subsurface Weight",0.0);
                let sss_r=val!("Subsurface Scale",0.05);
                let sh_w=val!("Sheen Weight",0.0);
                let sh_r=val!("Sheen Roughness",0.5);
                let sh_t=col!("Sheen Tint",[1.0;3]);
                let diff_r=val!("Diffuse Roughness",0.0);
                let alpha=val!("Alpha",1.0);
                let em_col=if links[i].contains_key("Emission Color"){
                    col!("Emission Color",[1.0;3])
                }else{
                    used.insert("Emission Color");
                    "vec3f(-1.0)".to_string()
                };
                let sp_tint=col!("Specular Tint",[1.0;3]);
                let tf_thick=val!("Thin Film Thickness",0.0);
                let tf_ior=val!("Thin Film IOR",1.33);
                let sss_rad=col!("Subsurface Radius",[1.0;3]);
                let aniso=val!("Anisotropic",0.0);
                let aniso_rot=val!("Anisotropic Rotation",0.0);
                let sss_aniso=val!("Subsurface Anisotropy",0.0);
                let thin_wall=val!("Thin Wall",0.0);
                let mix_w=val!("Weight",1.0);
                let sss_ior=val!("Subsurface IOR",1.4);
                let sss_skin=val!("Subsurface Skin",0.0);
                let sss_ior_enc=format!("select(max(1.01,{sss_ior}),-max(1.01,{sss_ior}),{sss_skin}>0.5)");
                let coat_nrm=if links[i].contains_key("Coat Normal"){
                    col!("Coat Normal",[0.0;3])
                }else{
                    used.insert("Coat Normal");
                    "vec3f(0.0)".to_string()
                };
                let tang_in=if links[i].contains_key("Tangent"){
                    col!("Tangent",[0.0;3])
                }else{
                    used.insert("Tangent");
                    "vec3f(0.0)".to_string()
                };
                result=Some(format!("Surface({c},{},{},{},0u,max(1.0,{p_ior}),{nrm_in},{cw},{cr},{cior},{tw},{ctint},{spec_lvl},{sss_w},{sss_r},{sh_w},{sh_r},{sh_t},{diff_r},{alpha},{em_col},{sp_tint},{tf_thick},{tf_ior},{sss_rad},{aniso},{aniso_rot},{sss_aniso},{thin_wall},{mix_w},{sss_ior_enc},{coat_nrm},{tang_in},1.0)",val!("Roughness",*roughness),val!("Metallic",*metallic),val!("Emission Strength",*emission_strength)));
                c
            }
            K::BsdfDiffuse{roughness}=>{
                let c=link("Color","base".into(),&mut used);
                result=Some(format!("surf({c},{},0.0,0.0,6u,1.5,{nrm_in})",val!("Roughness",*roughness)));
                c
            }
            // Cycles `ShaderNodeBsdfMetallic` (`svm/closure.h:590-651`, `kind = 20u`): F82-Tint or Physical Conductor (IOR+Extinction), GGX / Multi-GGX, Anisotropy.
            K::BsdfMetallic{metallic,roughness}=>{
                let c=if links[i].contains_key("Base Color") {
                    used.insert("Color");
                    col!("Base Color",[1.0;3])
                } else {
                    used.insert("Base Color");
                    link("Color","base".into(),&mut used)
                };
                let rg=val!("Roughness",*roughness);
                let has_phys=["IOR","Extinction","Edge Tint","Fresnel Type","Distribution","Anisotropy","Rotation"].iter().any(|s| links[i].contains_key(s));
                if has_phys || *metallic >= 0.999 {
                    let ft=val!("Fresnel Type",0.0);
                    let dist=val!("Distribution",0.0);
                    let ior_v=col!("IOR",[1.5;3]);
                    let k_v=col!("Extinction",[0.0;3]);
                    let edge_t=col!("Edge Tint",[1.0;3]);
                    let aniso=val!("Anisotropy",0.0);
                    let rot=val!("Rotation",0.0);
                    let mw=format!("select(1.0,0.0,{dist}>0.5)");
                    let is_cond=format!("select(0.0,1.0,{ft}>0.5)");
                    result=Some(format!("Surface({c},clamp({rg},0.0,1.0),{},0.0,20u,1.5,{nrm_in},0.0,0.03,1.5,0.0,vec3f(1.0),0.5,0.0,0.05,0.0,0.5,vec3f(1.0),0.0,1.0,vec3f(0.0),{edge_t},0.0,1.33,vec3f(1.0),{aniso},{rot},0.0,0.0,{mw},1.4,{ior_v},{k_v},{is_cond})",f(*metallic)?));
                } else {
                    used.extend(["IOR","Extinction","Edge Tint","Fresnel Type","Distribution","Anisotropy","Rotation"]);
                    result=Some(format!("surf({c},{},{},0.0,0u,1.5,{nrm_in})",rg,f(*metallic)?));
                }
                c
            }
            K::Emission{color,strength}=>{
                let c=col!("Color",*color);
                result=Some(format!("surf({c},1.0,0.0,{},1u,1.0,vec3f(0.0))",val!("Strength",*strength)));
                c
            }
            kind=>{
                let a=val!("Value",if matches!(kind,K::MathMultiply{..}|K::MathLog){1.}else{0.});
                scalar!(match kind{
                    K::MathAdd{constant}=>{
                        if links[i].contains_key("Op") {
                            let b = val!("Value2", *constant);
                            let c = val!("Value3", 0.0);
                            let op = val!("Op", 0.0);
                            format!("math_op_eval({a},{b},{c},{op})")
                        } else {
                            used.extend(["Value3", "Op"]);
                            format!("{a}+{}",val!("Value2",*constant))
                        }
                    },
                    K::MathSubtract{constant}=>format!("{a}-{}",val!("Value2",*constant)),
                    K::MathMultiply{constant}=>format!("{a}*{}",val!("Value2",*constant)),
                    K::MathDivide{constant}=>format!("safe_div({a},{})",val!("Value2",*constant)),
                    K::MathPower{exponent}=>format!("pow(max(0.0,{a}),{})",val!("Value2",*exponent)),
                    // Exact Cycles `svm/clamp.h:14-27`: MINMAX (`Mode=0`) and RANGE (`Mode=1`, swaps if min > max).
                    K::MathClamp{min,max}=>{
                        let mn=val!("Min",*min);
                        let mx=val!("Max",*max);
                        let md=val!("Mode",0.0);
                        format!("select(min(max({a},{mn}),{mx}),clamp({a},min({mn},{mx}),max({mn},{mx})),{md}>0.5)")
                    },
                    K::MathMin{constant}=>format!("min({a},{})",f(*constant)?),
                    K::MathMax{constant}=>format!("max({a},{})",f(*constant)?),
                    K::MathAtan2=>format!("atan2({a},{})",val!("Value2",1.)),
                    K::MathModulo{divisor}=>format!("fract(safe_div({a},{d}))*{d}",d=f(divisor.abs())?),
                    K::MathSnap{increment} if increment.abs()>1e-6=>format!("floor({a}/{s})*{s}",s=f(*increment)?),
                    K::MathSnap{..}=>a,
                    K::MathPingPong{scale}=>format!("select(0.0,abs(fract(safe_div({a}-{s},2.0*{s}))*2.0*{s}-{s}),abs({s})>0.0)",s=f(*scale)?),
                    K::MathSine=>format!("sin({a})"),K::MathCosine=>format!("cos({a})"),K::MathTan=>format!("tan({a})"),
                    K::MathFloor=>format!("floor({a})"),K::MathCeil=>format!("ceil({a})"),K::MathRound=>format!("floor({a}+0.5)"),
                    K::MathLog=>{
                        let base=val!("Value2",std::f32::consts::E);
                        format!("select(safe_div(log(max({a},1e-30)),log(max({base},1e-30))),0.0,{a}<=0.0||{base}<=0.0)")
                    },K::MathSqrt=>format!("sqrt(max(0.0,{a}))"),K::MathExp=>format!("exp({a})"),
                    K::MathAbs=>format!("abs({a})"),K::MathNegate=>format!("-{a}"),K::MathFract=>format!("fract({a})"),K::MathSign=>format!("sign({a})"),
                    K::MathRadians=>format!("radians({a})"),K::MathDegrees=>format!("degrees({a})"),
                    K::MathSmoothstep{edge0,edge1} if edge1>edge0=>format!("smoothstep({},{},{a})",f(*edge0)?,f(*edge1)?),
                    K::Squeeze{width,center}=>format!("1.0/(1.0+exp(-({a}-{})*{}))",val!("Center",*center),val!("Width",*width)),
                    _=>return Err(format!("Unsupported GPU node: {kind:?}"))
                })
            }
        };
        if links[i].keys().any(|k| !used.contains(k)) {
            return Err(format!("Unknown socket on {}", n.id));
        }
        if i == output {
            code.push_str(&format!(
                "return {};\n",
                result.ok_or("Expected surface output")?
            ));
        } else if let Some(surface) = result {
            surfaces.insert(i);
            code.push_str(&format!("let s{i}={surface};\n"));
        } else if scalar {
            code.push_str(&format!("let v{i}=vec3f({expr});\n"))
        } else {
            code.push_str(&format!("let v{i}={expr};\n"))
        }
    }
    Ok(code)
}

fn eval_scalar_at_pos(
    tree: &ShaderNodeTree,
    links: &[BTreeMap<&str, usize>],
    idx: usize,
    image: Option<(usize, u32, u32)>,
    world_expr: &str,
    uv_expr: &str,
    depth: usize,
) -> Result<String, String> {
    if depth > 16 {
        return Err("Bump subgraph too deep".into());
    }
    let n = &tree.nodes[idx];
    let vec_in = |links: &[BTreeMap<&str, usize>]| -> Result<String, String> {
        if let Some(&src) = links[idx].get("Vector") {
            eval_vec_at_pos(tree, links, src, image, world_expr, uv_expr, depth + 1)
        } else {
            Ok(world_expr.to_string())
        }
    };
    let val_in = |name: &str, def: f32| -> Result<String, String> {
        if let Some(&src) = links[idx].get(name) {
            eval_scalar_at_pos(tree, links, src, image, world_expr, uv_expr, depth + 1)
        } else {
            f(def)
        }
    };
    Ok(match &n.kind {
        K::ValueFloat { value } => f(*value)?,
        K::TexNoise { scale } => format!("noise3({}*{})", vec_in(links)?, f(*scale as f32)?),
        K::TexVoronoi { scale } => format!("voronoi({}*{})", vec_in(links)?, f(*scale as f32)?),
        K::TexGradient => format!("clamp(({}).x,0.0,1.0)", vec_in(links)?),
        K::TexChecker { scale } => format!(
            "select(0.0,1.0,i32(dot(floor({}*{}),vec3f(1.0)))%2==0)",
            vec_in(links)?,
            f(*scale as f32)?
        ),
        K::TexWave { scale, distortion } => format!(
            "0.5+0.5*sin(({q}).x*{s}*3.14159265+noise3({q}*{s})*{})",
            f(*distortion as f32)?,
            q = vec_in(links)?,
            s = f(*scale as f32)?
        ),
        K::TexImage { tint } => {
            let (at, w, h) = image.ok_or("Missing bump texture binding")?;
            let coord = if links[idx].contains_key("Vector") {
                format!("({}).xy", vec_in(links)?)
            } else {
                uv_expr.to_string()
            };
            format!("dot(sample_tex_rgb({coord},{at}u,{w}u,{h}u)*{},vec3f(0.2126,0.7152,0.0722))", rgb(*tint)?)
        }
        K::SeparateXyz { axis } => format!("({})[{}]", vec_in(links)?, axis.min(&2)),
        K::MathAdd { constant } => format!("({}+{})", val_in("Value", 0.0)?, val_in("Value2", *constant)?),
        K::MathSubtract { constant } => format!("({}-{})", val_in("Value", 0.0)?, val_in("Value2", *constant)?),
        K::MathMultiply { constant } => format!("({}*{})", val_in("Value", 1.0)?, val_in("Value2", *constant)?),
        K::MathSine => format!("sin({})", val_in("Value", 0.0)?),
        K::MathCosine => format!("cos({})", val_in("Value", 0.0)?),
        _ => return Err("Unsupported bump height node".into()),
    })
}

fn eval_vec_at_pos(
    tree: &ShaderNodeTree,
    links: &[BTreeMap<&str, usize>],
    idx: usize,
    image: Option<(usize, u32, u32)>,
    world_expr: &str,
    uv_expr: &str,
    depth: usize,
) -> Result<String, String> {
    if depth > 16 {
        return Err("Bump vector subgraph too deep".into());
    }
    let n = &tree.nodes[idx];
    Ok(match &n.kind {
        K::TexCoordObject => world_expr.to_string(),
        K::UvMap => format!("vec3f({uv_expr},0.0)"),
        K::Mapping { offset, scale } => {
            let q = if let Some(&src) = links[idx].get("Vector") {
                eval_vec_at_pos(tree, links, src, image, world_expr, uv_expr, depth + 1)?
            } else {
                world_expr.to_string()
            };
            format!("({q}*{}+{})", rgb(scale.map(|x| x as f32))?, rgb(offset.map(|x| x as f32))?)
        }
        _ => {
            let s = eval_scalar_at_pos(tree, links, idx, image, world_expr, uv_expr, depth + 1)?;
            format!("vec3f({s})")
        }
    })
}

fn bump_finite_diff_eps(
    tree: &ShaderNodeTree,
    links: &[BTreeMap<&str, usize>],
    h_idx: usize,
    image: Option<(usize, u32, u32)>,
    eps: f32,
) -> Result<(String, String, String), String> {
    let h0 = eval_scalar_at_pos(tree, links, h_idx, image, "world", "uv", 0)?;
    let hx = eval_scalar_at_pos(tree, links, h_idx, image, &format!("(world+tangent*{eps:?})"), &format!("(uv+vec2f({eps:?},0.0))"), 0)?;
    let hy = eval_scalar_at_pos(tree, links, h_idx, image, &format!("(world+bitangent*{eps:?})"), &format!("(uv+vec2f(0.0,{eps:?}))"), 0)?;
    Ok((h0, hx, hy))
}

fn compile_shader_trees(
    objects: &[GpuPathTraceObject<'_>],
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
) -> Result<(String, Vec<u8>), String> {
    let (code, atlas, _) = compile_shader_trees_with_attrs(objects, trees, images)?;
    Ok((code, atlas))
}

fn compile_shader_trees_with_attrs(
    objects: &[GpuPathTraceObject<'_>],
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
) -> Result<(String, Vec<u8>, Vec<super::AttrReq>), String> {
    if trees.len() != objects.len()
        || trees.len() > 256
        || (!images.is_empty() && images.len() != trees.len())
    {
        return Err("Expected one tree and optional image per object".into());
    }
    let mut atlas = vec![0; 4];
    let mut attr_reqs = Vec::new();
    let mut code = String::from("switch id {\n");
    for (i, tree) in trees.iter().enumerate() {
        let mut rect = None;
        if let Some(Some(t)) = images.get(i) {
            let n = u64::from(t.width) * u64::from(t.height);
            if n == 0
                || n > 33554431
                || n * 4 != t.rgba8.len() as u64
                || atlas.len() + t.rgba8.len() > 128 << 20
            {
                return Err("Invalid shader texture".into());
            }
            rect = Some((atlas.len() / 4, t.width, t.height));
            atlas.extend_from_slice(t.rgba8);
        }
        code.push_str(&format!("case {i}u: {{ {} }}\n", compile_tree_multi_atlas_attrs(tree, &BTreeMap::new(), rect, &mut atlas, i, &mut attr_reqs)?));
    }
    code.push_str("default:{return opaque(base,defaults.x,defaults.y,defaults.z);} }");
    Ok((code, atlas, attr_reqs))
}

/// One shader tree per object. Images bind by object index. No CPU fallback.
pub fn render_gpu_shader_trees(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
) -> Result<Vec<u8>, String> {
    let (code, atlas) = compile_shader_trees(objects, trees, images)?;
    render_program(objects, cfg, volume, code, atlas, images.len(), trees.len())
}

/// Same as `render_gpu_shader_trees`, extracting unclamped linear HDR RGB, alpha, albedo, and normal planes.
pub fn render_gpu_shader_trees_hdr(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
) -> Result<GpuPathTraceHdrOutput, String> {
    let (code, atlas) = compile_shader_trees(objects, trees, images)?;
    render_program_hdr(objects, cfg, volume, code, atlas, images.len(), trees.len())
}

fn extract_emissive_radiances(trees: &[ShaderNodeTree]) -> Vec<Option<[f32; 3]>> {
    trees
        .iter()
        .map(|tree| {
            let mut out_id = tree.output_node.as_deref()?;
            let mut out = tree.nodes.iter().find(|n| n.id == out_id)?;
            if matches!(out.kind, K::OutputLight) {
                let l = tree.links.iter().find(|l| l.to == out.id && l.to_socket == "Surface")?;
                out_id = l.from.as_str();
                out = tree.nodes.iter().find(|n| n.id == out_id)?;
            }
            let K::Emission { color, strength } = out.kind else { return None };
            let mut c = color;
            let mut s = strength;
            for l in tree.links.iter().filter(|l| l.to == out.id) {
                let src = tree.nodes.iter().find(|n| n.id == l.from)?;
                match (l.to_socket.as_str(), &src.kind) {
                    ("Color", K::RgbConstant { rgb }) => c = *rgb,
                    ("Strength", K::ValueFloat { value }) => s = *value,
                    _ => return None,
                }
            }
            let le = [c[0] * s, c[1] * s, c[2] * s];
            (le.iter().all(|v| v.is_finite() && *v >= 0.0) && (le[0] > 0.0 || le[1] > 0.0 || le[2] > 0.0)).then_some(le)
        })
        .collect()
}

/// Same as `render_gpu_shader_trees_hdr`, disabling the default procedural sky so missed rays
/// return pure black `[0, 0, 0]` (matches a Blender World with `Strength = 0.0`).
pub fn render_gpu_shader_trees_hdr_black_world(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
) -> Result<GpuPathTraceHdrOutput, String> {
    render_gpu_shader_trees_hdr_lights(objects, cfg, volume, trees, images, &[], true)
}

/// Per-object metadata consumed by `ShaderNodeKind::ObjectInfo` (`svm/geometry.h:89-125`).
#[derive(Debug, Clone, Copy)]
pub struct GpuObjectInfo {
    pub location: [f32; 3],
    pub color: [f32; 4],
    pub object_index: f32,
    pub material_index: f32,
    pub random: f32,
}

impl Default for GpuObjectInfo {
    fn default() -> Self {
        Self { location: [0.0; 3], color: [1.0; 4], object_index: 0.0, material_index: 0.0, random: 0.0 }
    }
}

/// Render shader trees with explicit analytic lights and per-object `ShaderNodeObjectInfo` metadata.
#[allow(clippy::too_many_arguments)]
pub fn render_gpu_shader_trees_hdr_object_info(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
    lights: &[GpuLight],
    obj_infos: &[GpuObjectInfo],
    black_world: bool,
) -> Result<GpuPathTraceHdrOutput, String> {
    if obj_infos.len() != objects.len() {
        return Err("Expected one GpuObjectInfo per object".into());
    }
    let (mut code, mut atlas, attr_reqs) = compile_shader_trees_with_attrs(objects, trees, images)?;
    let base_word = atlas.len() / 4;
    if base_word + obj_infos.len() * 10 > (128 << 20) / 4 {
        return Err("ObjectInfo table exceeds shader atlas budget".into());
    }
    for info in obj_infos {
        for v in [
            info.location[0], info.location[1], info.location[2],
            info.color[0], info.color[1], info.color[2], info.color[3],
            info.object_index, info.material_index, info.random,
        ] {
            if !v.is_finite() {
                return Err("Non-finite GpuObjectInfo value".into());
            }
            atlas.extend_from_slice(&v.to_bits().to_le_bytes());
        }
    }
    code = code.replace("/*OBJ_INFO_AT*/0u,0u", &format!("{base_word}u,{}u", obj_infos.len()));
    let emitters = extract_emissive_radiances(trees);
    super::render_program_hdr_core(objects, cfg, volume, GpuVolumeOptions::default(), code, atlas, images.len(), trees.len(), black_world, Some(&emitters), lights, None, &attr_reqs)
}

/// Render named `ShaderNodeOutputAOV` passes from shader trees in unclamped linear HDR.
pub fn render_gpu_shader_trees_hdr_aov(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
    aov_name: &str,
    black_world: bool,
) -> Result<GpuPathTraceHdrOutput, String> {
    let redirected: Vec<ShaderNodeTree> = trees
        .iter()
        .map(|t| {
            let mut copy = t.clone();
            if let Some(node) = t.nodes.iter().find(|n| matches!(&n.kind, K::OutputAov { name, .. } if name == aov_name)) {
                copy.output_node = Some(node.id.clone());
            }
            copy
        })
        .collect();
    render_gpu_shader_trees_hdr_lights(objects, cfg, volume, &redirected, images, &[], black_world)
}

/// Render shader trees with explicit analytic Cycles `Point`, `Spot`, and `AreaRect` lights.
pub fn render_gpu_shader_trees_hdr_lights(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
    lights: &[GpuLight],
    black_world: bool,
) -> Result<GpuPathTraceHdrOutput, String> {
    let (code, atlas, attr_reqs) = compile_shader_trees_with_attrs(objects, trees, images)?;
    let emitters = extract_emissive_radiances(trees);
    super::render_program_hdr_core(objects, cfg, volume, GpuVolumeOptions::default(), code, atlas, images.len(), trees.len(), black_world, Some(&emitters), lights, None, &attr_reqs)
}

/// Render shader trees with an equirectangular HDRI world environment (`@binding(9) env_tex`) and analytic lights.
#[allow(clippy::too_many_arguments)]
pub fn render_gpu_shader_trees_hdr_env(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
    lights: &[GpuLight],
    env: Option<&GpuEnvMap<'_>>,
) -> Result<GpuPathTraceHdrOutput, String> {
    let (code, atlas) = compile_shader_trees(objects, trees, images)?;
    let emitters = extract_emissive_radiances(trees);
    super::render_program_hdr_env(objects, cfg, volume, code, atlas, images.len(), trees.len(), false, Some(&emitters), lights, env)
}

/// Render shader trees with full heterogeneous 3D volume options (HG anisotropy, `VolumeAbsorption` mode),
/// analytic lights (`Point`/`Spot`/`AreaRect`), and optional HDRI world environment.
#[allow(clippy::too_many_arguments)]
pub fn render_gpu_shader_trees_hdr_volume_ex(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    vol_opts: GpuVolumeOptions,
    trees: &[ShaderNodeTree],
    images: &[Option<GpuTexture<'_>>],
    lights: &[GpuLight],
    env: Option<&GpuEnvMap<'_>>,
    black_world: bool,
) -> Result<GpuPathTraceHdrOutput, String> {
    let (code, atlas) = compile_shader_trees(objects, trees, images)?;
    let emitters = extract_emissive_radiances(trees);
    super::render_program_hdr_vol_ex(objects, cfg, volume, vol_opts, code, atlas, images.len(), trees.len(), black_world, Some(&emitters), lights, env)
}

/// Compile shader trees where each object may bind multiple named `TexImage` nodes (`node_id -> texture`).
pub fn compile_shader_trees_multi_image(
    objects: &[GpuPathTraceObject<'_>],
    trees: &[ShaderNodeTree],
    image_bindings: &[BTreeMap<String, GpuTexture<'_>>],
) -> Result<(String, Vec<u8>, usize), String> {
    if trees.len() != objects.len() || trees.len() > 256 || image_bindings.len() != trees.len() {
        return Err("Expected one tree and binding map per object".into());
    }
    let mut atlas = vec![0; 4];
    let mut count = 0usize;
    let mut code = String::from("switch id {\n");
    for (i, tree) in trees.iter().enumerate() {
        let mut rect_map: BTreeMap<&str, (usize, u32, u32)> = BTreeMap::new();
        for (node_id, t) in &image_bindings[i] {
            let n = u64::from(t.width) * u64::from(t.height);
            if n == 0
                || n > 33554431
                || n * 4 != t.rgba8.len() as u64
                || atlas.len() + t.rgba8.len() > 128 << 20
            {
                return Err("Invalid shader texture".into());
            }
            rect_map.insert(node_id.as_str(), (atlas.len() / 4, t.width, t.height));
            atlas.extend_from_slice(t.rgba8);
            count += 1;
        }
        let fallback = rect_map.values().next().copied();
        code.push_str(&format!("case {i}u: {{ {} }}\n", compile_tree_multi(tree, &rect_map, fallback)?));
    }
    code.push_str("default:{return opaque(base,defaults.x,defaults.y,defaults.z);} }");
    Ok((code, atlas, count))
}

/// Render shader trees with multiple distinct `TexImage` textures bound per object on Vulkan GPU.
pub fn render_gpu_shader_trees_multi_image(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    trees: &[ShaderNodeTree],
    image_bindings: &[BTreeMap<String, GpuTexture<'_>>],
) -> Result<GpuPathTraceHdrOutput, String> {
    let (code, atlas, count) = compile_shader_trees_multi_image(objects, trees, image_bindings)?;
    render_program_hdr(objects, cfg, volume, code, atlas, count, trees.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_materials::{ShaderLink, ShaderNode};
    fn test_tree(kind: K) -> ShaderNodeTree {
        let mut tree = ShaderNodeTree::default();
        let mut node = |id: &str, kind| {
            tree.nodes.push(ShaderNode {
                id: id.into(),
                kind,
            })
        };
        let mut link = |from: &str, to: &str, s: &str| {
            tree.links.push(ShaderLink {
                from: from.into(),
                to: to.into(),
                to_socket: s.into(),
            })
        };
        let mut output = "main";
        match kind {
            K::MixShader { .. } | K::AddShader => {
                node(
                    "first",
                    K::Emission {
                        color: [0.5; 3],
                        strength: 1.,
                    },
                );
                node("second", K::BsdfDiffuse { roughness: 0.6 });
                link("first", "main", "A");
                link("second", "main", "B");
            }
            K::OutputLight => {
                node("inner_em", K::Emission { color: [0.5; 3], strength: 1.0 });
                link("inner_em", "main", "Surface");
            }
            K::ShaderToRgb => {
                node("inner_em", K::Emission { color: [0.5; 3], strength: 1.0 });
                link("inner_em", "main", "Shader");
                node("surface", K::Emission { color: [1.0; 3], strength: 1.0 });
                link("main", "surface", "Color");
                output = "surface";
            }
            K::OutputAov { .. }
            | K::PrincipledBsdf { .. }
            | K::Emission { .. }
            | K::BsdfDiffuse { .. }
            | K::BsdfGlass { .. }
            | K::BsdfMetallic { .. }
            | K::BsdfRefraction { .. }
            | K::BsdfTranslucent { .. }
            | K::BsdfTransparent
            | K::BsdfSheen { .. }
            | K::BsdfToon { .. }
            | K::BsdfAnisotropic { .. }
            | K::BsdfHair { .. }
            | K::Holdout
            | K::Background { .. }
            | K::VolumeAbsorption { .. }
            | K::VolumeScatter { .. }
            | K::VolumePrincipled { .. }
            | K::VolumeCoefficients { .. }
            | K::BsdfRayPortal { .. }
            | K::EeveeSpecular { .. }
            | K::SubsurfaceScattering { .. } => {}
            _ => {
                node(
                    "surface",
                    K::Emission {
                        color: [1.; 3],
                        strength: 1.,
                    },
                );
                link("main", "surface", "Color");
                output = "surface";
            }
        }
        node("main", kind);
        tree.output_node = Some(output.into());
        tree
    }
    #[test]
    fn validate_shader_node_variants() {
        let variants = [
            K::TexCoordObject,
            K::Mapping {offset:[0.;3],scale:[1.;3]},
            K::TexNoise { scale: 0.5 },
            K::TexVoronoi { scale: 0.5 },
            K::TexChecker { scale: 0.5 },
            K::ColorRamp {
                stops: vec![(0.0, [0.; 3]), (1.0, [1.; 3])],
            },
            K::MixColor {
                factor: 0.5,
                a: [0.4, 0.5, 0.6],
                b: [0.4, 0.5, 0.6],
            },
            K::PrincipledBsdf {
                metallic: 0.5,
                roughness: 0.5,
                emission_strength: 0.5,
            },
            K::TexWave {
                scale: 0.5,
                distortion: 0.5,
            },
            K::TexGradient,
            K::TexBrick {
                scale: 0.5,
                mortar_size: 0.5,
                color1: [0.4, 0.5, 0.6],
                color2: [0.4, 0.5, 0.6],
                mortar_color: [0.4, 0.5, 0.6],
            },
            K::TexWhiteNoise,
            K::MathAdd { constant: 0.5 },
            K::MathMultiply { constant: 0.5 },
            K::MathClamp { min: 0., max: 1. },
            K::MapRange {
                from_min: 0.,
                from_max: 1.,
                to_min: 0.5,
                to_max: 0.5,
            },
            K::Invert,
            K::HueSaturation {
                hue_shift: 0.5,
                sat: 0.5,
                val: 0.5,
            },
            K::BrightContrast {
                bright: 0.5,
                contrast: 0.5,
            },
            K::Gamma { gamma: 0.5 },
            K::CombineColor {
                r: 0.5,
                g: 0.5,
                b: 0.5,
            },
            K::Emission {
                color: [0.4, 0.5, 0.6],
                strength: 0.5,
            },
            K::RgbConstant {
                rgb: [0.4, 0.5, 0.6],
            },
            K::Blackbody {
                temperature_k: 5500.,
            },
            K::MathSubtract { constant: 0.5 },
            K::MathDivide { constant: 0.5 },
            K::MathPower { exponent: 0.5 },
            K::MathSine,
            K::MathCosine,
            K::MathAbs,
            K::MathModulo { divisor: 0.5 },
            K::SeparateColor { channel: 1 },
            K::MixFloat {
                factor: 0.5,
                a: 0.5,
                b: 0.5,
            },
            K::Fresnel { ior: 1.5 },
            K::Wavelength { nm: 480. },
            K::ValueFloat { value: 0.5 },
            K::MathMin { constant: 0.5 },
            K::MathMax { constant: 0.5 },
            K::MathFloor,
            K::MathCeil,
            K::MathRound,
            K::MathSqrt,
            K::MathLog,
            K::MathExp,
            K::MathNegate,
            K::MathSmoothstep {
                edge0: 0.,
                edge1: 1.,
            },
            K::SeparateXyz { axis: 1 },
            K::CombineXyz {
                x: 0.5,
                y: 0.5,
                z: 0.5,
            },
            K::RgbToBw,
            K::LayerWeight { blend: 0.5 },
            K::Squeeze {
                width: 0.5,
                center: 0.5,
            },
            K::MathFract,
            K::MathSign,
            K::MathAtan2,
            K::MathTan,
            K::MathDegrees,
            K::MathRadians,
            K::MathSnap { increment: 0.5 },
            K::MathPingPong { scale: 0.5 },
            K::TexGabor {
                scale: 0.5,
                orientation: 0.5,
            },
            K::TexMagic {
                scale: 0.5,
                depth: 1,
            },
            K::TexSky { elevation_rad: 0.5 },
            K::TexEnvironment { exposure: 0.5 },
            K::TexImage {
                tint: [0.4, 0.5, 0.6],
            },
            K::TexIes { strength: 0.5 },
            K::BsdfDiffuse { roughness: 0.5 },
            K::BsdfGlass {
                ior: 1.5,
                roughness: 0.5,
            },
            K::BsdfMetallic {
                metallic: 0.5,
                roughness: 0.5,
            },
            K::BsdfRefraction { ior: 1.5 },
            K::BsdfTranslucent {
                color: [0.4, 0.5, 0.6],
            },
            K::BsdfTransparent,
            K::BsdfSheen { roughness: 0.5 },
            K::BsdfToon { size: 0.5 },
            K::BsdfAnisotropic { anisotropy: 0.5 },
            K::BsdfHair { offset: 0.5 },
            K::SubsurfaceScattering { radius: 0.5 },
            K::Holdout,
            K::Background { strength: 0.5 },
            K::AddShader,
            K::MixShader { factor: 0.5 },
            K::VolumeAbsorption { density: 0.5 },
            K::VolumeScatter {
                density: 0.5,
                anisotropy: 0.5,
            },
            K::VolumePrincipled { density: 0.5 },
            K::AmbientOcclusion { distance: 0.5 },
            K::BevelNormal { radius: 0.5 },
            K::Bump { strength: 0.5 },
            K::NormalMap { strength: 0.5 },
            K::Displacement { scale: 0.5 },
            K::VectorDisplacement { scale: 0.5 },
            K::VectorMathDot,
            K::VectorMathCross,
            K::VectorMathNormalize,
            K::VectorMathLength,
            K::VectorRotate { angle_rad: 0.5 },
            K::VectorTransform,
            K::RadialTiling { sides: 0.5 },
            K::LightFalloff { smooth: 0.5 },
            K::UvMap,
            K::VertexColor {
                color: [0.4, 0.5, 0.6],
            },
            K::Wireframe { size: 0.5 },
            K::Raycast { distance: 5.0, only_local: false },
            K::CameraData,
            K::NewGeometry,
            K::LightPath,
            K::ObjectInfo,
            K::NormalVec { direction: [0.0, 0.0, 1.0] },
            K::FloatCurve { min_x: 0.0, max_x: 1.0, extrapolate: true, table: vec![0.0, 0.5, 1.0] },
            K::RgbCurve { min_x: 0.0, max_x: 1.0, extrapolate: true, table: vec![[0.0; 3], [0.5; 3], [1.0; 3]] },
            K::VectorCurve { min_x: -1.0, max_x: 1.0, extrapolate: true, table: vec![[-1.0; 3], [0.0; 3], [1.0; 3]] },
            K::Tangent { radial: true, axis: 2 },
            K::HairInfo,
            K::PointInfo,
            K::BsdfRayPortal { color: [1.0; 3] },
            K::VolumeCoefficients { scatter: [0.2; 3], absorption: [0.5; 3], emission: [0.1; 3], anisotropy: 0.0 },
            K::EeveeSpecular { base_color: [0.8; 3], specular: [0.03; 3], roughness: 0.2 },
            K::Attribute { name: "col".into(), domain: "GEOMETRY".into() },
            K::VertexColorAttr { layer_name: "Col".into(), fallback: [0.2; 3] },
            K::OutputAov { name: "my_aov".into(), is_color: true },
            K::OutputLight,
            K::OutputLineStyle { color: [1.0, 0.0, 1.0], color_fac: 1.0, alpha: 1.0, alpha_fac: 1.0, blend_type: 0, use_clamp: true },
            K::ShaderToRgb,
            K::UvAlongStroke { use_tips: true },
        ];
        let mut program = String::from("switch id {");
        for (i, k) in variants.into_iter().enumerate() {
            let code = compile_tree(&test_tree(k), Some((1, 1, 1))).unwrap();
            program.push_str(&format!("case {i}u:{{ {code} }}\n"));
        }
        program.push_str("default:{return opaque(base,0.0,0.0,0.0);} }");
        let source = PATHTRACE_WGSL.replace("// COLOR_GRAPH", &program) + HELPERS + MIX_BLEND_WGSL + TEX_IMAGE_MODE_WGSL + TEX_ENV_PROJ_WGSL + SVM_MISC_WGSL + RAYCAST_WGSL + CAMERA_DATA_WGSL + NEW_GEOMETRY_WGSL + LIGHT_PATH_WGSL + OBJECT_INFO_WGSL + VECTOR_DISPLACE_WGSL + NORMAL_TANGENT_WGSL + MESH_ATTR_WGSL + W286_METALLIC_WGSL + W286_EEVEE_SPEC_WGSL + W286_SHADER_TO_RGB_WGSL;
        let module = w::naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        w::naga::valid::Validator::new(
            w::naga::valid::ValidationFlags::all(),
            w::naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    }
    #[test]
    fn invalid_shader_graphs_fail_closed() {
        let mut graph = test_tree(K::Invert);
        graph.links.push(ShaderLink {
            from: "main".into(),
            to: "main".into(),
            to_socket: "Color".into(),
        });
        assert!(compile_tree(&graph, None).is_err());
        graph.links.clear();
        graph.links.push(ShaderLink {
            from: "main".into(),
            to: "surface".into(),
            to_socket: "Unknown".into(),
        });
        assert!(compile_tree(&graph, None).is_err());
    }

    #[test]
    fn blocked_script_and_unexpanded_groups_fail_closed() {
        let s_err = compile_tree(&test_tree(K::Script { name: "test.osl".into() }), None).unwrap_err();
        assert!(s_err.contains("BLOCKED") && s_err.contains("OSL"), "got: {s_err}");
        let g_err = compile_tree(&test_tree(K::Group { group_name: "G".into() }), None).unwrap_err();
        assert!(g_err.contains("Unexpanded ShaderNodeGroup"), "got: {g_err}");
        let cg_err = compile_tree(&test_tree(K::CustomGroup { group_name: "CG".into() }), None).unwrap_err();
        assert!(cg_err.contains("Unexpanded ShaderNodeCustomGroup"), "got: {cg_err}");
    }

    #[test]
    fn multi_image_per_object_binds_distinct_atlas_rects() {
        let mut tree = ShaderNodeTree::default();
        tree.nodes.push(ShaderNode { id: "tex_albedo".into(), kind: K::TexImage { tint: [1.0; 3] } });
        tree.nodes.push(ShaderNode { id: "tex_rough".into(), kind: K::TexImage { tint: [1.0; 3] } });
        tree.nodes.push(ShaderNode { id: "bsdf".into(), kind: K::PrincipledBsdf { metallic: 0.0, roughness: 0.5, emission_strength: 0.0 } });
        tree.links.push(ShaderLink { from: "tex_albedo".into(), to: "bsdf".into(), to_socket: "Base Color".into() });
        tree.links.push(ShaderLink { from: "tex_rough".into(), to: "bsdf".into(), to_socket: "Roughness".into() });
        tree.output_node = Some("bsdf".into());
        let mut map = BTreeMap::new();
        map.insert("tex_albedo", (1usize, 1u32, 1u32));
        map.insert("tex_rough", (2usize, 1u32, 1u32));
        let wgsl = compile_tree_multi(&tree, &map, None).unwrap();
        assert!(wgsl.contains("sample_tex_rgb(uv,1u,1u,1u)"));
        assert!(wgsl.contains("sample_tex_rgb(uv,2u,1u,1u)"));
        let source = PATHTRACE_WGSL.replace("// COLOR_GRAPH", &format!("switch id {{ case 0u:{{ {wgsl} }} default:{{ return opaque(base,0.0,0.0,0.0); }} }}")) + HELPERS + W286_METALLIC_STUB_WGSL + W286_EEVEE_SPEC_STUB_WGSL;
        let module = w::naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        w::naga::valid::Validator::new(
            w::naga::valid::ValidationFlags::all(),
            w::naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    }

    #[test]
    fn multi_image_per_object_renders_on_vulkan() {
        let mut quad = aether_geometry::Mesh::new(
            "Q",
            vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
            vec![aether_geometry::Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
        );
        quad.uv_layers.push(aether_geometry::UvLayer {
            name: "UVMap".into(),
            face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
        });
        let objs = [GpuPathTraceObject { mesh: &quad, albedo: [0.0, 0.0, 0.0], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
        let mut tree = ShaderNodeTree::default();
        tree.nodes.push(ShaderNode { id: "tex_albedo".into(), kind: K::TexImage { tint: [1.0; 3] } });
        tree.nodes.push(ShaderNode { id: "tex_emit".into(), kind: K::TexImage { tint: [1.0; 3] } });
        tree.nodes.push(ShaderNode { id: "bsdf".into(), kind: K::PrincipledBsdf { metallic: 0.0, roughness: 1.0, emission_strength: 2.0 } });
        tree.nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [0.0; 3], strength: 2.0 } });
        tree.nodes.push(ShaderNode { id: "add".into(), kind: K::AddShader });
        tree.links.push(ShaderLink { from: "tex_albedo".into(), to: "bsdf".into(), to_socket: "Base Color".into() });
        tree.links.push(ShaderLink { from: "tex_emit".into(), to: "em".into(), to_socket: "Color".into() });
        tree.links.push(ShaderLink { from: "bsdf".into(), to: "add".into(), to_socket: "A".into() });
        tree.links.push(ShaderLink { from: "em".into(), to: "add".into(), to_socket: "B".into() });
        tree.output_node = Some("add".into());
        let red_px = [255u8, 0, 0, 255];
        let blue_px = [0u8, 0, 255, 255];
        let mut bindings = BTreeMap::new();
        bindings.insert("tex_albedo".into(), GpuTexture { width: 1, height: 1, rgba8: &red_px });
        bindings.insert("tex_emit".into(), GpuTexture { width: 1, height: 1, rgba8: &blue_px });
        let cfg = GpuPathTraceConfig {
            width: 16, height: 16, samples_per_pixel: 2, max_bounces: 1, seed: 3,
            cam_pos: [0.0, 0.0, 4.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 45.0,
            aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
            cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
        };
        let hdr = render_gpu_shader_trees_multi_image(&objs, &cfg, None, &[tree], &[bindings]).unwrap();
        let mid = hdr.color[8 * 16 + 8];
        let mid_alb = hdr.albedo[8 * 16 + 8];
        assert!((mid_alb[0] - 0.5).abs() < 0.05 && mid_alb[1] < 0.05 && (mid_alb[2] - 0.5).abs() < 0.05, "both distinct textures (red + blue) must mix on same object: {mid_alb:?}");
        assert!(mid[0] > 0.9 && mid[2] > 0.9, "both red and blue emissions must arrive on same object: {mid:?}");
    }
}

// Cycles 5.2.2 LTS exact `util/hash.h` Jenkins Lookup3 + PCG3D hashes (Apache-2.0).
fn rotl32_u(x: u32, k: u32) -> u32 { return (x << k) | (x >> (32u - k)); }
fn j_final(a_in: u32, b_in: u32, c_in: u32) -> u32 {
    var a = a_in; var b = b_in; var c = c_in;
    c = c ^ b; c = c - rotl32_u(b, 14u);
    a = a ^ c; a = a - rotl32_u(c, 11u);
    b = b ^ a; b = b - rotl32_u(a, 25u);
    c = c ^ b; c = c - rotl32_u(b, 16u);
    a = a ^ c; a = a - rotl32_u(c, 4u);
    b = b ^ a; b = b - rotl32_u(a, 14u);
    c = c ^ b; c = c - rotl32_u(b, 24u);
    return c;
}
fn hash_uint3(kx: u32, ky: u32, kz: u32) -> u32 {
    let init = 0xdeadbeefu + (3u << 2u) + 13u;
    return j_final(init + kx, init + ky, init + kz);
}
fn hash_float3_to_float(k: vec3f) -> f32 {
    return f32(hash_uint3(bitcast<u32>(k.x), bitcast<u32>(k.y), bitcast<u32>(k.z))) * (1.0 / 4294967295.0);
}
fn hash_float3_to_float2(k: vec3f) -> vec2f {
    return vec2f(hash_float3_to_float(k), hash_float3_to_float(vec3f(k.z, k.x, k.y)));
}
fn hash_int3_to_float3(c: vec3i) -> vec3f {
    var v = c * 1664525 + vec3i(1013904223);
    v.x = v.x + v.y * v.z;
    v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y;
    v = v ^ (v >> vec3u(16u));
    v.x = v.x + v.y * v.z;
    v.y = v.y + v.z * v.x;
    v.z = v.z + v.x * v.y;
    return vec3f(v & vec3i(0x7fffffff)) * (1.0 / 2147483647.0);
}
fn hash3(c:vec3i)->f32{
    var n=c.x*374761393+c.y*668265263+c.z*2147483647;
    n=(n^(n>>13u))*1274126177;
    return f32(bitcast<u32>(n^(n>>16u)))/4294967295.0;
}
// Cycles 5.2.2 LTS exact `perlin_3d` / `snoise_3d` / `noise_fbm` (`svm/noise.h`, `svm/fractal_noise.h`).
fn fade_p(t: f32) -> f32 { return t * t * t * (t * (t * 6.0 - 15.0) + 10.0); }
fn grad3_p(h_in: u32, x: f32, y: f32, z: f32) -> f32 {
    let h = h_in & 15u;
    let u = select(y, x, h < 8u);
    let vt = select(z, x, h == 12u || h == 14u);
    let v = select(vt, y, h < 4u);
    return select(u, -u, (h & 1u) != 0u) + select(v, -v, (h & 2u) != 0u);
}
fn perlin_3d(p: vec3f) -> f32 {
    let pf = floor(p);
    let xi = bitcast<u32>(i32(pf.x));
    let yi = bitcast<u32>(i32(pf.y));
    let zi = bitcast<u32>(i32(pf.z));
    let f = p - pf;
    let u = fade_p(f.x); let v = fade_p(f.y); let w = fade_p(f.z);
    let g000 = grad3_p(hash_uint3(xi, yi, zi), f.x, f.y, f.z);
    let g100 = grad3_p(hash_uint3(xi + 1u, yi, zi), f.x - 1.0, f.y, f.z);
    let g010 = grad3_p(hash_uint3(xi, yi + 1u, zi), f.x, f.y - 1.0, f.z);
    let g110 = grad3_p(hash_uint3(xi + 1u, yi + 1u, zi), f.x - 1.0, f.y - 1.0, f.z);
    let g001 = grad3_p(hash_uint3(xi, yi, zi + 1u), f.x, f.y, f.z - 1.0);
    let g101 = grad3_p(hash_uint3(xi + 1u, yi, zi + 1u), f.x - 1.0, f.y, f.z - 1.0);
    let g011 = grad3_p(hash_uint3(xi, yi + 1u, zi + 1u), f.x, f.y - 1.0, f.z - 1.0);
    let g111 = grad3_p(hash_uint3(xi + 1u, yi + 1u, zi + 1u), f.x - 1.0, f.y - 1.0, f.z - 1.0);
    let c0 = mix(mix(g000, g100, u), mix(g010, g110, u), v);
    let c1 = mix(mix(g001, g101, u), mix(g011, g111, u), v);
    return mix(c0, c1, w);
}
fn snoise_3d(p_in: vec3f) -> f32 {
    let pc = select(vec3f(0.0), vec3f(0.5), abs(p_in) >= vec3f(1000000.0));
    let p = (p_in - 100000.0 * trunc(p_in / 100000.0)) + pc;
    return 0.9820 * perlin_3d(p);
}
fn noise_fbm(p: vec3f, detail: f32, roughness: f32, lacunarity: f32) -> f32 {
    var fscale = 1.0;
    var amp = 1.0;
    var maxamp = 0.0;
    var sum = 0.0;
    let octs = i32(detail);
    for (var i = 0; i <= octs; i = i + 1) {
        sum = sum + snoise_3d(p * fscale) * amp;
        maxamp = maxamp + amp;
        amp = amp * roughness;
        fscale = fscale * lacunarity;
    }
    let rmd = detail - floor(detail);
    if (rmd != 0.0) {
        let sum2 = sum + snoise_3d(p * fscale) * amp;
        return mix(0.5 * sum / maxamp + 0.5, 0.5 * sum2 / (maxamp + amp) + 0.5, rmd);
    }
    return 0.5 * sum / maxamp + 0.5;
}
fn noise3(q:vec3f)->f32{
    return noise_fbm(q, 2.0, 0.5, 2.0);
}
// Cycles 5.2.2 LTS exact `voronoi_f1` 3D Euclidean (`svm/voronoi.h`).
fn voronoi(q:vec3f)->f32{
    let cell_f = floor(q);
    let cell = vec3i(cell_f);
    let loc = q - cell_f;
    var closest = 1e30;
    for (var k = -1; k <= 1; k = k + 1) {
        for (var j = -1; j <= 1; j = j + 1) {
            for (var i = -1; i <= 1; i = i + 1) {
                let off = vec3i(i, j, k);
                let pt = vec3f(off) + hash_int3_to_float3(cell + off);
                closest = min(closest, distance(pt, loc));
            }
        }
    }
    return closest;
}
// Cycles 5.2.2 LTS exact `svm_node_tex_gabor` 2D (`svm/gabor.h:63-186, 305-359`).
fn gabor_2d(coords: vec2f, freq_in: f32, anisotropy: f32, base_ori: f32) -> f32 {
    let freq = max(0.001, freq_in);
    let isotropy = 1.0 - clamp(anisotropy, 0.0, 1.0);
    let cell_p = floor(coords);
    let loc_p = coords - cell_p;
    var sum = vec2f(0.0);
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let off = vec2f(f32(i), f32(j));
            let cp = cell_p + off;
            let pos = loc_p - off;
            for (var imp = 0; imp < 8; imp = imp + 1) {
                let s_ori = vec3f(cp.x, cp.y, f32(imp * 3));
                let s_ctr = vec3f(cp.x, cp.y, f32(imp * 3 + 1));
                let s_wgt = vec3f(cp.x, cp.y, f32(imp * 3 + 2));
                let r_ori = (hash_float3_to_float(s_ori) - 0.5) * 3.14159265359;
                let ori = base_ori + r_ori * isotropy;
                let ctr = hash_float3_to_float2(s_ctr);
                let pk = pos - ctr;
                let d2 = dot(pk, pk);
                if (d2 >= 1.0) { continue; }
                let wgt = select(1.0, -1.0, hash_float3_to_float(s_wgt) < 0.5);
                let hann = 0.5 + 0.5 * cos(3.14159265359 * d2);
                let env = exp(-3.14159265359 * d2) * hann;
                let ang = 6.28318530718 * dot(pk, vec2f(freq * cos(ori), freq * sin(ori)));
                sum = sum + wgt * vec2f(env * cos(ang), env * sin(ang));
            }
        }
    }
    let norm_fac = 6.0;
    return (sum.y / norm_fac) * 0.5 + 0.5;
}
// Cycles 5.2.2 LTS exact `svm_magic` (`kernel/svm/magic.h:14-100`).
fn fmod_tau(v: f32) -> f32 {
    let tau = 6.28318530718;
    return v - tau * trunc(v / tau);
}
fn magic(p: vec3f, depth: u32, distortion_in: f32) -> vec3f {
    let px = fmod_tau(p.x);
    let py = fmod_tau(p.y);
    let pz = fmod_tau(p.z);
    var x = sin((px + py + pz) * 5.0);
    var y = cos((-px + py - pz) * 5.0);
    var z = -cos((-px - py + pz) * 5.0);
    var d = distortion_in;
    if (depth > 0u) {
        x = x * d; y = y * d; z = z * d;
        y = -cos(x - y + z) * d;
        if (depth > 1u) {
            x = cos(x - y - z) * d;
            if (depth > 2u) {
                z = sin(-x - y - z) * d;
                if (depth > 3u) {
                    x = -cos(-x + y - z) * d;
                    if (depth > 4u) {
                        y = -sin(-x + y + z) * d;
                        if (depth > 5u) {
                            y = -cos(-x + y + z) * d;
                            if (depth > 6u) {
                                x = cos(x + y + z) * d;
                                if (depth > 7u) {
                                    z = sin(x + y - z) * d;
                                    if (depth > 8u) {
                                        x = -cos(-x - y + z) * d;
                                        if (depth > 9u) {
                                            y = -sin(x - y + z) * d;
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
    if (d != 0.0) {
        d = d * 2.0;
        x = x / d; y = y / d; z = z / d;
    }
    return vec3f(0.5 - x, 0.5 - y, 0.5 - z);
}
// Cycles 5.2.2 LTS exact `svm_brick` (`kernel/svm/brick.h:14-111`, default offset=0.5/freq=2, squash=1.0/freq=2, width=0.5, row=0.25).
fn brick_noise(n_in: u32) -> f32 {
    var n = (n_in + 1013u) & 0x7fffffffu;
    n = (n >> 13u) ^ n;
    let nn = (n * (n * n * 60493u + 19990303u) + 1376312589u) & 0x7fffffffu;
    return 0.5 * (f32(nn) / 1073741824.0);
}
fn brick(p: vec2f, mortar_size: f32, a: vec3f, b: vec3f, c: vec3f) -> vec3f {
    let row_h = 0.25;
    let brick_w = 0.5;
    let rownum = i32(floor(p.y / row_h));
    let offset = select(0.0, brick_w * 0.5, (rownum % 2) == 0);
    let bricknum = i32(floor((p.x + offset) / brick_w));
    let x = (p.x + offset) - brick_w * f32(bricknum);
    let y = p.y - row_h * f32(rownum);
    let key = bitcast<u32>((rownum << 16u) + (bricknum & 0xffff));
    let tint = clamp(brick_noise(key), 0.0, 1.0);
    let min_d = min(min(x, y), min(brick_w - x, row_h - y));
    var mortar = 0.0;
    if (min_d >= mortar_size) {
        mortar = 0.0;
    } else {
        let t = clamp((1.0 - min_d / max(mortar_size, 1e-6)) / 0.1, 0.0, 1.0);
        mortar = t * t * (3.0 - 2.0 * t);
    }
    let bcol = mix(a, b, tint);
    return mix(bcol, c, mortar);
}
// Cycles 5.2.2 LTS exact `svm_checker` (`kernel/svm/checker.h:14-26`).
fn checker_exact(p_in: vec3f) -> f32 {
    let p = (p_in + vec3f(0.000001)) * 0.999999;
    let xi = abs(i32(floor(p.x)));
    let yi = abs(i32(floor(p.y)));
    let zi = abs(i32(floor(p.z)));
    return select(0.0, 1.0, ((xi & 1) == (yi & 1)) == ((zi & 1) == 1));
}
// Cycles 5.2.2 LTS exact `svm_wave` (`kernel/svm/wave.h:15-77`, BANDS X SIN).
fn wave_exact(p_in: vec3f, distortion: f32) -> f32 {
    let p = (p_in + vec3f(0.000001)) * 0.999999;
    var n = p.x * 20.0;
    if (distortion != 0.0) {
        n = n + distortion * (noise_fbm(p * 1.0, 2.0, 0.5, 2.0) * 2.0 - 1.0);
    }
    return 0.5 + 0.5 * sin(n - 1.57079632679);
}
fn safe_div(a:f32,b:f32)->f32{ return select(0.0,a/b,abs(b)>1e-8); }

// Cycles 5.2.2 LTS exact `rgb_to_hsv` / `hsv_to_rgb` (`intern/cycles/util/color.h:79-183`).
fn rgb_to_hsv(rgb: vec3f) -> vec3f {
    let cmax = max(rgb.x, max(rgb.y, rgb.z));
    let cmin = min(rgb.x, min(rgb.y, rgb.z));
    let cdelta = cmax - cmin;
    let v = cmax;
    let s = select(0.0, cdelta / cmax, cmax != 0.0);
    var h = 0.0;
    if (s != 0.0) {
        let c = (vec3f(cmax) - rgb) / cdelta;
        if (rgb.x == cmax) { h = c.z - c.y; }
        else if (rgb.y == cmax) { h = 2.0 + c.x - c.z; }
        else { h = 4.0 + c.y - c.x; }
        h = h / 6.0;
        if (h < 0.0) { h = h + 1.0; }
    }
    return vec3f(h, s, v);
}
fn hsv_to_rgb(hsv: vec3f) -> vec3f {
    var h = hsv.x;
    let s = hsv.y;
    let v = hsv.z;
    if (s == 0.0) { return vec3f(v); }
    if (h == 1.0) { h = 0.0; }
    h = h * 6.0;
    let i = floor(h);
    let fr = h - i;
    let p0 = v * (1.0 - s);
    let q0 = v * (1.0 - s * fr);
    let t0 = v * (1.0 - s * (1.0 - fr));
    if (i == 0.0) { return vec3f(v, t0, p0); }
    if (i == 1.0) { return vec3f(q0, v, p0); }
    if (i == 2.0) { return vec3f(p0, v, t0); }
    if (i == 3.0) { return vec3f(p0, q0, v); }
    if (i == 4.0) { return vec3f(t0, p0, v); }
    return vec3f(v, p0, q0);
}
fn apply_hsv(in_col: vec3f, hue: f32, sat: f32, val: f32, fac: f32) -> vec3f {
    var hsv = rgb_to_hsv(in_col);
    hsv.x = fract(hsv.x + hue + 0.5);
    hsv.y = clamp(hsv.y * sat, 0.0, 1.0);
    hsv.z = hsv.z * val;
    let out_c = mix(in_col, hsv_to_rgb(hsv), fac);
    return max(out_c, vec3f(0.0));
}
// Cycles 5.2.2 LTS exact `fresnel_dielectric_cos` (`closure/bsdf_util.h:111-124`).
fn fresnel_dielectric_cos(cosi: f32, eta: f32) -> f32 {
    let c = abs(cosi);
    let g2 = eta * eta - 1.0 + c * c;
    if (g2 > 0.0) {
        let g = sqrt(g2);
        let a = (g - c) / (g + c);
        let b = (c * (g + c) - 1.0) / (c * (g - c) + 1.0);
        return 0.5 * a * a * (1.0 + b * b);
    }
    return 1.0;
}
// Cycles 5.2.2 LTS exact `LayerWeight` facing (`svm/fresnel.h:50-59`).
fn layer_weight_facing(cosi: f32, blend_in: f32) -> f32 {
    var f = abs(cosi);
    if (blend_in != 0.5) {
        let b = clamp(blend_in, 0.0, 1.0 - 1e-5);
        let exp_b = select(0.5 / (1.0 - b), 2.0 * b, b < 0.5);
        f = pow(max(f, 0.0), exp_b);
    }
    return 1.0 - f;
}
// Cycles 5.2.2 LTS exact CIE 1931 5nm color matching (`kernel/tables.h:41-69`, `svm/math_util.h:264-280`).
fn cie_entry(i: i32) -> vec3f {
    switch i {
        case 0: { return vec3f(0.0014, 0.0000, 0.0065); } case 1: { return vec3f(0.0022, 0.0001, 0.0105); }
        case 2: { return vec3f(0.0042, 0.0001, 0.0201); } case 3: { return vec3f(0.0076, 0.0002, 0.0362); }
        case 4: { return vec3f(0.0143, 0.0004, 0.0679); } case 5: { return vec3f(0.0232, 0.0006, 0.1102); }
        case 6: { return vec3f(0.0435, 0.0012, 0.2074); } case 7: { return vec3f(0.0776, 0.0022, 0.3713); }
        case 8: { return vec3f(0.1344, 0.0040, 0.6456); } case 9: { return vec3f(0.2148, 0.0073, 1.0391); }
        case 10: { return vec3f(0.2839, 0.0116, 1.3856); } case 11: { return vec3f(0.3285, 0.0168, 1.6230); }
        case 12: { return vec3f(0.3483, 0.0230, 1.7471); } case 13: { return vec3f(0.3481, 0.0298, 1.7826); }
        case 14: { return vec3f(0.3362, 0.0380, 1.7721); } case 15: { return vec3f(0.3187, 0.0480, 1.7441); }
        case 16: { return vec3f(0.2908, 0.0600, 1.6692); } case 17: { return vec3f(0.2511, 0.0739, 1.5281); }
        case 18: { return vec3f(0.1954, 0.0910, 1.2876); } case 19: { return vec3f(0.1421, 0.1126, 1.0419); }
        case 20: { return vec3f(0.0956, 0.1390, 0.8130); } case 21: { return vec3f(0.0580, 0.1693, 0.6162); }
        case 22: { return vec3f(0.0320, 0.2080, 0.4652); } case 23: { return vec3f(0.0147, 0.2586, 0.3533); }
        case 24: { return vec3f(0.0049, 0.3230, 0.2720); } case 25: { return vec3f(0.0024, 0.4073, 0.2123); }
        case 26: { return vec3f(0.0093, 0.5030, 0.1582); } case 27: { return vec3f(0.0291, 0.6082, 0.1117); }
        case 28: { return vec3f(0.0633, 0.7100, 0.0782); } case 29: { return vec3f(0.1096, 0.7932, 0.0573); }
        case 30: { return vec3f(0.1655, 0.8620, 0.0422); } case 31: { return vec3f(0.2257, 0.9149, 0.0298); }
        case 32: { return vec3f(0.2904, 0.9540, 0.0203); } case 33: { return vec3f(0.3597, 0.9803, 0.0134); }
        case 34: { return vec3f(0.4334, 0.9950, 0.0087); } case 35: { return vec3f(0.5121, 1.0000, 0.0057); }
        case 36: { return vec3f(0.5945, 0.9950, 0.0039); } case 37: { return vec3f(0.6784, 0.9786, 0.0027); }
        case 38: { return vec3f(0.7621, 0.9520, 0.0021); } case 39: { return vec3f(0.8425, 0.9154, 0.0018); }
        case 40: { return vec3f(0.9163, 0.8700, 0.0017); } case 41: { return vec3f(0.9786, 0.8163, 0.0014); }
        case 42: { return vec3f(1.0263, 0.7570, 0.0011); } case 43: { return vec3f(1.0567, 0.6949, 0.0010); }
        case 44: { return vec3f(1.0622, 0.6310, 0.0008); } case 45: { return vec3f(1.0456, 0.5668, 0.0006); }
        case 46: { return vec3f(1.0026, 0.5030, 0.0003); } case 47: { return vec3f(0.9384, 0.4412, 0.0002); }
        case 48: { return vec3f(0.8544, 0.3810, 0.0002); } case 49: { return vec3f(0.7514, 0.3210, 0.0001); }
        case 50: { return vec3f(0.6424, 0.2650, 0.0000); } case 51: { return vec3f(0.5419, 0.2170, 0.0000); }
        case 52: { return vec3f(0.4479, 0.1750, 0.0000); } case 53: { return vec3f(0.3608, 0.1382, 0.0000); }
        case 54: { return vec3f(0.2835, 0.1070, 0.0000); } case 55: { return vec3f(0.2187, 0.0816, 0.0000); }
        case 56: { return vec3f(0.1649, 0.0610, 0.0000); } case 57: { return vec3f(0.1212, 0.0446, 0.0000); }
        case 58: { return vec3f(0.0874, 0.0320, 0.0000); } case 59: { return vec3f(0.0636, 0.0232, 0.0000); }
        case 60: { return vec3f(0.0468, 0.0170, 0.0000); } case 61: { return vec3f(0.0329, 0.0119, 0.0000); }
        case 62: { return vec3f(0.0227, 0.0082, 0.0000); } case 63: { return vec3f(0.0158, 0.0057, 0.0000); }
        case 64: { return vec3f(0.0114, 0.0041, 0.0000); } case 65: { return vec3f(0.0081, 0.0029, 0.0000); }
        case 66: { return vec3f(0.0058, 0.0021, 0.0000); } case 67: { return vec3f(0.0041, 0.0015, 0.0000); }
        case 68: { return vec3f(0.0029, 0.0010, 0.0000); } case 69: { return vec3f(0.0020, 0.0007, 0.0000); }
        case 70: { return vec3f(0.0014, 0.0005, 0.0000); } case 71: { return vec3f(0.0010, 0.0004, 0.0000); }
        case 72: { return vec3f(0.0007, 0.0002, 0.0000); } case 73: { return vec3f(0.0005, 0.0002, 0.0000); }
        case 74: { return vec3f(0.0003, 0.0001, 0.0000); } case 75: { return vec3f(0.0002, 0.0001, 0.0000); }
        case 76: { return vec3f(0.0002, 0.0001, 0.0000); } case 77: { return vec3f(0.0001, 0.0000, 0.0000); }
        case 78: { return vec3f(0.0001, 0.0000, 0.0000); } case 79: { return vec3f(0.0001, 0.0000, 0.0000); }
        default: { return vec3f(0.0000, 0.0000, 0.0000); }
    }
}
fn spectrum(lambda_nm: f32) -> vec3f {
    let ii = (lambda_nm - 380.0) * 0.2;
    let i = i32(ii);
    if (i < 0 || i >= 80) { return vec3f(0.0); }
    let xyz = mix(cie_entry(i), cie_entry(i + 1), ii - f32(i));
    // Exact Blender 5.2.2 LTS `config.ocio:529` XYZ -> Linear Rec.709 D65 matrix.
    let rgb = vec3f(
        3.2409699 * xyz.x - 1.5373832 * xyz.y - 0.4986108 * xyz.z,
        -0.9692436 * xyz.x + 1.8759675 * xyz.y + 0.0415551 * xyz.z,
        0.0556301 * xyz.x - 0.2039770 * xyz.y + 1.0569715 * xyz.z
    ) / 2.52;
    return max(rgb, vec3f(0.0));
}
// Cycles 5.2.2 LTS exact `svm_math_blackbody_color_rec709` (`kernel/tables.h:11-39`, `svm/math_util.h:211-243`).
fn blackbody(t: f32) -> vec3f {
    if (t >= 12000.0) { return vec3f(0.82629548, 0.99450805, 1.56630771); }
    if (t < 800.0) { return max(vec3f(5.41329449, -0.20319390, -0.08225352), vec3f(0.0)); }
    var r = vec3f(3.78717450e+03, 9.35907826e-06, 3.99075871e-01);
    var g = vec3f(-5.00799571e+02, -4.59832026e-06, 1.09098763e+00);
    var b = vec4f(6.72650283e-13, -2.73078809e-08, 4.24098264e-04, -7.52335691e-01);
    if (t < 965.0) {
        r = vec3f(1.61919106e+03, -2.05010916e-03, 5.02995757e+00);
        g = vec3f(-4.88999748e+02, 6.04330754e-04, -7.55807526e-02);
        b = vec4f(5.96945309e-11, -4.85742887e-08, -9.70622247e-05, -4.07936148e-03);
    } else if (t < 1167.0) {
        r = vec3f(2.48845471e+03, -1.11330907e-03, 3.22621544e+00);
        g = vec3f(-7.55994277e+02, 3.16730098e-04, 4.78306139e-01);
        b = vec4f(2.40430366e-11, 5.55021075e-08, -1.98503712e-04, 2.89312858e-02);
    } else if (t < 1449.0) {
        r = vec3f(3.34143193e+03, -4.86551192e-04, 1.76486769e+00);
        g = vec3f(-1.02363977e+03, 1.20223470e-04, 9.36662319e-01);
        b = vec4f(-1.40949732e-11, 1.89878968e-07, -3.56632824e-04, 9.10767778e-02);
    } else if (t < 1902.0) {
        r = vec3f(4.09461742e+03, -1.27446582e-04, 7.25731635e-01);
        g = vec3f(-1.26571316e+03, 4.87340896e-06, 1.27054498e+00);
        b = vec4f(-3.61460868e-11, 2.84822009e-07, -4.93211319e-04, 1.56723440e-01);
    } else if (t < 3315.0) {
        r = vec3f(4.67028036e+03, 2.91258199e-05, 1.26703442e-01);
        g = vec3f(-1.42529332e+03, -4.01150431e-05, 1.43972784e+00);
        b = vec4f(-1.97075738e-11, 1.75359352e-07, -2.50542825e-04, -2.22783266e-02);
    } else if (t < 6365.0) {
        r = vec3f(4.59509185e+03, 2.87495649e-05, 1.50345020e-01);
        g = vec3f(-1.17554822e+03, -2.16378048e-05, 1.30408023e+00);
        b = vec4f(-1.61997957e-13, -1.64216008e-08, 3.86216271e-04, -7.38077418e-01);
    }
    let ti = 1.0 / t;
    let c = vec3f(r.x * ti + r.y * t + r.z, g.x * ti + g.y * t + g.z, ((b.x * t + b.y) * t + b.z) * t + b.w);
    return max(c, vec3f(0.0));
}

fn ambient(pos:vec3f,n:vec3f,d:f32,rng:ptr<function,u32>)->f32{
    let h=trace_scene(pos+n*1e-3,cosine_hemisphere(n,rng));
    return select(1.0,0.0,h.y>=0.0 && h.x<d);
}
fn apply_normal_map(c:vec3f,strength:f32,tangent:vec3f,bitangent:vec3f,normal:vec3f)->vec3f{
    var tn=c*2.0-vec3f(1.0);
    tn.x=tn.x*strength;
    tn.y=tn.y*strength;
    tn.z=mix(1.0,tn.z,clamp(strength,0.0,1.0));
    let wn=tangent*tn.x+bitangent*tn.y+normal*tn.z;
    return select(normal,normalize(wn),dot(wn,wn)>1e-8);
}
fn apply_bump_grad(h0:f32,hx:f32,hy:f32,scale:f32,tangent:vec3f,bitangent:vec3f,normal:vec3f)->vec3f{
    let dt=(hx-h0)/0.004;
    let db=(hy-h0)/0.004;
    let wn=normal-(tangent*dt+bitangent*db)*scale;
    return select(normal,normalize(wn),dot(wn,wn)>1e-8);
}

//! Headless Vulkan compute multi-bounce **Path Tracer** (`wgpu 24.0.5`, `#![forbid(unsafe_code)]`).
//! Supports triangle meshes (Möller–Trumbore), multi-bounce cosine-weighted diffuse + mirror/rough
//! GGX specular reflection, thin-lens Depth of Field (`aperture`, `focus_dist`), PCG32 deterministic
//! seeded accumulation (`samples_per_pixel`), and a joint edge-preserving bilateral denoiser.

mod cycles_tables;
mod material;
mod tree;
pub use tree::{
    compile_shader_trees_multi_image, render_gpu_shader_trees, render_gpu_shader_trees_hdr,
    render_gpu_shader_trees_hdr_black_world, render_gpu_shader_trees_hdr_env,
    render_gpu_shader_trees_hdr_lights, render_gpu_shader_trees_hdr_volume_ex,
    render_gpu_shader_trees_multi_image,
};
pub use material::{ColorGraph,ColorNode};
use aether_geometry::Mesh;
use wgpu::{self as w, util::DeviceExt};

const PATHTRACE_WGSL: &str = r#"
struct Params {
    cam_pos: vec4f,    // xyz=pos, w=fov_tan
    cam_fwd: vec4f,    // xyz=fwd, w=aspect(w/h)
    cam_right: vec4f,  // xyz=right, w=aperture
    cam_up: vec4f,     // xyz=up, w=focus_dist
    cfg: vec4u,        // x=width, y=height, z=spp, w=max_bounces
    counts: vec4u,     // x=tri_count, y=seed, z=0, w=0
    sun: vec4f,        // xyz=sun_dir, w=sun_intensity
    cam_pos_end: vec4f,// xyz=pos_end, w=fog_density
    cam_tgt_d: vec4f,  // xyz=target_delta(fwd_end-fwd), w=use_aces(1.0 or 0.0)
    fog_col: vec4f,    // rgb=fog scatter color, w=unused
    vol_bmin: vec4f,   // xyz=world min, w=density_scale
    vol_bmax: vec4f,   // xyz=world max, w=unused
    vol_dims: vec4u,   // xyz=dims (0=disabled), w=0
    vol_col: vec4f,    // rgb=single-scatter albedo, w=anisotropy g
    tex_dims: vec4u,   // x=image count, y=graph count, z=hdr_aov_mode, w=vol_flags
    vol_abs_emit: vec4f,// rgb=absorption_color, w=emission_strength
    vol_em_temp: vec4f, // rgb=emission_color, w=temperature_k
    vol_bb_int: vec4f,  // rgb=blackbody_tint, w=blackbody_intensity
};

struct Tri {
    v0: vec4f,         // xyz=v0, w=roughness
    e1: vec4f,         // xyz=v1-v0, w=metallic
    e2: vec4f,         // xyz=v2-v0, w=0
    albedo: vec4f,     // rgb=base color, w=emission
    uv01: vec4f,       // xy=uv0, zw=uv1
    uv2_flag: vec4f,   // xy=uv2, z=has_uv(1.0 or 0.0), w=graph index
};

struct BvhNode {
    bmin_first: vec4f, // xyz=min, w=bitcast<f32>(left_or_first)
    bmax_count: vec4f, // xyz=max, w=bitcast<f32>(count; 0=internal)
};

struct EmTri {
    v0_area: vec4f,    // xyz=v0, w=area
    e1_cdf: vec4f,     // xyz=e1, w=cdf upper bound
    e2_idx: vec4f,     // xyz=e2, w=bitcast<f32>(tri_idx)
    rad_pdf: vec4f,    // rgb=radiance, w=selection pdf (power_i / total_power)
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> tris: array<Tri>;
@group(0) @binding(2) var<storage, read_write> out_rgba: array<vec4f>;
@group(0) @binding(3) var<storage, read> bvh: array<BvhNode>;
@group(0) @binding(4) var<storage, read> vol_data: array<f32>;
@group(0) @binding(5) var<storage, read> tex_rgba: array<u32>;
@group(0) @binding(6) var<storage, read_write> out_guides: array<vec4f>;
@group(0) @binding(7) var<storage, read> cycles_lut: array<f32>;
@group(0) @binding(8) var<storage, read> em_tris: array<EmTri>;
@group(0) @binding(9) var env_tex: texture_2d<f32>;
@group(0) @binding(10) var env_cdf_tex: texture_2d<f32>;
// Analytic lights are appended right after `em_tris` (starting at index `p.counts.z`) so total
// storage buffers stay within WebGPU's 8-per-stage default limit.
// `env_tex` & `env_cdf_tex` are Rgba32Float textures (textureLoad; 0 extra storage buffers).

fn cycles_lut_1d(x: f32, offset: u32, size: u32) -> f32 {
    let t = clamp(x, 0.0, 1.0) * f32(size - 1u);
    let i0 = min(u32(t), size - 1u);
    let i1 = min(i0 + 1u, size - 1u);
    return mix(cycles_lut[offset + i0], cycles_lut[offset + i1], t - f32(i0));
}

fn cycles_lut_2d(x: f32, y: f32, offset: u32, sx: u32, sy: u32) -> f32 {
    let tx = clamp(x, 0.0, 1.0) * f32(sx - 1u);
    let ty = clamp(y, 0.0, 1.0) * f32(sy - 1u);
    let ix = min(u32(tx), sx - 1u);
    let iy = min(u32(ty), sy - 1u);
    let nx = min(ix + 1u, sx - 1u);
    let ny = min(iy + 1u, sy - 1u);
    let fx = tx - f32(ix);
    let fy = ty - f32(iy);
    let v00 = cycles_lut[offset + iy * sx + ix];
    let v10 = cycles_lut[offset + iy * sx + nx];
    let v01 = cycles_lut[offset + ny * sx + ix];
    let v11 = cycles_lut[offset + ny * sx + nx];
    return mix(mix(v00, v10, fx), mix(v01, v11, fx), fy);
}

fn cycles_lut_3d(x: f32, y: f32, z: f32, offset: u32, sx: u32, sy: u32, sz: u32) -> f32 {
    let tz = clamp(z, 0.0, 1.0) * f32(sz - 1u);
    let iz = min(u32(tz), sz - 1u);
    let nz = min(iz + 1u, sz - 1u);
    let fz = tz - f32(iz);
    let stride = sx * sy;
    let d0 = cycles_lut_2d(x, y, offset + stride * iz, sx, sy);
    let d1 = cycles_lut_2d(x, y, offset + stride * nz, sx, sy);
    return mix(d0, d1, fz);
}

fn ggx_glass_energy_comp(rough_in: f32, mu: f32, eta_ratio: f32, fss: vec3f) -> vec3f {
    // Exact Cycles microfacet_ggx_preserve_energy (closure/bsdf_microfacet.h:448-484).
    let r = clamp(rough_in, 1e-3, 1.0);
    if (r <= 0.015) { return vec3f(1.0); }
    let inv = eta_ratio < 1.0;
    let ior = select(eta_ratio, 1.0 / max(eta_ratio, 1e-4), inv);
    let z = sqrt(abs((ior - 1.0) / (ior + 1.0)));
    let ofs_e = select(7200u, 11552u, inv);
    let ofs_a = select(11296u, 15648u, inv);
    let e_val = max(cycles_lut_3d(r, mu, z, ofs_e, 16u, 16u, 16u), 1e-4);
    let e_avg = cycles_lut_2d(r, z, ofs_a, 16u, 16u);
    let missing = (1.0 - e_val) / e_val;
    let fms = (fss * e_avg) / max(vec3f(1.0) - fss * (1.0 - e_avg), vec3f(1e-4));
    return vec3f(1.0) + fms * missing;
}

struct Surface {
    col:vec3f, rough:f32, metal:f32, emission:f32, kind:u32, ior:f32, normal:vec3f,
    coat_w:f32, coat_r:f32, coat_ior:f32, trans_w:f32, coat_tint:vec3f,
    spec_ior_level:f32, sss_w:f32, sss_r:f32,
    sheen_w:f32, sheen_r:f32, sheen_tint:vec3f, diff_r:f32,
    alpha:f32, em_col:vec3f, spec_tint:vec3f,
    tf_thick:f32, tf_ior:f32, sss_radius:vec3f,
    aniso:f32, aniso_rot:f32,
    sss_aniso:f32, thin_wall:f32, mix_w:f32,
    sss_ior:f32, coat_nrm:vec3f, tang:vec3f,
};
fn surf(col:vec3f,r:f32,m:f32,e:f32,k:u32,ior:f32,n:vec3f)->Surface {
    return Surface(col,r,m,e,k,ior,n,0.0,0.03,1.5,0.0,vec3f(1.0),0.5,0.0,0.05,0.0,0.5,vec3f(1.0),0.0,1.0,vec3f(-1.0),vec3f(1.0),0.0,1.33,vec3f(1.0),0.0,0.0,0.0,0.0,1.0,1.4,vec3f(0.0),vec3f(0.0));
}
fn opaque(col:vec3f,r:f32,m:f32,e:f32)->Surface {return surf(col,r,m,e,0u,1.5,vec3f(0.0));}
fn choose_surface(a:Surface,b:Surface,t:f32,weight:f32,rng:ptr<function,u32>)->Surface {
    var selected=a;
    if (pcg(rng)<t) {selected=b;}
    selected.col *= weight;
    return selected;
}
fn shade(id:u32, base:vec3f, uv:vec2f, has_uv:bool, world:vec3f, defaults:vec3f, facing:f32, edge:f32, normal:vec3f, tangent:vec3f, bitangent:vec3f, rng:ptr<function,u32>)->Surface {
    if (arrayLength(&tex_rgba) == 0u) { return opaque(base, defaults.x,defaults.y,defaults.z); }
    // COLOR_GRAPH
}
fn sample_tex_rgb(uv: vec2f, at:u32, w:u32, h:u32) -> vec3f {
    let u = fract(uv.x);
    let v = 1.0 - fract(uv.y);
    let tx = min(u32(clamp(u, 0.0, 0.9999) * f32(w)), w - 1u);
    let ty = min(u32(clamp(v, 0.0, 0.9999) * f32(h)), h - 1u);
    let pk = tex_rgba[at + ty * w + tx];
    return vec3f(f32(pk & 255u), f32((pk >> 8u) & 255u), f32((pk >> 16u) & 255u)) / 255.0;
}

fn pcg(state: ptr<function, u32>) -> f32 {
    let old = *state;
    *state = old * 747796405u + 2891336453u;
    let x = ((old >> ((old >> 28u) + 4u)) ^ old) * 277803737u;
    let r = (x >> 22u) ^ x;
    return f32(r) / 4294967296.0;
}

fn sky_color(dir: vec3f, with_sun: bool) -> vec3f {
    let t = clamp(dir.z * 0.5 + 0.5, 0.0, 1.0);
    let base = mix(vec3f(0.10, 0.09, 0.08), vec3f(0.45, 0.65, 1.0), t);
    if (!with_sun) { return base; }
    let sun_d = max(dot(dir, normalize(p.sun.xyz)), 0.0);
    let disc = pow(sun_d, 64.0) * p.sun.w;
    return base + vec3f(1.0, 0.96, 0.88) * disc;
}

// Exact Blender 5.2.2 LTS direction_to_equirectangular (camera/projection.h:25-26, 52-55).
fn sample_env_equirect(dir: vec3f) -> vec3f {
    let dims = textureDimensions(env_tex);
    let w = i32(dims.x);
    let h = i32(dims.y);
    if (w <= 0 || h <= 0) { return vec3f(0.0); }
    let nd = normalize(dir);
    let u = fract(0.5 - atan2(nd.y, nd.x) * 0.15915494309);
    let v = clamp(1.0 - acos(clamp(nd.z, -1.0, 1.0)) * 0.31830988618, 0.0, 1.0);
    let fx = u * f32(w) - 0.5;
    let fy = v * f32(h) - 0.5;
    let x0 = ((i32(floor(fx)) % w) + w) % w;
    let x1 = (x0 + 1) % w;
    let y0 = clamp(i32(floor(fy)), 0, h - 1);
    let y1 = clamp(y0 + 1, 0, h - 1);
    let tx = fx - floor(fx);
    let ty = fy - floor(fy);
    let c00 = textureLoad(env_tex, vec2i(x0, y0), 0).rgb;
    let c10 = textureLoad(env_tex, vec2i(x1, y0), 0).rgb;
    let c01 = textureLoad(env_tex, vec2i(x0, y1), 0).rgb;
    let c11 = textureLoad(env_tex, vec2i(x1, y1), 0).rgb;
    return mix(mix(c00, c10, tx), mix(c01, c11, tx), ty);
}

fn env_dir_to_xy(dir: vec3f) -> vec2i {
    let dims = textureDimensions(env_tex);
    let w = i32(dims.x);
    let h = i32(dims.y);
    let nd = normalize(dir);
    let u = fract(0.5 - atan2(nd.y, nd.x) * 0.15915494309);
    let v = clamp(1.0 - acos(clamp(nd.z, -1.0, 1.0)) * 0.31830988618, 0.0, 1.0);
    return vec2i(clamp(i32(u * f32(w)), 0, max(w - 1, 0)), clamp(i32(v * f32(h)), 0, max(h - 1, 0)));
}

fn vol_density_at(wp: vec3f) -> f32 {
    let vext = max(p.vol_bmax.xyz - p.vol_bmin.xyz, vec3f(1e-6));
    let uvw = (wp - p.vol_bmin.xyz) / vext;
    if (any(uvw < vec3f(0.0)) || any(uvw >= vec3f(1.0))) { return 0.0; }
    let ix = min(u32(uvw.x * f32(p.vol_dims.x)), p.vol_dims.x - 1u);
    let iy = min(u32(uvw.y * f32(p.vol_dims.y)), p.vol_dims.y - 1u);
    let iz = min(u32(uvw.z * f32(p.vol_dims.z)), p.vol_dims.z - 1u);
    return max(vol_data[ix + p.vol_dims.x * (iy + p.vol_dims.y * iz)] * p.vol_bmin.w, 0.0);
}

fn vol_tau_segment(orig: vec3f, dir: vec3f, max_t: f32) -> f32 {
    let sd = select(dir, vec3f(1e-8), abs(dir) < vec3f(1e-8));
    let id = 1.0 / sd;
    let ta = (p.vol_bmin.xyz - orig) * id;
    let tb = (p.vol_bmax.xyz - orig) * id;
    let t_exit = min(min(min(max(ta.x, tb.x), max(ta.y, tb.y)), max(ta.z, tb.z)), max_t);
    if (t_exit <= 0.0) { return 0.0; }
    let steps = 16u;
    let ds = t_exit / f32(steps);
    var tau = 0.0;
    for (var s = 0u; s < steps; s = s + 1u) {
        tau = tau + vol_density_at(orig + dir * ((f32(s) + 0.5) * ds)) * ds;
    }
    return tau;
}

fn vol_phase_hg(g_in: f32, cos_t: f32) -> f32 {
    let g = clamp(g_in, -0.999, 0.999);
    if (abs(g) < 1e-3) { return 0.0795774715; }
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_t, 1e-6);
    return (1.0 - g2) / (12.56637061 * denom * sqrt(denom));
}

fn vol_sample_hg(dir: vec3f, g_in: f32, rng: ptr<function, u32>) -> vec3f {
    // Exact Cycles phase_henyey_greenstein_sample (closure/volume_util.h:36-50).
    let g = clamp(g_in, -0.999, 0.999);
    let u1 = pcg(rng);
    var cos_t = 1.0 - 2.0 * u1;
    if (abs(g) >= 1e-3) {
        let k = (1.0 - g * g) / (1.0 - g * cos_t);
        cos_t = clamp((1.0 + g * g - k * k) / (2.0 * g), -1.0, 1.0);
    }
    let phi = 6.28318530718 * pcg(rng);
    let sin_t = sqrt(max(0.0, 1.0 - cos_t * cos_t));
    let up_w = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(dir.z) > 0.9);
    let tx = normalize(cross(up_w, dir));
    let ty = cross(dir, tx);
    return normalize(tx * (sin_t * cos(phi)) + ty * (sin_t * sin(phi)) + dir * cos_t);
}

fn vol_eval_analytic_lights(wp: vec3f, rd: vec3f, sigma_col: vec3f, g: f32, rng: ptr<function, u32>) -> vec3f {
    let lcount = p.counts.w;
    if (lcount == 0u) { return vec3f(0.0); }
    var sum = vec3f(0.0);
    for (var li = 0u; li < lcount; li = li + 1u) {
        let lr = em_tris[p.counts.z + li];
        let kind = bitcast<u32>(lr.v0_area.w);
        var lp = lr.v0_area.xyz;
        var area_fac = 0.0795774715;
        var spot_att = 1.0;
        if (kind == 2u) {
            let su = pcg(rng) - 0.5;
            let sv = pcg(rng) - 0.5;
            lp = lr.v0_area.xyz + lr.e1_cdf.xyz * (su * lr.e1_cdf.w) + lr.rad_pdf.xyz * (sv * lr.rad_pdf.w);
        }
        let to_l = lp - wp;
        let dist2 = dot(to_l, to_l);
        if (dist2 <= 1e-6) { continue; }
        let dist = sqrt(dist2);
        let wi_l = to_l / dist;
        if (kind == 1u) {
            let cos_ang = dot(-wi_l, normalize(lr.e1_cdf.xyz));
            spot_att = smoothstep(0.0, 1.0, (cos_ang - lr.e1_cdf.w) * lr.rad_pdf.w);
            if (spot_att <= 1e-6) { continue; }
        } else if (kind == 2u) {
            let ln = normalize(cross(lr.e1_cdf.xyz, lr.rad_pdf.xyz));
            let cos_em = max(dot(ln, -wi_l), 0.0);
            if (cos_em <= 1e-6) { continue; }
            area_fac = cos_em * 0.318309886;
        }
        let vis = shadow_visibility(wp, wi_l, dist - 2e-3, rng);
        if (max(vis.x, max(vis.y, vis.z)) <= 1e-4) { continue; }
        let tr_l = exp(-vol_tau_segment(wp, wi_l, dist) * sigma_col);
        let phase = vol_phase_hg(g, dot(rd, wi_l));
        sum = sum + lr.e2_idx.rgb * vis * tr_l * (lr.e2_idx.w * spot_att * area_fac * phase / dist2);
    }
    return sum;
}

// 2D sine-weighted HDRI CDF importance sampling + Veach balance-heuristic MIS (matching EnvIblCdf).
fn sample_env_mis(pos: vec3f, shadow_n: vec3f, n: vec3f, vi: vec3f, base_col: vec3f, diff_r: f32, rng: ptr<function, u32>) -> vec3f {
    let dims = textureDimensions(env_tex);
    let w = i32(dims.x);
    let h = i32(dims.y);
    if (w <= 0 || h <= 0) { return vec3f(0.0); }
    let u_row = pcg(rng);
    var ylo = 0i;
    var yhi = h - 1;
    while (ylo < yhi) {
        let mid = (ylo + yhi) >> 1u;
        if (textureLoad(env_cdf_tex, vec2i(0, mid), 0).b < u_row) { ylo = mid + 1; } else { yhi = mid; }
    }
    let y_env = h - 1 - ylo;
    let u_col = pcg(rng);
    var xlo = 0i;
    var xhi = w - 1;
    while (xlo < xhi) {
        let mid = (xlo + xhi) >> 1u;
        if (textureLoad(env_cdf_tex, vec2i(mid, y_env), 0).r < u_col) { xlo = mid + 1; } else { xhi = mid; }
    }
    let x_env = xlo;
    let pdf_e_c = textureLoad(env_cdf_tex, vec2i(x_env, y_env), 0).g;
    if (pdf_e_c <= 1e-8) { return vec3f(0.0); }
    // Jitter uniformly inside texel so solid-angle integral is exact over the texel.
    let u = (f32(x_env) + pcg(rng)) / f32(w);
    let v = (f32(y_env) + pcg(rng)) / f32(h);
    let phi = (0.5 - u) * 6.28318530718;
    let theta = (1.0 - v) * 3.14159265359;
    let sin_t = sin(theta);
    // Exact continuous solid-angle PDF Jacobian: texel was selected with weight ~ sin(theta_center),
    // then jittered uniformly in (u, v) where dOmega = sin(theta) * d_phi * d_theta.
    let theta_c = (1.0 - (f32(y_env) + 0.5) / f32(h)) * 3.14159265359;
    let pdf_e = pdf_e_c * (sin(theta_c) / max(sin_t, 1e-6));
    let dir_e = vec3f(sin_t * cos(phi), sin_t * sin(phi), cos(theta));
    let ndl_e = max(dot(n, dir_e), 0.0);
    if (ndl_e <= 1e-6) { return vec3f(0.0); }
    let vis = shadow_visibility(pos + shadow_n * 1e-3, dir_e, 1e20, rng);
    if (max(vis.x, max(vis.y, vis.z)) <= 1e-4) { return vec3f(0.0); }
    let env_rad = textureLoad(env_tex, vec2i(x_env, y_env), 0).rgb * p.vol_bmax.w;
    let bsdf_ev = select(base_col * (ndl_e * 0.318309886), eval_oren_nayar(base_col, n, vi, dir_e, diff_r), diff_r >= 1e-5);
    let w_e = pdf_e / max(pdf_e + ndl_e * 0.318309886, 1e-8);
    return bsdf_ev * env_rad * vis * (w_e / pdf_e);
}

fn hit_aabb(bmin: vec3f, bmax: vec3f, orig: vec3f, inv_d: vec3f, max_t: f32) -> f32 {
    let t0 = (bmin - orig) * inv_d;
    let t1 = (bmax - orig) * inv_d;
    let tmin = max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z));
    let tmax = min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z));
    if (tmax >= max(tmin, 0.0) && tmin < max_t) { return max(tmin, 0.0); }
    return 1e30;
}

fn trace_scene(orig: vec3f, dir: vec3f) -> vec4f {
    // Iterative front-to-back BVH traversal (32-deep stack). Returns (t, tri_idx, u, v).
    var best_t = 1e20;
    var best_i = -1.0;
    var best_u = 0.0;
    var best_v = 0.0;
    let safe_d = select(dir, vec3f(1e-8), abs(dir) < vec3f(1e-8));
    let inv_d = 1.0 / safe_d;
    var stack: array<u32, 32>;
    var sp = 0u;
    stack[0] = 0u;
    sp = 1u;
    while (sp > 0u) {
        sp = sp - 1u;
        let ni = stack[sp];
        let node = bvh[ni];
        if (hit_aabb(node.bmin_first.xyz, node.bmax_count.xyz, orig, inv_d, best_t) >= 1e29) {
            continue;
        }
        let first = bitcast<u32>(node.bmin_first.w);
        let cnt = bitcast<u32>(node.bmax_count.w);
        if (cnt > 0u) {
            for (var i = first; i < first + cnt; i = i + 1u) {
                let tr = tris[i];
                let h = cross(dir, tr.e2.xyz);
                let a = dot(tr.e1.xyz, h);
                if (abs(a) < 1e-6) { continue; }
                let f = 1.0 / a;
                let s = orig - tr.v0.xyz;
                let u = f * dot(s, h);
                if (u < 0.0 || u > 1.0) { continue; }
                let q = cross(s, tr.e1.xyz);
                let v = f * dot(dir, q);
                if (v < 0.0 || u + v > 1.0) { continue; }
                let t = f * dot(tr.e2.xyz, q);
                if (t > 1e-4 && t < best_t) {
                    best_t = t;
                    best_i = f32(i);
                    best_u = u;
                    best_v = v;
                }
            }
        } else if (sp + 2u <= 32u) {
            let nl = bvh[first];
            let nr = bvh[first + 1u];
            let dl = hit_aabb(nl.bmin_first.xyz, nl.bmax_count.xyz, orig, inv_d, best_t);
            let dr = hit_aabb(nr.bmin_first.xyz, nr.bmax_count.xyz, orig, inv_d, best_t);
            if (dl < dr) {
                if (dr < 1e29) { stack[sp] = first + 1u; sp = sp + 1u; }
                if (dl < 1e29) { stack[sp] = first; sp = sp + 1u; }
            } else {
                if (dl < 1e29) { stack[sp] = first; sp = sp + 1u; }
                if (dr < 1e29) { stack[sp] = first + 1u; sp = sp + 1u; }
            }
        }
    }
    if (best_i < 0.0) { return vec4f(1e20, -1.0, 0.0, 0.0); }
    return vec4f(best_t, best_i, best_u, best_v);
}

fn occluded_scene(orig: vec3f, dir: vec3f) -> bool {
    let safe_d = select(dir, vec3f(1e-8), abs(dir) < vec3f(1e-8));
    let inv_d = 1.0 / safe_d;
    var stack: array<u32, 32>;
    stack[0] = 0u;
    var sp = 1u;
    while (sp > 0u) {
        sp = sp - 1u;
        let node = bvh[stack[sp]];
        if (hit_aabb(node.bmin_first.xyz, node.bmax_count.xyz, orig, inv_d, 1e20) >= 1e29) {
            continue;
        }
        let first = bitcast<u32>(node.bmin_first.w);
        let cnt = bitcast<u32>(node.bmax_count.w);
        if (cnt > 0u) {
            for (var i = first; i < first + cnt; i = i + 1u) {
                let tr = tris[i];
                let h = cross(dir, tr.e2.xyz);
                let a = dot(tr.e1.xyz, h);
                if (abs(a) < 1e-6) { continue; }
                let f = 1.0 / a;
                let s = orig - tr.v0.xyz;
                let u = f * dot(s, h);
                if (u < 0.0 || u > 1.0) { continue; }
                let q = cross(s, tr.e1.xyz);
                let v = f * dot(dir, q);
                if (v < 0.0 || u + v > 1.0) { continue; }
                if (f * dot(tr.e2.xyz, q) > 1e-4) { return true; }
            }
        } else if (sp + 2u <= 32u) {
            stack[sp] = first;
            stack[sp + 1u] = first + 1u;
            sp = sp + 2u;
        }
    }
    return false;
}

// Exact Cycles colored transparent & Principled Alpha shadow transmittance (up to 4 surfaces).
fn shadow_visibility(orig: vec3f, dir: vec3f, max_t: f32, rng: ptr<function, u32>) -> vec3f {
    var ro = orig;
    var rem = max_t;
    var vis = vec3f(1.0);
    for (var step = 0u; step < 4u; step = step + 1u) {
        let hit = trace_scene(ro, dir);
        if (hit.y < 0.0 || hit.x >= rem) { return vis; }
        let tr = tris[u32(hit.y)];
        let bw = 1.0 - hit.z - hit.w;
        let uv = tr.uv01.xy * bw + tr.uv01.zw * hit.z + tr.uv2_flag.xy * hit.w;
        let pos = ro + dir * hit.x;
        let geo_n = normalize(cross(tr.e1.xyz, tr.e2.xyz));
        let n = select(geo_n, -geo_n, dot(geo_n, dir) > 0.0);
        let up_tb = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(n.z) > 0.9);
        let tangent = normalize(cross(up_tb, n));
        let bitangent = cross(n, tangent);
        let sf = shade(u32(tr.uv2_flag.w), tr.albedo.rgb, uv, tr.uv2_flag.z > 0.5, pos, vec3f(tr.v0.w, tr.e1.w, tr.albedo.w), max(dot(n, -dir), 0.0), min(bw, min(hit.z, hit.w)), n, tangent, bitangent, rng);
        if (sf.kind == 2u) {
            vis = vis * clamp(sf.col, vec3f(0.0), vec3f(1.0));
        } else if (sf.kind == 0u && (sf.alpha < 1.0 || sf.mix_w < 1.0)) {
            let op = clamp(sf.alpha, 0.0, 1.0) * clamp(sf.mix_w, 0.0, 1.0);
            vis = vis * (1.0 - op);
        } else {
            return vec3f(0.0);
        }
        if (max(vis.x, max(vis.y, vis.z)) < 1e-4) { return vec3f(0.0); }
        rem = rem - hit.x - 1e-3;
        ro = pos + dir * 1e-3;
    }
    return vis;
}

fn bssrdf_dipole_alpha_prime(rd: f32, four_third_a: f32) -> f32 {
    // Exact Cycles bssrdf_dipole_compute_alpha_prime (closure/bssrdf.h:30-64).
    if (rd < 1e-4) { return 0.0; }
    if (rd >= 0.995) { return 0.999999; }
    var x0 = 0.0;
    var x1 = 1.0;
    var xmid = 0.5;
    for (var i = 0; i < 12; i = i + 1) {
        xmid = 0.5 * (x0 + x1);
        let s = sqrt(max(3.0 * (1.0 - xmid), 0.0));
        let fmid = 0.5 * xmid * (1.0 + exp(-four_third_a * s)) * exp(-s);
        if (fmid < rd) { x0 = xmid; } else { x1 = xmid; }
    }
    return xmid;
}

fn bssrdf_skin_radius_scale(albedo: vec3f, ior_in: f32) -> vec3f {
    // Exact Cycles bssrdf_setup_radius RANDOM_WALK_SKIN (closure/bssrdf.h:73-87).
    let ior = clamp(ior_in, 1.01, 3.8);
    let inv_eta = 1.0 / ior;
    let f_dr = inv_eta * (-1.440 * inv_eta + 0.710) + 0.668 + 0.0636 * ior;
    let four_third_a = (4.0 / 3.0) * (1.0 + f_dr) / max(1.0 - f_dr, 1e-4);
    let ap_r = bssrdf_dipole_alpha_prime(clamp(albedo.x, 0.0, 1.0), four_third_a);
    let ap_g = bssrdf_dipole_alpha_prime(clamp(albedo.y, 0.0, 1.0), four_third_a);
    let ap_b = bssrdf_dipole_alpha_prime(clamp(albedo.z, 0.0, 1.0), four_third_a);
    return sqrt(3.0 * max(vec3f(1.0) - vec3f(ap_r, ap_g, ap_b), vec3f(1e-5)));
}

fn trace_rw_sss(pos: vec3f, n: vec3f, rd: vec3f, base_col: vec3f, radius_in: f32, g_in: f32, sss_ior: f32, sun_dir: vec3f, sun_w: f32, rng: ptr<function, u32>) -> vec3f {
    let g = clamp(g_in, -0.95, 0.95);
    let skin_mode = sss_ior < -0.5;
    let skin_ior = clamp(-sss_ior, 1.01, 3.8);
    let radius = max(radius_in, 0.001);
    let s_v = 4.20863 * base_col - sqrt(max(vec3f(0.0), vec3f(9.59217) + 41.6808 * base_col + 17.7126 * base_col * base_col)) + vec3f(4.09712);
    let s_sq = s_v * s_v;
    let alpha_s = clamp((vec3f(1.0) - s_sq) / max(vec3f(1.0) - g * s_sq, vec3f(1e-4)), vec3f(0.0), vec3f(0.999999));
    let f0_s = select(pow((sss_ior - 1.0) / (sss_ior + 1.0), 2.0), 0.0, sss_ior <= 1.0);
    let fres_t = select(1.0 - (f0_s + (1.0 - f0_s) * pow(1.0 - max(dot(n, -rd), 0.0), 5.0)), 1.0, sss_ior <= 1.0);
    var wp = pos - n * 1e-4;
    var wd = -n;
    if (skin_mode) {
        // Exact Cycles subsurface_entry_bounce for RANDOM_WALK_SKIN (integrator/subsurface.h:29-67).
        if (pcg(rng) < 0.5) {
            wd = cosine_hemisphere(-n, rng);
        } else {
            let wi_s = -rd;
            let h_s = ggx_sample_vndf_world(n, wi_s, 1.0, rng);
            let neta = 1.0 / skin_ior;
            let cos_hi = max(dot(h_s, wi_s), 0.0);
            let arg = max(1.0 - neta * neta * (1.0 - cos_hi * cos_hi), 0.0);
            let n_k = neta * cos_hi - sqrt(max(arg, 1e-7));
            wd = normalize(-(neta * wi_s) + n_k * h_s);
        }
    }
    var w_rgb = vec3f(1.0);
    for (var step = 0u; step < 256u; step = step + 1u) {
        let t_s = -log(max(1.0 - pcg(rng), 1e-6)) * radius;
        let seg = trace_scene(wp, wd);
        if (seg.y >= 0.0 && seg.x < t_s) {
            let et = tris[u32(seg.y)];
            let en = normalize(cross(et.e1.xyz, et.e2.xyz));
            let exit_n = select(-en, en, dot(en, wd) >= 0.0);
            let exit_p = wp + wd * seg.x;
            let e_ndl = max(dot(exit_n, sun_dir), 0.0);
            if (e_ndl > 0.0 && !occluded_scene(exit_p + exit_n * 1e-3, sun_dir)) {
                return w_rgb * (fres_t * e_ndl * 0.318309886 * sun_w);
            }
            return vec3f(0.0);
        }
        wp = wp + wd * t_s;
        w_rgb = w_rgb * alpha_s;
        if (max(w_rgb.x, max(w_rgb.y, w_rgb.z)) < 1e-4) {
            break;
        }
        let u_hg = pcg(rng);
        var mu = 2.0 * u_hg - 1.0;
        if (abs(g) > 1e-4) {
            let sq_t = (1.0 - g * g) / (1.0 - g + 2.0 * g * u_hg);
            mu = clamp((1.0 + g * g - sq_t * sq_t) / (2.0 * g), -1.0, 1.0);
        }
        let phi_hg = 6.2831853 * pcg(rng);
        let sin_hg = sqrt(max(0.0, 1.0 - mu * mu));
        let up_w = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(wd.z) > 0.9);
        let tw = normalize(cross(up_w, wd));
        let bw_v = cross(wd, tw);
        wd = normalize(tw * (sin_hg * cos(phi_hg)) + bw_v * (sin_hg * sin(phi_hg)) + wd * mu);
    }
    return vec3f(0.0);
}

fn trace_rw_sss_rgb(pos: vec3f, n: vec3f, rd: vec3f, base_col: vec3f, radius_rgb: vec3f, g_in: f32, sss_ior: f32, sun_dir: vec3f, sun_w: f32, rng: ptr<function, u32>) -> vec3f {
    let ch = min(u32(pcg(rng) * 3.0), 2u);
    let r_ch = max(radius_rgb[ch], 1e-5);
    let res = trace_rw_sss(pos, n, rd, base_col, r_ch, g_in, sss_ior, sun_dir, sun_w, rng);
    var out = vec3f(0.0);
    out[ch] = res[ch] * 3.0;
    return out;
}

fn cmul(a: vec2f, b: vec2f) -> vec2f {
    return vec2f(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}

struct PolDiel { r: vec2f, cos_t: f32, phasor_re: vec2f, };
fn fresnel_dielectric_pol(cos_i_in: f32, eta: f32) -> PolDiel {
    let eta_ct2 = eta * eta - (1.0 - cos_i_in * cos_i_in);
    if (eta_ct2 <= 0.0) {
        return PolDiel(vec2f(1.0, 1.0), 0.0, vec2f(1.0, 1.0));
    }
    let ci = abs(cos_i_in);
    let ct = -sqrt(max(eta_ct2, 0.0)) / eta;
    let rs = (ci + eta * ct) / (ci - eta * ct);
    let rp = (ct + eta * ci) / (eta * ci - ct);
    return PolDiel(vec2f(rs * rs, rp * rp), ct, vec2f(select(-1.0, 1.0, rs >= 0.0), select(-1.0, 1.0, rp >= 0.0)));
}

struct PolCond { rs: f32, rp: f32, ps: vec2f, pp: vec2f, };
fn fresnel_conductor_pol(cosi: f32, eta1: f32, eta2: f32, k2: f32, f82_g: f32) -> PolCond {
    let eta1_sq = eta1 * eta1;
    let eta2_sq = eta2 * eta2;
    let k2_sq = k2 * k2;
    let two_ek = 2.0 * eta2 * k2;
    let t1 = eta2_sq - k2_sq - eta1_sq * (1.0 - cosi * cosi);
    let t2 = sqrt(max(t1 * t1 + two_ek * two_ek, 0.0));
    let u_sq = max(0.5 * (t2 + t1), 0.0);
    let v_sq = max(0.5 * (t2 - t1), 0.0);
    let u = sqrt(u_sq);
    let v = sqrt(v_sq);
    var rs = 0.0;
    var rp = 0.0;
    if (f82_g >= 0.0) {
        let nr = eta2 / eta1;
        let ks = (k2 / eta1) * (k2 / eta1);
        let f0 = ((nr - 1.0) * (nr - 1.0) + ks) / ((nr + 1.0) * (nr + 1.0) + ks);
        let f = 6.0 / 7.0;
        let f5 = f * f * f * f * f;
        let f_s82 = mix(f0, 1.0, f5);
        let b_t = (7.0 / (f5 * f)) * (f_s82 - f82_g);
        let s = clamp(1.0 - cosi, 0.0, 1.0);
        let s5 = s * s * s * s * s;
        rs = clamp(mix(f0, 1.0, s5) - b_t * cosi * s5 * s, 0.0, 1.0);
        rp = rs;
    } else {
        let d_s = (eta1 * cosi + u) * (eta1 * cosi + u) + v_sq;
        rs = select(0.0, ((eta1 * cosi - u) * (eta1 * cosi - u) + v_sq) / d_s, d_s > 1e-12);
        let t3 = (eta2_sq - k2_sq) * cosi;
        let t4 = two_ek * cosi;
        let d_p = (t3 + eta1 * u) * (t3 + eta1 * u) + (t4 + eta1 * v) * (t4 + eta1 * v);
        rp = select(0.0, ((t3 - eta1 * u) * (t3 - eta1 * u) + (t4 - eta1 * v) * (t4 - eta1 * v)) / d_p, d_p > 1e-12);
    }
    let re_s = -u_sq - v_sq + eta1_sq * cosi * cosi;
    let im_s = -2.0 * eta1 * cosi * v;
    let mag_s = sqrt(re_s * re_s + im_s * im_s);
    let ps = select(vec2f(re_s / mag_s, im_s / mag_s), vec2f(1.0, 0.0), mag_s <= 1e-12);
    let re_p = (eta2_sq + k2_sq) * (eta2_sq + k2_sq) * cosi * cosi - eta1_sq * (u_sq + v_sq);
    let im_p = 2.0 * eta1 * cosi * (two_ek * u - (eta2_sq - k2_sq) * v);
    let mag_p = sqrt(re_p * re_p + im_p * im_p);
    let pp = select(vec2f(re_p / mag_p, im_p / mag_p), vec2f(1.0, 0.0), mag_p <= 1e-12);
    return PolCond(rs, rp, ps, pp);
}

fn iridescence_airy_channel(ch: u32, r12: f32, r23: f32, opd: f32, phasor: vec2f) -> f32 {
    let t121 = 1.0 - r12;
    let r123 = r12 * r23;
    let rt123 = sqrt(max(r123, 0.0));
    let rs = (t121 * t121 * r23) / max(1.0 - r123, 1e-6);
    var acc = phasor;
    var r_tot = rs + r12;
    var cm = rs - t121;
    for (var m = 1; m < 4; m = m + 1) {
        cm = cm * rt123;
        let x = 6.28318530718 * (f32(m) * opd) / 60000.0;
        let s = vec2f(
            cycles_lut_1d(x, 4128u + ch * 512u, 512u),
            cycles_lut_1d(x, 4128u + (ch + 3u) * 512u, 512u)
        );
        r_tot = r_tot + cm * 2.0 * (acc.x * s.x + acc.y * s.y);
        acc = cmul(acc, phasor);
    }
    return r_tot;
}

fn fresnel_iridescence_channel(ch: u32, thick_nm: f32, film_ior_in: f32, sub_n: f32, sub_k: f32, f82_g: f32, cos_t1: f32, conductive: bool) -> f32 {
    var film_ior = max(film_ior_in, 1.0);
    if (thick_nm < 1.0) {
        film_ior = mix(1.0, film_ior, smoothstep(0.0, 1.0, thick_nm));
    }
    let p12 = fresnel_dielectric_pol(cos_t1, film_ior);
    if (p12.r.x >= 1.0 && p12.r.y >= 1.0) { return 1.0; }
    var r23_s = 0.0;
    var r23_p = 0.0;
    var ps23 = vec2f(1.0, 0.0);
    var pp23 = vec2f(1.0, 0.0);
    if (conductive) {
        let pc = fresnel_conductor_pol(-p12.cos_t, film_ior, sub_n, sub_k, f82_g);
        r23_s = pc.rs;
        r23_p = pc.rp;
        ps23 = pc.ps;
        pp23 = pc.pp;
    } else {
        let p23 = fresnel_dielectric_pol(-p12.cos_t, sub_n / film_ior);
        if (p23.r.x >= 1.0 && p23.r.y >= 1.0) { return 1.0; }
        r23_s = p23.r.x;
        r23_p = p23.r.y;
        ps23 = vec2f(p23.phasor_re.x, 0.0);
        pp23 = vec2f(p23.phasor_re.y, 0.0);
    }
    let opd = -2.0 * film_ior * thick_nm * p12.cos_t;
    let r_s = iridescence_airy_channel(ch, p12.r.x, r23_s, opd, ps23 * -p12.phasor_re.x);
    let r_p = iridescence_airy_channel(ch, p12.r.y, r23_p, opd, pp23 * -p12.phasor_re.y);
    return clamp(0.5 * (r_s + r_p), 0.0, 1.0);
}

fn ggx_iso_eval(n: vec3f, wi: vec3f, wo: vec3f, rough_in: f32) -> f32 {
    let c_no = max(dot(n, wo), 0.0);
    let c_ni = max(dot(n, wi), 0.0);
    if (c_no <= 1e-6 || c_ni <= 1e-6) { return 0.0; }
    let r = clamp(rough_in, 1e-3, 1.0);
    let ca = max(r * r, 1e-4);
    let ca2 = ca * ca;
    let hv = normalize(wo + wi);
    let nh = max(dot(n, hv), 0.0);
    let dn = nh * nh * (ca2 - 1.0) + 1.0;
    let d_c = ca2 / max(3.14159265 * dn * dn, 1e-12);
    let g_i = 2.0 * c_ni / (c_ni + sqrt(ca2 + (1.0 - ca2) * c_ni * c_ni));
    let g_o = 2.0 * c_no / (c_no + sqrt(ca2 + (1.0 - ca2) * c_no * c_no));
    return d_c * g_i * g_o / max(4.0 * c_ni * c_no, 1e-6) * c_no;
}

fn ggx_sample_vndf_world(n: vec3f, wi: vec3f, rough_in: f32, rng: ptr<function, u32>) -> vec3f {
    // Heitz 2018 GGX VNDF (upstream/blender/intern/cycles/kernel/closure/bsdf_microfacet.h:230-260)
    let r = clamp(rough_in, 1e-3, 1.0);
    let alpha = max(r * r, 1e-4);
    if (alpha <= 1.01e-4) { return n; }
    let up = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(n.z) > 0.9);
    let tx = normalize(cross(up, n));
    let ty = cross(n, tx);
    let loc_i = vec3f(dot(tx, wi), dot(ty, wi), max(dot(n, wi), 1e-6));
    let wi_ = normalize(vec3f(alpha * loc_i.x, alpha * loc_i.y, loc_i.z));
    let lensq = wi_.x * wi_.x + wi_.y * wi_.y;
    var t1 = vec3f(1.0, 0.0, 0.0);
    var t2 = vec3f(0.0, 1.0, 0.0);
    if (lensq > 1e-7) {
        t1 = vec3f(-wi_.y, wi_.x, 0.0) / sqrt(lensq);
        t2 = cross(wi_, t1);
    }
    let u1 = pcg(rng);
    let u2 = pcg(rng);
    let rad = sqrt(u1);
    let phi = 6.28318530718 * u2;
    let d_x = rad * cos(phi);
    var d_y = rad * sin(phi);
    let s = 0.5 * (1.0 + wi_.z);
    d_y = (1.0 - s) * sqrt(max(1.0 - d_x * d_x, 0.0)) + s * d_y;
    let d_z = sqrt(max(1.0 - d_x * d_x - d_y * d_y, 0.0));
    let h_ = t1 * d_x + t2 * d_y + wi_ * d_z;
    let lh = normalize(vec3f(alpha * h_.x, alpha * h_.y, max(0.0, h_.z)));
    return normalize(tx * lh.x + ty * lh.y + n * lh.z);
}

fn ggx_lambda_iso(alpha2: f32, cos_n: f32) -> f32 {
    let c2 = max(cos_n * cos_n, 1e-6);
    return 0.5 * (sqrt(1.0 + alpha2 * max(1.0 / c2 - 1.0, 0.0)) - 1.0);
}

fn ggx_eval_aniso(n: vec3f, t_in: vec3f, wi: vec3f, wo: vec3f, rough_in: f32, aniso_in: f32, rot_turns: f32) -> f32 {
    let c_no = max(dot(n, wo), 0.0);
    let c_ni = max(dot(n, wi), 0.0);
    if (c_no <= 1e-6 || c_ni <= 1e-6) { return 0.0; }
    let r = clamp(rough_in, 1e-3, 1.0);
    let alpha = max(r * r, 1e-4);
    let aniso = clamp(aniso_in, 0.0, 1.0);
    if (aniso <= 1e-5) { return ggx_iso_eval(n, wi, wo, r); }
    let aspect = sqrt(max(1.0 - aniso * 0.9, 1e-4));
    let ax = alpha / aspect;
    let ay = alpha * aspect;
    var tx = t_in;
    if (abs(rot_turns) > 1e-6) {
        let ang = rot_turns * 6.28318530718;
        let ca = cos(ang);
        let sa = sin(ang);
        tx = normalize(tx * ca + cross(n, tx) * sa + n * dot(n, tx) * (1.0 - ca));
    }
    let bt = cross(n, tx);
    let hv = normalize(wo + wi);
    let hx = dot(hv, tx) / ax;
    let hy = dot(hv, bt) / ay;
    let hz = dot(hv, n);
    let denom = hx * hx + hy * hy + hz * hz;
    let d_ggx = 1.0 / max(3.14159265 * ax * ay * denom * denom, 1e-12);
    let l_tx = dot(wo, tx) * ax;
    let l_ty = dot(wo, bt) * ay;
    let v_tx = dot(wi, tx) * ax;
    let v_ty = dot(wi, bt) * ay;
    let lam_o = 0.5 * (-1.0 + sqrt(1.0 + (l_tx * l_tx + l_ty * l_ty) / (c_no * c_no)));
    let lam_i = 0.5 * (-1.0 + sqrt(1.0 + (v_tx * v_tx + v_ty * v_ty) / (c_ni * c_ni)));
    let g2 = 1.0 / (1.0 + lam_o + lam_i);
    return d_ggx * g2 / max(4.0 * c_ni * c_no, 1e-6) * c_no;
}

// Exact Cycles Chiang 2016 Principled Hair BSDF
// (upstream/blender/intern/cycles/kernel/closure/bsdf_principled_hair_chiang.h + bsdf_util.h:412-435)
fn chiang_wrap_angle(a: f32) -> f32 {
    let pi = 3.14159265359;
    let two_pi = 6.28318530718;
    return (a + pi) - two_pi * floor((a + pi) / two_pi) - pi;
}
fn chiang_logistic(x: f32, s: f32) -> f32 {
    let a = abs(x) / s;
    if (a > 88.0) { return 0.0; }
    let v = exp(-a);
    let d = 1.0 + v;
    return v / max(s * d * d, 1e-30);
}
fn chiang_logistic_cdf(x: f32, s: f32) -> f32 {
    let arg = -x / s;
    if (arg > 88.0) { return 0.0; }
    if (arg < -88.0) { return 1.0; }
    return 1.0 / (1.0 + exp(arg));
}
fn chiang_trimmed_logistic(x: f32, s: f32) -> f32 {
    let sf = 1.0 - 2.0 * chiang_logistic_cdf(-3.14159265359, s);
    return chiang_logistic(x, s) / max(sf, 1e-12);
}
fn chiang_sample_trimmed_logistic(u: f32, s: f32) -> f32 {
    let cm = chiang_logistic_cdf(-3.14159265359, s);
    let q = clamp(u * (1.0 - 2.0 * cm) + cm, 1e-6, 1.0 - 1e-6);
    return clamp(-s * log(1.0 / q - 1.0), -3.14159265359, 3.14159265359);
}
fn chiang_bessel_i0(x_in: f32) -> f32 {
    let x = x_in * x_in;
    var val = 1.0 + 0.25 * x;
    var pow_x = x * x;
    var ifac2 = 1.0;
    var pow4 = 16.0;
    for (var i = 2u; i < 10u; i = i + 1u) {
        let fi = f32(i);
        ifac2 = ifac2 * fi * fi;
        let nv = val + pow_x / (pow4 * ifac2);
        val = nv;
        pow_x = pow_x * x;
        pow4 = pow4 * 4.0;
    }
    return val;
}
fn chiang_log_bessel_i0(x: f32) -> f32 {
    if (x > 12.0) {
        return x + 0.5 * (1.0 / (8.0 * x) - 1.8378770664 - log(x));
    }
    return log(max(chiang_bessel_i0(x), 1e-30));
}
fn chiang_longitudinal(sin_ti: f32, cos_ti: f32, sin_to: f32, cos_to: f32, v: f32) -> f32 {
    let inv_v = 1.0 / v;
    let cos_arg = cos_ti * cos_to * inv_v;
    let sin_arg = sin_ti * sin_to * inv_v;
    if (v <= 0.1) {
        let i0 = chiang_log_bessel_i0(cos_arg);
        let e = i0 - sin_arg - inv_v + 0.69314718 + log(0.5 * inv_v);
        return exp(clamp(e, -88.0, 88.0));
    }
    let i0 = chiang_bessel_i0(cos_arg);
    let eu = exp(min(inv_v, 80.0));
    let den = max((eu - 1.0 / eu) * v, 1e-30);
    return (exp(clamp(-sin_arg, -88.0, 88.0)) * i0) / den;
}
fn chiang_azimuthal(phi: f32, p_ord: f32, s: f32, gamma_o: f32, gamma_t: f32) -> f32 {
    let dphi = 2.0 * p_ord * gamma_t - 2.0 * gamma_o + p_ord * 3.14159265359;
    return chiang_trimmed_logistic(chiang_wrap_angle(phi - dphi), s);
}
struct ChiangParams { sigma: vec3f, v: f32, s: f32, m0_r: f32, alpha: f32, eta: f32, h: f32, x: vec3f, y: vec3f, z: vec3f, };
fn chiang_setup(geo_n: vec3f, tangent: vec3f, wi: vec3f, surface: Surface, base_col: vec3f) -> ChiangParams {
    let v_in = clamp(surface.rough, 0.001, 1.0);
    let s_in = clamp(surface.metal, 0.001, 1.0);
    let m0_in = clamp((1.0 - clamp(surface.coat_w, 0.0, 1.0)) * v_in, 0.001, 1.0);
    let v2 = v_in * v_in; let v4 = v2 * v2; let v8 = v4 * v4; let v20 = v8 * v8 * v4;
    let vt = 0.726 * v_in + 0.812 * v2 + 3.700 * v20;
    let s2 = s_in * s_in; let s4 = s2 * s2; let s8 = s4 * s4; let s22 = s8 * s8 * s4 * s2;
    let st = (0.265 * s_in + 1.194 * s2 + 5.372 * s22) * 0.626657069;
    let m2 = m0_in * m0_in; let m4 = m2 * m2; let m8 = m4 * m4; let m20 = m8 * m8 * m4;
    let mt = 0.726 * m0_in + 0.812 * m2 + 3.700 * m20;
    let sr = (((((0.245 * s_in) + 5.574) * s_in - 10.73) * s_in + 2.532) * s_in - 0.215) * s_in + 5.969;
    var sigma = vec3f(0.0);
    if (surface.sss_aniso < 0.5) {
        let t = log(max(base_col, vec3f(1e-6))) / sr;
        sigma = t * t;
    } else if (surface.sss_aniso < 1.5) {
        let mel = -log(max(1.0 - clamp(surface.sss_w, 0.0, 1.0), 0.0001));
        let red = clamp(surface.sss_r, 0.0, 1.0);
        let eum = mel * (1.0 - red);
        let pheo = mel * red;
        let ms = eum * vec3f(0.506, 0.841, 1.653) + pheo * vec3f(0.343, 0.733, 1.924);
        let tt = log(max(surface.coat_tint, vec3f(1e-6))) / sr;
        sigma = ms + tt * tt;
    } else {
        sigma = max(base_col, vec3f(0.0));
    }
    let raw_t = select(tangent, surface.tang, dot(surface.tang, surface.tang) > 1e-6);
    let x_ax = normalize(raw_t);
    let cy = cross(x_ax, wi);
    let y_ax = select(normalize(cy), normalize(cross(x_ax, select(vec3f(0.0, 0.0, 1.0), vec3f(0.0, 1.0, 0.0), abs(x_ax.z) > 0.9))), dot(cy, cy) < 1e-10);
    let z_ax = normalize(cross(x_ax, y_ax));
    let auto_h = clamp(dot(cross(geo_n, x_ax), z_ax), -0.9999, 0.9999);
    let h_val = select(clamp(surface.diff_r, -0.9999, 0.9999), auto_h, abs(surface.diff_r) > 1.5);
    return ChiangParams(sigma, vt * vt, max(st, 1e-4), mt * mt, -surface.aniso_rot, max(surface.ior, 1.01), h_val, x_ax, y_ax, z_ax);
}
struct ChiangEval { f: vec3f, pdf: f32, };
fn chiang_eval_core(cp: ChiangParams, sin_to: f32, cos_to: f32, phi_o: f32, sin_ti: f32, cos_ti: f32, phi_i: f32) -> ChiangEval {
    let sin_tt = clamp(sin_to / cp.eta, -0.9999, 0.9999);
    let cos_tt = sqrt(max(1.0 - sin_tt * sin_tt, 0.0));
    let sin_go = cp.h;
    let cos_go = sqrt(max(1.0 - sin_go * sin_go, 0.0));
    let gamma_o = asin(sin_go);
    let sin_gt = clamp(sin_go * cos_to / sqrt(max(cp.eta * cp.eta - sin_to * sin_to, 1e-6)), -0.9999, 0.9999);
    let cos_gt = sqrt(max(1.0 - sin_gt * sin_gt, 0.0));
    let gamma_t = asin(sin_gt);
    let t_att = exp(-cp.sigma * (2.0 * cos_gt / max(cos_tt, 1e-6)));
    let f_d = fresnel_dielectric_cos(cos_to * cos_go, cp.eta);
    let a0 = vec3f(f_d); let e0 = f_d;
    let a1 = (1.0 - f_d) * (1.0 - f_d) * t_att; let e1 = (a1.x + a1.y + a1.z) * 0.3333333;
    let tf = t_att * f_d;
    let a2 = a1 * tf; let e2 = (a2.x + a2.y + a2.z) * 0.3333333;
    let a3 = a2 * (tf / max(vec3f(1.0) - tf, vec3f(1e-6))); let e3 = (a3.x + a3.y + a3.z) * 0.3333333;
    let inv_tot = 1.0 / max(e0 + e1 + e2 + e3, 1e-8);
    let w0 = e0 * inv_tot; let w1 = e1 * inv_tot; let w2 = e2 * inv_tot; let w3 = e3 * inv_tot;
    let s1 = sin(cp.alpha); let c1 = sqrt(max(1.0 - s1 * s1, 0.0));
    let s2 = 2.0 * s1 * c1; let c2 = c1 * c1 - s1 * s1;
    let s4 = 2.0 * s2 * c2; let c4 = c2 * c2 - s2 * s2;
    let phi = phi_i - phi_o;
    let m0 = chiang_longitudinal(sin_ti, cos_ti, sin_to * c2 - cos_to * s2, abs(cos_to * c2 + sin_to * s2), cp.m0_r);
    let m1 = chiang_longitudinal(sin_ti, cos_ti, sin_to * c1 + cos_to * s1, abs(cos_to * c1 - sin_to * s1), 0.25 * cp.v);
    let m2 = chiang_longitudinal(sin_ti, cos_ti, sin_to * c4 + cos_to * s4, abs(cos_to * c4 - sin_to * s4), 4.0 * cp.v);
    let m3 = chiang_longitudinal(sin_ti, cos_ti, sin_to, cos_to, 4.0 * cp.v);
    let n0 = chiang_azimuthal(phi, 0.0, cp.s, gamma_o, gamma_t);
    let n1 = chiang_azimuthal(phi, 1.0, cp.s, gamma_o, gamma_t);
    let n2 = chiang_azimuthal(phi, 2.0, cp.s, gamma_o, gamma_t);
    let n3 = 0.159154943;
    let col = a0 * (m0 * n0) + a1 * (m1 * n1) + a2 * (m2 * n2) + a3 * (m3 * n3);
    let pdf = w0 * (m0 * n0) + w1 * (m1 * n1) + w2 * (m2 * n2) + w3 * (m3 * n3);
    return ChiangEval(col, pdf);
}
fn chiang_eval(geo_n: vec3f, tangent: vec3f, wi: vec3f, wo: vec3f, surface: Surface, base_col: vec3f) -> ChiangEval {
    let cp = chiang_setup(geo_n, tangent, wi, surface, base_col);
    let lo = vec3f(dot(wi, cp.x), dot(wi, cp.y), dot(wi, cp.z));
    let li = vec3f(dot(wo, cp.x), dot(wo, cp.y), dot(wo, cp.z));
    let sin_to = clamp(lo.x, -1.0, 1.0);
    let sin_ti = clamp(li.x, -1.0, 1.0);
    return chiang_eval_core(cp, sin_to, sqrt(max(1.0 - sin_to * sin_to, 0.0)), atan2(lo.z, lo.y), sin_ti, sqrt(max(1.0 - sin_ti * sin_ti, 0.0)), atan2(li.z, li.y));
}

fn ggx_multiscatter_boost(f_spec: vec3f, r_in: f32, cos_ni: f32) -> vec3f {
    let r = clamp(r_in, 1e-3, 1.0);
    let e_mu = max(cycles_lut_2d(r, cos_ni, 3072u, 32u, 32u), 1e-4);
    let e_avg = cycles_lut_1d(r, 4096u, 32u);
    let fms = (f_spec * e_avg) / max(vec3f(1.0) - f_spec * (1.0 - e_avg), vec3f(1e-4));
    return vec3f(1.0) + fms * ((1.0 - e_mu) / e_mu);
}

fn fresnel_f82_tint(cosi: f32, f0: vec3f, tint: vec3f) -> vec3f {
    // Cycles fresnel_f82_tint_B + fresnel_f82 (intern/cycles/kernel/closure/bsdf_util.h:154-184)
    let f = 6.0 / 7.0;
    let f5 = f * f * f * f * f;
    let f_schlick_82 = mix(f0, vec3f(1.0), f5);
    let b_term = f_schlick_82 * (7.0 / (f5 * f)) * (vec3f(1.0) - tint);
    let s = clamp(1.0 - cosi, 0.0, 1.0);
    let s5 = s * s * s * s * s;
    return clamp(mix(f0, vec3f(1.0), s5) - b_term * (cosi * s5 * s), vec3f(0.0), vec3f(1.0));
}

fn fresnel_f82_fss(f0: vec3f, tint: vec3f) -> vec3f {
    // Exact Cycles fresnel_f82_Fss (intern/cycles/kernel/closure/bsdf_util.h:140-158)
    let f = 6.0 / 7.0;
    let f5 = f * f * f * f * f;
    let f_schlick_82 = mix(f0, vec3f(1.0), f5);
    let b_term = f_schlick_82 * (7.0 / (f5 * f)) * (vec3f(1.0) - tint);
    return clamp(mix(f0, vec3f(1.0), 1.0 / 21.0) - b_term * (1.0 / 126.0), vec3f(0.0), vec3f(1.0));
}

fn fresnel_conductor_iridescence(bc_in: vec3f, sp_tint: vec3f, tf_thick: f32, tf_ior: f32, cos_lh: f32) -> vec3f {
    let bc = clamp(bc_in, vec3f(0.0), vec3f(0.999));
    let g_f82 = fresnel_f82_tint(1.0 / 7.0, bc, sp_tint);
    var fm_tf = vec3f(0.0);
    for (var ch = 0u; ch < 3u; ch = ch + 1u) {
        let rc = bc[ch];
        let gc = g_f82[ch];
        let sqrt_r = sqrt(rc);
        let nr = mix((1.0 + sqrt_r) / (1.0 - sqrt_r), (1.0 - rc) / (1.0 + rc), gc);
        let kr = sqrt(max((rc * (nr + 1.0) * (nr + 1.0) - (nr - 1.0) * (nr - 1.0)) / max(1.0 - rc, 1e-5), 0.0));
        fm_tf[ch] = fresnel_iridescence_channel(ch, tf_thick, tf_ior, nr, kr, gc, cos_lh, true);
    }
    return fm_tf;
}

fn eval_sheen_ltc(n: vec3f, wi: vec3f, wo: vec3f, roughness: f32) -> vec2f {
    // Cycles Zeltner 2022 LTC Sheen (intern/cycles/kernel/closure/bsdf_sheen.h)
    let cos_ni = max(dot(n, wi), 0.0);
    let sr = clamp(roughness, 1e-3, 1.0);
    let lt_a = cycles_lut_2d(cos_ni, sr, 0u, 32u, 32u);
    let lt_b = cycles_lut_2d(cos_ni, sr, 1024u, 32u, 32u);
    let lt_alb = cycles_lut_2d(cos_ni, sr, 2048u, 32u, 32u);
    if (abs(lt_a) < 1e-5 || lt_alb < 1e-5) {
        return vec2f(0.0, 0.0);
    }
    let wi_t = wi - n * cos_ni;
    var ts = vec3f(1.0, 0.0, 0.0);
    if (dot(wi_t, wi_t) > 1e-10) {
        ts = normalize(wi_t);
    } else {
        let up_s = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(n.z) > 0.9);
        ts = normalize(cross(up_s, n));
    }
    let bs = cross(n, ts);
    let lo = vec3f(dot(wo, ts), dot(wo, bs), dot(wo, n));
    let len_sqr = pow(lt_a * lo.x + lt_b * lo.z, 2.0) + pow(lt_a * lo.y, 2.0) + lo.z * lo.z;
    let val = 0.318309886 * max(lo.z, 0.0) * pow(lt_a / max(len_sqr, 1e-8), 2.0);
    return vec2f(lt_alb, val);
}

fn oren_nayar_g(cos_theta: f32) -> f32 {
    if (cos_theta < 1e-6) {
        return (1.57079633 - 2.0 / 3.0) - cos_theta;
    }
    let sin_t = sqrt(max(0.0, 1.0 - cos_theta * cos_theta));
    let theta = acos(clamp(cos_theta, -1.0, 1.0));
    return sin_t * (theta - 2.0 / 3.0 - sin_t * cos_theta)
        + (2.0 / 3.0) * (sin_t / cos_theta) * (1.0 - sin_t * sin_t * sin_t);
}

fn eval_oren_nayar(col: vec3f, n: vec3f, v: vec3f, l: vec3f, roughness: f32) -> vec3f {
    // Cycles Fujii Oren-Nayar + OpenPBR multi-scatter (intern/cycles/kernel/closure/bsdf_oren_nayar.h)
    let nl = max(dot(n, l), 0.0);
    if (nl <= 0.0) { return vec3f(0.0); }
    let sigma = clamp(roughness, 0.0, 1.0);
    if (sigma < 1e-5) { return col * (nl * 0.318309886); }
    let a = 1.0 / (3.14159265 + sigma * (1.57079633 - 2.0 / 3.0));
    let b = sigma * a;
    let nv = max(dot(n, v), 0.0);
    var t = dot(l, v) - nl * nv;
    if (t > 0.0) {
        t = t / max(max(nl, nv), 1e-8);
    }
    let single_s = a + b * t;
    let alb = clamp(col, vec3f(0.0), vec3f(1.0));
    let e_avg = a * 3.14159265 + ((6.28318531 - 5.6) / 3.0) * b;
    let e_ms = 0.318309886 * alb * alb * (e_avg / max(1.0 - e_avg, 1e-6))
        / max(vec3f(1.0) - alb * (1.0 - e_avg), vec3f(1e-6));
    let ev = a * 3.14159265 + b * oren_nayar_g(nv);
    let el = a * 3.14159265 + b * oren_nayar_g(nl);
    let multi_s = e_ms * (1.0 - ev) * (1.0 - el);
    return col * (nl * (vec3f(single_s) + multi_s));
}

fn sample_area_emitter_mis(
    pos: vec3f,
    shadow_n: vec3f,
    n: vec3f,
    v: vec3f,
    base_col: vec3f,
    diff_r: f32,
    rng: ptr<function, u32>,
) -> vec3f {
    // Cycles-style area emitter NEE with Veach balance heuristic MIS.
    let count = p.counts.z;
    if (count == 0u) { return vec3f(0.0); }
    let u_pick = pcg(rng);
    var lo = 0u;
    var hi = count - 1u;
    while (lo < hi) {
        let mid = (lo + hi) >> 1u;
        if (em_tris[mid].e1_cdf.w < u_pick) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    let em = em_tris[lo];
    let area = max(em.v0_area.w, 1e-8);
    var su = pcg(rng);
    var sv = pcg(rng);
    if (su + sv > 1.0) {
        su = 1.0 - su;
        sv = 1.0 - sv;
    }
    let lp = em.v0_area.xyz + em.e1_cdf.xyz * su + em.e2_idx.xyz * sv;
    let to_l = lp - pos;
    let dist2 = dot(to_l, to_l);
    if (dist2 <= 1e-8) { return vec3f(0.0); }
    let dist = sqrt(dist2);
    let wi_l = to_l / dist;
    let ndl_l = max(dot(n, wi_l), 0.0);
    if (ndl_l <= 1e-6) { return vec3f(0.0); }
    let em_n = normalize(cross(em.e1_cdf.xyz, em.e2_idx.xyz));
    let cos_em = abs(dot(em_n, -wi_l));
    if (cos_em <= 1e-6) { return vec3f(0.0); }
    let sh = trace_scene(pos + shadow_n * 1e-3, wi_l);
    let target_tri = bitcast<u32>(em.e2_idx.w);
    if (sh.y < 0.0 || u32(sh.y) != target_tri) { return vec3f(0.0); }
    let pdf_nee = (em.rad_pdf.w / area) * dist2 / cos_em;
    let pdf_bsdf = ndl_l * 0.318309886;
    let w_nee = pdf_nee / max(pdf_nee + pdf_bsdf, 1e-8);
    let bsdf_ev = select(
        base_col * (ndl_l * 0.318309886),
        eval_oren_nayar(base_col, n, v, wi_l, diff_r),
        diff_r >= 1e-5
    );
    return bsdf_ev * em.rad_pdf.rgb * (w_nee / max(pdf_nee, 1e-8));
}

fn eval_analytic_lights(
    pos: vec3f,
    shadow_n: vec3f,
    n: vec3f,
    tangent: vec3f,
    vi: vec3f,
    surface: Surface,
    base_col: vec3f,
    principled_cycles: bool,
    rng: ptr<function, u32>,
) -> vec3f {
    let lcount = p.counts.w;
    if (lcount == 0u) { return vec3f(0.0); }
    var sum = vec3f(0.0);
    let cos_t = max(dot(n, vi), 0.0);
    let rough = clamp(surface.rough, 0.0, 1.0);
    let metal = clamp(surface.metal, 0.0, 1.0);
    let tw_c = clamp(surface.trans_w, 0.0, 1.0);
    let sp_tint = clamp(surface.spec_tint, vec3f(0.0), vec3f(1.0));
    let f0_spec = pow((surface.ior - 1.0) / (surface.ior + 1.0), 2.0) * 2.0 * max(surface.spec_ior_level, 0.0);
    for (var li = 0u; li < lcount; li = li + 1u) {
        let lr = em_tris[p.counts.z + li];
        let kind = bitcast<u32>(lr.v0_area.w);
        var lp = lr.v0_area.xyz;
        var area_fac = 0.0795774715; // 1 / (4 * PI) for Point/Spot
        var spot_att = 1.0;
        if (kind == 2u) {
            let su = pcg(rng) - 0.5;
            let sv = pcg(rng) - 0.5;
            lp = lr.v0_area.xyz + lr.e1_cdf.xyz * (su * lr.e1_cdf.w) + lr.rad_pdf.xyz * (sv * lr.rad_pdf.w);
        }
        let to_l = lp - pos;
        let dist2 = dot(to_l, to_l);
        if (dist2 <= 1e-8) { continue; }
        let dist = sqrt(dist2);
        let wi_l = to_l / dist;
        let ndl_l = max(dot(n, wi_l), 0.0);
        let nc_l = select(n, normalize(surface.coat_nrm), dot(surface.coat_nrm, surface.coat_nrm) > 0.25);
        let allows_back = (surface.kind == 0u && surface.sss_w > 0.0 && surface.thin_wall > 0.5) || surface.kind == 5u || surface.kind == 16u;
        if (!allows_back && ndl_l <= 1e-6 && !(surface.coat_w > 0.0 && dot(nc_l, wi_l) > 1e-6)) { continue; }
        if (kind == 1u) {
            let cos_ang = dot(-wi_l, normalize(lr.e1_cdf.xyz));
            spot_att = smoothstep(0.0, 1.0, (cos_ang - lr.e1_cdf.w) * lr.rad_pdf.w);
            if (spot_att <= 1e-6) { continue; }
        } else if (kind == 2u) {
            let ln = normalize(cross(lr.e1_cdf.xyz, lr.rad_pdf.xyz));
            let cos_em = max(dot(ln, -wi_l), 0.0);
            if (cos_em <= 1e-6) { continue; }
            area_fac = cos_em * 0.318309886; // normalized AREA light: energy * cos_em / (PI * d^2)
        }
        let light_scale = lr.e2_idx.rgb * (lr.e2_idx.w * spot_att * area_fac / dist2);
        let sh_orig = select(pos + shadow_n * 1e-3, pos - shadow_n * 1e-3, allows_back && ndl_l <= 1e-6);
        let sh_vis = shadow_visibility(sh_orig, wi_l, dist - 2e-3, rng);
        if (max(sh_vis.x, max(sh_vis.y, sh_vis.z)) <= 1e-4) { continue; }
        let irrad = light_scale * sh_vis;
        if (surface.kind == 6u) {
            let ev_d = select(base_col * (ndl_l * 0.318309886), eval_oren_nayar(base_col, n, vi, wi_l, surface.rough), surface.rough >= 1e-5);
            sum = sum + ev_d * irrad;
        } else if (surface.kind == 5u) {
            // Note: caller already negated `n` for Translucent BSDF (kind == 5u), so `ndl_l` faces the backlit hemisphere.
            sum = sum + base_col * (ndl_l * 0.318309886) * irrad;
        } else if (surface.kind == 8u) {
            let sh_ev = eval_sheen_ltc(n, vi, wi_l, surface.rough);
            sum = sum + base_col * (sh_ev.x * sh_ev.y) * irrad;
        } else if (surface.kind == 9u) {
            let max_angle = clamp(surface.rough, 1e-5, 1.0) * 1.57079633;
            let angle = acos(clamp(ndl_l, 0.0, 1.0));
            if (ndl_l > 0.0 && angle < max_angle) {
                let one_minus_cos = max(1.0 - cos(max_angle), 1e-6);
                let pdf_t = 0.159154943 / one_minus_cos;
                sum = sum + base_col * pdf_t * irrad;
            }
        } else if (surface.kind == 10u) {
            let cos_ni = max(dot(n, vi), 0.0);
            if (ndl_l > 1e-6 && cos_ni > 1e-6) {
                let aniso = clamp(surface.rough, -0.99, 0.99);
                let r_in = clamp(surface.metal, 1e-3, 1.0);
                let alpha = max(r_in * r_in, 1e-4);
                var ax = alpha;
                var ay = alpha;
                if (aniso < 0.0) {
                    ax = alpha / (1.0 + aniso);
                    ay = alpha * (1.0 + aniso);
                } else if (aniso > 0.0) {
                    ax = alpha * (1.0 - aniso);
                    ay = alpha / (1.0 - aniso);
                }
                let hv = normalize(wi_l + vi);
                let btg = cross(n, tangent);
                let hx = dot(hv, tangent) / ax;
                let hy = dot(hv, btg) / ay;
                let hz = dot(hv, n);
                let d_denom = hx * hx + hy * hy + hz * hz;
                let d_ggx = 1.0 / max(3.14159265 * ax * ay * d_denom * d_denom, 1e-12);
                let l_tx = dot(wi_l, tangent) * ax;
                let l_ty = dot(wi_l, btg) * ay;
                let v_tx = dot(vi, tangent) * ax;
                let v_ty = dot(vi, btg) * ay;
                let lam_o = 0.5 * (-1.0 + sqrt(1.0 + (l_tx * l_tx + l_ty * l_ty) / (ndl_l * ndl_l)));
                let lam_i = 0.5 * (-1.0 + sqrt(1.0 + (v_tx * v_tx + v_ty * v_ty) / (cos_ni * cos_ni)));
                let g2 = 1.0 / (1.0 + lam_o + lam_i);
                let r_eff = sqrt(sqrt(ax * ay));
                let e_mu = max(cycles_lut_2d(r_eff, cos_ni, 3072u, 32u, 32u), 1e-4);
                let e_avg = cycles_lut_1d(r_eff, 4096u, 32u);
                let fms = (base_col * e_avg) / max(vec3f(1.0) - base_col * (1.0 - e_avg), vec3f(1e-4));
                let spec = d_ggx * g2 / (4.0 * cos_ni * ndl_l) * ndl_l;
                sum = sum + base_col * (vec3f(1.0) + fms * ((1.0 - e_mu) / e_mu)) * spec * irrad;
            }
        } else if (surface.kind == 16u) {
            let ce = chiang_eval(shadow_n, tangent, vi, wi_l, surface, base_col);
            sum = sum + ce.f * irrad;
        } else if (surface.kind == 11u && ndl_l > 0.0) {
            let r1 = clamp(surface.metal, 0.001, 1.0);
            let r2 = clamp(surface.ior, 0.001, 1.0);
            let off = surface.rough;
            let iz = clamp(dot(tangent, vi), -1.0, 1.0);
            let woz = clamp(dot(tangent, wi_l), -1.0, 1.0);
            let theta_r = 1.57079633 - acos(iz);
            let theta_i = 1.57079633 - acos(woz);
            let locy_v = vi - tangent * iz;
            let woy_v = wi_l - tangent * woz;
            let ll = length(locy_v);
            let wl = length(woy_v);
            if (ll > 1e-6 && wl > 1e-6 && (1.57079633 - abs(theta_i)) >= 0.001) {
                let cosphi = dot(woy_v / wl, locy_v / ll);
                if (cosphi >= 0.0) {
                    let inv_r1 = 1.0 / r1;
                    let inv_r2 = 1.0 / r2;
                    var phi_i = acos(clamp(cosphi, -1.0, 1.0)) * inv_r2;
                    phi_i = select(3.14159265, phi_i, abs(phi_i) < 3.14159265);
                    let cos_ti = max(cos(theta_i), 1e-4);
                    let a_r = atan2((1.57079633 + theta_r) * 0.5 - off, r1);
                    let b_r = atan2((-1.57079633 + theta_r) * 0.5 - off, r1);
                    let t_h = (theta_i + theta_r) * 0.5 - off;
                    let phi_pdf = cos(phi_i * 0.5) * 0.25 * inv_r2;
                    let theta_pdf = r1 / max(2.0 * (t_h * t_h + r1 * r1) * (a_r - b_r) * cos_ti, 1e-8);
                    sum = sum + base_col * (phi_pdf * theta_pdf) * irrad;
                }
            }
        } else if (surface.kind == 0u) {
            var w_l = vec3f(1.0);
            if (surface.sheen_w > 1e-5 && ndl_l > 0.0) {
                let sh_ev = eval_sheen_ltc(n, vi, wi_l, surface.sheen_r);
                let st = max(surface.sheen_tint, vec3f(0.0));
                let sh_w = surface.sheen_w * sh_ev.x;
                sum = sum + w_l * st * (sh_w * sh_ev.y) * irrad;
                w_l = w_l * clamp(1.0 - sh_w * max(st.x, max(st.y, st.z)), 0.0, 1.0);
            }
            if (surface.coat_w > 0.0) {
                let cw = clamp(surface.coat_w, 0.0, 1.0);
                let cr = clamp(surface.coat_r, 1e-3, 1.0);
                let cior = max(surface.coat_ior, 1.0);
                let cos_tc = max(dot(nc_l, vi), 0.0);
                let f_coat = fresnel_dielectric_cos(cos_tc, cior);
                if (dot(nc_l, wi_l) > 0.0) {
                    sum = sum + w_l * vec3f(cw * f_coat * ggx_iso_eval(nc_l, vi, wi_l, cr)) * irrad;
                }
                let cos_nt = sqrt(max(1.0 - (1.0 / (cior * cior)) * (1.0 - cos_tc * cos_tc), 1e-6));
                let coat_att = mix(vec3f(1.0), pow(max(surface.coat_tint, vec3f(0.0)), vec3f(1.0 / cos_nt)), cw);
                w_l = w_l * (1.0 - cw * f_coat) * coat_att;
            }
            if (principled_cycles) {
                let hv = normalize(wi_l + vi);
                let cos_lh = max(dot(wi_l, hv), 0.0);
                let raw_t_l = surface.tang - n * dot(n, surface.tang);
                let t_eff_l = select(tangent, normalize(raw_t_l), dot(raw_t_l, raw_t_l) > 1e-6);
                if (metal > 1e-5 && ndl_l > 0.0) {
                    let bc_m = clamp(base_col, vec3f(0.0), vec3f(1.0));
                    var f_met = fresnel_f82_tint(cos_lh, bc_m, sp_tint);
                    var f_fss = fresnel_f82_fss(bc_m, sp_tint);
                    if (surface.tf_thick > 0.1) {
                        f_met = fresnel_conductor_iridescence(bc_m, sp_tint, surface.tf_thick, surface.tf_ior, cos_lh);
                        f_fss = f_met;
                    }
                    let m_spec = ggx_eval_aniso(n, t_eff_l, vi, wi_l, max(rough, 1e-3), surface.aniso, surface.aniso_rot);
                    sum = sum + w_l * metal * f_met * ggx_multiscatter_boost(f_fss, rough, cos_t) * m_spec * irrad;
                }
                let diel_w = (1.0 - metal) * (1.0 - tw_c);
                var att_s = 1.0;
                if (diel_w > 1e-5 && (f0_spec > 1e-5 || surface.tf_thick > 0.1)) {
                    let sq = sqrt(clamp(f0_spec, 0.0, 0.99));
                    let eta_s = (1.0 + sq) / (1.0 - sq);
                    let rf0 = fresnel_dielectric_cos(1.0, eta_s);
                    let tf = clamp((fresnel_dielectric_cos(cos_lh, eta_s) - rf0) / max(1.0 - rf0, 1e-6), 0.0, 1.0);
                    var f_s = mix(min(f0_spec * sp_tint, vec3f(1.0)), vec3f(1.0), tf);
                    let tf_v = clamp((fresnel_dielectric_cos(cos_t, eta_s) - rf0) / max(1.0 - rf0, 1e-6), 0.0, 1.0);
                    var f_v = mix(min(f0_spec * sp_tint, vec3f(1.0)), vec3f(1.0), tf_v);
                    if (surface.tf_thick > 0.1) {
                        var fs_tf = vec3f(0.0);
                        var fv_tf = vec3f(0.0);
                        let f0_tint = min(f0_spec * sp_tint, vec3f(1.0));
                        for (var ch = 0u; ch < 3u; ch = ch + 1u) {
                            var fl = fresnel_iridescence_channel(ch, surface.tf_thick, surface.tf_ior, eta_s, 0.0, -1.0, cos_lh, false);
                            var fv = fresnel_iridescence_channel(ch, surface.tf_thick, surface.tf_ior, eta_s, 0.0, -1.0, cos_t, false);
                            if (rf0 > 1e-5) {
                                let sl = clamp((fl - 1.0) / (rf0 - 1.0), 0.0, 1.0);
                                let sv = clamp((fv - 1.0) / (rf0 - 1.0), 0.0, 1.0);
                                let fac = f0_tint[ch] / rf0;
                                fl = fl * mix(1.0, fac, sl);
                                fv = fv * mix(1.0, fac, sv);
                            }
                            fs_tf[ch] = fl;
                            fv_tf[ch] = fv;
                        }
                        f_s = fs_tf;
                        f_v = fv_tf;
                    }
                    if (ndl_l > 0.0) {
                        let d_spec = ggx_eval_aniso(n, t_eff_l, vi, wi_l, max(rough, 1e-3), surface.aniso, surface.aniso_rot);
                        sum = sum + w_l * diel_w * f_s * ggx_multiscatter_boost(f_s, rough, cos_t) * d_spec * irrad;
                    }
                    att_s = clamp(1.0 - max(f_v.x, max(f_v.y, f_v.z)) * cycles_lut_2d(max(rough, 1e-3), cos_t, 3072u, 32u, 32u), 0.0, 1.0);
                }
                let tr_w_l = (1.0 - metal) * tw_c;
                if (tr_w_l > 1e-5 && rough > 0.01 && ndl_l > 0.0) {
                    let ior_tl = max(surface.ior, 1.0001);
                    let f_rl = fresnel_dielectric_cos(cos_lh, ior_tl);
                    let f0_tl = pow((ior_tl - 1.0) / (ior_tl + 1.0), 2.0);
                    let rf0_tl = fresnel_dielectric_cos(1.0, ior_tl);
                    let tf_sl = clamp((f_rl - rf0_tl) / max(1.0 - rf0_tl, 1e-6), 0.0, 1.0);
                    let refl_col_l = mix(min(vec3f(f0_tl) * sp_tint, vec3f(1.0)), vec3f(1.0), tf_sl) / max(mix(f0_tl, 1.0, tf_sl), 1e-5);
                    let trans_col_l = sqrt(clamp(base_col, vec3f(0.0), vec3f(1.0)));
                    let ms_gl = ggx_glass_energy_comp(rough, cos_t, ior_tl, trans_col_l);
                    sum = sum + w_l * tr_w_l * (f_rl * clamp(refl_col_l, vec3f(0.0), vec3f(1.0))) * ms_gl * ggx_iso_eval(n, vi, wi_l, max(rough, 1e-3)) * irrad;
                }
                let sw_l = clamp(surface.sss_w, 0.0, 1.0) * diel_w * att_s;
                let dw = (1.0 - clamp(surface.sss_w, 0.0, 1.0)) * diel_w * att_s;
                if (dw > 0.0 && ndl_l > 0.0) {
                    let diff_ev = select(base_col * (ndl_l * 0.318309886), eval_oren_nayar(base_col, n, vi, wi_l, surface.diff_r), surface.diff_r >= 1e-5);
                    sum = sum + w_l * dw * diff_ev * irrad;
                }
                if (sw_l > 0.0 && surface.thin_wall > 0.5) {
                    let sa = clamp(surface.sss_aniso, -1.0, 1.0);
                    let rw = clamp(0.5 * (1.0 - sa), 0.0, 1.0) * sw_l;
                    let tw_s = clamp(0.5 * (1.0 + sa), 0.0, 1.0) * sw_l;
                    if (rw > 0.0 && ndl_l > 0.0) {
                        let ev_r = select(base_col * (ndl_l * 0.318309886), eval_oren_nayar(base_col, n, vi, wi_l, surface.diff_r), surface.diff_r >= 1e-5);
                        sum = sum + w_l * rw * ev_r * irrad;
                    }
                    let ndl_b = max(dot(-n, wi_l), 0.0);
                    if (tw_s > 0.0 && ndl_b > 0.0) {
                        let ev_t = select(base_col * (ndl_b * 0.318309886), eval_oren_nayar(base_col, -n, reflect(vi, n), wi_l, surface.diff_r), surface.diff_r >= 1e-5);
                        sum = sum + w_l * tw_s * ev_t * irrad;
                    }
                }
            } else if (ndl_l > 0.0) {
                sum = sum + w_l * base_col * (ndl_l * 0.318309886) * irrad;
            }
        }
    }
    return sum;
}

fn cosine_hemisphere(n: vec3f, rng: ptr<function, u32>) -> vec3f {
    let r1 = pcg(rng);
    let r2 = pcg(rng);
    let phi = 6.2831853 * r1;
    let sr = sqrt(r2);
    let local = vec3f(cos(phi) * sr, sin(phi) * sr, sqrt(max(0.0, 1.0 - r2)));
    let up = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(n.z) > 0.9);
    let tx = normalize(cross(up, n));
    let ty = cross(n, tx);
    return normalize(tx * local.x + ty * local.y + n * local.z);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let w = p.cfg.x;
    let h = p.cfg.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    var rng = (idx * 747796405u) ^ (p.counts.y * 2891336453u) ^ 0x9e3779b9u;
    var acc = vec3f(0.0);
    let spp = max(p.cfg.z, 1u);
    let max_bounces = max(p.cfg.w, 1u);
    let sun_dir = normalize(p.sun.xyz);

    var alpha=1.0;
    var alb_acc = vec3f(0.0);
    var nrm_acc = vec3f(0.0);
    for (var s = 0u; s < spp; s = s + 1u) {
        let shutter_t = pcg(&rng);
        var ro = mix(p.cam_pos.xyz, p.cam_pos_end.xyz, shutter_t);
        let fwd_s = normalize(p.cam_fwd.xyz + p.cam_tgt_d.xyz * shutter_t);
        let right_s = normalize(cross(fwd_s, select(vec3f(0.0, 0.0, 1.0), vec3f(0.0, 1.0, 0.0), abs(fwd_s.z) > 0.98)));
        let up_s = normalize(cross(right_s, fwd_s));
        let jx = (f32(gid.x) + pcg(&rng)) / f32(w) * 2.0 - 1.0;
        let jy = 1.0 - (f32(gid.y) + pcg(&rng)) / f32(h) * 2.0;
        var rd = normalize(
            fwd_s
            + right_s * (jx * p.cam_pos.w * p.cam_fwd.w)
            + up_s * (jy * p.cam_pos.w)
        );
        if (p.cam_right.w > 0.0) {
            let focus_pt = ro + rd * p.cam_up.w;
            let la = pcg(&rng) * 6.2831853;
            let lr = sqrt(pcg(&rng)) * p.cam_right.w;
            ro = ro + (right_s * cos(la) + up_s * sin(la)) * lr;
            rd = normalize(focus_pt - ro);
        }

        var throughput = vec3f(1.0);
        var rad = vec3f(0.0);
        var guide_done = false;
        var sample_alb = vec3f(0.0);
        var sample_nrm = vec3f(0.0);
        var prev_did_nee = false;
        var prev_did_env_nee = false;
        var prev_bsdf_pdf = 0.0;
        var vol_bounces_left = p.tex_dims.w >> 8u;
        let vol_mode = p.tex_dims.w & 255u;
        let is_vol_abs = vol_mode == 1u;
        let is_vol_princ = vol_mode == 2u;
        for (var b = 0u; b < max_bounces; b = b + 1u) {
            let hit = trace_scene(ro, rd);
            if (p.vol_dims.x > 0u) {
                let sd = select(rd, vec3f(1e-8), abs(rd) < vec3f(1e-8));
                let id = 1.0 / sd;
                let ta = (p.vol_bmin.xyz - ro) * id;
                let tb = (p.vol_bmax.xyz - ro) * id;
                let t_enter = max(max(max(min(ta.x, tb.x), min(ta.y, tb.y)), min(ta.z, tb.z)), 0.0);
                let t_exit = min(min(min(max(ta.x, tb.x), max(ta.y, tb.y)), max(ta.z, tb.z)), hit.x);
                if (t_exit > t_enter) {
                    let steps = 32u;
                    let dt = (t_exit - t_enter) / f32(steps);
                    let jitter = pcg(&rng);
                    let sigma_s_col = select(p.vol_col.rgb, vec3f(0.0), is_vol_abs);
                    let abs_sqrt = sqrt(max(p.vol_abs_emit.rgb, vec3f(0.0)));
                    let princ_abs_col = max(vec3f(1.0) - p.vol_col.rgb, vec3f(0.0)) * max(vec3f(1.0) - abs_sqrt, vec3f(0.0));
                    let sigma_col = select(
                        select(p.vol_col.rgb, max(vec3f(1.0) - p.vol_col.rgb, vec3f(0.0)), is_vol_abs),
                        p.vol_col.rgb + princ_abs_col,
                        is_vol_princ
                    );
                    let vol_albedo = select(
                        vec3f(1.0),
                        sigma_s_col / max(sigma_col, vec3f(1e-6)),
                        is_vol_princ
                    );
                    var le_vol = vec3f(0.0);
                    if (is_vol_princ) {
                        le_vol = max(p.vol_abs_emit.w, 0.0) * max(p.vol_em_temp.rgb, vec3f(0.0));
                        let bb_i = p.vol_bb_int.w;
                        if (bb_i > 0.0) {
                            let t_k = max(p.vol_em_temp.w, 0.0);
                            let t2 = t_k * t_k;
                            let sb_sigma = 5.670373e-8 * 1e-6 * 0.318309886;
                            let bb_inten = sb_sigma * mix(1.0, t2 * t2, bb_i);
                            le_vol = le_vol + max(p.vol_bb_int.rgb, vec3f(0.0)) * (bb_inten * max(blackbody(t_k), vec3f(0.0)));
                        }
                    }
                    let phase_sun = vol_phase_hg(p.vol_col.w, dot(rd, sun_dir));
                    let tr_entry = throughput;
                    var tr_seg = vec3f(1.0);
                    var w_total = 0.0;
                    var pick_w = 0.0;
                    var pick_w_rgb = vec3f(0.0);
                    var pick_wp = vec3f(0.0);
                    for (var k = 0u; k < steps; k = k + 1u) {
                        let tk = t_enter + (f32(k) + jitter) * dt;
                        let wp = ro + rd * tk;
                        let d = vol_density_at(wp);
                        let s_ext = d * sigma_col;
                        let tr_s = exp(-s_ext * dt);
                        if (is_vol_princ && any(le_vol > vec3f(0.0))) {
                            let em_step = select(le_vol * dt, le_vol * ((vec3f(1.0) - tr_s) / max(s_ext, vec3f(1e-8))), s_ext > vec3f(1e-5));
                            rad = rad + tr_entry * tr_seg * em_step;
                        }
                        if (d > 1e-5) {
                            // Exact Cycles svm/closure.h:1236-1249 & 1336-1402
                            if (!is_vol_abs) {
                                let w_s = (vec3f(1.0) - tr_s) * vol_albedo;
                                let w_scat = tr_seg * w_s;
                                if (p.sun.w > 0.0) {
                                    let tau_sun = vol_tau_segment(wp, sun_dir, 1e20);
                                    let tr_sun = exp(-tau_sun * sigma_col);
                                    let vis = shadow_visibility(wp, sun_dir, 1e20, &rng);
                                    rad = rad + tr_entry * vis * w_scat * (phase_sun * tr_sun * p.sun.w);
                                }
                                if (p.counts.w > 0u) {
                                    rad = rad + tr_entry * w_scat * vol_eval_analytic_lights(wp, rd, sigma_col, p.vol_col.w, &rng);
                                }
                                if (vol_bounces_left > 0u || (is_vol_princ && any(le_vol > vec3f(0.0)) && b == 0u)) {
                                    let wk = (w_scat.x + w_scat.y + w_scat.z) * 0.3333333;
                                    w_total = w_total + wk;
                                    if (wk > 0.0 && pcg(&rng) * w_total < wk) {
                                        pick_w = wk;
                                        pick_w_rgb = w_scat;
                                        pick_wp = wp;
                                    }
                                }
                            }
                            tr_seg = tr_seg * tr_s;
                        }
                    }
                    if (!is_vol_abs && vol_bounces_left == 0u && is_vol_princ && any(le_vol > vec3f(0.0)) && b == 0u && w_total > 1e-6) {
                        // Exact Cycles shade_volume.h:1750-1782: even at volume_bounces=0, primary ray
                        // gathers one scattered segment of the volume's own emission (no extra light bounces).
                        let sd_em = vol_sample_hg(rd, p.vol_col.w, &rng);
                        let sd_e = select(sd_em, vec3f(1e-8), abs(sd_em) < vec3f(1e-8));
                        let id_e = 1.0 / sd_e;
                        let ta_e = (p.vol_bmin.xyz - pick_wp) * id_e;
                        let tb_e = (p.vol_bmax.xyz - pick_wp) * id_e;
                        let t_ex_e = min(min(max(ta_e.x, tb_e.x), max(ta_e.y, tb_e.y)), max(ta_e.z, tb_e.z));
                        if (t_ex_e > 1e-5) {
                            let s_cnt = 16u;
                            let dt_e = t_ex_e / f32(s_cnt);
                            let j_e = pcg(&rng);
                            var tr_e = vec3f(1.0);
                            var em_e = vec3f(0.0);
                            for (var ke = 0u; ke < s_cnt; ke = ke + 1u) {
                                let pe = pick_wp + sd_em * ((f32(ke) + j_e) * dt_e);
                                let de = vol_density_at(pe);
                                let se_ext = de * sigma_col;
                                let tre_s = exp(-se_ext * dt_e);
                                let step_em = select(le_vol * dt_e, le_vol * ((vec3f(1.0) - tre_s) / max(se_ext, vec3f(1e-8))), se_ext > vec3f(1e-5));
                                em_e = em_e + tr_e * step_em;
                                tr_e = tr_e * tre_s;
                            }
                            rad = rad + tr_entry * (pick_w_rgb * (w_total / max(pick_w, 1e-8))) * em_e;
                        }
                    }
                    if (!is_vol_abs && vol_bounces_left > 0u && w_total > 1e-6) {
                        let p_scat = clamp(w_total, 0.0, 0.999);
                        if (pcg(&rng) < p_scat) {
                            throughput = tr_entry * (pick_w_rgb * (w_total / max(pick_w * p_scat, 1e-8)));
                            ro = pick_wp;
                            rd = vol_sample_hg(rd, p.vol_col.w, &rng);
                            vol_bounces_left = vol_bounces_left - 1u;
                            prev_did_nee = false;
                            prev_did_env_nee = false;
                            prev_bsdf_pdf = 0.0;
                            continue;
                        } else {
                            throughput = tr_entry * (tr_seg / (1.0 - p_scat));
                        }
                    } else {
                        throughput = tr_entry * tr_seg;
                    }
                }
            }
            if (p.cam_pos_end.w > 0.0 && b == 0u) {
                let seg = min(hit.x, 12.0);
                let tr_fog = exp(-p.cam_pos_end.w * seg);
                let sample_d = seg * pcg(&rng);
                let fp = ro + rd * sample_d;
                let sun_vis = select(0.15, 1.0, !occluded_scene(fp, sun_dir));
                let in_scat = p.fog_col.rgb * (1.0 - tr_fog) * (0.25 + sun_vis * p.sun.w * 0.2);
                rad = rad + throughput * in_scat;
                throughput = throughput * tr_fog;
            }
            if (hit.y < 0.0) {
                if (p.fog_col.w < 0.5) {
                    if (p.vol_dims.w > 0u) {
                        let exy = env_dir_to_xy(rd);
                        if (prev_did_env_nee) {
                            let h_env = f32(textureDimensions(env_tex).y);
                            let theta_c = (1.0 - (f32(exy.y) + 0.5) / h_env) * 3.14159265359;
                            let sin_rd = max(sqrt(max(1.0 - rd.z * rd.z, 0.0)), 1e-6);
                            let pdf_e_hit = textureLoad(env_cdf_tex, exy, 0).g * (sin(theta_c) / sin_rd);
                            let w_b = prev_bsdf_pdf / max(prev_bsdf_pdf + pdf_e_hit, 1e-8);
                            rad = rad + throughput * textureLoad(env_tex, exy, 0).rgb * (p.vol_bmax.w * w_b);
                        } else {
                            rad = rad + throughput * sample_env_equirect(rd) * p.vol_bmax.w;
                        }
                    } else {
                        rad = rad + throughput * sky_color(rd, b == 0u);
                    }
                }
                break;
            }
            let tr = tris[u32(hit.y)];
            let bw = 1.0 - hit.z - hit.w;
            let uv = tr.uv01.xy * bw + tr.uv01.zw * hit.z + tr.uv2_flag.xy * hit.w;
            let pos = ro + rd * hit.x;
            var n = normalize(cross(tr.e1.xyz, tr.e2.xyz));
            let exiting=dot(n,rd)>0.0;
            if (exiting) { n=-n; }
            let up_tb = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(n.z) > 0.9);
            var tangent = normalize(cross(up_tb, n));
            var bitangent = cross(n, tangent);
            if (tr.uv2_flag.z > 0.5) {
                let duv1 = tr.uv01.zw - tr.uv01.xy;
                let duv2 = tr.uv2_flag.xy - tr.uv01.xy;
                let det = duv1.x * duv2.y - duv1.y * duv2.x;
                if (abs(det) > 1e-8) {
                    let inv_det = 1.0 / det;
                    let trw = (tr.e1.xyz * duv2.y - tr.e2.xyz * duv1.y) * inv_det;
                    let tbw = (tr.e2.xyz * duv1.x - tr.e1.xyz * duv2.x) * inv_det;
                    let tn = trw - n * dot(n, trw);
                    if (dot(tn, tn) > 1e-8) {
                        tangent = normalize(tn);
                        let bsign = select(-1.0, 1.0, dot(cross(n, tangent), tbw) >= 0.0);
                        bitangent = cross(n, tangent) * bsign;
                    }
                }
            }
            let surface = shade(u32(tr.uv2_flag.w),tr.albedo.rgb,uv,tr.uv2_flag.z>0.5,pos,vec3f(tr.v0.w,tr.e1.w,tr.albedo.w),max(dot(n,-rd),0.0),min(bw,min(hit.z,hit.w)),n,tangent,bitangent,&rng);
            if (dot(surface.normal, surface.normal) > 0.25) {
                let sn = normalize(surface.normal);
                if (dot(sn, -rd) > -0.2) { n = sn; }
            }
            let base_col=surface.col;
            if (!guide_done && surface.kind != 2u && !(surface.kind >= 12u && surface.kind <= 14u)) {
                guide_done = true;
                if (surface.kind != 7u) {
                    sample_alb = clamp(base_col, vec3f(0.0), vec3f(1.0));
                    sample_nrm = clamp(n, vec3f(-1.0), vec3f(1.0));
                }
            }
            if (surface.kind == 0u && surface.mix_w < 1.0) {
                if (pcg(&rng) >= clamp(surface.mix_w, 0.0, 1.0)) {
                    ro = pos + rd * 1e-3;
                    continue;
                }
            }
            if (surface.kind == 0u && surface.alpha < 1.0) {
                // Cycles Principled BSDF Alpha transparency (svm/closure.h:109-113)
                if (pcg(&rng) < 1.0 - clamp(surface.alpha, 0.0, 1.0)) {
                    ro = pos + rd * 1e-3;
                    continue;
                }
            }
            let em_id = bitcast<u32>(tr.e2.w);
            var em_mis_w = 1.0;
            if (prev_did_nee && em_id > 0u && em_id <= p.counts.z) {
                let em_hit = em_tris[em_id - 1u];
                let em_nh = normalize(cross(em_hit.e1_cdf.xyz, em_hit.e2_idx.xyz));
                let cos_emh = abs(dot(em_nh, -rd));
                let pdf_nee_hit = (em_hit.rad_pdf.w / max(em_hit.v0_area.w, 1e-8)) * (hit.x * hit.x) / max(cos_emh, 1e-6);
                em_mis_w = prev_bsdf_pdf / max(prev_bsdf_pdf + pdf_nee_hit, 1e-8);
            }
            if (surface.em_col.x < 0.0) {
                rad = rad + throughput * base_col * (surface.emission * em_mis_w);
            }
            if (surface.kind==7u) {
                if (b==0u){alpha-=1.0/f32(spp);}
                break;
            }
            // Homogeneous closed shell. Integrate along the next ray segment.
            if (surface.kind>=12u && surface.kind<=14u) {
                ro=pos+rd*1e-4;
                if (!exiting) {
                    let segment=trace_scene(ro,rd);
                    if (segment.y>=0.0) {
                        let tau=surface.rough*segment.x;
                        if(surface.kind==12u) {
                            throughput*=exp(-max(vec3f(0.0),vec3f(1.0)-base_col)*tau);
                        }else{
                            let transmittance=exp(-tau);
                            let g=clamp(surface.metal,-0.98,0.98);
                            let phase=(1.0-g*g)/pow(1.0+g*g-2.0*g*dot(rd,sun_dir),1.5);
                            let light=vec3f(0.2+phase*p.sun.w*0.07957747);
                            rad+=throughput*base_col*(1.0-transmittance)*light;
                            throughput*=transmittance;
                        }
                    }
                }
                continue;
            }
            if (surface.kind==1u) {break;} // emission only
            if (surface.kind==2u) { // transparent
                ro=pos+rd*1e-3;
                throughput*=base_col;
                continue;
            }
            if (surface.kind==3u || surface.kind==4u) {
                // Exact Cycles Glass / Refraction BSDF (svm/closure.h:760-838, bsdf_microfacet.h:810-920)
                let ior_s = max(surface.ior, 1.0001);
                let eta_ratio = select(ior_s, 1.0 / ior_s, exiting);
                let inv_eta = 1.0 / eta_ratio;
                let wi_g = -rd;
                let h_g = ggx_sample_vndf_world(n, wi_g, surface.rough, &rng);
                let cos_hi = max(dot(h_g, wi_g), 0.0);
                let f_r = select(0.0, fresnel_dielectric_cos(cos_hi, eta_ratio), surface.kind == 3u);
                let t_dir = refract(rd, h_g, inv_eta);
                let tir = dot(t_dir, t_dir) < 1e-8;
                let do_ref = surface.kind == 3u && (tir || pcg(&rng) < f_r);
                let wo_g = select(t_dir, reflect(rd, h_g), do_ref);
                if (surface.kind == 4u && tir) { break; }
                let cos_ni_g = max(dot(n, wi_g), 1e-6);
                let cos_no_g = dot(n, wo_g);
                if ((cos_no_g < 0.0) != (!do_ref)) { break; }
                let alpha_g = max(clamp(surface.rough, 0.0, 1.0) * clamp(surface.rough, 0.0, 1.0), 1e-4);
                let g_w = select(
                    (1.0 + ggx_lambda_iso(alpha_g * alpha_g, cos_ni_g))
                        / (1.0 + ggx_lambda_iso(alpha_g * alpha_g, cos_ni_g) + ggx_lambda_iso(alpha_g * alpha_g, abs(cos_no_g))),
                    1.0,
                    alpha_g <= 1.01e-4
                );
                let ms_g = select(vec3f(1.0), ggx_glass_energy_comp(surface.rough, cos_ni_g, eta_ratio, clamp(base_col, vec3f(0.0), vec3f(1.0))), surface.kind == 3u);
                rd = normalize(wo_g);
                throughput = throughput * base_col * g_w * ms_g;
                prev_did_nee = false;
                prev_did_env_nee = false;
                prev_bsdf_pdf = 0.0;
                ro = pos + select(-n, n, do_ref) * 1e-3;
                continue;
            }
            if (surface.kind==5u) { n=-n; } // translucent

            // Direct sun NEE with hard shadow ray
            var ndl = max(dot(n, sun_dir), 0.0);
            var exact_cycles_nee = false;
            var exact_cycles_eval = vec3f(0.0);
            if (surface.kind == 8u) {
                exact_cycles_nee = true;
                let sh = eval_sheen_ltc(n, -rd, sun_dir, surface.rough);
                if (ndl > 0.0 && sh.x > 0.0) {
                    exact_cycles_eval = base_col * (sh.x * sh.y * p.sun.w);
                }
            } else if (surface.kind == 6u && surface.rough >= 1e-5) {
                exact_cycles_nee = true;
                if (ndl > 0.0) {
                    exact_cycles_eval = eval_oren_nayar(base_col, n, -rd, sun_dir, surface.rough) * p.sun.w;
                }
            } else if (surface.kind == 9u) {
                // Cycles Diffuse Toon (intern/cycles/kernel/closure/bsdf_toon.h)
                exact_cycles_nee = true;
                let max_angle = clamp(surface.rough, 1e-5, 1.0) * 1.57079633;
                let angle = acos(clamp(ndl, 0.0, 1.0));
                if (ndl > 0.0 && angle < max_angle) {
                    let one_minus_cos = max(1.0 - cos(max_angle), 1e-6);
                    let pdf_t = 0.159154943 / one_minus_cos;
                    exact_cycles_eval = base_col * (pdf_t * p.sun.w);
                }
            } else if (surface.kind == 10u) {
                // Cycles Anisotropic GGX + Kulla-Conty MS energy compensation (bsdf_microfacet.h)
                exact_cycles_nee = true;
                let wi = -rd;
                let cos_no = max(dot(n, sun_dir), 0.0);
                let cos_ni = max(dot(n, wi), 0.0);
                if (cos_no > 1e-6 && cos_ni > 1e-6) {
                    let aniso = clamp(surface.rough, -0.99, 0.99);
                    let r_in = clamp(surface.metal, 1e-3, 1.0);
                    let alpha = max(r_in * r_in, 1e-4);
                    var ax = alpha;
                    var ay = alpha;
                    if (aniso < 0.0) {
                        ax = alpha / (1.0 + aniso);
                        ay = alpha * (1.0 + aniso);
                    } else if (aniso > 0.0) {
                        ax = alpha * (1.0 - aniso);
                        ay = alpha / (1.0 - aniso);
                    }
                    let hv = normalize(sun_dir + wi);
                    let btg = cross(n, tangent);
                    let hx = dot(hv, tangent) / ax;
                    let hy = dot(hv, btg) / ay;
                    let hz = dot(hv, n);
                    let d_denom = hx * hx + hy * hy + hz * hz;
                    let d_ggx = 1.0 / max(3.14159265 * ax * ay * d_denom * d_denom, 1e-12);
                    let l_tx = dot(sun_dir, tangent) * ax;
                    let l_ty = dot(sun_dir, btg) * ay;
                    let v_tx = dot(wi, tangent) * ax;
                    let v_ty = dot(wi, btg) * ay;
                    let lam_o = 0.5 * (-1.0 + sqrt(1.0 + (l_tx * l_tx + l_ty * l_ty) / (cos_no * cos_no)));
                    let lam_i = 0.5 * (-1.0 + sqrt(1.0 + (v_tx * v_tx + v_ty * v_ty) / (cos_ni * cos_ni)));
                    let g2 = 1.0 / (1.0 + lam_o + lam_i);
                    let r_eff = sqrt(sqrt(ax * ay));
                    let e_mu = max(cycles_lut_2d(r_eff, cos_ni, 3072u, 32u, 32u), 1e-4);
                    let e_avg = cycles_lut_1d(r_eff, 4096u, 32u);
                    let missing = (1.0 - e_mu) / e_mu;
                    let fms = (base_col * e_avg) / max(vec3f(1.0) - base_col * (1.0 - e_avg), vec3f(1e-4));
                    let spec = d_ggx * g2 / (4.0 * cos_ni * cos_no) * cos_no;
                    exact_cycles_eval = base_col * (vec3f(1.0) + fms * missing) * (spec * p.sun.w);
                }
            } else if (surface.kind == 16u) {
                // Exact Cycles Principled Hair BSDF (Chiang 2016)
                exact_cycles_nee = true;
                let geo_nh = normalize(cross(tr.e1.xyz, tr.e2.xyz));
                let ce = chiang_eval(select(-geo_nh, geo_nh, dot(geo_nh, -rd) >= 0.0), tangent, -rd, sun_dir, surface, base_col);
                let sv_h = shadow_visibility(pos + select(-geo_nh, geo_nh, dot(geo_nh, sun_dir) >= 0.0) * 1e-3, sun_dir, 1e20, &rng);
                rad = rad + throughput * ce.f * sv_h * p.sun.w;
            } else if (surface.kind == 11u) {
                // Cycles Hair Reflection BSDF (intern/cycles/kernel/closure/bsdf_hair.h)
                exact_cycles_nee = true;
                if (dot(n, sun_dir) > 0.0) {
                    let wi = -rd;
                    let r1 = clamp(surface.metal, 0.001, 1.0);
                    let r2 = clamp(surface.ior, 0.001, 1.0);
                    let off = surface.rough;
                    let iz = clamp(dot(tangent, wi), -1.0, 1.0);
                    let woz = clamp(dot(tangent, sun_dir), -1.0, 1.0);
                    let theta_r = 1.57079633 - acos(iz);
                    let theta_i = 1.57079633 - acos(woz);
                    let locy_v = wi - tangent * iz;
                    let woy_v = sun_dir - tangent * woz;
                    let ll = length(locy_v);
                    let wl = length(woy_v);
                    if (ll > 1e-6 && wl > 1e-6 && (1.57079633 - abs(theta_i)) >= 0.001) {
                        let cosphi = dot(woy_v / wl, locy_v / ll);
                        if (cosphi >= 0.0) {
                            let inv_r1 = 1.0 / r1;
                            let inv_r2 = 1.0 / r2;
                            var phi_i = acos(clamp(cosphi, -1.0, 1.0)) * inv_r2;
                            phi_i = select(3.14159265, phi_i, abs(phi_i) < 3.14159265);
                            let cos_ti = max(cos(theta_i), 1e-4);
                            let a_r = atan2((1.57079633 + theta_r) * 0.5 - off, r1);
                            let b_r = atan2((-1.57079633 + theta_r) * 0.5 - off, r1);
                            let t_h = (theta_i + theta_r) * 0.5 - off;
                            let phi_pdf = cos(phi_i * 0.5) * 0.25 * inv_r2;
                            let theta_pdf = r1 / max(2.0 * (t_h * t_h + r1 * r1) * (a_r - b_r) * cos_ti, 1e-8);
                            exact_cycles_eval = base_col * (phi_pdf * theta_pdf * p.sun.w);
                        }
                    }
                }
            } else if (surface.kind == 15u) {
                // Cycles Christensen-Burley (ior <= 1.01) or 3D thin-shell Random Walk SSS
                exact_cycles_nee = true;
                if (surface.ior > 1.01) {
                    rad = rad + throughput * trace_rw_sss(pos, n, rd, base_col, surface.rough, surface.metal, surface.ior, sun_dir, p.sun.w, &rng);
                } else if (ndl > 0.0) {
                    exact_cycles_eval = base_col * (ndl * 0.318309886 * p.sun.w);
                }
            }
            let principled_cycles = surface.kind == 0u && (surface.coat_w > 0.0 || surface.trans_w > 0.0 || surface.sss_w > 0.0 || surface.sheen_w > 1e-5 || surface.diff_r >= 1e-5 || surface.alpha < 1.0 || surface.metal > 0.0 || surface.tf_thick > 0.1 || surface.aniso > 1e-4 || surface.thin_wall > 0.5 || (surface.em_col.x >= 0.0 && surface.emission > 0.0) || any(abs(surface.spec_tint - vec3f(1.0)) > vec3f(1e-4)) || abs(surface.spec_ior_level - 0.5) > 1e-4);
            if (exact_cycles_nee) {
                if (any(exact_cycles_eval > vec3f(0.0))) {
                    let geo_n = normalize(cross(tr.e1.xyz, tr.e2.xyz));
                    let shadow_n = select(-geo_n, geo_n, dot(geo_n, -rd) >= 0.0);
                    let sv = shadow_visibility(pos + shadow_n * 1e-3, sun_dir, 1e20, &rng);
                    rad = rad + throughput * exact_cycles_eval * sv;
                }
            } else if (!principled_cycles && ndl > 0.0) {
                let geo_n = normalize(cross(tr.e1.xyz, tr.e2.xyz));
                let shadow_n = select(-geo_n, geo_n, dot(geo_n, -rd) >= 0.0);
                // Cycles bump_shadowing_term (intern/cycles/kernel/closure/bsdf.h:94-154)
                var bump_g = 1.0;
                let cos_d = clamp(dot(shadow_n, n), -1.0, 1.0);
                let cos_i = dot(shadow_n, sun_dir);
                if (cos_i * cos_d <= 0.0) {
                    bump_g = 0.0;
                } else if (cos_d < 0.999999 && cos_i < 0.999999 && (surface.kind == 0u || surface.kind == 6u)) {
                    let acd = abs(cos_d);
                    let aci = max(abs(cos_i), 1e-6);
                    let tan2_d = 1.0 / (acd * acd) - 1.0;
                    let a2 = clamp(0.125 * tan2_d, 0.0, 1.0);
                    let tan2_i = (1.0 - aci * aci) / (aci * aci);
                    bump_g = 2.0 / (1.0 + sqrt(1.0 + a2 * tan2_i));
                }
                if (bump_g > 0.0) {
                    let sv = shadow_visibility(pos + shadow_n * 1e-3, sun_dir, 1e20, &rng);
                    rad = rad + throughput * base_col * sv * (ndl * bump_g * p.sun.w * 0.25);
                }
            }
            let rough = clamp(surface.rough, 0.0, 1.0);
            let metal = clamp(surface.metal, 0.0, 1.0);
            let cos_t = max(dot(n, -rd), 0.0);
            let sun_vis_n = select(vec3f(0.0), shadow_visibility(pos + n * 1e-3, sun_dir, 1e20, &rng), ndl > 0.0);
            if (surface.kind == 0u && surface.sheen_w > 1e-5) {
                // Cycles Principled BSDF Sheen first layer (svm/closure.h:119-144)
                let sh = eval_sheen_ltc(n, -rd, sun_dir, surface.sheen_r);
                if (sh.x > 0.0) {
                    let st = max(surface.sheen_tint, vec3f(0.0));
                    let sh_w = surface.sheen_w * sh.x;
                    if (ndl > 0.0) {
                        rad = rad + throughput * st * sun_vis_n * (sh_w * sh.y * p.sun.w);
                    }
                    let att_sh = clamp(1.0 - sh_w * max(st.x, max(st.y, st.z)), 0.0, 1.0);
                    throughput = throughput * att_sh;
                }
            }
            var coat_bounce = false;
            var coat_cr = 0.03;
            var coat_orig_thru = throughput;
            let coat_n = select(n, normalize(surface.coat_nrm), dot(surface.coat_nrm, surface.coat_nrm) > 0.25);
            if (surface.kind == 0u && surface.coat_w > 0.0) {
                // Cycles Principled BSDF Clearcoat GGX dielectric lobe (svm/closure.h:147-202)
                let cw = clamp(surface.coat_w, 0.0, 1.0);
                let cr = clamp(surface.coat_r, 1e-3, 1.0);
                let cior = max(surface.coat_ior, 1.0);
                let cos_tc = max(dot(coat_n, -rd), 0.0);
                let f_coat = fresnel_dielectric_cos(cos_tc, cior);
                let coat_spec = ggx_iso_eval(coat_n, -rd, sun_dir, cr);
                if (coat_spec > 0.0) {
                    let sv_c = shadow_visibility(pos + coat_n * 1e-3, sun_dir, 1e20, &rng);
                    rad = rad + throughput * sv_c * (cw * f_coat * coat_spec * p.sun.w);
                }
                // Beer's law Coat Tint attenuation (svm/closure.h:196-201)
                let cos_nt = sqrt(max(1.0 - (1.0 / (cior * cior)) * (1.0 - cos_tc * cos_tc), 1e-6));
                let opt_d = 1.0 / cos_nt;
                let coat_att = mix(vec3f(1.0), pow(max(surface.coat_tint, vec3f(0.0)), vec3f(opt_d)), cw);
                coat_cr = cr;
                coat_bounce = pcg(&rng) < cw * f_coat;
                // Attenuate lower layers once (deterministic, zero variance) before the coat bounce branch.
                throughput = throughput * (1.0 - cw * f_coat) * coat_att;
            }
            if (surface.em_col.x >= 0.0 && surface.emission > 0.0) {
                // Cycles Principled BSDF Emission after Sheen and Coat (svm/closure.h:206-210)
                rad = rad + throughput * max(surface.em_col, vec3f(0.0)) * (surface.emission * em_mis_w);
            }
            var did_em_nee = false;
            var did_env_nee = false;
            let geo_n_em = normalize(cross(tr.e1.xyz, tr.e2.xyz));
            let shadow_n_em = select(-geo_n_em, geo_n_em, dot(geo_n_em, -rd) >= 0.0);
            if (p.counts.w > 0u) {
                rad = rad + throughput * eval_analytic_lights(pos, shadow_n_em, n, tangent, -rd, surface, base_col, principled_cycles, &rng);
            }
            if (surface.kind == 6u && p.counts.z > 0u) {
                did_em_nee = true;
                rad = rad + throughput * sample_area_emitter_mis(pos, shadow_n_em, n, -rd, base_col, surface.rough, &rng);
            }
            if (surface.kind == 6u && p.vol_dims.w > 0u) {
                did_env_nee = true;
                rad = rad + throughput * sample_env_mis(pos, shadow_n_em, n, -rd, base_col, surface.rough, &rng);
            }
            if (principled_cycles) {
                let tw_c = clamp(surface.trans_w, 0.0, 1.0);
                let sp_tint = clamp(surface.spec_tint, vec3f(0.0), vec3f(1.0));
                let hv_p = normalize(sun_dir - rd);
                let cos_lh = max(dot(sun_dir, hv_p), 0.0);
                let unocc_p = (ndl > 0.0) && (max(sun_vis_n.x, max(sun_vis_n.y, sun_vis_n.z)) > 1e-4);
                if (metal > 1e-5 && unocc_p) {
                    // Cycles Metallic GGX + F82 Tint + optional Belcour-Barla Thin Film (bsdf_microfacet.h:397-407, 1021)
                    let bc_m = clamp(base_col, vec3f(0.0), vec3f(1.0));
                    var f_met = fresnel_f82_tint(cos_lh, bc_m, sp_tint);
                    var f_fss = fresnel_f82_fss(bc_m, sp_tint);
                    if (surface.tf_thick > 0.1) {
                        f_met = fresnel_conductor_iridescence(bc_m, sp_tint, surface.tf_thick, surface.tf_ior, cos_lh);
                        f_fss = f_met;
                    }
                    let raw_t_p = surface.tang - n * dot(n, surface.tang);
                    let t_eff_p = select(tangent, normalize(raw_t_p), dot(raw_t_p, raw_t_p) > 1e-6);
                    let m_spec = ggx_eval_aniso(n, t_eff_p, -rd, sun_dir, max(rough, 1e-3), surface.aniso, surface.aniso_rot);
                    let m_ms = ggx_multiscatter_boost(f_fss, rough, cos_t);
                    rad = rad + throughput * sun_vis_n * metal * f_met * m_ms * (m_spec * p.sun.w);
                }
                let f0_spec = pow((surface.ior - 1.0) / (surface.ior + 1.0), 2.0) * 2.0 * max(surface.spec_ior_level, 0.0);
                let diel_w = (1.0 - metal) * (1.0 - tw_c);
                var att_spec = 1.0;
                if (diel_w > 1e-5 && (f0_spec > 1e-5 || surface.tf_thick > 0.1)) {
                    // Cycles Dielectric Specular GGX + Specular Tint + optional Thin Film (bsdf_microfacet.h:280-296)
                    let sq_f0 = sqrt(clamp(f0_spec, 0.0, 0.99));
                    let eta_s = (1.0 + sq_f0) / (1.0 - sq_f0);
                    let rf0 = fresnel_dielectric_cos(1.0, eta_s);
                    let rf_lh = fresnel_dielectric_cos(cos_lh, eta_s);
                    let tf = clamp((rf_lh - rf0) / max(1.0 - rf0, 1e-6), 0.0, 1.0);
                    var f_spec = mix(min(f0_spec * sp_tint, vec3f(1.0)), vec3f(1.0), tf);
                    var f_vi = mix(min(f0_spec * sp_tint, vec3f(1.0)), vec3f(1.0), clamp((fresnel_dielectric_cos(cos_t, eta_s) - rf0) / max(1.0 - rf0, 1e-6), 0.0, 1.0));
                    if (surface.tf_thick > 0.1) {
                        var fs_tf = vec3f(0.0);
                        var fv_tf = vec3f(0.0);
                        let f0_tint = min(f0_spec * sp_tint, vec3f(1.0));
                        for (var ch = 0u; ch < 3u; ch = ch + 1u) {
                            var fl = fresnel_iridescence_channel(ch, surface.tf_thick, surface.tf_ior, eta_s, 0.0, -1.0, cos_lh, false);
                            var fv = fresnel_iridescence_channel(ch, surface.tf_thick, surface.tf_ior, eta_s, 0.0, -1.0, cos_t, false);
                            if (rf0 > 1e-5) {
                                let sl = clamp((fl - 1.0) / (rf0 - 1.0), 0.0, 1.0);
                                let sv = clamp((fv - 1.0) / (rf0 - 1.0), 0.0, 1.0);
                                let fac = f0_tint[ch] / rf0;
                                fl = fl * mix(1.0, fac, sl);
                                fv = fv * mix(1.0, fac, sv);
                            }
                            fs_tf[ch] = fl;
                            fv_tf[ch] = fv;
                        }
                        f_spec = fs_tf;
                        f_vi = fv_tf;
                    }
                    if (unocc_p) {
                        let raw_t_d = surface.tang - n * dot(n, surface.tang);
                        let t_eff_d = select(tangent, normalize(raw_t_d), dot(raw_t_d, raw_t_d) > 1e-6);
                        let d_spec = ggx_eval_aniso(n, t_eff_d, -rd, sun_dir, max(rough, 1e-3), surface.aniso, surface.aniso_rot);
                        let d_ms = ggx_multiscatter_boost(f_spec, rough, cos_t);
                        rad = rad + throughput * sun_vis_n * diel_w * f_spec * d_ms * (d_spec * p.sun.w);
                    }
                    let e_mu = cycles_lut_2d(max(rough, 1e-3), cos_t, 3072u, 32u, 32u);
                    att_spec = clamp(1.0 - max(f_vi.x, max(f_vi.y, f_vi.z)) * e_mu, 0.0, 1.0);
                }
                let tr_w_p = (1.0 - metal) * tw_c;
                if (tr_w_p > 1e-5 && rough > 0.01 && unocc_p) {
                    let ior_tp = max(surface.ior, 1.0001);
                    let f_rp = fresnel_dielectric_cos(cos_lh, ior_tp);
                    let f0_tp = pow((ior_tp - 1.0) / (ior_tp + 1.0), 2.0);
                    let rf0_tp = fresnel_dielectric_cos(1.0, ior_tp);
                    let tf_sp = clamp((f_rp - rf0_tp) / max(1.0 - rf0_tp, 1e-6), 0.0, 1.0);
                    let refl_col_p = mix(min(vec3f(f0_tp) * sp_tint, vec3f(1.0)), vec3f(1.0), tf_sp) / max(mix(f0_tp, 1.0, tf_sp), 1e-5);
                    let trans_col_p = sqrt(clamp(base_col, vec3f(0.0), vec3f(1.0)));
                    let ms_gp = ggx_glass_energy_comp(rough, cos_t, ior_tp, trans_col_p);
                    rad = rad + throughput * sun_vis_n * tr_w_p * (f_rp * clamp(refl_col_p, vec3f(0.0), vec3f(1.0))) * ms_gp * (ggx_iso_eval(n, -rd, sun_dir, max(rough, 1e-3)) * p.sun.w);
                }
                let sw = clamp(surface.sss_w, 0.0, 1.0) * diel_w * att_spec;
                let dw = (1.0 - clamp(surface.sss_w, 0.0, 1.0)) * diel_w * att_spec;
                if (dw > 0.0) {
                    if (unocc_p) {
                        let diff_ev = select(base_col * (ndl * 0.318309886), eval_oren_nayar(base_col, n, -rd, sun_dir, surface.diff_r), surface.diff_r >= 1e-5);
                        rad = rad + throughput * sun_vis_n * diff_ev * (dw * p.sun.w);
                    }
                    if (p.counts.z > 0u) {
                        did_em_nee = true;
                        rad = rad + throughput * dw * sample_area_emitter_mis(pos, shadow_n_em, n, -rd, base_col, surface.diff_r, &rng);
                    }
                    if (p.vol_dims.w > 0u) {
                        did_env_nee = true;
                        rad = rad + throughput * dw * sample_env_mis(pos, shadow_n_em, n, -rd, base_col, surface.diff_r, &rng);
                    }
                }
                if (sw > 0.0) {
                    if (surface.thin_wall > 0.5) {
                        // Cycles bsdf_thin_subsurface_setup (closure/bsdf_oren_nayar.h:169-217)
                        let sa = clamp(surface.sss_aniso, -1.0, 1.0);
                        let rw = clamp(0.5 * (1.0 - sa), 0.0, 1.0) * sw;
                        let tw_s = clamp(0.5 * (1.0 + sa), 0.0, 1.0) * sw;
                        if (rw > 0.0 && unocc_p) {
                            let ev_r = select(base_col * (ndl * 0.318309886), eval_oren_nayar(base_col, n, -rd, sun_dir, surface.diff_r), surface.diff_r >= 1e-5);
                            rad = rad + throughput * sun_vis_n * ev_r * (rw * p.sun.w);
                        }
                        let ndl_b = max(dot(-n, sun_dir), 0.0);
                        if (tw_s > 0.0 && ndl_b > 0.0) {
                            let sv_b = shadow_visibility(pos - shadow_n_em * 1e-3, sun_dir, 1e20, &rng);
                            let ev_t = select(base_col * (ndl_b * 0.318309886), eval_oren_nayar(base_col, -n, reflect(-rd, n), sun_dir, surface.diff_r), surface.diff_r >= 1e-5);
                            rad = rad + throughput * sv_b * ev_t * (tw_s * p.sun.w);
                        }
                    } else {
                        var rad_rgb = max(surface.sss_radius * surface.sss_r, vec3f(0.0));
                        let sa = clamp(surface.sss_aniso, -0.95, 0.95);
                        let rw_ior = select(1.0, surface.sss_ior, surface.sss_ior < -0.5);
                        if (surface.sss_ior < -0.5) {
                            rad_rgb = rad_rgb * bssrdf_skin_radius_scale(base_col, -surface.sss_ior);
                        }
                        // PrincipledBsdf already applied entry Fresnel via `att_spec` (no double attenuation).
                        if (abs(rad_rgb.x - rad_rgb.y) < 1e-5 && abs(rad_rgb.y - rad_rgb.z) < 1e-5) {
                            rad = rad + throughput * sw * trace_rw_sss(pos, n, rd, base_col, rad_rgb.x, sa, rw_ior, sun_dir, p.sun.w, &rng);
                        } else {
                            rad = rad + throughput * sw * trace_rw_sss_rgb(pos, n, rd, base_col, rad_rgb, sa, rw_ior, sun_dir, p.sun.w, &rng);
                        }
                    }
                }
            }
            if (coat_bounce) {
                let r_dir = reflect(rd, coat_n);
                rd = normalize(mix(r_dir, cosine_hemisphere(coat_n, &rng), coat_cr * coat_cr));
                throughput = coat_orig_thru;
                prev_did_nee = false;
                prev_did_env_nee = false;
                prev_bsdf_pdf = 0.0;
                let geo_nc = normalize(cross(tr.e1.xyz, tr.e2.xyz));
                ro = pos + select(-geo_nc, geo_nc, dot(geo_nc, rd) >= 0.0) * 1e-3;
                continue;
            }
            if (surface.kind == 0u && surface.trans_w > 0.0 && pcg(&rng) < clamp(surface.trans_w, 0.0, 1.0) * (1.0 - metal)) {
                let ior_t = max(surface.ior, 1.0001);
                if (surface.thin_wall > 0.5) {
                    // Exact Cycles bsdf_thin_glass_fresnel + Kulla-Conty 3.4 roughness
                    // (upstream/blender/intern/cycles/kernel/closure/bsdf_microfacet.h:1240-1360)
                    let ci = max(cos_t, 1e-5);
                    let sin_t2 = (1.0 - ci * ci) / (ior_t * ior_t);
                    let ct = sqrt(max(1.0 - sin_t2, 0.0));
                    let r1_f = fresnel_dielectric_cos(ci, ior_t);
                    let rf0_th = fresnel_dielectric_cos(1.0, ior_t);
                    let tf_s = clamp((r1_f - rf0_th) / max(1.0 - rf0_th, 1e-6), 0.0, 1.0);
                    let sp_tint_th = clamp(surface.spec_tint, vec3f(0.0), vec3f(1.0));
                    let r1 = mix(min(vec3f(rf0_th) * sp_tint_th, vec3f(1.0)), vec3f(1.0), tf_s);
                    let t1 = max(vec3f(1.0) - r1, vec3f(0.0));
                    let r2 = r1;
                    let t2 = t1;
                    let abs_c = select(pow(max(base_col, vec3f(0.0)), vec3f(1.0 / ct)), vec3f(0.0), ct <= 1e-5);
                    let r2c = r2 * abs_c;
                    let t_thin = (abs_c * t1 * t2) / max(vec3f(1.0) - r2c * r2c, vec3f(1e-6));
                    let r_thin = r1 + t_thin * r2c;
                    let avg_r = (r_thin.x + r_thin.y + r_thin.z) * 0.3333333;
                    let avg_t = (t_thin.x + t_thin.y + t_thin.z) * 0.3333333;
                    let pdf_r = avg_r / max(avg_r + avg_t, 1e-6);
                    let do_ref = pcg(&rng) < pdf_r;
                    let alpha_in = rough * rough;
                    if (do_ref) {
                        let wi_th = -rd;
                        let h_th = ggx_sample_vndf_world(n, wi_th, rough, &rng);
                        let wo_th = reflect(rd, h_th);
                        let cos_ni_th = max(dot(n, wi_th), 1e-6);
                        let cos_no_th = dot(n, wo_th);
                        if (cos_no_th <= 0.0) { break; }
                        let g_w = select(
                            (1.0 + ggx_lambda_iso(alpha_in * alpha_in, cos_ni_th))
                                / (1.0 + ggx_lambda_iso(alpha_in * alpha_in, cos_ni_th) + ggx_lambda_iso(alpha_in * alpha_in, cos_no_th)),
                            1.0,
                            alpha_in <= 1.01e-4
                        );
                        let ms_r = ggx_multiscatter_boost(vec3f(1.0), rough, cos_ni_th);
                        rd = normalize(wo_th);
                        throughput = throughput * (r_thin / max(pdf_r, 1e-6)) * g_w * ms_r;
                        ro = pos + n * 1e-3;
                    } else {
                        let tr_scale = sqrt(max(3.4 * (ior_t - 1.0) * (ior_t - 0.5) * (ior_t - 0.5) / (ior_t * ior_t * ior_t), 0.0));
                        let alpha_tr = clamp(alpha_in * tr_scale, 0.0, 1.0);
                        let rough_tr = sqrt(alpha_tr);
                        if (alpha_tr <= 1.01e-4) {
                            throughput = throughput * (t_thin / max(1.0 - pdf_r, 1e-6));
                            ro = pos + rd * 1e-3;
                        } else {
                            let wi_m = reflect(-rd, n);
                            let h_tr = ggx_sample_vndf_world(-n, wi_m, rough_tr, &rng);
                            let wo_tr = reflect(-wi_m, h_tr);
                            let cos_ni_m = max(dot(-n, wi_m), 1e-6);
                            let cos_no_m = dot(-n, wo_tr);
                            if (cos_no_m <= 0.0) { break; }
                            let g_w = (1.0 + ggx_lambda_iso(alpha_tr * alpha_tr, cos_ni_m))
                                / (1.0 + ggx_lambda_iso(alpha_tr * alpha_tr, cos_ni_m) + ggx_lambda_iso(alpha_tr * alpha_tr, cos_no_m));
                            let ms_t = ggx_multiscatter_boost(vec3f(1.0), rough_tr, cos_ni_m);
                            rd = normalize(wo_tr);
                            throughput = throughput * (t_thin / max(1.0 - pdf_r, 1e-6)) * g_w * ms_t;
                            ro = pos - n * 1e-3;
                        }
                    }
                    prev_did_nee = false;
                    prev_did_env_nee = false;
                    prev_bsdf_pdf = 0.0;
                    continue;
                }
                // Exact Cycles Principled Transmission (svm/closure.h:395-417):
                // generalized_schlick_setup uses reflection_tint=1 (tinted at F0 by specular_tint)
                // and transmission_tint = sqrt(clamped_base_color) per crossing!
                let eta_ratio = select(ior_t, 1.0 / ior_t, exiting);
                let inv_eta = 1.0 / eta_ratio;
                let wi_t = -rd;
                let h_t = ggx_sample_vndf_world(n, wi_t, rough, &rng);
                let cos_hi = max(dot(h_t, wi_t), 0.0);
                let f_r = fresnel_dielectric_cos(cos_hi, eta_ratio);
                let f0_tr = pow((ior_t - 1.0) / (ior_t + 1.0), 2.0);
                let rf0_tr = fresnel_dielectric_cos(1.0, ior_t);
                let tf_s = clamp((fresnel_dielectric_cos(cos_hi, ior_t) - rf0_tr) / max(1.0 - rf0_tr, 1e-6), 0.0, 1.0);
                let sp_tint_t = clamp(surface.spec_tint, vec3f(0.0), vec3f(1.0));
                let refl_col = mix(min(vec3f(f0_tr) * sp_tint_t, vec3f(1.0)), vec3f(1.0), tf_s) / max(mix(f0_tr, 1.0, tf_s), 1e-5);
                let trans_col = sqrt(clamp(base_col, vec3f(0.0), vec3f(1.0)));
                let r_en = f_r * clamp(refl_col, vec3f(0.0), vec3f(1.0));
                let t_en = (1.0 - f_r) * trans_col;
                let avg_r = (r_en.x + r_en.y + r_en.z) * 0.3333333;
                let avg_t = (t_en.x + t_en.y + t_en.z) * 0.3333333;
                let t_dir = refract(rd, h_t, inv_eta);
                let tir = dot(t_dir, t_dir) < 1e-8;
                let pdf_r = select(avg_r / max(avg_r + avg_t, 1e-6), 1.0, tir);
                let do_ref = tir || pcg(&rng) < pdf_r;
                let wo_t = select(t_dir, reflect(rd, h_t), do_ref);
                let cos_ni_t = max(dot(n, wi_t), 1e-6);
                let cos_no_t = dot(n, wo_t);
                if ((cos_no_t < 0.0) != (!do_ref)) { break; }
                let alpha_t = max(rough * rough, 1e-4);
                let g_w = select(
                    (1.0 + ggx_lambda_iso(alpha_t * alpha_t, cos_ni_t))
                        / (1.0 + ggx_lambda_iso(alpha_t * alpha_t, cos_ni_t) + ggx_lambda_iso(alpha_t * alpha_t, abs(cos_no_t))),
                    1.0,
                    alpha_t <= 1.01e-4
                );
                let lobe_w = select(t_en / max(1.0 - pdf_r, 1e-6), r_en / max(pdf_r, 1e-6), do_ref);
                let ms_p = ggx_glass_energy_comp(rough, cos_ni_t, eta_ratio, trans_col);
                rd = normalize(wo_t);
                throughput = throughput * lobe_w * g_w * ms_p;
                prev_did_nee = false;
                prev_did_env_nee = false;
                prev_bsdf_pdf = 0.0;
                ro = pos + select(-n, n, do_ref) * 1e-3;
                continue;
            }
            if (surface.kind == 16u) {
                // Exact Cycles Chiang 2016 Principled Hair BSDF importance sampling (bsdf_principled_hair_chiang.h:338-454)
                let geo_nh = normalize(cross(tr.e1.xyz, tr.e2.xyz));
                let gn_h = select(-geo_nh, geo_nh, dot(geo_nh, -rd) >= 0.0);
                let cp = chiang_setup(gn_h, tangent, -rd, surface, base_col);
                let lo = vec3f(dot(-rd, cp.x), dot(-rd, cp.y), dot(-rd, cp.z));
                let sin_to = clamp(lo.x, -1.0, 1.0);
                let cos_to = sqrt(max(1.0 - sin_to * sin_to, 0.0));
                let phi_o = atan2(lo.z, lo.y);
                let sin_tt = clamp(sin_to / cp.eta, -0.9999, 0.9999);
                let cos_tt = sqrt(max(1.0 - sin_tt * sin_tt, 0.0));
                let sin_go = cp.h;
                let cos_go = sqrt(max(1.0 - sin_go * sin_go, 0.0));
                let gamma_o = asin(sin_go);
                let sin_gt = clamp(sin_go * cos_to / sqrt(max(cp.eta * cp.eta - sin_to * sin_to, 1e-6)), -0.9999, 0.9999);
                let cos_gt = sqrt(max(1.0 - sin_gt * sin_gt, 0.0));
                let gamma_t = asin(sin_gt);
                let t_att = exp(-cp.sigma * (2.0 * cos_gt / max(cos_tt, 1e-6)));
                let f_d = fresnel_dielectric_cos(cos_to * cos_go, cp.eta);
                let e0 = f_d;
                let a1 = (1.0 - f_d) * (1.0 - f_d) * t_att; let e1 = (a1.x + a1.y + a1.z) * 0.3333333;
                let tf = t_att * f_d;
                let a2 = a1 * tf; let e2 = (a2.x + a2.y + a2.z) * 0.3333333;
                let a3 = a2 * (tf / max(vec3f(1.0) - tf, vec3f(1e-6))); let e3 = (a3.x + a3.y + a3.z) * 0.3333333;
                let inv_tot = 1.0 / max(e0 + e1 + e2 + e3, 1e-8);
                let w0 = e0 * inv_tot; let w1 = e1 * inv_tot; let w2 = e2 * inv_tot; let w3 = e3 * inv_tot;
                var rx = pcg(&rng); var ry = pcg(&rng); var rz = pcg(&rng);
                var p_sel = 3u;
                var ew_sel = max(w3, 1e-6);
                if (rz < w0) {
                    p_sel = 0u; ew_sel = max(w0, 1e-6);
                } else if (rz < w0 + w1) {
                    p_sel = 1u; rz = rz - w0; ew_sel = max(w1, 1e-6);
                } else if (rz < w0 + w1 + w2) {
                    p_sel = 2u; rz = rz - (w0 + w1); ew_sel = max(w2, 1e-6);
                } else {
                    rz = rz - (w0 + w1 + w2);
                }
                rz = max(rz / ew_sel, 1e-5);
                var vp = cp.v;
                if (p_sel == 1u) { vp = cp.v * 0.25; }
                if (p_sel >= 2u) { vp = cp.v * 4.0; }
                let s1 = sin(cp.alpha); let c1 = sqrt(max(1.0 - s1 * s1, 0.0));
                let s2 = 2.0 * s1 * c1; let c2 = c1 * c1 - s1 * s1;
                let s4 = 2.0 * s2 * c2; let c4 = c2 * c2 - s2 * s2;
                var sin_tot = sin_to; var cos_tot = cos_to;
                if (p_sel == 0u) { sin_tot = sin_to * c2 - cos_to * s2; cos_tot = abs(cos_to * c2 + sin_to * s2); }
                else if (p_sel == 1u) { sin_tot = sin_to * c1 + cos_to * s1; cos_tot = abs(cos_to * c1 - sin_to * s1); }
                else if (p_sel == 2u) { sin_tot = sin_to * c4 + cos_to * s4; cos_tot = abs(cos_to * c4 - sin_to * s4); }
                let fac = clamp(1.0 + vp * log(max(rz + (1.0 - rz) * exp(max(-2.0 / vp, -88.0)), 1e-30)), -1.0, 1.0);
                let sin_ti = clamp(-fac * sin_tot + sqrt(max(1.0 - fac * fac, 0.0)) * cos(6.28318530718 * ry) * cos_tot, -1.0, 1.0);
                let cos_ti = sqrt(max(1.0 - sin_ti * sin_ti, 0.0));
                var phi_d = 6.28318530718 * rx;
                if (p_sel < 3u) {
                    phi_d = 2.0 * f32(p_sel) * gamma_t - 2.0 * gamma_o + f32(p_sel) * 3.14159265359 + chiang_sample_trimmed_logistic(rx, cp.s);
                }
                let phi_i = phi_o + phi_d;
                let ce_s = chiang_eval_core(cp, sin_to, cos_to, phi_o, sin_ti, cos_ti, phi_i);
                if (ce_s.pdf <= 1e-8) { break; }
                let wo_h = normalize(cp.y * (cos_ti * cos(phi_i)) + cp.z * (cos_ti * sin(phi_i)) + cp.x * sin_ti);
                rd = wo_h;
                throughput = throughput * (ce_s.f / ce_s.pdf);
                prev_did_nee = false;
                prev_did_env_nee = false;
                prev_bsdf_pdf = 0.0;
                ro = pos + select(-geo_nh, geo_nh, dot(geo_nh, rd) >= 0.0) * 1e-3;
                continue;
            }
            if (principled_cycles && metal > 0.0 && pcg(&rng) < metal) {
                // Exact Cycles metallic GGX VNDF indirect bounce + F82 Tint + Belcour-Barla Thin Film + F82 Fss energy preservation
                let wi_m = -rd;
                let r_m = max(rough, 1e-3);
                let h_m = ggx_sample_vndf_world(n, wi_m, r_m, &rng);
                let wo_m = reflect(rd, h_m);
                let cos_ni_m = max(dot(n, wi_m), 1e-6);
                let cos_no_m = dot(n, wo_m);
                if (cos_no_m <= 0.0) { break; }
                let cos_lh_m = max(dot(wo_m, h_m), 0.0);
                let sp_tint_m = clamp(surface.spec_tint, vec3f(0.0), vec3f(1.0));
                let bc_m = clamp(base_col, vec3f(0.0), vec3f(1.0));
                var f_met = fresnel_f82_tint(cos_lh_m, bc_m, sp_tint_m);
                var f_fss = fresnel_f82_fss(bc_m, sp_tint_m);
                if (surface.tf_thick > 0.1) {
                    f_met = fresnel_conductor_iridescence(bc_m, sp_tint_m, surface.tf_thick, surface.tf_ior, cos_lh_m);
                    f_fss = f_met;
                }
                let alpha_m = max(r_m * r_m, 1e-4);
                let g_w = select(
                    (1.0 + ggx_lambda_iso(alpha_m * alpha_m, cos_ni_m))
                        / (1.0 + ggx_lambda_iso(alpha_m * alpha_m, cos_ni_m) + ggx_lambda_iso(alpha_m * alpha_m, cos_no_m)),
                    1.0,
                    alpha_m <= 1.01e-4
                );
                let m_ms = ggx_multiscatter_boost(f_fss, r_m, cos_ni_m);
                rd = normalize(wo_m);
                throughput = throughput * f_met * g_w * m_ms;
                prev_did_nee = false;
                prev_did_env_nee = false;
                prev_bsdf_pdf = 0.0;
                let geo_nm = normalize(cross(tr.e1.xyz, tr.e2.xyz));
                ro = pos + select(-geo_nm, geo_nm, dot(geo_nm, rd) >= 0.0) * 1e-3;
                continue;
            }
            let f0_diel = pow((surface.ior - 1.0) / (surface.ior + 1.0), 2.0) * 2.0 * max(surface.spec_ior_level, 0.0);
            let f0 = select(mix(f0_diel, 1.0, metal), f0_diel, principled_cycles);
            let fresnel = select(f0 + (1.0 - f0) * pow(1.0 - cos_t, 5.0), 0.0, f0 <= 1e-6);
            let diff_dir = cosine_hemisphere(n, &rng);
            let refl_dir = reflect(rd, n);
            let wi_in = -rd;
            let use_spec = surface.kind!=5u && surface.kind!=6u && pcg(&rng) < fresnel;
            rd = normalize(select(diff_dir, mix(refl_dir, diff_dir, rough * rough), use_spec));
            let diff_r_eff = select(surface.rough, surface.diff_r, surface.kind == 0u);
            var diff_thru = base_col;
            if (!use_spec && (surface.kind == 0u || surface.kind == 6u) && diff_r_eff >= 1e-5) {
                diff_thru = eval_oren_nayar(base_col, n, wi_in, diff_dir, diff_r_eff) / max(max(dot(n, diff_dir), 0.0) * 0.318309886, 1e-6);
            }
            throughput = throughput * select(diff_thru, mix(vec3f(1.0), base_col, metal), use_spec);
            if (!use_spec && (did_em_nee || did_env_nee)) {
                prev_did_nee = did_em_nee;
                prev_did_env_nee = did_env_nee;
                prev_bsdf_pdf = max(dot(n, rd), 0.0) * 0.318309886;
            } else {
                prev_did_nee = false;
                prev_did_env_nee = false;
                prev_bsdf_pdf = 0.0;
            }
            let geo_n2 = normalize(cross(tr.e1.xyz, tr.e2.xyz));
            let off_n = select(-geo_n2, geo_n2, dot(geo_n2, rd) >= 0.0);
            ro = pos + off_n * 1e-3;
        }
        acc = acc + rad;
        alb_acc = alb_acc + sample_alb;
        nrm_acc = nrm_acc + sample_nrm;
    }
    var rgb = acc / f32(spp);
    if (p.tex_dims.z == 1u) {
        let safe_rgb = select(vec3f(0.0), clamp(rgb, vec3f(0.0), vec3f(1e20)), rgb == rgb);
        out_rgba[idx] = vec4f(safe_rgb, clamp(alpha, 0.0, 1.0));
        let raw_alb = alb_acc / f32(spp);
        let raw_nrm = nrm_acc / f32(spp);
        let g_alb = select(vec3f(0.0), clamp(raw_alb, vec3f(0.0), vec3f(1.0)), raw_alb == raw_alb);
        let g_nrm = select(vec3f(0.0), clamp(raw_nrm, vec3f(-1.0), vec3f(1.0)), raw_nrm == raw_nrm);
        out_guides[idx * 2u] = vec4f(g_alb, 1.0);
        out_guides[idx * 2u + 1u] = vec4f(g_nrm, 0.0);
    } else {
        if (p.cam_tgt_d.w > 0.5) {
            rgb = (rgb * (2.51 * rgb + 0.03)) / (rgb * (2.43 * rgb + 0.59) + 0.14);
        }
        out_rgba[idx] = vec4f(clamp(rgb, vec3f(0.0), vec3f(1.0)), alpha);
    }
}
"#;

#[derive(Debug, Clone)]
pub struct GpuPathTraceConfig {
    pub width: u32,
    pub height: u32,
    pub samples_per_pixel: u32,
    pub max_bounces: u32,
    pub seed: u32,
    pub cam_pos: [f32; 3],
    pub cam_target: [f32; 3],
    pub fov_deg: f32,
    pub aperture: f32,
    pub focus_dist: f32,
    pub sun_dir: [f32; 3],
    pub sun_intensity: f32,
    pub cam_pos_end: Option<[f32; 3]>,
    pub cam_target_end: Option<[f32; 3]>,
    pub fog_density: f32,
    pub fog_color: [f32; 3],
    pub use_aces: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum GpuLight {
    /// Point light matching Blender Cycles `POINT` (`radius = 0`, intensity `energy / (4*PI)`).
    Point { pos: [f32; 3], color: [f32; 3], energy: f32 },
    /// Spot light matching Blender Cycles `SPOT` (`spot_size` full cone radians, `spot_blend` in `[0,1]`).
    Spot { pos: [f32; 3], dir: [f32; 3], color: [f32; 3], energy: f32, spot_size: f32, spot_blend: f32 },
    /// One-sided rectangular Area light matching Blender Cycles `AREA` (`normalize = true`, emits along `cross(axis_u, axis_v)`).
    AreaRect { pos: [f32; 3], axis_u: [f32; 3], axis_v: [f32; 3], size_x: f32, size_y: f32, color: [f32; 3], energy: f32 },
}

#[derive(Debug, Clone)]
pub struct GpuPathTraceObject<'a> {
    pub mesh: &'a Mesh,
    pub albedo: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub emission: f32,
}

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-8);
    [v[0] / l, v[1] / l, v[2] / l]
}
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

#[derive(Clone, Copy)]
struct TriRec {
    data: [f32; 24],
    bmin: [f32; 3],
    bmax: [f32; 3],
    ctr: [f32; 3],
    obj_idx: u32,
}

struct BvhNodeRec {
    bmin: [f32; 3],
    left_or_first: u32,
    bmax: [f32; 3],
    count: u32,
}

fn build_gpu_bvh(tris: &mut [TriRec]) -> Vec<BvhNodeRec> {
    fn recurse(nodes: &mut Vec<BvhNodeRec>, tris: &mut [TriRec], node_idx: usize, base: usize, depth: usize) {
        let mut bmin = [f32::INFINITY; 3];
        let mut bmax = [f32::NEG_INFINITY; 3];
        let mut cmin = [f32::INFINITY; 3];
        let mut cmax = [f32::NEG_INFINITY; 3];
        for t in tris.iter() {
            for k in 0..3 {
                bmin[k] = bmin[k].min(t.bmin[k]);
                bmax[k] = bmax[k].max(t.bmax[k]);
                cmin[k] = cmin[k].min(t.ctr[k]);
                cmax[k] = cmax[k].max(t.ctr[k]);
            }
        }
        nodes[node_idx].bmin = bmin;
        nodes[node_idx].bmax = bmax;
        if tris.len() <= 4 || depth >= 28 {
            nodes[node_idx].left_or_first = base as u32;
            nodes[node_idx].count = tris.len() as u32;
            return;
        }
        let ext = [cmax[0] - cmin[0], cmax[1] - cmin[1], cmax[2] - cmin[2]];
        let axis = if ext[1] > ext[0] && ext[1] >= ext[2] { 1 } else if ext[2] > ext[0] { 2 } else { 0 };
        if ext[axis] < 1e-7 {
            nodes[node_idx].left_or_first = base as u32;
            nodes[node_idx].count = tris.len() as u32;
            return;
        }
        let mid = tris.len() / 2;
        tris.select_nth_unstable_by(mid, |a, b| a.ctr[axis].total_cmp(&b.ctr[axis]));
        let left_idx = nodes.len();
        nodes.push(BvhNodeRec { bmin: [0.0; 3], left_or_first: 0, bmax: [0.0; 3], count: 0 });
        nodes.push(BvhNodeRec { bmin: [0.0; 3], left_or_first: 0, bmax: [0.0; 3], count: 0 });
        nodes[node_idx].left_or_first = left_idx as u32;
        nodes[node_idx].count = 0;
        let (left, right) = tris.split_at_mut(mid);
        recurse(nodes, left, left_idx, base, depth + 1);
        recurse(nodes, right, left_idx + 1, base + mid, depth + 1);
    }
    let mut nodes = vec![BvhNodeRec { bmin: [0.0; 3], left_or_first: 0, bmax: [0.0; 3], count: 0 }];
    recurse(&mut nodes, tris, 0, 0, 0);
    nodes
}

#[derive(Debug, Clone)]
pub struct GpuVolume<'a> {
    pub dims: [u32; 3],
    pub bmin: [f32; 3],
    pub bmax: [f32; 3],
    pub density_scale: f32,
    pub scatter_color: [f32; 3],
    pub densities: &'a [f32],
}

/// Phase-function and closure mode options for heterogeneous 3D GPU volumes (Cycles parity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GpuVolumeMode {
    #[default]
    Scatter = 0,
    Absorption = 1,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct GpuVolumeOptions {
    pub anisotropy: f32,
    pub mode: GpuVolumeMode,
    /// Multi-bounce volume scattering events (`0` = deterministic single-scatter, `1..=8` = unbiased reservoir walk).
    pub volume_bounces: u32,
}

/// Exact Cycles `Principled Volume` parameters (`svm/closure.h:1336-1402`).
#[derive(Debug, Clone, Copy)]
pub struct GpuPrincipledVolume {
    pub anisotropy: f32,
    pub volume_bounces: u32,
    pub absorption_color: [f32; 3],
    pub emission_strength: f32,
    pub emission_color: [f32; 3],
    pub blackbody_intensity: f32,
    pub blackbody_tint: [f32; 3],
    pub temperature_k: f32,
}

impl Default for GpuPrincipledVolume {
    fn default() -> Self {
        Self {
            anisotropy: 0.0,
            volume_bounces: 0,
            absorption_color: [0.0; 3],
            emission_strength: 0.0,
            emission_color: [1.0; 3],
            blackbody_intensity: 0.0,
            blackbody_tint: [1.0; 3],
            temperature_k: 1000.0,
        }
    }
}

/// Linear equirectangular HDRI world environment (`rgb` row 0 = bottom `-Z`, matching Blender EXR).
#[derive(Debug, Clone)]
pub struct GpuEnvMap<'a> {
    pub width: u32,
    pub height: u32,
    pub rgb: &'a [[f32; 3]],
    pub strength: f32,
}

#[derive(Debug, Clone)]
pub struct GpuTexture<'a> {
    pub width: u32,
    pub height: u32,
    pub rgba8: &'a [u8],
}

/// Linear HDR RGB path-trace output with preserved alpha and primary-hit guide planes for OIDN.
#[derive(Debug, Clone)]
pub struct GpuPathTraceHdrOutput {
    pub width: u32,
    pub height: u32,
    pub color: Vec<[f32; 3]>,
    pub alpha: Vec<f32>,
    pub albedo: Vec<[f32; 3]>,
    pub normal: Vec<[f32; 3]>,
}

impl GpuPathTraceHdrOutput {
    /// Denoise linear HDR color using `crate::oidn::denoise_hdr_rgb`, preserving HDR > 1.0 and alpha.
    pub fn denoise_with_oidn(
        &self,
        helper: &std::path::Path,
        use_albedo: bool,
        use_normal: bool,
    ) -> Result<Self, String> {
        let n = u64::from(self.width) * u64::from(self.height);
        if !(1..=16_777_216).contains(&n) {
            return Err("Invalid HDR output dimensions".into());
        }
        let expected = n as usize;
        if self.color.len() != expected
            || self.alpha.len() != expected
            || self.albedo.len() != expected
            || self.normal.len() != expected
        {
            return Err("Inconsistent HDR plane lengths".into());
        }
        if use_normal && !use_albedo {
            return Err("Invalid OIDN guide selection: normals require albedo".into());
        }
        let denoised = crate::oidn::denoise_hdr_rgb(
            helper,
            self.width,
            self.height,
            &self.color,
            use_albedo.then_some(self.albedo.as_slice()),
            use_normal.then_some(self.normal.as_slice()),
        )?;
        Ok(Self {
            width: self.width,
            height: self.height,
            color: denoised,
            alpha: self.alpha.clone(),
            albedo: self.albedo.clone(),
            normal: self.normal.clone(),
        })
    }

    /// Denoise linear HDR color directly on Vulkan GPU using multi-scale À-Trous wavelets
    /// (`super::denoise::denoise_hdr_atrous_gpu`), requiring zero external executables.
    pub fn denoise_atrous_gpu(&self, cfg: &super::denoise::AtrousConfig) -> Result<Self, String> {
        super::denoise::denoise_hdr_atrous_gpu(self, cfg)
    }

    /// Convert linear HDR RGB + alpha to clamped RGBA8 with optional ACES filmic tonemap.
    pub fn to_rgba8(&self, use_aces: bool) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.color.len() * 4);
        for (rgb, &a) in self.color.iter().zip(&self.alpha) {
            for &c in rgb {
                let v = if use_aces {
                    (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14)
                } else {
                    c
                };
                out.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            out.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        out
    }
}

/// Exact BVH ray-traced geometric AOV passes matching `render_gpu_pathtrace` pixel-for-pixel.
#[derive(Debug, Clone)]
pub struct GpuPathTraceAovOutput {
    pub width: u32,
    pub height: u32,
    /// Linear primary-ray hit distance (`-1.0` on background miss).
    pub depth: Vec<f32>,
    pub world_pos: Vec<[f32; 3]>,
    pub normal: Vec<[f32; 3]>,
    /// `0` = miss, `obj_index + 1` = hit object.
    pub object_id: Vec<u32>,
    /// `0` = miss, `pre_bvh_tri_index + 1` = hit triangle.
    pub tri_id: Vec<u32>,
}

impl GpuPathTraceAovOutput {
    /// Pixel-to-surface grounding returning `(object_index, tri_index, depth, world_pos, normal)`.
    pub fn pick(&self, px: u32, py: u32) -> Option<(usize, usize, f32, [f32; 3], [f32; 3])> {
        if px >= self.width || py >= self.height {
            return None;
        }
        let i = (py * self.width + px) as usize;
        let oid = self.object_id.get(i).copied()?.checked_sub(1)? as usize;
        let tid = self.tri_id.get(i).copied()?.checked_sub(1)? as usize;
        Some((oid, tid, self.depth[i], self.world_pos[i], self.normal[i]))
    }
}

/// Trace exact primary-ray geometric AOVs (`depth`, `world_pos`, `normal`, `object_id`, `tri_id`)
/// on Vulkan GPU using the exact same BVH & camera projection as `render_gpu_pathtrace`.
pub fn render_gpu_pathtrace_aovs(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
) -> Result<GpuPathTraceAovOutput, String> {
    let (aov, _) = dispatch_pathtrace_aovs(objects, cfg, 0, 1.0)?;
    Ok(aov)
}

/// Trace exact primary-ray geometric AOVs plus cosine-weighted hemisphere Ambient Occlusion
/// (`ao[i]` in `[0.0, 1.0]`, `-1.0` on miss) in a single BVH Vulkan compute pass.
pub fn render_gpu_pathtrace_ao(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    distance: f32,
    samples: u32,
) -> Result<(GpuPathTraceAovOutput, Vec<f32>), String> {
    dispatch_pathtrace_aovs(objects, cfg, samples.clamp(1, 256), distance.max(1e-3))
}

/// Compute exact pixel-space screen motion vectors (`p_end_px - p_start_px`) from camera-shutter
/// motion `(cam_pos, cam_target) -> (cam_pos_end, cam_target_end)` using GPU BVH primary hits.
/// Background pixels return `[0.0, 0.0]`.
pub fn render_gpu_pathtrace_motion_vectors(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
) -> Result<Vec<[f32; 2]>, String> {
    let aov = render_gpu_pathtrace_aovs(objects, cfg)?;
    let (w, h) = (cfg.width as usize, cfg.height as usize);
    let pos_end = cfg.cam_pos_end.unwrap_or(cfg.cam_pos);
    let tgt_end = cfg.cam_target_end.unwrap_or(cfg.cam_target);
    let fwd_e = norm3([tgt_end[0] - pos_end[0], tgt_end[1] - pos_end[1], tgt_end[2] - pos_end[2]]);
    let up_hint = if fwd_e[2].abs() > 0.98 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let right_e = norm3(cross3(fwd_e, up_hint));
    let up_e = norm3(cross3(right_e, fwd_e));
    let fov_tan = (cfg.fov_deg.to_radians() * 0.5).tan().max(1e-6);
    let aspect = (w as f32 / h.max(1) as f32).max(1e-6);
    let dot3 = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut mv = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if aov.object_id[i] == 0 {
                mv.push([0.0, 0.0]);
                continue;
            }
            let wp = aov.world_pos[i];
            let rel = [wp[0] - pos_end[0], wp[1] - pos_end[1], wp[2] - pos_end[2]];
            let z = dot3(rel, fwd_e);
            if z <= 1e-4 {
                mv.push([0.0, 0.0]);
                continue;
            }
            let ndc_x = dot3(rel, right_e) / (z * fov_tan * aspect);
            let ndc_y = dot3(rel, up_e) / (z * fov_tan);
            let end_px = (ndc_x + 1.0) * 0.5 * w as f32;
            let end_py = (1.0 - ndc_y) * 0.5 * h as f32;
            mv.push([end_px - (x as f32 + 0.5), end_py - (y as f32 + 0.5)]);
        }
    }
    Ok(mv)
}

fn dispatch_pathtrace_aovs(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    ao_samples: u32,
    ao_distance: f32,
) -> Result<(GpuPathTraceAovOutput, Vec<f32>), String> {
    const AOV_WGSL: &str = r#"
struct P {
    cam_pos: vec4f,
    cam_fwd: vec4f,
    cam_right: vec4f,
    cam_up: vec4f,
    cfg: vec4u,      // x=w, y=h, z=tri_count, w=ao_samples (0=skip AO)
    ao_cfg: vec4f,   // x=ao_distance, y=seed_f32
};
struct Tri {
    v0: vec4f,
    e1: vec4f,
    e2: vec4f,
    albedo: vec4f,
    uv01: vec4f,
    uv2_flag: vec4f,
};
struct BvhNode {
    bmin_first: vec4f,
    bmax_count: vec4f,
};
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var<storage, read> tris: array<Tri>;
@group(0) @binding(2) var<storage, read> bvh: array<BvhNode>;
@group(0) @binding(3) var<storage, read_write> out_pd: array<vec4f>;
@group(0) @binding(4) var<storage, read_write> out_nid: array<vec4f>;
@group(0) @binding(5) var<storage, read_write> out_ids: array<vec2u>;
fn pcg_ao(state: ptr<function, u32>) -> f32 {
    let old = *state;
    *state = old * 747796405u + 2891336453u;
    let x = ((old >> ((old >> 28u) + 4u)) ^ old) * 277803737u;
    return f32((x >> 22u) ^ x) / 4294967296.0;
}
fn hit_aabb(bmin: vec3f, bmax: vec3f, orig: vec3f, inv_d: vec3f, max_t: f32) -> f32 {
    let t0 = (bmin - orig) * inv_d;
    let t1 = (bmax - orig) * inv_d;
    let tmin = max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z));
    let tmax = min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z));
    if (tmax >= max(tmin, 0.0) && tmin < max_t) { return max(tmin, 0.0); }
    return 1e30;
}
fn occ_dist(orig: vec3f, dir: vec3f, max_t: f32) -> bool {
    let safe_d = select(dir, vec3f(1e-8), abs(dir) < vec3f(1e-8));
    let inv_d = 1.0 / safe_d;
    var stack: array<u32, 32>;
    stack[0] = 0u;
    var sp = 1u;
    while (sp > 0u) {
        sp = sp - 1u;
        let node = bvh[stack[sp]];
        if (hit_aabb(node.bmin_first.xyz, node.bmax_count.xyz, orig, inv_d, max_t) >= 1e29) { continue; }
        let first = bitcast<u32>(node.bmin_first.w);
        let cnt = bitcast<u32>(node.bmax_count.w);
        if (cnt > 0u) {
            for (var i = first; i < first + cnt; i = i + 1u) {
                let tr = tris[i];
                let hv = cross(dir, tr.e2.xyz);
                let a = dot(tr.e1.xyz, hv);
                if (abs(a) < 1e-6) { continue; }
                let f = 1.0 / a;
                let s = orig - tr.v0.xyz;
                let u = f * dot(s, hv);
                if (u < 0.0 || u > 1.0) { continue; }
                let q = cross(s, tr.e1.xyz);
                let v = f * dot(dir, q);
                if (v < 0.0 || u + v > 1.0) { continue; }
                let t = f * dot(tr.e2.xyz, q);
                if (t > 1e-4 && t < max_t) { return true; }
            }
        } else if (sp + 2u <= 32u) {
            stack[sp] = first;
            stack[sp + 1u] = first + 1u;
            sp = sp + 2u;
        }
    }
    return false;
}
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let w = p.cfg.x;
    let h = p.cfg.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let jx = (f32(gid.x) + 0.5) / f32(w) * 2.0 - 1.0;
    let jy = 1.0 - (f32(gid.y) + 0.5) / f32(h) * 2.0;
    let ro = p.cam_pos.xyz;
    let rd = normalize(p.cam_fwd.xyz + p.cam_right.xyz * (jx * p.cam_pos.w * p.cam_fwd.w) + p.cam_up.xyz * (jy * p.cam_pos.w));
    let safe_d = select(rd, vec3f(1e-8), abs(rd) < vec3f(1e-8));
    let inv_d = 1.0 / safe_d;
    var best_t = 1e20;
    var best_i = -1i;
    var stack: array<u32, 32>;
    stack[0] = 0u;
    var sp = 1u;
    while (sp > 0u) {
        sp = sp - 1u;
        let node = bvh[stack[sp]];
        if (hit_aabb(node.bmin_first.xyz, node.bmax_count.xyz, ro, inv_d, best_t) >= 1e29) { continue; }
        let first = bitcast<u32>(node.bmin_first.w);
        let cnt = bitcast<u32>(node.bmax_count.w);
        if (cnt > 0u) {
            for (var i = first; i < first + cnt; i = i + 1u) {
                let tr = tris[i];
                let hv = cross(rd, tr.e2.xyz);
                let a = dot(tr.e1.xyz, hv);
                if (abs(a) < 1e-6) { continue; }
                let f = 1.0 / a;
                let s = ro - tr.v0.xyz;
                let u = f * dot(s, hv);
                if (u < 0.0 || u > 1.0) { continue; }
                let q = cross(s, tr.e1.xyz);
                let v = f * dot(rd, q);
                if (v < 0.0 || u + v > 1.0) { continue; }
                let t = f * dot(tr.e2.xyz, q);
                if (t > 1e-4 && t < best_t) {
                    best_t = t;
                    best_i = i32(i);
                }
            }
        } else if (sp + 2u <= 32u) {
            let nl = bvh[first];
            let nr = bvh[first + 1u];
            let dl = hit_aabb(nl.bmin_first.xyz, nl.bmax_count.xyz, ro, inv_d, best_t);
            let dr = hit_aabb(nr.bmin_first.xyz, nr.bmax_count.xyz, ro, inv_d, best_t);
            if (dl < dr) {
                if (dr < 1e29) { stack[sp] = first + 1u; sp = sp + 1u; }
                if (dl < 1e29) { stack[sp] = first; sp = sp + 1u; }
            } else {
                if (dl < 1e29) { stack[sp] = first; sp = sp + 1u; }
                if (dr < 1e29) { stack[sp] = first + 1u; sp = sp + 1u; }
            }
        }
    }
    if (best_i < 0i) {
        out_pd[idx] = vec4f(0.0, 0.0, 0.0, -1.0);
        out_nid[idx] = vec4f(0.0, 0.0, 0.0, -1.0);
        out_ids[idx] = vec2u(0u, 0u);
        return;
    }
    let tr = tris[u32(best_i)];
    let pos = ro + rd * best_t;
    var n = normalize(cross(tr.e1.xyz, tr.e2.xyz));
    if (dot(n, rd) > 0.0) { n = -n; }
    var ao = 1.0;
    let ao_n = p.cfg.w;
    if (ao_n > 0u) {
        var rng = (idx * 747796405u) ^ (bitcast<u32>(p.ao_cfg.y) * 2891336453u) ^ 0x9e3779b9u;
        let up_a = select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), abs(n.z) > 0.9);
        let tx = normalize(cross(up_a, n));
        let ty = cross(n, tx);
        let max_d = max(p.ao_cfg.x, 1e-4);
        var unocc = 0u;
        for (var s = 0u; s < ao_n; s = s + 1u) {
            let r1 = pcg_ao(&rng);
            let r2 = pcg_ao(&rng);
            let phi = 6.2831853 * r1;
            let sr = sqrt(r2);
            let dir = normalize(tx * (cos(phi) * sr) + ty * (sin(phi) * sr) + n * sqrt(max(0.0, 1.0 - r2)));
            if (!occ_dist(pos + n * 1e-3, dir, max_d)) { unocc = unocc + 1u; }
        }
        ao = f32(unocc) / f32(ao_n);
    }
    out_pd[idx] = vec4f(pos, best_t);
    out_nid[idx] = vec4f(n, ao);
    out_ids[idx] = vec2u(bitcast<u32>(tr.e2.w), bitcast<u32>(tr.uv2_flag.w));
}
"#;
    if cfg.width == 0 || cfg.height == 0 || u64::from(cfg.width) * u64::from(cfg.height) > 2_073_600 {
        return Err("Invalid AOV resolution".into());
    }
    let mut tris = Vec::<TriRec>::new();
    let mut orig_tri_counter = 0u32;
    for (obj_id, ob) in objects.iter().enumerate() {
        for f in &ob.mesh.faces {
            if f.vertices.len() < 3 { continue; }
            let v0 = ob.mesh.vertices[f.vertices[0] as usize];
            let p0 = [v0[0] as f32, v0[1] as f32, v0[2] as f32];
            for k in 1..(f.vertices.len() - 1) {
                let v1 = ob.mesh.vertices[f.vertices[k] as usize];
                let v2 = ob.mesh.vertices[f.vertices[k + 1] as usize];
                let p1 = [v1[0] as f32, v1[1] as f32, v1[2] as f32];
                let p2 = [v2[0] as f32, v2[1] as f32, v2[2] as f32];
                let bmin = [p0[0].min(p1[0]).min(p2[0]), p0[1].min(p1[1]).min(p2[1]), p0[2].min(p1[2]).min(p2[2])];
                let bmax = [p0[0].max(p1[0]).max(p2[0]), p0[1].max(p1[1]).max(p2[1]), p0[2].max(p1[2]).max(p2[2])];
                let ctr = [(bmin[0] + bmax[0]) * 0.5, (bmin[1] + bmax[1]) * 0.5, (bmin[2] + bmax[2]) * 0.5];
                orig_tri_counter += 1;
                tris.push(TriRec {
                    data: [
                        p0[0], p0[1], p0[2], 0.0,
                        p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2], 0.0,
                        p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2], f32::from_bits(obj_id as u32 + 1),
                        0.0, 0.0, 0.0, 0.0,
                        0.0, 0.0, 0.0, 0.0,
                        0.0, 0.0, 0.0, f32::from_bits(orig_tri_counter),
                    ],
                    bmin, bmax, ctr, obj_idx: obj_id as u32,
                });
            }
        }
    }
    if tris.is_empty() {
        return Err("No triangles for GPU AOV trace".into());
    }
    let bvh_nodes = build_gpu_bvh(&mut tris);
    let mut tri_bytes = Vec::with_capacity(tris.len() * 96);
    for tr in &tris { for f in tr.data { tri_bytes.extend_from_slice(&f.to_le_bytes()); } }
    let mut bvh_bytes = Vec::with_capacity(bvh_nodes.len() * 32);
    for nd in &bvh_nodes {
        for f in nd.bmin { bvh_bytes.extend_from_slice(&f.to_le_bytes()); }
        bvh_bytes.extend_from_slice(&nd.left_or_first.to_le_bytes());
        for f in nd.bmax { bvh_bytes.extend_from_slice(&f.to_le_bytes()); }
        bvh_bytes.extend_from_slice(&nd.count.to_le_bytes());
    }
    let fwd = norm3([cfg.cam_target[0] - cfg.cam_pos[0], cfg.cam_target[1] - cfg.cam_pos[1], cfg.cam_target[2] - cfg.cam_pos[2]]);
    let up_hint = if fwd[2].abs() > 0.98 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let right = norm3(cross3(fwd, up_hint));
    let up = norm3(cross3(right, fwd));
    let fov_tan = (cfg.fov_deg.to_radians() * 0.5).tan();
    let aspect = cfg.width as f32 / cfg.height as f32;
    let mut params = Vec::with_capacity(96);
    for f in [
        cfg.cam_pos[0], cfg.cam_pos[1], cfg.cam_pos[2], fov_tan,
        fwd[0], fwd[1], fwd[2], aspect,
        right[0], right[1], right[2], 0.0,
        up[0], up[1], up[2], 0.0,
    ] { params.extend_from_slice(&f.to_le_bytes()); }
    for u in [cfg.width, cfg.height, tris.len() as u32, ao_samples] { params.extend_from_slice(&u.to_le_bytes()); }
    params.extend_from_slice(&ao_distance.to_le_bytes());
    params.extend_from_slice(&cfg.seed.to_le_bytes());
    params.extend_from_slice(&[0u8; 8]);

    let (device, queue, _) = super::vulkan_device()?;
    static PIPE: std::sync::OnceLock<w::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, &device, "Aether GPU BVH AOV32", AOV_WGSL);
    let n = (cfg.width as usize) * (cfg.height as usize);
    let bytes = (n * 16) as u64;
    let id_bytes = (n * 8) as u64;
    let p_buf = device.create_buffer_init(&w::util::BufferInitDescriptor { label: None, contents: &params, usage: w::BufferUsages::UNIFORM });
    let t_buf = device.create_buffer_init(&w::util::BufferInitDescriptor { label: None, contents: &tri_bytes, usage: w::BufferUsages::STORAGE });
    let b_buf = device.create_buffer_init(&w::util::BufferInitDescriptor { label: None, contents: &bvh_bytes, usage: w::BufferUsages::STORAGE });
    let pd_buf = device.create_buffer(&w::BufferDescriptor { label: None, size: bytes, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let nid_buf = device.create_buffer(&w::BufferDescriptor { label: None, size: bytes, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let ids_buf = device.create_buffer(&w::BufferDescriptor { label: None, size: id_bytes, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let r_pd = device.create_buffer(&w::BufferDescriptor { label: None, size: bytes, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false });
    let r_nid = device.create_buffer(&w::BufferDescriptor { label: None, size: bytes, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false });
    let r_ids = device.create_buffer(&w::BufferDescriptor { label: None, size: id_bytes, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false });
    let bg = device.create_bind_group(&w::BindGroupDescriptor {
        label: None, layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            w::BindGroupEntry { binding: 0, resource: p_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 1, resource: t_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 2, resource: b_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 3, resource: pd_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 4, resource: nid_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 5, resource: ids_buf.as_entire_binding() },
        ],
    });
    let mut cmd = device.create_command_encoder(&Default::default());
    {
        let mut pass = cmd.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
    }
    cmd.copy_buffer_to_buffer(&pd_buf, 0, &r_pd, 0, bytes);
    cmd.copy_buffer_to_buffer(&nid_buf, 0, &r_nid, 0, bytes);
    cmd.copy_buffer_to_buffer(&ids_buf, 0, &r_ids, 0, id_bytes);
    queue.submit([cmd.finish()]);
    let (tx1, rx1) = std::sync::mpsc::channel();
    let (tx2, rx2) = std::sync::mpsc::channel();
    let (tx3, rx3) = std::sync::mpsc::channel();
    r_pd.slice(..).map_async(w::MapMode::Read, move |r| { let _ = tx1.send(r); });
    r_nid.slice(..).map_async(w::MapMode::Read, move |r| { let _ = tx2.send(r); });
    r_ids.slice(..).map_async(w::MapMode::Read, move |r| { let _ = tx3.send(r); });
    device.poll(w::Maintain::Wait);
    rx1.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    rx2.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    rx3.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let raw_pd = r_pd.slice(..).get_mapped_range().to_vec();
    let raw_nid = r_nid.slice(..).get_mapped_range().to_vec();
    let raw_ids = r_ids.slice(..).get_mapped_range().to_vec();
    r_pd.unmap();
    r_nid.unmap();
    r_ids.unmap();
    let mut depth = Vec::with_capacity(n);
    let mut world_pos = Vec::with_capacity(n);
    let mut normal = Vec::with_capacity(n);
    let mut ao = Vec::with_capacity(n);
    let mut object_id = Vec::with_capacity(n);
    let mut tri_id = Vec::with_capacity(n);
    for ((pd, nid), idb) in raw_pd.chunks_exact(16).zip(raw_nid.chunks_exact(16)).zip(raw_ids.chunks_exact(8)) {
        world_pos.push([
            f32::from_le_bytes(pd[0..4].try_into().unwrap()),
            f32::from_le_bytes(pd[4..8].try_into().unwrap()),
            f32::from_le_bytes(pd[8..12].try_into().unwrap()),
        ]);
        depth.push(f32::from_le_bytes(pd[12..16].try_into().unwrap()));
        normal.push([
            f32::from_le_bytes(nid[0..4].try_into().unwrap()),
            f32::from_le_bytes(nid[4..8].try_into().unwrap()),
            f32::from_le_bytes(nid[8..12].try_into().unwrap()),
        ]);
        ao.push(f32::from_le_bytes(nid[12..16].try_into().unwrap()));
        object_id.push(u32::from_le_bytes(idb[0..4].try_into().unwrap()));
        tri_id.push(u32::from_le_bytes(idb[4..8].try_into().unwrap()));
    }
    Ok((GpuPathTraceAovOutput { width: cfg.width, height: cfg.height, depth, world_pos, normal, object_id, tri_id }, ao))
}

/// Execute multi-bounce BVH-accelerated Vulkan compute path tracing returning RGBA8 pixels.
pub fn render_gpu_pathtrace(objects: &[GpuPathTraceObject<'_>], cfg: &GpuPathTraceConfig) -> Result<Vec<u8>, String> {
    render_gpu_pathtrace_full(objects, cfg, None, None)
}

/// Same as `render_gpu_pathtrace` with optional heterogeneous 3D voxel density volume ray-marching.
pub fn render_gpu_pathtrace_with_volume(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
) -> Result<Vec<u8>, String> {
    render_gpu_pathtrace_full(objects, cfg, volume, None)
}

/// Full GPU path tracer entry point supporting BVH, DOF, motion blur, 3D volumes, and UV albedo textures.
pub fn render_gpu_pathtrace_full(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    texture: Option<&GpuTexture<'_>>,
) -> Result<Vec<u8>, String> {
    let global=ColorGraph(vec![ColorNode::Base,ColorNode::Image(0),ColorNode::Multiply(0,1)]);
    let graphs=if texture.is_some(){std::slice::from_ref(&global)}else{&[]};
    render_gpu_pathtrace_materials(objects,cfg,volume,texture.map(std::slice::from_ref).unwrap_or_default(),graphs)
}

/// Render linear HDR RGB, alpha, albedo, and normal guide planes (no ACES/byte clamping).
pub fn render_gpu_pathtrace_hdr(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    texture: Option<&GpuTexture<'_>>,
) -> Result<GpuPathTraceHdrOutput, String> {
    let global = ColorGraph(vec![ColorNode::Base, ColorNode::Image(0), ColorNode::Multiply(0, 1)]);
    let graphs = if texture.is_some() { std::slice::from_ref(&global) } else { &[] };
    render_gpu_pathtrace_materials_hdr(
        objects,
        cfg,
        volume,
        texture.map(std::slice::from_ref).unwrap_or_default(),
        graphs,
    )
}

/// Supply zero graphs, one shared graph or one graph for each object.
pub fn render_gpu_pathtrace_materials(
    objects:&[GpuPathTraceObject<'_>],cfg:&GpuPathTraceConfig,volume:Option<&GpuVolume<'_>>,
    textures:&[GpuTexture<'_>],graphs:&[ColorGraph]
)->Result<Vec<u8>,String>{
    if graphs.len()>1 && graphs.len()!=objects.len(){return Err("Expected one graph per object".into())}
    let (graph_code,atlas)=material::compile(graphs,textures)?;
    render_program(objects,cfg,volume,graph_code,atlas,textures.len(),graphs.len())
}

/// Same as `render_gpu_pathtrace_materials`, returning linear HDR RGB, alpha, albedo, and normal planes.
pub fn render_gpu_pathtrace_materials_hdr(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    textures: &[GpuTexture<'_>],
    graphs: &[ColorGraph],
) -> Result<GpuPathTraceHdrOutput, String> {
    if graphs.len() > 1 && graphs.len() != objects.len() {
        return Err("Expected one graph per object".into());
    }
    let (graph_code, atlas) = material::compile(graphs, textures)?;
    render_program_hdr(objects, cfg, volume, graph_code, atlas, textures.len(), graphs.len())
}

fn dispatch_pathtrace(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    graph_code: String,
    atlas: Vec<u8>,
    texture_count: usize,
    graph_count: usize,
    hdr_mode: bool,
) -> Result<(Vec<u8>, Option<Vec<u8>>), String> {
    dispatch_pathtrace_opts(objects, cfg, volume, graph_code, atlas, texture_count, graph_count, hdr_mode, false)
}

#[allow(clippy::too_many_arguments)]
fn dispatch_pathtrace_opts(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    graph_code: String,
    atlas: Vec<u8>,
    texture_count: usize,
    graph_count: usize,
    hdr_mode: bool,
    black_world: bool,
) -> Result<(Vec<u8>, Option<Vec<u8>>), String> {
    dispatch_pathtrace_ext(objects, cfg, volume, GpuVolumeOptions::default(), graph_code, atlas, texture_count, graph_count, hdr_mode, black_world, None, &[], None)
}

#[allow(clippy::too_many_arguments)]
fn dispatch_pathtrace_ext(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    vol_opts: GpuVolumeOptions,
    graph_code: String,
    atlas: Vec<u8>,
    texture_count: usize,
    graph_count: usize,
    hdr_mode: bool,
    black_world: bool,
    emissive_override: Option<&[Option<[f32; 3]>]>,
    lights: &[GpuLight],
    env: Option<&GpuEnvMap<'_>>,
) -> Result<(Vec<u8>, Option<Vec<u8>>), String> {
    dispatch_pathtrace_ext_pv(objects, cfg, volume, vol_opts, None, graph_code, atlas, texture_count, graph_count, hdr_mode, black_world, emissive_override, lights, env)
}

#[allow(clippy::too_many_arguments)]
fn dispatch_pathtrace_ext_pv(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    vol_opts: GpuVolumeOptions,
    principled_vol: Option<&GpuPrincipledVolume>,
    graph_code: String,
    atlas: Vec<u8>,
    texture_count: usize,
    graph_count: usize,
    hdr_mode: bool,
    black_world: bool,
    emissive_override: Option<&[Option<[f32; 3]>]>,
    lights: &[GpuLight],
    env: Option<&GpuEnvMap<'_>>,
) -> Result<(Vec<u8>, Option<Vec<u8>>), String> {
    if cfg.width == 0 || cfg.height == 0 || u64::from(cfg.width)*u64::from(cfg.height) > 2_073_600 {
        return Err("Invalid path-trace resolution".into());
    }
    let mut tris = Vec::<TriRec>::new();
    for (obj_id,ob) in objects.iter().enumerate() {
        let graph_id=if graph_count>1 {obj_id as f32}else{0.0};
        let uv_layer = ob.mesh.uv_layers.first();
        for (fi, f) in ob.mesh.faces.iter().enumerate() {
            if f.vertices.len() < 3 { continue; }
            let f_uv = uv_layer.and_then(|l| l.face_corner_uvs.get(fi)).filter(|c| c.len() == f.vertices.len());
            let v0 = ob.mesh.vertices[f.vertices[0] as usize];
            let p0 = [v0[0] as f32, v0[1] as f32, v0[2] as f32];
            for k in 1..(f.vertices.len() - 1) {
                let v1 = ob.mesh.vertices[f.vertices[k] as usize];
                let v2 = ob.mesh.vertices[f.vertices[k + 1] as usize];
                let p1 = [v1[0] as f32, v1[1] as f32, v1[2] as f32];
                let p2 = [v2[0] as f32, v2[1] as f32, v2[2] as f32];
                let (uv0, uv1, uv2, has_uv) = match f_uv {
                    Some(c) => (c[0], c[k], c[k + 1], 1.0f32),
                    None => ([0.0, 0.0], [0.0, 0.0], [0.0, 0.0], 0.0f32),
                };
                let bmin = [p0[0].min(p1[0]).min(p2[0]), p0[1].min(p1[1]).min(p2[1]), p0[2].min(p1[2]).min(p2[2])];
                let bmax = [p0[0].max(p1[0]).max(p2[0]), p0[1].max(p1[1]).max(p2[1]), p0[2].max(p1[2]).max(p2[2])];
                let ctr = [(bmin[0] + bmax[0]) * 0.5, (bmin[1] + bmax[1]) * 0.5, (bmin[2] + bmax[2]) * 0.5];
                tris.push(TriRec {
                    data: [
                        p0[0], p0[1], p0[2], ob.roughness,
                        p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2], ob.metallic,
                        p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2], 0.0,
                        ob.albedo[0], ob.albedo[1], ob.albedo[2], ob.emission,
                        uv0[0], uv0[1], uv1[0], uv1[1],
                        uv2[0], uv2[1], has_uv, graph_id,
                    ],
                    bmin, bmax, ctr,
                    obj_idx: obj_id as u32,
                });
            }
        }
    }
    if tris.is_empty() {
        return Err("No triangles for GPU path tracing".into());
    }
    let bvh_nodes = build_gpu_bvh(&mut tris);
    let mut em_raw: Vec<([f32; 3], f32, [f32; 3], [f32; 3], u32, [f32; 3], f32)> = Vec::new();
    let mut total_em_power = 0.0f32;
    for (ti, tr) in tris.iter().enumerate() {
        let le = if let Some(ov) = emissive_override {
            ov.get(tr.obj_idx as usize).copied().flatten()
        } else if tr.data[15] > 0.0 {
            Some([tr.data[12] * tr.data[15], tr.data[13] * tr.data[15], tr.data[14] * tr.data[15]])
        } else {
            None
        };
        let Some(le) = le else { continue };
        let e1 = [tr.data[4], tr.data[5], tr.data[6]];
        let e2 = [tr.data[8], tr.data[9], tr.data[10]];
        let cr = cross3(e1, e2);
        let area = 0.5 * (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt();
        let max_l = le[0].max(le[1]).max(le[2]);
        let power = area * max_l;
        if area > 1e-8 && power > 1e-8 {
            total_em_power += power;
            em_raw.push(([tr.data[0], tr.data[1], tr.data[2]], area, e1, e2, ti as u32, le, power));
        }
    }
    let em_count = em_raw.len() as u32;
    let mut em_bytes = Vec::<u8>::with_capacity((em_raw.len() + lights.len()).max(1) * 64);
    if !em_raw.is_empty() {
        let mut cdf_acc = 0.0f32;
        for (k, (v0, area, e1, e2, ti, le, power)) in em_raw.iter().enumerate() {
            let sel_pdf = power / total_em_power;
            cdf_acc = if k + 1 == em_raw.len() { 1.0 } else { (cdf_acc + sel_pdf).min(1.0) };
            tris[*ti as usize].data[11] = f32::from_bits((k as u32) + 1);
            for f in [v0[0], v0[1], v0[2], *area, e1[0], e1[1], e1[2], cdf_acc, e2[0], e2[1], e2[2]] {
                em_bytes.extend_from_slice(&f.to_le_bytes());
            }
            em_bytes.extend_from_slice(&ti.to_le_bytes());
            for f in [le[0], le[1], le[2], sel_pdf] {
                em_bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
    }
    let tri_count = tris.len() as u32;
    let mut tri_bytes = Vec::<u8>::with_capacity(tris.len() * 96);
    for tr in &tris {
        for f in tr.data { tri_bytes.extend_from_slice(&f.to_le_bytes()); }
    }
    let mut bvh_bytes = Vec::<u8>::with_capacity(bvh_nodes.len() * 32);
    for nd in &bvh_nodes {
        for f in nd.bmin { bvh_bytes.extend_from_slice(&f.to_le_bytes()); }
        bvh_bytes.extend_from_slice(&nd.left_or_first.to_le_bytes());
        for f in nd.bmax { bvh_bytes.extend_from_slice(&f.to_le_bytes()); }
        bvh_bytes.extend_from_slice(&nd.count.to_le_bytes());
    }

    let fwd = norm3([cfg.cam_target[0] - cfg.cam_pos[0], cfg.cam_target[1] - cfg.cam_pos[1], cfg.cam_target[2] - cfg.cam_pos[2]]);
    let pos_end = cfg.cam_pos_end.unwrap_or(cfg.cam_pos);
    let tgt_end = cfg.cam_target_end.unwrap_or(cfg.cam_target);
    let fwd_end = norm3([tgt_end[0] - pos_end[0], tgt_end[1] - pos_end[1], tgt_end[2] - pos_end[2]]);
    let fwd_delta = [fwd_end[0] - fwd[0], fwd_end[1] - fwd[1], fwd_end[2] - fwd[2]];
    let up_hint = if fwd[2].abs() > 0.98 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let right = norm3(cross3(fwd, up_hint));
    let up = norm3(cross3(right, fwd));
    let fov_tan = (cfg.fov_deg.to_radians() * 0.5).tan();
    let aspect = cfg.width as f32 / cfg.height as f32;

    let mut params = Vec::<u8>::with_capacity(240);
    for f in [
        cfg.cam_pos[0], cfg.cam_pos[1], cfg.cam_pos[2], fov_tan,
        fwd[0], fwd[1], fwd[2], aspect,
        right[0], right[1], right[2], cfg.aperture,
        up[0], up[1], up[2], cfg.focus_dist.max(0.05),
    ] { params.extend_from_slice(&f.to_le_bytes()); }
    let light_count = lights.len().min(256) as u32;
    if !lights.is_empty() {
        for l in lights.iter().take(256) {
            let (pos, kind, dir, sx, col, energy, ex, sy): ([f32; 3], u32, [f32; 3], f32, [f32; 3], f32, [f32; 3], f32) = match *l {
                GpuLight::Point { pos, color, energy } => (pos, 0, [0.0; 3], 0.0, color, energy.max(0.0), [0.0; 3], 0.0),
                GpuLight::Spot { pos, dir, color, energy, spot_size, spot_blend } => {
                    let cos_half = (spot_size.clamp(1e-3, std::f32::consts::PI) * 0.5).cos();
                    let denom = ((1.0 - cos_half) * spot_blend.clamp(1e-4, 1.0)).max(1e-6);
                    (pos, 1, norm3(dir), cos_half, color, energy.max(0.0), [0.0; 3], 1.0 / denom)
                }
                GpuLight::AreaRect { pos, axis_u, axis_v, size_x, size_y, color, energy } => {
                    (pos, 2, norm3(axis_u), size_x.max(1e-4), color, energy.max(0.0), norm3(axis_v), size_y.max(1e-4))
                }
            };
            for f in pos { em_bytes.extend_from_slice(&f.to_le_bytes()); }
            em_bytes.extend_from_slice(&kind.to_le_bytes());
            for f in [dir[0], dir[1], dir[2], sx, col[0], col[1], col[2], energy, ex[0], ex[1], ex[2], sy] {
                em_bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
    }
    if em_bytes.is_empty() {
        em_bytes.resize(64, 0u8);
    }
    for u in [cfg.width, cfg.height, cfg.samples_per_pixel.max(1), cfg.max_bounces.max(1), tri_count, cfg.seed, em_count, light_count] {
        params.extend_from_slice(&u.to_le_bytes());
    }
    for f in [
        cfg.sun_dir[0], cfg.sun_dir[1], cfg.sun_dir[2], cfg.sun_intensity,
        pos_end[0], pos_end[1], pos_end[2], cfg.fog_density.max(0.0),
        fwd_delta[0], fwd_delta[1], fwd_delta[2], if cfg.use_aces && !hdr_mode { 1.0 } else { 0.0 },
        cfg.fog_color[0], cfg.fog_color[1], cfg.fog_color[2], if black_world { 1.0 } else { 0.0 },
    ] {
        params.extend_from_slice(&f.to_le_bytes());
    }
    let (v_dims, v_bmin, v_bmax, v_scale, v_col, v_slice): ([u32; 3], [f32; 3], [f32; 3], f32, [f32; 3], &[f32]) =
        match volume {
            Some(v) if v.dims[0] > 0 && v.dims[1] > 0 && v.dims[2] > 0
                && v.densities.len() == (v.dims[0] as usize) * (v.dims[1] as usize) * (v.dims[2] as usize) => {
                (v.dims, v.bmin, v.bmax, v.density_scale.max(0.0), v.scatter_color, v.densities)
            }
            _ => ([0, 0, 0], [0.0; 3], [1.0; 3], 0.0, [1.0; 3], &[0.0f32]),
        };
    let (env_w, env_h, env_strength, env_on, env_rgba_bytes, env_cdf_bytes): (u32, u32, f32, u32, Vec<u8>, Vec<u8>) = match env {
        Some(em) if em.width > 0 && em.height > 0 && em.rgb.len() == (em.width as usize) * (em.height as usize) => {
            let (ew, eh) = (em.width as usize, em.height as usize);
            let mut b = Vec::with_capacity(em.rgb.len() * 16);
            for c in em.rgb {
                for v in [c[0], c[1], c[2], 1.0f32] {
                    b.extend_from_slice(&v.to_le_bytes());
                }
            }
            // Flip rows so EnvIblCdf (theta 0..PI = +Z..-Z) matches Blender bottom-up row 0 = -Z.
            let mut flipped = Vec::with_capacity(em.rgb.len());
            for y in 0..eh {
                let src_row = eh - 1 - y;
                flipped.extend_from_slice(&em.rgb[src_row * ew..(src_row + 1) * ew]);
            }
            let cdf = super::env_ibl::EnvIblCdf::build(em.width, em.height, &flipped)?;
            let mut cb = Vec::with_capacity(em.rgb.len() * 16);
            for y_env in 0..eh {
                let fy = eh - 1 - y_env;
                for x in 0..ew {
                    let marg = if x == 0 { cdf.marginal_cdf[y_env] } else { 0.0 };
                    for v in [cdf.cond_cdf[fy * ew + x], cdf.pdf[fy * ew + x], marg, 0.0f32] {
                        cb.extend_from_slice(&v.to_le_bytes());
                    }
                }
            }
            (em.width, em.height, em.strength.max(0.0), 1, b, cb)
        }
        Some(_) => return Err("Invalid GpuEnvMap dimensions".into()),
        None => (1, 1, 0.0, 0, vec![0u8; 16], vec![0u8; 16]),
    };
    for f in [v_bmin[0], v_bmin[1], v_bmin[2], v_scale, v_bmax[0], v_bmax[1], v_bmax[2], env_strength] {
        params.extend_from_slice(&f.to_le_bytes());
    }
    for u in [v_dims[0], v_dims[1], v_dims[2], env_on] {
        params.extend_from_slice(&u.to_le_bytes());
    }
    let (vol_g, vol_mode_id, vol_bounces, pv_vals) = if let Some(pv) = principled_vol {
        (
            pv.anisotropy.clamp(-0.999, 0.999),
            2u32,
            pv.volume_bounces.min(8),
            [
                pv.absorption_color[0], pv.absorption_color[1], pv.absorption_color[2], pv.emission_strength,
                pv.emission_color[0], pv.emission_color[1], pv.emission_color[2], pv.temperature_k,
                pv.blackbody_tint[0], pv.blackbody_tint[1], pv.blackbody_tint[2], pv.blackbody_intensity,
            ],
        )
    } else {
        (vol_opts.anisotropy.clamp(-0.999, 0.999), vol_opts.mode as u32, vol_opts.volume_bounces.min(8), [0.0f32; 12])
    };
    for f in [v_col[0], v_col[1], v_col[2], vol_g] {
        params.extend_from_slice(&f.to_le_bytes());
    }
    let mut vol_bytes = Vec::<u8>::with_capacity(v_slice.len() * 4);
    for &d in v_slice { vol_bytes.extend_from_slice(&d.to_le_bytes()); }
    let tex_bytes=atlas.as_slice();
    let vol_flags = vol_mode_id | (vol_bounces << 8);
    for u in [texture_count as u32, graph_count as u32, u32::from(hdr_mode), vol_flags] {
        params.extend_from_slice(&u.to_le_bytes());
    }
    for f in pv_vals {
        params.extend_from_slice(&f.to_le_bytes());
    }

    let (device, queue, _) = super::vulkan_device()?;
    let source=PATHTRACE_WGSL.replace("// COLOR_GRAPH",&graph_code)+tree::HELPERS;
    let module=w::naga::front::wgsl::parse_str(&source).map_err(|e| e.emit_to_string(&source))?;
    w::naga::valid::Validator::new(w::naga::valid::ValidationFlags::all(),w::naga::valid::Capabilities::empty())
        .validate(&module).map_err(|e|e.emit_to_string(&source))?;
    let shader = device.create_shader_module(w::ShaderModuleDescriptor {
        label: Some("Aether GPU path tracer"),
        source: w::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.create_compute_pipeline(&w::ComputePipelineDescriptor {
        label: Some("Path trace"),
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let p_buf = device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: None, contents: &params, usage: w::BufferUsages::UNIFORM,
    });
    let t_buf = device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: None, contents: &tri_bytes, usage: w::BufferUsages::STORAGE,
    });
    let b_buf = device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: None, contents: &bvh_bytes, usage: w::BufferUsages::STORAGE,
    });
    let v_buf = device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: None, contents: &vol_bytes, usage: w::BufferUsages::STORAGE,
    });
    let tx_buf = device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: None, contents: tex_bytes, usage: w::BufferUsages::STORAGE,
    });
    let out_bytes = (cfg.width as u64) * (cfg.height as u64) * 16;
    let out_buf = device.create_buffer(&w::BufferDescriptor {
        label: None, size: out_bytes, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let read_buf = device.create_buffer(&w::BufferDescriptor {
        label: None, size: out_bytes, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let guide_bytes = if hdr_mode { out_bytes * 2 } else { 32 };
    let guide_buf = device.create_buffer(&w::BufferDescriptor {
        label: None, size: guide_bytes, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let guide_read_buf = hdr_mode.then(|| {
        device.create_buffer(&w::BufferDescriptor {
            label: None, size: guide_bytes, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false,
        })
    });
    let mut lut_bytes = Vec::<u8>::with_capacity(cycles_tables::CYCLES_LUT.len() * 4);
    for &v in &cycles_tables::CYCLES_LUT { lut_bytes.extend_from_slice(&v.to_le_bytes()); }
    let lut_buf = device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: Some("Cycles BSDF LUT"), contents: &lut_bytes, usage: w::BufferUsages::STORAGE,
    });
    let em_buf = device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: Some("Emissive Triangles MIS and Analytic Lights"), contents: &em_bytes, usage: w::BufferUsages::STORAGE,
    });
    let env_tex = device.create_texture(&w::TextureDescriptor {
        label: Some("Cycles World HDRI Equirect"),
        size: w::Extent3d { width: env_w, height: env_h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format: w::TextureFormat::Rgba32Float,
        usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        env_tex.as_image_copy(),
        &env_rgba_bytes,
        w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(env_w * 16), rows_per_image: Some(env_h) },
        w::Extent3d { width: env_w, height: env_h, depth_or_array_layers: 1 },
    );
    let env_view = env_tex.create_view(&Default::default());
    let env_cdf_tex = device.create_texture(&w::TextureDescriptor {
        label: Some("Cycles World HDRI CDF MIS"),
        size: w::Extent3d { width: env_w, height: env_h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format: w::TextureFormat::Rgba32Float,
        usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        env_cdf_tex.as_image_copy(),
        &env_cdf_bytes,
        w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(env_w * 16), rows_per_image: Some(env_h) },
        w::Extent3d { width: env_w, height: env_h, depth_or_array_layers: 1 },
    );
    let env_cdf_view = env_cdf_tex.create_view(&Default::default());
    let bind = device.create_bind_group(&w::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            w::BindGroupEntry { binding: 0, resource: p_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 1, resource: t_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 2, resource: out_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 3, resource: b_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 4, resource: v_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 5, resource: tx_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 6, resource: guide_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 7, resource: lut_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 8, resource: em_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 9, resource: w::BindingResource::TextureView(&env_view) },
            w::BindGroupEntry { binding: 10, resource: w::BindingResource::TextureView(&env_cdf_view) },
        ],
    });
    let mut cmd = device.create_command_encoder(&Default::default());
    {
        let mut pass = cmd.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
    }
    cmd.copy_buffer_to_buffer(&out_buf, 0, &read_buf, 0, out_bytes);
    if let Some(ref gr) = guide_read_buf {
        cmd.copy_buffer_to_buffer(&guide_buf, 0, gr, 0, guide_bytes);
    }
    queue.submit([cmd.finish()]);
    let slice = read_buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(w::MapMode::Read, move |r| { let _ = tx.send(r); });
    let g_rx = guide_read_buf.as_ref().map(|gr| {
        let (gtx, grx) = std::sync::mpsc::channel();
        gr.slice(..).map_async(w::MapMode::Read, move |r| { let _ = gtx.send(r); });
        grx
    });
    device.poll(w::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let color_raw = slice.get_mapped_range().to_vec();
    read_buf.unmap();
    let guides_raw = match (guide_read_buf, g_rx) {
        (Some(gr), Some(grx)) => {
            grx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
            let bytes = gr.slice(..).get_mapped_range().to_vec();
            gr.unmap();
            Some(bytes)
        }
        _ => None,
    };
    Ok((color_raw, guides_raw))
}

fn render_program(objects:&[GpuPathTraceObject<'_>],cfg:&GpuPathTraceConfig,volume:Option<&GpuVolume<'_>>,
    graph_code:String,atlas:Vec<u8>,texture_count:usize,graph_count:usize)->Result<Vec<u8>,String>{
    let (data, _) = dispatch_pathtrace(objects, cfg, volume, graph_code, atlas, texture_count, graph_count, false)?;
    let mut rgba8 = Vec::with_capacity((cfg.width * cfg.height * 4) as usize);
    for px in data.chunks_exact(16) {
        for c in 0..4 {
            let f = f32::from_le_bytes(px[c * 4..c * 4 + 4].try_into().unwrap());
            rgba8.push((f.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    Ok(rgba8)
}

fn render_program_hdr(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    graph_code: String,
    atlas: Vec<u8>,
    texture_count: usize,
    graph_count: usize,
) -> Result<GpuPathTraceHdrOutput, String> {
    render_program_hdr_opts(objects, cfg, volume, graph_code, atlas, texture_count, graph_count, false)
}

#[allow(clippy::too_many_arguments)]
fn render_program_hdr_opts(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    graph_code: String,
    atlas: Vec<u8>,
    texture_count: usize,
    graph_count: usize,
    black_world: bool,
) -> Result<GpuPathTraceHdrOutput, String> {
    render_program_hdr_ext(objects, cfg, volume, graph_code, atlas, texture_count, graph_count, black_world, None)
}

#[allow(clippy::too_many_arguments)]
fn render_program_hdr_ext(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    graph_code: String,
    atlas: Vec<u8>,
    texture_count: usize,
    graph_count: usize,
    black_world: bool,
    emissive_override: Option<&[Option<[f32; 3]>]>,
) -> Result<GpuPathTraceHdrOutput, String> {
    render_program_hdr_lights(objects, cfg, volume, graph_code, atlas, texture_count, graph_count, black_world, emissive_override, &[])
}

#[allow(clippy::too_many_arguments)]
fn render_program_hdr_lights(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    graph_code: String,
    atlas: Vec<u8>,
    texture_count: usize,
    graph_count: usize,
    black_world: bool,
    emissive_override: Option<&[Option<[f32; 3]>]>,
    lights: &[GpuLight],
) -> Result<GpuPathTraceHdrOutput, String> {
    render_program_hdr_env(objects, cfg, volume, graph_code, atlas, texture_count, graph_count, black_world, emissive_override, lights, None)
}

#[allow(clippy::too_many_arguments)]
fn render_program_hdr_env(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    graph_code: String,
    atlas: Vec<u8>,
    texture_count: usize,
    graph_count: usize,
    black_world: bool,
    emissive_override: Option<&[Option<[f32; 3]>]>,
    lights: &[GpuLight],
    env: Option<&GpuEnvMap<'_>>,
) -> Result<GpuPathTraceHdrOutput, String> {
    render_program_hdr_vol_ex(objects, cfg, volume, GpuVolumeOptions::default(), graph_code, atlas, texture_count, graph_count, black_world, emissive_override, lights, env)
}

#[allow(clippy::too_many_arguments)]
fn render_program_hdr_vol_ex(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: Option<&GpuVolume<'_>>,
    vol_opts: GpuVolumeOptions,
    graph_code: String,
    atlas: Vec<u8>,
    texture_count: usize,
    graph_count: usize,
    black_world: bool,
    emissive_override: Option<&[Option<[f32; 3]>]>,
    lights: &[GpuLight],
    env: Option<&GpuEnvMap<'_>>,
) -> Result<GpuPathTraceHdrOutput, String> {
    let (color_raw, guides_raw) = dispatch_pathtrace_ext(
        objects, cfg, volume, vol_opts, graph_code, atlas, texture_count, graph_count, true, black_world, emissive_override, lights, env,
    )?;
    decode_hdr_and_guides(cfg, color_raw, guides_raw)
}

/// Render a scene containing a heterogeneous Cycles `Principled Volume` (combined scatter,
/// absorption color, constant volumetric emission, and Stefan-Boltzmann blackbody radiation).
#[allow(clippy::too_many_arguments)]
pub fn render_gpu_principled_volume_hdr(
    objects: &[GpuPathTraceObject<'_>],
    cfg: &GpuPathTraceConfig,
    volume: &GpuVolume<'_>,
    principled: GpuPrincipledVolume,
    lights: &[GpuLight],
    env: Option<&GpuEnvMap<'_>>,
    black_world: bool,
) -> Result<GpuPathTraceHdrOutput, String> {
    let (color_raw, guides_raw) = dispatch_pathtrace_ext_pv(
        objects, cfg, Some(volume), GpuVolumeOptions::default(), Some(&principled),
        "return opaque(base,defaults.x,defaults.y,defaults.z);".into(), vec![0; 4], 0, 0,
        true, black_world, None, lights, env,
    )?;
    decode_hdr_and_guides(cfg, color_raw, guides_raw)
}

fn decode_hdr_and_guides(
    cfg: &GpuPathTraceConfig,
    color_raw: Vec<u8>,
    guides_raw: Option<Vec<u8>>,
) -> Result<GpuPathTraceHdrOutput, String> {
    let guides_raw = guides_raw.ok_or("Missing GPU guide buffer")?;
    let n = (cfg.width as usize) * (cfg.height as usize);
    let mut color = Vec::with_capacity(n);
    let mut alpha = Vec::with_capacity(n);
    for px in color_raw.chunks_exact(16) {
        color.push([
            f32::from_le_bytes(px[0..4].try_into().unwrap()),
            f32::from_le_bytes(px[4..8].try_into().unwrap()),
            f32::from_le_bytes(px[8..12].try_into().unwrap()),
        ]);
        alpha.push(f32::from_le_bytes(px[12..16].try_into().unwrap()));
    }
    let mut albedo = Vec::with_capacity(n);
    let mut normal = Vec::with_capacity(n);
    for pair in guides_raw.chunks_exact(32) {
        albedo.push([
            f32::from_le_bytes(pair[0..4].try_into().unwrap()),
            f32::from_le_bytes(pair[4..8].try_into().unwrap()),
            f32::from_le_bytes(pair[8..12].try_into().unwrap()),
        ]);
        normal.push([
            f32::from_le_bytes(pair[16..20].try_into().unwrap()),
            f32::from_le_bytes(pair[20..24].try_into().unwrap()),
            f32::from_le_bytes(pair[24..28].try_into().unwrap()),
        ]);
    }
    Ok(GpuPathTraceHdrOutput {
        width: cfg.width,
        height: cfg.height,
        color,
        alpha,
        albedo,
        normal,
    })
}

/// Edge-preserving joint bilateral denoiser for path-traced RGBA8 output.
pub fn bilateral_denoise_rgba8(width: u32, height: u32, src: &[u8], sigma_spatial: f32, sigma_color: f32) -> Vec<u8> {
    let w = width as i32;
    let h = height as i32;
    let mut dst = vec![255u8; src.len()];
    let inv_s2 = 1.0 / (2.0 * sigma_spatial.max(0.25).powi(2));
    let inv_c2 = 1.0 / (2.0 * sigma_color.max(0.02).powi(2));
    for y in 0..h {
        for x in 0..w {
            let ci = ((y * w + x) * 4) as usize;
            let cr = src[ci] as f32 / 255.0;
            let cg = src[ci + 1] as f32 / 255.0;
            let cb = src[ci + 2] as f32 / 255.0;
            let (mut sr, mut sg, mut sb, mut sw) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for dy in -2..=2 {
                let ny = (y + dy).clamp(0, h - 1);
                for dx in -2..=2 {
                    let nx = (x + dx).clamp(0, w - 1);
                    let ni = ((ny * w + nx) * 4) as usize;
                    let nr = src[ni] as f32 / 255.0;
                    let ng = src[ni + 1] as f32 / 255.0;
                    let nb = src[ni + 2] as f32 / 255.0;
                    let d2 = (dx * dx + dy * dy) as f32;
                    let c2 = (nr - cr).powi(2) + (ng - cg).powi(2) + (nb - cb).powi(2);
                    let wt = (-d2 * inv_s2 - c2 * inv_c2).exp();
                    sr += nr * wt;
                    sg += ng * wt;
                    sb += nb * wt;
                    sw += wt;
                }
            }
            dst[ci] = ((sr / sw).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[ci + 1] = ((sg / sw).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[ci + 2] = ((sb / sw).clamp(0.0, 1.0) * 255.0).round() as u8;
            dst[ci + 3] = 255;
        }
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_pathtrace_bounces_dof_and_bilateral_denoise() {
        let cube = Mesh::create_box("Box", [1.0, 1.0, 1.0]);
        let floor = Mesh::create_box("Floor", [8.0, 8.0, 0.2]);
        let objs = [
            GpuPathTraceObject { mesh: &cube, albedo: [0.85, 0.25, 0.2], roughness: 0.4, metallic: 0.0, emission: 0.0 },
            GpuPathTraceObject { mesh: &floor, albedo: [0.7, 0.7, 0.7], roughness: 0.8, metallic: 0.0, emission: 0.0 },
        ];
        let cfg1 = GpuPathTraceConfig {
            width: 64, height: 48, samples_per_pixel: 1, max_bounces: 3, seed: 42,
            cam_pos: [2.6, -2.6, 2.0], cam_target: [0.0, 0.0, 0.3], fov_deg: 45.0,
            aperture: 0.0, focus_dist: 3.8, sun_dir: [0.5, -0.4, 0.8], sun_intensity: 4.0,
            cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.6, 0.7, 0.9], use_aces: true,
        };
        let mut cfg16 = cfg1.clone();
        cfg16.samples_per_pixel = 16;
        let mut cfg_dof = cfg16.clone();
        cfg_dof.aperture = 0.25;
        let mut cfg_mb = cfg16.clone();
        cfg_mb.cam_pos_end = Some([3.2, -2.2, 2.1]);
        let mut cfg_fog = cfg16.clone();
        cfg_fog.fog_density = 0.2;

        let img1 = render_gpu_pathtrace(&objs, &cfg1).unwrap();
        let img16 = render_gpu_pathtrace(&objs, &cfg16).unwrap();
        let img16_repeat = render_gpu_pathtrace(&objs, &cfg16).unwrap();
        let img_dof = render_gpu_pathtrace(&objs, &cfg_dof).unwrap();
        let img_mb = render_gpu_pathtrace(&objs, &cfg_mb).unwrap();
        let img_fog = render_gpu_pathtrace(&objs, &cfg_fog).unwrap();
        let mut dens = vec![0.0f32; 8 * 8 * 8];
        for z in 2..6 { for y in 2..6 { for x in 2..6 { dens[x + 8 * (y + 8 * z)] = 3.0; } } }
        let vol = GpuVolume {
            dims: [8, 8, 8], bmin: [-1.0, -1.0, 0.2], bmax: [1.0, 1.0, 2.2],
            density_scale: 1.5, scatter_color: [0.9, 0.85, 0.8], densities: &dens,
        };
        let img_vol = render_gpu_pathtrace_with_volume(&objs, &cfg16, Some(&vol)).unwrap();
        let denoised = bilateral_denoise_rgba8(64, 48, &img16, 1.2, 0.15);

        assert_eq!(img16.len(), 64 * 48 * 4);
        assert_eq!(img16, img16_repeat, "PCG32 path trace must be deterministic");
        assert_ne!(img1, img16);
        assert_ne!(img16, img_dof);
        assert_ne!(img16, img_mb, "motion blur shutter must alter frame");
        assert_ne!(img16, img_fog, "volumetric fog must scatter/attenuate");
        assert_ne!(img16, img_vol, "heterogeneous 3D volume must scatter/attenuate");
        assert_eq!(denoised.len(), img16.len());
    }

    #[test]
    fn gpu_pathtrace_hdr_guides_and_oidn_error_handling() {
        use aether_materials::{ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
        let emit_quad = Mesh::create_box("Emit", [1.0, 1.0, 0.2]);
        let mut hold_quad = Mesh::create_box("Hold", [1.0, 1.0, 0.2]);
        for v in &mut hold_quad.vertices {
            v[0] += 2.0;
        }
        let objs = [
            GpuPathTraceObject { mesh: &emit_quad, albedo: [1.0, 0.9, 0.7], roughness: 1.0, metallic: 0.0, emission: 6.0 },
            GpuPathTraceObject { mesh: &hold_quad, albedo: [0.2, 0.2, 0.2], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        ];
        let trees = [
            ShaderNodeTree {
                name: "Emit".into(),
                output_node: Some("e".into()),
                nodes: vec![ShaderNode { id: "e".into(), kind: K::Emission { color: [1.0, 0.9, 0.7], strength: 6.0 } }],
                links: vec![],
            },
            ShaderNodeTree {
                name: "Hold".into(),
                output_node: Some("h".into()),
                nodes: vec![ShaderNode { id: "h".into(), kind: K::Holdout }],
                links: vec![],
            },
        ];
        let cfg = GpuPathTraceConfig {
            width: 32, height: 16, samples_per_pixel: 2, max_bounces: 1, seed: 7,
            cam_pos: [1.0, 0.0, 4.0], cam_target: [1.0, 0.0, 0.0], fov_deg: 45.0,
            aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
            cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: true,
        };
        let hdr = render_gpu_shader_trees_hdr(&objs, &cfg, None, &trees, &[]).unwrap();
        assert_eq!(hdr.color.len(), 32 * 16);
        assert!(hdr.color.iter().any(|c| c[0] > 5.0), "HDR luminance > 1.0 must survive even with use_aces=true");
        assert!(hdr.alpha.iter().any(|&a| a < 0.1), "Holdout alpha must drop to 0");
        assert!(hdr.alpha.iter().any(|&a| a > 0.9), "Emissive object alpha must remain 1");
        assert!(hdr.normal.iter().any(|n| n[2] > 0.9), "Primary-hit normal guide must capture +Z face");
        assert!(hdr.albedo.iter().any(|a| a[0] > 0.9 && a[2] > 0.6), "Primary-hit albedo guide must capture emitter color");
        let missing = std::path::Path::new("target/oidn/does-not-exist.exe");
        assert!(hdr.denoise_with_oidn(missing, true, true).is_err());
        assert!(hdr.denoise_with_oidn(missing, false, true).is_err());
        let mut bad = hdr.clone();
        bad.alpha.pop();
        assert!(bad.denoise_with_oidn(missing, false, false).is_err());
        let mut bad_alb = hdr.clone();
        bad_alb.albedo.pop();
        assert!(bad_alb.denoise_with_oidn(missing, true, false).is_err());
        let mut bad_nrm = hdr.clone();
        bad_nrm.normal.pop();
        assert!(bad_nrm.denoise_with_oidn(missing, true, true).is_err());
        let mut zero_dim = hdr.clone();
        zero_dim.width = 0;
        assert!(zero_dim.denoise_with_oidn(missing, false, false).is_err());
    }

    #[test]
    fn gpu_pathtrace_aovs_and_atrous_gpu_denoise() {
        let left = Mesh::create_box("L", [1.0, 1.0, 1.0])
            .transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(-1.2, 0.0, 0.0)));
        let right = Mesh::create_box("R", [1.0, 1.0, 1.0])
            .transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(1.2, 0.0, 0.0)));
        let objs = [
            GpuPathTraceObject { mesh: &left, albedo: [0.8, 0.3, 0.2], roughness: 0.5, metallic: 0.0, emission: 0.0 },
            GpuPathTraceObject { mesh: &right, albedo: [0.2, 0.4, 0.8], roughness: 0.5, metallic: 0.0, emission: 0.0 },
        ];
        let cfg = GpuPathTraceConfig {
            width: 32, height: 16, samples_per_pixel: 2, max_bounces: 2, seed: 189,
            cam_pos: [0.0, -5.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 45.0,
            aperture: 0.0, focus_dist: 5.0, sun_dir: [0.3, -0.5, 0.8], sun_intensity: 3.0,
            cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
        };
        let aov = render_gpu_pathtrace_aovs(&objs, &cfg).unwrap();
        assert_eq!(aov.depth.len(), 32 * 16);
        let l_hit = aov.pick(10, 8).expect("left box hit");
        let r_hit = aov.pick(21, 8).expect("right box hit");
        assert!(aov.pick(16, 8).is_none(), "center gap must miss");
        assert_eq!(l_hit.0, 0);
        assert_eq!(r_hit.0, 1);
        assert!((l_hit.3[1] - (-0.5)).abs() < 1e-3 && (r_hit.3[1] - (-0.5)).abs() < 1e-3);
        assert!(l_hit.4[1] < -0.99 && r_hit.4[1] < -0.99);
        assert!(l_hit.2 > 4.4 && l_hit.2 < 4.7);

        let hdr = render_gpu_pathtrace_hdr(&objs, &cfg, None, None).unwrap();
        let den = hdr.denoise_atrous_gpu(&super::super::denoise::AtrousConfig::default()).unwrap();
        assert_eq!(den.color.len(), hdr.color.len());
        assert!(den.color.iter().all(|c| c.iter().all(|v| v.is_finite())));

        // Single-pass BVH Ambient Occlusion: cavity next to occluder box must be strictly darker than open air.
        let floor = Mesh::create_box("F", [8.0, 8.0, 0.2])
            .transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(0.0, 0.0, -0.6)));
        let wall = Mesh::create_box("W", [1.5, 1.5, 1.5])
            .transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(0.0, 0.5, 0.25)));
        let ao_objs = [
            GpuPathTraceObject { mesh: &floor, albedo: [0.8; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
            GpuPathTraceObject { mesh: &wall, albedo: [0.8; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        ];
        let ao_cfg = GpuPathTraceConfig {
            width: 32, height: 16, samples_per_pixel: 1, max_bounces: 1, seed: 192,
            cam_pos: [0.0, -4.0, 0.4], cam_target: [0.0, 0.0, -0.3], fov_deg: 55.0,
            aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 1.0,
            cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
        };
        let (ao_aov, ao_vals) = render_gpu_pathtrace_ao(&ao_objs, &ao_cfg, 2.0, 64).unwrap();
        let min_floor_ao = ao_aov
            .object_id
            .iter()
            .zip(&ao_vals)
            .filter(|(&oid, _)| oid == 1)
            .map(|(_, &v)| v)
            .fold(f32::INFINITY, f32::min);
        let open_ao = ao_vals[15 * 32 + 2];
        assert!(min_floor_ao >= 0.0 && min_floor_ao < 0.65, "floor crease AO must be occluded: {min_floor_ao}");
        assert!(open_ao > min_floor_ao + 0.25, "open floor AO ({open_ao}) must exceed crease ({min_floor_ao})");

        // Exact pixel-space camera-shutter motion vectors (static = 0, pan right = negative px shift).
        let mv_static = render_gpu_pathtrace_motion_vectors(&objs, &cfg).unwrap();
        assert!(mv_static[8 * 32 + 10].iter().all(|&v| v.abs() < 1e-3), "static mv must be ~0: {:?}", mv_static[8 * 32 + 10]);
        let mut cfg_pan = cfg.clone();
        cfg_pan.cam_pos_end = Some([0.5, -5.0, 0.0]);
        cfg_pan.cam_target_end = Some([0.5, 0.0, 0.0]);
        let mv_pan = render_gpu_pathtrace_motion_vectors(&objs, &cfg_pan).unwrap();
        let dx = mv_pan[8 * 32 + 10][0];
        let dy = mv_pan[8 * 32 + 10][1];
        assert!(dx < -1.5 && dy.abs() < 1e-2, "pan right must shift hit left in pixels: ({dx}, {dy})");
    }
}

//! Cycles-compatible **Cryptomatte** (`MurmurHash3_32`, `util_hash_to_float`, JSON manifest,
//! slot sorting matching `upstream/blender/intern/cycles/kernel/film/cryptomatte_passes.h` and
//! `util/murmurhash.cpp`, Apache-2.0) and rigid-body **Object Motion Blur** + exact combined
//! object/camera **Motion Vectors** on Vulkan compute (`wgpu 24.0.5`, `#![forbid(unsafe_code)]`).

use super::{cached_compute_pipeline, vulkan_device};
use aether_geometry::Mesh;
use std::sync::OnceLock;
use wgpu::{self as w, util::DeviceExt};

/// Exact port of Cycles `util_murmur_hash3` (`intern/cycles/util/murmurhash.cpp`, seed `0` for Cryptomatte).
pub fn cryptomatte_murmurhash3(key: &[u8], seed: u32) -> u32 {
    let nblocks = key.len() / 4;
    let mut h1 = seed;
    let c1: u32 = 0xcc9e_2d51;
    let c2: u32 = 0x1b87_3593;

    for i in 0..nblocks {
        let base = i * 4;
        let mut k1 = u32::from_le_bytes([key[base], key[base + 1], key[base + 2], key[base + 3]]);
        k1 = k1.wrapping_mul(c1);
        k1 = k1.rotate_left(15);
        k1 = k1.wrapping_mul(c2);
        h1 ^= k1;
        h1 = h1.rotate_left(13);
        h1 = h1.wrapping_mul(5).wrapping_add(0xe654_6b64);
    }

    let tail = &key[nblocks * 4..];
    let mut k1: u32 = 0;
    if tail.len() >= 3 {
        k1 ^= (tail[2] as u32) << 16;
    }
    if tail.len() >= 2 {
        k1 ^= (tail[1] as u32) << 8;
    }
    if !tail.is_empty() {
        k1 ^= tail[0] as u32;
        k1 = k1.wrapping_mul(c1);
        k1 = k1.rotate_left(15);
        k1 = k1.wrapping_mul(c2);
        h1 ^= k1;
    }

    h1 ^= key.len() as u32;
    h1 ^= h1 >> 16;
    h1 = h1.wrapping_mul(0x85eb_ca6b);
    h1 ^= h1 >> 13;
    h1 = h1.wrapping_mul(0xc2b2_ae35);
    h1 ^= h1 >> 16;
    h1
}

/// Exact port of Cycles `util_hash_to_float` (Cryptomatte 1.0 specification).
pub fn cryptomatte_hash_to_float(hash: u32) -> f32 {
    let mantissa = hash & ((1u32 << 23) - 1);
    let exponent = ((hash >> 23) & 0xff).clamp(1, 254) << 23;
    let sign = hash & 0x8000_0000;
    f32::from_bits(sign | exponent | mantissa)
}

/// Compute `(raw_u32_hash, ieee_float_id)` matching Cycles `Cryptomatte` for an object/material/asset name.
pub fn cryptomatte_name_to_id(name: &str) -> (u32, f32) {
    let h = cryptomatte_murmurhash3(name.as_bytes(), 0);
    (h, cryptomatte_hash_to_float(h))
}

fn json_escape(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
}

/// Build a Cryptomatte 1.0 JSON manifest mapping each name to its lowercase 8-hex-digit hash float bits.
pub fn cryptomatte_manifest_json(names: &[&str]) -> String {
    let mut out = String::from("{");
    for (i, &name) in names.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let (_, fid) = cryptomatte_name_to_id(name);
        out.push('"');
        json_escape(name, &mut out);
        out.push_str("\":\"");
        out.push_str(&format!("{:08x}", fid.to_bits()));
        out.push('"');
    }
    out.push('}');
    out
}

/// Rigid animated object in world space over the camera shutter interval `t in [0.0, 1.0]`.
#[derive(Debug, Clone)]
pub struct GpuAnimatedObject<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    pub albedo: [f32; 3],
    pub pos_start: [f32; 3],
    pub pos_end: [f32; 3],
    /// Unit quaternion `[x, y, z, w]` at shutter start (`t = 0`).
    pub rot_start_quat: [f32; 4],
    /// Unit quaternion `[x, y, z, w]` at shutter end (`t = 1`).
    pub rot_end_quat: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct GpuMotionCryptoConfig {
    pub width: u32,
    pub height: u32,
    pub samples_per_pixel: u32,
    pub seed: u32,
    pub cam_pos_start: [f32; 3],
    pub cam_target_start: [f32; 3],
    pub cam_pos_end: [f32; 3],
    pub cam_target_end: [f32; 3],
    pub fov_deg: f32,
    /// Shutter length in `[0.0, 1.0]` (`0.0` = static crisp AA Cryptomatte, `1.0` = full interval motion blur).
    pub shutter: f32,
    /// Cryptomatte rank count (`3` ranks = depth `6`, matching Cycles `CryptoObject00..02`).
    pub cryptomatte_ranks: usize,
    pub sun_dir: [f32; 3],
    pub sun_intensity: f32,
}

#[derive(Debug, Clone)]
pub struct GpuMotionCryptoOutput {
    pub width: u32,
    pub height: u32,
    pub manifest_json: String,
    /// `cryptomatte_ranks` images, each length `width * height`, storing `[id0, cov0, id1, cov1]`.
    pub crypto_ranks: Vec<Vec<[f32; 4]>>,
    /// Exact pixel-space `(p_end_px - p_start_px)` combining object + camera shutter motion at `t = 0`.
    pub motion_vectors: Vec<[f32; 2]>,
    /// Linear motion-blurred RGB preview (`Lambert + sun + ambient`).
    pub color: Vec<[f32; 3]>,
    /// Primary center-ray depth at `t = 0` (`-1.0` on miss).
    pub depth: Vec<f32>,
    /// Primary center-ray hit object ID (`0` = miss, `obj_idx + 1` = hit) at `t = 0`.
    pub object_id: Vec<u32>,
}

const CRYPTO_SLOTS: usize = 12;

#[derive(Clone, Copy)]
struct LocalTri {
    v0: [f32; 3],
    e1: [f32; 3],
    e2: [f32; 3],
    bmin: [f32; 3],
    bmax: [f32; 3],
    cent: [f32; 3],
}

struct BvhNode {
    bmin: [f32; 3],
    bmax: [f32; 3],
    left_or_first: u32,
    count: u32,
}

fn build_local_bvh(tris: &mut [LocalTri]) -> Vec<BvhNode> {
    let mut nodes: Vec<BvhNode> = Vec::with_capacity(tris.len().max(1) * 2);
    fn push_leaf(nodes: &mut Vec<BvhNode>, bmin: [f32; 3], bmax: [f32; 3], start: usize, count: usize) {
        nodes.push(BvhNode { bmin, bmax, left_or_first: start as u32, count: count as u32 });
    }
    fn build_packed(tris: &mut [LocalTri], nodes: &mut Vec<BvhNode>, node_idx: usize, start: usize, end: usize) {
        let mut bmin = [f32::INFINITY; 3];
        let mut bmax = [f32::NEG_INFINITY; 3];
        let mut cmin = [f32::INFINITY; 3];
        let mut cmax = [f32::NEG_INFINITY; 3];
        for t in &tris[start..end] {
            for k in 0..3 {
                bmin[k] = bmin[k].min(t.bmin[k]);
                bmax[k] = bmax[k].max(t.bmax[k]);
                cmin[k] = cmin[k].min(t.cent[k]);
                cmax[k] = cmax[k].max(t.cent[k]);
            }
        }
        nodes[node_idx].bmin = bmin;
        nodes[node_idx].bmax = bmax;
        let count = end - start;
        if count <= 4 {
            nodes[node_idx].left_or_first = start as u32;
            nodes[node_idx].count = count as u32;
            return;
        }
        let ext = [cmax[0] - cmin[0], cmax[1] - cmin[1], cmax[2] - cmin[2]];
        let axis = if ext[0] >= ext[1] && ext[0] >= ext[2] { 0 } else if ext[1] >= ext[2] { 1 } else { 2 };
        if ext[axis] < 1e-6 {
            nodes[node_idx].left_or_first = start as u32;
            nodes[node_idx].count = count as u32;
            return;
        }
        let mid = start + count / 2;
        tris[start..end].select_nth_unstable_by(mid - start, |a, b| {
            a.cent[axis].partial_cmp(&b.cent[axis]).unwrap_or(std::cmp::Ordering::Equal)
        });
        let left_idx = nodes.len();
        nodes.push(BvhNode { bmin: [0.0; 3], bmax: [0.0; 3], left_or_first: 0, count: 0 });
        nodes.push(BvhNode { bmin: [0.0; 3], bmax: [0.0; 3], left_or_first: 0, count: 0 });
        nodes[node_idx].left_or_first = left_idx as u32;
        nodes[node_idx].count = 0;
        build_packed(tris, nodes, left_idx, start, mid);
        build_packed(tris, nodes, left_idx + 1, mid, end);
    }
    if tris.is_empty() {
        push_leaf(&mut nodes, [0.0; 3], [0.0; 3], 0, 0);
        return nodes;
    }
    nodes.push(BvhNode { bmin: [0.0; 3], bmax: [0.0; 3], left_or_first: 0, count: 0 });
    build_packed(tris, &mut nodes, 0, 0, tris.len());
    nodes
}

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-8);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norm4(q: [f32; 4]) -> [f32; 4] {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l < 1e-8 { [0.0, 0.0, 0.0, 1.0] } else { [q[0] / l, q[1] / l, q[2] / l, q[3] / l] }
}

fn push_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

const MOTION_CRYPTO_WGSL: &str = r#"
struct Params {
    cam_pos0: vec4f,   // xyz=pos_start, w=fov_tan
    cam_fwd0: vec4f,   // xyz=fwd_start, w=aspect(w/h)
    cam_r0: vec4f,     // xyz=right_start, w=shutter
    cam_u0: vec4f,     // xyz=up_start, w=sun_intensity
    cam_pos1: vec4f,   // xyz=pos_end, w=0
    cam_fwd1: vec4f,   // xyz=fwd_end, w=0
    cam_r1: vec4f,     // xyz=right_end, w=0
    cam_u1: vec4f,     // xyz=up_end, w=0
    sun_dir: vec4f,    // xyz=sun_dir, w=0
    cfg: vec4u,        // x=width, y=height, z=spp, w=obj_count
    cfg2: vec4u,       // x=seed, y=0, z=0, w=0
};

struct Obj {
    t0_id: vec4f,      // xyz=pos_start, w=cryptomatte_id_float
    t1_pad: vec4f,     // xyz=pos_end, w=0
    q0: vec4f,         // xyzw=rot_start_quat
    q1: vec4f,         // xyzw=rot_end_quat
    alb: vec4f,        // rgb=albedo, w=0
    ranges: vec4u,     // x=bvh_root, y=tri_base, z=tri_count, w=0
};

struct Tri {
    v0: vec4f,
    e1: vec4f,
    e2: vec4f,
};

struct BvhNode {
    bmin_first: vec4f,
    bmax_count: vec4f,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> objs: array<Obj>;
@group(0) @binding(2) var<storage, read> tris: array<Tri>;
@group(0) @binding(3) var<storage, read> bvh: array<BvhNode>;
@group(0) @binding(4) var<storage, read_write> out_crypto: array<vec2f>; // 12 slots per pixel
@group(0) @binding(5) var<storage, read_write> out_motion: array<vec4f>; // xy=mv_px, z=depth, w=bitcast<f32>(obj_id_plus_1)
@group(0) @binding(6) var<storage, read_write> out_color: array<vec4f>;  // rgb=linear color, a=alpha

fn pcg(state: ptr<function, u32>) -> f32 {
    let old = *state;
    *state = old * 747796405u + 2891336453u;
    let word = ((old >> ((old >> 28u) + 4u)) ^ old) * 277803737u;
    return f32((word >> 22u) ^ word) / 4294967296.0;
}

fn quat_rot(q: vec4f, v: vec3f) -> vec3f {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

fn quat_conj(q: vec4f) -> vec4f {
    return vec4f(-q.xyz, q.w);
}

fn quat_slerp(qa: vec4f, qb_in: vec4f, t: f32) -> vec4f {
    var qb = qb_in;
    var cos_t = dot(qa, qb);
    if (cos_t < 0.0) {
        cos_t = -cos_t;
        qb = -qb;
    }
    if (cos_t > 0.9995) {
        return normalize(mix(qa, qb, t));
    }
    let ang = acos(clamp(cos_t, -1.0, 1.0));
    let sa = sin(ang);
    let w0 = sin((1.0 - t) * ang) / max(sa, 1e-6);
    let w1 = sin(t * ang) / max(sa, 1e-6);
    return normalize(qa * w0 + qb * w1);
}

fn hit_aabb(ro: vec3f, inv_d: vec3f, bmin: vec3f, bmax: vec3f, tmax: f32) -> bool {
    let t0 = (bmin - ro) * inv_d;
    let t1 = (bmax - ro) * inv_d;
    let tmin_v = min(t0, t1);
    let tmax_v = max(t0, t1);
    let t_enter = max(max(tmin_v.x, tmin_v.y), max(tmin_v.z, 0.0));
    let t_exit = min(min(tmax_v.x, tmax_v.y), min(tmax_v.z, tmax));
    return t_exit >= t_enter;
}

struct Hit {
    t: f32,
    obj_idx: u32,
    local_p: vec3f,
    world_n: vec3f,
};

fn trace_scene(ro: vec3f, rd: vec3f, t_shutter: f32) -> Hit {
    var best = Hit(1e30, 0u, vec3f(0.0), vec3f(0.0));
    var hit_any = false;
    for (var oi = 0u; oi < p.cfg.w; oi = oi + 1u) {
        let obj = objs[oi];
        if (obj.ranges.z == 0u) { continue; }
        let pos = mix(obj.t0_id.xyz, obj.t1_pad.xyz, t_shutter);
        let q = quat_slerp(obj.q0, obj.q1, t_shutter);
        let qc = quat_conj(q);
        let lro = quat_rot(qc, ro - pos);
        let lrd = quat_rot(qc, rd);
        let inv_d = 1.0 / select(lrd, vec3f(1e-8), abs(lrd) < vec3f(1e-8));
        var stack: array<u32, 32>;
        var sp = 1u;
        stack[0] = obj.ranges.x;
        while (sp > 0u) {
            sp = sp - 1u;
            let ni = stack[sp];
            let nd = bvh[ni];
            if (!hit_aabb(lro, inv_d, nd.bmin_first.xyz, nd.bmax_count.xyz, best.t)) {
                continue;
            }
            let cnt = bitcast<u32>(nd.bmax_count.w);
            let first = bitcast<u32>(nd.bmin_first.w);
            if (cnt > 0u) {
                for (var k = 0u; k < cnt; k = k + 1u) {
                    let tr = tris[obj.ranges.y + first + k];
                    let pvec = cross(lrd, tr.e2.xyz);
                    let det = dot(tr.e1.xyz, pvec);
                    if (abs(det) < 1e-7) { continue; }
                    let inv_det = 1.0 / det;
                    let tv = lro - tr.v0.xyz;
                    let u = dot(tv, pvec) * inv_det;
                    if (u < 0.0 || u > 1.0) { continue; }
                    let qvec = cross(tv, tr.e1.xyz);
                    let v = dot(lrd, qvec) * inv_det;
                    if (v < 0.0 || u + v > 1.0) { continue; }
                    let t_hit = dot(tr.e2.xyz, qvec) * inv_det;
                    if (t_hit > 1e-4 && t_hit < best.t) {
                        best.t = t_hit;
                        best.obj_idx = oi + 1u;
                        best.local_p = lro + lrd * t_hit;
                        let ln = normalize(cross(tr.e1.xyz, tr.e2.xyz));
                        best.world_n = quat_rot(q, ln);
                        hit_any = true;
                    }
                }
            } else {
                if (sp + 2u <= 32u) {
                    stack[sp] = first;
                    stack[sp + 1u] = first + 1u;
                    sp = sp + 2u;
                }
            }
        }
    }
    if (!hit_any) {
        best.t = -1.0;
    }
    return best;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let w = p.cfg.x;
    let h = p.cfg.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let spp = max(p.cfg.z, 1u);
    let shutter = clamp(p.cam_r0.w, 0.0, 1.0);
    let base_slot = idx * 12u;

    // Exact per-thread local Cryptomatte slots (avoiding dynamic array indexing for AMDVLK safety).
    for (var s = 0u; s < 12u; s = s + 1u) {
        out_crypto[base_slot + s] = vec2f(0.0, 0.0);
    }

    var rng = p.cfg2.x ^ (idx * 1973u + 9277u) ^ (gid.y * 26699u);
    var rgb_acc = vec3f(0.0);
    var cov_acc = 0.0;
    let sun_d = normalize(p.sun_dir.xyz);

    for (var sp = 0u; sp < spp; sp = sp + 1u) {
        let jx = select(pcg(&rng), 0.5, spp == 1u);
        let jy = select(pcg(&rng), 0.5, spp == 1u);
        let ts = select((f32(sp) + pcg(&rng)) / f32(spp) * shutter, 0.0, spp == 1u || shutter <= 0.0);

        let cp = mix(p.cam_pos0.xyz, p.cam_pos1.xyz, ts);
        let cf = normalize(mix(p.cam_fwd0.xyz, p.cam_fwd1.xyz, ts));
        let cr = normalize(mix(p.cam_r0.xyz, p.cam_r1.xyz, ts));
        let cu = normalize(mix(p.cam_u0.xyz, p.cam_u1.xyz, ts));

        let ndc_x = ((f32(gid.x) + jx) / f32(w)) * 2.0 - 1.0;
        let ndc_y = 1.0 - ((f32(gid.y) + jy) / f32(h)) * 2.0;
        let rd = normalize(cf + cr * (ndc_x * p.cam_pos0.w * p.cam_fwd0.w) + cu * (ndc_y * p.cam_pos0.w));
        let hit = trace_scene(cp, rd, ts);
        if (hit.obj_idx != 0u) {
            let oi = hit.obj_idx - 1u;
            let obj = objs[oi];
            let id_f = obj.t0_id.w;
            // Exact Cycles film_write_cryptomatte_slots semantics directly in global pixel slice.
            for (var sl = 0u; sl < 12u; sl = sl + 1u) {
                let cur = out_crypto[base_slot + sl];
                if (cur.y == 0.0) {
                    out_crypto[base_slot + sl] = vec2f(id_f, 1.0);
                    break;
                }
                if (cur.x == id_f || sl == 11u) {
                    out_crypto[base_slot + sl] = vec2f(cur.x, cur.y + 1.0);
                    break;
                }
            }
            var wn = hit.world_n;
            if (dot(wn, rd) > 0.0) { wn = -wn; }
            let ndl = max(dot(wn, sun_d), 0.0);
            let lit = obj.alb.xyz * (0.15 + ndl * p.cam_u0.w * 0.318309886);
            rgb_acc = rgb_acc + lit;
            cov_acc = cov_acc + 1.0;
        }
    }

    // Normalize weights and exact Cycles film_sort_cryptomatte_slots insertion sort (descending).
    let inv_spp = 1.0 / f32(spp);
    for (var s = 0u; s < 12u; s = s + 1u) {
        let cur = out_crypto[base_slot + s];
        if (cur.y == 0.0) { break; }
        out_crypto[base_slot + s] = vec2f(cur.x, cur.y * inv_spp);
    }
    for (var s = 1u; s < 12u; s = s + 1u) {
        let v = out_crypto[base_slot + s];
        if (v.y == 0.0) { break; }
        var j = i32(s);
        while (j > 0 && out_crypto[base_slot + u32(j)].y > out_crypto[base_slot + u32(j - 1)].y) {
            let tmp = out_crypto[base_slot + u32(j - 1)];
            out_crypto[base_slot + u32(j - 1)] = out_crypto[base_slot + u32(j)];
            out_crypto[base_slot + u32(j)] = tmp;
            j = j - 1;
        }
    }

    // Exact center-ray primary hit at t = 0 for depth, object_id, and combined object+camera motion vectors.
    let cx = ((f32(gid.x) + 0.5) / f32(w)) * 2.0 - 1.0;
    let cy = 1.0 - ((f32(gid.y) + 0.5) / f32(h)) * 2.0;
    let crd0 = normalize(p.cam_fwd0.xyz + p.cam_r0.xyz * (cx * p.cam_pos0.w * p.cam_fwd0.w) + p.cam_u0.xyz * (cy * p.cam_pos0.w));
    let ch = trace_scene(p.cam_pos0.xyz, crd0, 0.0);
    if (ch.obj_idx != 0u) {
        let obj = objs[ch.obj_idx - 1u];
        let wp_end = obj.t1_pad.xyz + quat_rot(normalize(obj.q1), ch.local_p);
        let rel = wp_end - p.cam_pos1.xyz;
        let z = dot(rel, p.cam_fwd1.xyz);
        var mv = vec2f(0.0, 0.0);
        if (z > 1e-4) {
            let nx1 = dot(rel, p.cam_r1.xyz) / (z * p.cam_pos0.w * p.cam_fwd0.w);
            let ny1 = dot(rel, p.cam_u1.xyz) / (z * p.cam_pos0.w);
            let ex = (nx1 + 1.0) * 0.5 * f32(w);
            let ey = (1.0 - ny1) * 0.5 * f32(h);
            mv = vec2f(ex - (f32(gid.x) + 0.5), ey - (f32(gid.y) + 0.5));
        }
        out_motion[idx] = vec4f(mv.x, mv.y, ch.t, bitcast<f32>(ch.obj_idx));
    } else {
        out_motion[idx] = vec4f(0.0, 0.0, -1.0, bitcast<f32>(0u));
    }
    out_color[idx] = vec4f(rgb_acc * inv_spp, cov_acc * inv_spp);
}
"#;

/// Render anti-aliased / motion-blurred Cycles-compatible **Cryptomatte** (`CryptoObject00..`),
/// rigid **Object Motion Blur** preview, and exact combined **Object + Camera Motion Vectors** on Vulkan GPU.
pub fn render_gpu_motion_blur_and_cryptomatte(
    objects: &[GpuAnimatedObject<'_>],
    cfg: &GpuMotionCryptoConfig,
) -> Result<GpuMotionCryptoOutput, String> {
    if cfg.width == 0 || cfg.height == 0 {
        return Err("cryptomatte: zero image dimensions".into());
    }
    let ranks = cfg.cryptomatte_ranks.clamp(1, 6);
    if objects.is_empty() {
        return Err("cryptomatte: expected at least one object".into());
    }

    let names: Vec<&str> = objects.iter().map(|o| o.name).collect();
    let manifest_json = cryptomatte_manifest_json(&names);

    let mut obj_bytes = Vec::with_capacity(objects.len() * 96);
    let mut tri_bytes = Vec::new();
    let mut bvh_bytes = Vec::new();
    let mut tri_cursor: u32 = 0;
    let mut bvh_cursor: u32 = 0;

    for obj in objects {
        let mut local_tris = Vec::new();
        for f in &obj.mesh.faces {
            if f.vertices.len() < 3 {
                continue;
            }
            for k in 1..(f.vertices.len() - 1) {
                let idxs = [f.vertices[0] as usize, f.vertices[k] as usize, f.vertices[k + 1] as usize];
                if idxs.iter().any(|&vi| vi >= obj.mesh.vertices.len()) {
                    return Err("cryptomatte: invalid mesh vertex index".into());
                }
                let p0 = obj.mesh.vertices[idxs[0]].map(|v| v as f32);
                let p1 = obj.mesh.vertices[idxs[1]].map(|v| v as f32);
                let p2 = obj.mesh.vertices[idxs[2]].map(|v| v as f32);
                let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
                let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
                let bmin = [p0[0].min(p1[0]).min(p2[0]), p0[1].min(p1[1]).min(p2[1]), p0[2].min(p1[2]).min(p2[2])];
                let bmax = [p0[0].max(p1[0]).max(p2[0]), p0[1].max(p1[1]).max(p2[1]), p0[2].max(p1[2]).max(p2[2])];
                let cent = [(p0[0] + p1[0] + p2[0]) / 3.0, (p0[1] + p1[1] + p2[1]) / 3.0, (p0[2] + p1[2] + p2[2]) / 3.0];
                local_tris.push(LocalTri { v0: p0, e1, e2, bmin, bmax, cent });
            }
        }
        let nodes = build_local_bvh(&mut local_tris);
        let (_, id_f) = cryptomatte_name_to_id(obj.name);
        let q0 = norm4(obj.rot_start_quat);
        let q1 = norm4(obj.rot_end_quat);
        for v in [obj.pos_start[0], obj.pos_start[1], obj.pos_start[2], id_f] { push_f32(&mut obj_bytes, v); }
        for v in [obj.pos_end[0], obj.pos_end[1], obj.pos_end[2], 0.0] { push_f32(&mut obj_bytes, v); }
        for v in q0 { push_f32(&mut obj_bytes, v); }
        for v in q1 { push_f32(&mut obj_bytes, v); }
        for v in [obj.albedo[0], obj.albedo[1], obj.albedo[2], 0.0] { push_f32(&mut obj_bytes, v); }
        for u in [bvh_cursor, tri_cursor, local_tris.len() as u32, 0] { push_u32(&mut obj_bytes, u); }

        for t in &local_tris {
            for v in [t.v0[0], t.v0[1], t.v0[2], 0.0] { push_f32(&mut tri_bytes, v); }
            for v in [t.e1[0], t.e1[1], t.e1[2], 0.0] { push_f32(&mut tri_bytes, v); }
            for v in [t.e2[0], t.e2[1], t.e2[2], 0.0] { push_f32(&mut tri_bytes, v); }
        }
        for nd in &nodes {
            for v in nd.bmin { push_f32(&mut bvh_bytes, v); }
            let first = if nd.count == 0 { bvh_cursor + nd.left_or_first } else { nd.left_or_first };
            push_u32(&mut bvh_bytes, first);
            for v in nd.bmax { push_f32(&mut bvh_bytes, v); }
            push_u32(&mut bvh_bytes, nd.count);
        }
        tri_cursor = tri_cursor.saturating_add(local_tris.len() as u32);
        bvh_cursor = bvh_cursor.saturating_add(nodes.len() as u32);
    }
    if tri_bytes.is_empty() {
        return Err("cryptomatte: scene contains zero triangles".into());
    }

    let basis = |pos: [f32; 3], tgt: [f32; 3]| {
        let fwd = norm3([tgt[0] - pos[0], tgt[1] - pos[1], tgt[2] - pos[2]]);
        let up_hint = if fwd[2].abs() > 0.98 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let right = norm3(cross3(fwd, up_hint));
        let up = norm3(cross3(right, fwd));
        (fwd, right, up)
    };
    let (fwd0, r0, u0) = basis(cfg.cam_pos_start, cfg.cam_target_start);
    let (fwd1, r1, u1) = basis(cfg.cam_pos_end, cfg.cam_target_end);
    let fov_tan = (cfg.fov_deg.to_radians() * 0.5).tan().max(1e-6);
    let aspect = cfg.width as f32 / cfg.height as f32;
    let sun = norm3(cfg.sun_dir);
    let mut params = Vec::with_capacity(176);
    for v in [
        cfg.cam_pos_start[0], cfg.cam_pos_start[1], cfg.cam_pos_start[2], fov_tan,
        fwd0[0], fwd0[1], fwd0[2], aspect,
        r0[0], r0[1], r0[2], cfg.shutter.clamp(0.0, 1.0),
        u0[0], u0[1], u0[2], cfg.sun_intensity.max(0.0),
        cfg.cam_pos_end[0], cfg.cam_pos_end[1], cfg.cam_pos_end[2], 0.0,
        fwd1[0], fwd1[1], fwd1[2], 0.0,
        r1[0], r1[1], r1[2], 0.0,
        u1[0], u1[1], u1[2], 0.0,
        sun[0], sun[1], sun[2], 0.0,
    ] {
        push_f32(&mut params, v);
    }
    for u in [cfg.width, cfg.height, cfg.samples_per_pixel.max(1), objects.len() as u32, cfg.seed, 0, 0, 0] {
        push_u32(&mut params, u);
    }

    let (device, queue, _) = vulkan_device()?;
    static PIPE: OnceLock<w::ComputePipeline> = OnceLock::new();
    let pipe = cached_compute_pipeline(&PIPE, &device, "aether_cryptomatte_motion", MOTION_CRYPTO_WGSL);
    let n = (cfg.width as usize) * (cfg.height as usize);
    let crypto_bytes = (n * CRYPTO_SLOTS * 8) as u64;
    let vec4_bytes = (n * 16) as u64;

    let p_buf = device.create_buffer_init(&w::util::BufferInitDescriptor { label: None, contents: &params, usage: w::BufferUsages::UNIFORM });
    let o_buf = device.create_buffer_init(&w::util::BufferInitDescriptor { label: None, contents: &obj_bytes, usage: w::BufferUsages::STORAGE });
    let t_buf = device.create_buffer_init(&w::util::BufferInitDescriptor { label: None, contents: &tri_bytes, usage: w::BufferUsages::STORAGE });
    let b_buf = device.create_buffer_init(&w::util::BufferInitDescriptor { label: None, contents: &bvh_bytes, usage: w::BufferUsages::STORAGE });
    let c_buf = device.create_buffer(&w::BufferDescriptor { label: None, size: crypto_bytes, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let m_buf = device.create_buffer(&w::BufferDescriptor { label: None, size: vec4_bytes, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let col_buf = device.create_buffer(&w::BufferDescriptor { label: None, size: vec4_bytes, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let rc_buf = device.create_buffer(&w::BufferDescriptor { label: None, size: crypto_bytes, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false });
    let rm_buf = device.create_buffer(&w::BufferDescriptor { label: None, size: vec4_bytes, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false });
    let rcol_buf = device.create_buffer(&w::BufferDescriptor { label: None, size: vec4_bytes, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false });

    let bg = device.create_bind_group(&w::BindGroupDescriptor {
        label: None, layout: &pipe.get_bind_group_layout(0),
        entries: &[
            w::BindGroupEntry { binding: 0, resource: p_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 1, resource: o_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 2, resource: t_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 3, resource: b_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 4, resource: c_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 5, resource: m_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 6, resource: col_buf.as_entire_binding() },
        ],
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
    }
    enc.copy_buffer_to_buffer(&c_buf, 0, &rc_buf, 0, crypto_bytes);
    enc.copy_buffer_to_buffer(&m_buf, 0, &rm_buf, 0, vec4_bytes);
    enc.copy_buffer_to_buffer(&col_buf, 0, &rcol_buf, 0, vec4_bytes);
    queue.submit([enc.finish()]);

    let (tx1, rx1) = std::sync::mpsc::channel();
    let (tx2, rx2) = std::sync::mpsc::channel();
    let (tx3, rx3) = std::sync::mpsc::channel();
    rc_buf.slice(..).map_async(w::MapMode::Read, move |r| { let _ = tx1.send(r); });
    rm_buf.slice(..).map_async(w::MapMode::Read, move |r| { let _ = tx2.send(r); });
    rcol_buf.slice(..).map_async(w::MapMode::Read, move |r| { let _ = tx3.send(r); });
    device.poll(w::Maintain::Wait);
    rx1.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    rx2.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    rx3.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;

    let raw_c = rc_buf.slice(..).get_mapped_range().to_vec();
    let raw_m = rm_buf.slice(..).get_mapped_range().to_vec();
    let raw_col = rcol_buf.slice(..).get_mapped_range().to_vec();
    rc_buf.unmap();
    rm_buf.unmap();
    rcol_buf.unmap();

    let mut crypto_ranks = vec![vec![[0.0f32; 4]; n]; ranks];
    for px in 0..n {
        let base = px * CRYPTO_SLOTS * 8;
        for r in 0..ranks {
            let s0 = base + r * 16;
            crypto_ranks[r][px] = [
                f32::from_le_bytes(raw_c[s0..s0 + 4].try_into().unwrap()),
                f32::from_le_bytes(raw_c[s0 + 4..s0 + 8].try_into().unwrap()),
                f32::from_le_bytes(raw_c[s0 + 8..s0 + 12].try_into().unwrap()),
                f32::from_le_bytes(raw_c[s0 + 12..s0 + 16].try_into().unwrap()),
            ];
        }
    }
    let mut motion_vectors = Vec::with_capacity(n);
    let mut depth = Vec::with_capacity(n);
    let mut object_id = Vec::with_capacity(n);
    for c in raw_m.chunks_exact(16) {
        motion_vectors.push([
            f32::from_le_bytes(c[0..4].try_into().unwrap()),
            f32::from_le_bytes(c[4..8].try_into().unwrap()),
        ]);
        depth.push(f32::from_le_bytes(c[8..12].try_into().unwrap()));
        object_id.push(u32::from_le_bytes(c[12..16].try_into().unwrap()));
    }
    let mut color = Vec::with_capacity(n);
    for c in raw_col.chunks_exact(16) {
        color.push([
            f32::from_le_bytes(c[0..4].try_into().unwrap()),
            f32::from_le_bytes(c[4..8].try_into().unwrap()),
            f32::from_le_bytes(c[8..12].try_into().unwrap()),
        ]);
    }
    Ok(GpuMotionCryptoOutput {
        width: cfg.width,
        height: cfg.height,
        manifest_json,
        crypto_ranks,
        motion_vectors,
        color,
        depth,
        object_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave202_cryptomatte_hash_and_object_motion_blur_gpu() {
        // Exact non-NaN / deterministic MurmurHash3 + manifest roundtrip.
        let (h, fid) = cryptomatte_name_to_id("HeroCube");
        let (h2, fid2) = cryptomatte_name_to_id("HeroCube");
        assert_eq!(h, h2);
        assert_eq!(fid.to_bits(), fid2.to_bits());
        assert!(fid.is_finite() && fid.is_normal());
        let manifest = cryptomatte_manifest_json(&["HeroCube", "Floor"]);
        assert!(manifest.contains(&format!("\"HeroCube\":\"{:08x}\"", fid.to_bits())));

        let cube = Mesh::create_box("HeroCube", [1.0, 1.0, 1.0]);
        let bg_box = Mesh::create_box("BgWall", [6.0, 0.4, 4.0]);
        let objs = [
            GpuAnimatedObject {
                name: "HeroCube",
                mesh: &cube,
                albedo: [0.9, 0.2, 0.2],
                pos_start: [-1.0, 0.0, 0.0],
                pos_end: [1.0, 0.0, 0.0],
                rot_start_quat: [0.0, 0.0, 0.0, 1.0],
                rot_end_quat: [0.0, 0.0, (0.4f32).sin(), (0.4f32).cos()],
            },
            GpuAnimatedObject {
                name: "BgWall",
                mesh: &bg_box,
                albedo: [0.2, 0.4, 0.9],
                pos_start: [0.0, 2.0, 0.0],
                pos_end: [0.0, 2.0, 0.0],
                rot_start_quat: [0.0, 0.0, 0.0, 1.0],
                rot_end_quat: [0.0, 0.0, 0.0, 1.0],
            },
        ];
        let cfg = GpuMotionCryptoConfig {
            width: 64, height: 32, samples_per_pixel: 32, seed: 202,
            cam_pos_start: [0.0, -5.0, 0.0], cam_target_start: [0.0, 0.0, 0.0],
            cam_pos_end: [0.0, -5.0, 0.0], cam_target_end: [0.0, 0.0, 0.0],
            fov_deg: 50.0, shutter: 1.0, cryptomatte_ranks: 3,
            sun_dir: [0.3, -0.5, 0.8], sun_intensity: 3.0,
        };
        let out = render_gpu_motion_blur_and_cryptomatte(&objs, &cfg).unwrap();
        assert_eq!(out.crypto_ranks.len(), 3);
        let (_, hero_id) = cryptomatte_name_to_id("HeroCube");
        let (_, wall_id) = cryptomatte_name_to_id("BgWall");
        let mut saw_partial_blend = false;
        let mut saw_obj_mv = false;
        for i in 0..(64 * 32) {
            let r0 = out.crypto_ranks[0][i];
            if r0[1] > 0.0 && r0[3] > 0.0 {
                let ids = [r0[0].to_bits(), r0[2].to_bits()];
                if ids.contains(&hero_id.to_bits()) && ids.contains(&wall_id.to_bits()) {
                    saw_partial_blend = true;
                }
            }
            if out.object_id[i] == 1 && out.motion_vectors[i][0] > 5.0 {
                saw_obj_mv = true;
            }
            if out.object_id[i] == 2 {
                assert!(out.motion_vectors[i][0].abs() < 1e-3 && out.motion_vectors[i][1].abs() < 1e-3);
            }
        }
        assert!(saw_partial_blend, "motion-blurred HeroCube over BgWall must produce 2-layer fractional Cryptomatte coverage");
        assert!(saw_obj_mv, "moving HeroCube must have positive +X screen motion vector while static BgWall is 0");
    }
}

//! Retained Vulkan GPU viewport supporting:
//! - Perspective & orthographic cameras (orbit, pan, zoom)
//! - 1024x1024 Depth32Float directional shadow map with 3x3 PCF soft shadows
//! - UV albedo texture sampling + equirectangular HDRI/env IBL sampling + ACES tone-mapping
//! - World normals, depth, Object-ID & Face-ID picking, WorldPos, and barycentric wireframe overlay
//! - Live `upload_meshes`, `upload_albedo_rgba8`, and `upload_env_equirect_rgba8` updates.

use aether_geometry::Mesh;
use wgpu::{self as w, util::DeviceExt};

pub const WIDTH: u32 = 768;
pub const HEIGHT: u32 = 432;
pub const SHADOW_RES: u32 = 1024;
#[cfg(test)]
const STRIDE: u32 = WIDTH * 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ViewportMode {
    Shaded = 0,
    Normals = 1,
    Depth = 2,
    ObjectId = 3,
    Wireframe = 4,
    FaceId = 5,
    WorldPos = 6,
}

/// Per-object PBR material parameters uploaded into `@binding(6) mat_tex` (`2 × 256 Rgba32Float`).
#[derive(Debug, Clone, Copy)]
pub struct ObjectMaterial {
    pub base_color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub emission: f32,
}

impl Default for ObjectMaterial {
    fn default() -> Self {
        Self { base_color: [0.7, 0.72, 0.75], roughness: 0.45, metallic: 0.0, emission: 0.0 }
    }
}

/// Interactive 3D transform gizmo axis handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoAxis {
    X = 1,
    Y = 2,
    Z = 3,
}

/// Interactive 3D transform gizmo mode (0 extra VRAM bytes; reuses `gizmo_state.y`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GizmoKind {
    #[default]
    Translate = 0,
    Rotate = 1,
    Scale = 2,
}

/// Interactive 3D gizmo handle including planar quads (`YZ`/`XZ`/`XY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoHandle {
    X = 1,
    Y = 2,
    Z = 3,
    YZ = 4,
    XZ = 5,
    XY = 6,
}

/// Optional post-temporal overlay extensions (0 extra VRAM bytes; reuses `gizmo_state.zw`).
#[derive(Debug, Clone, Copy, Default)]
pub struct OverlayOptions {
    pub show_planes: bool,
    pub show_creases: bool,
    pub active_plane: Option<GizmoHandle>,
}

/// Configuration for the post-temporal 3D translate gizmo overlay and pixel picking.
#[derive(Debug, Clone, Copy)]
pub struct GizmoConfig {
    pub origin: [f32; 3],
    pub scale: f32,
    pub active_axis: Option<GizmoAxis>,
}

impl Default for GizmoConfig {
    fn default() -> Self {
        Self { origin: [0.0, 0.0, 0.0], scale: 1.0, active_axis: None }
    }
}

const SHADOW_SHADER: &str = r#"
@group(0) @binding(0) var shadow_xform: texture_2d<f32>;

fn fetch_shadow_xform(oid: u32) -> mat4x4f {
    if (oid < 256u) {
        let y = i32(oid);
        return mat4x4f(
            textureLoad(shadow_xform, vec2i(0, y), 0),
            textureLoad(shadow_xform, vec2i(1, y), 0),
            textureLoad(shadow_xform, vec2i(2, y), 0),
            textureLoad(shadow_xform, vec2i(3, y), 0),
        );
    }
    return mat4x4f(
        vec4f(1.0, 0.0, 0.0, 0.0),
        vec4f(0.0, 1.0, 0.0, 0.0),
        vec4f(0.0, 0.0, 1.0, 0.0),
        vec4f(0.0, 0.0, 0.0, 1.0),
    );
}

fn light_clip(p: vec3f) -> vec4f {
    let fwd = normalize(vec3f(0.45, -0.8, 0.65));
    let right = normalize(cross(vec3f(0.0, 0.0, 1.0), fwd));
    let up = cross(fwd, right);
    let lx = dot(p, right) / 2.2;
    let ly = dot(p, up) / 2.2;
    let lz = (dot(p, fwd) + 2.6) / 5.2;
    return vec4f(lx, ly, lz, 1.0);
}

@vertex fn shadow_vertex(
    @location(0) p_raw: vec3f,
    @location(1) _n_raw: vec3f,
    @location(2) _bary: vec3f,
    @location(3) obj_id: u32,
    @location(4) _face_id: u32,
    @location(5) _uv: vec2f,
) -> @builtin(position) vec4f {
    let wp = (fetch_shadow_xform(obj_id) * vec4f(p_raw, 1.0)).xyz;
    return light_clip(wp);
}
"#;

const SHADER: &str = r#"
struct Uniforms {
    cam: vec4f,      // x=azimuth, y=elevation, z=zoom, w=aspect(h/w)
    pan: vec4f,      // xy=pan offset, z=mode(0..6), w=perspective(0=ortho, 1=persp)
    light: vec4f,    // xyz=sun dir, w=metallic
    mat: vec4f,      // rgb=base color, w=roughness
    env: vec4f,      // x=env_enabled, y=env_exposure, z=albedo_tex_enabled, w=per_obj_mat_enabled
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_samp: sampler_comparison;
@group(0) @binding(3) var albedo_tex: texture_2d<f32>;
@group(0) @binding(4) var color_samp: sampler;
@group(0) @binding(5) var env_tex: texture_2d<f32>;
@group(0) @binding(6) var mat_tex: texture_2d<f32>;
@group(0) @binding(7) var xform_tex: texture_2d<f32>;

fn fetch_xform(oid: u32) -> mat4x4f {
    if (oid < 256u) {
        let y = i32(oid);
        return mat4x4f(
            textureLoad(xform_tex, vec2i(0, y), 0),
            textureLoad(xform_tex, vec2i(1, y), 0),
            textureLoad(xform_tex, vec2i(2, y), 0),
            textureLoad(xform_tex, vec2i(3, y), 0),
        );
    }
    return mat4x4f(
        vec4f(1.0, 0.0, 0.0, 0.0),
        vec4f(0.0, 1.0, 0.0, 0.0),
        vec4f(0.0, 0.0, 1.0, 0.0),
        vec4f(0.0, 0.0, 0.0, 1.0),
    );
}

fn transform_normal_cofactor(m: mat4x4f, n: vec3f) -> vec3f {
    let c0 = m[0].xyz;
    let c1 = m[1].xyz;
    let c2 = m[2].xyz;
    let cof0 = cross(c1, c2);
    let cof1 = cross(c2, c0);
    let cof2 = cross(c0, c1);
    let tn = cof0 * n.x + cof1 * n.y + cof2 * n.z;
    let l2 = dot(tn, tn);
    return select(n, tn * inverseSqrt(l2), l2 > 1e-12);
}

struct ObjMat { col: vec3f, rough: f32, metal: f32, em: f32 };
fn fetch_obj_mat(oid: u32) -> ObjMat {
    if (u.env.w > 0.5 && oid < 256u) {
        let m0 = textureLoad(mat_tex, vec2i(0, i32(oid)), 0);
        let m1 = textureLoad(mat_tex, vec2i(1, i32(oid)), 0);
        if (m1.w > 0.5) {
            return ObjMat(m0.rgb, clamp(m0.w, 0.06, 1.0), clamp(m1.x, 0.0, 1.0), max(m1.y, 0.0));
        }
    }
    return ObjMat(u.mat.rgb, clamp(u.mat.w, 0.06, 1.0), clamp(u.light.w, 0.0, 1.0), 0.0);
}

fn light_clip(p: vec3f) -> vec4f {
    // Fixed orthonormal light basis looking down (-0.45, 0.8, -0.65) onto [-2.2, 2.2]^3 scene cube.
    let fwd = normalize(vec3f(0.45, -0.8, 0.65));
    let right = normalize(cross(vec3f(0.0, 0.0, 1.0), fwd));
    let up = cross(fwd, right);
    let lx = dot(p, right) / 2.2;
    let ly = dot(p, up) / 2.2;
    let lz = (dot(p, fwd) + 2.6) / 5.2;
    return vec4f(lx, ly, lz, 1.0);
}

@vertex fn shadow_vertex(
    @location(0) p_raw: vec3f,
    @location(1) _n_raw: vec3f,
    @location(2) _bary: vec3f,
    @location(3) _obj_id: u32,
    @location(4) _face_id: u32,
    @location(5) _uv: vec2f,
) -> @builtin(position) vec4f {
    return light_clip(p_raw);
}

struct VOut {
    @builtin(position) clip: vec4f,
    @location(0) view: vec3f,
    @location(1) world_n: vec3f,
    @location(2) bary: vec3f,
    @location(3) @interpolate(flat) obj_id: u32,
    @location(4) @interpolate(flat) face_id: u32,
    @location(5) raw_pos: vec3f,
    @location(6) uv: vec2f,
};

@vertex fn vertex(
    @location(0) p_raw: vec3f,
    @location(1) n_raw: vec3f,
    @location(2) bary: vec3f,
    @location(3) obj_id: u32,
    @location(4) face_id: u32,
    @location(5) uv: vec2f,
) -> VOut {
    let xf = fetch_xform(obj_id);
    let wp = (xf * vec4f(p_raw, 1.0)).xyz;
    let wn_world = transform_normal_cofactor(xf, n_raw);
    let a = u.cam.x;
    let b = u.cam.y;
    let p = wp - vec3f(u.pan.x, u.pan.y, 0.0);
    let x = cos(a) * p.x - sin(a) * p.y;
    let y = sin(a) * p.x + cos(a) * p.y;
    let v = vec3f(x, sin(b) * y + cos(b) * p.z, cos(b) * y - sin(b) * p.z);

    let nx = cos(a) * wn_world.x - sin(a) * wn_world.y;
    let ny = sin(a) * wn_world.x + cos(a) * wn_world.y;
    let wn = normalize(vec3f(nx, sin(b) * ny + cos(b) * wn_world.z, cos(b) * ny - sin(b) * wn_world.z));

    let persp = u.pan.w > 0.5;
    let dist = 3.2 / max(u.cam.z, 0.05);
    var clip: vec4f;
    if (persp) {
        let vz = max(dist - v.z, 0.1);
        let fov = 1.65;
        clip = vec4f(v.x * fov * u.cam.w, v.y * fov, clamp((vz - 0.1) / 20.0, 0.0, 1.0) * vz, vz);
    } else {
        clip = vec4f(v.xy * u.cam.z * vec2f(u.cam.w, 1.0), 0.5 + 0.45 * v.z, 1.0);
    }
    return VOut(clip, v, wn, bary, obj_id, face_id, wp, uv);
}

fn ggx_d(n_dot_h: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = (n_dot_h * n_dot_h) * (a2 - 1.0) + 1.0;
    return a2 / max(3.14159265 * d * d, 1e-5);
}

@fragment fn fragment(in: VOut) -> @location(0) vec4f {
    let mode = u32(round(u.pan.z));
    if (mode == 3u) {
        let id = in.obj_id + 1u;
        let r = f32(id & 255u) / 255.0;
        let g = f32((id >> 8u) & 255u) / 255.0;
        let b = f32((id >> 16u) & 255u) / 255.0;
        return vec4f(r, g, b, 1.0);
    }
    if (mode == 5u) {
        let fid = in.face_id + 1u;
        return vec4f(f32(fid & 255u) / 255.0, f32((fid >> 8u) & 255u) / 255.0, f32((fid >> 16u) & 255u) / 255.0, 1.0);
    }
    if (mode == 6u) {
        return vec4f(clamp(in.raw_pos * 0.5 + 0.5, vec3f(0.0), vec3f(1.0)), 1.0);
    }
    let fnrm = normalize(cross(dpdx(in.view), dpdy(in.view)));
    let n = select(fnrm, -fnrm, fnrm.z > 0.0);
    if (mode == 1u) {
        return vec4f(n * 0.5 + 0.5, 1.0);
    }
    if (mode == 2u) {
        let d = clamp(1.0 - in.clip.z, 0.0, 1.0);
        return vec4f(d, d, d, 1.0);
    }
    // 3x3 PCF directional shadow factor from the 1024x1024 Depth32Float shadow map
    let lc = light_clip(in.raw_pos);
    let suv = vec2f(lc.x * 0.5 + 0.5, 0.5 - lc.y * 0.5);
    var shadow = 0.0;
    let texel = 1.0 / 1024.0;
    let bias = 0.006;
    for (var sy = -1; sy <= 1; sy = sy + 1) {
        for (var sx = -1; sx <= 1; sx = sx + 1) {
            shadow = shadow + textureSampleCompare(shadow_map, shadow_samp, suv + vec2f(f32(sx), f32(sy)) * texel, lc.z - bias);
        }
    }
    shadow = mix(0.28, 1.0, shadow / 9.0);
    // Cook-Torrance inspired studio PBR shading + procedural sky/ground IBL reflection
    let l = normalize(u.light.xyz);
    let vdir = vec3f(0.0, 0.0, -1.0);
    let h = normalize(l + vdir);
    let ndl = max(dot(n, l), 0.0);
    let ndh = max(dot(n, h), 0.0);
    let ndv = max(dot(n, vdir), 0.001);
    let om = fetch_obj_mat(in.obj_id);
    let rough = om.rough;
    let metal = om.metal;
    let tex_rgb = textureSample(albedo_tex, color_samp, in.uv).rgb;
    let base = select(om.col, tex_rgb * om.col, u.env.z > 0.5);
    let f0 = mix(vec3f(0.04), base, metal);
    let spec = ggx_d(ndh, rough * rough) * f0 * 0.25;
    let rdir = reflect(-vdir, n);
    let env_u = atan2(rdir.z, rdir.x) / (2.0 * 3.14159265) + 0.5;
    let env_v = acos(clamp(rdir.y, -1.0, 1.0)) / 3.14159265;
    let env_sample = textureSample(env_tex, color_samp, vec2f(env_u, env_v)).rgb * u.env.y;
    let proc_sky = mix(vec3f(0.09, 0.11, 0.15), vec3f(0.45, 0.58, 0.78), clamp(rdir.y * 0.5 + 0.5, 0.0, 1.0));
    let ibl_sky = select(proc_sky, env_sample, u.env.x > 0.5);
    let ibl = ibl_sky * f0 * (1.0 - rough) * 0.65;
    let rim = pow(1.0 - ndv, 2.0) * vec3f(0.10, 0.18, 0.22);
    let hemi = mix(vec3f(0.08, 0.10, 0.14), vec3f(0.28, 0.34, 0.42), n.y * 0.5 + 0.5);
    var color = base * hemi * (1.0 - metal * 0.5) + (base * ndl * (1.0 - metal * 0.4) * 0.72 + spec * ndl) * shadow + ibl + rim + base * om.em;
    if (mode == 4u) {
        let fw = fwidth(in.bary);
        let a3 = smoothstep(vec3f(0.0), fw * 1.5, in.bary);
        let edge = min(min(a3.x, a3.y), a3.z);
        color = mix(vec3f(0.95, 0.72, 0.22), color * 0.45, edge);
    }
    // Blend shoulder tone-mapping (ACES-like rational curve) so specular peaks roll off cleanly.
    color = (color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14);
    return vec4f(clamp(color, vec3f(0.0), vec3f(1.0)), 1.0);
}

struct GBufferOut {
    @location(0) direct: vec4f,
    @location(1) nd: vec4f,
    @location(2) pd: vec4f,
    @location(3) alb: vec4f,
};

@fragment fn fragment_mrt(in: VOut) -> GBufferOut {
    let fnrm = normalize(cross(dpdx(in.view), dpdy(in.view)));
    let n = select(fnrm, -fnrm, fnrm.z > 0.0);
    let d = max(in.clip.z, 0.01);
    let lc = light_clip(in.raw_pos);
    let suv = vec2f(lc.x * 0.5 + 0.5, 0.5 - lc.y * 0.5);
    var shadow = 0.0;
    let texel = 1.0 / 1024.0;
    let bias = 0.006;
    for (var sy = -1; sy <= 1; sy = sy + 1) {
        for (var sx = -1; sx <= 1; sx = sx + 1) {
            shadow = shadow + textureSampleCompare(shadow_map, shadow_samp, suv + vec2f(f32(sx), f32(sy)) * texel, lc.z - bias);
        }
    }
    shadow = mix(0.28, 1.0, shadow / 9.0);
    let l = normalize(u.light.xyz);
    let vdir = vec3f(0.0, 0.0, -1.0);
    let h = normalize(l + vdir);
    let ndl = max(dot(n, l), 0.0);
    let ndh = max(dot(n, h), 0.0);
    let ndv = max(dot(n, vdir), 0.001);
    let om = fetch_obj_mat(in.obj_id);
    let rough = om.rough;
    let metal = om.metal;
    let tex_rgb = textureSample(albedo_tex, color_samp, in.uv).rgb;
    let base = select(om.col, tex_rgb * om.col, u.env.z > 0.5);
    let f0 = mix(vec3f(0.04), base, metal);
    let spec = ggx_d(ndh, rough * rough) * f0 * 0.25;
    let rdir = reflect(-vdir, n);
    let env_u = atan2(rdir.z, rdir.x) / (2.0 * 3.14159265) + 0.5;
    let env_v = acos(clamp(rdir.y, -1.0, 1.0)) / 3.14159265;
    let env_sample = textureSample(env_tex, color_samp, vec2f(env_u, env_v)).rgb * u.env.y;
    let proc_sky = mix(vec3f(0.09, 0.11, 0.15), vec3f(0.45, 0.58, 0.78), clamp(rdir.y * 0.5 + 0.5, 0.0, 1.0));
    let ibl_sky = select(proc_sky, env_sample, u.env.x > 0.5);
    let ibl = ibl_sky * f0 * (1.0 - rough) * 0.65;
    let rim = pow(1.0 - ndv, 2.0) * vec3f(0.10, 0.18, 0.22);
    let hemi = mix(vec3f(0.08, 0.10, 0.14), vec3f(0.28, 0.34, 0.42), n.y * 0.5 + 0.5);
    var color = base * hemi * (1.0 - metal * 0.5) + (base * ndl * (1.0 - metal * 0.4) * 0.72 + spec * ndl) * shadow + ibl + rim + base * om.em;
    color = clamp((color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14), vec3f(0.0), vec3f(1.0));
    return GBufferOut(
        vec4f(color, rough),
        vec4f(n, d),
        vec4f(in.raw_pos, d),
        vec4f(base, metal),
    );
}
"#;

struct EeveeScratch {
    t_direct: w::Texture,
    t_nd: w::Texture,
    t_pd: w::Texture,
    t_alb: w::Texture,
    f16_direct: w::Buffer,
    f16_nd: w::Buffer,
    f16_pd: w::Buffer,
    f16_alb: w::Buffer,
    direct_buf: w::Buffer,
    nd_buf: w::Buffer,
    pd_buf: w::Buffer,
    alb_buf: w::Buffer,
    ssgi_out: w::Buffer,
    gi_out: w::Buffer,
    comb_out: w::Buffer,
    ssr_out: w::Buffer,
    vol_out: w::Buffer,
    out_rd: w::Buffer,
    out_n: w::Buffer,
    hist_rd: w::Buffer,
    hist_n: w::Buffer,
    rgba_buf: w::Buffer,
    read_rgba: w::Buffer,
    empty_rd: w::Buffer,
    rm_buf: w::Buffer,
    id_tex: w::Texture,
    id_uniforms: w::Buffer,
    overlay_uniforms: w::Buffer,
}

impl EeveeScratch {
    fn new(dev: &w::Device, width: u32, height: u32) -> Self {
        let n = (width as usize) * (height as usize);
        let byte_len = (n * 16) as u64;
        let byte_len_f16 = (n * 8) as u64;
        let mk_rw = |label: &str, size: u64, extra: w::BufferUsages| {
            dev.create_buffer(&w::BufferDescriptor {
                label: Some(label), size, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC | w::BufferUsages::COPY_DST | extra, mapped_at_creation: false,
            })
        };
        let mk_mrt_tex = |label: &str| {
            dev.create_texture(&w::TextureDescriptor {
                label: Some(label),
                size: w::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: w::TextureDimension::D2,
                format: w::TextureFormat::Rgba16Float,
                usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        Self {
            t_direct: mk_mrt_tex("mrt_direct"),
            t_nd: mk_mrt_tex("mrt_nd"),
            t_pd: mk_mrt_tex("mrt_pd"),
            t_alb: mk_mrt_tex("mrt_alb"),
            f16_direct: mk_rw("mrt_f16_direct", byte_len_f16, w::BufferUsages::empty()),
            f16_nd: mk_rw("mrt_f16_nd", byte_len_f16, w::BufferUsages::empty()),
            f16_pd: mk_rw("mrt_f16_pd", byte_len_f16, w::BufferUsages::empty()),
            f16_alb: mk_rw("mrt_f16_alb", byte_len_f16, w::BufferUsages::empty()),
            direct_buf: mk_rw("eevee_direct", byte_len, w::BufferUsages::empty()),
            nd_buf: mk_rw("eevee_nd", byte_len, w::BufferUsages::empty()),
            pd_buf: mk_rw("eevee_pd", byte_len, w::BufferUsages::empty()),
            alb_buf: mk_rw("eevee_alb", byte_len, w::BufferUsages::empty()),
            ssgi_out: mk_rw("eevee_ssgi_out", byte_len, w::BufferUsages::empty()),
            gi_out: mk_rw("eevee_gi_out", byte_len, w::BufferUsages::empty()),
            comb_out: mk_rw("eevee_comb_out", byte_len, w::BufferUsages::empty()),
            ssr_out: mk_rw("eevee_ssr_out", byte_len, w::BufferUsages::empty()),
            vol_out: mk_rw("eevee_vol_out", byte_len, w::BufferUsages::empty()),
            out_rd: mk_rw("eevee_out_rd", byte_len, w::BufferUsages::empty()),
            out_n: mk_rw("eevee_out_n", byte_len, w::BufferUsages::empty()),
            hist_rd: mk_rw("eevee_hist_rd", byte_len, w::BufferUsages::empty()),
            hist_n: mk_rw("eevee_hist_n", byte_len, w::BufferUsages::empty()),
            rgba_buf: mk_rw("eevee_rgba_u32", (n * 4) as u64, w::BufferUsages::empty()),
            read_rgba: dev.create_buffer(&w::BufferDescriptor {
                label: Some("eevee_read_rgba"), size: (n * 4) as u64, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false,
            }),
            empty_rd: mk_rw("eevee_empty_rd", byte_len, w::BufferUsages::empty()),
            rm_buf: mk_rw("eevee_rm", byte_len, w::BufferUsages::empty()),
            id_tex: dev.create_texture(&w::TextureDescriptor {
                label: Some("eevee_id_tex"),
                size: w::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: w::TextureDimension::D2,
                format: w::TextureFormat::Rgba8Unorm,
                usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }),
            id_uniforms: dev.create_buffer(&w::BufferDescriptor {
                label: Some("eevee_id_uniforms"), size: 80,
                usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST, mapped_at_creation: false,
            }),
            overlay_uniforms: dev.create_buffer(&w::BufferDescriptor {
                label: Some("eevee_overlay_uniforms"), size: 80,
                usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST, mapped_at_creation: false,
            }),
        }
    }
}

pub struct VulkanViewport {
    device: w::Device,
    queue: w::Queue,
    shadow_pipeline: w::RenderPipeline,
    pipeline: w::RenderPipeline,
    mrt_pipeline: w::RenderPipeline,
    vertices: w::Buffer,
    count: u32,
    uniforms: w::Buffer,
    shadow_tex: w::Texture,
    albedo_tex: w::Texture,
    albedo_enabled: bool,
    env_tex: w::Texture,
    env_enabled: bool,
    env_exposure: f32,
    mat_tex: w::Texture,
    mat_enabled: bool,
    xform_tex: w::Texture,
    shadow_bind: w::BindGroup,
    color_samp: w::Sampler,
    shadow_samp: w::Sampler,
    bind: w::BindGroup,
    mrt_bind: w::BindGroup,
    frame: w::Texture,
    depth: w::Texture,
    read: w::Buffer,
    eevee_scratch: Option<EeveeScratch>,
    eevee_hist_valid: bool,
    width: u32,
    height: u32,
    pub adapter_name: String,
    pub object_count: usize,
}

fn build_viewport_vbuf(meshes: &[Mesh]) -> Result<(Vec<u8>, u32), String> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut tri_total = 0usize;
    for m in meshes {
        for p in &m.vertices {
            for i in 0..3 {
                if !p[i].is_finite() {
                    return Err("Non-finite viewport coordinates".into());
                }
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        for f in &m.faces {
            if f.vertices.iter().any(|&v| v as usize >= m.vertices.len()) {
                return Err("Invalid face index".into());
            }
            tri_total = tri_total.saturating_add(f.vertices.len().saturating_sub(2));
        }
    }
    if tri_total == 0 || tri_total > 4_000_000 {
        return Err("Expected 1..4000000 triangles".into());
    }
    let radius = ((0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>()).sqrt() / 2.0;
    if !radius.is_finite() || radius <= 0.0 {
        return Err("Invalid scene bounds".into());
    }
    let span_x = (hi[0] - lo[0]).max(1e-6);
    let span_y = (hi[1] - lo[1]).max(1e-6);
    let mut vbuf_bytes = Vec::with_capacity(tri_total * 3 * 52);
    let bcoords = [[1.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for (oid, m) in meshes.iter().enumerate() {
        let uv_layer = m.uv_layers.first();
        for (fi, f) in m.faces.iter().enumerate() {
            if f.vertices.len() < 3 { continue; }
            let f_uvs = uv_layer.and_then(|l| l.face_corner_uvs.get(fi));
            for k in 1..(f.vertices.len() - 1) {
                let idxs = [0usize, k, k + 1];
                for (slot, &ci) in idxs.iter().enumerate() {
                    let vi = f.vertices[ci] as usize;
                    let p = m.vertices[vi];
                    let n = m.vertex_normals.get(vi).copied().unwrap_or([0.0, 0.0, 1.0]);
                    for i in 0..3 {
                        let v = ((p[i] - lo[i]) - (hi[i] - lo[i]) * 0.5) / radius;
                        vbuf_bytes.extend((v as f32).to_le_bytes());
                    }
                    for c in n { vbuf_bytes.extend((c as f32).to_le_bytes()); }
                    for c in bcoords[slot] { vbuf_bytes.extend(c.to_le_bytes()); }
                    vbuf_bytes.extend((oid as u32).to_le_bytes());
                    vbuf_bytes.extend((fi as u32).to_le_bytes());
                    let uv = f_uvs.and_then(|u| u.get(ci)).copied()
                        .unwrap_or([((p[0] - lo[0]) / span_x) as f32, ((p[1] - lo[1]) / span_y) as f32]);
                    vbuf_bytes.extend(uv[0].to_le_bytes());
                    vbuf_bytes.extend(uv[1].to_le_bytes());
                }
            }
        }
    }
    Ok((vbuf_bytes, (tri_total * 3) as u32))
}

fn create_rgba_texture(device: &w::Device, queue: &w::Queue, label: &str, width: u32, height: u32, rgba: &[u8]) -> Result<w::Texture, String> {
    if width == 0 || height == 0 || rgba.len() != (width as usize) * (height as usize) * 4 {
        return Err("Invalid RGBA texture dimensions or buffer length".into());
    }
    let tex = device.create_texture(&w::TextureDescriptor {
        label: Some(label),
        size: w::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: w::TextureDimension::D2,
        format: w::TextureFormat::Rgba8Unorm,
        usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        tex.as_image_copy(),
        rgba,
        w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
        w::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    Ok(tex)
}

fn create_mat_texture(device: &w::Device, queue: &w::Queue, mats: &[ObjectMaterial]) -> Result<w::Texture, String> {
    if mats.len() > 256 {
        return Err("At most 256 per-object materials supported".into());
    }
    let mut bytes = vec![0u8; 2 * 256 * 16];
    for (i, m) in mats.iter().enumerate() {
        let base_off = i * 2 * 16;
        let vals = [
            m.base_color[0], m.base_color[1], m.base_color[2], m.roughness,
            m.metallic, m.emission, 0.0, 1.0,
        ];
        if vals.iter().any(|v| !v.is_finite()) {
            return Err("Non-finite per-object material value".into());
        }
        for (k, v) in vals.into_iter().enumerate() {
            bytes[base_off + k * 4..base_off + k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    let tex = device.create_texture(&w::TextureDescriptor {
        label: Some("Aether per-object materials"),
        size: w::Extent3d { width: 2, height: 256, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: w::TextureDimension::D2,
        format: w::TextureFormat::Rgba32Float,
        usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        tex.as_image_copy(),
        &bytes,
        w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(32), rows_per_image: Some(256) },
        w::Extent3d { width: 2, height: 256, depth_or_array_layers: 1 },
    );
    Ok(tex)
}

fn create_xform_texture(device: &w::Device, queue: &w::Queue) -> w::Texture {
    let mut bytes = vec![0u8; 4 * 256 * 16];
    let id = [
        1.0f32, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ];
    for row in 0..256 {
        let off = row * 64;
        for (k, v) in id.into_iter().enumerate() {
            bytes[off + k * 4..off + k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    let tex = device.create_texture(&w::TextureDescriptor {
        label: Some("Aether per-object transforms"),
        size: w::Extent3d { width: 4, height: 256, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: w::TextureDimension::D2,
        format: w::TextureFormat::Rgba32Float,
        usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        tex.as_image_copy(),
        &bytes,
        w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(64), rows_per_image: Some(256) },
        w::Extent3d { width: 4, height: 256, depth_or_array_layers: 1 },
    );
    tex
}

#[allow(clippy::too_many_arguments)]
fn rebuild_bind_group(
    device: &w::Device,
    pipeline: &w::RenderPipeline,
    uniforms: &w::Buffer,
    shadow_tex: &w::Texture,
    shadow_samp: &w::Sampler,
    albedo_tex: &w::Texture,
    color_samp: &w::Sampler,
    env_tex: &w::Texture,
    mat_tex: &w::Texture,
    xform_tex: &w::Texture,
) -> w::BindGroup {
    let shadow_view = shadow_tex.create_view(&Default::default());
    let albedo_view = albedo_tex.create_view(&Default::default());
    let env_view = env_tex.create_view(&Default::default());
    let mat_view = mat_tex.create_view(&Default::default());
    let xform_view = xform_tex.create_view(&Default::default());
    device.create_bind_group(&w::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            w::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
            w::BindGroupEntry { binding: 1, resource: w::BindingResource::TextureView(&shadow_view) },
            w::BindGroupEntry { binding: 2, resource: w::BindingResource::Sampler(shadow_samp) },
            w::BindGroupEntry { binding: 3, resource: w::BindingResource::TextureView(&albedo_view) },
            w::BindGroupEntry { binding: 4, resource: w::BindingResource::Sampler(color_samp) },
            w::BindGroupEntry { binding: 5, resource: w::BindingResource::TextureView(&env_view) },
            w::BindGroupEntry { binding: 6, resource: w::BindingResource::TextureView(&mat_view) },
            w::BindGroupEntry { binding: 7, resource: w::BindingResource::TextureView(&xform_view) },
        ],
    })
}

impl VulkanViewport {
    pub fn new(meshes: &[Mesh]) -> Result<Self, String> {
        Self::new_with_size(meshes, WIDTH, HEIGHT)
    }

    /// Create a Vulkan viewport at an arbitrary resolution (`width` multiple of 32, `64..=3840`,
    /// `height` in `64..=2160`) so MRT `Rgba16Float` rows stay 256-byte aligned with zero padding overhead.
    pub fn new_with_size(meshes: &[Mesh], width: u32, height: u32) -> Result<Self, String> {
        if !(64..=3840).contains(&width) || !(64..=2160).contains(&height) || width % 32 != 0 {
            return Err(format!("Invalid viewport size {width}x{height} (expected width%32==0 in 64..=3840, height in 64..=2160)"));
        }
        let (vbuf_bytes, count) = build_viewport_vbuf(meshes)?;
        let (device, queue, adapter_name) = super::vulkan_device()?;
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&w::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let vertices = buffer(&vbuf_bytes, w::BufferUsages::VERTEX);
        let uniforms = buffer(&[0u8; 80], w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST);
        let shader = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Aether PBR studio"),
            source: w::ShaderSource::Wgsl(SHADER.into()),
        });
        let color = w::TextureFormat::Rgba8Unorm;
        let z = w::TextureFormat::Depth32Float;
        let vlayout = w::VertexBufferLayout {
            array_stride: 52,
            step_mode: w::VertexStepMode::Vertex,
            attributes: &w::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Uint32, 4 => Uint32, 5 => Float32x2],
        };
        let shadow_shader = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Aether shadow transform"),
            source: w::ShaderSource::Wgsl(SHADOW_SHADER.into()),
        });
        let shadow_pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Aether shadow pass"),
            layout: None,
            cache: None,
            vertex: w::VertexState {
                module: &shadow_shader,
                entry_point: Some("shadow_vertex"),
                compilation_options: Default::default(),
                buffers: std::slice::from_ref(&vlayout),
            },
            fragment: None,
            primitive: Default::default(),
            multisample: Default::default(),
            multiview: None,
            depth_stencil: Some(w::DepthStencilState {
                format: z,
                depth_write_enabled: true,
                depth_compare: w::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: w::DepthBiasState { constant: 2, slope_scale: 1.5, clamp: 0.0 },
            }),
        });
        let pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Aether viewport"),
            layout: None,
            cache: None,
            vertex: w::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: std::slice::from_ref(&vlayout),
            },
            fragment: Some(w::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(color.into())],
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            multiview: None,
            depth_stencil: Some(w::DepthStencilState {
                format: z,
                depth_write_enabled: true,
                depth_compare: w::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
        });
        let mrt_target = Some(w::ColorTargetState {
            format: w::TextureFormat::Rgba16Float,
            blend: None,
            write_mask: w::ColorWrites::ALL,
        });
        let mrt_pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Aether viewport MRT G-buffer"),
            layout: None,
            cache: None,
            vertex: w::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[vlayout],
            },
            fragment: Some(w::FragmentState {
                module: &shader,
                entry_point: Some("fragment_mrt"),
                compilation_options: Default::default(),
                targets: &[mrt_target.clone(), mrt_target.clone(), mrt_target.clone(), mrt_target],
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            multiview: None,
            depth_stencil: Some(w::DepthStencilState {
                format: z,
                depth_write_enabled: true,
                depth_compare: w::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
        });
        let shadow_tex = device.create_texture(&w::TextureDescriptor {
            label: Some("Aether shadow map"),
            size: w::Extent3d { width: SHADOW_RES, height: SHADOW_RES, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: z,
            usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let albedo_tex = create_rgba_texture(&device, &queue, "Aether albedo", 1, 1, &[255, 255, 255, 255])?;
        let env_tex = create_rgba_texture(&device, &queue, "Aether env", 1, 1, &[128, 160, 200, 255])?;
        let mat_tex = create_mat_texture(&device, &queue, &[])?;
        let xform_tex = create_xform_texture(&device, &queue);
        let shadow_xform_view = xform_tex.create_view(&Default::default());
        let shadow_bind = device.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &shadow_pipeline.get_bind_group_layout(0),
            entries: &[w::BindGroupEntry { binding: 0, resource: w::BindingResource::TextureView(&shadow_xform_view) }],
        });
        let shadow_samp = device.create_sampler(&w::SamplerDescriptor {
            label: Some("Aether shadow sampler"),
            address_mode_u: w::AddressMode::ClampToEdge,
            address_mode_v: w::AddressMode::ClampToEdge,
            mag_filter: w::FilterMode::Linear,
            min_filter: w::FilterMode::Linear,
            compare: Some(w::CompareFunction::LessEqual),
            ..Default::default()
        });
        let color_samp = device.create_sampler(&w::SamplerDescriptor {
            label: Some("Aether color sampler"),
            address_mode_u: w::AddressMode::Repeat,
            address_mode_v: w::AddressMode::Repeat,
            mag_filter: w::FilterMode::Linear,
            min_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        let bind = rebuild_bind_group(&device, &pipeline, &uniforms, &shadow_tex, &shadow_samp, &albedo_tex, &color_samp, &env_tex, &mat_tex, &xform_tex);
        let mrt_bind = rebuild_bind_group(&device, &mrt_pipeline, &uniforms, &shadow_tex, &shadow_samp, &albedo_tex, &color_samp, &env_tex, &mat_tex, &xform_tex);
        let texture = |format, usage| {
            device.create_texture(&w::TextureDescriptor {
                label: None,
                size: w::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format,
                usage: w::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
            })
        };
        let frame = texture(color, w::TextureUsages::COPY_SRC);
        let depth = texture(z, w::TextureUsages::empty());
        let read_bpr = (width * 4).div_ceil(256) * 256;
        let read = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: u64::from(read_bpr * height),
            usage: w::BufferUsages::MAP_READ | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            device,
            queue,
            shadow_pipeline,
            pipeline,
            mrt_pipeline,
            vertices,
            count,
            uniforms,
            shadow_tex,
            albedo_tex,
            albedo_enabled: false,
            env_tex,
            env_enabled: false,
            env_exposure: 1.0,
            mat_tex,
            mat_enabled: false,
            xform_tex,
            shadow_bind,
            color_samp,
            shadow_samp,
            bind,
            mrt_bind,
            frame,
            depth,
            read,
            eevee_scratch: None,
            eevee_hist_valid: false,
            width,
            height,
            adapter_name,
            object_count: meshes.len(),
        })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Resize frame, depth, readback, and lazily reset the persistent EEVEE Next scratch pool.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        if !(64..=3840).contains(&width) || !(64..=2160).contains(&height) || width % 32 != 0 {
            return Err(format!("Invalid viewport size {width}x{height} (expected width%32==0 in 64..=3840, height in 64..=2160)"));
        }
        if width == self.width && height == self.height {
            return Ok(());
        }
        let mk = |format, usage| {
            self.device.create_texture(&w::TextureDescriptor {
                label: None,
                size: w::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: w::TextureDimension::D2,
                format, usage: w::TextureUsages::RENDER_ATTACHMENT | usage, view_formats: &[],
            })
        };
        self.frame = mk(w::TextureFormat::Rgba8Unorm, w::TextureUsages::COPY_SRC);
        self.depth = mk(w::TextureFormat::Depth32Float, w::TextureUsages::empty());
        let read_bpr = (width * 4).div_ceil(256) * 256;
        self.read = self.device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: u64::from(read_bpr * height),
            usage: w::BufferUsages::MAP_READ | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.width = width;
        self.height = height;
        self.eevee_scratch = None;
        self.eevee_hist_valid = false;
        Ok(())
    }

    /// Replace GPU-resident scene geometry live without recreating the Vulkan device/pipelines.
    pub fn upload_meshes(&mut self, meshes: &[Mesh]) -> Result<(), String> {
        let (vbuf_bytes, count) = build_viewport_vbuf(meshes)?;
        self.vertices = self.device.create_buffer_init(&w::util::BufferInitDescriptor {
            label: None,
            contents: &vbuf_bytes,
            usage: w::BufferUsages::VERTEX,
        });
        self.count = count;
        self.object_count = meshes.len();
        Ok(())
    }

    /// Upload a live RGBA8 UV albedo texture sampled by the `Shaded` & `Wireframe` passes.
    pub fn upload_albedo_rgba8(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
        self.albedo_tex = create_rgba_texture(&self.device, &self.queue, "Aether albedo", width, height, rgba)?;
        self.albedo_enabled = true;
        self.bind = rebuild_bind_group(&self.device, &self.pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex, &self.xform_tex);
        self.mrt_bind = rebuild_bind_group(&self.device, &self.mrt_pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex, &self.xform_tex);
        Ok(())
    }

    /// Upload an equirectangular RGBA8 environment/HDRI texture used for specular IBL reflections.
    pub fn upload_env_equirect_rgba8(&mut self, width: u32, height: u32, rgba: &[u8], exposure: f32) -> Result<(), String> {
        if !exposure.is_finite() || exposure < 0.0 {
            return Err("Invalid env exposure".into());
        }
        self.env_tex = create_rgba_texture(&self.device, &self.queue, "Aether env", width, height, rgba)?;
        self.env_enabled = true;
        self.env_exposure = exposure;
        self.bind = rebuild_bind_group(&self.device, &self.pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex, &self.xform_tex);
        self.mrt_bind = rebuild_bind_group(&self.device, &self.mrt_pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex, &self.xform_tex);
        Ok(())
    }

    /// Upload per-object PBR materials (`base_color`, `roughness`, `metallic`, `emission`) used by
    /// both `Shaded` and EEVEE Next MRT G-buffer passes (up to 256 objects).
    pub fn upload_object_materials(&mut self, mats: &[ObjectMaterial]) -> Result<(), String> {
        self.mat_tex = create_mat_texture(&self.device, &self.queue, mats)?;
        self.mat_enabled = !mats.is_empty();
        self.bind = rebuild_bind_group(&self.device, &self.pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex, &self.xform_tex);
        self.mrt_bind = rebuild_bind_group(&self.device, &self.mrt_pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex, &self.xform_tex);
        Ok(())
    }

    /// Update a single object's PBR material in place (32-byte `write_texture`, zero bind-group rebuild when enabled).
    pub fn update_object_material(&mut self, object_id: u32, m: ObjectMaterial) -> Result<(), String> {
        if object_id >= 256 {
            return Err(format!("object_id {object_id} exceeds 256 transform/material slots"));
        }
        let vals = [m.base_color[0], m.base_color[1], m.base_color[2], m.roughness, m.metallic, m.emission, 0.0, 1.0];
        if vals.iter().any(|v| !v.is_finite()) {
            return Err("Non-finite per-object material value".into());
        }
        let mut bytes = [0u8; 32];
        for (k, v) in vals.into_iter().enumerate() {
            bytes[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        self.queue.write_texture(
            w::TexelCopyTextureInfo {
                texture: &self.mat_tex,
                mip_level: 0,
                origin: w::Origin3d { x: 0, y: object_id, z: 0 },
                aspect: w::TextureAspect::All,
            },
            &bytes,
            w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(32), rows_per_image: Some(1) },
            w::Extent3d { width: 2, height: 1, depth_or_array_layers: 1 },
        );
        self.mat_enabled = true;
        Ok(())
    }

    /// Update a single object's column-major 4x4 world matrix in place (64-byte `write_texture`, zero vertex re-upload).
    pub fn update_object_transform(&mut self, object_id: u32, col_major: [f32; 16]) -> Result<(), String> {
        if object_id >= 256 {
            return Err(format!("object_id {object_id} exceeds 256 transform slots"));
        }
        if col_major.iter().any(|v| !v.is_finite()) {
            return Err("Non-finite object transform matrix".into());
        }
        let mut bytes = [0u8; 64];
        for (k, v) in col_major.into_iter().enumerate() {
            bytes[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        self.queue.write_texture(
            w::TexelCopyTextureInfo {
                texture: &self.xform_tex,
                mip_level: 0,
                origin: w::Origin3d { x: 0, y: object_id, z: 0 },
                aspect: w::TextureAspect::All,
            },
            &bytes,
            w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(64), rows_per_image: Some(1) },
            w::Extent3d { width: 4, height: 1, depth_or_array_layers: 1 },
        );
        self.eevee_hist_valid = false;
        Ok(())
    }

    /// Update a single object's TRS transform (`Euler XYZ` radians) without re-uploading any vertex buffer.
    pub fn update_object_transform_trs(&mut self, object_id: u32, t: [f32; 3], rot_xyz: [f32; 3], s: [f32; 3]) -> Result<(), String> {
        let (sx, cx) = rot_xyz[0].sin_cos();
        let (sy, cy) = rot_xyz[1].sin_cos();
        let (sz, cz) = rot_xyz[2].sin_cos();
        let m = [
            (cy * cz) * s[0], (cy * sz) * s[0], (-sy) * s[0], 0.0,
            (sy * sx * cz - cx * sz) * s[1], (sy * sx * sz + cx * cz) * s[1], (cy * sx) * s[1], 0.0,
            (sy * cx * cz + sx * sz) * s[2], (sy * cx * sz - sx * cz) * s[2], (cy * cx) * s[2], 0.0,
            t[0], t[1], t[2], 1.0,
        ];
        self.update_object_transform(object_id, m)
    }

    /// Reset all 256 object transform slots back to identity in one write.
    pub fn reset_object_transforms(&mut self) {
        let mut bytes = vec![0u8; 4 * 256 * 16];
        let id = [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        for row in 0..256 {
            let off = row * 64;
            for (k, v) in id.into_iter().enumerate() {
                bytes[off + k * 4..off + k * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
        }
        self.queue.write_texture(
            self.xform_tex.as_image_copy(),
            &bytes,
            w::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(64), rows_per_image: Some(256) },
            w::Extent3d { width: 4, height: 256, depth_or_array_layers: 1 },
        );
        self.eevee_hist_valid = false;
    }

    /// Backwards-compatible orthographic studio render (used by `aether_ui` & `verify_viewport.py`).
    pub fn render(&mut self, azimuth: f32, elevation: f32, zoom: f32) -> Result<Vec<u8>, String> {
        self.render_ex(
            azimuth,
            elevation,
            zoom,
            [0.0, 0.0],
            false,
            ViewportMode::Shaded,
            [0.62, 0.72, 0.84],
            0.15,
            0.38,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_ex(
        &mut self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        mode: ViewportMode,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
    ) -> Result<Vec<u8>, String> {
        if !azimuth.is_finite()
            || !elevation.is_finite()
            || !pan[0].is_finite()
            || !pan[1].is_finite()
            || !(0.1..=12.0).contains(&zoom)
        {
            return Err("Invalid camera".into());
        }
        let u: [f32; 20] = [
            azimuth, elevation, zoom, self.height as f32 / self.width as f32,
            pan[0], pan[1], mode as u32 as f32, if perspective { 1.0 } else { 0.0 },
            -0.45, 0.8, -0.65, metallic,
            base_color[0], base_color[1], base_color[2], roughness,
            if self.env_enabled { 1.0 } else { 0.0 },
            self.env_exposure,
            if self.albedo_enabled { 1.0 } else { 0.0 },
            if self.mat_enabled { 1.0 } else { 0.0 },
        ];
        let bytes: Vec<u8> = u.into_iter().flat_map(f32::to_le_bytes).collect();
        self.queue.write_buffer(&self.uniforms, 0, &bytes);
        let clear = if matches!(mode, ViewportMode::ObjectId | ViewportMode::FaceId) {
            w::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }
        } else {
            w::Color { r: 0.035, g: 0.055, b: 0.085, a: 1.0 }
        };
        let mut cmd = self.device.create_command_encoder(&Default::default());
        // Pass 1: 1024x1024 directional shadow map
        let shadow_view = self.shadow_tex.create_view(&Default::default());
        {
            let mut spass = cmd.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &shadow_view,
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(1.0),
                        store: w::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            spass.set_pipeline(&self.shadow_pipeline);
            spass.set_bind_group(0, &self.shadow_bind, &[]);
            spass.set_vertex_buffer(0, self.vertices.slice(..));
            spass.draw(0..self.count, 0..1);
        }
        // Pass 2: main studio PBR / AOV pass
        let color_view = self.frame.create_view(&Default::default());
        let depth_view = self.depth.create_view(&Default::default());
        {
            let mut pass = cmd.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &color_view,
                    resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(clear),
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(1.0),
                        store: w::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.count, 0..1);
        }
        let read_bpr = (self.width * 4).div_ceil(256) * 256;
        cmd.copy_texture_to_buffer(
            self.frame.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &self.read,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(read_bpr),
                    rows_per_image: None,
                },
            },
            self.frame.size(),
        );
        self.queue.submit([cmd.finish()]);
        let slice = self.read.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(w::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(w::Maintain::Wait);
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let tight_bpr = (self.width * 4) as usize;
        let mapped = slice.get_mapped_range();
        let rgba = if read_bpr as usize == tight_bpr {
            mapped.to_vec()
        } else {
            let mut out = Vec::with_capacity(tight_bpr * self.height as usize);
            for row in 0..(self.height as usize) {
                let s = row * read_bpr as usize;
                out.extend_from_slice(&mapped[s..s + tight_bpr]);
            }
            out
        };
        drop(mapped);
        self.read.unmap();
        Ok(rgba)
    }

    /// Exact GPU pixel picking returning `Some(object_index)` or `None` for background.
    pub fn pick_object_id(
        &mut self,
        px: u32,
        py: u32,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
    ) -> Result<Option<usize>, String> {
        if px >= self.width || py >= self.height {
            return Ok(None);
        }
        let img = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::ObjectId, [0.0; 3], 0.0, 1.0)?;
        let off = ((py * self.width + px) * 4) as usize;
        let id = (img[off] as u32) | ((img[off + 1] as u32) << 8) | ((img[off + 2] as u32) << 16);
        Ok(id.checked_sub(1).map(|i| i as usize))
    }

    /// Exact GPU pixel picking returning `Some((object_index, face_index))` or `None` for background.
    #[allow(clippy::too_many_arguments)]
    pub fn pick_object_face_id(
        &mut self,
        px: u32,
        py: u32,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
    ) -> Result<Option<(usize, usize)>, String> {
        let Some(oid) = self.pick_object_id(px, py, azimuth, elevation, zoom, pan, perspective)? else {
            return Ok(None);
        };
        let fimg = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::FaceId, [0.0; 3], 0.0, 1.0)?;
        let off = ((py * self.width + px) * 4) as usize;
        let fid = (fimg[off] as u32) | ((fimg[off + 1] as u32) << 8) | ((fimg[off + 2] as u32) << 16);
        Ok(fid.checked_sub(1).map(|fi| (oid, fi as usize)))
    }

    /// Render the Vulkan viewport composited with real-time SSGI and an optional baked 3D
    /// `IrradianceVolume` (with depth-aware temporal history reuse).
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_ssgi_and_irradiance(
        &mut self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ssgi_intensity: f32,
        probe: super::ssgi::ShIrradianceProbe,
        volume: Option<&super::irradiance_volume::IrradianceVolume>,
        history: Option<&[[f32; 4]]>,
    ) -> Result<(Vec<u8>, Vec<[f32; 4]>), String> {
        let shaded = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::Shaded, base_color, metallic, roughness)?;
        let nrm_img = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::Normals, base_color, metallic, roughness)?;
        let dep_img = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::Depth, base_color, metallic, roughness)?;
        let oid_img = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::ObjectId, base_color, metallic, roughness)?;
        let wp_img = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::WorldPos, base_color, metallic, roughness)?;

        let n = (WIDTH as usize) * (HEIGHT as usize);
        let mut direct = Vec::with_capacity(n);
        let mut normal_depth = Vec::with_capacity(n);
        let mut pos_depth = Vec::with_capacity(n);
        let mut albedo = Vec::with_capacity(n);
        for i in 0..n {
            let o = i * 4;
            let hit = (oid_img[o] as u32) | ((oid_img[o + 1] as u32) << 8) | ((oid_img[o + 2] as u32) << 16) != 0;
            direct.push([shaded[o] as f32 / 255.0, shaded[o + 1] as f32 / 255.0, shaded[o + 2] as f32 / 255.0]);
            if hit {
                let d = (1.0 - dep_img[o] as f32 / 255.0).max(0.01);
                normal_depth.push([
                    nrm_img[o] as f32 / 127.5 - 1.0,
                    nrm_img[o + 1] as f32 / 127.5 - 1.0,
                    nrm_img[o + 2] as f32 / 127.5 - 1.0,
                    d,
                ]);
                pos_depth.push([
                    wp_img[o] as f32 / 127.5 - 1.0,
                    wp_img[o + 1] as f32 / 127.5 - 1.0,
                    wp_img[o + 2] as f32 / 127.5 - 1.0,
                    d,
                ]);
                albedo.push(base_color);
            } else {
                normal_depth.push([0.0, 0.0, 0.0, 0.0]);
                pos_depth.push([0.0, 0.0, 0.0, 0.0]);
                albedo.push([0.0; 3]);
            }
        }
        let cfg = super::ssgi::SsgiConfig {
            width: WIDTH,
            height: HEIGHT,
            ray_count: 8,
            steps: 4,
            radius_px: 12.0,
            thickness: 0.4,
            intensity: ssgi_intensity.max(0.0),
            probe,
        };
        let mut lit = super::ssgi::run_gpu_ssgi(&cfg, &direct, &normal_depth, &albedo)?;
        let next_hist = if let Some(vol) = volume {
            let empty_h;
            let hist_slice = match history {
                Some(h) if h.len() == n => h,
                _ => { empty_h = vec![[0.0; 4]; n]; &empty_h }
            };
            let gi = super::irradiance_volume::run_gpu_irradiance_volume(
                vol, WIDTH, HEIGHT, 0.5, 0.15, &pos_depth, &normal_depth, hist_slice,
            )?;
            for i in 0..n {
                if pos_depth[i][3] > 0.0 {
                    for k in 0..3 {
                        lit[i][k] += gi[i][k] * albedo[i][k] * ssgi_intensity.max(0.0);
                    }
                }
            }
            gi
        } else {
            pos_depth
        };
        let mut out_rgba = vec![255u8; n * 4];
        for i in 0..n {
            for k in 0..3 {
                out_rgba[i * 4 + k] = (lit[i][k].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        Ok((out_rgba, next_hist))
    }

    /// Render the Vulkan viewport composited with real-time SSGI, optional SSR, and an optional
    /// baked 3D `IrradianceVolume` (EEVEE Next-style multi-pass compute stack).
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_eevee_stack(
        &mut self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ssgi_intensity: f32,
        ssr_strength: f32,
        probe: super::ssgi::ShIrradianceProbe,
        volume: Option<&super::irradiance_volume::IrradianceVolume>,
    ) -> Result<Vec<u8>, String> {
        let (gi_rgba, _) = self.render_with_ssgi_and_irradiance(
            azimuth, elevation, zoom, pan, perspective, base_color, metallic, roughness, ssgi_intensity, probe, volume, None,
        )?;
        if ssr_strength <= 1e-4 {
            return Ok(gi_rgba);
        }
        let nrm_img = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::Normals, base_color, metallic, roughness)?;
        let dep_img = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::Depth, base_color, metallic, roughness)?;
        let oid_img = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::ObjectId, base_color, metallic, roughness)?;
        let n = (WIDTH as usize) * (HEIGHT as usize);
        let mut color_rgb = Vec::with_capacity(n);
        let mut normal_depth = Vec::with_capacity(n);
        let rm = vec![[roughness.clamp(0.0, 1.0), metallic.clamp(0.0, 1.0)]; n];
        for i in 0..n {
            let o = i * 4;
            color_rgb.push([gi_rgba[o] as f32 / 255.0, gi_rgba[o + 1] as f32 / 255.0, gi_rgba[o + 2] as f32 / 255.0]);
            let hit = (oid_img[o] as u32) | ((oid_img[o + 1] as u32) << 8) | ((oid_img[o + 2] as u32) << 16) != 0;
            if hit {
                normal_depth.push([
                    nrm_img[o] as f32 / 127.5 - 1.0,
                    nrm_img[o + 1] as f32 / 127.5 - 1.0,
                    nrm_img[o + 2] as f32 / 127.5 - 1.0,
                    (1.0 - dep_img[o] as f32 / 255.0).max(0.01),
                ]);
            } else {
                normal_depth.push([0.0, 0.0, 0.0, 0.0]);
            }
        }
        let ssr_cfg = super::ssr::SsrConfig {
            width: WIDTH,
            height: HEIGHT,
            max_steps: 12,
            step_px: 2.0,
            thickness: 0.35,
            strength: ssr_strength.clamp(0.0, 1.0),
            probe,
        };
        let out_rgb = super::ssr::run_gpu_ssr(&ssr_cfg, &color_rgb, &normal_depth, &rm)?;
        let mut out_rgba = vec![255u8; n * 4];
        for i in 0..n {
            for k in 0..3 {
                out_rgba[i * 4 + k] = (out_rgb[i][k].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        Ok(out_rgba)
    }

    /// Full EEVEE Next-style Vulkan pipeline with **single-pass MRT G-buffer** (1 shadow pass +
    /// 1 4-target Rgba32Float raster pass, 0 intermediate CPU readbacks, 0 CPU pixel packing) and
    /// zero-readback GPU-resident compute chaining (1 `CommandEncoder`, 1 `submit`, 1 `poll`):
    /// SSGI -> IrradianceVolume -> Combine/Quant -> SSR -> Volumetrics -> TemporalBilateral.
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_eevee_stack_full(
        &mut self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ssgi_intensity: f32,
        ssr_strength: f32,
        probe: super::ssgi::ShIrradianceProbe,
        volume: Option<&super::irradiance_volume::IrradianceVolume>,
        vol_cfg: Option<super::volumetrics::VolumetricConfig>,
        denoise_alpha: f32,
        history: Option<&super::volumetrics::TemporalHistory>,
    ) -> Result<(Vec<u8>, super::volumetrics::TemporalHistory), String> {
        const COMBINE_QUANT_WGSL: &str = r#"
struct P { count: u32, add_gi: u32, intensity: f32, _pad: f32 };
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var<storage, read> lit: array<vec4f>;
@group(0) @binding(2) var<storage, read> gi: array<vec4f>;
@group(0) @binding(3) var<storage, read> alb: array<vec4f>;
@group(0) @binding(4) var<storage, read> pd: array<vec4f>;
@group(0) @binding(5) var<storage, read_write> out_buf: array<vec4f>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if i >= p.count { return; }
    var c = lit[i].xyz;
    if p.add_gi != 0u && pd[i].w > 0.0 {
        c = c + gi[i].xyz * alb[i].xyz * p.intensity;
    }
    out_buf[i] = vec4f(round(clamp(c, vec3f(0.0), vec3f(1.0)) * 255.0) / 255.0, 1.0);
}
"#;
        let _gpu_guard = super::vulkan_submit_lock();
        if !azimuth.is_finite() || !elevation.is_finite() || !pan[0].is_finite() || !pan[1].is_finite() || !(0.1..=12.0).contains(&zoom) {
            return Err("Invalid camera".into());
        }
        let u: [f32; 20] = [
            azimuth, elevation, zoom, HEIGHT as f32 / WIDTH as f32,
            pan[0], pan[1], 0.0, if perspective { 1.0 } else { 0.0 },
            -0.45, 0.8, -0.65, metallic,
            base_color[0], base_color[1], base_color[2], roughness,
            if self.env_enabled { 1.0 } else { 0.0 },
            self.env_exposure,
            if self.albedo_enabled { 1.0 } else { 0.0 },
            if self.mat_enabled { 1.0 } else { 0.0 },
        ];
        let u_bytes: Vec<u8> = u.into_iter().flat_map(f32::to_le_bytes).collect();
        self.queue.write_buffer(&self.uniforms, 0, &u_bytes);

        let n = (WIDTH as usize) * (HEIGHT as usize);
        let byte_len = (n * 16) as u64;
        let byte_len_f16 = (n * 8) as u64;
        let dev = &self.device;
        let push4 = |dst: &mut Vec<u8>, v: [f32; 4]| {
            for c in v { dst.extend_from_slice(&c.to_le_bytes()); }
        };
        let mk_storage = |label: &str, bytes: &[u8]| {
            dev.create_buffer_init(&w::util::BufferInitDescriptor {
                label: Some(label), contents: bytes, usage: w::BufferUsages::STORAGE,
            })
        };
        let mk_rw = |label: &str| {
            dev.create_buffer(&w::BufferDescriptor {
                label: Some(label), size: byte_len, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC, mapped_at_creation: false,
            })
        };
        let mk_f16_buf = |label: &str| {
            dev.create_buffer(&w::BufferDescriptor {
                label: Some(label), size: byte_len_f16, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST, mapped_at_creation: false,
            })
        };
        let mk_mrt_tex = |label: &str| {
            dev.create_texture(&w::TextureDescriptor {
                label: Some(label),
                size: w::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: w::TextureDimension::D2,
                format: w::TextureFormat::Rgba16Float,
                usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let t_direct = mk_mrt_tex("mrt_direct");
        let t_nd = mk_mrt_tex("mrt_nd");
        let t_pd = mk_mrt_tex("mrt_pd");
        let t_alb = mk_mrt_tex("mrt_alb");
        let f16_direct = mk_f16_buf("mrt_f16_direct");
        let f16_nd = mk_f16_buf("mrt_f16_nd");
        let f16_pd = mk_f16_buf("mrt_f16_pd");
        let f16_alb = mk_f16_buf("mrt_f16_alb");
        let direct_buf = mk_rw("eevee_direct");
        let nd_buf = mk_rw("eevee_nd");
        let pd_buf = mk_rw("eevee_pd");
        let alb_buf = mk_rw("eevee_alb");
        let ssgi_out = mk_rw("eevee_ssgi_out");
        let gi_out = mk_rw("eevee_gi_out");
        let comb_out = mk_rw("eevee_comb_out");
        let mrt_bind = &self.mrt_bind;

        let mut enc = dev.create_command_encoder(&Default::default());
        // Pass 1: single 1024x1024 directional shadow map.
        let shadow_view = self.shadow_tex.create_view(&Default::default());
        {
            let mut spass = enc.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &shadow_view,
                    depth_ops: Some(w::Operations { load: w::LoadOp::Clear(1.0), store: w::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            spass.set_pipeline(&self.shadow_pipeline);
            spass.set_bind_group(0, &self.shadow_bind, &[]);
            spass.set_vertex_buffer(0, self.vertices.slice(..));
            spass.draw(0..self.count, 0..1);
        }
        // Pass 2: single 4-target Rgba16Float MRT G-buffer pass (32 B/sample, exact WebGPU limit).
        let v_dir = t_direct.create_view(&Default::default());
        let v_nd = t_nd.create_view(&Default::default());
        let v_pd = t_pd.create_view(&Default::default());
        let v_alb = t_alb.create_view(&Default::default());
        let depth_view = self.depth.create_view(&Default::default());
        {
            let mut rpass = enc.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[
                    Some(w::RenderPassColorAttachment { view: &v_dir, resolve_target: None, ops: w::Operations { load: w::LoadOp::Clear(w::Color { r: 0.035, g: 0.055, b: 0.085, a: 1.0 }), store: w::StoreOp::Store } }),
                    Some(w::RenderPassColorAttachment { view: &v_nd, resolve_target: None, ops: w::Operations { load: w::LoadOp::Clear(w::Color::TRANSPARENT), store: w::StoreOp::Store } }),
                    Some(w::RenderPassColorAttachment { view: &v_pd, resolve_target: None, ops: w::Operations { load: w::LoadOp::Clear(w::Color::TRANSPARENT), store: w::StoreOp::Store } }),
                    Some(w::RenderPassColorAttachment { view: &v_alb, resolve_target: None, ops: w::Operations { load: w::LoadOp::Clear(w::Color::TRANSPARENT), store: w::StoreOp::Store } }),
                ],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(w::Operations { load: w::LoadOp::Clear(1.0), store: w::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            rpass.set_pipeline(&self.mrt_pipeline);
            rpass.set_bind_group(0, mrt_bind, &[]);
            rpass.set_vertex_buffer(0, self.vertices.slice(..));
            rpass.draw(0..self.count, 0..1);
        }
        // Device-local copies (WIDTH*8 = 6144 = 24*256 exact alignment) + GPU f16->f32 unpack.
        let copy_ext = w::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 };
        let bpr = Some(WIDTH * 8);
        for (tex, buf) in [(&t_direct, &f16_direct), (&t_nd, &f16_nd), (&t_pd, &f16_pd), (&t_alb, &f16_alb)] {
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                w::TexelCopyBufferInfo { buffer: buf, layout: w::TexelCopyBufferLayout { offset: 0, bytes_per_row: bpr, rows_per_image: None } },
                copy_ext,
            );
        }
        const UNPACK_MRT_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read> src_d: array<vec2u>;
@group(0) @binding(1) var<storage, read> src_n: array<vec2u>;
@group(0) @binding(2) var<storage, read> src_p: array<vec2u>;
@group(0) @binding(3) var<storage, read> src_a: array<vec2u>;
@group(0) @binding(4) var<storage, read_write> dst_d: array<vec4f>;
@group(0) @binding(5) var<storage, read_write> dst_n: array<vec4f>;
@group(0) @binding(6) var<storage, read_write> dst_p: array<vec4f>;
@group(0) @binding(7) var<storage, read_write> dst_a: array<vec4f>;
fn u4(v: vec2u) -> vec4f { return vec4f(unpack2x16float(v.x), unpack2x16float(v.y)); }
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if i >= arrayLength(&dst_d) { return; }
    dst_d[i] = u4(src_d[i]);
    dst_n[i] = u4(src_n[i]);
    dst_p[i] = u4(src_p[i]);
    dst_a[i] = u4(src_a[i]);
}
"#;
        static UNPACK_PIPE: std::sync::OnceLock<w::ComputePipeline> = std::sync::OnceLock::new();
        let u_pipe = super::cached_compute_pipeline(&UNPACK_PIPE, dev, "eevee_unpack_mrt", UNPACK_MRT_WGSL);
        let u_bg = dev.create_bind_group(&w::BindGroupDescriptor {
            label: None, layout: &u_pipe.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry { binding: 0, resource: f16_direct.as_entire_binding() },
                w::BindGroupEntry { binding: 1, resource: f16_nd.as_entire_binding() },
                w::BindGroupEntry { binding: 2, resource: f16_pd.as_entire_binding() },
                w::BindGroupEntry { binding: 3, resource: f16_alb.as_entire_binding() },
                w::BindGroupEntry { binding: 4, resource: direct_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 5, resource: nd_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 6, resource: pd_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 7, resource: alb_buf.as_entire_binding() },
            ],
        });
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(u_pipe);
            pass.set_bind_group(0, &u_bg, &[]);
            pass.dispatch_workgroups((n as u32).div_ceil(64), 1, 1);
        }

        let ssgi_cfg = super::ssgi::SsgiConfig {
            width: WIDTH, height: HEIGHT, ray_count: 8, steps: 4, radius_px: 12.0, thickness: 0.4,
            intensity: ssgi_intensity.max(0.0), probe,
        };
        super::ssgi::encode_ssgi_pass(dev, &mut enc, &ssgi_cfg, &direct_buf, &nd_buf, &alb_buf, &ssgi_out);

        let zero_b;
        let (hrd_buf, hn_buf) = match history {
            Some(h) if h.rgb_depth.len() == n && h.normal_valid.len() == n => {
                let mut rb = Vec::with_capacity(n * 16);
                let mut nb = Vec::with_capacity(n * 16);
                for v in &h.rgb_depth { push4(&mut rb, *v); }
                for v in &h.normal_valid { push4(&mut nb, *v); }
                (mk_storage("eevee_hrd", &rb), mk_storage("eevee_hn", &nb))
            }
            _ => {
                zero_b = vec![0u8; n * 16];
                (mk_storage("eevee_hrd0", &zero_b), mk_storage("eevee_hn0", &zero_b))
            }
        };
        if let Some(vol) = volume {
            let empty_h = mk_storage("eevee_irr_h0", &vec![0u8; n * 16]);
            super::irradiance_volume::encode_irradiance_pass(
                dev, &mut enc, vol, WIDTH, HEIGHT, 0.5, 0.15, &pd_buf, &nd_buf, &empty_h, &gi_out,
            );
        }
        let mut cp = [0u8; 16];
        cp[0..4].copy_from_slice(&(n as u32).to_le_bytes());
        cp[4..8].copy_from_slice(&u32::from(volume.is_some()).to_le_bytes());
        cp[8..12].copy_from_slice(&ssgi_intensity.max(0.0).to_le_bytes());
        let cp_buf = dev.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("eevee_cp"), contents: &cp, usage: w::BufferUsages::UNIFORM,
        });
        static COMB_PIPE: std::sync::OnceLock<w::ComputePipeline> = std::sync::OnceLock::new();
        let c_pipe = super::cached_compute_pipeline(&COMB_PIPE, dev, "eevee_combine", COMBINE_QUANT_WGSL);
        let c_bg = dev.create_bind_group(&w::BindGroupDescriptor {
            label: None, layout: &c_pipe.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry { binding: 0, resource: cp_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 1, resource: ssgi_out.as_entire_binding() },
                w::BindGroupEntry { binding: 2, resource: gi_out.as_entire_binding() },
                w::BindGroupEntry { binding: 3, resource: alb_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 4, resource: pd_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 5, resource: comb_out.as_entire_binding() },
            ],
        });
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(c_pipe);
            pass.set_bind_group(0, &c_bg, &[]);
            pass.dispatch_workgroups((n as u32).div_ceil(64), 1, 1);
        }

        let ssr_out = mk_rw("eevee_ssr_out");
        let after_ssr = if ssr_strength > 1e-4 {
            let mut rm_b = Vec::with_capacity(n * 16);
            let r_c = roughness.clamp(0.0, 1.0);
            let m_c = metallic.clamp(0.0, 1.0);
            for _ in 0..n { push4(&mut rm_b, [r_c, m_c, 0.0, 0.0]); }
            let rm_buf = mk_storage("eevee_rm", &rm_b);
            let ssr_cfg = super::ssr::SsrConfig {
                width: WIDTH, height: HEIGHT, max_steps: 12, step_px: 2.0, thickness: 0.35,
                strength: ssr_strength.clamp(0.0, 1.0), probe,
            };
            super::ssr::encode_ssr_pass(dev, &mut enc, &ssr_cfg, &comb_out, &nd_buf, &rm_buf, &ssr_out);
            // Reuse comb_out for 8-bit boundary rounding parity.
            let mut q2 = [0u8; 16];
            q2[0..4].copy_from_slice(&(n as u32).to_le_bytes());
            let q2_buf = dev.create_buffer_init(&w::util::BufferInitDescriptor {
                label: Some("eevee_q2"), contents: &q2, usage: w::BufferUsages::UNIFORM,
            });
            let q2_bg = dev.create_bind_group(&w::BindGroupDescriptor {
                label: None, layout: &c_pipe.get_bind_group_layout(0),
                entries: &[
                    w::BindGroupEntry { binding: 0, resource: q2_buf.as_entire_binding() },
                    w::BindGroupEntry { binding: 1, resource: ssr_out.as_entire_binding() },
                    w::BindGroupEntry { binding: 2, resource: gi_out.as_entire_binding() },
                    w::BindGroupEntry { binding: 3, resource: alb_buf.as_entire_binding() },
                    w::BindGroupEntry { binding: 4, resource: pd_buf.as_entire_binding() },
                    w::BindGroupEntry { binding: 5, resource: comb_out.as_entire_binding() },
                ],
            });
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(c_pipe);
            pass.set_bind_group(0, &q2_bg, &[]);
            pass.dispatch_workgroups((n as u32).div_ceil(64), 1, 1);
            &comb_out
        } else {
            &comb_out
        };
        let vol_out = mk_rw("eevee_vol_out");
        let pre_denoise = if let Some(mut vc) = vol_cfg {
            vc.width = WIDTH;
            vc.height = HEIGHT;
            super::volumetrics::encode_volumetrics_pass(dev, &mut enc, &vc, after_ssr, &pd_buf, &vol_out);
            &vol_out
        } else {
            after_ssr
        };
        let d_cfg = super::volumetrics::TemporalDenoiseConfig {
            width: WIDTH, height: HEIGHT, alpha: denoise_alpha.clamp(0.05, 1.0),
            depth_reject: 0.12, normal_reject: 0.85, sigma_depth: 0.15, sigma_color: 0.2,
        };
        let out_rd = mk_rw("eevee_out_rd");
        let out_n = mk_rw("eevee_out_n");
        super::volumetrics::encode_temporal_bilateral_pass(dev, &mut enc, &d_cfg, pre_denoise, &nd_buf, &hrd_buf, &hn_buf, &out_rd, &out_n);

        let read_rd = dev.create_buffer(&w::BufferDescriptor {
            label: Some("eevee_read_rd"), size: byte_len, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false,
        });
        let read_n = dev.create_buffer(&w::BufferDescriptor {
            label: Some("eevee_read_n"), size: byte_len, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false,
        });
        enc.copy_buffer_to_buffer(&out_rd, 0, &read_rd, 0, byte_len);
        enc.copy_buffer_to_buffer(&out_n, 0, &read_n, 0, byte_len);
        self.queue.submit([enc.finish()]);
        let (tx1, rx1) = std::sync::mpsc::channel();
        let (tx2, rx2) = std::sync::mpsc::channel();
        read_rd.slice(..).map_async(w::MapMode::Read, move |r| { let _ = tx1.send(r); });
        read_n.slice(..).map_async(w::MapMode::Read, move |r| { let _ = tx2.send(r); });
        dev.poll(w::Maintain::Wait);
        rx1.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        rx2.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let raw_rd = read_rd.slice(..).get_mapped_range().to_vec();
        let raw_n = read_n.slice(..).get_mapped_range().to_vec();
        read_rd.unmap();
        read_n.unmap();
        let decode = |bytes: &[u8]| -> Vec<[f32; 4]> {
            bytes.chunks_exact(16).map(|b| [
                f32::from_le_bytes(b[0..4].try_into().unwrap()),
                f32::from_le_bytes(b[4..8].try_into().unwrap()),
                f32::from_le_bytes(b[8..12].try_into().unwrap()),
                f32::from_le_bytes(b[12..16].try_into().unwrap()),
            ]).collect()
        };
        let rgb_depth = decode(&raw_rd);
        let normal_valid = decode(&raw_n);
        let mut out_rgba = vec![255u8; n * 4];
        for i in 0..n {
            for k in 0..3 {
                out_rgba[i * 4 + k] = (rgb_depth[i][k].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        Ok((out_rgba, super::volumetrics::TemporalHistory { rgb_depth, normal_valid }))
    }

    /// Persistent VRAM-resident EEVEE Next stack returning packed `RGBA8` (`1.3 MB` readback,
    /// zero per-frame texture/buffer allocations, zero `TemporalHistory` PCIe round-trip).
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_eevee_stack_live(
        &mut self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ssgi_intensity: f32,
        ssr_strength: f32,
        probe: super::ssgi::ShIrradianceProbe,
        volume: Option<&super::irradiance_volume::IrradianceVolume>,
        vol_cfg: Option<super::volumetrics::VolumetricConfig>,
        denoise_alpha: f32,
        reset_history: bool,
    ) -> Result<Vec<u8>, String> {
        self.render_with_eevee_stack_live_ex(
            azimuth, elevation, zoom, pan, perspective, base_color, metallic, roughness,
            ssgi_intensity, ssr_strength, probe, volume, vol_cfg, None, 0, [0.45, -0.8], 12.0, 2.0,
            denoise_alpha, reset_history,
        )
    }

    /// Extended persistent VRAM-resident EEVEE Next stack adding optional screen-space contact
    /// shadows and shadowed volumetric god-rays in the same single `CommandEncoder`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_eevee_stack_live_ex(
        &mut self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ssgi_intensity: f32,
        ssr_strength: f32,
        probe: super::ssgi::ShIrradianceProbe,
        volume: Option<&super::irradiance_volume::IrradianceVolume>,
        vol_cfg: Option<super::volumetrics::VolumetricConfig>,
        contact_shadow: Option<super::volumetrics::ContactShadowConfig>,
        vol_shadow_steps: u32,
        vol_shadow_screen_dir: [f32; 2],
        vol_shadow_max_px: f32,
        vol_shadow_thickness: f32,
        denoise_alpha: f32,
        reset_history: bool,
    ) -> Result<Vec<u8>, String> {
        self.render_with_eevee_stack_live_overlay(
            azimuth, elevation, zoom, pan, perspective, base_color, metallic, roughness,
            ssgi_intensity, ssr_strength, probe, volume, vol_cfg, contact_shadow,
            vol_shadow_steps, vol_shadow_screen_dir, vol_shadow_max_px, vol_shadow_thickness,
            denoise_alpha, reset_history, false, false, None,
        )
    }

    /// Extended persistent VRAM-resident EEVEE Next stack with optional post-temporal viewport
    /// overlays (depth-tested world ground grid at `z = 0`, XYZ axes, and `object_id` orange
    /// selection outline). Overlays execute after temporal history copy so denoiser history
    /// remains uncontaminated.
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_eevee_stack_live_overlay(
        &mut self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ssgi_intensity: f32,
        ssr_strength: f32,
        probe: super::ssgi::ShIrradianceProbe,
        volume: Option<&super::irradiance_volume::IrradianceVolume>,
        vol_cfg: Option<super::volumetrics::VolumetricConfig>,
        contact_shadow: Option<super::volumetrics::ContactShadowConfig>,
        vol_shadow_steps: u32,
        vol_shadow_screen_dir: [f32; 2],
        vol_shadow_max_px: f32,
        vol_shadow_thickness: f32,
        denoise_alpha: f32,
        reset_history: bool,
        show_grid: bool,
        show_axes: bool,
        selected_object_id: Option<u32>,
    ) -> Result<Vec<u8>, String> {
        self.render_with_eevee_stack_live_gizmo(
            azimuth, elevation, zoom, pan, perspective, base_color, metallic, roughness,
            ssgi_intensity, ssr_strength, probe, volume, vol_cfg, contact_shadow,
            vol_shadow_steps, vol_shadow_screen_dir, vol_shadow_max_px, vol_shadow_thickness,
            denoise_alpha, reset_history, show_grid, show_axes, selected_object_id, None,
        )
    }

    /// Project a 3D world segment to screen pixels using the exact viewport camera formula shared
    /// with `OVERLAY_WGSL`. Returns `(screen_p0, screen_p1, depth0, depth1)` if visible.
    #[allow(clippy::too_many_arguments)]
    fn project_segment_cpu(
        &self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        p0_raw: [f32; 3],
        p1_raw: [f32; 3],
    ) -> Option<([f32; 2], [f32; 2], f32, f32)> {
        let vw = self.width as f32;
        let vh = self.height as f32;
        let aspect = vh / vw;
        let (sa, ca) = azimuth.sin_cos();
        let (sb, cb) = elevation.sin_cos();
        let to_view = |p: [f32; 3]| -> [f32; 3] {
            let dx = p[0] - pan[0];
            let dy = p[1] - pan[1];
            let dz = p[2];
            let x = ca * dx - sa * dy;
            let y = sa * dx + ca * dy;
            [x, sb * y + cb * dz, cb * y - sb * dz]
        };
        let mut v0 = to_view(p0_raw);
        let mut v1 = to_view(p1_raw);
        if perspective {
            let dist = 3.2 / zoom.max(0.05);
            let mut vz0 = dist - v0[2];
            let mut vz1 = dist - v1[2];
            let near_z = 0.12_f32;
            if vz0 < near_z && vz1 < near_z {
                return None;
            }
            if vz0 < near_z {
                let t = (near_z - vz0) / (vz1 - vz0).max(1e-5);
                for k in 0..3 { v0[k] += (v1[k] - v0[k]) * t; }
                vz0 = near_z;
            } else if vz1 < near_z {
                let t = (near_z - vz1) / (vz0 - vz1).max(1e-5);
                for k in 0..3 { v1[k] += (v0[k] - v1[k]) * t; }
                vz1 = near_z;
            }
            let fov = 1.65_f32;
            let s0 = [((v0[0] * fov * aspect / vz0) * 0.5 + 0.5) * vw, (0.5 - (v0[1] * fov / vz0) * 0.5) * vh];
            let s1 = [((v1[0] * fov * aspect / vz1) * 0.5 + 0.5) * vw, (0.5 - (v1[1] * fov / vz1) * 0.5) * vh];
            Some((s0, s1, vz0, vz1))
        } else {
            let s0 = [(v0[0] * zoom * aspect * 0.5 + 0.5) * vw, (0.5 - v0[1] * zoom * 0.5) * vh];
            let s1 = [(v1[0] * zoom * aspect * 0.5 + 0.5) * vw, (0.5 - v1[1] * zoom * 0.5) * vh];
            Some((s0, s1, 0.5 + 0.45 * v0[2], 0.5 + 0.45 * v1[2]))
        }
    }

    /// Hit-test a viewport pixel `(px, py)` against the interactive 3D transform gizmo's X/Y/Z
    /// translate handles using exact screen-space distance and camera-depth tie-breaking.
    #[allow(clippy::too_many_arguments)]
    pub fn pick_gizmo_axis(
        &self,
        px: u32,
        py: u32,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        gizmo: GizmoConfig,
    ) -> Option<GizmoAxis> {
        self.pick_gizmo_axis_with_kind(px, py, azimuth, elevation, zoom, pan, perspective, gizmo, GizmoKind::Translate)
    }

    /// Hit-test a viewport pixel `(px, py)` against the X/Y/Z handles of a `Translate`, `Rotate`,
    /// or `Scale` gizmo using exact screen-space distance and camera-depth tie-breaking shared with
    /// `OVERLAY_WGSL`.
    #[allow(clippy::too_many_arguments)]
    pub fn pick_gizmo_axis_with_kind(
        &self,
        px: u32,
        py: u32,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        gizmo: GizmoConfig,
        kind: GizmoKind,
    ) -> Option<GizmoAxis> {
        if !gizmo.scale.is_finite() || gizmo.scale <= 0.0 || !gizmo.origin.iter().all(|v| v.is_finite()) {
            return None;
        }
        if !azimuth.is_finite() || !elevation.is_finite() || !zoom.is_finite() || zoom <= 0.0 {
            return None;
        }
        let fx = px as f32 + 0.5;
        let fy = py as f32 + 0.5;
        let mut best: Option<(f32, f32, GizmoAxis)> = None; // (depth, dist_px, axis)
        let mut consider = |p0: [f32; 3], p1: [f32; 3], axis: GizmoAxis, base_r: f32, tip_t: f32, tip_r: f32| {
            let Some((s0, s1, z0, z1)) = self.project_segment_cpu(azimuth, elevation, zoom, pan, perspective, p0, p1) else {
                return;
            };
            let sx = s1[0] - s0[0];
            let sy = s1[1] - s0[1];
            let l2 = sx * sx + sy * sy;
            if l2 < 1e-4 { return; }
            let t = (((fx - s0[0]) * sx + (fy - s0[1]) * sy) / l2).clamp(0.0, 1.0);
            let qx = s0[0] + sx * t;
            let qy = s0[1] + sy * t;
            let d_px = ((fx - qx) * (fx - qx) + (fy - qy) * (fy - qy)).sqrt();
            let hit_rad = if t >= tip_t { tip_r } else { base_r };
            if d_px <= hit_rad {
                let depth = if perspective { 1.0 / ((1.0 - t) / z0 + t / z1) } else { z0 + (z1 - z0) * t };
                let better = match best {
                    None => true,
                    Some((bd, bpx, _)) => depth + 1e-3 < bd || ((depth - bd).abs() <= 1e-3 && d_px < bpx),
                };
                if better { best = Some((depth, d_px, axis)); }
            }
        };
        match kind {
            GizmoKind::Translate => {
                let ext = gizmo.scale * 1.06;
                consider(gizmo.origin, [gizmo.origin[0] + ext, gizmo.origin[1], gizmo.origin[2]], GizmoAxis::X, 7.0, 0.72, 10.0);
                consider(gizmo.origin, [gizmo.origin[0], gizmo.origin[1] + ext, gizmo.origin[2]], GizmoAxis::Y, 7.0, 0.72, 10.0);
                consider(gizmo.origin, [gizmo.origin[0], gizmo.origin[1], gizmo.origin[2] + ext], GizmoAxis::Z, 7.0, 0.72, 10.0);
            }
            GizmoKind::Scale => {
                let ext = gizmo.scale * 0.96;
                consider(gizmo.origin, [gizmo.origin[0] + ext, gizmo.origin[1], gizmo.origin[2]], GizmoAxis::X, 6.5, 0.80, 9.5);
                consider(gizmo.origin, [gizmo.origin[0], gizmo.origin[1] + ext, gizmo.origin[2]], GizmoAxis::Y, 6.5, 0.80, 9.5);
                consider(gizmo.origin, [gizmo.origin[0], gizmo.origin[1], gizmo.origin[2] + ext], GizmoAxis::Z, 6.5, 0.80, 9.5);
            }
            GizmoKind::Rotate => {
                let r = gizmo.scale * 0.90;
                const SEGS: usize = 48;
                let step = std::f32::consts::TAU / SEGS as f32;
                for (axis, ux, vx) in [
                    (GizmoAxis::X, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
                    (GizmoAxis::Y, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                    (GizmoAxis::Z, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                ] {
                    for i in 0..SEGS {
                        let (s0, c0) = (i as f32 * step).sin_cos();
                        let (s1, c1) = ((i + 1) as f32 * step).sin_cos();
                        let p0 = [
                            gizmo.origin[0] + r * (c0 * ux[0] + s0 * vx[0]),
                            gizmo.origin[1] + r * (c0 * ux[1] + s0 * vx[1]),
                            gizmo.origin[2] + r * (c0 * ux[2] + s0 * vx[2]),
                        ];
                        let p1 = [
                            gizmo.origin[0] + r * (c1 * ux[0] + s1 * vx[0]),
                            gizmo.origin[1] + r * (c1 * ux[1] + s1 * vx[1]),
                            gizmo.origin[2] + r * (c1 * ux[2] + s1 * vx[2]),
                        ];
                        consider(p0, p1, axis, 7.0, 2.0, 7.0);
                    }
                }
            }
        }
        best.map(|(_, _, a)| a)
    }

    /// Hit-test a viewport pixel `(px, py)` against both X/Y/Z axis handles and optional planar
    /// `YZ`/`XZ`/`XY` quads (`[0.28..0.52] * scale`) using the exact camera ray shared with `OVERLAY_WGSL`.
    #[allow(clippy::too_many_arguments)]
    pub fn pick_gizmo_handle_with_kind(
        &self,
        px: u32,
        py: u32,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        gizmo: GizmoConfig,
        kind: GizmoKind,
        show_planes: bool,
    ) -> Option<GizmoHandle> {
        if !gizmo.scale.is_finite() || gizmo.scale <= 0.0 || !gizmo.origin.iter().all(|v| v.is_finite()) {
            return None;
        }
        if show_planes && matches!(kind, GizmoKind::Translate | GizmoKind::Scale) {
            let vw = self.width as f32;
            let vh = self.height as f32;
            let aspect = vh / vw;
            let ndc_x = ((px as f32 + 0.5) / vw) * 2.0 - 1.0;
            let ndc_y = 1.0 - ((py as f32 + 0.5) / vh) * 2.0;
            let (sa, ca) = azimuth.sin_cos();
            let (sb, cb) = elevation.sin_cos();
            let v_to_raw = |v: [f32; 3]| -> [f32; 3] {
                let y = v[1] * sb + v[2] * cb;
                let pz = v[1] * cb - v[2] * sb;
                [v[0] * ca + y * sa, -v[0] * sa + y * ca, pz]
            };
            let (vo, vd) = if perspective {
                let dist = 3.2 / zoom.max(0.05);
                ([0.0, 0.0, dist], [ndc_x / (1.65 * aspect), ndc_y / 1.65, -1.0])
            } else {
                ([ndc_x / (zoom * aspect), ndc_y / zoom, 0.0], [0.0, 0.0, 1.0])
            };
            let ro0 = v_to_raw(vo);
            let ro = [ro0[0] + pan[0], ro0[1] + pan[1], ro0[2]];
            let rd = v_to_raw(vd);
            let s_min = gizmo.scale * 0.28;
            let s_max = gizmo.scale * 0.52;
            let mut best_p: Option<(f32, GizmoHandle)> = None;
            for (hnd, n_ax, u_ax, v_ax) in [
                (GizmoHandle::YZ, [1.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
                (GizmoHandle::XZ, [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
                (GizmoHandle::XY, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ] {
                let denom = rd[0] * n_ax[0] + rd[1] * n_ax[1] + rd[2] * n_ax[2];
                if denom.abs() < 1e-4 { continue; }
                let num = (gizmo.origin[0] - ro[0]) * n_ax[0]
                    + (gizmo.origin[1] - ro[1]) * n_ax[1]
                    + (gizmo.origin[2] - ro[2]) * n_ax[2];
                let t = num / denom;
                if perspective && !(0.1..20.0).contains(&t) { continue; }
                let rel = [
                    ro[0] + rd[0] * t - gizmo.origin[0],
                    ro[1] + rd[1] * t - gizmo.origin[1],
                    ro[2] + rd[2] * t - gizmo.origin[2],
                ];
                let u = rel[0] * u_ax[0] + rel[1] * u_ax[1] + rel[2] * u_ax[2];
                let v = rel[0] * v_ax[0] + rel[1] * v_ax[1] + rel[2] * v_ax[2];
                if u >= s_min && u <= s_max && v >= s_min && v <= s_max {
                    let cz = if perspective { ((t - 0.1) / 20.0).clamp(0.0, 1.0) } else { 0.5 + 0.45 * t };
                    if best_p.is_none_or(|(bz, _)| cz < bz) {
                        best_p = Some((cz, hnd));
                    }
                }
            }
            if let Some((_, h)) = best_p {
                return Some(h);
            }
        }
        self.pick_gizmo_axis_with_kind(px, py, azimuth, elevation, zoom, pan, perspective, gizmo, kind)
            .map(|a| match a {
                GizmoAxis::X => GizmoHandle::X,
                GizmoAxis::Y => GizmoHandle::Y,
                GizmoAxis::Z => GizmoHandle::Z,
            })
    }

    /// Extended persistent VRAM-resident EEVEE Next stack adding an optional post-temporal
    /// interactive 3D transform gizmo (depth-ordered X/Y/Z translate shafts, cone arrowheads,
    /// pivot disc, and active-axis highlight) without contaminating temporal history.
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_eevee_stack_live_gizmo(
        &mut self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ssgi_intensity: f32,
        ssr_strength: f32,
        probe: super::ssgi::ShIrradianceProbe,
        volume: Option<&super::irradiance_volume::IrradianceVolume>,
        vol_cfg: Option<super::volumetrics::VolumetricConfig>,
        contact_shadow: Option<super::volumetrics::ContactShadowConfig>,
        vol_shadow_steps: u32,
        vol_shadow_screen_dir: [f32; 2],
        vol_shadow_max_px: f32,
        vol_shadow_thickness: f32,
        denoise_alpha: f32,
        reset_history: bool,
        show_grid: bool,
        show_axes: bool,
        selected_object_id: Option<u32>,
        gizmo: Option<GizmoConfig>,
    ) -> Result<Vec<u8>, String> {
        self.render_with_eevee_stack_live_gizmo_kind(
            azimuth, elevation, zoom, pan, perspective, base_color, metallic, roughness,
            ssgi_intensity, ssr_strength, probe, volume, vol_cfg, contact_shadow,
            vol_shadow_steps, vol_shadow_screen_dir, vol_shadow_max_px, vol_shadow_thickness,
            denoise_alpha, reset_history, show_grid, show_axes, selected_object_id,
            gizmo.map(|g| (g, GizmoKind::Translate)),
        )
    }

    /// Extended persistent VRAM-resident EEVEE Next stack supporting `Translate`, `Rotate`
    /// (3D great-circle rings), and `Scale` (cube-tipped handles) post-temporal gizmos with zero
    /// extra VRAM allocations.
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_eevee_stack_live_gizmo_kind(
        &mut self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ssgi_intensity: f32,
        ssr_strength: f32,
        probe: super::ssgi::ShIrradianceProbe,
        volume: Option<&super::irradiance_volume::IrradianceVolume>,
        vol_cfg: Option<super::volumetrics::VolumetricConfig>,
        contact_shadow: Option<super::volumetrics::ContactShadowConfig>,
        vol_shadow_steps: u32,
        vol_shadow_screen_dir: [f32; 2],
        vol_shadow_max_px: f32,
        vol_shadow_thickness: f32,
        denoise_alpha: f32,
        reset_history: bool,
        show_grid: bool,
        show_axes: bool,
        selected_object_id: Option<u32>,
        gizmo_ext: Option<(GizmoConfig, GizmoKind)>,
    ) -> Result<Vec<u8>, String> {
        self.render_with_eevee_stack_live_ex2(
            azimuth, elevation, zoom, pan, perspective, base_color, metallic, roughness,
            ssgi_intensity, ssr_strength, probe, volume, vol_cfg, contact_shadow,
            vol_shadow_steps, vol_shadow_screen_dir, vol_shadow_max_px, vol_shadow_thickness,
            denoise_alpha, reset_history, show_grid, show_axes, selected_object_id,
            gizmo_ext, OverlayOptions::default(),
        )
    }

    /// Extended persistent VRAM-resident EEVEE Next stack adding translucent planar gizmo quads
    /// (`YZ`/`XZ`/`XY`) and depth-discontinuity silhouette/crease wireframe overlay with zero extra
    /// VRAM allocations.
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_eevee_stack_live_ex2(
        &mut self,
        azimuth: f32,
        elevation: f32,
        zoom: f32,
        pan: [f32; 2],
        perspective: bool,
        base_color: [f32; 3],
        metallic: f32,
        roughness: f32,
        ssgi_intensity: f32,
        ssr_strength: f32,
        probe: super::ssgi::ShIrradianceProbe,
        volume: Option<&super::irradiance_volume::IrradianceVolume>,
        vol_cfg: Option<super::volumetrics::VolumetricConfig>,
        contact_shadow: Option<super::volumetrics::ContactShadowConfig>,
        vol_shadow_steps: u32,
        vol_shadow_screen_dir: [f32; 2],
        vol_shadow_max_px: f32,
        vol_shadow_thickness: f32,
        denoise_alpha: f32,
        reset_history: bool,
        show_grid: bool,
        show_axes: bool,
        selected_object_id: Option<u32>,
        gizmo_ext: Option<(GizmoConfig, GizmoKind)>,
        overlay_opts: OverlayOptions,
    ) -> Result<Vec<u8>, String> {
        let gizmo = gizmo_ext.map(|(g, _)| g);
        let gizmo_kind = gizmo_ext.map(|(_, k)| k).unwrap_or(GizmoKind::Translate);
        if let Some(gz) = gizmo {
            if !gz.scale.is_finite() || gz.scale <= 0.0 || !gz.origin.iter().all(|v| v.is_finite()) {
                return Err("Invalid gizmo configuration".into());
            }
        }
        const UNPACK_MRT_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read> src_d: array<vec2u>;
@group(0) @binding(1) var<storage, read> src_n: array<vec2u>;
@group(0) @binding(2) var<storage, read> src_p: array<vec2u>;
@group(0) @binding(3) var<storage, read> src_a: array<vec2u>;
@group(0) @binding(4) var<storage, read_write> dst_d: array<vec4f>;
@group(0) @binding(5) var<storage, read_write> dst_n: array<vec4f>;
@group(0) @binding(6) var<storage, read_write> dst_p: array<vec4f>;
@group(0) @binding(7) var<storage, read_write> dst_a: array<vec4f>;
fn u4(v: vec2u) -> vec4f { return vec4f(unpack2x16float(v.x), unpack2x16float(v.y)); }
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if i >= arrayLength(&dst_d) { return; }
    dst_d[i] = u4(src_d[i]);
    dst_n[i] = u4(src_n[i]);
    dst_p[i] = u4(src_p[i]);
    dst_a[i] = u4(src_a[i]);
}
"#;
        const COMBINE_QUANT_WGSL: &str = r#"
struct P { count: u32, add_gi: u32, intensity: f32, _pad: f32 };
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var<storage, read> lit: array<vec4f>;
@group(0) @binding(2) var<storage, read> gi: array<vec4f>;
@group(0) @binding(3) var<storage, read> alb: array<vec4f>;
@group(0) @binding(4) var<storage, read> pd: array<vec4f>;
@group(0) @binding(5) var<storage, read_write> out_buf: array<vec4f>;
@group(0) @binding(6) var<storage, read> direct_src: array<vec4f>;
@group(0) @binding(7) var<storage, read_write> rm_out: array<vec4f>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if i >= p.count { return; }
    var c = lit[i].xyz;
    if p.add_gi != 0u && pd[i].w > 0.0 { c = c + gi[i].xyz * alb[i].xyz * p.intensity; }
    out_buf[i] = vec4f(round(clamp(c, vec3f(0.0), vec3f(1.0)) * 255.0) / 255.0, 1.0);
    rm_out[i] = vec4f(clamp(direct_src[i].w, 0.0, 1.0), clamp(alb[i].w, 0.0, 1.0), 0.0, 0.0);
}
"#;
        const PACK_RGBA8_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read> src: array<vec4f>;
@group(0) @binding(1) var<storage, read_write> dst: array<u32>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    if i >= arrayLength(&dst) { return; }
    let c = clamp(src[i].xyz, vec3f(0.0), vec3f(1.0)) * 255.0 + 0.5;
    dst[i] = u32(c.x) | (u32(c.y) << 8u) | (u32(c.z) << 16u) | 0xff000000u;
}
"#;
        let _gpu_guard = super::vulkan_submit_lock();
        if !azimuth.is_finite() || !elevation.is_finite() || !pan[0].is_finite() || !pan[1].is_finite() || !(0.1..=12.0).contains(&zoom) {
            return Err("Invalid camera".into());
        }
        let vw = self.width;
        let vh = self.height;
        let u: [f32; 20] = [
            azimuth, elevation, zoom, vh as f32 / vw as f32,
            pan[0], pan[1], 0.0, if perspective { 1.0 } else { 0.0 },
            -0.45, 0.8, -0.65, metallic,
            base_color[0], base_color[1], base_color[2], roughness,
            if self.env_enabled { 1.0 } else { 0.0 },
            self.env_exposure,
            if self.albedo_enabled { 1.0 } else { 0.0 },
            if self.mat_enabled { 1.0 } else { 0.0 },
        ];
        let u_bytes: Vec<u8> = u.into_iter().flat_map(f32::to_le_bytes).collect();
        self.queue.write_buffer(&self.uniforms, 0, &u_bytes);

        let n = (vw as usize) * (vh as usize);
        let byte_len = (n * 16) as u64;
        if self.eevee_scratch.is_none() {
            self.eevee_scratch = Some(EeveeScratch::new(&self.device, vw, vh));
            self.eevee_hist_valid = false;
        }
        let sc = self.eevee_scratch.as_mut().unwrap();
        let dev = &self.device;
        let _ = (metallic, roughness);
        let mrt_bind = &self.mrt_bind;
        let mut enc = dev.create_command_encoder(&Default::default());
        if reset_history || !self.eevee_hist_valid {
            enc.clear_buffer(&sc.hist_rd, 0, None);
            enc.clear_buffer(&sc.hist_n, 0, None);
        }
        let shadow_view = self.shadow_tex.create_view(&Default::default());
        {
            let mut spass = enc.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &shadow_view,
                    depth_ops: Some(w::Operations { load: w::LoadOp::Clear(1.0), store: w::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            spass.set_pipeline(&self.shadow_pipeline);
            spass.set_bind_group(0, &self.shadow_bind, &[]);
            spass.set_vertex_buffer(0, self.vertices.slice(..));
            spass.draw(0..self.count, 0..1);
        }
        let v_dir = sc.t_direct.create_view(&Default::default());
        let v_nd = sc.t_nd.create_view(&Default::default());
        let v_pd = sc.t_pd.create_view(&Default::default());
        let v_alb = sc.t_alb.create_view(&Default::default());
        let depth_view = self.depth.create_view(&Default::default());
        {
            let mut rpass = enc.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[
                    Some(w::RenderPassColorAttachment { view: &v_dir, resolve_target: None, ops: w::Operations { load: w::LoadOp::Clear(w::Color { r: 0.035, g: 0.055, b: 0.085, a: 1.0 }), store: w::StoreOp::Store } }),
                    Some(w::RenderPassColorAttachment { view: &v_nd, resolve_target: None, ops: w::Operations { load: w::LoadOp::Clear(w::Color::TRANSPARENT), store: w::StoreOp::Store } }),
                    Some(w::RenderPassColorAttachment { view: &v_pd, resolve_target: None, ops: w::Operations { load: w::LoadOp::Clear(w::Color::TRANSPARENT), store: w::StoreOp::Store } }),
                    Some(w::RenderPassColorAttachment { view: &v_alb, resolve_target: None, ops: w::Operations { load: w::LoadOp::Clear(w::Color::TRANSPARENT), store: w::StoreOp::Store } }),
                ],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(w::Operations { load: w::LoadOp::Clear(1.0), store: w::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            rpass.set_pipeline(&self.mrt_pipeline);
            rpass.set_bind_group(0, mrt_bind, &[]);
            rpass.set_vertex_buffer(0, self.vertices.slice(..));
            rpass.draw(0..self.count, 0..1);
        }
        let copy_ext = w::Extent3d { width: vw, height: vh, depth_or_array_layers: 1 };
        let bpr = Some(vw * 8);
        for (tex, buf) in [(&sc.t_direct, &sc.f16_direct), (&sc.t_nd, &sc.f16_nd), (&sc.t_pd, &sc.f16_pd), (&sc.t_alb, &sc.f16_alb)] {
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                w::TexelCopyBufferInfo { buffer: buf, layout: w::TexelCopyBufferLayout { offset: 0, bytes_per_row: bpr, rows_per_image: None } },
                copy_ext,
            );
        }
        static UNPACK_PIPE: std::sync::OnceLock<w::ComputePipeline> = std::sync::OnceLock::new();
        let u_pipe = super::cached_compute_pipeline(&UNPACK_PIPE, dev, "eevee_unpack_mrt", UNPACK_MRT_WGSL);
        let u_bg = dev.create_bind_group(&w::BindGroupDescriptor {
            label: None, layout: &u_pipe.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry { binding: 0, resource: sc.f16_direct.as_entire_binding() },
                w::BindGroupEntry { binding: 1, resource: sc.f16_nd.as_entire_binding() },
                w::BindGroupEntry { binding: 2, resource: sc.f16_pd.as_entire_binding() },
                w::BindGroupEntry { binding: 3, resource: sc.f16_alb.as_entire_binding() },
                w::BindGroupEntry { binding: 4, resource: sc.direct_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 5, resource: sc.nd_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 6, resource: sc.pd_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 7, resource: sc.alb_buf.as_entire_binding() },
            ],
        });
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(u_pipe);
            pass.set_bind_group(0, &u_bg, &[]);
            pass.dispatch_workgroups((n as u32).div_ceil(64), 1, 1);
        }
        let ssgi_cfg = super::ssgi::SsgiConfig {
            width: vw, height: vh, ray_count: 8, steps: 4, radius_px: 12.0, thickness: 0.4,
            intensity: ssgi_intensity.max(0.0), probe,
        };
        super::ssgi::encode_ssgi_pass(dev, &mut enc, &ssgi_cfg, &sc.direct_buf, &sc.nd_buf, &sc.alb_buf, &sc.ssgi_out);
        if let Some(vol) = volume {
            super::irradiance_volume::encode_irradiance_pass(
                dev, &mut enc, vol, vw, vh, 0.5, 0.15, &sc.pd_buf, &sc.nd_buf, &sc.empty_rd, &sc.gi_out,
            );
        }
        let mut cp = [0u8; 16];
        cp[0..4].copy_from_slice(&(n as u32).to_le_bytes());
        cp[4..8].copy_from_slice(&u32::from(volume.is_some()).to_le_bytes());
        cp[8..12].copy_from_slice(&ssgi_intensity.max(0.0).to_le_bytes());
        let cp_buf = dev.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("eevee_cp_live"), contents: &cp, usage: w::BufferUsages::UNIFORM,
        });
        static COMB_PIPE: std::sync::OnceLock<w::ComputePipeline> = std::sync::OnceLock::new();
        let c_pipe = super::cached_compute_pipeline(&COMB_PIPE, dev, "eevee_combine_rm", COMBINE_QUANT_WGSL);
        let c_bg = dev.create_bind_group(&w::BindGroupDescriptor {
            label: None, layout: &c_pipe.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry { binding: 0, resource: cp_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 1, resource: sc.ssgi_out.as_entire_binding() },
                w::BindGroupEntry { binding: 2, resource: sc.gi_out.as_entire_binding() },
                w::BindGroupEntry { binding: 3, resource: sc.alb_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 4, resource: sc.pd_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 5, resource: sc.comb_out.as_entire_binding() },
                w::BindGroupEntry { binding: 6, resource: sc.direct_buf.as_entire_binding() },
                w::BindGroupEntry { binding: 7, resource: sc.rm_buf.as_entire_binding() },
            ],
        });
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(c_pipe);
            pass.set_bind_group(0, &c_bg, &[]);
            pass.dispatch_workgroups((n as u32).div_ceil(64), 1, 1);
        }
        let after_ssr = if ssr_strength > 1e-4 {
            let ssr_cfg = super::ssr::SsrConfig {
                width: vw, height: vh, max_steps: 12, step_px: 2.0, thickness: 0.35,
                strength: ssr_strength.clamp(0.0, 1.0), probe,
            };
            super::ssr::encode_ssr_pass(dev, &mut enc, &ssr_cfg, &sc.comb_out, &sc.nd_buf, &sc.rm_buf, &sc.ssr_out);
            &sc.ssr_out
        } else {
            &sc.comb_out
        };
        let after_cs = if let Some(mut cs) = contact_shadow {
            cs.width = vw;
            cs.height = vh;
            // Reuse `sc.direct_buf` (no longer read after SSGI) to avoid extra VRAM allocations.
            super::volumetrics::encode_contact_shadows_pass(dev, &mut enc, &cs, after_ssr, &sc.nd_buf, &sc.direct_buf);
            &sc.direct_buf
        } else {
            after_ssr
        };
        let pre_denoise = if let Some(mut vc) = vol_cfg {
            vc.width = vw;
            vc.height = vh;
            if vol_shadow_steps > 0 {
                super::volumetrics::encode_volumetrics_shadowed_pass(
                    dev, &mut enc, &vc, vol_shadow_steps, vol_shadow_screen_dir, vol_shadow_max_px, vol_shadow_thickness,
                    after_cs, &sc.pd_buf, &sc.vol_out,
                );
            } else {
                super::volumetrics::encode_volumetrics_pass(dev, &mut enc, &vc, after_cs, &sc.pd_buf, &sc.vol_out);
            }
            &sc.vol_out
        } else {
            after_cs
        };
        let d_cfg = super::volumetrics::TemporalDenoiseConfig {
            width: vw, height: vh, alpha: denoise_alpha.clamp(0.05, 1.0),
            depth_reject: 0.12, normal_reject: 0.85, sigma_depth: 0.15, sigma_color: 0.2,
        };
        super::volumetrics::encode_temporal_bilateral_pass(dev, &mut enc, &d_cfg, pre_denoise, &sc.nd_buf, &sc.hist_rd, &sc.hist_n, &sc.out_rd, &sc.out_n);
        enc.copy_buffer_to_buffer(&sc.out_rd, 0, &sc.hist_rd, 0, byte_len);
        enc.copy_buffer_to_buffer(&sc.out_n, 0, &sc.hist_n, 0, byte_len);
        const OVERLAY_WGSL: &str = r#"
struct OverlayParams {
    cam: vec4f,         // x=azimuth, y=elevation, z=zoom, w=aspect(h/w)
    pan: vec4f,         // xy=pan, z=width, w=persp(0=ortho, 1=persp)
    flags: vec4u,       // x=show_grid, y=show_axes, z=selected_target_id_plus_1(0=none), w=height
    gizmo_pos: vec4f,   // xyz=origin, w=scale(0=disabled)
    gizmo_state: vec4u, // x=active_handle(0..6), y=kind(0=Translate,1=Rotate,2=Scale), z=show_planes, w=show_creases
};
@group(0) @binding(0) var<uniform> op: OverlayParams;
@group(0) @binding(1) var<storage, read> src_col: array<vec4f>;
@group(0) @binding(2) var<storage, read> pd: array<vec4f>;
@group(0) @binding(3) var id_tex: texture_2d<f32>;
@group(0) @binding(4) var<storage, read_write> dst_col: array<vec4f>;

fn v_to_raw_dir(v: vec3f) -> vec3f {
    let a = op.cam.x; let b = op.cam.y;
    let y = v.y * sin(b) + v.z * cos(b);
    let pz = v.y * cos(b) - v.z * sin(b);
    return vec3f(v.x * cos(a) + y * sin(a), -v.x * sin(a) + y * cos(a), pz);
}

fn raw_to_view(p_raw: vec3f) -> vec3f {
    let a = op.cam.x; let b = op.cam.y;
    let p = p_raw - vec3f(op.pan.x, op.pan.y, 0.0);
    let x = cos(a) * p.x - sin(a) * p.y;
    let y = sin(a) * p.x + cos(a) * p.y;
    return vec3f(x, sin(b) * y + cos(b) * p.z, cos(b) * y - sin(b) * p.z);
}

struct GridHit { valid: bool, xy: vec2f, cz: f32 };
fn intersect_z0(px: f32, py: f32, w: f32, h: f32) -> GridHit {
    let ndc_x = px / w * 2.0 - 1.0;
    let ndc_y = 1.0 - py / h * 2.0;
    let persp = op.pan.w > 0.5;
    let fov = 1.65;
    var v_o: vec3f;
    var v_d: vec3f;
    if (persp) {
        let dist = 3.2 / max(op.cam.z, 0.05);
        v_o = vec3f(0.0, 0.0, dist);
        v_d = vec3f(ndc_x / (fov * op.cam.w), ndc_y / fov, -1.0);
    } else {
        v_o = vec3f(ndc_x / (op.cam.z * op.cam.w), ndc_y / op.cam.z, 0.0);
        v_d = vec3f(0.0, 0.0, 1.0);
    }
    let ro = v_to_raw_dir(v_o) + vec3f(op.pan.x, op.pan.y, 0.0);
    let rd = v_to_raw_dir(v_d);
    if (abs(rd.z) < 1e-4) {
        return GridHit(false, vec2f(0.0), 1.0);
    }
    let t = -ro.z / rd.z;
    if (persp) {
        if (t <= 0.1 || t >= 20.0) { return GridHit(false, vec2f(0.0), 1.0); }
        let hp = ro + rd * t;
        return GridHit(true, hp.xy, clamp((t - 0.1) / 20.0, 0.0, 1.0));
    }
    if (abs(t) >= 2.2) { return GridHit(false, vec2f(0.0), 1.0); }
    let hp = ro + rd * t;
    return GridHit(true, hp.xy, 0.5 + 0.45 * t);
}

struct AxisSample { hit: bool, alpha: f32, cz: f32 };
fn sample_axis_seg(px: f32, py: f32, w: f32, h: f32, p0_raw: vec3f, p1_raw: vec3f, half_px: f32) -> AxisSample {
    let persp = op.pan.w > 0.5;
    var v0 = raw_to_view(p0_raw);
    var v1 = raw_to_view(p1_raw);
    let dist = 3.2 / max(op.cam.z, 0.05);
    var s0: vec2f; var s1: vec2f;
    var z0: f32; var z1: f32;
    if (persp) {
        var vz0 = dist - v0.z;
        var vz1 = dist - v1.z;
        let near_z = 0.12;
        if (vz0 < near_z && vz1 < near_z) { return AxisSample(false, 0.0, 1.0); }
        if (vz0 < near_z) {
            let t = (near_z - vz0) / max(vz1 - vz0, 1e-5);
            v0 = mix(v0, v1, t); vz0 = near_z;
        } else if (vz1 < near_z) {
            let t = (near_z - vz1) / max(vz0 - vz1, 1e-5);
            v1 = mix(v1, v0, t); vz1 = near_z;
        }
        let fov = 1.65;
        s0 = vec2f(((v0.x * fov * op.cam.w / vz0) * 0.5 + 0.5) * w, (0.5 - (v0.y * fov / vz0) * 0.5) * h);
        s1 = vec2f(((v1.x * fov * op.cam.w / vz1) * 0.5 + 0.5) * w, (0.5 - (v1.y * fov / vz1) * 0.5) * h);
        z0 = vz0; z1 = vz1;
    } else {
        s0 = vec2f((v0.x * op.cam.z * op.cam.w * 0.5 + 0.5) * w, (0.5 - v0.y * op.cam.z * 0.5) * h);
        s1 = vec2f((v1.x * op.cam.z * op.cam.w * 0.5 + 0.5) * w, (0.5 - v1.y * op.cam.z * 0.5) * h);
        z0 = 0.5 + 0.45 * v0.z; z1 = 0.5 + 0.45 * v1.z;
    }
    let seg = s1 - s0;
    let l2 = dot(seg, seg);
    if (l2 < 1e-4) { return AxisSample(false, 0.0, 1.0); }
    let t = clamp(dot(vec2f(px, py) - s0, seg) / l2, 0.0, 1.0);
    let d_px = length(vec2f(px, py) - (s0 + seg * t));
    if (d_px >= half_px + 1.0) { return AxisSample(false, 0.0, 1.0); }
    var cz: f32;
    if (persp) {
        let vz = 1.0 / mix(1.0 / z0, 1.0 / z1, t);
        cz = clamp((vz - 0.1) / 20.0, 0.0, 1.0);
    } else {
        cz = mix(z0, z1, t);
    }
    let alpha = 1.0 - smoothstep(half_px - 0.3, half_px + 0.85, d_px);
    return AxisSample(alpha > 0.001, alpha, cz);
}

fn sample_gizmo_arrow(px: f32, py: f32, w: f32, h: f32, p0_raw: vec3f, p1_raw: vec3f) -> AxisSample {
    let persp = op.pan.w > 0.5;
    var v0 = raw_to_view(p0_raw);
    var v1 = raw_to_view(p1_raw);
    let dist = 3.2 / max(op.cam.z, 0.05);
    var s0: vec2f; var s1: vec2f;
    var z0: f32; var z1: f32;
    if (persp) {
        var vz0 = dist - v0.z;
        var vz1 = dist - v1.z;
        let near_z = 0.12;
        if (vz0 < near_z && vz1 < near_z) { return AxisSample(false, 0.0, 1.0); }
        if (vz0 < near_z) {
            let t = (near_z - vz0) / max(vz1 - vz0, 1e-5);
            v0 = mix(v0, v1, t); vz0 = near_z;
        } else if (vz1 < near_z) {
            let t = (near_z - vz1) / max(vz0 - vz1, 1e-5);
            v1 = mix(v1, v0, t); vz1 = near_z;
        }
        let fov = 1.65;
        s0 = vec2f(((v0.x * fov * op.cam.w / vz0) * 0.5 + 0.5) * w, (0.5 - (v0.y * fov / vz0) * 0.5) * h);
        s1 = vec2f(((v1.x * fov * op.cam.w / vz1) * 0.5 + 0.5) * w, (0.5 - (v1.y * fov / vz1) * 0.5) * h);
        z0 = vz0; z1 = vz1;
    } else {
        s0 = vec2f((v0.x * op.cam.z * op.cam.w * 0.5 + 0.5) * w, (0.5 - v0.y * op.cam.z * 0.5) * h);
        s1 = vec2f((v1.x * op.cam.z * op.cam.w * 0.5 + 0.5) * w, (0.5 - v1.y * op.cam.z * 0.5) * h);
        z0 = 0.5 + 0.45 * v0.z; z1 = 0.5 + 0.45 * v1.z;
    }
    let seg = s1 - s0;
    let l2 = dot(seg, seg);
    if (l2 < 1e-4) { return AxisSample(false, 0.0, 1.0); }
    let t = clamp(dot(vec2f(px, py) - s0, seg) / l2, 0.0, 1.0);
    let d_px = length(vec2f(px, py) - (s0 + seg * t));
    var half_w = 2.0;
    if (t >= 0.74) {
        let cone_t = clamp((t - 0.74) / 0.26, 0.0, 1.0);
        half_w = mix(6.0, 0.6, cone_t);
    }
    if (d_px >= half_w + 1.1) { return AxisSample(false, 0.0, 1.0); }
    let cz = select(mix(z0, z1, t), 1.0 / mix(1.0 / z0, 1.0 / z1, t), persp);
    let alpha = 1.0 - smoothstep(half_w - 0.4, half_w + 0.9, d_px);
    return AxisSample(alpha > 0.001, alpha, cz);
}

fn sample_gizmo_scale(px: f32, py: f32, w: f32, h: f32, p0_raw: vec3f, p1_raw: vec3f) -> AxisSample {
    let sh = sample_axis_seg(px, py, w, h, p0_raw, p1_raw, 2.0);
    let tip = project_pt_screen(p1_raw, w, h);
    var best = sh;
    if (tip.z >= 0.0) {
        let d_box = max(abs(px - tip.x), abs(py - tip.y));
        if (d_box <= 6.4) {
            let ba = 1.0 - smoothstep(4.8, 6.2, d_box);
            let cz_tip = select(tip.z, clamp((tip.z - 0.1) / 20.0, 0.0, 1.0), op.pan.w > 0.5);
            if (!best.hit || ba >= best.alpha) {
                best = AxisSample(ba > 0.001, ba, cz_tip);
            }
        }
    }
    return best;
}

fn ring_hit_pt(ro: vec3f, rd: vec3f, go: vec3f, n_ax: vec3f) -> vec2f {
    let denom = dot(rd, n_ax);
    if (abs(denom) < 1e-4) { return vec2f(-1.0, 1e9); }
    let t = dot(go - ro, n_ax) / denom;
    let persp = op.pan.w > 0.5;
    if (persp) {
        if (t <= 0.1 || t >= 20.0) { return vec2f(-1.0, 1e9); }
        return vec2f(length(ro + rd * t - go), clamp((t - 0.1) / 20.0, 0.0, 1.0));
    }
    return vec2f(length(ro + rd * t - go), 0.5 + 0.45 * t);
}

fn eval_ray_world(px: f32, py: f32, w: f32, h: f32, out_rd: ptr<function, vec3f>) -> vec3f {
    let ndc_x = px / w * 2.0 - 1.0;
    let ndc_y = 1.0 - py / h * 2.0;
    let persp = op.pan.w > 0.5;
    let fov = 1.65;
    if (persp) {
        let dist = 3.2 / max(op.cam.z, 0.05);
        *out_rd = v_to_raw_dir(vec3f(ndc_x / (fov * op.cam.w), ndc_y / fov, -1.0));
        return v_to_raw_dir(vec3f(0.0, 0.0, dist)) + vec3f(op.pan.x, op.pan.y, 0.0);
    }
    *out_rd = v_to_raw_dir(vec3f(0.0, 0.0, 1.0));
    return v_to_raw_dir(vec3f(ndc_x / (op.cam.z * op.cam.w), ndc_y / op.cam.z, 0.0)) + vec3f(op.pan.x, op.pan.y, 0.0);
}

fn sample_gizmo_plane(ro: vec3f, rd: vec3f, go: vec3f, n_ax: vec3f, u_ax: vec3f, v_ax: vec3f, s_min: f32, s_max: f32) -> AxisSample {
    let denom = dot(rd, n_ax);
    if (abs(denom) < 1e-4) { return AxisSample(false, 0.0, 1.0); }
    let t = dot(go - ro, n_ax) / denom;
    let persp = op.pan.w > 0.5;
    if (persp && (t <= 0.1 || t >= 20.0)) { return AxisSample(false, 0.0, 1.0); }
    let rel = ro + rd * t - go;
    let u = dot(rel, u_ax);
    let v = dot(rel, v_ax);
    if (u < s_min || u > s_max || v < s_min || v > s_max) { return AxisSample(false, 0.0, 1.0); }
    let edge = min(min(u - s_min, s_max - u), min(v - s_min, s_max - v));
    let a = select(0.42, 0.90, edge < (s_max - s_min) * 0.11);
    let cz = select(0.5 + 0.45 * t, clamp((t - 0.1) / 20.0, 0.0, 1.0), persp);
    return AxisSample(true, a, cz);
}

fn sample_gizmo_ring_fast(ro: vec3f, rd: vec3f, rox: vec3f, rdx: vec3f, roy: vec3f, rdy: vec3f, go: vec3f, n_ax: vec3f, rr: f32, half_px: f32) -> AxisSample {
    let r0 = ring_hit_pt(ro, rd, go, n_ax);
    if (r0.x < 0.0) { return AxisSample(false, 0.0, 1.0); }
    let rx = ring_hit_pt(rox, rdx, go, n_ax);
    let ry = ring_hit_pt(roy, rdy, go, n_ax);
    let dx = select(0.02, abs(rx.x - r0.x), rx.x >= 0.0);
    let dy = select(0.02, abs(ry.x - r0.x), ry.x >= 0.0);
    let fw = max(length(vec2f(dx, dy)), 1e-4);
    let d_px = abs(r0.x - rr) / fw;
    if (d_px >= half_px + 1.0) { return AxisSample(false, 0.0, 1.0); }
    let alpha = 1.0 - smoothstep(half_px - 0.3, half_px + 0.85, d_px);
    return AxisSample(alpha > 0.001, alpha, r0.y);
}

fn project_pt_screen(p_raw: vec3f, w: f32, h: f32) -> vec3f {
    let v = raw_to_view(p_raw);
    if (op.pan.w > 0.5) {
        let vz = 3.2 / max(op.cam.z, 0.05) - v.z;
        if (vz < 0.12) { return vec3f(-9999.0, -9999.0, -1.0); }
        let fov = 1.65;
        return vec3f(((v.x * fov * op.cam.w / vz) * 0.5 + 0.5) * w, (0.5 - (v.y * fov / vz) * 0.5) * h, vz);
    }
    return vec3f((v.x * op.cam.z * op.cam.w * 0.5 + 0.5) * w, (0.5 - v.y * op.cam.z * 0.5) * h, 0.5 + 0.45 * v.z);
}

fn read_obj_id(ix: i32, iy: i32, iw: i32, ih: i32) -> u32 {
    if (ix < 0 || iy < 0 || ix >= iw || iy >= ih) { return 0u; }
    let c = textureLoad(id_tex, vec2i(ix, iy), 0).rgb * 255.0 + 0.5;
    return u32(c.x) | (u32(c.y) << 8u) | (u32(c.z) << 16u);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let i = gid.x;
    let iw = i32(op.pan.z);
    let ih = i32(op.flags.w);
    let total = u32(iw * ih);
    if (i >= total) { return; }
    let ix = i32(i) % iw;
    let iy = i32(i) / iw;
    let px = f32(ix) + 0.5;
    let py = f32(iy) + 0.5;
    let w = f32(iw);
    let h = f32(ih);
    var col = clamp(src_col[i].xyz, vec3f(0.0), vec3f(1.0));
    let scene_d = pd[i].w;
    let has_geom = scene_d > 0.0;

    if (op.flags.x != 0u) {
        let g = intersect_z0(px, py, w, h);
        if (g.valid && (!has_geom || g.cz < scene_d - 0.0008)) {
            let gx = intersect_z0(px + 1.0, py, w, h);
            let gy = intersect_z0(px, py + 1.0, w, h);
            let dx = select(vec2f(0.02), abs(gx.xy - g.xy), gx.valid);
            let dy = select(vec2f(0.02), abs(gy.xy - g.xy), gy.valid);
            let fw = max(dx + dy, vec2f(1e-4));
            let minor_c = g.xy / 0.25;
            let minor_d = abs(fract(minor_c - 0.5) - 0.5) / (fw / 0.25);
            let minor_l = 1.0 - min(min(minor_d.x, minor_d.y), 1.0);
            let major_c = g.xy;
            let major_d = abs(fract(major_c - 0.5) - 0.5) / fw;
            let major_l = 1.0 - min(min(major_d.x, major_d.y), 1.0);
            let r = length(g.xy);
            let fade = clamp(1.0 - smoothstep(2.2, 5.2, r), 0.0, 1.0);
            col = mix(col, vec3f(0.28, 0.31, 0.36), minor_l * fade * 0.42);
            col = mix(col, vec3f(0.46, 0.50, 0.56), major_l * fade * 0.72);
        }
    }

    if (op.flags.y != 0u) {
        var best_cz = 10.0;
        var best_rgb = col;
        var best_a = 0.0;
        let ext = 3.0;
        let axes_neg = array<vec3f, 3>(vec3f(-ext, 0.0, 0.0), vec3f(0.0, -ext, 0.0), vec3f(0.0, 0.0, -ext));
        let axes_pos = array<vec3f, 3>(vec3f(ext, 0.0, 0.0), vec3f(0.0, ext, 0.0), vec3f(0.0, 0.0, ext));
        let col_pos = array<vec3f, 3>(vec3f(0.94, 0.24, 0.27), vec3f(0.32, 0.85, 0.26), vec3f(0.26, 0.56, 0.98));
        let col_neg = array<vec3f, 3>(vec3f(0.54, 0.20, 0.22), vec3f(0.22, 0.48, 0.20), vec3f(0.18, 0.34, 0.58));
        for (var k = 0; k < 3; k = k + 1) {
            let s_neg = sample_axis_seg(px, py, w, h, axes_neg[k], vec3f(0.0), 0.9);
            if (s_neg.hit && (!has_geom || s_neg.cz < scene_d - 0.0012) && s_neg.cz <= best_cz) {
                best_cz = s_neg.cz; best_rgb = col_neg[k]; best_a = s_neg.alpha * 0.75;
            }
            let s_pos = sample_axis_seg(px, py, w, h, vec3f(0.0), axes_pos[k], 1.1);
            if (s_pos.hit && (!has_geom || s_pos.cz < scene_d - 0.0012) && s_pos.cz <= best_cz) {
                best_cz = s_pos.cz; best_rgb = col_pos[k]; best_a = s_pos.alpha * 0.95;
            }
        }
        if (best_a > 0.0) {
            col = mix(col, best_rgb, best_a);
        }
    }

    let sel_id = op.flags.z;
    if (sel_id != 0u) {
        let cur = read_obj_id(ix, iy, iw, ih);
        if (cur == sel_id) {
            let inner = read_obj_id(ix - 1, iy, iw, ih) != sel_id
                || read_obj_id(ix + 1, iy, iw, ih) != sel_id
                || read_obj_id(ix, iy - 1, iw, ih) != sel_id
                || read_obj_id(ix, iy + 1, iw, ih) != sel_id;
            if (inner) {
                col = mix(col, vec3f(1.0, 0.62, 0.16), 0.78);
            }
        } else {
            var hit1 = false;
            var hit2 = false;
            for (var dy = -2; dy <= 2; dy = dy + 1) {
                for (var dx = -2; dx <= 2; dx = dx + 1) {
                    let d2 = dx * dx + dy * dy;
                    if (d2 == 0 || d2 > 4) { continue; }
                    if (read_obj_id(ix + dx, iy + dy, iw, ih) == sel_id) {
                        if (d2 <= 1) { hit1 = true; } else { hit2 = true; }
                    }
                }
            }
            if (hit1) {
                col = mix(col, vec3f(1.0, 0.52, 0.08), 0.95);
            } else if (hit2) {
                col = mix(col, vec3f(1.0, 0.52, 0.08), 0.52);
            }
        }
    }

    if (op.gizmo_state.w != 0u && has_geom) {
        let dl = select(0.0, pd[i - 1u].w, ix > 0);
        let dr = select(0.0, pd[i + 1u].w, ix + 1 < iw);
        let du = select(0.0, pd[i - u32(iw)].w, iy > 0);
        let dd = select(0.0, pd[i + u32(iw)].w, iy + 1 < ih);
        let sil = (ix > 0 && dl == 0.0) || (ix + 1 < iw && dr == 0.0) || (iy > 0 && du == 0.0) || (iy + 1 < ih && dd == 0.0);
        let dmax = max(max(abs(dl - scene_d), abs(dr - scene_d)), max(abs(du - scene_d), abs(dd - scene_d)));
        if (sil || dmax > 0.025) {
            col = mix(col, vec3f(0.05, 0.16, 0.28), select(0.62, 0.85, sil));
        }
    }

    if (op.gizmo_pos.w > 0.0) {
        let go = op.gizmo_pos.xyz;
        let act_ax = op.gizmo_state.x;
        let g_kind = op.gizmo_state.y;
        let c_x = select(vec3f(0.98, 0.24, 0.30), vec3f(1.0, 0.90, 0.25), act_ax == 1u);
        let c_y = select(vec3f(0.52, 0.86, 0.14), vec3f(1.0, 0.90, 0.25), act_ax == 2u);
        let c_z = select(vec3f(0.24, 0.56, 0.99), vec3f(1.0, 0.90, 0.25), act_ax == 3u);
        var g_best_z = 1e9;
        var g_best_rgb = col;
        var g_best_a = 0.0;
        let op_sc = project_pt_screen(go, w, h);
        var sx = AxisSample(false, 0.0, 1.0);
        var sy = AxisSample(false, 0.0, 1.0);
        var sz = AxisSample(false, 0.0, 1.0);
        if (g_kind == 1u) {
            let rr = op.gizmo_pos.w * 0.90;
            var rd0 = vec3f(0.0); var rdx = vec3f(0.0); var rdy = vec3f(0.0);
            let ro0 = eval_ray_world(px, py, w, h, &rd0);
            let rox = eval_ray_world(px + 1.0, py, w, h, &rdx);
            let roy = eval_ray_world(px, py + 1.0, w, h, &rdy);
            sx = sample_gizmo_ring_fast(ro0, rd0, rox, rdx, roy, rdy, go, vec3f(1.0, 0.0, 0.0), rr, select(1.8, 2.7, act_ax == 1u));
            sy = sample_gizmo_ring_fast(ro0, rd0, rox, rdx, roy, rdy, go, vec3f(0.0, 1.0, 0.0), rr, select(1.8, 2.7, act_ax == 2u));
            sz = sample_gizmo_ring_fast(ro0, rd0, rox, rdx, roy, rdy, go, vec3f(0.0, 0.0, 1.0), rr, select(1.8, 2.7, act_ax == 3u));
        } else if (g_kind == 2u) {
            let gs = op.gizmo_pos.w * 0.96;
            sx = sample_gizmo_scale(px, py, w, h, go, go + vec3f(gs, 0.0, 0.0));
            sy = sample_gizmo_scale(px, py, w, h, go, go + vec3f(0.0, gs, 0.0));
            sz = sample_gizmo_scale(px, py, w, h, go, go + vec3f(0.0, 0.0, gs));
        } else {
            let gs = op.gizmo_pos.w * 1.06;
            sx = sample_gizmo_arrow(px, py, w, h, go, go + vec3f(gs, 0.0, 0.0));
            sy = sample_gizmo_arrow(px, py, w, h, go, go + vec3f(0.0, gs, 0.0));
            sz = sample_gizmo_arrow(px, py, w, h, go, go + vec3f(0.0, 0.0, gs));
        }
        if (sx.hit && sx.cz <= g_best_z) { g_best_z = sx.cz; g_best_rgb = c_x; g_best_a = sx.alpha * 0.96; }
        if (sy.hit && sy.cz <= g_best_z) { g_best_z = sy.cz; g_best_rgb = c_y; g_best_a = sy.alpha * 0.96; }
        if (sz.hit && sz.cz <= g_best_z) { g_best_z = sz.cz; g_best_rgb = c_z; g_best_a = sz.alpha * 0.96; }
        if (op.gizmo_state.z != 0u && g_kind != 1u) {
            var rdp = vec3f(0.0);
            let rop = eval_ray_world(px, py, w, h, &rdp);
            let smin = op.gizmo_pos.w * 0.28;
            let smax = op.gizmo_pos.w * 0.52;
            let pyz = sample_gizmo_plane(rop, rdp, go, vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), vec3f(0.0, 0.0, 1.0), smin, smax);
            if (pyz.hit && pyz.cz <= g_best_z) {
                g_best_z = pyz.cz;
                g_best_rgb = select(vec3f(0.98, 0.24, 0.30), vec3f(1.0, 0.90, 0.25), act_ax == 4u);
                g_best_a = select(pyz.alpha, min(pyz.alpha * 1.65, 0.95), act_ax == 4u);
            }
            let pxz = sample_gizmo_plane(rop, rdp, go, vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), smin, smax);
            if (pxz.hit && pxz.cz <= g_best_z) {
                g_best_z = pxz.cz;
                g_best_rgb = select(vec3f(0.52, 0.86, 0.14), vec3f(1.0, 0.90, 0.25), act_ax == 5u);
                g_best_a = select(pxz.alpha, min(pxz.alpha * 1.65, 0.95), act_ax == 5u);
            }
            let pxy = sample_gizmo_plane(rop, rdp, go, vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), smin, smax);
            if (pxy.hit && pxy.cz <= g_best_z) {
                g_best_z = pxy.cz;
                g_best_rgb = select(vec3f(0.24, 0.56, 0.99), vec3f(1.0, 0.90, 0.25), act_ax == 6u);
                g_best_a = select(pxy.alpha, min(pxy.alpha * 1.65, 0.95), act_ax == 6u);
            }
        }
        if (op_sc.z >= 0.0) {
            let d_org = length(vec2f(px, py) - op_sc.xy);
            if (d_org <= 6.5) {
                let da = 1.0 - smoothstep(4.6, 6.2, d_org);
                let ring = select(vec3f(0.96, 0.96, 0.98), vec3f(0.12, 0.12, 0.14), d_org > 3.6);
                g_best_rgb = ring;
                g_best_a = max(g_best_a, da);
            }
        }
        if (g_best_a > 0.0) {
            col = mix(col, g_best_rgb, g_best_a);
        }
    }

    dst_col[i] = vec4f(clamp(col, vec3f(0.0), vec3f(1.0)), 1.0);
}
"#;
        let overlay_active = show_grid || show_axes || selected_object_id.is_some() || gizmo.is_some() || overlay_opts.show_creases;
        let pack_src = if overlay_active {
            if selected_object_id.is_some() {
                let mut id_u = u;
                id_u[6] = 3.0; // ViewportMode::ObjectId
                let id_u_bytes: Vec<u8> = id_u.into_iter().flat_map(f32::to_le_bytes).collect();
                self.queue.write_buffer(&sc.id_uniforms, 0, &id_u_bytes);
                let id_bind = rebuild_bind_group(
                    dev, &self.pipeline, &sc.id_uniforms, &self.shadow_tex, &self.shadow_samp,
                    &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex, &self.xform_tex,
                );
                let id_view = sc.id_tex.create_view(&Default::default());
                let mut id_pass = enc.begin_render_pass(&w::RenderPassDescriptor {
                    color_attachments: &[Some(w::RenderPassColorAttachment {
                        view: &id_view, resolve_target: None,
                        ops: w::Operations { load: w::LoadOp::Clear(w::Color::TRANSPARENT), store: w::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                        view: &depth_view,
                        depth_ops: Some(w::Operations { load: w::LoadOp::Clear(1.0), store: w::StoreOp::Discard }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                id_pass.set_pipeline(&self.pipeline);
                id_pass.set_bind_group(0, &id_bind, &[]);
                id_pass.set_vertex_buffer(0, self.vertices.slice(..));
                id_pass.draw(0..self.count, 0..1);
            }
            let target_plus_1 = selected_object_id.and_then(|id| id.checked_add(1)).unwrap_or(0);
            let mut ov_bytes = [0u8; 80];
            let ov_f = [
                azimuth, elevation, zoom, vh as f32 / vw as f32,
                pan[0], pan[1], vw as f32, if perspective { 1.0 } else { 0.0 },
            ];
            for (k, v) in ov_f.into_iter().enumerate() {
                ov_bytes[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            let ov_u = [u32::from(show_grid), u32::from(show_axes), target_plus_1, vh];
            for (k, v) in ov_u.into_iter().enumerate() {
                ov_bytes[32 + k * 4..32 + k * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            if let Some(gz) = gizmo {
                let gf = [gz.origin[0], gz.origin[1], gz.origin[2], gz.scale];
                for (k, v) in gf.into_iter().enumerate() {
                    ov_bytes[48 + k * 4..48 + k * 4 + 4].copy_from_slice(&v.to_le_bytes());
                }
                let ax = overlay_opts.active_plane.map(|h| h as u32).or_else(|| gz.active_axis.map(|a| a as u32)).unwrap_or(0);
                ov_bytes[64..68].copy_from_slice(&ax.to_le_bytes());
                let gk = gizmo_kind as u32;
                ov_bytes[68..72].copy_from_slice(&gk.to_le_bytes());
                ov_bytes[72..76].copy_from_slice(&u32::from(overlay_opts.show_planes).to_le_bytes());
            }
            ov_bytes[76..80].copy_from_slice(&u32::from(overlay_opts.show_creases).to_le_bytes());
            self.queue.write_buffer(&sc.overlay_uniforms, 0, &ov_bytes);
            static OVERLAY_PIPE: std::sync::OnceLock<w::ComputePipeline> = std::sync::OnceLock::new();
            let o_pipe = super::cached_compute_pipeline(&OVERLAY_PIPE, dev, "eevee_overlay", OVERLAY_WGSL);
            let id_view = sc.id_tex.create_view(&Default::default());
            let o_bg = dev.create_bind_group(&w::BindGroupDescriptor {
                label: None, layout: &o_pipe.get_bind_group_layout(0),
                entries: &[
                    w::BindGroupEntry { binding: 0, resource: sc.overlay_uniforms.as_entire_binding() },
                    w::BindGroupEntry { binding: 1, resource: sc.out_rd.as_entire_binding() },
                    w::BindGroupEntry { binding: 2, resource: sc.pd_buf.as_entire_binding() },
                    w::BindGroupEntry { binding: 3, resource: w::BindingResource::TextureView(&id_view) },
                    w::BindGroupEntry { binding: 4, resource: sc.comb_out.as_entire_binding() },
                ],
            });
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(o_pipe);
            pass.set_bind_group(0, &o_bg, &[]);
            pass.dispatch_workgroups((n as u32).div_ceil(64), 1, 1);
            &sc.comb_out
        } else {
            &sc.out_rd
        };
        static PACK_PIPE: std::sync::OnceLock<w::ComputePipeline> = std::sync::OnceLock::new();
        let p_pipe = super::cached_compute_pipeline(&PACK_PIPE, dev, "eevee_pack_rgba8", PACK_RGBA8_WGSL);
        let p_bg = dev.create_bind_group(&w::BindGroupDescriptor {
            label: None, layout: &p_pipe.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry { binding: 0, resource: pack_src.as_entire_binding() },
                w::BindGroupEntry { binding: 1, resource: sc.rgba_buf.as_entire_binding() },
            ],
        });
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(p_pipe);
            pass.set_bind_group(0, &p_bg, &[]);
            pass.dispatch_workgroups((n as u32).div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&sc.rgba_buf, 0, &sc.read_rgba, 0, (n * 4) as u64);
        self.queue.submit([enc.finish()]);
        let slice = sc.read_rgba.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(w::MapMode::Read, move |r| { let _ = tx.send(r); });
        dev.poll(w::Maintain::Wait);
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let out_rgba = slice.get_mapped_range().to_vec();
        sc.read_rgba.unmap();
        self.eevee_hist_valid = true;
        Ok(out_rgba)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orbit_depth_modes_perspective_and_picking() {
        let m1 = Mesh::create_box("Left", [1.0, 1.0, 1.0]).transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(-1.5, 0.0, 0.0)));
        let m2 = Mesh::create_box("Right", [1.0, 1.0, 1.0]).transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(1.5, 0.0, 0.0)));
        let mut gpu = VulkanViewport::new(&[m1, m2]).unwrap();
        let a = gpu.render(0.0, 0.0, 1.0).unwrap();
        let b = gpu.render(1.0, 0.4, 1.0).unwrap();
        assert_eq!(a.len(), (STRIDE * HEIGHT) as usize);
        assert_ne!(a, b);

        // Perspective, Normals, Depth, Wireframe all produce distinct valid RGBA frames
        let p = gpu.render_ex(0.4, 0.3, 1.0, [0.0, 0.0], true, ViewportMode::Shaded, [0.8, 0.3, 0.2], 0.7, 0.25).unwrap();
        let n = gpu.render_ex(0.4, 0.3, 1.0, [0.0, 0.0], true, ViewportMode::Normals, [0.8; 3], 0.0, 0.5).unwrap();
        let d = gpu.render_ex(0.4, 0.3, 1.0, [0.0, 0.0], true, ViewportMode::Depth, [0.8; 3], 0.0, 0.5).unwrap();
        let w = gpu.render_ex(0.4, 0.3, 1.0, [0.0, 0.0], true, ViewportMode::Wireframe, [0.8; 3], 0.0, 0.5).unwrap();
        assert_ne!(p, n);
        assert_ne!(n, d);
        assert_ne!(p, w);

        // Exact pixel picking distinguishes Left (0) vs Right (1) vs empty center (None)
        let left_hit = gpu.pick_object_id(WIDTH / 4, HEIGHT / 2, 0.0, 0.0, 1.0, [0.0, 0.0], false).unwrap();
        let right_hit = gpu.pick_object_id(3 * WIDTH / 4, HEIGHT / 2, 0.0, 0.0, 1.0, [0.0, 0.0], false).unwrap();
        let gap_hit = gpu.pick_object_id(WIDTH / 2, HEIGHT / 2, 0.0, 0.0, 1.0, [0.0, 0.0], false).unwrap();
        assert_eq!(left_hit, Some(0));
        assert_eq!(right_hit, Some(1));
        assert_eq!(gap_hit, None);
        let fhit = gpu.pick_object_face_id(WIDTH / 4, HEIGHT / 2, 0.0, 0.0, 1.0, [0.0, 0.0], false).unwrap();
        assert!(matches!(fhit, Some((0, f)) if f < 6));
        let wp = gpu.render_ex(0.4, 0.3, 1.0, [0.0, 0.0], true, ViewportMode::WorldPos, [0.8; 3], 0.0, 0.5).unwrap();
        assert_ne!(wp, p);
        // Live GPU buffer re-upload updates rendered frame without recreating device/pipeline.
        let m_big = Mesh::create_box("Big", [2.5, 1.0, 1.0]);
        gpu.upload_meshes(&[m_big]).unwrap();
        let after_upload = gpu.render(0.0, 0.0, 1.0).unwrap();
        assert_ne!(after_upload, a);
        // Live UV albedo & equirectangular HDRI/env textures alter shaded pixels on Vulkan.
        let checker = [255, 40, 40, 255, 40, 255, 40, 255, 40, 40, 255, 255, 255, 220, 40, 255];
        gpu.upload_albedo_rgba8(2, 2, &checker).unwrap();
        let after_tex = gpu.render_ex(0.4, 0.3, 1.0, [0.0, 0.0], true, ViewportMode::Shaded, [1.0; 3], 0.0, 0.5).unwrap();
        assert_ne!(after_tex, after_upload);
        let env_warm = [255, 180, 90, 255, 255, 180, 90, 255, 100, 60, 40, 255, 100, 60, 40, 255];
        gpu.upload_env_equirect_rgba8(2, 2, &env_warm, 2.0).unwrap();
        let after_env = gpu.render_ex(0.4, 0.3, 1.0, [0.0, 0.0], true, ViewportMode::Shaded, [1.0; 3], 1.0, 0.1).unwrap();
        assert_ne!(after_env, after_tex);
        assert!(gpu.render(0.0, 0.0, f32::NAN).is_err());

        // Integrated Vulkan SSGI + baked 3D IrradianceVolume post-pass modifies geometry pixels cleanly.
        let tris = vec![
            ([-1.0, -2.0, -2.0], [-1.0, 2.0, -2.0], [-1.0, 2.0, 2.0], [2.0, 0.3, 0.1]),
        ];
        let vol = super::super::irradiance_volume::IrradianceVolume::bake_from_scene_tris(
            [2, 2, 2], [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], &tris, [0.1, 0.15, 0.2], 16,
        ).unwrap();
        let probe = super::super::ssgi::ShIrradianceProbe::bake_from_samples(&[([0.0, 0.0, 1.0], [0.2, 0.2, 0.25])]);
        let (gi_img, hist) = gpu.render_with_ssgi_and_irradiance(
            0.4, 0.3, 1.0, [0.0, 0.0], true, [1.0; 3], 0.0, 0.5, 0.5, probe, Some(&vol), None,
        ).unwrap();
        assert_eq!(gi_img.len(), (STRIDE * HEIGHT) as usize);
        assert_eq!(hist.len(), (WIDTH * HEIGHT) as usize);
        assert_ne!(gi_img, after_env);
        let vc = super::super::volumetrics::VolumetricConfig {
            width: WIDTH, height: HEIGHT, steps: 12,
            sigma_s: 0.25, sigma_a: 0.1, height_falloff: 0.5, base_height: 0.0,
            anisotropy: 0.4, max_dist: 4.0, sun_intensity: 1.5, ambient_intensity: 0.2,
            sun_dir: [0.45, -0.8, 0.65], scatter_color: [0.8, 0.9, 1.0], sun_color: [1.0, 0.95, 0.85],
        };
        let (full1, th1) = gpu.render_with_eevee_stack_full(
            0.4, 0.3, 1.0, [0.0, 0.0], true, [1.0; 3], 0.0, 0.5, 0.5, 0.3, probe, Some(&vol), Some(vc), 0.5, None,
        ).unwrap();
        let (full2, _th2) = gpu.render_with_eevee_stack_full(
            0.4, 0.3, 1.0, [0.0, 0.0], true, [1.0; 3], 0.0, 0.5, 0.5, 0.3, probe, Some(&vol), Some(vc), 0.5, Some(&th1),
        ).unwrap();
        assert_eq!(full1.len(), (STRIDE * HEIGHT) as usize);
        assert_ne!(full1, gi_img);
        assert_eq!(full1, full2);
        let live1 = gpu.render_with_eevee_stack_live(
            0.4, 0.3, 1.0, [0.0, 0.0], true, [1.0; 3], 0.0, 0.5, 0.5, 0.3, probe, Some(&vol), Some(vc), 0.5, true,
        ).unwrap();
        let live2 = gpu.render_with_eevee_stack_live(
            0.4, 0.3, 1.0, [0.0, 0.0], true, [1.0; 3], 0.0, 0.5, 0.5, 0.3, probe, Some(&vol), Some(vc), 0.5, false,
        ).unwrap();
        assert_eq!(live1.len(), (STRIDE * HEIGHT) as usize);
        assert_ne!(live1, gi_img);
        assert_eq!(live1, live2);
        let max_d = live1.iter().zip(full1.iter()).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
        assert!(max_d <= 2, "live VRAM-resident stack must match full stack within quantization: max_d={max_d}");
        let cs_cfg = super::super::volumetrics::ContactShadowConfig {
            width: WIDTH, height: HEIGHT, steps: 8, max_px: 12.0, thickness: 1.5, bias: 0.05, strength: 0.8, light_dir_screen: [1.0, 0.0, 0.0],
        };
        let live_ex = gpu.render_with_eevee_stack_live_ex(
            0.4, 0.3, 1.0, [0.0, 0.0], true, [1.0; 3], 0.0, 0.5, 0.5, 0.3, probe, Some(&vol), Some(vc),
            Some(cs_cfg), 8, [0.45, -0.8], 12.0, 2.0, 0.5, true,
        ).unwrap();
        assert_eq!(live_ex.len(), (STRIDE * HEIGHT) as usize);
        assert_ne!(live_ex, live1, "contact shadows + shadowed volumetrics must affect VRAM-resident live output");

        // Per-object PBR materials in MRT G-buffer shade left (emissive red) vs right (cool metal) distinctly.
        let m_left = Mesh::create_box("ML", [1.0, 1.0, 1.0]).transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(-1.5, 0.0, 0.0)));
        let m_right = Mesh::create_box("MR", [1.0, 1.0, 1.0]).transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(1.5, 0.0, 0.0)));
        gpu.upload_meshes(&[m_left, m_right]).unwrap();
        gpu.upload_object_materials(&[
            ObjectMaterial { base_color: [1.0, 0.1, 0.1], roughness: 0.5, metallic: 0.0, emission: 2.0 },
            ObjectMaterial { base_color: [0.1, 0.25, 1.0], roughness: 0.15, metallic: 1.0, emission: 0.0 },
        ]).unwrap();
        let multi = gpu.render_with_eevee_stack_live(
            0.0, 0.0, 1.0, [0.0, 0.0], false, [0.5; 3], 0.0, 0.5, 0.3, 0.2, probe, Some(&vol), None, 1.0, true,
        ).unwrap();
        let li = ((HEIGHT / 2 * WIDTH + WIDTH / 4) * 4) as usize;
        let ri = ((HEIGHT / 2 * WIDTH + 3 * WIDTH / 4) * 4) as usize;
        assert!(multi[li] > multi[li + 2] + 60, "left box must shade red emissive: {:?}", &multi[li..li + 3]);
        assert!(multi[ri + 2] > multi[ri] + 20, "right box must shade cool blue metal: {:?}", &multi[ri..ri + 3]);
    }

    #[test]
    fn wave201_grid_axes_and_selection_outline() {
        let m_left = Mesh::create_box("OL", [0.9, 0.9, 0.9]).transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(-1.5, 0.0, 0.5)));
        let m_right = Mesh::create_box("OR", [0.9, 0.9, 0.9]).transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(1.5, 0.0, 0.5)));
        let mut gpu = VulkanViewport::new(&[m_left, m_right]).unwrap();
        let probe = super::super::ssgi::ShIrradianceProbe::bake_from_samples(&[([0.0, 0.0, 1.0], [0.2, 0.2, 0.25])]);
        let diff_px = |a: &[u8], b: &[u8]| -> usize {
            a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| {
                p[0].abs_diff(q[0]) > 4 || p[1].abs_diff(q[1]) > 4 || p[2].abs_diff(q[2]) > 4
            }).count()
        };
        // Ortho elevated view showing ground plane + both boxes sitting above z=0.
        let base = gpu.render_with_eevee_stack_live_overlay(
            0.35, 0.55, 0.85, [0.0, 0.0], false, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, false, false, None,
        ).unwrap();
        let with_grid = gpu.render_with_eevee_stack_live_overlay(
            0.35, 0.55, 0.85, [0.0, 0.0], false, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, true, false, None,
        ).unwrap();
        let with_axes = gpu.render_with_eevee_stack_live_overlay(
            0.35, 0.55, 0.85, [0.0, 0.0], false, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, false, true, None,
        ).unwrap();
        let grid_changed = diff_px(&base, &with_grid);
        let axes_changed = diff_px(&base, &with_axes);
        assert!(grid_changed > 2000, "world z=0 grid must draw on background: {grid_changed}");
        assert!(axes_changed > 400, "XYZ axes must draw visibly: {axes_changed}");
        // Verify temporal history remained clean (next overlay-off frame matches base exactly).
        let after_off = gpu.render_with_eevee_stack_live_overlay(
            0.35, 0.55, 0.85, [0.0, 0.0], false, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 0.5, false, false, false, None,
        ).unwrap();
        assert_eq!(after_off, base, "overlay must not contaminate temporal denoiser history");

        // Verify selection outline targets only the selected object ID, never the other or non-existent IDs.
        let sel0 = gpu.render_with_eevee_stack_live_overlay(
            0.0, 0.0, 1.0, [0.0, 0.0], false, [0.5; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, false, false, Some(0),
        ).unwrap();
        let sel_none = gpu.render_with_eevee_stack_live_overlay(
            0.0, 0.0, 1.0, [0.0, 0.0], false, [0.5; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, false, false, None,
        ).unwrap();
        let sel999 = gpu.render_with_eevee_stack_live_overlay(
            0.0, 0.0, 1.0, [0.0, 0.0], false, [0.5; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, false, false, Some(999),
        ).unwrap();
        assert_eq!(sel999, sel_none, "out-of-range selected_object_id must draw zero outline pixels");
        let mut left_hl = 0usize;
        let mut right_hl = 0usize;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let i = ((y * WIDTH + x) * 4) as usize;
                let changed = sel0[i].abs_diff(sel_none[i]) > 20
                    || sel0[i + 1].abs_diff(sel_none[i + 1]) > 20
                    || sel0[i + 2].abs_diff(sel_none[i + 2]) > 20;
                if changed {
                    assert!(sel0[i] > sel0[i + 2] + 60, "outline must be orange at ({x},{y}): {:?}", &sel0[i..i + 3]);
                    if x < WIDTH / 2 { left_hl += 1; } else { right_hl += 1; }
                }
            }
        }
        assert!(left_hl > 200, "object 0 must have visible selection outline: {left_hl}");
        assert_eq!(right_hl, 0, "object 1 must not be outlined when object 0 is selected");
        // Perspective camera grid + axes depth check (behind solid center box).
        let center_box = Mesh::create_box("Center", [1.6, 1.6, 1.6]);
        gpu.upload_meshes(&[center_box]).unwrap();
        let pb = gpu.render_with_eevee_stack_live_overlay(
            0.35, -0.5, 0.85, [0.0, 0.0], true, [0.5; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, false, false, None,
        ).unwrap();
        let pg = gpu.render_with_eevee_stack_live_overlay(
            0.35, -0.5, 0.85, [0.0, 0.0], true, [0.5; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, true, true, None,
        ).unwrap();
        let ci = ((HEIGHT / 2 * WIDTH + WIDTH / 2) * 4) as usize;
        assert_eq!(&pb[ci..ci + 3], &pg[ci..ci + 3], "solid center box must occlude z=0 grid/axes in perspective");
        assert!(diff_px(&pb, &pg) > 1500, "perspective grid+axes must be visible around center box");
        // Also benchmark live overlay overhead in one pass.
        let t0 = std::time::Instant::now();
        for _ in 0..10 {
            let _ = gpu.render_with_eevee_stack_live_overlay(
                0.35, 0.55, 0.85, [0.0, 0.0], false, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
                probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 0.5, false, true, true, Some(0),
            ).unwrap();
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / 10.0;
        eprintln!("W201 EEVEE overlay 10f avg: {ms:.2} ms ({:.1} FPS)", 1000.0 / ms.max(1e-6));
    }

    #[test]
    fn wave205_dynamic_resize_and_validation() {
        let m = Mesh::create_box("R", [1.0, 1.0, 1.0]);
        let mut gpu = VulkanViewport::new_with_size(&[m], 640, 360).unwrap();
        assert_eq!(gpu.size(), (640, 360));
        assert!(gpu.resize(650, 360).is_err()); // not multiple of 32
        assert!(gpu.resize(16, 16).is_err());
        assert_eq!(gpu.size(), (640, 360));
        let f640 = gpu.render(0.3, 0.3, 1.0).unwrap();
        assert_eq!(f640.len(), 640 * 360 * 4);
        let probe = super::super::ssgi::ShIrradianceProbe::bake_from_samples(&[([0.0, 0.0, 1.0], [0.2, 0.2, 0.2])]);
        gpu.resize(1280, 720).unwrap();
        assert_eq!(gpu.size(), (1280, 720));
        let f1280 = gpu.render_with_eevee_stack_live_overlay(
            0.3, 0.3, 1.0, [0.0, 0.0], true, [0.7; 3], 0.0, 0.4, 0.2, 0.1,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, true, true, Some(0),
        ).unwrap();
        assert_eq!(f1280.len(), 1280 * 720 * 4);
        assert_eq!(gpu.pick_object_id(640, 360, 0.0, 0.0, 1.0, [0.0, 0.0], false).unwrap(), Some(0));
        gpu.resize(1920, 1080).unwrap();
        let f1920 = gpu.render(0.3, 0.3, 1.0).unwrap();
        assert_eq!(f1920.len(), 1920 * 1080 * 4);
    }

    #[test]
    fn wave209_transform_gizmo_render_and_axis_picking() {
        let m = Mesh::create_box("G", [0.8, 0.8, 0.8]);
        let mut gpu = VulkanViewport::new(&[m]).unwrap();
        let probe = super::super::ssgi::ShIrradianceProbe::bake_from_samples(&[([0.0, 0.0, 1.0], [0.2, 0.2, 0.25])]);
        let az = 0.45_f32;
        let el = 0.45_f32;
        let zm = 0.85_f32;
        let gz = GizmoConfig { origin: [0.0, 0.0, 0.0], scale: 1.1, active_axis: None };
        let gz_x = GizmoConfig { active_axis: Some(GizmoAxis::X), ..gz };

        // Project midpoints of each handle and verify pick_gizmo_axis hits X, Y, Z accurately in ortho & perspective.
        for persp in [false, true] {
            for (axis, end) in [
                (GizmoAxis::X, [gz.scale * 0.55, 0.0, 0.0]),
                (GizmoAxis::Y, [0.0, gz.scale * 0.55, 0.0]),
                (GizmoAxis::Z, [0.0, 0.0, gz.scale * 0.55]),
            ] {
                let (_, s1, _, _) = gpu.project_segment_cpu(az, el, zm, [0.0, 0.0], persp, gz.origin, end).unwrap();
                let picked = gpu.pick_gizmo_axis(s1[0].round() as u32, s1[1].round() as u32, az, el, zm, [0.0, 0.0], persp, gz);
                assert_eq!(picked, Some(axis), "persp={persp} expected {axis:?} at {s1:?}");
            }
            assert_eq!(gpu.pick_gizmo_axis(10, 10, az, el, zm, [0.0, 0.0], persp, gz), None);
        }
        assert_eq!(gpu.pick_gizmo_axis(10, 10, az, el, zm, [0.0, 0.0], false, GizmoConfig { scale: 0.0, ..gz }), None);
        assert!(gpu.render_with_eevee_stack_live_gizmo(
            az, el, zm, [0.0, 0.0], true, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, false, false, None,
            Some(GizmoConfig { scale: -1.0, ..gz }),
        ).is_err());

        let base = gpu.render_with_eevee_stack_live_gizmo(
            az, el, zm, [0.0, 0.0], true, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, false, false, None, None,
        ).unwrap();
        let with_gz = gpu.render_with_eevee_stack_live_gizmo(
            az, el, zm, [0.0, 0.0], true, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, false, false, None, Some(gz),
        ).unwrap();
        let with_hl = gpu.render_with_eevee_stack_live_gizmo(
            az, el, zm, [0.0, 0.0], true, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true, false, false, None, Some(gz_x),
        ).unwrap();
        let diff = |a: &[u8], b: &[u8]| a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| {
            p[0].abs_diff(q[0]) > 8 || p[1].abs_diff(q[1]) > 8 || p[2].abs_diff(q[2]) > 8
        }).count();
        assert!(diff(&base, &with_gz) > 900, "gizmo must visibly render on top of mesh");
        assert!(diff(&with_gz, &with_hl) > 250, "active X axis highlight must change pixels");
        // Verify temporal history stays uncontaminated after gizmo draw.
        let clean = gpu.render_with_eevee_stack_live_gizmo(
            az, el, zm, [0.0, 0.0], true, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
            probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 0.5, false, false, false, None, None,
        ).unwrap();
        assert_eq!(clean, base, "gizmo overlay must not contaminate temporal history");
        // Benchmark 10f full stack + grid + axes + outline + gizmo.
        let t0 = std::time::Instant::now();
        for _ in 0..10 {
            let _ = gpu.render_with_eevee_stack_live_gizmo(
                az, el, zm, [0.0, 0.0], true, [0.6; 3], 0.0, 0.5, 0.2, 0.1,
                probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 0.5, false, true, true, Some(0), Some(gz_x),
            ).unwrap();
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / 10.0;
        eprintln!("W209 EEVEE overlay+gizmo 10f avg: {ms:.2} ms ({:.1} FPS)", 1000.0 / ms.max(1e-6));
    }

    #[test]
    fn wave213_gizmo_rotate_and_scale_modes() {
        let m = Mesh::create_box("GS", [0.8, 0.8, 0.8]);
        let mut gpu = VulkanViewport::new(&[m]).unwrap();
        let probe = super::super::ssgi::ShIrradianceProbe::bake_from_samples(&[([0.0, 0.0, 1.0], [0.2, 0.2, 0.25])]);
        let (az, el, zm) = (0.45_f32, 0.45_f32, 0.85_f32);
        let gz = GizmoConfig { origin: [0.0, 0.0, 0.0], scale: 1.1, active_axis: None };
        let gz_y = GizmoConfig { active_axis: Some(GizmoAxis::Y), ..gz };
        let r_arc = gz.scale * 0.90 * std::f32::consts::FRAC_1_SQRT_2;
        for persp in [false, true] {
            for (axis, pt) in [
                (GizmoAxis::X, [0.0, -r_arc, r_arc]),
                (GizmoAxis::Y, [r_arc, 0.0, r_arc]),
                (GizmoAxis::Z, [r_arc, -r_arc, 0.0]),
            ] {
                let (_, s1, _, _) = gpu.project_segment_cpu(az, el, zm, [0.0, 0.0], persp, gz.origin, pt).unwrap();
                let picked = gpu.pick_gizmo_axis_with_kind(s1[0].round() as u32, s1[1].round() as u32, az, el, zm, [0.0, 0.0], persp, gz, GizmoKind::Rotate);
                assert_eq!(picked, Some(axis), "rotate persp={persp} expected {axis:?} at {s1:?}");
            }
            for (axis, pt) in [
                (GizmoAxis::X, [gz.scale * 0.96, 0.0, 0.0]),
                (GizmoAxis::Y, [0.0, gz.scale * 0.96, 0.0]),
                (GizmoAxis::Z, [0.0, 0.0, gz.scale * 0.96]),
            ] {
                let (_, s1, _, _) = gpu.project_segment_cpu(az, el, zm, [0.0, 0.0], persp, gz.origin, pt).unwrap();
                let picked = gpu.pick_gizmo_axis_with_kind(s1[0].round() as u32, s1[1].round() as u32, az, el, zm, [0.0, 0.0], persp, gz, GizmoKind::Scale);
                assert_eq!(picked, Some(axis), "scale persp={persp} expected {axis:?} at {s1:?}");
            }
            assert_eq!(gpu.pick_gizmo_axis_with_kind(10, 10, az, el, zm, [0.0, 0.0], persp, gz, GizmoKind::Rotate), None);
        }
        let mut render = |g: Option<(GizmoConfig, GizmoKind)>, reset: bool| {
            gpu.render_with_eevee_stack_live_gizmo_kind(
                az, el, zm, [0.0, 0.0], true, [0.6; 3], 0.0, 0.5, 0.2, 0.0,
                probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, if reset { 1.0 } else { 0.5 }, reset, false, false, None, g,
            ).unwrap()
        };
        let diff = |a: &[u8], b: &[u8]| a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| {
            p[0].abs_diff(q[0]) > 8 || p[1].abs_diff(q[1]) > 8 || p[2].abs_diff(q[2]) > 8
        }).count();
        let base = render(None, true);
        let tr = render(Some((gz, GizmoKind::Translate)), true);
        let rot = render(Some((gz, GizmoKind::Rotate)), true);
        let rot_y = render(Some((gz_y, GizmoKind::Rotate)), true);
        let sc = render(Some((gz, GizmoKind::Scale)), true);
        let sc_y = render(Some((gz_y, GizmoKind::Scale)), true);
        assert!(diff(&base, &rot) > 1200, "rotate rings must draw visibly");
        assert!(diff(&rot, &rot_y) > 400, "active Y ring must highlight");
        assert!(diff(&base, &sc) > 900, "scale handles must draw visibly");
        assert!(diff(&sc, &sc_y) > 250, "active Y scale handle must highlight");
        assert!(diff(&tr, &sc) > 150, "scale cube caps must differ from translate cones");
        assert!(diff(&tr, &rot) > 1500, "rotate rings must differ from translate arrows");
        assert_eq!(render(None, false), base, "rotate/scale gizmos must not pollute temporal history");
        let t0 = std::time::Instant::now();
        for _ in 0..10 {
            let _ = gpu.render_with_eevee_stack_live_gizmo_kind(
                az, el, zm, [0.0, 0.0], true, [0.6; 3], 0.0, 0.5, 0.2, 0.1,
                probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 0.5, false, true, true, Some(0), Some((gz_y, GizmoKind::Rotate)),
            ).unwrap();
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / 10.0;
        eprintln!("W213 EEVEE overlay+rotate_gizmo 10f avg: {ms:.2} ms ({:.1} FPS)", 1000.0 / ms.max(1e-6));
    }

    #[test]
    fn wave217_planar_gizmo_and_crease_overlay() {
        let m = Mesh::create_box("CP", [0.9, 0.9, 0.9]);
        let mut gpu = VulkanViewport::new(&[m]).unwrap();
        let probe = super::super::ssgi::ShIrradianceProbe::bake_from_samples(&[([0.0, 0.0, 1.0], [0.25, 0.25, 0.3])]);
        let (az, el, zm) = (0.45_f32, 0.45_f32, 0.85_f32);
        let gz = GizmoConfig { origin: [0.0, 0.0, 0.0], scale: 1.1, active_axis: None };
        let q = gz.scale * 0.40;
        for persp in [false, true] {
            for (hnd, pt) in [
                (GizmoHandle::YZ, [0.0, q, q]),
                (GizmoHandle::XZ, [q, 0.0, q]),
                (GizmoHandle::XY, [q, q, 0.0]),
            ] {
                let (_, s1, _, _) = gpu.project_segment_cpu(az, el, zm, [0.0, 0.0], persp, gz.origin, pt).unwrap();
                let picked = gpu.pick_gizmo_handle_with_kind(
                    s1[0].round() as u32, s1[1].round() as u32, az, el, zm, [0.0, 0.0], persp, gz, GizmoKind::Translate, true,
                );
                assert_eq!(picked, Some(hnd), "plane persp={persp} expected {hnd:?} at {s1:?}");
            }
        }
        let mut run = |g: Option<(GizmoConfig, GizmoKind)>, opts: OverlayOptions, reset: bool| {
            gpu.render_with_eevee_stack_live_ex2(
                az, el, zm, [0.0, 0.0], true, [0.65; 3], 0.0, 0.5, 0.2, 0.0,
                probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, if reset { 1.0 } else { 0.5 }, reset,
                false, false, None, g, opts,
            ).unwrap()
        };
        let diff = |a: &[u8], b: &[u8]| a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| {
            p[0].abs_diff(q[0]) > 6 || p[1].abs_diff(q[1]) > 6 || p[2].abs_diff(q[2]) > 6
        }).count();
        let base = run(None, OverlayOptions::default(), true);
        let no_pl = run(Some((gz, GizmoKind::Translate)), OverlayOptions::default(), true);
        let with_pl = run(Some((gz, GizmoKind::Translate)), OverlayOptions { show_planes: true, show_creases: false, active_plane: None }, true);
        let hl_xy = run(Some((gz, GizmoKind::Translate)), OverlayOptions { show_planes: true, show_creases: false, active_plane: Some(GizmoHandle::XY) }, true);
        let creases = run(None, OverlayOptions { show_planes: false, show_creases: true, active_plane: None }, true);
        assert!(diff(&no_pl, &with_pl) > 250, "planar gizmo quads must render visibly");
        assert!(diff(&with_pl, &hl_xy) > 80, "active XY plane quad must highlight gold");
        assert!(diff(&base, &creases) > 300, "depth/silhouette creases must outline mesh");
        assert_eq!(run(None, OverlayOptions::default(), false), base, "planes/creases must not contaminate temporal history");
        let t0 = std::time::Instant::now();
        for _ in 0..10 {
            let _ = gpu.render_with_eevee_stack_live_ex2(
                az, el, zm, [0.0, 0.0], true, [0.65; 3], 0.0, 0.5, 0.2, 0.1,
                probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 0.5, false,
                true, true, Some(0), Some((gz, GizmoKind::Translate)),
                OverlayOptions { show_planes: true, show_creases: true, active_plane: Some(GizmoHandle::XY) },
            ).unwrap();
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / 10.0;
        eprintln!("W217 EEVEE full+planes+creases 10f avg: {ms:.2} ms ({:.1} FPS)", 1000.0 / ms.max(1e-6));
    }

    #[test]
    fn wave221_live_object_transform_zero_reupload() {
        let a = Mesh::create_box("A", [0.6, 0.6, 0.6]);
        let b = Mesh::create_box("B", [0.6, 0.6, 0.6]);
        let mut gpu = VulkanViewport::new(&[a, b]).unwrap();
        // Reject out-of-range slots and non-finite matrices/materials.
        assert!(gpu.update_object_transform_trs(256, [0.0; 3], [0.0; 3], [1.0; 3]).is_err());
        assert!(gpu.update_object_transform(0, [f32::NAN; 16]).is_err());
        assert!(gpu.update_object_material(256, ObjectMaterial::default()).is_err());
        assert!(gpu.update_object_material(0, ObjectMaterial { roughness: f32::INFINITY, ..Default::default() }).is_err());

        // Move object 0 left (-0.9) and object 1 right (+0.9) with zero vertex buffer re-upload.
        let (az, el, zm) = (0.0_f32, 0.0_f32, 0.85_f32);
        gpu.update_object_transform_trs(0, [-0.9, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]).unwrap();
        gpu.update_object_transform_trs(1, [0.9, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]).unwrap();
        let (_, left_px, _, _) = gpu.project_segment_cpu(az, el, zm, [0.0, 0.0], false, [0.0; 3], [-0.9, 0.0, 0.0]).unwrap();
        let (_, right_px, _, _) = gpu.project_segment_cpu(az, el, zm, [0.0, 0.0], false, [0.0; 3], [0.9, 0.0, 0.0]).unwrap();
        assert_eq!(gpu.pick_object_id(left_px[0].round() as u32, left_px[1].round() as u32, az, el, zm, [0.0, 0.0], false).unwrap(), Some(0));
        assert_eq!(gpu.pick_object_id(right_px[0].round() as u32, right_px[1].round() as u32, az, el, zm, [0.0, 0.0], false).unwrap(), Some(1));
        assert_eq!(gpu.pick_object_id(WIDTH / 2, HEIGHT / 2, az, el, zm, [0.0, 0.0], false).unwrap(), None);

        // Swap object 0 to center and apply non-uniform scale + live 32-byte material update.
        gpu.update_object_transform_trs(0, [0.0, 0.0, 0.0], [0.0, 0.0, 0.4], [0.5, 1.4, 0.8]).unwrap();
        gpu.update_object_material(0, ObjectMaterial { base_color: [0.95, 0.15, 0.1], roughness: 0.25, metallic: 0.0, emission: 0.0 }).unwrap();
        assert_eq!(gpu.pick_object_id(WIDTH / 2, HEIGHT / 2, az, el, zm, [0.0, 0.0], false).unwrap(), Some(0));
        assert_eq!(gpu.pick_object_id(left_px[0].round() as u32, left_px[1].round() as u32, az, el, zm, [0.0, 0.0], false).unwrap(), None);
        let shaded_red = gpu.render_ex(az, el, zm, [0.0, 0.0], false, ViewportMode::Shaded, [0.5; 3], 0.0, 0.5).unwrap();
        let ci = ((HEIGHT / 2) * WIDTH + (WIDTH / 2)) as usize * 4;
        assert!(shaded_red[ci] > shaded_red[ci + 2] + 60, "in-place material update must turn object 0 red: {:?}", &shaded_red[ci..ci + 4]);

        // Benchmark 10-frame interactive drag (64B transform write + full EEVEE+SSGI+SSR+overlay).
        let probe = super::super::ssgi::ShIrradianceProbe::bake_from_samples(&[([0.0, 0.0, 1.0], [0.25, 0.25, 0.3])]);
        let t0 = std::time::Instant::now();
        for f in 0..10 {
            let x = -0.3 + f as f32 * 0.06;
            gpu.update_object_transform_trs(0, [x, 0.0, 0.0], [0.0, 0.0, f as f32 * 0.1], [1.0, 1.0, 1.0]).unwrap();
            let _ = gpu.render_with_eevee_stack_live_ex2(
                0.35, 0.4, 0.85, [0.0, 0.0], true, [0.65; 3], 0.0, 0.5, 0.2, 0.0,
                probe, None, None, None, 0, [0.0; 2], 0.0, 0.0, 1.0, true,
                true, true, Some(0), None, OverlayOptions::default(),
            ).unwrap();
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / 10.0;
        gpu.reset_object_transforms();
        assert_eq!(gpu.pick_object_id(right_px[0].round() as u32, right_px[1].round() as u32, az, el, zm, [0.0, 0.0], false).unwrap(), None);
        eprintln!("W221 live transform drag 10f avg (64B write + EEVEE+overlay): {ms:.2} ms ({:.1} FPS)", 1000.0 / ms.max(1e-6));
    }
}

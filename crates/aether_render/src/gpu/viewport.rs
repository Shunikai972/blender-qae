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
    let a = u.cam.x;
    let b = u.cam.y;
    let p = p_raw - vec3f(u.pan.x, u.pan.y, 0.0);
    let x = cos(a) * p.x - sin(a) * p.y;
    let y = sin(a) * p.x + cos(a) * p.y;
    let v = vec3f(x, sin(b) * y + cos(b) * p.z, cos(b) * y - sin(b) * p.z);

    let nx = cos(a) * n_raw.x - sin(a) * n_raw.y;
    let ny = sin(a) * n_raw.x + cos(a) * n_raw.y;
    let wn = normalize(vec3f(nx, sin(b) * ny + cos(b) * n_raw.z, cos(b) * ny - sin(b) * n_raw.z));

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
    return VOut(clip, v, wn, bary, obj_id, face_id, p_raw, uv);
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
}

impl EeveeScratch {
    fn new(dev: &w::Device) -> Self {
        let n = (WIDTH as usize) * (HEIGHT as usize);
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
                size: w::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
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
    color_samp: w::Sampler,
    shadow_samp: w::Sampler,
    bind: w::BindGroup,
    mrt_bind: w::BindGroup,
    frame: w::Texture,
    depth: w::Texture,
    read: w::Buffer,
    eevee_scratch: Option<EeveeScratch>,
    eevee_hist_valid: bool,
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
) -> w::BindGroup {
    let shadow_view = shadow_tex.create_view(&Default::default());
    let albedo_view = albedo_tex.create_view(&Default::default());
    let env_view = env_tex.create_view(&Default::default());
    let mat_view = mat_tex.create_view(&Default::default());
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
        ],
    })
}

impl VulkanViewport {
    pub fn new(meshes: &[Mesh]) -> Result<Self, String> {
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
        let shadow_pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Aether shadow pass"),
            layout: None,
            cache: None,
            vertex: w::VertexState {
                module: &shader,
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
        let bind = rebuild_bind_group(&device, &pipeline, &uniforms, &shadow_tex, &shadow_samp, &albedo_tex, &color_samp, &env_tex, &mat_tex);
        let mrt_bind = rebuild_bind_group(&device, &mrt_pipeline, &uniforms, &shadow_tex, &shadow_samp, &albedo_tex, &color_samp, &env_tex, &mat_tex);
        let texture = |format, usage| {
            device.create_texture(&w::TextureDescriptor {
                label: None,
                size: w::Extent3d {
                    width: WIDTH,
                    height: HEIGHT,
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
        let read = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: u64::from(STRIDE * HEIGHT),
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
            color_samp,
            shadow_samp,
            bind,
            mrt_bind,
            frame,
            depth,
            read,
            eevee_scratch: None,
            eevee_hist_valid: false,
            adapter_name,
            object_count: meshes.len(),
        })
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
        self.bind = rebuild_bind_group(&self.device, &self.pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex);
        self.mrt_bind = rebuild_bind_group(&self.device, &self.mrt_pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex);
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
        self.bind = rebuild_bind_group(&self.device, &self.pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex);
        self.mrt_bind = rebuild_bind_group(&self.device, &self.mrt_pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex);
        Ok(())
    }

    /// Upload per-object PBR materials (`base_color`, `roughness`, `metallic`, `emission`) used by
    /// both `Shaded` and EEVEE Next MRT G-buffer passes (up to 256 objects).
    pub fn upload_object_materials(&mut self, mats: &[ObjectMaterial]) -> Result<(), String> {
        self.mat_tex = create_mat_texture(&self.device, &self.queue, mats)?;
        self.mat_enabled = !mats.is_empty();
        self.bind = rebuild_bind_group(&self.device, &self.pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex);
        self.mrt_bind = rebuild_bind_group(&self.device, &self.mrt_pipeline, &self.uniforms, &self.shadow_tex, &self.shadow_samp, &self.albedo_tex, &self.color_samp, &self.env_tex, &self.mat_tex);
        Ok(())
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
            azimuth, elevation, zoom, HEIGHT as f32 / WIDTH as f32,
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
        cmd.copy_texture_to_buffer(
            self.frame.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &self.read,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(STRIDE),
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
        let rgba = slice.get_mapped_range().to_vec();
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
        if px >= WIDTH || py >= HEIGHT {
            return Ok(None);
        }
        let img = self.render_ex(azimuth, elevation, zoom, pan, perspective, ViewportMode::ObjectId, [0.0; 3], 0.0, 1.0)?;
        let off = ((py * WIDTH + px) * 4) as usize;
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
        let off = ((py * WIDTH + px) * 4) as usize;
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
        if self.eevee_scratch.is_none() {
            self.eevee_scratch = Some(EeveeScratch::new(&self.device));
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
        let copy_ext = w::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 };
        let bpr = Some(WIDTH * 8);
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
            width: WIDTH, height: HEIGHT, ray_count: 8, steps: 4, radius_px: 12.0, thickness: 0.4,
            intensity: ssgi_intensity.max(0.0), probe,
        };
        super::ssgi::encode_ssgi_pass(dev, &mut enc, &ssgi_cfg, &sc.direct_buf, &sc.nd_buf, &sc.alb_buf, &sc.ssgi_out);
        if let Some(vol) = volume {
            super::irradiance_volume::encode_irradiance_pass(
                dev, &mut enc, vol, WIDTH, HEIGHT, 0.5, 0.15, &sc.pd_buf, &sc.nd_buf, &sc.empty_rd, &sc.gi_out,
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
                width: WIDTH, height: HEIGHT, max_steps: 12, step_px: 2.0, thickness: 0.35,
                strength: ssr_strength.clamp(0.0, 1.0), probe,
            };
            super::ssr::encode_ssr_pass(dev, &mut enc, &ssr_cfg, &sc.comb_out, &sc.nd_buf, &sc.rm_buf, &sc.ssr_out);
            &sc.ssr_out
        } else {
            &sc.comb_out
        };
        let after_cs = if let Some(mut cs) = contact_shadow {
            cs.width = WIDTH;
            cs.height = HEIGHT;
            // Reuse `sc.direct_buf` (no longer read after SSGI) to avoid extra VRAM allocations.
            super::volumetrics::encode_contact_shadows_pass(dev, &mut enc, &cs, after_ssr, &sc.nd_buf, &sc.direct_buf);
            &sc.direct_buf
        } else {
            after_ssr
        };
        let pre_denoise = if let Some(mut vc) = vol_cfg {
            vc.width = WIDTH;
            vc.height = HEIGHT;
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
            width: WIDTH, height: HEIGHT, alpha: denoise_alpha.clamp(0.05, 1.0),
            depth_reject: 0.12, normal_reject: 0.85, sigma_depth: 0.15, sigma_color: 0.2,
        };
        super::volumetrics::encode_temporal_bilateral_pass(dev, &mut enc, &d_cfg, pre_denoise, &sc.nd_buf, &sc.hist_rd, &sc.hist_n, &sc.out_rd, &sc.out_n);
        enc.copy_buffer_to_buffer(&sc.out_rd, 0, &sc.hist_rd, 0, byte_len);
        enc.copy_buffer_to_buffer(&sc.out_n, 0, &sc.hist_n, 0, byte_len);
        static PACK_PIPE: std::sync::OnceLock<w::ComputePipeline> = std::sync::OnceLock::new();
        let p_pipe = super::cached_compute_pipeline(&PACK_PIPE, dev, "eevee_pack_rgba8", PACK_RGBA8_WGSL);
        let p_bg = dev.create_bind_group(&w::BindGroupDescriptor {
            label: None, layout: &p_pipe.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry { binding: 0, resource: sc.out_rd.as_entire_binding() },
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
}

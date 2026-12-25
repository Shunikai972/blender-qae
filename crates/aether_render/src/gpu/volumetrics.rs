//! EEVEE Next-style participating-media volumetric raymarch and depth/normal-guided temporal
//! accumulation + 3x3 joint bilateral spatial denoise running as WGSL compute passes on Vulkan GPU.

use super::vulkan_device;
use wgpu::util::DeviceExt;

const VOLUMETRICS_WGSL: &str = r#"
struct Params {
    width: u32,
    height: u32,
    steps: u32,
    _pad0: u32,
    sigma_s: f32,
    sigma_a: f32,
    height_falloff: f32,
    base_height: f32,
    anisotropy: f32,
    max_dist: f32,
    sun_intensity: f32,
    ambient_intensity: f32,
    sun_dir: vec4f,
    scatter_color: vec4f,
    sun_color: vec4f,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> color_in: array<vec4f>;
// xyz = world position, w = linear depth (<= 0 means background).
@group(0) @binding(2) var<storage, read> pos_depth: array<vec4f>;
@group(0) @binding(3) var<storage, read_write> out_buf: array<vec4f>;

fn phase_hg(g_in: f32, cos_t: f32) -> f32 {
    let g = clamp(g_in, -0.95, 0.95);
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_t, 1e-4);
    return (1.0 - g2) / (4.0 * 3.14159265 * denom * sqrt(denom));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    if gid.x >= params.width || gid.y >= params.height {
        return;
    }
    let idx = gid.y * params.width + gid.x;
    let base = color_in[idx].xyz;
    let pd = pos_depth[idx];
    let hit = pd.w > 0.0;
    let dist = select(params.max_dist, min(pd.w, params.max_dist), hit);
    let sigma_s = max(params.sigma_s, 0.0);
    let sigma_a = max(params.sigma_a, 0.0);
    let sigma_t = sigma_s + sigma_a;
    if sigma_t <= 1e-6 || dist <= 1e-5 {
        out_buf[idx] = vec4f(base, 1.0);
        return;
    }
    let rd = select(vec3f(0.0, 1.0, 0.0), normalize(pd.xyz), hit && length(pd.xyz) > 1e-5);
    let sun_d = normalize(params.sun_dir.xyz);
    let hg = phase_hg(params.anisotropy, dot(rd, sun_d));
    let sun_src = params.sun_color.xyz * (params.sun_intensity * hg)
        + vec3f(params.ambient_intensity * 0.07957747);
    let albedo_s = params.scatter_color.xyz * (sigma_s / sigma_t);

    let steps = max(params.steps, 1u);
    let ds = dist / f32(steps);
    var trans = 1.0;
    var in_scat = vec3f(0.0);
    for (var s = 0u; s < steps; s = s + 1u) {
        let t = (f32(s) + 0.5) * ds;
        let wz = select(params.base_height, pd.z * (t / max(dist, 1e-5)), hit);
        let dens = select(
            1.0,
            exp(-max(params.height_falloff, 0.0) * max(wz - params.base_height, 0.0)),
            params.height_falloff > 1e-6
        );
        let step_tr = exp(-sigma_t * dens * ds);
        in_scat = in_scat + trans * albedo_s * sun_src * (1.0 - step_tr);
        trans = trans * step_tr;
    }
    out_buf[idx] = vec4f(base * trans + in_scat, trans);
}
"#;

const TEMPORAL_BILATERAL_WGSL: &str = r#"
struct Params {
    width: u32,
    height: u32,
    alpha: f32,
    depth_reject: f32,
    normal_reject: f32,
    sigma_depth: f32,
    sigma_color: f32,
    _pad0: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> curr_rgb: array<vec4f>;
@group(0) @binding(2) var<storage, read> normal_depth: array<vec4f>;
@group(0) @binding(3) var<storage, read> hist_rgb_depth: array<vec4f>;
@group(0) @binding(4) var<storage, read> hist_normal: array<vec4f>;
@group(0) @binding(5) var<storage, read_write> out_rgb_depth: array<vec4f>;
@group(0) @binding(6) var<storage, read_write> out_normal: array<vec4f>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    if gid.x >= params.width || gid.y >= params.height {
        return;
    }
    let w = i32(params.width);
    let h = i32(params.height);
    let idx = gid.y * params.width + gid.x;
    let nd = normal_depth[idx];
    let c_depth = nd.w;
    let c_n = select(vec3f(0.0), normalize(nd.xyz), length(nd.xyz) > 0.1);
    let c_col = curr_rgb[idx].xyz;

    // 3x3 joint bilateral edge-preserving spatial denoise.
    let inv_sd2 = 1.0 / max(2.0 * params.sigma_depth * params.sigma_depth, 1e-6);
    let inv_sc2 = 1.0 / max(2.0 * params.sigma_color * params.sigma_color, 1e-6);
    var sum_c = vec3f(0.0);
    var sum_w = 0.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        let py = clamp(i32(gid.y) + dy, 0, h - 1);
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let px = clamp(i32(gid.x) + dx, 0, w - 1);
            let sidx = u32(py * w + px);
            let snd = normal_depth[sidx];
            let s_col = curr_rgb[sidx].xyz;
            let dd = snd.w - c_depth;
            let dc = s_col - c_col;
            let wd = exp(-(dd * dd) * inv_sd2);
            let wc = exp(-dot(dc, dc) * inv_sc2);
            var wn = 1.0;
            if c_depth > 0.0 && snd.w > 0.0 {
                let sn = select(vec3f(0.0), normalize(snd.xyz), length(snd.xyz) > 0.1);
                let ndot = max(dot(c_n, sn), 0.0);
                wn = ndot * ndot * ndot * ndot;
            } else if (c_depth > 0.0) != (snd.w > 0.0) {
                wn = 0.0;
            }
            let wt = wd * wc * wn;
            sum_c = sum_c + s_col * wt;
            sum_w = sum_w + wt;
        }
    }
    let filtered = select(c_col, sum_c / sum_w, sum_w > 1e-6);

    // Depth- and normal-guided temporal accumulation (rejects disocclusions cleanly).
    let prev = hist_rgb_depth[idx];
    let prev_n = hist_normal[idx].xyz;
    let valid_depth = prev.w > 0.0 && c_depth > 0.0 && abs(c_depth - prev.w) <= params.depth_reject;
    let valid_nrm = length(prev_n) > 0.1 && dot(c_n, normalize(prev_n)) >= params.normal_reject;
    let bg_match = prev.w <= 0.0 && c_depth <= 0.0 && hist_normal[idx].w > 0.5;
    let accept = (valid_depth && valid_nrm) || bg_match;
    let alpha = clamp(params.alpha, 0.0, 1.0);
    let blended = select(filtered, mix(prev.xyz, filtered, alpha), accept);
    out_rgb_depth[idx] = vec4f(blended, max(c_depth, 0.0));
    out_normal[idx] = vec4f(c_n, 1.0);
}
"#;

#[derive(Debug, Clone, Copy)]
pub struct VolumetricConfig {
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub sigma_s: f32,
    pub sigma_a: f32,
    pub height_falloff: f32,
    pub base_height: f32,
    pub anisotropy: f32,
    pub max_dist: f32,
    pub sun_intensity: f32,
    pub ambient_intensity: f32,
    pub sun_dir: [f32; 3],
    pub scatter_color: [f32; 3],
    pub sun_color: [f32; 3],
}

#[derive(Debug, Clone, Copy)]
pub struct TemporalDenoiseConfig {
    pub width: u32,
    pub height: u32,
    pub alpha: f32,
    pub depth_reject: f32,
    pub normal_reject: f32,
    pub sigma_depth: f32,
    pub sigma_color: f32,
}

#[derive(Debug, Clone)]
pub struct TemporalHistory {
    pub rgb_depth: Vec<[f32; 4]>,
    pub normal_valid: Vec<[f32; 4]>,
}

fn pack_vec4(data: &[[f32; 4]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() * 16);
    for v in data {
        for c in v {
            out.extend_from_slice(&c.to_le_bytes());
        }
    }
    out
}

pub(crate) fn encode_volumetrics_pass(
    device: &wgpu::Device,
    cmd: &mut wgpu::CommandEncoder,
    cfg: &VolumetricConfig,
    c_buf: &wgpu::Buffer,
    pd_buf: &wgpu::Buffer,
    out_buf: &wgpu::Buffer,
) {
    static PIPE: std::sync::OnceLock<wgpu::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, device, "Volumetrics pass", VOLUMETRICS_WGSL);
    let mut params = Vec::with_capacity(96);
    for u in [cfg.width, cfg.height, cfg.steps.max(1), 0] {
        params.extend_from_slice(&u.to_le_bytes());
    }
    for f in [
        cfg.sigma_s, cfg.sigma_a, cfg.height_falloff, cfg.base_height,
        cfg.anisotropy, cfg.max_dist, cfg.sun_intensity, cfg.ambient_intensity,
        cfg.sun_dir[0], cfg.sun_dir[1], cfg.sun_dir[2], 0.0,
        cfg.scatter_color[0], cfg.scatter_color[1], cfg.scatter_color[2], 0.0,
        cfg.sun_color[0], cfg.sun_color[1], cfg.sun_color[2], 0.0,
    ] {
        params.extend_from_slice(&f.to_le_bytes());
    }
    let p_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: p_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: c_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: pd_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: out_buf.as_entire_binding() },
        ],
    });
    let mut pass = cmd.begin_compute_pass(&Default::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
}

/// Run participating-media volumetric raymarch on Vulkan GPU, returning `(rgb, transmittance)` per pixel.
pub fn run_gpu_volumetrics(
    cfg: &VolumetricConfig,
    color_rgb: &[[f32; 3]],
    pos_depth: &[[f32; 4]],
) -> Result<Vec<[f32; 4]>, String> {
    let n = (cfg.width as usize)
        .checked_mul(cfg.height as usize)
        .ok_or("Volumetric resolution overflow")?;
    if n == 0 || color_rgb.len() != n || pos_depth.len() != n {
        return Err("Invalid volumetric buffer sizes".into());
    }
    let (device, queue, _) = vulkan_device()?;
    let col4: Vec<[f32; 4]> = color_rgb.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect();
    let c_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &pack_vec4(&col4), usage: wgpu::BufferUsages::STORAGE,
    });
    let pd_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &pack_vec4(pos_depth), usage: wgpu::BufferUsages::STORAGE,
    });
    let out_bytes = (n * 16) as u64;
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: out_bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: out_bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let mut cmd = device.create_command_encoder(&Default::default());
    encode_volumetrics_pass(&device, &mut cmd, cfg, &c_buf, &pd_buf, &out_buf);
    cmd.copy_buffer_to_buffer(&out_buf, 0, &read_buf, 0, out_bytes);
    queue.submit([cmd.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    read_buf.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let raw = read_buf.slice(..).get_mapped_range().to_vec();
    read_buf.unmap();
    Ok(raw
        .chunks_exact(16)
        .map(|b| [
            f32::from_le_bytes(b[0..4].try_into().unwrap()),
            f32::from_le_bytes(b[4..8].try_into().unwrap()),
            f32::from_le_bytes(b[8..12].try_into().unwrap()),
            f32::from_le_bytes(b[12..16].try_into().unwrap()),
        ])
        .collect())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn encode_temporal_bilateral_pass(
    device: &wgpu::Device,
    cmd: &mut wgpu::CommandEncoder,
    cfg: &TemporalDenoiseConfig,
    c_buf: &wgpu::Buffer,
    nd_buf: &wgpu::Buffer,
    hrd_buf: &wgpu::Buffer,
    hn_buf: &wgpu::Buffer,
    out_rd_buf: &wgpu::Buffer,
    out_n_buf: &wgpu::Buffer,
) {
    static PIPE: std::sync::OnceLock<wgpu::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, device, "Temporal bilateral pass", TEMPORAL_BILATERAL_WGSL);
    let mut params = Vec::with_capacity(32);
    for u in [cfg.width, cfg.height] {
        params.extend_from_slice(&u.to_le_bytes());
    }
    for f in [cfg.alpha, cfg.depth_reject, cfg.normal_reject, cfg.sigma_depth, cfg.sigma_color] {
        params.extend_from_slice(&f.to_le_bytes());
    }
    params.extend_from_slice(&0u32.to_le_bytes());
    let p_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: p_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: c_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: nd_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: hrd_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: hn_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: out_rd_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 6, resource: out_n_buf.as_entire_binding() },
        ],
    });
    let mut pass = cmd.begin_compute_pass(&Default::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
}

/// Run 3x3 joint bilateral denoise + depth/normal-guided temporal accumulation on Vulkan GPU.
pub fn run_gpu_temporal_bilateral_denoise(
    cfg: &TemporalDenoiseConfig,
    color_rgb: &[[f32; 3]],
    normal_depth: &[[f32; 4]],
    history: Option<&TemporalHistory>,
) -> Result<(Vec<[f32; 3]>, TemporalHistory), String> {
    let n = (cfg.width as usize)
        .checked_mul(cfg.height as usize)
        .ok_or("Temporal denoise resolution overflow")?;
    if n == 0 || color_rgb.len() != n || normal_depth.len() != n {
        return Err("Invalid temporal denoise buffer sizes".into());
    }
    let empty_rd;
    let empty_nv;
    let (hist_rd, hist_nv) = match history {
        Some(h) if h.rgb_depth.len() == n && h.normal_valid.len() == n => {
            (h.rgb_depth.as_slice(), h.normal_valid.as_slice())
        }
        _ => {
            empty_rd = vec![[0.0; 4]; n];
            empty_nv = vec![[0.0; 4]; n];
            (empty_rd.as_slice(), empty_nv.as_slice())
        }
    };
    let (device, queue, _) = vulkan_device()?;
    let col4: Vec<[f32; 4]> = color_rgb.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect();
    let c_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &pack_vec4(&col4), usage: wgpu::BufferUsages::STORAGE,
    });
    let nd_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &pack_vec4(normal_depth), usage: wgpu::BufferUsages::STORAGE,
    });
    let hrd_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &pack_vec4(hist_rd), usage: wgpu::BufferUsages::STORAGE,
    });
    let hn_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &pack_vec4(hist_nv), usage: wgpu::BufferUsages::STORAGE,
    });
    let out_bytes = (n * 16) as u64;
    let out_rd_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: out_bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let out_n_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: out_bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let read_rd = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: out_bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let read_n = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: out_bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let mut cmd = device.create_command_encoder(&Default::default());
    encode_temporal_bilateral_pass(&device, &mut cmd, cfg, &c_buf, &nd_buf, &hrd_buf, &hn_buf, &out_rd_buf, &out_n_buf);
    cmd.copy_buffer_to_buffer(&out_rd_buf, 0, &read_rd, 0, out_bytes);
    cmd.copy_buffer_to_buffer(&out_n_buf, 0, &read_n, 0, out_bytes);
    queue.submit([cmd.finish()]);
    let (tx1, rx1) = std::sync::mpsc::channel();
    let (tx2, rx2) = std::sync::mpsc::channel();
    read_rd.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx1.send(r); });
    read_n.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx2.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx1.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    rx2.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let raw_rd = read_rd.slice(..).get_mapped_range().to_vec();
    let raw_n = read_n.slice(..).get_mapped_range().to_vec();
    read_rd.unmap();
    read_n.unmap();
    let decode = |bytes: &[u8]| -> Vec<[f32; 4]> {
        bytes
            .chunks_exact(16)
            .map(|b| [
                f32::from_le_bytes(b[0..4].try_into().unwrap()),
                f32::from_le_bytes(b[4..8].try_into().unwrap()),
                f32::from_le_bytes(b[8..12].try_into().unwrap()),
                f32::from_le_bytes(b[12..16].try_into().unwrap()),
            ])
            .collect()
    };
    let rgb_depth = decode(&raw_rd);
    let normal_valid = decode(&raw_n);
    let out_rgb = rgb_depth.iter().map(|v| [v[0], v[1], v[2]]).collect();
    Ok((out_rgb, TemporalHistory { rgb_depth, normal_valid }))
}

const CONTACT_SHADOW_WGSL: &str = r#"
struct Params {
    width: u32,
    height: u32,
    steps: u32,
    _pad0: u32,
    max_px: f32,
    thickness: f32,
    bias: f32,
    strength: f32,
    sun_dir: vec4f, // xy = screen-space march direction, z = depth step per px (+ closer, - deeper)
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> color_in: array<vec4f>;
// xyz = view-space normal, w = linear depth (<= 0 means background).
@group(0) @binding(2) var<storage, read> normal_depth: array<vec4f>;
@group(0) @binding(3) var<storage, read_write> out_buf: array<vec4f>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    if gid.x >= params.width || gid.y >= params.height {
        return;
    }
    let w = i32(params.width);
    let h = i32(params.height);
    let idx = gid.y * params.width + gid.x;
    let base = color_in[idx].xyz;
    let nd = normal_depth[idx];
    if nd.w <= 0.0 || params.strength <= 1e-5 {
        out_buf[idx] = vec4f(base, 1.0);
        return;
    }
    let len2 = length(params.sun_dir.xy);
    if len2 < 1e-5 {
        out_buf[idx] = vec4f(base, 1.0);
        return;
    }
    let dir2 = params.sun_dir.xy / len2;
    let dz_per_px = params.sun_dir.z;
    let steps = max(params.steps, 1u);
    let step_px = max(params.max_px, 1.0) / f32(steps);
    var occ = 0.0;
    for (var s = 1u; s <= steps; s = s + 1u) {
        let dist_px = f32(s) * step_px;
        let px = i32(round(f32(gid.x) + dir2.x * dist_px));
        let py = i32(round(f32(gid.y) + dir2.y * dist_px));
        if px < 0 || py < 0 || px >= w || py >= h {
            break;
        }
        let sidx = u32(py * w + px);
        let sd = normal_depth[sidx].w;
        if sd <= 0.0 {
            continue;
        }
        let ray_d = nd.w + dz_per_px * dist_px;
        let diff = ray_d - sd;
        if diff > params.bias && diff < params.thickness {
            occ = 1.0 - 0.5 * (f32(s) / f32(steps));
            break;
        }
    }
    let vis = 1.0 - clamp(occ * params.strength, 0.0, 1.0);
    out_buf[idx] = vec4f(base * vis, vis);
}
"#;

const VOLUMETRICS_SHADOWED_WGSL: &str = r#"
struct Params {
    width: u32,
    height: u32,
    steps: u32,
    shadow_steps: u32,
    sigma_s: f32,
    sigma_a: f32,
    height_falloff: f32,
    base_height: f32,
    anisotropy: f32,
    max_dist: f32,
    sun_intensity: f32,
    ambient_intensity: f32,
    sun_dir: vec4f,
    scatter_color: vec4f,
    sun_color: vec4f,
    // xy = screen-space light dir, z = shadow march max_px, w = shadow thickness
    shadow_cfg: vec4f,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> color_in: array<vec4f>;
@group(0) @binding(2) var<storage, read> pos_depth: array<vec4f>;
@group(0) @binding(3) var<storage, read_write> out_buf: array<vec4f>;

fn phase_hg(g_in: f32, cos_t: f32) -> f32 {
    let g = clamp(g_in, -0.95, 0.95);
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_t, 1e-4);
    return (1.0 - g2) / (4.0 * 3.14159265 * denom * sqrt(denom));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    if gid.x >= params.width || gid.y >= params.height {
        return;
    }
    let w = i32(params.width);
    let h = i32(params.height);
    let idx = gid.y * params.width + gid.x;
    let base = color_in[idx].xyz;
    let pd = pos_depth[idx];
    let hit = pd.w > 0.0;
    let dist = select(params.max_dist, min(pd.w, params.max_dist), hit);
    let sigma_s = max(params.sigma_s, 0.0);
    let sigma_a = max(params.sigma_a, 0.0);
    let sigma_t = sigma_s + sigma_a;
    if sigma_t <= 1e-6 || dist <= 1e-5 {
        out_buf[idx] = vec4f(base, 1.0);
        return;
    }
    let rd = select(vec3f(0.0, 1.0, 0.0), normalize(pd.xyz), hit && length(pd.xyz) > 1e-5);
    let sun_d = normalize(params.sun_dir.xyz);
    let hg = phase_hg(params.anisotropy, dot(rd, sun_d));
    let sun_col = params.sun_color.xyz * (params.sun_intensity * hg);
    let amb_col = vec3f(params.ambient_intensity * 0.07957747);
    let albedo_s = params.scatter_color.xyz * (sigma_s / sigma_t);

    let sdir_len = length(params.shadow_cfg.xy);
    let sdir = select(vec2f(0.0), params.shadow_cfg.xy / max(sdir_len, 1e-5), sdir_len > 1e-5);
    let s_steps = params.shadow_steps;
    let s_max_px = max(params.shadow_cfg.z, 1.0);
    let s_thick = max(params.shadow_cfg.w, 0.05);

    let steps = max(params.steps, 1u);
    let ds = dist / f32(steps);
    var trans = 1.0;
    var in_scat = vec3f(0.0);
    for (var s = 0u; s < steps; s = s + 1u) {
        let t = (f32(s) + 0.5) * ds;
        let wz = select(params.base_height, pd.z * (t / max(dist, 1e-5)), hit);
        let dens = select(
            1.0,
            exp(-max(params.height_falloff, 0.0) * max(wz - params.base_height, 0.0)),
            params.height_falloff > 1e-6
        );
        // Screen-space volumetric shadow march: any closer geometry along shadow_cfg.xy occludes sun in-scatter.
        var vis = 1.0;
        if s_steps > 0u && sdir_len > 1e-5 {
            let step_px = s_max_px / f32(s_steps);
            for (var k = 1u; k <= s_steps; k = k + 1u) {
                let dpx = f32(k) * step_px;
                let px = i32(round(f32(gid.x) + sdir.x * dpx));
                let py = i32(round(f32(gid.y) + sdir.y * dpx));
                if px < 0 || py < 0 || px >= w || py >= h {
                    break;
                }
                let sd = pos_depth[u32(py * w + px)].w;
                if sd > 0.0 && sd < t && (t - sd) < s_thick {
                    vis = 0.0;
                    break;
                }
            }
        }
        let step_tr = exp(-sigma_t * dens * ds);
        in_scat = in_scat + trans * albedo_s * (sun_col * vis + amb_col) * (1.0 - step_tr);
        trans = trans * step_tr;
    }
    out_buf[idx] = vec4f(base * trans + in_scat, trans);
}
"#;

#[derive(Debug, Clone, Copy)]
pub struct ContactShadowConfig {
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub max_px: f32,
    pub thickness: f32,
    pub bias: f32,
    pub strength: f32,
    /// `xy` = screen-space march direction toward light, `z` = linear depth slope per pixel.
    pub light_dir_screen: [f32; 3],
}

/// Encode screen-space contact shadows into an existing `CommandEncoder` (zero CPU readback).
pub(crate) fn encode_contact_shadows_pass(
    device: &wgpu::Device,
    cmd: &mut wgpu::CommandEncoder,
    cfg: &ContactShadowConfig,
    c_buf: &wgpu::Buffer,
    nd_buf: &wgpu::Buffer,
    out_buf: &wgpu::Buffer,
) {
    static PIPE: std::sync::OnceLock<wgpu::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, device, "Contact shadow pass", CONTACT_SHADOW_WGSL);
    let mut params = Vec::with_capacity(48);
    for u in [cfg.width, cfg.height, cfg.steps.max(1), 0] {
        params.extend_from_slice(&u.to_le_bytes());
    }
    for f in [
        cfg.max_px, cfg.thickness, cfg.bias, cfg.strength,
        cfg.light_dir_screen[0], cfg.light_dir_screen[1], cfg.light_dir_screen[2], 0.0,
    ] {
        params.extend_from_slice(&f.to_le_bytes());
    }
    let p_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: p_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: c_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: nd_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: out_buf.as_entire_binding() },
        ],
    });
    let mut pass = cmd.begin_compute_pass(&Default::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
}

/// Run screen-space contact shadow compute pass on Vulkan GPU, returning `(shaded_rgb, visibility)`.
pub fn run_gpu_contact_shadows(
    cfg: &ContactShadowConfig,
    color_rgb: &[[f32; 3]],
    normal_depth: &[[f32; 4]],
) -> Result<Vec<[f32; 4]>, String> {
    let n = (cfg.width as usize)
        .checked_mul(cfg.height as usize)
        .ok_or("Contact shadow resolution overflow")?;
    if n == 0 || color_rgb.len() != n || normal_depth.len() != n {
        return Err("Invalid contact shadow buffer sizes".into());
    }
    let (device, queue, _) = vulkan_device()?;
    let col4: Vec<[f32; 4]> = color_rgb.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect();
    let c_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &pack_vec4(&col4), usage: wgpu::BufferUsages::STORAGE,
    });
    let nd_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &pack_vec4(normal_depth), usage: wgpu::BufferUsages::STORAGE,
    });
    let out_bytes = (n * 16) as u64;
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: out_bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: out_bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let mut cmd = device.create_command_encoder(&Default::default());
    encode_contact_shadows_pass(&device, &mut cmd, cfg, &c_buf, &nd_buf, &out_buf);
    cmd.copy_buffer_to_buffer(&out_buf, 0, &read_buf, 0, out_bytes);
    queue.submit([cmd.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    read_buf.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let raw = read_buf.slice(..).get_mapped_range().to_vec();
    read_buf.unmap();
    Ok(raw
        .chunks_exact(16)
        .map(|b| [
            f32::from_le_bytes(b[0..4].try_into().unwrap()),
            f32::from_le_bytes(b[4..8].try_into().unwrap()),
            f32::from_le_bytes(b[8..12].try_into().unwrap()),
            f32::from_le_bytes(b[12..16].try_into().unwrap()),
        ])
        .collect())
}

/// Encode shadowed volumetric raymarch (screen-space god-rays) into an existing `CommandEncoder`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn encode_volumetrics_shadowed_pass(
    device: &wgpu::Device,
    cmd: &mut wgpu::CommandEncoder,
    cfg: &VolumetricConfig,
    shadow_steps: u32,
    shadow_screen_dir: [f32; 2],
    shadow_max_px: f32,
    shadow_thickness: f32,
    c_buf: &wgpu::Buffer,
    pd_buf: &wgpu::Buffer,
    out_buf: &wgpu::Buffer,
) {
    static PIPE: std::sync::OnceLock<wgpu::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, device, "Volumetrics shadowed pass", VOLUMETRICS_SHADOWED_WGSL);
    let mut params = Vec::with_capacity(112);
    for u in [cfg.width, cfg.height, cfg.steps.max(1), shadow_steps] {
        params.extend_from_slice(&u.to_le_bytes());
    }
    for f in [
        cfg.sigma_s, cfg.sigma_a, cfg.height_falloff, cfg.base_height,
        cfg.anisotropy, cfg.max_dist, cfg.sun_intensity, cfg.ambient_intensity,
        cfg.sun_dir[0], cfg.sun_dir[1], cfg.sun_dir[2], 0.0,
        cfg.scatter_color[0], cfg.scatter_color[1], cfg.scatter_color[2], 0.0,
        cfg.sun_color[0], cfg.sun_color[1], cfg.sun_color[2], 0.0,
        shadow_screen_dir[0], shadow_screen_dir[1], shadow_max_px, shadow_thickness,
    ] {
        params.extend_from_slice(&f.to_le_bytes());
    }
    let p_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: p_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: c_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: pd_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: out_buf.as_entire_binding() },
        ],
    });
    let mut pass = cmd.begin_compute_pass(&Default::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
}

/// Run shadowed volumetric raymarch (screen-space volumetric occlusion / god-rays) on Vulkan GPU.
pub fn run_gpu_volumetrics_shadowed(
    cfg: &VolumetricConfig,
    shadow_steps: u32,
    shadow_screen_dir: [f32; 2],
    shadow_max_px: f32,
    shadow_thickness: f32,
    color_rgb: &[[f32; 3]],
    pos_depth: &[[f32; 4]],
) -> Result<Vec<[f32; 4]>, String> {
    let n = (cfg.width as usize)
        .checked_mul(cfg.height as usize)
        .ok_or("Volumetric resolution overflow")?;
    if n == 0 || color_rgb.len() != n || pos_depth.len() != n {
        return Err("Invalid volumetric buffer sizes".into());
    }
    let (device, queue, _) = vulkan_device()?;
    let col4: Vec<[f32; 4]> = color_rgb.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect();
    let c_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &pack_vec4(&col4), usage: wgpu::BufferUsages::STORAGE,
    });
    let pd_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None, contents: &pack_vec4(pos_depth), usage: wgpu::BufferUsages::STORAGE,
    });
    let out_bytes = (n * 16) as u64;
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: out_bytes, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: out_bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let mut cmd = device.create_command_encoder(&Default::default());
    encode_volumetrics_shadowed_pass(
        &device, &mut cmd, cfg, shadow_steps, shadow_screen_dir, shadow_max_px, shadow_thickness, &c_buf, &pd_buf, &out_buf,
    );
    cmd.copy_buffer_to_buffer(&out_buf, 0, &read_buf, 0, out_bytes);
    queue.submit([cmd.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    read_buf.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let raw = read_buf.slice(..).get_mapped_range().to_vec();
    read_buf.unmap();
    Ok(raw
        .chunks_exact(16)
        .map(|b| [
            f32::from_le_bytes(b[0..4].try_into().unwrap()),
            f32::from_le_bytes(b[4..8].try_into().unwrap()),
            f32::from_le_bytes(b[8..12].try_into().unwrap()),
            f32::from_le_bytes(b[12..16].try_into().unwrap()),
        ])
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beer_lambert_and_hg_forward_scattering_match_analytic() {
        let col = vec![[1.0, 0.8, 0.6]; 4];
        let pd = vec![[0.0, 2.0, 0.0, 2.0]; 4];
        let mut cfg = VolumetricConfig {
            width: 2, height: 2, steps: 16,
            sigma_s: 0.2, sigma_a: 0.3, height_falloff: 0.0, base_height: 0.0,
            anisotropy: 0.0, max_dist: 10.0, sun_intensity: 2.0, ambient_intensity: 0.0,
            sun_dir: [0.0, 1.0, 0.0], scatter_color: [1.0, 1.0, 1.0], sun_color: [1.0, 1.0, 1.0],
        };
        let iso = run_gpu_volumetrics(&cfg, &col, &pd).unwrap();
        let expected_t = (-0.5_f32 * 2.0_f32).exp();
        assert!((iso[0][3] - expected_t).abs() < 1e-3, "trans={} expected={}", iso[0][3], expected_t);
        cfg.anisotropy = 0.7;
        let fwd = run_gpu_volumetrics(&cfg, &col, &pd).unwrap();
        assert!(fwd[0][0] > iso[0][0] + 0.1, "HG forward scatter must brighten toward sun: fwd={} iso={}", fwd[0][0], iso[0][0]);
    }

    #[test]
    fn temporal_accumulation_blends_and_rejects_disocclusion() {
        let cfg = TemporalDenoiseConfig {
            width: 2, height: 2, alpha: 0.25, depth_reject: 0.1, normal_reject: 0.9,
            sigma_depth: 0.2, sigma_color: 1.0,
        };
        let nd1 = vec![[0.0, 0.0, 1.0, 2.0]; 4];
        let (f1, h1) = run_gpu_temporal_bilateral_denoise(&cfg, &vec![[0.2, 0.2, 0.2]; 4], &nd1, None).unwrap();
        assert!((f1[0][0] - 0.2).abs() < 1e-4);
        // Same depth/normal blends 75% history (0.2) + 25% new (1.0) = 0.4
        let (f2, h2) = run_gpu_temporal_bilateral_denoise(&cfg, &vec![[1.0, 1.0, 1.0]; 4], &nd1, Some(&h1)).unwrap();
        assert!((f2[0][0] - 0.4).abs() < 1e-3, "expected EMA 0.4, got {}", f2[0][0]);
        // Disoccluded depth jump (2.0 -> 5.0) must reject history and return 1.0 cleanly.
        let nd_jump = vec![[0.0, 0.0, 1.0, 5.0]; 4];
        let (f3, _) = run_gpu_temporal_bilateral_denoise(&cfg, &vec![[1.0, 1.0, 1.0]; 4], &nd_jump, Some(&h2)).unwrap();
        assert!((f3[0][0] - 1.0).abs() < 1e-3, "disocclusion must reject stale history, got {}", f3[0][0]);
    }

    #[test]
    fn contact_shadows_and_volumetric_occlusion_respond_to_depth() {
        let (w, h) = (8u32, 8u32);
        let n = (w * h) as usize;
        let col = vec![[1.0, 1.0, 1.0]; n];
        // Floor at depth 4.0, closer blocker wall at x=4..6 (depth 2.5).
        let mut nd = vec![[0.0, 0.0, 1.0, 4.0]; n];
        let mut pd = vec![[0.0, 4.0, 0.0, 4.0]; n];
        for y in 0..h {
            for x in 4..6 {
                let i = (y * w + x) as usize;
                nd[i] = [-1.0, 0.0, 0.0, 2.5];
                pd[i] = [0.0, 2.5, 0.0, 2.5];
            }
        }
        let cs_cfg = ContactShadowConfig {
            width: w, height: h, steps: 6, max_px: 5.0, thickness: 2.5, bias: 0.05, strength: 0.8,
            light_dir_screen: [1.0, 0.0, 0.0],
        };
        let cs = run_gpu_contact_shadows(&cs_cfg, &col, &nd).unwrap();
        assert!(cs[(4 * w + 2) as usize][3] < 0.5, "pixel left of blocker must be occluded: {:?}", cs[(4 * w + 2) as usize]);
        assert!((cs[(4 * w + 7) as usize][3] - 1.0).abs() < 1e-4, "pixel right of blocker must stay lit: {:?}", cs[(4 * w + 7) as usize]);

        let vc = VolumetricConfig {
            width: w, height: h, steps: 16,
            sigma_s: 0.4, sigma_a: 0.1, height_falloff: 0.0, base_height: 0.0,
            anisotropy: 0.0, max_dist: 8.0, sun_intensity: 4.0, ambient_intensity: 0.0,
            sun_dir: [0.0, 1.0, 0.0], scatter_color: [1.0, 1.0, 1.0], sun_color: [1.0, 1.0, 1.0],
        };
        let shv = run_gpu_volumetrics_shadowed(&vc, 6, [1.0, 0.0], 5.0, 4.0, &col, &pd).unwrap();
        let unocc = shv[(4 * w + 7) as usize][0];
        let occ = shv[(4 * w + 2) as usize][0];
        // Analytic delta: segment [0..2.5] is sunlit, [2.5..4.0] is occluded (0.3555 - 0.3170 = 0.0385).
        assert!(occ < unocc - 0.03, "occluded volumetric ray must darken in-scatter: occ={occ} unocc={unocc}");
    }
}

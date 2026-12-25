//! Pure-GPU Edge-Avoiding À-Trous Wavelet Denoiser (Dammertz et al. 2010, WGSL compute, `#![forbid(unsafe_code)]`).
//! Filters linear HDR path-traced images using primary-hit albedo and normal guide planes from
//! `GpuPathTraceHdrOutput` without any external executable dependency.

use super::pathtrace::GpuPathTraceHdrOutput;
use super::vulkan_device;
use wgpu::util::DeviceExt;

const ATROUS_WGSL: &str = r#"
struct Params {
    width: u32,
    height: u32,
    step: u32,
    _pad0: u32,
    sigma_color: f32,
    sigma_normal: f32,
    sigma_albedo: f32,
    _pad1: f32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> col_in: array<vec4f>;
@group(0) @binding(2) var<storage, read> alb_in: array<vec4f>;
@group(0) @binding(3) var<storage, read> nrm_in: array<vec4f>;
@group(0) @binding(4) var<storage, read_write> col_out: array<vec4f>;

// 5-tap B3-spline wavelet kernel weights: [1/16, 4/16, 6/16, 4/16, 1/16]
fn b3_weight(k: i32) -> f32 {
    let ak = abs(k);
    if ak == 0 { return 0.375; }
    if ak == 1 { return 0.25; }
    return 0.0625;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    if gid.x >= params.width || gid.y >= params.height {
        return;
    }
    let w = i32(params.width);
    let h = i32(params.height);
    let idx = gid.y * params.width + gid.x;
    let c0 = col_in[idx];
    let a0 = alb_in[idx].xyz;
    let n0 = nrm_in[idx].xyz;
    let has_n0 = dot(n0, n0) > 0.01;
    let step = i32(max(params.step, 1u));
    let inv_c2 = 1.0 / max(2.0 * params.sigma_color * params.sigma_color, 1e-6);
    let inv_a2 = 1.0 / max(2.0 * params.sigma_albedo * params.sigma_albedo, 1e-6);
    let inv_n2 = 1.0 / max(2.0 * params.sigma_normal * params.sigma_normal, 1e-6);

    var acc = vec3f(0.0);
    var wsum = 0.0;
    for (var dy = -2; dy <= 2; dy = dy + 1) {
        let py = clamp(i32(gid.y) + dy * step, 0, h - 1);
        let ky = b3_weight(dy);
        for (var dx = -2; dx <= 2; dx = dx + 1) {
            let px = clamp(i32(gid.x) + dx * step, 0, w - 1);
            let sidx = u32(py * w + px);
            let c1 = col_in[sidx].xyz;
            let a1 = alb_in[sidx].xyz;
            let n1 = nrm_in[sidx].xyz;
            let has_n1 = dot(n1, n1) > 0.01;

            let dc = c1 - c0.xyz;
            let da = a1 - a0;
            let wc = exp(-dot(dc, dc) * inv_c2);
            let wa = exp(-dot(da, da) * inv_a2);
            var wn = 1.0;
            if has_n0 && has_n1 {
                let dn = normalize(n1) - normalize(n0);
                wn = exp(-dot(dn, dn) * inv_n2);
            } else if has_n0 != has_n1 {
                wn = 0.0;
            }
            let wt = b3_weight(dx) * ky * wc * wa * wn;
            acc = acc + c1 * wt;
            wsum = wsum + wt;
        }
    }
    let filtered = select(c0.xyz, acc / wsum, wsum > 1e-8);
    col_out[idx] = vec4f(filtered, c0.w);
}
"#;

#[derive(Debug, Clone, Copy)]
pub struct AtrousConfig {
    pub iterations: u32,
    pub sigma_color: f32,
    pub sigma_normal: f32,
    pub sigma_albedo: f32,
}

impl Default for AtrousConfig {
    fn default() -> Self {
        Self {
            iterations: 4,
            sigma_color: 0.35,
            sigma_normal: 0.25,
            sigma_albedo: 0.15,
        }
    }
}

fn pack_rgb4(data: &[[f32; 3]], alpha: Option<&[f32]>) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() * 16);
    for (i, rgb) in data.iter().enumerate() {
        let a = alpha.and_then(|s| s.get(i).copied()).unwrap_or(1.0);
        for v in [rgb[0], rgb[1], rgb[2], a] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

/// Denoise a `GpuPathTraceHdrOutput` directly on Vulkan GPU using multi-scale À-Trous wavelets
/// guided by primary-hit albedo and normal planes. Preserves alpha and unclamped HDR energy.
pub fn denoise_hdr_atrous_gpu(
    hdr: &GpuPathTraceHdrOutput,
    cfg: &AtrousConfig,
) -> Result<GpuPathTraceHdrOutput, String> {
    let n = u64::from(hdr.width) * u64::from(hdr.height);
    if !(1..=16_777_216).contains(&n) {
        return Err("Invalid HDR dimensions for GPU À-Trous denoiser".into());
    }
    let len = n as usize;
    if hdr.color.len() != len
        || hdr.alpha.len() != len
        || hdr.albedo.len() != len
        || hdr.normal.len() != len
    {
        return Err("Inconsistent HDR plane lengths for GPU À-Trous denoiser".into());
    }
    let iters = cfg.iterations.clamp(1, 7);
    let (device, queue, _) = vulkan_device()?;
    static PIPE: std::sync::OnceLock<wgpu::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, &device, "Atrous wavelet pass", ATROUS_WGSL);
    let buf_bytes = (len * 16) as u64;
    let col_a = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: &pack_rgb4(&hdr.color, Some(&hdr.alpha)),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let col_b = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: buf_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let alb_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: &pack_rgb4(&hdr.albedo, None),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let nrm_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: &pack_rgb4(&hdr.normal, None),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: buf_bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let layout = pipeline.get_bind_group_layout(0);
    let mut cmd = device.create_command_encoder(&Default::default());
    let mut p_bufs = Vec::with_capacity(iters as usize);
    let mut bgs = Vec::with_capacity(iters as usize);
    for it in 0..iters {
        let step = 1u32 << it;
        // Shrink color tolerance per octave as variance drops (exact Dammertz 2010 schedule).
        let sig_c = (cfg.sigma_color / (1u32 << it) as f32).max(1e-3);
        let mut params = Vec::with_capacity(32);
        for u in [hdr.width, hdr.height, step, 0] {
            params.extend_from_slice(&u.to_le_bytes());
        }
        for f in [sig_c, cfg.sigma_normal, cfg.sigma_albedo, 0.0] {
            params.extend_from_slice(&f.to_le_bytes());
        }
        p_bufs.push(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &params,
            usage: wgpu::BufferUsages::UNIFORM,
        }));
    }
    for (it, p_buf) in p_bufs.iter().enumerate() {
        let (src, dst) = if it % 2 == 0 { (&col_a, &col_b) } else { (&col_b, &col_a) };
        bgs.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: p_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: src.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: alb_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: nrm_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: dst.as_entire_binding() },
            ],
        }));
    }
    {
        let mut pass = cmd.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        for bg in &bgs {
            pass.set_bind_group(0, bg, &[]);
            pass.dispatch_workgroups(hdr.width.div_ceil(8), hdr.height.div_ceil(8), 1);
        }
    }
    let final_buf = if iters % 2 == 1 { &col_b } else { &col_a };
    cmd.copy_buffer_to_buffer(final_buf, 0, &read_buf, 0, buf_bytes);
    queue.submit([cmd.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    read_buf.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let raw = read_buf.slice(..).get_mapped_range().to_vec();
    read_buf.unmap();
    let mut color = Vec::with_capacity(len);
    for b in raw.chunks_exact(16) {
        color.push([
            f32::from_le_bytes(b[0..4].try_into().unwrap()),
            f32::from_le_bytes(b[4..8].try_into().unwrap()),
            f32::from_le_bytes(b[8..12].try_into().unwrap()),
        ]);
    }
    Ok(GpuPathTraceHdrOutput {
        width: hdr.width,
        height: hdr.height,
        color,
        alpha: hdr.alpha.clone(),
        albedo: hdr.albedo.clone(),
        normal: hdr.normal.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atrous_reduces_hdr_noise_and_preserves_edges() {
        let w = 16usize;
        let h = 16usize;
        let mut color = Vec::with_capacity(w * h);
        let mut alpha = Vec::with_capacity(w * h);
        let mut albedo = Vec::with_capacity(w * h);
        let mut normal = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let left = x < w / 2;
                let base = if left { 2.0_f32 } else { 0.2_f32 };
                let jitter = if (x + y) % 2 == 0 { 0.25 } else { -0.25 };
                color.push([base + jitter, base + jitter * 0.5, base - jitter]);
                alpha.push(0.75);
                albedo.push(if left { [0.9, 0.9, 0.9] } else { [0.1, 0.1, 0.1] });
                normal.push(if left { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] });
            }
        }
        let hdr = GpuPathTraceHdrOutput { width: w as u32, height: h as u32, color: color.clone(), alpha, albedo, normal };
        let cfg = AtrousConfig { iterations: 4, sigma_color: 1.0, sigma_normal: 0.25, sigma_albedo: 0.15 };
        let out = denoise_hdr_atrous_gpu(&hdr, &cfg).unwrap();
        let var_in: f32 = (0..h).flat_map(|y| (1..6).map(move |x| y * w + x)).map(|i| (color[i][0] - 2.0).powi(2)).sum();
        let var_out: f32 = (0..h).flat_map(|y| (1..6).map(move |x| y * w + x)).map(|i| (out.color[i][0] - 2.0).powi(2)).sum();
        assert!(var_out < var_in * 0.15, "expected >85% variance drop: in={var_in} out={var_out}");
        // HDR energy > 1.0 and sharp edge across x=7 / x=8 preserved cleanly.
        assert!((out.color[8 * w + 7][0] - 2.0).abs() < 0.2, "left edge bled: {}", out.color[8 * w + 7][0]);
        assert!((out.color[8 * w + 8][0] - 0.2).abs() < 0.2, "right edge bled: {}", out.color[8 * w + 8][0]);
        assert!((out.alpha[0] - 0.75).abs() < 1e-6);
    }
}

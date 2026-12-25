//! Cycles-style 2D Equirectangular HDRI Environment Importance Sampling CDF builder & Vulkan GPU
//! importance-sampled environment irradiance check (`#![forbid(unsafe_code)]`).

use super::vulkan_device;
use wgpu::util::DeviceExt;

/// Precomputed 2D sine-weighted luminance marginal/conditional CDF for an equirectangular HDRI map.
#[derive(Debug, Clone)]
pub struct EnvIblCdf {
    pub width: u32,
    pub height: u32,
    /// Linear RGB texels (`width * height`).
    pub rgb: Vec<[f32; 3]>,
    /// Marginal CDF over rows `[0..height]`, ending at `1.0`.
    pub marginal_cdf: Vec<f32>,
    /// Conditional CDF per row (`height * width`), each row ending at `1.0`.
    pub cond_cdf: Vec<f32>,
    /// Solid-angle PDF per texel (`width * height`).
    pub pdf: Vec<f32>,
    /// Total sine-weighted luminance integral `(sum L * sin(theta) * dOmega)`.
    pub total_weight: f32,
}

impl EnvIblCdf {
    pub fn build(width: u32, height: u32, rgb: &[[f32; 3]]) -> Result<Self, String> {
        let n = (width as usize)
            .checked_mul(height as usize)
            .ok_or("EnvIblCdf dimensions overflow")?;
        if width == 0 || height == 0 || rgb.len() != n {
            return Err("Invalid EnvIblCdf image dimensions".into());
        }
        let d_phi = std::f32::consts::TAU / width as f32;
        let d_theta = std::f32::consts::PI / height as f32;
        let mut row_weights = vec![0.0f32; height as usize];
        let mut cond_cdf = vec![0.0f32; n];
        let mut raw_w = vec![0.0f32; n];
        let mut total = 0.0f32;
        for y in 0..height as usize {
            let theta = (y as f32 + 0.5) * d_theta;
            let sin_t = theta.sin().max(1e-6);
            let mut rsum = 0.0f32;
            for x in 0..width as usize {
                let c = rgb[y * width as usize + x];
                let lum = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).max(0.0);
                let w = lum * sin_t * d_phi * d_theta;
                raw_w[y * width as usize + x] = w;
                rsum += w;
            }
            row_weights[y] = rsum;
            total += rsum;
            let mut acc = 0.0f32;
            for x in 0..width as usize {
                let idx = y * width as usize + x;
                if rsum > 0.0 {
                    acc = if x + 1 == width as usize { 1.0 } else { (acc + raw_w[idx] / rsum).min(1.0) };
                } else {
                    acc = (x + 1) as f32 / width as f32;
                }
                cond_cdf[idx] = acc;
            }
        }
        let mut marginal_cdf = vec![0.0f32; height as usize];
        let mut macc = 0.0f32;
        for y in 0..height as usize {
            if total > 0.0 {
                macc = if y + 1 == height as usize { 1.0 } else { (macc + row_weights[y] / total).min(1.0) };
            } else {
                macc = (y + 1) as f32 / height as f32;
            }
            marginal_cdf[y] = macc;
        }
        let mut pdf = vec![0.0f32; n];
        for y in 0..height as usize {
            let theta = (y as f32 + 0.5) * d_theta;
            let d_omega = theta.sin().max(1e-6) * d_phi * d_theta;
            for x in 0..width as usize {
                let idx = y * width as usize + x;
                pdf[idx] = if total > 0.0 {
                    (raw_w[idx] / total) / d_omega
                } else {
                    1.0 / (4.0 * std::f32::consts::PI)
                };
            }
        }
        Ok(Self { width, height, rgb: rgb.to_vec(), marginal_cdf, cond_cdf, pdf, total_weight: total })
    }
}

const ENV_IS_WGSL: &str = r#"
struct Params {
    width: u32,
    height: u32,
    samples: u32,
    seed: u32,
    normal: vec4f,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> env_rgb: array<vec4f>;
@group(0) @binding(2) var<storage, read> marginal_cdf: array<f32>;
@group(0) @binding(3) var<storage, read> cond_cdf: array<f32>;
@group(0) @binding(4) var<storage, read> env_pdf: array<f32>;
@group(0) @binding(5) var<storage, read_write> out_irr: array<vec4f>;

fn pcg(state: ptr<function, u32>) -> f32 {
    let old = *state;
    *state = old * 747796405u + 2891336453u;
    let x = ((old >> ((old >> 28u) + 4u)) ^ old) * 277803737u;
    let r = (x >> 22u) ^ x;
    return f32(r) / 4294967296.0;
}

@compute @workgroup_size(1)
fn main() {
    var rng = params.seed ^ 0x9e3779b9u;
    let w = params.width;
    let h = params.height;
    let nrm = normalize(params.normal.xyz);
    let spp = max(params.samples, 1u);
    var acc = vec3f(0.0);
    for (var s = 0u; s < spp; s = s + 1u) {
        let u_row = pcg(&rng);
        var lo = 0u;
        var hi = h - 1u;
        while (lo < hi) {
            let mid = (lo + hi) >> 1u;
            if (marginal_cdf[mid] < u_row) { lo = mid + 1u; } else { hi = mid; }
        }
        let y = lo;
        let u_col = pcg(&rng);
        let row_base = y * w;
        lo = 0u;
        hi = w - 1u;
        while (lo < hi) {
            let mid = (lo + hi) >> 1u;
            if (cond_cdf[row_base + mid] < u_col) { lo = mid + 1u; } else { hi = mid; }
        }
        let x = lo;
        let idx = row_base + x;
        let pdf = max(env_pdf[idx], 1e-8);
        let theta = (f32(y) + 0.5) * (3.14159265 / f32(h));
        let phi = (f32(x) + 0.5) * (6.28318531 / f32(w));
        let dir = vec3f(sin(theta) * cos(phi), sin(theta) * sin(phi), cos(theta));
        let ndl = max(dot(nrm, dir), 0.0);
        if (ndl > 0.0) {
            acc = acc + env_rgb[idx].xyz * (ndl / pdf);
        }
    }
    out_irr[0] = vec4f(acc / f32(spp), 1.0);
}
"#;

/// Estimate hemisphere irradiance `int L(w) max(n.w, 0) dOmega` on Vulkan GPU using 2D HDRI CDF importance sampling.
pub fn integrate_env_irradiance_gpu(env: &EnvIblCdf, normal: [f32; 3], samples: u32, seed: u32) -> Result<[f32; 3], String> {
    let (device, queue, _) = vulkan_device()?;
    static PIPE: std::sync::OnceLock<wgpu::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, &device, "HDRI IS", ENV_IS_WGSL);
    let mut params = Vec::with_capacity(32);
    for u in [env.width, env.height, samples.max(1), seed] {
        params.extend_from_slice(&u.to_le_bytes());
    }
    for f in [normal[0], normal[1], normal[2], 0.0] {
        params.extend_from_slice(&f.to_le_bytes());
    }
    let mut rgb_b = Vec::with_capacity(env.rgb.len() * 16);
    for c in &env.rgb {
        for v in [c[0], c[1], c[2], 1.0] {
            rgb_b.extend_from_slice(&v.to_le_bytes());
        }
    }
    let fvec = |s: &[f32]| -> Vec<u8> {
        let mut b = Vec::with_capacity(s.len() * 4);
        for &v in s { b.extend_from_slice(&v.to_le_bytes()); }
        b
    };
    let p_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM });
    let r_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &rgb_b, usage: wgpu::BufferUsages::STORAGE });
    let m_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &fvec(&env.marginal_cdf), usage: wgpu::BufferUsages::STORAGE });
    let c_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &fvec(&env.cond_cdf), usage: wgpu::BufferUsages::STORAGE });
    let pdf_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &fvec(&env.pdf), usage: wgpu::BufferUsages::STORAGE });
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: p_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: r_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: m_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: c_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: pdf_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: out_buf.as_entire_binding() },
        ],
    });
    let mut cmd = device.create_command_encoder(&Default::default());
    {
        let mut pass = cmd.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    cmd.copy_buffer_to_buffer(&out_buf, 0, &read_buf, 0, 16);
    queue.submit([cmd.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    read_buf.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let raw = read_buf.slice(..).get_mapped_range().to_vec();
    read_buf.unmap();
    Ok([
        f32::from_le_bytes(raw[0..4].try_into().unwrap()),
        f32::from_le_bytes(raw[4..8].try_into().unwrap()),
        f32::from_le_bytes(raw[8..12].try_into().unwrap()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdri_cdf_matches_exact_irradiance_on_vulkan() {
        let w = 16u32;
        let h = 8u32;
        let mut rgb = vec![[0.05_f32, 0.08, 0.12]; (w * h) as usize];
        // Bright sun hotspot in upper hemisphere (row 1, col 3).
        rgb[1 * w as usize + 3] = [80.0, 60.0, 30.0];
        let cdf = EnvIblCdf::build(w, h, &rgb).unwrap();
        let d_phi = std::f32::consts::TAU / w as f32;
        let d_theta = std::f32::consts::PI / h as f32;
        let mut pdf_sum = 0.0f32;
        let mut ref_irr = [0.0f32; 3];
        for y in 0..h as usize {
            let theta = (y as f32 + 0.5) * d_theta;
            let d_omega = theta.sin() * d_phi * d_theta;
            for x in 0..w as usize {
                let idx = y * w as usize + x;
                pdf_sum += cdf.pdf[idx] * d_omega;
                let ndl = theta.cos().max(0.0);
                for k in 0..3 {
                    ref_irr[k] += rgb[idx][k] * ndl * d_omega;
                }
            }
        }
        assert!((pdf_sum - 1.0).abs() < 1e-4, "PDF integral must equal 1.0, got {pdf_sum}");
        let est = integrate_env_irradiance_gpu(&cdf, [0.0, 0.0, 1.0], 4096, 75).unwrap();
        for k in 0..3 {
            let rel = (est[k] - ref_irr[k]).abs() / ref_irr[k].max(1e-5);
            assert!(rel < 0.02, "channel {k}: est={} ref={} rel={rel}", est[k], ref_irr[k]);
        }
    }
}

//! EEVEE Next-style real-time Screen-Space Diffuse Global Illumination (SSGI)
//! and L1 Spherical Harmonics irradiance probe cache running on Vulkan GPU (WGSL compute).

use super::vulkan_device;
use wgpu::util::DeviceExt;

const SSGI_WGSL: &str = r#"
struct Params {
    width: u32,
    height: u32,
    ray_count: u32,
    steps: u32,
    radius_px: f32,
    thickness: f32,
    intensity: f32,
    _pad: f32,
    sh_dc: vec4f,
    sh_x: vec4f,
    sh_y: vec4f,
    sh_z: vec4f,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> color_in: array<vec4f>;
@group(0) @binding(2) var<storage, read> normal_in: array<vec4f>;
@group(0) @binding(3) var<storage, read> albedo_in: array<vec4f>;
@group(0) @binding(4) var<storage, read_write> out_buf: array<vec4f>;

fn eval_sh(n: vec3f) -> vec3f {
    let raw = params.sh_dc.xyz + params.sh_x.xyz * n.x + params.sh_y.xyz * n.y + params.sh_z.xyz * n.z;
    return max(raw, vec3f(0.0));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    if gid.x >= params.width || gid.y >= params.height {
        return;
    }
    let w = i32(params.width);
    let h = i32(params.height);
    let idx = gid.y * params.width + gid.x;
    let direct = color_in[idx].xyz;
    let nd = normal_in[idx];
    let n = normalize(nd.xyz);
    let depth = nd.w;
    let alb = albedo_in[idx].xyz;
    if depth <= 0.0 || length(nd.xyz) < 0.1 {
        out_buf[idx] = vec4f(direct, 1.0);
        return;
    }

    var indirect = vec3f(0.0);
    let rc = max(params.ray_count, 1u);
    let st = max(params.steps, 1u);
    for (var r = 0u; r < rc; r = r + 1u) {
        let ang = (f32(r) + 0.5) * (6.2831853 / f32(rc));
        let dir2 = vec2f(cos(ang), sin(ang));
        var hit = false;
        for (var s = 1u; s <= st; s = s + 1u) {
            let frac = f32(s) / f32(st);
            let px = i32(round(f32(gid.x) + dir2.x * params.radius_px * frac));
            let py = i32(round(f32(gid.y) + dir2.y * params.radius_px * frac));
            if px < 0 || py < 0 || px >= w || py >= h {
                break;
            }
            let sidx = u32(py * w + px);
            let snd = normal_in[sidx];
            if snd.w <= 0.0 {
                continue;
            }
            let dz = depth - snd.w;
            if dz > 0.001 && dz < params.thickness {
                let rad = color_in[sidx].xyz;
                let w_dir = max(0.0, dot(n, normalize(vec3f(dir2, 0.35))));
                let w_falloff = 1.0 - 0.5 * frac;
                indirect += rad * w_dir * w_falloff;
                hit = true;
                break;
            }
        }
        if !hit {
            indirect += eval_sh(n);
        }
    }
    indirect = (indirect / f32(rc)) * params.intensity;
    out_buf[idx] = vec4f(direct + alb * indirect, 1.0);
}
"#;

/// Compact L1 spherical harmonics irradiance probe (4 RGB bands).
#[derive(Debug, Clone, Copy, Default)]
pub struct ShIrradianceProbe {
    pub dc: [f32; 3],
    pub x: [f32; 3],
    pub y: [f32; 3],
    pub z: [f32; 3],
}

impl ShIrradianceProbe {
    /// Bake an L1 SH probe by cosine-projecting weighted directional radiance samples.
    pub fn bake_from_samples(samples: &[([f32; 3], [f32; 3])]) -> Self {
        if samples.is_empty() {
            return Self::default();
        }
        let inv = 1.0 / samples.len() as f32;
        let mut p = Self::default();
        for &(dir, rgb) in samples {
            let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1e-6);
            let d = [dir[0] / len, dir[1] / len, dir[2] / len];
            for k in 0..3 {
                p.dc[k] += rgb[k] * inv;
                p.x[k] += rgb[k] * d[0] * inv * 0.5;
                p.y[k] += rgb[k] * d[1] * inv * 0.5;
                p.z[k] += rgb[k] * d[2] * inv * 0.5;
            }
        }
        p
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SsgiConfig {
    pub width: u32,
    pub height: u32,
    pub ray_count: u32,
    pub steps: u32,
    pub radius_px: f32,
    pub thickness: f32,
    pub intensity: f32,
    pub probe: ShIrradianceProbe,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SsgiUniform {
    width: u32,
    height: u32,
    ray_count: u32,
    steps: u32,
    radius_px: f32,
    thickness: f32,
    intensity: f32,
    pad: f32,
    sh_dc: [f32; 4],
    sh_x: [f32; 4],
    sh_y: [f32; 4],
    sh_z: [f32; 4],
}

fn f32_slice_bytes(data: &[[f32; 4]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() * 16);
    for v in data {
        for c in v {
            out.extend_from_slice(&c.to_le_bytes());
        }
    }
    out
}

fn uniform_bytes(u: &SsgiUniform) -> [u8; 96] {
    let mut b = [0u8; 96];
    b[0..4].copy_from_slice(&u.width.to_le_bytes());
    b[4..8].copy_from_slice(&u.height.to_le_bytes());
    b[8..12].copy_from_slice(&u.ray_count.to_le_bytes());
    b[12..16].copy_from_slice(&u.steps.to_le_bytes());
    b[16..20].copy_from_slice(&u.radius_px.to_le_bytes());
    b[20..24].copy_from_slice(&u.thickness.to_le_bytes());
    b[24..28].copy_from_slice(&u.intensity.to_le_bytes());
    b[28..32].copy_from_slice(&u.pad.to_le_bytes());
    for (slot, arr) in [(32, u.sh_dc), (48, u.sh_x), (64, u.sh_y), (80, u.sh_z)] {
        for k in 0..4 {
            b[slot + k * 4..slot + k * 4 + 4].copy_from_slice(&arr[k].to_le_bytes());
        }
    }
    b
}

pub(crate) fn encode_ssgi_pass(
    device: &wgpu::Device,
    enc: &mut wgpu::CommandEncoder,
    cfg: &SsgiConfig,
    c_buf: &wgpu::Buffer,
    n_buf: &wgpu::Buffer,
    a_buf: &wgpu::Buffer,
    out_buf: &wgpu::Buffer,
) {
    let u = SsgiUniform {
        width: cfg.width, height: cfg.height, ray_count: cfg.ray_count, steps: cfg.steps,
        radius_px: cfg.radius_px, thickness: cfg.thickness, intensity: cfg.intensity, pad: 0.0,
        sh_dc: [cfg.probe.dc[0], cfg.probe.dc[1], cfg.probe.dc[2], 0.0],
        sh_x: [cfg.probe.x[0], cfg.probe.x[1], cfg.probe.x[2], 0.0],
        sh_y: [cfg.probe.y[0], cfg.probe.y[1], cfg.probe.y[2], 0.0],
        sh_z: [cfg.probe.z[0], cfg.probe.z[1], cfg.probe.z[2], 0.0],
    };
    let u_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ssgi_u"), contents: &uniform_bytes(&u), usage: wgpu::BufferUsages::UNIFORM,
    });
    static PIPE: std::sync::OnceLock<wgpu::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, device, "ssgi_pipe", SSGI_WGSL);
    let bgl = pipeline.get_bind_group_layout(0);
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ssgi_bg"), layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: u_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: c_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: n_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: a_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: out_buf.as_entire_binding() },
        ],
    });
    let mut pass = enc.begin_compute_pass(&Default::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bg, &[]);
    pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
}

/// Run real-time SSGI + L1 SH irradiance probe fallback on Vulkan GPU.
pub fn run_gpu_ssgi(
    cfg: &SsgiConfig,
    direct_rgb: &[[f32; 3]],
    normal_depth: &[[f32; 4]],
    albedo: &[[f32; 3]],
) -> Result<Vec<[f32; 3]>, String> {
    let n = (cfg.width as usize).checked_mul(cfg.height as usize).ok_or("SSGI dimensions overflow")?;
    if n == 0 || direct_rgb.len() != n || normal_depth.len() != n || albedo.len() != n {
        return Err("Mismatched SSGI input buffer dimensions".into());
    }
    let (device, queue, _) = vulkan_device()?;
    let col4: Vec<[f32; 4]> = direct_rgb.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect();
    let alb4: Vec<[f32; 4]> = albedo.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect();
    let c_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ssgi_c"), contents: &f32_slice_bytes(&col4), usage: wgpu::BufferUsages::STORAGE,
    });
    let n_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ssgi_n"), contents: &f32_slice_bytes(normal_depth), usage: wgpu::BufferUsages::STORAGE,
    });
    let a_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ssgi_a"), contents: &f32_slice_bytes(&alb4), usage: wgpu::BufferUsages::STORAGE,
    });
    let byte_len = (n * 16) as u64;
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ssgi_out"), size: byte_len, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ssgi_read"), size: byte_len, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    encode_ssgi_pass(&device, &mut enc, cfg, &c_buf, &n_buf, &a_buf, &out_buf);
    enc.copy_buffer_to_buffer(&out_buf, 0, &read_buf, 0, byte_len);
    queue.submit(Some(enc.finish()));
    let slice = read_buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let raw = slice.get_mapped_range();
    let mut out = Vec::with_capacity(n);
    for chunk in raw.chunks_exact(16) {
        out.push([
            f32::from_le_bytes(chunk[0..4].try_into().unwrap()),
            f32::from_le_bytes(chunk[4..8].try_into().unwrap()),
            f32::from_le_bytes(chunk[8..12].try_into().unwrap()),
        ]);
    }
    drop(raw);
    read_buf.unmap();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_ssgi_red_bleed_and_sh_probe_on_vulkan() {
        let (w, h) = (16u32, 16u32);
        let n = (w * h) as usize;
        let mut col = vec![[0.0f32; 3]; n];
        let mut nd = vec![[0.0, 0.0, 1.0, 5.0]; n];
        let alb = vec![[0.8f32; 3]; n];
        // Closer bright red emissive wall on the left column (depth=4.0 vs floor depth=5.0)
        for y in 0..h {
            for x in 0..3 {
                let i = (y * w + x) as usize;
                col[i] = [4.0, 0.0, 0.0];
                nd[i] = [1.0, 0.0, 0.0, 4.0];
            }
        }
        let probe = ShIrradianceProbe::bake_from_samples(&[([0.0, 0.0, 1.0], [0.1, 0.1, 0.15])]);
        let cfg = SsgiConfig {
            width: w, height: h, ray_count: 16, steps: 6, radius_px: 6.0, thickness: 2.0, intensity: 1.0, probe,
        };
        let out = run_gpu_ssgi(&cfg, &col, &nd, &alb).unwrap();
        let near = out[(8 * w + 4) as usize];
        let far = out[(8 * w + 14) as usize];
        assert!(near[0] > near[2] + 0.1, "near floor must receive red SSGI bleed: near={near:?}");
        assert!(near[0] > far[0] + 0.1, "near floor must exceed far SH-only floor: near={near:?} far={far:?}");
        assert!(run_gpu_ssgi(&cfg, &col[..4], &nd, &alb).is_err());
    }
}

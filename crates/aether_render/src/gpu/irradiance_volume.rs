//! EEVEE Next-style 3D multi-probe L1 SH Irradiance Volume with trilinear interpolation
//! and depth-aware temporal accumulation running on Vulkan GPU (WGSL compute).

use super::ssgi::ShIrradianceProbe;
use super::vulkan_device;
use wgpu::util::DeviceExt;

const IRRADIANCE_VOL_WGSL: &str = r#"
struct Params {
    width: u32,
    height: u32,
    nx: u32,
    ny: u32,
    nz: u32,
    _pad0: u32,
    alpha: f32,
    depth_reject: f32,
    bmin: vec4f,
    bmax: vec4f,
};

@group(0) @binding(0) var<uniform> params: Params;
// Each probe stores 4 vec4f: dc, x, y, z.
@group(0) @binding(1) var<storage, read> probes: array<vec4f>;
@group(0) @binding(2) var<storage, read> pos_depth: array<vec4f>;
@group(0) @binding(3) var<storage, read> normal_in: array<vec4f>;
@group(0) @binding(4) var<storage, read> history_rgb_depth: array<vec4f>;
@group(0) @binding(5) var<storage, read_write> out_rgb_depth: array<vec4f>;

fn probe_idx(x: u32, y: u32, z: u32) -> u32 {
    return ((z * params.ny + y) * params.nx + x) * 4u;
}

fn eval_probe(base: u32, n: vec3f) -> vec3f {
    let dc = probes[base].xyz;
    let sx = probes[base + 1u].xyz;
    let sy = probes[base + 2u].xyz;
    let sz = probes[base + 3u].xyz;
    return max(dc + sx * n.x + sy * n.y + sz * n.z, vec3f(0.0));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    if gid.x >= params.width || gid.y >= params.height {
        return;
    }
    let idx = gid.y * params.width + gid.x;
    let pd = pos_depth[idx];
    let depth = pd.w;
    if depth <= 0.0 {
        out_rgb_depth[idx] = vec4f(0.0, 0.0, 0.0, 0.0);
        return;
    }
    let n = normalize(normal_in[idx].xyz);
    let span = max(params.bmax.xyz - params.bmin.xyz, vec3f(1e-5));
    let uvw = clamp((pd.xyz - params.bmin.xyz) / span, vec3f(0.0), vec3f(1.0));
    let gx = uvw.x * f32(max(params.nx, 1u) - 1u);
    let gy = uvw.y * f32(max(params.ny, 1u) - 1u);
    let gz = uvw.z * f32(max(params.nz, 1u) - 1u);

    let x0 = u32(floor(gx));
    let y0 = u32(floor(gy));
    let z0 = u32(floor(gz));
    let x1 = min(x0 + 1u, params.nx - 1u);
    let y1 = min(y0 + 1u, params.ny - 1u);
    let z1 = min(z0 + 1u, params.nz - 1u);
    let tx = gx - f32(x0);
    let ty = gy - f32(y0);
    let tz = gz - f32(z0);

    let c000 = eval_probe(probe_idx(x0, y0, z0), n);
    let c100 = eval_probe(probe_idx(x1, y0, z0), n);
    let c010 = eval_probe(probe_idx(x0, y1, z0), n);
    let c110 = eval_probe(probe_idx(x1, y1, z0), n);
    let c001 = eval_probe(probe_idx(x0, y0, z1), n);
    let c101 = eval_probe(probe_idx(x1, y0, z1), n);
    let c011 = eval_probe(probe_idx(x0, y1, z1), n);
    let c111 = eval_probe(probe_idx(x1, y1, z1), n);

    let c00 = mix(c000, c100, tx);
    let c10 = mix(c010, c110, tx);
    let c01 = mix(c001, c101, tx);
    let c11 = mix(c011, c111, tx);
    let c0 = mix(c00, c10, ty);
    let c1 = mix(c01, c11, ty);
    let curr = mix(c0, c1, tz);

    let prev = history_rgb_depth[idx];
    let valid_hist = prev.w > 0.0 && abs(depth - prev.w) <= params.depth_reject;
    let blended = select(curr, mix(prev.xyz, curr, clamp(params.alpha, 0.0, 1.0)), valid_hist);
    out_rgb_depth[idx] = vec4f(blended, depth);
}
"#;

/// 3D grid of L1 SH irradiance probes.
#[derive(Debug, Clone)]
pub struct IrradianceVolume {
    pub dims: [u32; 3],
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub probes: Vec<ShIrradianceProbe>,
}

impl IrradianceVolume {
    pub fn new(dims: [u32; 3], bounds_min: [f32; 3], bounds_max: [f32; 3], probes: Vec<ShIrradianceProbe>) -> Result<Self, String> {
        let expected = (dims[0] as usize)
            .checked_mul(dims[1] as usize)
            .and_then(|v| v.checked_mul(dims[2] as usize))
            .ok_or("IrradianceVolume dims overflow")?;
        if expected == 0 || dims.contains(&0) || probes.len() != expected {
            return Err("IrradianceVolume probe count must equal nx*ny*nz > 0".into());
        }
        Ok(Self { dims, bounds_min, bounds_max, probes })
    }

    fn pack_probes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.probes.len() * 64);
        for p in &self.probes {
            for band in [p.dc, p.x, p.y, p.z] {
                for c in [band[0], band[1], band[2], 0.0] {
                    out.extend_from_slice(&c.to_le_bytes());
                }
            }
        }
        out
    }

    /// Bake a 3D grid of L1 SH irradiance probes by casting Fibonacci-sphere rays against scene
    /// triangles (`(v0, v1, v2, emission_or_lit_rgb)`), falling back to `sky_rgb` on misses.
    pub fn bake_from_scene_tris(
        dims: [u32; 3],
        bounds_min: [f32; 3],
        bounds_max: [f32; 3],
        tris: &[([f64; 3], [f64; 3], [f64; 3], [f32; 3])],
        sky_rgb: [f32; 3],
        rays_per_probe: usize,
    ) -> Result<Self, String> {
        let nx = dims[0] as usize;
        let ny = dims[1] as usize;
        let nz = dims[2] as usize;
        if nx == 0 || ny == 0 || nz == 0 {
            return Err("IrradianceVolume dims must be > 0".into());
        }
        let nr = rays_per_probe.max(8);
        let golden = std::f64::consts::PI * (3.0 - 5.0_f64.sqrt());
        let dirs: Vec<[f64; 3]> = (0..nr)
            .map(|i| {
                let y = 1.0 - (i as f64 / (nr - 1).max(1) as f64) * 2.0;
                let r = (1.0 - y * y).max(0.0).sqrt();
                let th = golden * i as f64;
                [th.cos() * r, th.sin() * r, y]
            })
            .collect();
        let lerp = |a: f32, b: f32, i: usize, n: usize| -> f64 {
            if n <= 1 { (a as f64 + b as f64) * 0.5 } else { a as f64 + (b as f64 - a as f64) * (i as f64 / (n - 1) as f64) }
        };
        let mut probes = Vec::with_capacity(nx * ny * nz);
        for iz in 0..nz {
            let pz = lerp(bounds_min[2], bounds_max[2], iz, nz);
            for iy in 0..ny {
                let py = lerp(bounds_min[1], bounds_max[1], iy, ny);
                for ix in 0..nx {
                    let px = lerp(bounds_min[0], bounds_max[0], ix, nx);
                    let mut samples = Vec::with_capacity(nr);
                    for &d in &dirs {
                        let ray = aether_math::Ray {
                            origin: aether_math::Vec3::new(px, py, pz),
                            direction: aether_math::Vec3::new(d[0], d[1], d[2]),
                        };
                        let mut best_t = f64::INFINITY;
                        let mut best_col = sky_rgb;
                        for &(v0, v1, v2, col) in tris {
                            if let Some((t, _, _)) = aether_math::ray_triangle_intersect(
                                ray,
                                aether_math::Vec3::from_array(v0),
                                aether_math::Vec3::from_array(v1),
                                aether_math::Vec3::from_array(v2),
                            ) {
                                if t > 1e-4 && t < best_t {
                                    best_t = t;
                                    best_col = col;
                                }
                            }
                        }
                        samples.push(([d[0] as f32, d[1] as f32, d[2] as f32], best_col));
                    }
                    probes.push(ShIrradianceProbe::bake_from_samples(&samples));
                }
            }
        }
        Self::new(dims, bounds_min, bounds_max, probes)
    }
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn encode_irradiance_pass(
    device: &wgpu::Device,
    enc: &mut wgpu::CommandEncoder,
    volume: &IrradianceVolume,
    width: u32,
    height: u32,
    alpha: f32,
    depth_reject: f32,
    pd_buf: &wgpu::Buffer,
    n_buf: &wgpu::Buffer,
    h_buf: &wgpu::Buffer,
    out_buf: &wgpu::Buffer,
) {
    let mut ub = [0u8; 64];
    for (slot, val) in [(0, width), (4, height), (8, volume.dims[0]), (12, volume.dims[1]), (16, volume.dims[2]), (20, 0)] {
        ub[slot..slot + 4].copy_from_slice(&val.to_le_bytes());
    }
    ub[24..28].copy_from_slice(&alpha.to_le_bytes());
    ub[28..32].copy_from_slice(&depth_reject.to_le_bytes());
    for k in 0..3 {
        ub[32 + k * 4..36 + k * 4].copy_from_slice(&volume.bounds_min[k].to_le_bytes());
        ub[48 + k * 4..52 + k * 4].copy_from_slice(&volume.bounds_max[k].to_le_bytes());
    }
    let u_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("irr_u"), contents: &ub, usage: wgpu::BufferUsages::UNIFORM,
    });
    let pr_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("irr_pr"), contents: &volume.pack_probes(), usage: wgpu::BufferUsages::STORAGE,
    });
    static PIPE: std::sync::OnceLock<wgpu::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, device, "irr_pipe", IRRADIANCE_VOL_WGSL);
    let bgl = pipeline.get_bind_group_layout(0);
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("irr_bg"), layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: u_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: pr_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: pd_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: n_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: h_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: out_buf.as_entire_binding() },
        ],
    });
    let mut pass = enc.begin_compute_pass(&Default::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bg, &[]);
    pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
}

/// Evaluate trilinear multi-probe irradiance with depth-aware temporal blending on Vulkan GPU.
/// Each entry of `history_rgb_depth` and output is `[r, g, b, depth]` (`depth <= 0` marks empty/reset).
pub fn run_gpu_irradiance_volume(
    volume: &IrradianceVolume,
    width: u32,
    height: u32,
    alpha: f32,
    depth_reject: f32,
    pos_depth: &[[f32; 4]],
    normals: &[[f32; 4]],
    history_rgb_depth: &[[f32; 4]],
) -> Result<Vec<[f32; 4]>, String> {
    let n = (width as usize).checked_mul(height as usize).ok_or("dimensions overflow")?;
    if n == 0 || pos_depth.len() != n || normals.len() != n || history_rgb_depth.len() != n {
        return Err("Mismatched irradiance volume buffer dimensions".into());
    }
    let (device, queue, _) = vulkan_device()?;
    let pd_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("irr_pd"), contents: &pack_vec4(pos_depth), usage: wgpu::BufferUsages::STORAGE,
    });
    let n_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("irr_n"), contents: &pack_vec4(normals), usage: wgpu::BufferUsages::STORAGE,
    });
    let h_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("irr_h"), contents: &pack_vec4(history_rgb_depth), usage: wgpu::BufferUsages::STORAGE,
    });
    let byte_len = (n * 16) as u64;
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("irr_out"), size: byte_len, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("irr_read"), size: byte_len, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    encode_irradiance_pass(&device, &mut enc, volume, width, height, alpha, depth_reject, &pd_buf, &n_buf, &h_buf, &out_buf);
    enc.copy_buffer_to_buffer(&out_buf, 0, &read_buf, 0, byte_len);
    queue.submit(Some(enc.finish()));
    let slice = read_buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let raw = slice.get_mapped_range();
    let mut out = Vec::with_capacity(n);
    for ch in raw.chunks_exact(16) {
        out.push([
            f32::from_le_bytes(ch[0..4].try_into().unwrap()),
            f32::from_le_bytes(ch[4..8].try_into().unwrap()),
            f32::from_le_bytes(ch[8..12].try_into().unwrap()),
            f32::from_le_bytes(ch[12..16].try_into().unwrap()),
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
    fn gpu_irradiance_volume_trilinear_and_temporal_reject() {
        let red = ShIrradianceProbe { dc: [1.0, 0.0, 0.0], ..Default::default() };
        let blue = ShIrradianceProbe { dc: [0.0, 0.0, 1.0], ..Default::default() };
        let vol = IrradianceVolume::new([2, 1, 1], [0.0, 0.0, 0.0], [2.0, 1.0, 1.0], vec![red, blue]).unwrap();
        let pd = vec![[1.0, 0.5, 0.5, 5.0], [1.0, 0.5, 0.5, 5.0], [1.0, 0.5, 0.5, 5.0]];
        let nrm = vec![[0.0, 0.0, 1.0, 0.0]; 3];
        // Pixel 0: no history; Pixel 1: matching depth green history (blends at alpha=0.5); Pixel 2: depth jump (rejects green!)
        let hist = vec![[0.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 5.01], [0.0, 1.0, 0.0, 9.0]];
        let out = run_gpu_irradiance_volume(&vol, 3, 1, 0.5, 0.1, &pd, &nrm, &hist).unwrap();
        assert!((out[0][0] - 0.5).abs() < 1e-4 && (out[0][2] - 0.5).abs() < 1e-4, "mid={:?}", out[0]);
        assert!((out[1][0] - 0.25).abs() < 1e-4 && (out[1][1] - 0.5).abs() < 1e-4, "blend={:?}", out[1]);
        assert!((out[2][0] - 0.5).abs() < 1e-4 && out[2][1].abs() < 1e-4, "reject={:?}", out[2]);
    }

    #[test]
    fn bake_from_scene_tris_captures_red_wall_and_feeds_vulkan() {
        // Large red emissive wall at x = -1.0 facing +X; probe 0 at x=-0.5 sees strong red, probe 1 at x=+2.0 sees mostly sky.
        let tris = vec![
            ([-1.0, -5.0, -5.0], [-1.0, 5.0, -5.0], [-1.0, 5.0, 5.0], [4.0, 0.0, 0.0]),
            ([-1.0, -5.0, -5.0], [-1.0, 5.0, 5.0], [-1.0, -5.0, 5.0], [4.0, 0.0, 0.0]),
        ];
        let vol = IrradianceVolume::bake_from_scene_tris([2, 1, 1], [-0.5, 0.0, 0.0], [2.5, 0.0, 0.0], &tris, [0.1, 0.1, 0.2], 64).unwrap();
        assert!(vol.probes[0].dc[0] > vol.probes[1].dc[0], "near probe must gather more red: {:?} vs {:?}", vol.probes[0].dc, vol.probes[1].dc);
        let out = run_gpu_irradiance_volume(&vol, 2, 1, 1.0, 0.1, &[[-0.5, 0.0, 0.0, 2.0], [2.5, 0.0, 0.0, 2.0]], &[[1.0, 0.0, 0.0, 0.0]; 2], &[[0.0; 4]; 2]).unwrap();
        assert!(out[0][0] > out[1][0]);
    }
}

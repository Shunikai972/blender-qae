//! EEVEE Next-style Screen-Space Reflections (SSR) running as a WGSL compute pass on Vulkan GPU.
//! Ray-marches reflected view/screen directions against the linear depth buffer, weights hits by
//! Fresnel (Schlick) and roughness fade, and falls back smoothly to the L1 SH environment probe.

use super::ssgi::ShIrradianceProbe;
use super::vulkan_device;
use wgpu::util::DeviceExt;

const SSR_WGSL: &str = r#"
struct Params {
    width: u32,
    height: u32,
    max_steps: u32,
    _pad: u32,
    step_px: f32,
    thickness: f32,
    strength: f32,
    _pad2: f32,
    sh_dc: vec4f,
    sh_x: vec4f,
    sh_y: vec4f,
    sh_z: vec4f,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> color_in: array<vec4f>;
// xyz = view-space normal, w = linear depth (<= 0 means background).
@group(0) @binding(2) var<storage, read> normal_depth: array<vec4f>;
// x = roughness [0..1], y = metallic [0..1], z/w unused.
@group(0) @binding(3) var<storage, read> rough_metal: array<vec4f>;
@group(0) @binding(4) var<storage, read_write> out_buf: array<vec4f>;

fn eval_sh(n: vec3f) -> vec3f {
    return max(params.sh_dc.xyz + params.sh_x.xyz * n.x + params.sh_y.xyz * n.y + params.sh_z.xyz * n.z, vec3f(0.0));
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
    let nd = normal_depth[idx];
    let depth = nd.w;
    if depth <= 0.0 || length(nd.xyz) < 0.1 {
        out_buf[idx] = vec4f(base, 1.0);
        return;
    }
    let rm = rough_metal[idx];
    let rough = clamp(rm.x, 0.0, 1.0);
    let metal = clamp(rm.y, 0.0, 1.0);
    let n = normalize(nd.xyz);
    let v = vec3f(0.0, 0.0, 1.0);
    let r = reflect(-v, n);
    let ndv = max(dot(n, v), 0.0);
    let f0 = mix(0.04, 0.9, metal);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - ndv, 5.0);
    let gloss = 1.0 - rough * rough;
    let weight = clamp(fresnel * gloss * params.strength, 0.0, 1.0);
    if weight <= 1e-4 {
        out_buf[idx] = vec4f(base, 1.0);
        return;
    }

    let dir_len = length(r.xy);
    var refl_rgb = eval_sh(r);
    if dir_len > 1e-3 {
        let dir2 = r.xy / dir_len;
        let steps = max(params.max_steps, 1u);
        for (var s = 1u; s <= steps; s = s + 1u) {
            let t = f32(s) * params.step_px;
            let px = i32(round(f32(gid.x) + dir2.x * t));
            let py = i32(round(f32(gid.y) + dir2.y * t));
            if px < 0 || py < 0 || px >= w || py >= h {
                break;
            }
            let sidx = u32(py * w + px);
            let snd = normal_depth[sidx];
            if snd.w <= 0.0 {
                continue;
            }
            // Ray moves deeper when r.z < 0, closer when r.z > 0. Require strict penetration (> 0.02)
            // so rays grazing a flat surface do not self-intersect their neighboring pixel.
            let ray_d = depth - r.z * (t * 0.05);
            let diff = ray_d - snd.w;
            if diff > 0.02 && diff <= params.thickness {
                let edge_fade = 1.0 - f32(s) / f32(steps + 1u);
                refl_rgb = mix(eval_sh(r), color_in[sidx].xyz, 0.5 + 0.5 * edge_fade);
                break;
            }
        }
    }
    out_buf[idx] = vec4f(mix(base, refl_rgb, weight), 1.0);
}
"#;

#[derive(Debug, Clone, Copy)]
pub struct SsrConfig {
    pub width: u32,
    pub height: u32,
    pub max_steps: u32,
    pub step_px: f32,
    pub thickness: f32,
    pub strength: f32,
    pub probe: ShIrradianceProbe,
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

pub(crate) fn encode_ssr_pass(
    device: &wgpu::Device,
    enc: &mut wgpu::CommandEncoder,
    cfg: &SsrConfig,
    c_buf: &wgpu::Buffer,
    n_buf: &wgpu::Buffer,
    rm_buf: &wgpu::Buffer,
    out_buf: &wgpu::Buffer,
) {
    let mut ub = [0u8; 96];
    ub[0..4].copy_from_slice(&cfg.width.to_le_bytes());
    ub[4..8].copy_from_slice(&cfg.height.to_le_bytes());
    ub[8..12].copy_from_slice(&cfg.max_steps.to_le_bytes());
    ub[16..20].copy_from_slice(&cfg.step_px.to_le_bytes());
    ub[20..24].copy_from_slice(&cfg.thickness.to_le_bytes());
    ub[24..28].copy_from_slice(&cfg.strength.to_le_bytes());
    for (slot, b) in [(32, cfg.probe.dc), (48, cfg.probe.x), (64, cfg.probe.y), (80, cfg.probe.z)] {
        for k in 0..3 {
            ub[slot + k * 4..slot + k * 4 + 4].copy_from_slice(&b[k].to_le_bytes());
        }
    }
    let u_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ssr_u"), contents: &ub, usage: wgpu::BufferUsages::UNIFORM,
    });
    static PIPE: std::sync::OnceLock<wgpu::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, device, "ssr_pipe", SSR_WGSL);
    let bgl = pipeline.get_bind_group_layout(0);
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ssr_bg"), layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: u_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: c_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: n_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: rm_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: out_buf.as_entire_binding() },
        ],
    });
    let mut pass = enc.begin_compute_pass(&Default::default());
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bg, &[]);
    pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
}

/// Run real-time Screen-Space Reflections on Vulkan GPU (WGSL compute).
pub fn run_gpu_ssr(
    cfg: &SsrConfig,
    color_rgb: &[[f32; 3]],
    normal_depth: &[[f32; 4]],
    rough_metal: &[[f32; 2]],
) -> Result<Vec<[f32; 3]>, String> {
    let n = (cfg.width as usize).checked_mul(cfg.height as usize).ok_or("SSR dimensions overflow")?;
    if n == 0 || color_rgb.len() != n || normal_depth.len() != n || rough_metal.len() != n {
        return Err("Mismatched SSR buffer dimensions".into());
    }
    let (device, queue, _) = vulkan_device()?;
    let col4: Vec<[f32; 4]> = color_rgb.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect();
    let rm4: Vec<[f32; 4]> = rough_metal.iter().map(|r| [r[0], r[1], 0.0, 0.0]).collect();
    let c_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ssr_c"), contents: &pack_vec4(&col4), usage: wgpu::BufferUsages::STORAGE,
    });
    let n_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ssr_n"), contents: &pack_vec4(normal_depth), usage: wgpu::BufferUsages::STORAGE,
    });
    let rm_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ssr_rm"), contents: &pack_vec4(&rm4), usage: wgpu::BufferUsages::STORAGE,
    });
    let byte_len = (n * 16) as u64;
    let out_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ssr_out"), size: byte_len, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let read_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ssr_read"), size: byte_len, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    encode_ssr_pass(&device, &mut enc, cfg, &c_buf, &n_buf, &rm_buf, &out_buf);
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
    fn gpu_ssr_reflects_bright_red_pillar_on_glossy_metal_vulkan() {
        let (w, h) = (16u32, 16u32);
        let n = (w * h) as usize;
        let mut col = vec![[0.05f32, 0.05, 0.05]; n];
        // Normal tilted toward +X so reflected view ray marches toward +X pillar.
        let mut nd = vec![[0.707, 0.0, 0.707, 5.0]; n];
        let mut rm = vec![[0.05f32, 1.0]; n]; // smooth mirror metal
        // Bright red object at x = 10..12 protruding closer (depth=4.6) than mirror wall (depth=5.0)
        for y in 0..h {
            for x in 10..12 {
                let i = (y * w + x) as usize;
                col[i] = [3.0, 0.0, 0.0];
                nd[i] = [-1.0, 0.0, 0.0, 4.6];
                rm[i] = [1.0, 0.0];
            }
        }
        // Pixel x=6 has high roughness -> should NOT reflect strongly.
        rm[(8 * w + 6) as usize] = [1.0, 0.0];
        let probe = ShIrradianceProbe::bake_from_samples(&[([1.0, 0.0, 0.0], [0.05, 0.05, 0.1])]);
        let cfg = SsrConfig { width: w, height: h, max_steps: 10, step_px: 1.0, thickness: 1.5, strength: 1.0, probe };
        let out = run_gpu_ssr(&cfg, &col, &nd, &rm).unwrap();
        let mirror_px = out[(8 * w + 7) as usize];
        let rough_px = out[(8 * w + 6) as usize];
        assert!(mirror_px[0] > 1.0, "glossy mirror pixel must reflect bright red pillar: {mirror_px:?}");
        assert!(mirror_px[0] > rough_px[0] + 0.5, "mirror must exceed rough pixel: {mirror_px:?} vs {rough_px:?}");
        assert!(run_gpu_ssr(&cfg, &col[..4], &nd, &rm).is_err());
    }
}

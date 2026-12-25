#![forbid(unsafe_code)]
//! Headless Vulkan compute GPU compositor (`wgpu 24.0.5`, linear HDR RGBA float32).
use wgpu::{self as w, util::DeviceExt};

#[derive(Debug, Clone, Copy)]
pub enum GpuCompOp {
    Invert,
    RgbToBw,
    Gamma(f32),
    BrightContrast { bright: f32, contrast: f32 },
    Clamp { min: f32, max: f32 },
    ColorBalance { lift: [f32; 3], gamma: [f32; 3], gain: [f32; 3] },
    AlphaOver,
    Mix { mode: GpuMixMode, factor: f32 },
    GaussianBlurH { radius: u32, sigma: f32 },
    GaussianBlurV { radius: u32, sigma: f32 },
}

#[derive(Debug, Clone, Copy)]
pub enum GpuMixMode {
    Mix = 0,
    Add = 1,
    Multiply = 2,
    Screen = 3,
}

const COMP_WGSL: &str = r#"
struct Params {
    dims: vec4u,   // x=width, y=height, z=op_code, w=mode_or_radius
    p0: vec4f,     // x=a, y=b, z=c, w=d
    lift: vec4f,
    gamma: vec4f,
    gain: vec4f,
};
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> src_a: array<vec4f>;
@group(0) @binding(2) var<storage, read> src_b: array<vec4f>;
@group(0) @binding(3) var<storage, read_write> dst: array<vec4f>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let w = p.dims.x;
    let h = p.dims.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let a = src_a[idx];
    let b = src_b[idx];
    let op = p.dims.z;
    var out = a;
    if (op == 0u) {
        out = vec4f(vec3f(1.0) - a.rgb, a.a);
    } else if (op == 1u) {
        let l = dot(a.rgb, vec3f(0.2126, 0.7152, 0.0722));
        out = vec4f(l, l, l, a.a);
    } else if (op == 2u) {
        out = vec4f(pow(max(a.rgb, vec3f(0.0)), vec3f(p.p0.x)), a.a);
    } else if (op == 3u) {
        // Exact Blender 5.2.2 LTS node_composite_bright_contrast (gpu_shader_compositor_bright_contrast.glsl:13-31)
        let scaled_brightness = p.p0.x / 100.0;
        var delta = p.p0.y / 200.0;
        var multiplier = 1.0;
        var offset = 0.0;
        if (p.p0.y > 0.0) {
            multiplier = 1.0 / max(1.0 - delta * 2.0, 1.192092896e-7);
            offset = multiplier * (scaled_brightness - delta);
        } else {
            delta = -delta;
            multiplier = max(1.0 - delta * 2.0, 0.0);
            offset = multiplier * scaled_brightness + delta;
        }
        out = vec4f(a.rgb * multiplier + offset, a.a);
    } else if (op == 4u) {
        out = vec4f(clamp(a.rgb, vec3f(p.p0.x), vec3f(p.p0.y)), a.a);
    } else if (op == 5u) {
        // Lift/Gamma/Gain matching Blender CDL-like color balance
        let base = max(a.rgb * p.gain.rgb + (p.lift.rgb - vec3f(1.0)), vec3f(0.0));
        out = vec4f(pow(base, vec3f(1.0) / max(p.gamma.rgb, vec3f(1e-4))), a.a);
    } else if (op == 6u) {
        // AlphaOver (src_a = background, src_b = foreground, straight alpha)
        let fa = clamp(b.a, 0.0, 1.0);
        let oa = fa + a.a * (1.0 - fa);
        let rgb = select(vec3f(0.0), (b.rgb * fa + a.rgb * a.a * (1.0 - fa)) / max(oa, 1e-6), oa > 1e-6);
        out = vec4f(rgb, oa);
    } else if (op == 7u) {
        let fac = clamp(p.p0.x, 0.0, 1.0);
        let mode = p.dims.w;
        var blended = b.rgb;
        if (mode == 1u) { blended = a.rgb + b.rgb; }
        else if (mode == 2u) { blended = a.rgb * b.rgb; }
        else if (mode == 3u) { blended = vec3f(1.0) - (vec3f(1.0) - a.rgb) * (vec3f(1.0) - b.rgb); }
        out = vec4f(mix(a.rgb, blended, fac), a.a);
    } else if (op == 8u || op == 9u) {
        let r = i32(p.dims.w);
        let sig2 = 2.0 * max(p.p0.x, 0.1) * max(p.p0.x, 0.1);
        var acc = vec4f(0.0);
        var wsum = 0.0;
        for (var k = -r; k <= r; k = k + 1) {
            let wt = exp(-f32(k * k) / sig2);
            var sx = i32(gid.x);
            var sy = i32(gid.y);
            if (op == 8u) { sx = clamp(sx + k, 0, i32(w) - 1); }
            else { sy = clamp(sy + k, 0, i32(h) - 1); }
            acc += src_a[u32(sy) * w + u32(sx)] * wt;
            wsum += wt;
        }
        out = acc / max(wsum, 1e-6);
    }
    dst[idx] = out;
}
"#;

/// Execute a single linear HDR RGBA GPU compositor pass on Vulkan.
pub fn run_gpu_comp_op(
    width: u32,
    height: u32,
    a: &[[f32; 4]],
    b: Option<&[[f32; 4]]>,
    op: GpuCompOp,
) -> Result<Vec<[f32; 4]>, String> {
    let n = (width as usize).checked_mul(height as usize).ok_or("Invalid compositor dims")?;
    if n == 0 || n > 16_777_216 || a.len() != n {
        return Err("Invalid compositor input buffer".into());
    }
    let dummy_b;
    let sb = match b {
        Some(slice) => {
            if slice.len() != n {
                return Err("Mismatched compositor B input size".into());
            }
            slice
        }
        None => {
            dummy_b = vec![[0.0f32; 4]; n];
            &dummy_b
        }
    };
    let (op_code, mode_r, p0, lift, gamma, gain) = match op {
        GpuCompOp::Invert => (0u32, 0u32, [0.0; 4], [1.0; 4], [1.0; 4], [1.0; 4]),
        GpuCompOp::RgbToBw => (1, 0, [0.0; 4], [1.0; 4], [1.0; 4], [1.0; 4]),
        GpuCompOp::Gamma(g) => (2, 0, [g.max(1e-4), 0.0, 0.0, 0.0], [1.0; 4], [1.0; 4], [1.0; 4]),
        GpuCompOp::BrightContrast { bright, contrast } => {
            (3, 0, [bright, contrast, 0.0, 0.0], [1.0; 4], [1.0; 4], [1.0; 4])
        }
        GpuCompOp::Clamp { min, max } => (4, 0, [min, max, 0.0, 0.0], [1.0; 4], [1.0; 4], [1.0; 4]),
        GpuCompOp::ColorBalance { lift, gamma, gain } => (
            5,
            0,
            [0.0; 4],
            [lift[0], lift[1], lift[2], 1.0],
            [gamma[0], gamma[1], gamma[2], 1.0],
            [gain[0], gain[1], gain[2], 1.0],
        ),
        GpuCompOp::AlphaOver => (6, 0, [0.0; 4], [1.0; 4], [1.0; 4], [1.0; 4]),
        GpuCompOp::Mix { mode, factor } => (7, mode as u32, [factor, 0.0, 0.0, 0.0], [1.0; 4], [1.0; 4], [1.0; 4]),
        GpuCompOp::GaussianBlurH { radius, sigma } => {
            (8, radius.min(64), [sigma, 0.0, 0.0, 0.0], [1.0; 4], [1.0; 4], [1.0; 4])
        }
        GpuCompOp::GaussianBlurV { radius, sigma } => {
            (9, radius.min(64), [sigma, 0.0, 0.0, 0.0], [1.0; 4], [1.0; 4], [1.0; 4])
        }
    };
    let mut params = Vec::with_capacity(80);
    for u in [width, height, op_code, mode_r] {
        params.extend_from_slice(&u.to_le_bytes());
    }
    for arr in [p0, lift, gamma, gain] {
        for f in arr {
            params.extend_from_slice(&f.to_le_bytes());
        }
    }
    let to_bytes = |s: &[[f32; 4]]| -> Vec<u8> {
        let mut out = Vec::with_capacity(s.len() * 16);
        for px in s {
            for c in px {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        out
    };
    let ba = to_bytes(a);
    let bb = to_bytes(sb);
    let out_bytes = (n * 16) as u64;

    let (device, queue, _) = super::vulkan_device()?;
    static PIPE: std::sync::OnceLock<w::ComputePipeline> = std::sync::OnceLock::new();
    let pipeline = super::cached_compute_pipeline(&PIPE, &device, "Compositor pass", COMP_WGSL);
    let p_buf = device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: None, contents: &params, usage: w::BufferUsages::UNIFORM,
    });
    let a_buf = device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: None, contents: &ba, usage: w::BufferUsages::STORAGE,
    });
    let b_buf = device.create_buffer_init(&w::util::BufferInitDescriptor {
        label: None, contents: &bb, usage: w::BufferUsages::STORAGE,
    });
    let dst_buf = device.create_buffer(&w::BufferDescriptor {
        label: None, size: out_bytes, usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let read_buf = device.create_buffer(&w::BufferDescriptor {
        label: None, size: out_bytes, usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&w::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            w::BindGroupEntry { binding: 0, resource: p_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 1, resource: a_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 2, resource: b_buf.as_entire_binding() },
            w::BindGroupEntry { binding: 3, resource: dst_buf.as_entire_binding() },
        ],
    });
    let mut cmd = device.create_command_encoder(&Default::default());
    {
        let mut pass = cmd.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
    }
    cmd.copy_buffer_to_buffer(&dst_buf, 0, &read_buf, 0, out_bytes);
    queue.submit([cmd.finish()]);
    let slice = read_buf.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(w::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(w::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let data = slice.get_mapped_range();
    let res: Vec<[f32; 4]> = data
        .chunks_exact(16)
        .map(|p| std::array::from_fn(|i| f32::from_le_bytes(p[i * 4..i * 4 + 4].try_into().unwrap())))
        .collect();
    drop(data);
    read_buf.unmap();
    Ok(res)
}

/// Separable 2-pass Gaussian blur on Vulkan compute.
pub fn run_gpu_gaussian_blur(
    width: u32,
    height: u32,
    src: &[[f32; 4]],
    radius: u32,
    sigma: f32,
) -> Result<Vec<[f32; 4]>, String> {
    let mid = run_gpu_comp_op(width, height, src, None, GpuCompOp::GaussianBlurH { radius, sigma })?;
    run_gpu_comp_op(width, height, &mid, None, GpuCompOp::GaussianBlurV { radius, sigma })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_compositor_pointwise_and_blur() {
        let a = vec![[0.2, 0.4, 0.8, 1.0]; 16];
        let b = vec![[1.0, 0.0, 0.0, 0.5]; 16];
        let inv = run_gpu_comp_op(4, 4, &a, None, GpuCompOp::Invert).unwrap();
        assert!((inv[0][0] - 0.8).abs() < 1e-5);
        let ao = run_gpu_comp_op(4, 4, &a, Some(&b), GpuCompOp::AlphaOver).unwrap();
        assert!((ao[0][0] - 0.6).abs() < 1e-5 && (ao[0][3] - 1.0).abs() < 1e-5);
        let mut imp = vec![[0.0, 0.0, 0.0, 1.0]; 25];
        imp[12] = [1.0, 1.0, 1.0, 1.0];
        let blur = run_gpu_gaussian_blur(5, 5, &imp, 2, 1.0).unwrap();
        assert!(blur[12][0] > blur[11][0] && blur[11][0] > 0.05);
        assert!(run_gpu_comp_op(4, 4, &a, Some(&imp), GpuCompOp::AlphaOver).is_err());
    }
}

//! Native Vulkan GPU particle/splat renderer consuming A4's read-only
//! `aether_io::vdb_dense::PointDataGrid` directly (zero dense `side^3` expansion,
//! `#![forbid(unsafe_code)]`, explicit LE packing, bounded VRAM budget).

use super::sparse_vdb::build_occ_bvh;
use super::{cached_compute_pipeline, vulkan_device, vulkan_submit_lock};
use aether_io::vdb_dense::{PointAttributeValues, PointDataGrid};
use std::sync::OnceLock;
use wgpu::util::DeviceExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuPointBudget {
    pub max_points: usize,
    pub max_gpu_bytes: usize,
}

impl Default for GpuPointBudget {
    fn default() -> Self {
        Self {
            max_points: 500_000,
            max_gpu_bytes: 32 * 1024 * 1024,
        }
    }
}

/// Explicitly packed GPU-ready sparse point cloud (`16` bytes/point: `[wx, wy, wz, speed]`).
#[derive(Debug, Clone)]
pub struct GpuPointCloud {
    pub count: usize,
    pub gpu_bytes: usize,
    pub world_min: [f32; 3],
    pub world_max: [f32; 3],
    pub max_speed: f32,
    pub has_velocity: bool,
    points_bytes: Vec<u8>,
}

impl GpuPointCloud {
    /// Pack an A4 `PointDataGrid` into bounded LE `vec4f` records without expanding any grid box.
    pub fn from_point_data_grid(grid: &PointDataGrid, budget: GpuPointBudget) -> Result<Self, String> {
        let count = grid.point_count();
        if count > budget.max_points {
            return Err(format!("sparse_points: point count {count} exceeds budget {}", budget.max_points));
        }
        let gpu_bytes = count
            .checked_mul(16)
            .ok_or_else(|| "sparse_points: byte size overflow".to_string())?
            .max(16);
        if gpu_bytes > budget.max_gpu_bytes {
            return Err(format!("sparse_points: gpu_bytes {gpu_bytes} exceeds budget {}", budget.max_gpu_bytes));
        }
        let vel_col = grid
            .attribute("particles_velocity")
            .or_else(|| grid.attribute("velocity"))
            .and_then(|a| match &a.values {
                PointAttributeValues::Vec3f(v) => Some(v.as_slice()),
                _ => None,
            });
        let has_velocity = vel_col.is_some();
        let mut points_bytes = Vec::with_capacity(gpu_bytes);
        let mut wmin = [f32::INFINITY; 3];
        let mut wmax = [f32::NEG_INFINITY; 3];
        let mut max_speed = 0.0f32;
        let mut seen = 0usize;
        for pt in grid.iter_points() {
            let p = [
                pt.world_position[0] as f32,
                pt.world_position[1] as f32,
                pt.world_position[2] as f32,
            ];
            if !p.iter().all(|v| v.is_finite()) {
                return Err("sparse_points: non-finite world point position".into());
            }
            for k in 0..3 {
                wmin[k] = wmin[k].min(p[k]);
                wmax[k] = wmax[k].max(p[k]);
            }
            let speed = if let Some(vs) = vel_col {
                let v = *vs
                    .get(pt.column_index)
                    .ok_or_else(|| "sparse_points: velocity column shorter than point count".to_string())?;
                let sp = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                if !sp.is_finite() {
                    return Err("sparse_points: non-finite particle velocity".into());
                }
                max_speed = max_speed.max(sp);
                sp
            } else {
                0.0
            };
            for x in [p[0], p[1], p[2], speed] {
                points_bytes.extend_from_slice(&x.to_le_bytes());
            }
            seen += 1;
        }
        if seen != count {
            return Err(format!("sparse_points: iterated {seen} points, expected {count}"));
        }
        if count == 0 {
            wmin = [0.0; 3];
            wmax = [0.0; 3];
            points_bytes.resize(16, 0);
        }
        Ok(Self { count, gpu_bytes, world_min: wmin, world_max: wmax, max_speed, has_velocity, points_bytes })
    }
}

#[derive(Debug, Clone)]
pub struct SparsePointRenderConfig {
    pub width: u32,
    pub height: u32,
    pub cam_pos: [f32; 3],
    pub cam_target: [f32; 3],
    pub fov_deg: f32,
    pub radius: f32,
    pub sun_dir: [f32; 3],
    pub sun_intensity: f32,
    pub ambient: f32,
    pub base_color: [f32; 3],
    pub fast_color: [f32; 3],
    pub speed_scale: f32,
}

const SPARSE_POINTS_WGSL: &str = r#"
struct Params {
    cam_pos: vec4f,   // xyz=pos, w=radius
    cam_fwd: vec4f,   // xyz=fwd, w=ambient
    cam_right: vec4f, // xyz=right*tan*aspect, w=sun_intensity
    cam_up: vec4f,    // xyz=up*tan, w=speed_scale
    sun_dir: vec4f,   // xyz=normalized sun dir, w=0
    base_col: vec4f,  // rgb=low-speed albedo, w=0
    fast_col: vec4f,  // rgb=high-speed albedo, w=0
    dims: vec4u,      // x=width, y=height, z=point_count, w=flags(1=has_bvh, 2=has_bg)
};
struct OccNode { bmin: vec4f, bmax: vec4f };
struct OccTri { v0: vec4f, e1: vec4f, e2: vec4f };

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> points: array<vec4f>;
@group(0) @binding(2) var<storage, read> occ_nodes: array<OccNode>;
@group(0) @binding(3) var<storage, read> occ_tris: array<OccTri>;
@group(0) @binding(4) var bg_tex: texture_2d<f32>;
@group(0) @binding(5) var<storage, read_write> out_rgba: array<vec4f>;

fn hit_aabb(bmin: vec3f, bmax: vec3f, orig: vec3f, inv_d: vec3f, max_t: f32) -> bool {
    let t0 = (bmin - orig) * inv_d;
    let t1 = (bmax - orig) * inv_d;
    let tmin = max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z));
    let tmax = min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z));
    return tmax >= max(tmin, 0.0) && tmin <= max_t;
}

fn occluded_bvh(orig: vec3f, dir: vec3f) -> bool {
    if ((p.dims.w & 1u) == 0u) { return false; }
    let sd = select(dir, vec3f(1e-8), abs(dir) < vec3f(1e-8));
    let inv_d = 1.0 / sd;
    var stack: array<u32, 32>;
    var sp = 0u;
    stack[0] = 0u;
    loop {
        let node = occ_nodes[stack[sp]];
        if (!hit_aabb(node.bmin.xyz, node.bmax.xyz, orig, inv_d, 1e20)) {
            if (sp == 0u) { break; }
            sp = sp - 1u;
            continue;
        }
        let first = bitcast<u32>(node.bmin.w);
        let cnt = bitcast<u32>(node.bmax.w);
        if (cnt == 0u) {
            if (sp + 1u < 32u) {
                stack[sp] = first;
                sp = sp + 1u;
                stack[sp] = first + 1u;
            } else {
                stack[sp] = first;
            }
            continue;
        }
        for (var i = 0u; i < cnt; i = i + 1u) {
            let tr = occ_tris[first + i];
            let pvec = cross(dir, tr.e2.xyz);
            let det = dot(tr.e1.xyz, pvec);
            if (abs(det) > 1e-8) {
                let idet = 1.0 / det;
                let tv = orig - tr.v0.xyz;
                let u = dot(tv, pvec) * idet;
                if (u >= 0.0 && u <= 1.0) {
                    let qv = cross(tv, tr.e1.xyz);
                    let v = dot(dir, qv) * idet;
                    if (v >= 0.0 && u + v <= 1.0) {
                        let t = dot(tr.e2.xyz, qv) * idet;
                        if (t > 1e-4) { return true; }
                    }
                }
            }
        }
        if (sp == 0u) { break; }
        sp = sp - 1u;
    }
    return false;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let w = p.dims.x;
    let h = p.dims.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let has_bg = (p.dims.w & 2u) != 0u;
    var bg = vec4f(0.0, 0.0, 0.0, 1e20);
    if (has_bg) {
        bg = textureLoad(bg_tex, vec2i(i32(gid.x), i32(gid.y)), 0);
    }
    let ndc_x = ((f32(gid.x) + 0.5) / f32(w)) * 2.0 - 1.0;
    let ndc_y = 1.0 - ((f32(gid.y) + 0.5) / f32(h)) * 2.0;
    let ro = p.cam_pos.xyz;
    let rd = normalize(p.cam_fwd.xyz + p.cam_right.xyz * ndc_x + p.cam_up.xyz * ndc_y);
    let r = max(p.cam_pos.w, 1e-5);
    let r2 = r * r;
    var best_t = bg.w;
    var best_n = vec3f(0.0, 0.0, 1.0);
    var best_sp = 0.0;
    var hit_pt = false;
    let count = p.dims.z;
    for (var i = 0u; i < count; i = i + 1u) {
        let pt = points[i];
        let oc = ro - pt.xyz;
        let b = dot(oc, rd);
        let c = dot(oc, oc) - r2;
        if (b > 0.0 && c > 0.0) { continue; }
        let disc = b * b - c;
        if (disc < 0.0) { continue; }
        let t = -b - sqrt(disc);
        if (t > 1e-4 && t < best_t) {
            best_t = t;
            best_n = normalize((ro + rd * t) - pt.xyz);
            best_sp = pt.w;
            hit_pt = true;
        }
    }
    if (!hit_pt) {
        out_rgba[idx] = select(vec4f(0.0, 0.0, 0.0, 0.0), vec4f(bg.rgb, 1.0), has_bg);
        return;
    }
    let pos = ro + rd * best_t;
    let alb = mix(p.base_col.rgb, p.fast_col.rgb, clamp(best_sp * p.cam_up.w, 0.0, 1.0));
    let sun_l = p.sun_dir.xyz;
    let ndl = max(dot(best_n, sun_l), 0.0);
    var vis = 1.0;
    if (ndl > 0.0 && p.cam_right.w > 0.0 && occluded_bvh(pos + best_n * max(r * 0.05, 1e-4), sun_l)) {
        vis = 0.0;
    }
    let lit = alb * (p.cam_fwd.w + vis * ndl * p.cam_right.w);
    out_rgba[idx] = vec4f(lit, 1.0);
}
"#;

/// Render sparse `PointDataGrid` spheres directly on Vulkan with exact BVH sun shadows and
/// depth-tested compositing against optional linear HDR `bg_rgb` + ray-distance `bg_depth`.
pub fn render_sparse_points_gpu(
    cloud: &GpuPointCloud,
    cfg: &SparsePointRenderConfig,
    occluders: &[&aether_geometry::Mesh],
    bg_rgb: &[[f32; 3]],
    bg_depth: &[f32],
) -> Result<Vec<[f32; 4]>, String> {
    if cfg.width == 0 || cfg.height == 0 {
        return Err("sparse_points: empty image dimensions".into());
    }
    if !cfg.radius.is_finite() || cfg.radius <= 0.0 || !cfg.fov_deg.is_finite() || !(1.0..=170.0).contains(&cfg.fov_deg) {
        return Err("sparse_points: invalid radius or fov".into());
    }
    let px_count = (cfg.width as usize) * (cfg.height as usize);
    let has_bg = !bg_rgb.is_empty() && bg_rgb.len() == px_count && bg_depth.len() == px_count;
    if (!bg_rgb.is_empty() || !bg_depth.is_empty()) && !has_bg {
        return Err("sparse_points: bg_rgb and bg_depth must both be empty or have width*height entries".into());
    }
    let (nodes, tris) = build_occ_bvh(occluders);
    let has_bvh = !nodes.is_empty();

    let norm = |v: [f32; 3]| -> [f32; 3] {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-8);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let fwd = norm([cfg.cam_target[0] - cfg.cam_pos[0], cfg.cam_target[1] - cfg.cam_pos[1], cfg.cam_target[2] - cfg.cam_pos[2]]);
    let up_ref = if fwd[2].abs() > 0.95 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let right_n = norm(cross(fwd, up_ref));
    let up_n = norm(cross(right_n, fwd));
    let tan_half = (cfg.fov_deg.to_radians() * 0.5).tan();
    let aspect = cfg.width as f32 / cfg.height as f32;
    let right = [right_n[0] * tan_half * aspect, right_n[1] * tan_half * aspect, right_n[2] * tan_half * aspect];
    let up = [up_n[0] * tan_half, up_n[1] * tan_half, up_n[2] * tan_half];
    let sun = norm(cfg.sun_dir);

    let mut params = Vec::with_capacity(128);
    for x in [
        cfg.cam_pos[0], cfg.cam_pos[1], cfg.cam_pos[2], cfg.radius,
        fwd[0], fwd[1], fwd[2], cfg.ambient.max(0.0),
        right[0], right[1], right[2], cfg.sun_intensity.max(0.0),
        up[0], up[1], up[2], cfg.speed_scale.max(0.0),
        sun[0], sun[1], sun[2], 0.0,
        cfg.base_color[0], cfg.base_color[1], cfg.base_color[2], 0.0,
        cfg.fast_color[0], cfg.fast_color[1], cfg.fast_color[2], 0.0,
    ] {
        params.extend_from_slice(&x.to_le_bytes());
    }
    let flags = u32::from(has_bvh) | (u32::from(has_bg) << 1);
    for u in [cfg.width, cfg.height, cloud.count as u32, flags] {
        params.extend_from_slice(&u.to_le_bytes());
    }

    let mut node_bytes = Vec::with_capacity((nodes.len().max(1)) * 32);
    for nd in &nodes {
        for x in nd.bmin { node_bytes.extend_from_slice(&x.to_le_bytes()); }
        node_bytes.extend_from_slice(&nd.left_or_first.to_le_bytes());
        for x in nd.bmax { node_bytes.extend_from_slice(&x.to_le_bytes()); }
        node_bytes.extend_from_slice(&nd.count.to_le_bytes());
    }
    if node_bytes.is_empty() { node_bytes.resize(32, 0); }

    let mut tri_bytes = Vec::with_capacity((tris.len().max(1)) * 48);
    for tr in &tris {
        for x in tr.v0 { tri_bytes.extend_from_slice(&x.to_le_bytes()); }
        tri_bytes.extend_from_slice(&0f32.to_le_bytes());
        for x in tr.e1 { tri_bytes.extend_from_slice(&x.to_le_bytes()); }
        tri_bytes.extend_from_slice(&0f32.to_le_bytes());
        for x in tr.e2 { tri_bytes.extend_from_slice(&x.to_le_bytes()); }
        tri_bytes.extend_from_slice(&0f32.to_le_bytes());
    }
    if tri_bytes.is_empty() { tri_bytes.resize(48, 0); }

    let (tw, th) = if has_bg { (cfg.width, cfg.height) } else { (1u32, 1u32) };
    let mut bg_bytes = Vec::with_capacity((tw * th * 16) as usize);
    if has_bg {
        for i in 0..px_count {
            for x in bg_rgb[i] { bg_bytes.extend_from_slice(&x.to_le_bytes()); }
            bg_bytes.extend_from_slice(&bg_depth[i].to_le_bytes());
        }
    } else {
        for x in [0.0f32, 0.0, 0.0, 1e20] { bg_bytes.extend_from_slice(&x.to_le_bytes()); }
    }

    let (device, queue, _) = vulkan_device()?;
    static PIPE: OnceLock<wgpu::ComputePipeline> = OnceLock::new();
    let pipe = cached_compute_pipeline(&PIPE, &device, "sparse_points_splat", SPARSE_POINTS_WGSL);
    let out_len = px_count * 16;
    let ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM });
    let pb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &cloud.points_bytes, usage: wgpu::BufferUsages::STORAGE });
    let nb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &node_bytes, usage: wgpu::BufferUsages::STORAGE });
    let trb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &tri_bytes, usage: wgpu::BufferUsages::STORAGE });
    let ob = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_len as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let rb = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_len as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let bg_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sparse_points_bg"),
        size: wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        bg_tex.as_image_copy(), &bg_bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(tw * 16), rows_per_image: Some(th) },
        wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
    );
    let bg_view = bg_tex.create_view(&Default::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None, layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: pb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: nb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: trb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&bg_view) },
            wgpu::BindGroupEntry { binding: 5, resource: ob.as_entire_binding() },
        ],
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
    }
    enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, out_len as u64);
    let data = {
        let _gpu_guard = vulkan_submit_lock();
        queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        rb.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
        device.poll(wgpu::Maintain::Wait);
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let raw = rb.slice(..).get_mapped_range().to_vec();
        rb.unmap();
        raw
    };
    let mut out = Vec::with_capacity(px_count);
    for c in data.chunks_exact(16) {
        out.push([
            f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
            f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
            f32::from_le_bytes([c[8], c[9], c[10], c[11]]),
            f32::from_le_bytes([c[12], c[13], c[14], c[15]]),
        ]);
    }
    Ok(out)
}

/// Velocity-enriched sparse point cloud (`32 B/pt`: `[px, py, pz, speed, vx, vy, vz, 0.0]`)
/// supporting analytical motion-stretched capsule splats and screen-space tile binning.
#[derive(Debug, Clone)]
pub struct GpuVelocityPointCloud {
    pub count: usize,
    pub gpu_bytes: usize,
    pub world_min: [f32; 3],
    pub world_max: [f32; 3],
    pub max_speed: f32,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    capsule_bytes: Vec<u8>,
}

impl GpuVelocityPointCloud {
    pub fn from_raw_points(pos_vel: &[([f32; 3], [f32; 3])], budget: GpuPointBudget) -> Result<Self, String> {
        let count = pos_vel.len();
        if count > budget.max_points {
            return Err(format!("sparse_capsules: point count {count} exceeds budget {}", budget.max_points));
        }
        let gpu_bytes = count
            .checked_mul(32)
            .ok_or_else(|| "sparse_capsules: byte size overflow".to_string())?
            .max(32);
        if gpu_bytes > budget.max_gpu_bytes {
            return Err(format!("sparse_capsules: gpu_bytes {gpu_bytes} exceeds budget {}", budget.max_gpu_bytes));
        }
        let mut positions = Vec::with_capacity(count);
        let mut velocities = Vec::with_capacity(count);
        let mut capsule_bytes = Vec::with_capacity(gpu_bytes);
        let mut wmin = [f32::INFINITY; 3];
        let mut wmax = [f32::NEG_INFINITY; 3];
        let mut max_speed = 0.0f32;
        for &(p, v) in pos_vel {
            if !p.iter().all(|x| x.is_finite()) || !v.iter().all(|x| x.is_finite()) {
                return Err("sparse_capsules: non-finite point or velocity".into());
            }
            for k in 0..3 {
                wmin[k] = wmin[k].min(p[k]);
                wmax[k] = wmax[k].max(p[k]);
            }
            let sp = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            max_speed = max_speed.max(sp);
            positions.push(p);
            velocities.push(v);
            for x in [p[0], p[1], p[2], sp, v[0], v[1], v[2], 0.0f32] {
                capsule_bytes.extend_from_slice(&x.to_le_bytes());
            }
        }
        if count == 0 {
            wmin = [0.0; 3];
            wmax = [0.0; 3];
            capsule_bytes.resize(32, 0);
        }
        Ok(Self { count, gpu_bytes, world_min: wmin, world_max: wmax, max_speed, positions, velocities, capsule_bytes })
    }

    pub fn from_point_data_grid(grid: &PointDataGrid, budget: GpuPointBudget) -> Result<Self, String> {
        let count = grid.point_count();
        if count > budget.max_points {
            return Err(format!("sparse_capsules: point count {count} exceeds budget {}", budget.max_points));
        }
        let vel_col = grid
            .attribute("particles_velocity")
            .or_else(|| grid.attribute("velocity"))
            .and_then(|a| match &a.values {
                PointAttributeValues::Vec3f(v) => Some(v.as_slice()),
                _ => None,
            });
        let mut pairs = Vec::with_capacity(count);
        for pt in grid.iter_points() {
            let p = [pt.world_position[0] as f32, pt.world_position[1] as f32, pt.world_position[2] as f32];
            let v = if let Some(vs) = vel_col {
                *vs.get(pt.column_index).ok_or_else(|| "sparse_capsules: velocity column shorter than point count".to_string())?
            } else {
                [0.0; 3]
            };
            pairs.push((p, v));
        }
        Self::from_raw_points(&pairs, budget)
    }
}

#[derive(Debug, Clone)]
pub struct SparseCapsuleRenderConfig {
    pub width: u32,
    pub height: u32,
    pub cam_pos: [f32; 3],
    pub cam_target: [f32; 3],
    pub fov_deg: f32,
    pub radius: f32,
    pub shutter_time: f32,
    pub max_capsule_len: f32,
    pub sun_dir: [f32; 3],
    pub sun_intensity: f32,
    pub ambient: f32,
    pub base_color: [f32; 3],
    pub fast_color: [f32; 3],
    pub speed_scale: f32,
    pub tile_size: u32,
    pub max_tile_refs: usize,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SparseCapsuleStats {
    pub tiles_x: u32,
    pub tiles_y: u32,
    pub total_tile_refs: usize,
    pub max_tile_refs: usize,
    pub gpu_bytes: usize,
    pub bin_ms: f64,
    pub gpu_ms: f64,
}

const SPARSE_CAPSULES_WGSL: &str = r#"
struct Params {
    cam_pos: vec4f,    // xyz=pos, w=radius
    cam_fwd: vec4f,    // xyz=fwd, w=ambient
    cam_right: vec4f,  // xyz=right*tan*aspect, w=sun_intensity
    cam_up: vec4f,     // xyz=up*tan, w=speed_scale
    sun_dir: vec4f,    // xyz=sun dir, w=shutter_time
    base_col: vec4f,   // rgb=base color, w=max_capsule_len
    fast_col: vec4f,   // rgb=fast color, w=0
    dims: vec4u,       // x=width, y=height, z=tiles_x, w=flags(1=bvh, 2=bg)
    tile_cfg: vec4u,   // x=tile_size, y=tiles_y, z=point_count, w=0
};
struct OccNode { bmin: vec4f, bmax: vec4f };
struct OccTri { v0: vec4f, e1: vec4f, e2: vec4f };

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> caps: array<vec4f>;
@group(0) @binding(2) var<storage, read> tile_meta: array<vec2u>;
@group(0) @binding(3) var<storage, read> tile_ids: array<u32>;
@group(0) @binding(4) var<storage, read> occ_nodes: array<OccNode>;
@group(0) @binding(5) var<storage, read> occ_tris: array<OccTri>;
@group(0) @binding(6) var bg_tex: texture_2d<f32>;
@group(0) @binding(7) var<storage, read_write> out_rgba: array<vec4f>;

fn hit_aabb(bmin: vec3f, bmax: vec3f, orig: vec3f, inv_d: vec3f, max_t: f32) -> bool {
    let t0 = (bmin - orig) * inv_d;
    let t1 = (bmax - orig) * inv_d;
    let tmin = max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z));
    let tmax = min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z));
    return tmax >= max(tmin, 0.0) && tmin <= max_t;
}

fn occluded_bvh(orig: vec3f, dir: vec3f) -> bool {
    if ((p.dims.w & 1u) == 0u) { return false; }
    let sd = select(dir, vec3f(1e-8), abs(dir) < vec3f(1e-8));
    let inv_d = 1.0 / sd;
    var stack: array<u32, 32>;
    var sp = 0u;
    stack[0] = 0u;
    loop {
        let node = occ_nodes[stack[sp]];
        if (!hit_aabb(node.bmin.xyz, node.bmax.xyz, orig, inv_d, 1e20)) {
            if (sp == 0u) { break; }
            sp = sp - 1u;
            continue;
        }
        let first = bitcast<u32>(node.bmin.w);
        let cnt = bitcast<u32>(node.bmax.w);
        if (cnt == 0u) {
            if (sp + 1u < 32u) {
                stack[sp] = first; sp = sp + 1u; stack[sp] = first + 1u;
            } else {
                stack[sp] = first;
            }
            continue;
        }
        for (var i = 0u; i < cnt; i = i + 1u) {
            let tr = occ_tris[first + i];
            let pvec = cross(dir, tr.e2.xyz);
            let det = dot(tr.e1.xyz, pvec);
            if (abs(det) > 1e-8) {
                let idet = 1.0 / det;
                let tv = orig - tr.v0.xyz;
                let u = dot(tv, pvec) * idet;
                if (u >= 0.0 && u <= 1.0) {
                    let qv = cross(tv, tr.e1.xyz);
                    let v = dot(dir, qv) * idet;
                    if (v >= 0.0 && u + v <= 1.0) {
                        let t = dot(tr.e2.xyz, qv) * idet;
                        if (t > 1e-4) { return true; }
                    }
                }
            }
        }
        if (sp == 0u) { break; }
        sp = sp - 1u;
    }
    return false;
}

// Analytical ray-capsule intersection (exact Inigo Quilez formulation), falling back to sphere when |ba| < 1e-5.
fn hit_capsule(ro: vec3f, rd: vec3f, pa_in: vec3f, pb_in: vec3f, r: f32) -> f32 {
    let ba = pb_in - pa_in;
    let baba = dot(ba, ba);
    if (baba < 1e-10) {
        let oc = ro - pa_in;
        let b = dot(oc, rd);
        let c = dot(oc, oc) - r * r;
        if (b > 0.0 && c > 0.0) { return -1.0; }
        let disc = b * b - c;
        if (disc < 0.0) { return -1.0; }
        let t = -b - sqrt(disc);
        return select(-1.0, t, t > 1e-4);
    }
    let oa = ro - pa_in;
    let bard = dot(ba, rd);
    let baoa = dot(ba, oa);
    let rdoa = dot(rd, oa);
    let oaoa = dot(oa, oa);
    let a = baba - bard * bard;
    let b = baba * rdoa - baoa * bard;
    let c = baba * oaoa - baoa * baoa - r * r * baba;
    let h = b * b - a * c;
    if (h >= 0.0 && a > 1e-8) {
        let t = (-b - sqrt(h)) / a;
        let y = baoa + t * bard;
        if (t > 1e-4 && y > 0.0 && y < baba) { return t; }
        let oc = select(ro - pb_in, oa, y <= 0.0);
        let sb = dot(rd, oc);
        let sc = dot(oc, oc) - r * r;
        let sh = sb * sb - sc;
        if (sh > 0.0) {
            let st = -sb - sqrt(sh);
            return select(-1.0, st, st > 1e-4);
        }
    }
    // Check endcaps when ray is parallel to capsule axis.
    var best = -1.0;
    let sb0 = dot(rd, oa); let sc0 = oaoa - r * r; let sh0 = sb0 * sb0 - sc0;
    if (sh0 >= 0.0) {
        let t0 = -sb0 - sqrt(sh0);
        if (t0 > 1e-4) { best = t0; }
    }
    let ob = ro - pb_in;
    let sb1 = dot(rd, ob); let sc1 = dot(ob, ob) - r * r; let sh1 = sb1 * sb1 - sc1;
    if (sh1 >= 0.0) {
        let t1 = -sb1 - sqrt(sh1);
        if (t1 > 1e-4 && (best < 0.0 || t1 < best)) { best = t1; }
    }
    return best;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3u) {
    let w = p.dims.x;
    let h = p.dims.y;
    if (gid.x >= w || gid.y >= h) { return; }
    let idx = gid.y * w + gid.x;
    let has_bg = (p.dims.w & 2u) != 0u;
    var bg = vec4f(0.0, 0.0, 0.0, 1e20);
    if (has_bg) {
        bg = textureLoad(bg_tex, vec2i(i32(gid.x), i32(gid.y)), 0);
    }
    let ndc_x = ((f32(gid.x) + 0.5) / f32(w)) * 2.0 - 1.0;
    let ndc_y = 1.0 - ((f32(gid.y) + 0.5) / f32(h)) * 2.0;
    let ro = p.cam_pos.xyz;
    let rd = normalize(p.cam_fwd.xyz + p.cam_right.xyz * ndc_x + p.cam_up.xyz * ndc_y);
    let r = max(p.cam_pos.w, 1e-5);
    let shutter = max(p.sun_dir.w, 0.0);
    let max_len = max(p.base_col.w, 0.0);
    let tx = gid.x / p.tile_cfg.x;
    let ty = gid.y / p.tile_cfg.x;
    let tmeta = tile_meta[ty * p.dims.z + tx];
    var best_t = bg.w;
    var best_n = vec3f(0.0, 0.0, 1.0);
    var best_sp = 0.0;
    var hit_pt = false;
    for (var k = 0u; k < tmeta.y; k = k + 1u) {
        let ci = tile_ids[tmeta.x + k];
        let c0 = caps[ci * 2u];
        let c1 = caps[ci * 2u + 1u];
        var seg = c1.xyz * shutter;
        let slen = length(seg);
        if (slen > max_len && slen > 1e-8) { seg = seg * (max_len / slen); }
        let pa = c0.xyz - seg * 0.5;
        let pb = c0.xyz + seg * 0.5;
        let t = hit_capsule(ro, rd, pa, pb, r);
        if (t > 1e-4 && t < best_t) {
            best_t = t;
            let hp = ro + rd * t;
            let ba = pb - pa;
            let baba = dot(ba, ba);
            let h_proj = select(0.0, clamp(dot(hp - pa, ba) / baba, 0.0, 1.0), baba >= 1e-10);
            best_n = normalize(hp - (pa + ba * h_proj));
            best_sp = c0.w;
            hit_pt = true;
        }
    }
    if (!hit_pt) {
        out_rgba[idx] = select(vec4f(0.0, 0.0, 0.0, 0.0), vec4f(bg.rgb, 1.0), has_bg);
        return;
    }
    let pos = ro + rd * best_t;
    let alb = mix(p.base_col.rgb, p.fast_col.rgb, clamp(best_sp * p.cam_up.w, 0.0, 1.0));
    let sun_l = p.sun_dir.xyz;
    let ndl = max(dot(best_n, sun_l), 0.0);
    var vis = 1.0;
    if (ndl > 0.0 && p.cam_right.w > 0.0 && occluded_bvh(pos + best_n * max(r * 0.05, 1e-4), sun_l)) {
        vis = 0.0;
    }
    let lit = alb * (p.cam_fwd.w + vis * ndl * p.cam_right.w);
    out_rgba[idx] = vec4f(lit, 1.0);
}
"#;

/// Render velocity-aligned stretched capsules using CPU-projected screen-space tile binning
/// on Vulkan, preserving BVH sun shadows and exact `Rgba32Float` depth compositing.
pub fn render_sparse_point_capsules_gpu(
    cloud: &GpuVelocityPointCloud,
    cfg: &SparseCapsuleRenderConfig,
    occluders: &[&aether_geometry::Mesh],
    bg_rgb: &[[f32; 3]],
    bg_depth: &[f32],
) -> Result<(Vec<[f32; 4]>, SparseCapsuleStats), String> {
    if cfg.width == 0 || cfg.height == 0 {
        return Err("sparse_capsules: empty image dimensions".into());
    }
    if !cfg.radius.is_finite() || cfg.radius <= 0.0 || !cfg.fov_deg.is_finite() || !(1.0..=170.0).contains(&cfg.fov_deg) {
        return Err("sparse_capsules: invalid radius or fov".into());
    }
    if !cfg.shutter_time.is_finite() || cfg.shutter_time < 0.0 || !cfg.max_capsule_len.is_finite() || cfg.max_capsule_len < 0.0 {
        return Err("sparse_capsules: invalid shutter_time or max_capsule_len".into());
    }
    let tile_size = cfg.tile_size.clamp(8, 64);
    let px_count = (cfg.width as usize) * (cfg.height as usize);
    let has_bg = !bg_rgb.is_empty() && bg_rgb.len() == px_count && bg_depth.len() == px_count;
    if (!bg_rgb.is_empty() || !bg_depth.is_empty()) && !has_bg {
        return Err("sparse_capsules: bg_rgb and bg_depth mismatch".into());
    }

    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let norm = |v: [f32; 3]| -> [f32; 3] {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-8);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let fwd = norm(sub(cfg.cam_target, cfg.cam_pos));
    let up_ref = if fwd[2].abs() > 0.95 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let right_n = norm(cross(fwd, up_ref));
    let up_n = norm(cross(right_n, fwd));
    let tan_half = (cfg.fov_deg.to_radians() * 0.5).tan();
    let aspect = cfg.width as f32 / cfg.height as f32;
    let right = [right_n[0] * tan_half * aspect, right_n[1] * tan_half * aspect, right_n[2] * tan_half * aspect];
    let up = [up_n[0] * tan_half, up_n[1] * tan_half, up_n[2] * tan_half];
    let inv_tx = 1.0 / (tan_half * aspect);
    let inv_ty = 1.0 / tan_half;
    let sun = norm(cfg.sun_dir);

    let bin_t0 = std::time::Instant::now();
    let tiles_x = cfg.width.div_ceil(tile_size);
    let tiles_y = cfg.height.div_ceil(tile_size);
    let num_tiles = (tiles_x as usize) * (tiles_y as usize);
    let mut tile_counts = vec![0u32; num_tiles];
    let mut ranges: Vec<(u32, u32, u32, u32, u32)> = Vec::with_capacity(cloud.count);
    let wf = cfg.width as f32;
    let hf = cfg.height as f32;
    let r = cfg.radius;
    let max_len = cfg.max_capsule_len;
    let mut total_refs = 0usize;
    for i in 0..cloud.count {
        let p0 = cloud.positions[i];
        let v = cloud.velocities[i];
        let mut sx = v[0] * cfg.shutter_time;
        let mut sy = v[1] * cfg.shutter_time;
        let mut sz = v[2] * cfg.shutter_time;
        let slen = (sx * sx + sy * sy + sz * sz).sqrt();
        if slen > max_len && slen > 1e-8 {
            let sc = max_len / slen;
            sx *= sc; sy *= sc; sz *= sc;
        }
        let bmin = [p0[0] - sx.abs() * 0.5 - r, p0[1] - sy.abs() * 0.5 - r, p0[2] - sz.abs() * 0.5 - r];
        let bmax = [p0[0] + sx.abs() * 0.5 + r, p0[1] + sy.abs() * 0.5 + r, p0[2] + sz.abs() * 0.5 + r];
        let mut any_front = false;
        let mut any_behind = false;
        let mut u_min = f32::INFINITY;
        let mut u_max = f32::NEG_INFINITY;
        let mut v_min = f32::INFINITY;
        let mut v_max = f32::NEG_INFINITY;
        for cx in [bmin[0], bmax[0]] {
            for cy in [bmin[1], bmax[1]] {
                for cz in [bmin[2], bmax[2]] {
                    let rel = sub([cx, cy, cz], cfg.cam_pos);
                    let zc = dot(rel, fwd);
                    if zc <= 1e-4 {
                        any_behind = true;
                    } else {
                        any_front = true;
                        let ndc_x = dot(rel, right_n) * inv_tx / zc;
                        let ndc_y = dot(rel, up_n) * inv_ty / zc;
                        let px = (ndc_x * 0.5 + 0.5) * wf;
                        let py = (0.5 - ndc_y * 0.5) * hf;
                        u_min = u_min.min(px); u_max = u_max.max(px);
                        v_min = v_min.min(py); v_max = v_max.max(py);
                    }
                }
            }
        }
        if !any_front { continue; }
        let (x0, x1, y0, y1) = if any_behind {
            (0, tiles_x - 1, 0, tiles_y - 1)
        } else {
            if u_max < 0.0 || u_min >= wf || v_max < 0.0 || v_min >= hf { continue; }
            (
                ((u_min.max(0.0) as u32) / tile_size).min(tiles_x - 1),
                ((u_max.max(0.0).min(wf - 1.0) as u32) / tile_size).min(tiles_x - 1),
                ((v_min.max(0.0) as u32) / tile_size).min(tiles_y - 1),
                ((v_max.max(0.0).min(hf - 1.0) as u32) / tile_size).min(tiles_y - 1),
            )
        };
        let span = ((x1 - x0 + 1) as usize) * ((y1 - y0 + 1) as usize);
        total_refs = total_refs.checked_add(span).ok_or_else(|| "sparse_capsules: tile ref overflow".to_string())?;
        if total_refs > cfg.max_tile_refs.max(1) {
            return Err(format!("sparse_capsules: tile_refs {total_refs} exceeds budget {}", cfg.max_tile_refs));
        }
        for ty in y0..=y1 {
            let row = (ty * tiles_x) as usize;
            for tx in x0..=x1 {
                tile_counts[row + tx as usize] += 1;
            }
        }
        ranges.push((i as u32, x0, x1, y0, y1));
    }

    let mut tile_offsets = vec![0u32; num_tiles];
    let mut running = 0u32;
    let mut max_tile = 0u32;
    for t in 0..num_tiles {
        tile_offsets[t] = running;
        let c = tile_counts[t];
        max_tile = max_tile.max(c);
        running += c;
    }
    let mut cursor = tile_offsets.clone();
    let mut tile_ids = vec![0u32; total_refs.max(1)];
    for &(ci, x0, x1, y0, y1) in &ranges {
        for ty in y0..=y1 {
            let row = (ty * tiles_x) as usize;
            for tx in x0..=x1 {
                let slot = row + tx as usize;
                tile_ids[cursor[slot] as usize] = ci;
                cursor[slot] += 1;
            }
        }
    }
    let mut meta_bytes = Vec::with_capacity(num_tiles * 8);
    for t in 0..num_tiles {
        meta_bytes.extend_from_slice(&tile_offsets[t].to_le_bytes());
        meta_bytes.extend_from_slice(&tile_counts[t].to_le_bytes());
    }
    let mut id_bytes = Vec::with_capacity(tile_ids.len() * 4);
    for &id in &tile_ids { id_bytes.extend_from_slice(&id.to_le_bytes()); }
    let bin_ms = bin_t0.elapsed().as_secs_f64() * 1000.0;

    let (nodes, tris) = build_occ_bvh(occluders);
    let has_bvh = !nodes.is_empty();
    let mut params = Vec::with_capacity(144);
    for x in [
        cfg.cam_pos[0], cfg.cam_pos[1], cfg.cam_pos[2], cfg.radius,
        fwd[0], fwd[1], fwd[2], cfg.ambient.max(0.0),
        right[0], right[1], right[2], cfg.sun_intensity.max(0.0),
        up[0], up[1], up[2], cfg.speed_scale.max(0.0),
        sun[0], sun[1], sun[2], cfg.shutter_time,
        cfg.base_color[0], cfg.base_color[1], cfg.base_color[2], cfg.max_capsule_len,
        cfg.fast_color[0], cfg.fast_color[1], cfg.fast_color[2], 0.0,
    ] {
        params.extend_from_slice(&x.to_le_bytes());
    }
    let flags = u32::from(has_bvh) | (u32::from(has_bg) << 1);
    for u in [cfg.width, cfg.height, tiles_x, flags, tile_size, tiles_y, cloud.count as u32, 0] {
        params.extend_from_slice(&u.to_le_bytes());
    }

    let mut node_bytes = Vec::with_capacity((nodes.len().max(1)) * 32);
    for nd in &nodes {
        for x in nd.bmin { node_bytes.extend_from_slice(&x.to_le_bytes()); }
        node_bytes.extend_from_slice(&nd.left_or_first.to_le_bytes());
        for x in nd.bmax { node_bytes.extend_from_slice(&x.to_le_bytes()); }
        node_bytes.extend_from_slice(&nd.count.to_le_bytes());
    }
    if node_bytes.is_empty() { node_bytes.resize(32, 0); }

    let mut tri_bytes = Vec::with_capacity((tris.len().max(1)) * 48);
    for tr in &tris {
        for x in tr.v0 { tri_bytes.extend_from_slice(&x.to_le_bytes()); }
        tri_bytes.extend_from_slice(&0f32.to_le_bytes());
        for x in tr.e1 { tri_bytes.extend_from_slice(&x.to_le_bytes()); }
        tri_bytes.extend_from_slice(&0f32.to_le_bytes());
        for x in tr.e2 { tri_bytes.extend_from_slice(&x.to_le_bytes()); }
        tri_bytes.extend_from_slice(&0f32.to_le_bytes());
    }
    if tri_bytes.is_empty() { tri_bytes.resize(48, 0); }

    let (tw, th) = if has_bg { (cfg.width, cfg.height) } else { (1u32, 1u32) };
    let mut bg_bytes = Vec::with_capacity((tw * th * 16) as usize);
    if has_bg {
        for i in 0..px_count {
            for x in bg_rgb[i] { bg_bytes.extend_from_slice(&x.to_le_bytes()); }
            bg_bytes.extend_from_slice(&bg_depth[i].to_le_bytes());
        }
    } else {
        for x in [0.0f32, 0.0, 0.0, 1e20] { bg_bytes.extend_from_slice(&x.to_le_bytes()); }
    }

    let gpu_t0 = std::time::Instant::now();
    let (device, queue, _) = vulkan_device()?;
    static PIPE_CAP: OnceLock<wgpu::ComputePipeline> = OnceLock::new();
    let pipe = cached_compute_pipeline(&PIPE_CAP, &device, "sparse_point_capsules", SPARSE_CAPSULES_WGSL);
    let out_len = px_count * 16;
    let ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &params, usage: wgpu::BufferUsages::UNIFORM });
    let cb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &cloud.capsule_bytes, usage: wgpu::BufferUsages::STORAGE });
    let mb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &meta_bytes, usage: wgpu::BufferUsages::STORAGE });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &id_bytes, usage: wgpu::BufferUsages::STORAGE });
    let nb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &node_bytes, usage: wgpu::BufferUsages::STORAGE });
    let trb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &tri_bytes, usage: wgpu::BufferUsages::STORAGE });
    let ob = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_len as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
    let rb = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: out_len as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let bg_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sparse_capsules_bg"),
        size: wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        bg_tex.as_image_copy(), &bg_bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(tw * 16), rows_per_image: Some(th) },
        wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
    );
    let bg_view = bg_tex.create_view(&Default::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None, layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: cb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: mb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: ib.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: nb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 5, resource: trb.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&bg_view) },
            wgpu::BindGroupEntry { binding: 7, resource: ob.as_entire_binding() },
        ],
    });
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(cfg.width.div_ceil(8), cfg.height.div_ceil(8), 1);
    }
    enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, out_len as u64);
    let data = {
        let _gpu_guard = vulkan_submit_lock();
        queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        rb.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
        device.poll(wgpu::Maintain::Wait);
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let raw = rb.slice(..).get_mapped_range().to_vec();
        rb.unmap();
        raw
    };
    let gpu_ms = gpu_t0.elapsed().as_secs_f64() * 1000.0;
    let mut out = Vec::with_capacity(px_count);
    for c in data.chunks_exact(16) {
        out.push([
            f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
            f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
            f32::from_le_bytes([c[8], c[9], c[10], c[11]]),
            f32::from_le_bytes([c[12], c[13], c[14], c[15]]),
        ]);
    }
    let stats = SparseCapsuleStats {
        tiles_x,
        tiles_y,
        total_tile_refs: total_refs,
        max_tile_refs: max_tile as usize,
        gpu_bytes: cloud.gpu_bytes + meta_bytes.len() + id_bytes.len(),
        bin_ms,
        gpu_ms,
    };
    Ok((out, stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave220_capsules_tile_binning_matches_spheres_and_streaks() {
        // 1. Exact parity with brute-force spheres at shutter_time = 0.0.
        let pairs = vec![
            ([0.0, 0.0, 0.0], [2.0, 0.0, 0.0]),
            ([-0.4, 0.2, -0.3], [0.0, 3.0, 0.0]),
            ([0.5, -0.25, 0.1], [0.0, 0.0, 1.5]),
        ];
        let pt_grid_bytes = GpuVelocityPointCloud::from_raw_points(&pairs, GpuPointBudget::default()).unwrap();
        let cap_cfg = SparseCapsuleRenderConfig {
            width: 128, height: 72,
            cam_pos: [0.0, -3.0, 0.5], cam_target: [0.0, 0.0, 0.0], fov_deg: 45.0,
            radius: 0.18, shutter_time: 0.0, max_capsule_len: 1.5,
            sun_dir: [0.4, -0.7, 0.6], sun_intensity: 1.2, ambient: 0.2,
            base_color: [0.1, 0.4, 0.9], fast_color: [1.0, 0.2, 0.1], speed_scale: 0.4,
            tile_size: 16, max_tile_refs: 100_000,
        };
        let (cap_img0, st0) = render_sparse_point_capsules_gpu(&pt_grid_bytes, &cap_cfg, &[], &[], &[]).unwrap();
        let mut pts_bytes = Vec::with_capacity(pairs.len() * 16);
        for &(p, v) in &pairs {
            let sp = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            for x in [p[0], p[1], p[2], sp] { pts_bytes.extend_from_slice(&x.to_le_bytes()); }
        }
        let sph_cloud = GpuPointCloud { count: pairs.len(), gpu_bytes: pts_bytes.len(), world_min: [-1.0; 3], world_max: [1.0; 3], max_speed: 3.0, has_velocity: true, points_bytes: pts_bytes };
        let sph_cfg = SparsePointRenderConfig {
            width: 128, height: 72,
            cam_pos: [0.0, -3.0, 0.5], cam_target: [0.0, 0.0, 0.0], fov_deg: 45.0,
            radius: 0.18, sun_dir: [0.4, -0.7, 0.6], sun_intensity: 1.2, ambient: 0.2,
            base_color: [0.1, 0.4, 0.9], fast_color: [1.0, 0.2, 0.1], speed_scale: 0.4,
        };
        let sph_img = render_sparse_points_gpu(&sph_cloud, &sph_cfg, &[], &[], &[]).unwrap();
        let mut max_err = 0.0f32;
        for (a, b) in cap_img0.iter().zip(sph_img.iter()) {
            for k in 0..4 { max_err = max_err.max((a[k] - b[k]).abs()); }
        }
        assert!(max_err < 1e-5, "shutter=0 capsules must match brute-force spheres: max_err={max_err}");
        assert!(st0.total_tile_refs > 0 && st0.tiles_x == 8 && st0.tiles_y == 5);

        // 2. Velocity-aligned streak elongates hit coverage cleanly.
        let mut cap_cfg_s = cap_cfg.clone();
        cap_cfg_s.shutter_time = 0.45;
        let (cap_img1, _) = render_sparse_point_capsules_gpu(&pt_grid_bytes, &cap_cfg_s, &[], &[], &[]).unwrap();
        let h0 = cap_img0.iter().filter(|px| px[3] > 0.5).count();
        let h1 = cap_img1.iter().filter(|px| px[3] > 0.5).count();
        assert!(h1 > h0 * 2, "velocity streaks must substantially widen coverage: h0={h0}, h1={h1}");

        // 3. 16 384-particle tiled RX 6600 stress & benchmark.
        let n = 16_384usize;
        let mut cloud_big = Vec::with_capacity(n);
        for i in 0..n {
            let fx = (i % 128) as f32 / 127.0 * 6.0 - 3.0;
            let fz = (i / 128) as f32 / 127.0 * 4.0 - 2.0;
            let fy = (((i as u32).wrapping_mul(2654435761u32)) % 1000) as f32 / 1000.0 * 1.5 - 0.75;
            cloud_big.push(([fx, fy, fz], [0.8, 0.0, 0.4]));
        }
        let big = GpuVelocityPointCloud::from_raw_points(&cloud_big, GpuPointBudget::default()).unwrap();
        let big_cfg = SparseCapsuleRenderConfig {
            width: 512, height: 288,
            cam_pos: [0.0, -7.5, 0.5], cam_target: [0.0, 0.0, 0.0], fov_deg: 45.0,
            radius: 0.03, shutter_time: 0.05, max_capsule_len: 0.25,
            sun_dir: [0.4, -0.7, 0.6], sun_intensity: 1.2, ambient: 0.2,
            base_color: [0.1, 0.45, 0.95], fast_color: [1.0, 0.25, 0.1], speed_scale: 0.8,
            tile_size: 16, max_tile_refs: 2_000_000,
        };
        let (img_big, st_big) = render_sparse_point_capsules_gpu(&big, &big_cfg, &[], &[], &[]).unwrap();
        let hits_big = img_big.iter().filter(|px| px[3] > 0.5).count();
        assert!(hits_big > 500, "16k particle field must render visible pixels: {hits_big}");
        // Budget rejection test.
        let mut tiny = big_cfg;
        tiny.max_tile_refs = 10;
        assert!(render_sparse_point_capsules_gpu(&big, &tiny, &[], &[], &[]).is_err());
        println!(
            "W220 RX6600: max_err_vs_sph={max_err:.2e} hits={h0}->{h1} | 16384pts 512x288: bin={:.2}ms gpu={:.2}ms refs={} max_tile={} vram={}B hits={hits_big}",
            st_big.bin_ms, st_big.gpu_ms, st_big.total_tile_refs, st_big.max_tile_refs, st_big.gpu_bytes
        );
    }
}

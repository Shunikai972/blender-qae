use aether_geometry::Mesh;
use aether_render::gpu::pathtrace::{bilateral_denoise_rgba8, render_gpu_pathtrace, GpuPathTraceConfig, GpuPathTraceObject};
use std::time::Instant;

fn mean_rgb(buf: &[u8], w: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> [f64; 3] {
    let mut sum = [0.0f64; 3];
    let mut n = 0.0f64;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * w + x) * 4;
            for c in 0..3 { sum[c] += buf[i + c] as f64 / 255.0; }
            n += 1.0;
        }
    }
    [sum[0] / n, sum[1] / n, sum[2] / n]
}

fn neighbor_diff(buf: &[u8], w: usize, h: usize) -> f64 {
    let mut acc = 0.0f64;
    let mut n = 0.0f64;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = (y * w + x) * 4;
            let j = (y * w + x + 1) * 4;
            for c in 0..3 { acc += (buf[i + c] as f64 - buf[j + c] as f64).abs() / 255.0; }
            n += 3.0;
        }
    }
    acc / n
}

fn main() {
    let mut cube = Mesh::create_box("Cube", [1.0, 1.0, 1.0]);
    for v in &mut cube.vertices { v[2] += 0.5; }
    let mut floor = Mesh::create_box("Floor", [10.0, 10.0, 0.2]);
    for v in &mut floor.vertices { v[2] -= 0.1; }
    let objs = [
        GpuPathTraceObject { mesh: &cube, albedo: [0.85, 0.18, 0.15], roughness: 0.85, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &floor, albedo: [0.65, 0.65, 0.65], roughness: 0.85, metallic: 0.0, emission: 0.0 },
    ];
    let w = 128u32;
    let h = 96u32;
    let base = GpuPathTraceConfig {
        width: w, height: h, samples_per_pixel: 32, max_bounces: 4, seed: 117,
        cam_pos: [3.2, -3.2, 2.2], cam_target: [0.0, 0.0, 0.45], fov_deg: 45.0,
        aperture: 0.0, focus_dist: 4.8, sun_dir: [0.85, 0.15, 0.55], sun_intensity: 2.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.6, 0.72, 0.9], use_aces: false,
    };
    let t0 = Instant::now();
    let img32 = render_gpu_pathtrace(&objs, &base).unwrap();
    let ms32 = t0.elapsed().as_secs_f64() * 1000.0;

    let mut cfg1 = base.clone(); cfg1.samples_per_pixel = 1;
    let img1 = render_gpu_pathtrace(&objs, &cfg1).unwrap();
    let denoised1 = bilateral_denoise_rgba8(w, h, &img1, 1.3, 0.18);

    let mut cfg_dof = base.clone(); cfg_dof.aperture = 0.35;
    let img_dof = render_gpu_pathtrace(&objs, &cfg_dof).unwrap();

    let mut cfg_mb = base.clone(); cfg_mb.cam_pos_end = Some([3.9, -2.5, 2.2]);
    let img_mb = render_gpu_pathtrace(&objs, &cfg_mb).unwrap();

    let mut cfg_fog = base.clone(); cfg_fog.fog_density = 0.18;
    let img_fog = render_gpu_pathtrace(&objs, &cfg_fog).unwrap();

    let ws = w as usize;
    let hs = h as usize;
    // Project exact world points through the same pinhole camera so lit/shadow regions hit the floor.
    let project = |pt: [f64; 3]| -> (usize, usize) {
        let cp = [3.2f64, -3.2, 2.2];
        let tgt = [0.0f64, 0.0, 0.45];
        let norm = |v: [f64; 3]| { let l = (v[0]*v[0]+v[1]*v[1]+v[2]*v[2]).sqrt(); [v[0]/l, v[1]/l, v[2]/l] };
        let cross = |a: [f64; 3], b: [f64; 3]| [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]];
        let dot = |a: [f64; 3], b: [f64; 3]| a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
        let fwd = norm([tgt[0]-cp[0], tgt[1]-cp[1], tgt[2]-cp[2]]);
        let right = norm(cross(fwd, [0.0, 0.0, 1.0]));
        let up = norm(cross(right, fwd));
        let d = [pt[0]-cp[0], pt[1]-cp[1], pt[2]-cp[2]];
        let z = dot(d, fwd);
        let tan_h = (45.0f64.to_radians() * 0.5).tan();
        let aspect = w as f64 / h as f64;
        let ndc_x = dot(d, right) / (z * tan_h * aspect);
        let ndc_y = dot(d, up) / (z * tan_h);
        let px = ((ndc_x * 0.5 + 0.5) * w as f64).round().clamp(3.0, (w - 4) as f64) as usize;
        let py = ((0.5 - ndc_y * 0.5) * h as f64).round().clamp(3.0, (h - 4) as f64) as usize;
        (px, py)
    };
    let (cx, cy) = project([0.3, -0.5, 0.5]);
    let (lx, ly) = project([1.4, -1.0, 0.0]);
    let (sx, sy) = project([-1.35, -0.25, 0.0]);
    let cube_rgb = mean_rgb(&img32, ws, cx - 2, cy - 2, cx + 3, cy + 3);
    let floor_lit = mean_rgb(&img32, ws, lx - 3, ly - 3, lx + 4, ly + 4);
    let floor_shadow = mean_rgb(&img32, ws, sx - 2, sy - 2, sx + 3, sy + 3);
    let noise1 = neighbor_diff(&img1, ws, hs);
    let noise_d = neighbor_diff(&denoised1, ws, hs);
    let noise32 = neighbor_diff(&img32, ws, hs);
    let diff_dof = img32.iter().zip(&img_dof).map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs() as f64).sum::<f64>() / (img32.len() as f64 * 255.0);
    let diff_mb = img32.iter().zip(&img_mb).map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs() as f64).sum::<f64>() / (img32.len() as f64 * 255.0);
    let diff_fog = img32.iter().zip(&img_fog).map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs() as f64).sum::<f64>() / (img32.len() as f64 * 255.0);

    println!(
        "{{\"ms32\":{:.2},\"cube_rgb\":[{:.5},{:.5},{:.5}],\"floor_lit\":[{:.5},{:.5},{:.5}],\"floor_shadow\":[{:.5},{:.5},{:.5}],\"noise1\":{:.5},\"noise_denoised1\":{:.5},\"noise32\":{:.5},\"diff_dof\":{:.5},\"diff_mb\":{:.5},\"diff_fog\":{:.5}}}",
        ms32,
        cube_rgb[0], cube_rgb[1], cube_rgb[2],
        floor_lit[0], floor_lit[1], floor_lit[2],
        floor_shadow[0], floor_shadow[1], floor_shadow[2],
        noise1, noise_d, noise32, diff_dof, diff_mb, diff_fog
    );
}

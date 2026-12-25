use aether_geometry::Mesh;
use aether_render::gpu::pathtrace::{render_gpu_pathtrace, GpuPathTraceConfig, GpuPathTraceObject};
use std::time::Instant;

fn main() {
    // 200 instanced cubes -> 2,400 triangles + floor (2,412 tris)
    let mut cubes = Vec::with_capacity(200);
    for iy in 0..10 {
        for ix in 0..20 {
            let mut m = Mesh::create_box("C", [0.35, 0.35, 0.35 + ((ix + iy) % 4) as f64 * 0.15]);
            for v in &mut m.vertices {
                v[0] += (ix as f64 - 9.5) * 0.65;
                v[1] += (iy as f64 - 4.5) * 0.65;
                v[2] += 0.2;
            }
            cubes.push(m);
        }
    }
    let mut floor = Mesh::create_box("Floor", [18.0, 12.0, 0.2]);
    for v in &mut floor.vertices { v[2] -= 0.1; }

    let mut objs: Vec<GpuPathTraceObject<'_>> = cubes.iter().enumerate().map(|(i, m)| {
        GpuPathTraceObject {
            mesh: m,
            albedo: [0.25 + (i % 5) as f32 * 0.15, 0.45, 0.8 - (i % 4) as f32 * 0.15],
            roughness: 0.4,
            metallic: if i % 3 == 0 { 0.7 } else { 0.0 },
            emission: 0.0,
        }
    }).collect();
    objs.push(GpuPathTraceObject { mesh: &floor, albedo: [0.6, 0.6, 0.6], roughness: 0.85, metallic: 0.0, emission: 0.0 });

    let cfg = GpuPathTraceConfig {
        width: 256, height: 192, samples_per_pixel: 16, max_bounces: 4, seed: 120,
        cam_pos: [6.0, -8.0, 4.5], cam_target: [0.0, 0.0, 0.3], fov_deg: 48.0,
        aperture: 0.05, focus_dist: 10.0, sun_dir: [0.7, -0.3, 0.7], sun_intensity: 3.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.6, 0.7, 0.9], use_aces: true,
    };
    let t0 = Instant::now();
    let img = render_gpu_pathtrace(&objs, &cfg).unwrap();
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    let non_black = img.chunks_exact(4).filter(|p| p[0] > 0 || p[1] > 0 || p[2] > 0).count();
    let tris: usize = objs.iter().map(|o| o.mesh.triangulate().triangles.len()).sum();
    println!("{{\"tris\":{tris},\"res\":\"256x192\",\"spp\":16,\"bounces\":4,\"ms\":{ms:.2},\"non_black\":{non_black},\"pixels\":{}}}", 256 * 192);
}

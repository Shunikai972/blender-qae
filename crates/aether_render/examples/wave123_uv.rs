use aether_geometry::{Face, Mesh, UvLayer};
use aether_render::gpu::pathtrace::{render_gpu_pathtrace_full, GpuPathTraceConfig, GpuPathTraceObject, GpuTexture};

fn px_rgb(buf: &[u8], w: usize, x: usize, y: usize) -> [f32; 3] {
    let i = (y * w + x) * 4;
    [buf[i] as f32 / 255.0, buf[i + 1] as f32 / 255.0, buf[i + 2] as f32 / 255.0]
}

fn main() {
    // 2x2 flat UV quad on XY plane z=0 covering [-1..1, -1..1].
    let mut quad = Mesh::new(
        "UvQuad",
        vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    quad.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
    });
    // Top-down 2x2 RGBA8 texture: row 0 (top, v>0.5) = [Red, Green]; row 1 (bottom, v<0.5) = [Blue, Yellow].
    let rgba8: [u8; 16] = [
        235, 30, 30, 255,   30, 225, 30, 255,
        30, 40, 235, 255,   235, 220, 30, 255,
    ];
    let tex = GpuTexture { width: 2, height: 2, rgba8: &rgba8 };
    let objs = [GpuPathTraceObject {
        mesh: &quad, albedo: [1.0, 1.0, 1.0], roughness: 0.9, metallic: 0.0, emission: 0.0,
    }];
    let cfg = GpuPathTraceConfig {
        width: 64, height: 64, samples_per_pixel: 16, max_bounces: 2, seed: 123,
        cam_pos: [0.0, 0.0, 3.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 40.0,
        aperture: 0.0, focus_dist: 3.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 3.5,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.5; 3], use_aces: false,
    };
    let img = render_gpu_pathtrace_full(&objs, &cfg, None, Some(&tex)).unwrap();
    // Image row 0 = top (+Y = v>0.5), row 63 = bottom (-Y = v<0.5).
    println!(
        "{{\"tl\":{:?},\"tr\":{:?},\"bl\":{:?},\"br\":{:?}}}",
        px_rgb(&img, 64, 18, 18),
        px_rgb(&img, 64, 46, 18),
        px_rgb(&img, 64, 18, 46),
        px_rgb(&img, 64, 46, 46),
    );
}

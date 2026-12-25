//! Pure-Rust CPU Workbench wireframe & edge-overlay rasterizer modeled on `source/blender/draw/`.
//! Zero GPU/C dependency (note: native Vulkan/GLSL DRW remains `BLOCKED` locally without `glslc`/`MSVC`).

use crate::Camera;
use aether_geometry::Mesh;

fn put_pixel(buf: &mut [u8], w: usize, h: usize, x: i32, y: i32, rgba: [u8; 4]) {
    if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
        let i = ((y as usize) * w + (x as usize)) * 4;
        if i + 4 <= buf.len() {
            buf[i..i + 4].copy_from_slice(&rgba);
        }
    }
}

fn draw_line(buf: &mut [u8], w: usize, h: usize, x0: i32, y0: i32, x1: i32, y1: i32, rgba: [u8; 4]) {
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let mut cx = x0;
    let mut cy = y0;
    loop {
        put_pixel(buf, w, h, cx, cy, rgba);
        if cx == x1 && cy == y1 { break; }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            cx += sx;
        }
        if e2 <= dx {
            err += dx;
            cy += sy;
        }
    }
}

/// Rasterize wireframe edges of `meshes` into an RGBA8 framebuffer using `Camera::project_world_point`.
pub fn draw_workbench_wireframe(
    meshes: &[&Mesh],
    camera: &Camera,
    width: u32,
    height: u32,
    bg_rgba: [u8; 4],
    wire_rgba: [u8; 4],
) -> (Vec<u8>, usize) {
    let w = width as usize;
    let h = height as usize;
    let mut buf = vec![0u8; w * h * 4];
    for px in buf.chunks_exact_mut(4) {
        px.copy_from_slice(&bg_rgba);
    }
    let mut edges_drawn = 0usize;
    for m in meshes {
        for &[a, b] in &m.edges {
            let Some(pa) = camera.project_world_point(m.vertices[a as usize], width, height) else { continue };
            let Some(pb) = camera.project_world_point(m.vertices[b as usize], width, height) else { continue };
            draw_line(&mut buf, w, h, pa[0].round() as i32, pa[1].round() as i32, pb[0].round() as i32, pb[1].round() as i32, wire_rgba);
            edges_drawn += 1;
        }
    }
    (buf, edges_drawn)
}

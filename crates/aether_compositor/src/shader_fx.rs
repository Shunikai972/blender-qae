//! Grease Pencil / 2D `ShaderFX` stack modeled on `source/blender/shader_fx/`.
use crate::ImageBuffer;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ShaderFxKind {
    Blur { radius: usize },
    Colorize { tint: [f32; 3], factor: f32 },
    Pixelate { block_size: usize },
    Rim { offset_x: i32, offset_y: i32, color: [f32; 3] },
    Shadow { offset_x: i32, offset_y: i32, color: [f32; 3], opacity: f32 },
    Glow { threshold: f32, intensity: f32 },
    WaveDistort { amplitude: f32, period: f32 },
}

pub fn apply_shader_fx(src: &ImageBuffer, fx: &ShaderFxKind) -> ImageBuffer {
    let w = src.width as usize;
    let h = src.height as usize;
    let mut out = src.clone();
    if w == 0 || h == 0 || src.pixels.len() != w * h {
        return out;
    }
    match *fx {
        ShaderFxKind::Blur { radius } => {
            let r = radius.min(16) as i32;
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let mut acc = [0.0f32; 4];
                    let mut n = 0.0f32;
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let sx = (x + dx).clamp(0, w as i32 - 1) as usize;
                            let sy = (y + dy).clamp(0, h as i32 - 1) as usize;
                            let p = src.pixels[sy * w + sx];
                            for c in 0..4 { acc[c] += p[c]; }
                            n += 1.0;
                        }
                    }
                    out.pixels[y as usize * w + x as usize] = acc.map(|v| v / n.max(1.0));
                }
            }
        }
        ShaderFxKind::Colorize { tint, factor } => {
            let f = factor.clamp(0.0, 1.0);
            for p in &mut out.pixels {
                let l = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                for c in 0..3 { p[c] = p[c] * (1.0 - f) + l * tint[c] * f; }
            }
        }
        ShaderFxKind::Pixelate { block_size } => {
            let b = block_size.max(1);
            for y in 0..h {
                for x in 0..w {
                    let sx = (x / b) * b;
                    let sy = (y / b) * b;
                    out.pixels[y * w + x] = src.pixels[sy * w + sx];
                }
            }
        }
        ShaderFxKind::Rim { offset_x, offset_y, color } => {
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let i = y as usize * w + x as usize;
                    let sx = x - offset_x;
                    let sy = y - offset_y;
                    let shift_a = if sx >= 0 && sx < w as i32 && sy >= 0 && sy < h as i32 {
                        src.pixels[sy as usize * w + sx as usize][3]
                    } else {
                        0.0
                    };
                    let mask = (src.pixels[i][3] * (1.0 - shift_a)).clamp(0.0, 1.0);
                    let edge_halo = (shift_a * (1.0 - src.pixels[i][3])).clamp(0.0, 1.0);
                    for c in 0..3 { out.pixels[i][c] += color[c] * (mask + edge_halo); }
                    out.pixels[i][3] = (src.pixels[i][3] + edge_halo).clamp(0.0, 1.0);
                }
            }
        }
        ShaderFxKind::Shadow { offset_x, offset_y, color, opacity } => {
            let op = opacity.clamp(0.0, 1.0);
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let i = y as usize * w + x as usize;
                    let sx = x - offset_x;
                    let sy = y - offset_y;
                    if src.pixels[i][3] < 0.99 && sx >= 0 && sx < w as i32 && sy >= 0 && sy < h as i32 {
                        let sa = src.pixels[sy as usize * w + sx as usize][3] * op;
                        let bg = 1.0 - src.pixels[i][3];
                        for c in 0..3 { out.pixels[i][c] += color[c] * sa * bg; }
                        out.pixels[i][3] = (src.pixels[i][3] + sa * bg).clamp(0.0, 1.0);
                    }
                }
            }
        }
        ShaderFxKind::Glow { threshold, intensity } => {
            for p in &mut out.pixels {
                let l = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                if l > threshold {
                    let boost = (l - threshold) * intensity;
                    for c in 0..3 { p[c] += p[c] * boost; }
                }
            }
        }
        ShaderFxKind::WaveDistort { amplitude, period } => {
            let per = period.max(1e-3);
            for y in 0..h {
                let shift = (amplitude * (y as f32 * std::f32::consts::TAU / per).sin()).round() as i32;
                for x in 0..w {
                    let sx = (x as i32 + shift).clamp(0, w as i32 - 1) as usize;
                    out.pixels[y * w + x] = src.pixels[y * w + sx];
                }
            }
        }
    }
    out
}

pub fn apply_shader_fx_stack(src: &ImageBuffer, ops: &[ShaderFxKind]) -> ImageBuffer {
    let mut cur = src.clone();
    for op in ops {
        cur = apply_shader_fx(&cur, op);
    }
    cur
}

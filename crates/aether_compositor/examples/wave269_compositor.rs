#![forbid(unsafe_code)]
//! Wave 269 differential compositor runner (`Despeckle`, `AlphaCrop`, `DilateErode`, `Translate`, `Normal`).
use aether_compositor::blender_ops_w266::blender_rgb_to_bw;
use aether_compositor::blender_ops_w269::{
    blender_alpha_crop, blender_despeckle, blender_dilate_erode_step, blender_normal,
    blender_translate_nearest, ExtensionMode,
};
use aether_compositor::ImageBuffer;

fn print_buf(buf: &ImageBuffer) {
    print!("[");
    for (i, p) in buf.pixels.iter().enumerate() {
        if i > 0 {
            print!(",");
        }
        print!("[{},{},{},{}]", p[0], p[1], p[2], p[3]);
    }
    print!("]");
}

fn main() {
    let bg = ImageBuffer {
        width: 4,
        height: 4,
        pixels: vec![
            [0.1, 0.2, 0.3, 1.0], [0.4, 0.5, 0.6, 0.75], [0.7, 0.8, 0.9, 0.5], [1.0, 0.25, 0.125, 1.0],
            [0.2, 0.9, 0.1, 0.5], [0.95, 0.1, 0.9, 1.0], [0.05, 0.3, 0.7, 0.25],[0.6, 0.6, 0.6, 1.0],
            [0.0, 0.0, 0.0, 0.0], [0.3, 0.7, 0.5, 0.75], [0.9, 0.4, 0.2, 1.0], [0.15, 0.85, 0.35, 0.5],
            [0.5, 0.25, 0.75, 1.0],[0.25, 0.5, 0.1, 0.25],[0.75, 0.75, 0.2, 1.0],[0.125, 0.375, 0.625, 0.75],
        ],
    };
    let n = blender_normal([3.0, -4.0, 12.0]);
    let norm_buf = ImageBuffer::solid(4, 4, [n[0], n[1], n[2], 1.0]);
    let lum_bg = blender_rgb_to_bw(&bg).unwrap();
    let entries: Vec<(&str, ImageBuffer)> = vec![
        ("despeckle", blender_despeckle(&bg, 0.75, 0.2, 0.3).unwrap()),
        ("alpha_crop", blender_alpha_crop(&bg, 1, 1, 2, 2).unwrap()),
        ("dilate_1", blender_dilate_erode_step(&lum_bg, 1).unwrap()),
        ("erode_1", blender_dilate_erode_step(&lum_bg, -1).unwrap()),
        ("translate_clip", blender_translate_nearest(&bg, 1, -1, ExtensionMode::Clip, ExtensionMode::Clip).unwrap()),
        ("translate_repeat", blender_translate_nearest(&bg, 1, 2, ExtensionMode::Repeat, ExtensionMode::Repeat).unwrap()),
        ("translate_extend", blender_translate_nearest(&bg, -1, 1, ExtensionMode::Extend, ExtensionMode::Extend).unwrap()),
        ("normal_const", norm_buf),
    ];
    print!("{{");
    for (i, (k, buf)) in entries.iter().enumerate() {
        if i > 0 {
            print!(",");
        }
        print!("\"{k}\":");
        print_buf(buf);
    }
    println!("}}");
}

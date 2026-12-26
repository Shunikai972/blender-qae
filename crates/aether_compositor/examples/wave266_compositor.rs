#![forbid(unsafe_code)]
//! Wave 266 differential compositor runner against real Blender 5.2.2 LTS compositor graphs.
use aether_compositor::blender_ops_w266::{
    blender_color_balance_cdl, blender_color_balance_lgg, blender_flip, blender_gamma,
    blender_hue_sat, blender_posterize, blender_rgb_to_bw,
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
            [0.125, 0.25, 0.375, 1.0],
            [0.5, 0.75, 1.5, 0.75],
            [0.0625, 0.125, 0.0, 0.25],
            [0.0, 0.0, 0.0, 0.0],
            [0.25, 0.5, 0.75, 1.0],
            [1.5, 2.0, 0.125, 0.5],
            [0.125, 0.25, 0.375, 0.5],
            [0.5, 0.5, 0.5, 1.0],
            [0.8, 0.2, 0.4, 0.25],
            [0.3, 0.9, 0.1, 0.75],
            [0.05, 0.4, 0.6, 0.125],
            [0.9, 0.8, 0.2, 0.0],
            [0.375, 0.75, 0.2, 1.0],
            [0.75, 0.125, 0.25, 0.5],
            [0.125, 0.125, 0.0625, 0.5],
            [0.5, 0.625, 0.375, 1.0],
        ],
    };
    let entries: Vec<(&str, ImageBuffer)> = vec![
        ("hue_sat_shift", blender_hue_sat(&bg, 0.625, 0.75, 1.25, 0.8).unwrap()),
        ("hue_sat_identity", blender_hue_sat(&bg, 0.5, 1.0, 1.0, 1.0).unwrap()),
        ("gamma_22", blender_gamma(&bg, 2.2).unwrap()),
        ("gamma_05", blender_gamma(&bg, 0.5).unwrap()),
        (
            "cb_lgg",
            blender_color_balance_lgg(
                &bg,
                0.75,
                1.0,
                [0.95, 1.0, 1.05],
                1.0,
                [1.1, 1.0, 0.9],
                1.0,
                [1.05, 0.95, 1.15],
            )
            .unwrap(),
        ),
        (
            "cb_cdl",
            blender_color_balance_cdl(
                &bg,
                0.85,
                0.0,
                [0.05, -0.02, 0.03],
                1.0,
                [1.1, 0.95, 1.2],
                1.0,
                [1.05, 0.9, 1.1],
            )
            .unwrap(),
        ),
        ("posterize_5", blender_posterize(&bg, 5.0).unwrap()),
        ("rgb_to_bw", blender_rgb_to_bw(&bg).unwrap()),
        ("flip_xy", blender_flip(&bg, true, true).unwrap()),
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

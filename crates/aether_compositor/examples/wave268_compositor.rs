#![forbid(unsafe_code)]
//! Wave 268 differential compositor runner (`ColorCorrection` + all 8 `Filter` kernels).
use aether_compositor::blender_ops_w268::{
    blender_color_correction, blender_filter, CcZone, ColorCorrectionParams, FilterMethod,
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
            [0.2, 0.9, 0.1, 0.5], [0.8, 0.1, 0.4, 1.0],  [0.05, 0.3, 0.7, 0.25],[0.6, 0.6, 0.6, 1.0],
            [0.0, 0.0, 0.0, 0.0], [0.3, 0.7, 0.5, 0.75], [0.9, 0.4, 0.2, 1.0], [0.15, 0.85, 0.35, 0.5],
            [0.5, 0.25, 0.75, 1.0],[0.25, 0.5, 0.1, 0.25],[0.75, 0.75, 0.2, 1.0],[0.125, 0.375, 0.625, 0.75],
        ],
    };
    let cc = ColorCorrectionParams {
        mask: 0.85,
        master: CcZone { saturation: 1.1, contrast: 1.05, gamma: 0.95, gain: 1.02, offset: 0.01 },
        highlights: CcZone { saturation: 0.9, contrast: 1.1, gamma: 1.05, gain: 1.1, offset: 0.02 },
        midtones: CcZone { saturation: 1.2, contrast: 0.95, gamma: 1.1, gain: 0.95, offset: -0.01 },
        shadows: CcZone { saturation: 0.8, contrast: 1.0, gamma: 0.9, gain: 1.05, offset: 0.03 },
        midtones_start: 0.25,
        midtones_end: 0.65,
        apply_rgb: [true, true, false],
    };
    let entries: Vec<(&str, ImageBuffer)> = vec![
        ("color_correction", blender_color_correction(&bg, cc).unwrap()),
        ("filter_soft", blender_filter(&bg, FilterMethod::Soft, 0.8).unwrap()),
        ("filter_sharp_box", blender_filter(&bg, FilterMethod::SharpBox, 0.6).unwrap()),
        ("filter_sharp_diamond", blender_filter(&bg, FilterMethod::SharpDiamond, 0.7).unwrap()),
        ("filter_laplace", blender_filter(&bg, FilterMethod::Laplace, 0.9).unwrap()),
        ("filter_sobel", blender_filter(&bg, FilterMethod::Sobel, 1.0).unwrap()),
        ("filter_prewitt", blender_filter(&bg, FilterMethod::Prewitt, 0.75).unwrap()),
        ("filter_kirsch", blender_filter(&bg, FilterMethod::Kirsch, 0.5).unwrap()),
        ("filter_shadow", blender_filter(&bg, FilterMethod::Shadow, 0.65).unwrap()),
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

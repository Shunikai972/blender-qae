#![forbid(unsafe_code)]
//! Wave 271 Lot A differential compositor runner:
//! `Blur` (Flat/Tent/Gauss/FastGauss), `Convolve` (float norm/unnorm, color), `Bilateralblur`,
//! `MaskToSDF`, `Zcombine` (non-AA image + depth).
use aether_compositor::blender_ops_w271_a::{
    blender_bilateral_blur, blender_blur, blender_convolve_color, blender_convolve_float,
    blender_mask_to_sdf, blender_z_combine_simple, BlurType,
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
    let fg = ImageBuffer {
        width: 4,
        height: 4,
        pixels: vec![
            [0.8, 0.1, 0.2, 0.5], [0.2, 0.7, 0.4, 1.0], [0.6, 0.3, 0.9, 0.25], [0.1, 0.9, 0.8, 0.75],
            [0.5, 0.5, 0.1, 0.0], [0.3, 0.2, 0.8, 0.6], [0.9, 0.8, 0.1, 0.9],  [0.4, 0.1, 0.5, 0.4],
            [0.7, 0.6, 0.3, 0.8], [0.15, 0.25, 0.95, 0.3], [0.25, 0.95, 0.45, 0.7], [0.85, 0.35, 0.65, 1.0],
            [0.05, 0.4, 0.9, 0.5], [0.65, 0.15, 0.35, 0.85], [0.35, 0.85, 0.75, 0.2], [0.95, 0.55, 0.15, 0.6],
        ],
    };
    let kern_f = vec![
        0.5, 1.0, 2.0,
        0.0, 1.5, -0.5,
        0.25, 0.75, 1.25,
    ];
    let kern_c = ImageBuffer {
        width: 3,
        height: 3,
        pixels: vec![
            [0.2, 0.0, 0.5, 1.0], [0.4, 0.3, 0.1, 0.0], [0.1, 0.8, 0.2, 0.5],
            [0.0, 0.5, 0.9, 0.25], [1.0, 1.0, 1.0, 1.0], [0.3, 0.2, 0.4, 0.75],
            [0.6, 0.1, 0.0, 0.5], [0.5, 0.7, 0.3, 0.25], [0.25, 0.25, 0.75, 1.0],
        ],
    };
    let mask_bool = vec![
        true,  true,  true,  false,
        true,  true,  true,  false,
        true,  true,  false, false,
        false, false, false, false,
    ];
    let depth_a: Vec<f32> = vec![
        1.0, 5.0, 2.0, 3.0,
        4.0, 1.5, 6.0, 2.5,
        3.5, 0.5, 7.0, 8.0,
        2.0, 4.0, 1.0, 9.0,
    ];
    let depth_b: Vec<f32> = vec![
        2.0, 4.0, 2.0, 1.0,
        3.0, 2.5, 5.0, 3.5,
        1.5, 1.0, 6.0, 8.0,
        3.0, 2.0, 2.0, 5.0,
    ];

    let (sdf, _) = blender_mask_to_sdf(&mask_bool, 4, 4).unwrap();
    let (zc_no_a, zc_d) = blender_z_combine_simple(&bg, &depth_a, &fg, &depth_b, false).unwrap();
    let (zc_use_a, _) = blender_z_combine_simple(&bg, &depth_a, &fg, &depth_b, true).unwrap();

    let entries: Vec<(&str, ImageBuffer)> = vec![
        ("blur_flat_sep", blender_blur(&bg, 1.5, 2.0, BlurType::Flat, false, true).unwrap()),
        ("blur_flat_2d", blender_blur(&bg, 1.5, 2.0, BlurType::Flat, false, false).unwrap()),
        ("blur_tent_sep", blender_blur(&bg, 2.0, 1.5, BlurType::Tent, false, true).unwrap()),
        ("blur_tent_2d", blender_blur(&bg, 2.0, 1.5, BlurType::Tent, false, false).unwrap()),
        ("blur_quad_2d", blender_blur(&bg, 2.0, 2.0, BlurType::Quadratic, false, false).unwrap()),
        ("blur_cubic_sep", blender_blur(&bg, 2.0, 1.5, BlurType::Cubic, false, true).unwrap()),
        ("blur_gauss", blender_blur(&bg, 2.0, 3.0, BlurType::Gauss, false, true).unwrap()),
        ("blur_fast_gauss_small", blender_blur(&bg, 2.0, 3.0, BlurType::FastGauss, false, true).unwrap()),
        ("blur_fast_gauss_deriche", blender_blur(&bg, 12.0, 9.0, BlurType::FastGauss, false, true).unwrap()),
        ("blur_fast_gauss_van_vliet", blender_blur(&bg, 99.0, 102.0, BlurType::FastGauss, false, true).unwrap()),
        ("convolve_float_norm", blender_convolve_float(&bg, 3, 3, &kern_f, true).unwrap()),
        ("convolve_float_unnorm", blender_convolve_float(&bg, 3, 3, &kern_f, false).unwrap()),
        ("convolve_color_norm", blender_convolve_color(&bg, &kern_c, true).unwrap()),
        ("bilateral_blur", blender_bilateral_blur(&bg, &fg, 1, 0.35).unwrap()),
        ("mask_to_sdf", sdf),
        ("z_combine_no_alpha", zc_no_a),
        ("z_combine_use_alpha", zc_use_a),
        ("z_combine_depth", zc_d),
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

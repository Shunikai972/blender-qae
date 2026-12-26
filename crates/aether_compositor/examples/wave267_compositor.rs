#![forbid(unsafe_code)]
//! Wave 267 differential compositor runner against real Blender 5.2.2 LTS compositor graphs.
use aether_compositor::blender_ops_w267::{
    blender_box_mask, blender_combine_color, blender_ellipse_mask, blender_luma_matte,
    blender_pixelate, blender_separate_color_channel, blender_split, blender_switch, MaskOp,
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
    let fg = ImageBuffer::solid(4, 4, [0.9, 0.1, 0.2, 1.0]);
    let zero_mask = ImageBuffer::solid(4, 4, [0.0, 0.0, 0.0, 1.0]);
    let sep_g = blender_separate_color_channel(&bg, 1).unwrap();
    let sep_b = blender_separate_color_channel(&bg, 2).unwrap();
    let sep_r = blender_separate_color_channel(&bg, 0).unwrap();
    let sep_a = blender_separate_color_channel(&bg, 3).unwrap();
    let comb = blender_combine_color(&sep_b, &sep_r, &sep_g, &sep_a).unwrap();
    let (lm_img, lm_matte) = blender_luma_matte(&bg, 0.2, 0.7).unwrap();

    let entries: Vec<(&str, ImageBuffer)> = vec![
        ("sep_green", sep_g),
        ("combine_brga", comb),
        ("switch_on", blender_switch(true, &bg, &fg).unwrap()),
        ("switch_off", blender_switch(false, &bg, &fg).unwrap()),
        ("pixelate_2", blender_pixelate(&bg, 2).unwrap()),
        ("pixelate_3", blender_pixelate(&bg, 3).unwrap()),
        ("box_mask_add", blender_box_mask(&zero_mask, MaskOp::Add, 0.75, [0.5, 0.5], [0.8, 0.8], 0.2).unwrap()),
        ("ellipse_mask_add", blender_ellipse_mask(&zero_mask, MaskOp::Add, 0.8, [0.5, 0.5], [0.9, 0.9], 0.0).unwrap()),
        ("split_rot", blender_split(&bg, &fg, [0.5, 0.5], 0.35).unwrap()),
        ("luma_matte_img", lm_img),
        ("luma_matte_mask", lm_matte),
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

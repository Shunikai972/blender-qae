#![forbid(unsafe_code)]
//! Wave 271 Lot B differential compositor runner:
//! `ChannelMatte` (RGB/HSV/YUV/YCC, Max/Single), `ChromaMatte`, `ColorMatte`,
//! `ColorSpill` (Average/Single + SpillStrength), `DiffMatte`, `DistanceMatte` (RGB/YCC),
//! `Normalize`, `ConvertColorSpace` (Linear Rec.709 <-> sRGB), `ConvertToDisplay` (Standard sRGB).
use aether_compositor::blender_ops_w271_b::{
    blender_channel_matte, blender_chroma_matte, blender_color_matte, blender_color_spill,
    blender_convert_color_space_srgb, blender_convert_to_display_standard_srgb, blender_diff_matte,
    blender_distance_matte, blender_normalize, ChannelMatteLimit, ChannelMatteSpace,
    DistanceMatteSpace, SpillLimitMethod,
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
    let norm_vals = vec![
        -15000.0, 1.0, 2.5, 4.0,
        0.5, 3.0, 8.0, 12000.0,
        -2.0, 5.0, 6.0, 7.0,
        0.0, 1.5, 9.0, 10.0,
    ];
    let key = [0.2, 0.85, 0.15, 1.0];
    let (ch_rgb_img, ch_rgb_mat) = blender_channel_matte(&bg, 0.2, 0.8, ChannelMatteSpace::Rgb, 1, ChannelMatteLimit::Max, 0).unwrap();
    let (_, ch_hsv_mat) = blender_channel_matte(&bg, 0.1, 0.9, ChannelMatteSpace::Hsv, 0, ChannelMatteLimit::Single, 1).unwrap();
    let (_, ch_yuv_mat) = blender_channel_matte(&bg, 0.3, 0.95, ChannelMatteSpace::Yuv, 2, ChannelMatteLimit::Max, 1).unwrap();
    let (_, ch_ycc_mat) = blender_channel_matte(&bg, 0.2, 0.9, ChannelMatteSpace::Ycc, 2, ChannelMatteLimit::Single, 1).unwrap();
    let (chr_img, chr_mat) = blender_chroma_matte(&bg, key, 10.0_f32.to_radians(), 45.0_f32.to_radians(), 0.8).unwrap();
    let (col_img, col_mat) = blender_color_matte(&bg, [0.2, 0.9, 0.1, 1.0], 0.35, 0.3, 0.3).unwrap();
    let (dif_img, dif_mat) = blender_diff_matte(&bg, &fg, 0.15, 0.35).unwrap();
    let (drgb_img, drgb_mat) = blender_distance_matte(&bg, key, DistanceMatteSpace::Rgb, 0.2, 0.5).unwrap();
    let (_, dycc_mat) = blender_distance_matte(&bg, key, DistanceMatteSpace::Ycc, 0.15, 0.35).unwrap();

    let entries: Vec<(&str, ImageBuffer)> = vec![
        ("channel_rgb_img", ch_rgb_img),
        ("channel_rgb_mat", ch_rgb_mat),
        ("channel_hsv_mat", ch_hsv_mat),
        ("channel_yuv_mat", ch_yuv_mat),
        ("channel_ycc_mat", ch_ycc_mat),
        ("chroma_img", chr_img),
        ("chroma_mat", chr_mat),
        ("color_img", col_img),
        ("color_mat", col_mat),
        ("spill_avg", blender_color_spill(&bg, 0.8, 1, SpillLimitMethod::Average, 0, 1.1, false, [0.0; 3]).unwrap()),
        ("spill_single_str", blender_color_spill(&bg, 0.9, 1, SpillLimitMethod::Single, 0, 0.8, true, [0.25, 0.75, 0.5]).unwrap()),
        ("diff_img", dif_img),
        ("diff_mat", dif_mat),
        ("dist_rgb_img", drgb_img),
        ("dist_rgb_mat", drgb_mat),
        ("dist_ycc_mat", dycc_mat),
        ("normalize", blender_normalize(&norm_vals, 4, 4).unwrap()),
        ("cs_lin_to_srgb", blender_convert_color_space_srgb(&bg, true).unwrap()),
        ("cs_srgb_to_lin", blender_convert_color_space_srgb(&bg, false).unwrap()),
        ("display_standard", blender_convert_to_display_standard_srgb(&bg, false).unwrap()),
        ("display_standard_inv", blender_convert_to_display_standard_srgb(&bg, true).unwrap()),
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

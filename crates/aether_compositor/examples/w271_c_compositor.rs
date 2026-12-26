#![forbid(unsafe_code)]
//! Wave 271 Lot C differential compositor runner:
//! `Kuwahara` (Classic & Anisotropic), `BokehImage` (512x512 raw check + 16x16 sample),
//! `BokehBlur`, `Lensdist` (Radial + Fit + Horizontal), `Scale`/`Rotate`/`Transform`
//! (Nearest/Bilinear), `Tonemap` (RH_SIMPLE & RD_PHOTORECEPTOR), `MapUV`, `DoubleEdgeMask`.
use aether_compositor::blender_ops_w269::ExtensionMode;
use aether_compositor::blender_ops_w271_c::{
    blender_bokeh_blur, blender_bokeh_image, blender_double_edge_mask,
    blender_kuwahara_anisotropic, blender_kuwahara_classic, blender_lens_distortion_horizontal,
    blender_lens_distortion_radial, blender_map_uv, blender_rotate, blender_scale_relative,
    blender_tonemap_photoreceptor, blender_tonemap_simple, blender_transform, InterpMode,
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
    let args: Vec<String> = std::env::args().collect();
    let bokeh_512 = blender_bokeh_image(512, 6, 0.3, 0.4, 0.25, 0.35).unwrap();
    if let Some(pos) = args.iter().position(|s| s == "--bokeh-out") {
        if let Some(path) = args.get(pos + 1) {
            let mut bytes = Vec::with_capacity(bokeh_512.pixels.len() * 16);
            for p in &bokeh_512.pixels {
                for &v in p {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
            std::fs::write(path, bytes).expect("write bokeh bin");
        }
    }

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
    let bokeh_small = ImageBuffer {
        width: 4,
        height: 4,
        pixels: vec![
            [0.0, 0.1, 0.2, 1.0], [0.5, 0.3, 0.1, 1.0], [0.8, 0.9, 0.4, 1.0], [0.2, 0.0, 0.6, 1.0],
            [0.4, 0.7, 0.3, 1.0], [1.0, 0.8, 0.9, 1.0], [0.6, 0.5, 0.7, 1.0], [0.1, 0.2, 0.8, 1.0],
            [0.3, 0.4, 0.5, 1.0], [0.9, 0.2, 0.3, 1.0], [0.7, 0.6, 0.2, 1.0], [0.0, 0.9, 0.1, 1.0],
            [0.2, 0.5, 0.8, 1.0], [0.4, 0.1, 0.7, 1.0], [0.6, 0.8, 0.5, 1.0], [0.3, 0.3, 0.9, 1.0],
        ],
    };
    let mask_f = vec![
        1.0, 1.0, 0.0, 1.0,
        1.0, 0.0, 1.0, 1.0,
        0.0, 1.0, 1.0, 0.0,
        1.0, 1.0, 1.0, 1.0,
    ];
    let uv = ImageBuffer {
        width: 4,
        height: 4,
        pixels: vec![
            [0.1, 0.2, 1.0, 1.0], [0.5, 0.5, 0.5, 1.0], [0.9, 0.1, 0.8, 1.0], [1.2, 0.5, 1.0, 1.0],
            [0.3, 0.7, 0.0, 1.0], [0.6, 0.4, 0.9, 1.0], [-0.1, 0.3, 1.0, 1.0], [0.8, 0.8, 0.7, 1.0],
            [0.0, 1.0, 0.6, 1.0], [0.25, 0.75, 1.0, 1.0], [0.75, 0.25, 0.4, 1.0], [0.4, 0.9, 1.0, 1.0],
            [0.5, 0.05, 0.3, 1.0], [0.95, 0.95, 1.0, 1.0], [0.2, 0.4, 0.8, 1.0], [0.7, 0.6, 0.9, 1.0],
        ],
    };
    let outer_m = vec![
        1.0, 1.0, 1.0, 1.0,
        1.0, 1.0, 1.0, 1.0,
        1.0, 1.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 0.0,
    ];
    let inner_m = vec![
        0.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 0.0, 0.0,
        0.0, 0.0, 0.0, 0.0,
    ];
    let hdr = ImageBuffer {
        width: 4,
        height: 4,
        pixels: bg.pixels.iter().map(|p| [p[0] * 4.0, p[1] * 3.0, p[2] * 5.0, p[3]]).collect(),
    };

    let entries: Vec<(&str, ImageBuffer)> = vec![
        ("kuwahara_classic", blender_kuwahara_classic(&bg, 1.0).unwrap()),
        ("kuwahara_anisotropic", blender_kuwahara_anisotropic(&bg, 2.5, 2, 0.6, 1.2).unwrap()),
        ("bokeh_blur_const", blender_bokeh_blur(&bg, &bokeh_small, 1.5, Some(&mask_f)).unwrap()),
        ("lens_horiz", blender_lens_distortion_horizontal(&bg, 0.25).unwrap()),
        ("lens_radial", blender_lens_distortion_radial(&bg, 0.3, 0.4, false).unwrap()),
        ("lens_radial_fit", blender_lens_distortion_radial(&bg, 0.3, 0.4, true).unwrap()),
        ("scale_nearest_repeat", blender_scale_relative(&bg, 1.5, 0.75, InterpMode::Nearest, ExtensionMode::Repeat, ExtensionMode::Repeat).unwrap()),
        ("scale_bilinear_clip", blender_scale_relative(&bg, 0.8, 1.25, InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip).unwrap()),
        ("rotate_nearest", blender_rotate(&bg, 0.6, InterpMode::Nearest, ExtensionMode::Extend, ExtensionMode::Extend).unwrap()),
        ("rotate_bilinear", blender_rotate(&bg, 0.6, InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip).unwrap()),
        ("transform_bilinear", blender_transform(&bg, 0.5, -0.75, 0.4, 1.2, 1.2, InterpMode::Bilinear, ExtensionMode::Extend, ExtensionMode::Repeat).unwrap()),
        ("tonemap_simple", blender_tonemap_simple(&hdr, 0.18, 1.2, 1.1).unwrap()),
        ("tonemap_photo_auto", blender_tonemap_photoreceptor(&hdr, 0.2, 0.0, 0.4, 0.6).unwrap()),
        ("tonemap_photo_fixed", blender_tonemap_photoreceptor(&hdr, -0.3, 0.8, 0.7, 0.25).unwrap()),
        ("map_uv_nearest_repeat", blender_map_uv(&bg, &uv, InterpMode::Nearest, ExtensionMode::Repeat, ExtensionMode::Repeat).unwrap()),
        ("map_uv_bilinear_clip", blender_map_uv(&bg, &uv, InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip).unwrap()),
        ("double_edge_open", blender_double_edge_mask(&outer_m, &inner_m, 4, 4, false, false).unwrap()),
        ("double_edge_closed", blender_double_edge_mask(&outer_m, &inner_m, 4, 4, true, true).unwrap()),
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

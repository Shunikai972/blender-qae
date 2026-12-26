#![forbid(unsafe_code)]
//! Wave 271 Lot D differential compositor runner (11 remaining standalone Blender 5.2.2 LTS nodes).
use aether_compositor::blender_ops_w269::ExtensionMode;
use aether_compositor::blender_ops_w271_c::InterpMode;
use aether_compositor::blender_ops_w271_d::{
    blender_blank_image, blender_corner_pin, blender_curve_rgb, blender_directional_blur,
    blender_displace, blender_glare, blender_hue_correct, blender_inpaint, blender_levels,
    blender_relative_to_pixel_float, blender_relative_to_pixel_float_per_dim,
    blender_relative_to_pixel_vector, blender_rgb, CurveMapping, CurvePoint, CurveTone,
    GlareKernel, GlareParams, GlareQuality, GlareType, LevelsChannel, RelativeRefDim,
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

fn make_input_img(w: u32, h: u32) -> ImageBuffer {
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 / w as f32;
            let fy = y as f32 / h as f32;
            let mut r = 0.08 + 0.72 * fx;
            let mut g = 0.12 + 0.65 * fy;
            let mut b = 0.18 + 0.55 * (1.0 - fx * fy);
            let a = 0.75 + 0.25 * ((x + y) % 3) as f32 / 2.0;
            // Bright HDR peaks for glare extraction
            if (x == 5 && y == 6) || (x == 11 && y == 10) {
                r = 3.2;
                g = 2.1;
                b = 0.9;
            } else if x == 8 && y == 4 {
                r = 0.7;
                g = 2.8;
                b = 4.5;
            }
            pixels.push([r, g, b, a]);
        }
    }
    ImageBuffer { width: w, height: h, pixels }
}

fn make_inpaint_img(w: u32, h: u32) -> ImageBuffer {
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let r = 0.15 + 0.05 * x as f32;
            let g = 0.2 + 0.04 * y as f32;
            let b = 0.7 - 0.02 * (x + y) as f32;
            let mut a = 1.0f32;
            // Rectangular transparent hole + semi-transparent edge ring
            if (6..=9).contains(&x) && (6..=9).contains(&y) {
                a = 0.0;
            } else if x == 5 && (6..=9).contains(&y) {
                a = 0.4;
            }
            pixels.push([if a == 0.0 { 0.0 } else { r }, if a == 0.0 { 0.0 } else { g }, if a == 0.0 { 0.0 } else { b }, a]);
        }
    }
    ImageBuffer { width: w, height: h, pixels }
}

fn make_disp_field(w: u32, h: u32) -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let dx = ((x as f32 * 0.4 + y as f32 * 0.2).sin()) * 2.5;
            let dy = ((y as f32 * 0.35 - x as f32 * 0.15).cos()) * 2.0;
            out.push([dx, dy]);
        }
    }
    out
}

fn make_color_kernel() -> ImageBuffer {
    let pixels = vec![
        [0.1, 0.0, 0.2, 1.0], [0.3, 0.2, 0.1, 1.0], [0.0, 0.4, 0.1, 1.0],
        [0.2, 0.5, 0.0, 1.0], [1.0, 1.0, 1.0, 1.0], [0.4, 0.1, 0.3, 1.0],
        [0.0, 0.1, 0.5, 1.0], [0.2, 0.3, 0.2, 1.0], [0.1, 0.0, 0.1, 1.0],
    ];
    ImageBuffer { width: 3, height: 3, pixels }
}

fn single_rgba(w: u32, h: u32, p: [f32; 4]) -> ImageBuffer {
    ImageBuffer::solid(w, h, p)
}

fn main() {
    let w = 16u32;
    let h = 16u32;
    let img = make_input_img(w, h);
    let inp_img = make_inpaint_img(w, h);
    let disp = make_disp_field(w, h);
    let f_kern = vec![0.05f32, 0.15, 0.1, 0.2, 1.0, 0.35, 0.0, 0.25, 0.1];
    let c_kern = make_color_kernel();

    let mut entries: Vec<(&str, ImageBuffer)> = Vec::new();

    // 1. BlankImage & 2. RGB
    entries.push(("blank_image", blender_blank_image(w, h, [0.15, 0.45, 0.85, 0.75]).unwrap()));
    entries.push(("rgb_node", blender_rgb(w, h, [0.72, 0.31, 0.91, 0.64]).unwrap()));

    // 3. RelativeToPixel (non-square 16x8 reference)
    let rw = 16u32;
    let rh = 8u32;
    let rx = blender_relative_to_pixel_float(&[0.25], rw, rh, RelativeRefDim::X)[0];
    let ry = blender_relative_to_pixel_float(&[0.25], rw, rh, RelativeRefDim::Y)[0];
    let rg = blender_relative_to_pixel_float(&[0.25], rw, rh, RelativeRefDim::Greater)[0];
    let rs = blender_relative_to_pixel_float(&[0.25], rw, rh, RelativeRefDim::Smaller)[0];
    let rd = blender_relative_to_pixel_float(&[0.25], rw, rh, RelativeRefDim::Diagonal)[0];
    let rp = blender_relative_to_pixel_float_per_dim(&[0.25], rw, rh)[0];
    let rv = blender_relative_to_pixel_vector(&[[0.2, 0.3]], rw, rh, RelativeRefDim::PerDimension)[0];
    entries.push(("rel_to_px_scalars", single_rgba(rw, rh, [rx, ry, rg, rs])));
    entries.push(("rel_to_px_diag_per_dim", single_rgba(rw, rh, [rd, rp[0], rp[1], rv[0] + rv[1]])));

    // 4. Levels (all 5 channel modes, packing Mean/StdDev/Min/Max into RGBA)
    for (name, ch) in [
        ("levels_combined", LevelsChannel::CombinedRgb),
        ("levels_red", LevelsChannel::Red),
        ("levels_green", LevelsChannel::Green),
        ("levels_blue", LevelsChannel::Blue),
        ("levels_luminance", LevelsChannel::LuminanceBt709),
    ] {
        let s = blender_levels(&img, ch).unwrap();
        entries.push((name, single_rgba(w, h, [s.mean, s.std_dev, s.min, s.max])));
    }

    // 5. CurveRGB (Standard modified + FilmLike modified)
    let id_pts = vec![CurvePoint::auto(0.0, 0.0), CurvePoint::auto(1.0, 1.0)];
    let c_mod = vec![CurvePoint::auto(0.0, 0.05), CurvePoint::auto(0.35, 0.2), CurvePoint::auto(0.7, 0.85), CurvePoint::auto(1.0, 0.98)];
    let r_mod = vec![CurvePoint::auto(0.0, 0.0), CurvePoint::vector(0.5, 0.65), CurvePoint::auto(1.0, 1.0)];
    let g_mod = vec![CurvePoint::auto(0.0, 0.0), CurvePoint::auto(0.4, 0.3), CurvePoint::auto(1.0, 0.95)];
    let map_std = CurveMapping::for_rgb_curves(&r_mod, &g_mod, &id_pts, &c_mod, CurveTone::Standard);
    entries.push(("curve_rgb_standard", blender_curve_rgb(&img, &map_std, 0.8, [0.05, 0.02, 0.08], [0.92, 0.96, 0.88]).unwrap()));
    let map_film = CurveMapping::for_rgb_curves(&id_pts, &id_pts, &id_pts, &c_mod, CurveTone::FilmLike);
    entries.push(("curve_rgb_filmlike", blender_curve_rgb(&img, &map_film, 1.0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]).unwrap()));

    // 6. HueCorrect (modified MID8 wrapping curves)
    let mut hh = CurveMapping::mid8_points();
    let mut hs = CurveMapping::mid8_points();
    let mut hv = CurveMapping::mid8_points();
    hh[2].y = 0.62;
    hh[5].y = 0.41;
    hs[1].y = 0.8;
    hs[4].y = 0.25;
    hv[3].y = 0.72;
    hv[6].y = 0.35;
    let map_hc = CurveMapping::for_hue_correct(&hh, &hs, &hv);
    entries.push(("hue_correct_modified", blender_hue_correct(&img, &map_hc, 0.85).unwrap()));

    // 7. Glare (all 7 types + Bloom Medium/Low + Glare/Highlights outputs)
    let bloom_h = blender_glare(
        &img,
        &GlareParams {
            glare_type: GlareType::Bloom,
            quality: GlareQuality::High,
            threshold: 0.5,
            smoothness: 0.1,
            clamp_highlights: true,
            max_highlights: 4.0,
            strength: 0.9,
            saturation: 0.8,
            tint: [1.0, 0.85, 0.7],
            size: 0.8,
            ..Default::default()
        },
    ).unwrap();
    entries.push(("glare_bloom_high_img", bloom_h.image));
    entries.push(("glare_bloom_high_glare", bloom_h.glare));
    entries.push(("glare_bloom_high_hl", bloom_h.highlights));
    entries.push(("glare_bloom_med", blender_glare(&img, &GlareParams { glare_type: GlareType::Bloom, quality: GlareQuality::Medium, threshold: 0.5, size: 0.8, ..Default::default() }).unwrap().image));
    entries.push(("glare_bloom_low", blender_glare(&img, &GlareParams { glare_type: GlareType::Bloom, quality: GlareQuality::Low, threshold: 0.5, size: 0.8, ..Default::default() }).unwrap().image));
    entries.push(("glare_fog_glow", blender_glare(&img, &GlareParams { glare_type: GlareType::FogGlow, quality: GlareQuality::High, threshold: 0.4, size: 0.6, ..Default::default() }).unwrap().image));
    entries.push(("glare_star_diag", blender_glare(&img, &GlareParams { glare_type: GlareType::SimpleStar, quality: GlareQuality::High, threshold: 0.5, diagonal_star: true, iterations: 4, fade: 0.88, ..Default::default() }).unwrap().image));
    entries.push(("glare_star_axis", blender_glare(&img, &GlareParams { glare_type: GlareType::SimpleStar, quality: GlareQuality::High, threshold: 0.5, diagonal_star: false, iterations: 3, fade: 0.85, ..Default::default() }).unwrap().image));
    entries.push(("glare_streaks", blender_glare(&img, &GlareParams { glare_type: GlareType::Streaks, quality: GlareQuality::High, threshold: 0.5, streaks: 5, streaks_angle: 0.35, iterations: 3, fade: 0.9, color_modulation: 0.4, ..Default::default() }).unwrap().image));
    entries.push(("glare_ghosts", blender_glare(&img, &GlareParams { glare_type: GlareType::Ghosts, quality: GlareQuality::High, threshold: 0.5, iterations: 4, color_modulation: 0.35, ..Default::default() }).unwrap().image));
    entries.push(("glare_sun_beams", blender_glare(&img, &GlareParams { glare_type: GlareType::SunBeams, quality: GlareQuality::High, threshold: 0.5, size: 0.6, sun_position: [0.35, 0.65], ..Default::default() }).unwrap().image));
    entries.push(("glare_kernel_float", blender_glare(&img, &GlareParams { glare_type: GlareType::Kernel, quality: GlareQuality::High, threshold: 0.5, kernel: Some(GlareKernel::Float { width: 3, height: 3, data: f_kern }), ..Default::default() }).unwrap().image));
    entries.push(("glare_kernel_color", blender_glare(&img, &GlareParams { glare_type: GlareType::Kernel, quality: GlareQuality::High, threshold: 0.5, kernel: Some(GlareKernel::Color(c_kern)), ..Default::default() }).unwrap().image));

    // 8. DBlur
    entries.push(("dblur_full", blender_directional_blur(&img, 3, [0.4, 0.6], 0.25, 1.15, 0.2, 0.4).unwrap()));

    // 9. Displace
    entries.push(("displace_bilinear_clip", blender_displace(&img, &disp, InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip).unwrap()));
    entries.push(("displace_nearest_repeat", blender_displace(&img, &disp, InterpMode::Nearest, ExtensionMode::Repeat, ExtensionMode::Repeat).unwrap()));
    entries.push(("displace_bilinear_extend", blender_displace(&img, &disp, InterpMode::Bilinear, ExtensionMode::Extend, ExtensionMode::Extend).unwrap()));

    // 10. CornerPin
    let (cp_img, cp_plane) = blender_corner_pin(
        &img, [0.12, 0.08], [0.92, 0.16], [0.82, 0.90], [0.06, 0.84],
        InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip,
    ).unwrap();
    entries.push(("corner_pin_bilinear_clip_img", cp_img));
    entries.push(("corner_pin_bilinear_clip_plane", cp_plane));
    let (cp_rep, _) = blender_corner_pin(
        &img, [0.12, 0.08], [0.92, 0.16], [0.82, 0.90], [0.06, 0.84],
        InterpMode::Nearest, ExtensionMode::Repeat, ExtensionMode::Repeat,
    ).unwrap();
    entries.push(("corner_pin_nearest_repeat_img", cp_rep));
    let (cp_nc, _) = blender_corner_pin(
        &img, [0.1, 0.1], [0.9, 0.9], [0.9, 0.1], [0.1, 0.9],
        InterpMode::Bilinear, ExtensionMode::Clip, ExtensionMode::Clip,
    ).unwrap();
    entries.push(("corner_pin_non_convex", cp_nc));

    // 11. Inpaint
    entries.push(("inpaint_hole_size4", blender_inpaint(&inp_img, 4).unwrap()));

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

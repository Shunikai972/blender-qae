use aether_sequencer::compositor_w287::{
    blend_pixel_byte, blend_pixel_float, composite_stack_float, ImageBufferF32, SpeedControlMode,
    SpeedControlStrip, StripTransform, TransformFilter, VseBlendMode, VseLayerF32,
};

fn fmt_f32_4(p: [f32; 4]) -> String {
    format!("[{:.8},{:.8},{:.8},{:.8}]", p[0], p[1], p[2], p[3])
}

fn fmt_u8_4(p: [u8; 4]) -> String {
    format!("[{},{},{},{}]", p[0], p[1], p[2], p[3])
}

fn main() {
    let modes = [
        ("REPLACE", VseBlendMode::Replace),
        ("CROSS", VseBlendMode::Cross),
        ("ALPHA_OVER", VseBlendMode::AlphaOver),
        ("ALPHA_UNDER", VseBlendMode::AlphaUnder),
        ("ADD", VseBlendMode::Add),
        ("SUBTRACT", VseBlendMode::Subtract),
        ("MULTIPLY", VseBlendMode::Multiply),
        ("GAMMA_CROSS", VseBlendMode::GammaCross),
        ("DARKEN", VseBlendMode::Darken),
        ("LIGHTEN", VseBlendMode::Lighten),
        ("SCREEN", VseBlendMode::Screen),
        ("OVERLAY", VseBlendMode::Overlay),
        ("SOFT_LIGHT", VseBlendMode::SoftLight),
        ("HARD_LIGHT", VseBlendMode::HardLight),
        ("BURN", VseBlendMode::ColorBurn),
        ("LINEAR_BURN", VseBlendMode::LinearBurn),
        ("DIFFERENCE", VseBlendMode::Difference),
        ("EXCLUSION", VseBlendMode::Exclusion),
        ("OVER_DROP", VseBlendMode::OverDrop),
    ];

    // Match Blender COLOR strip test setup:
    // Bottom straight = (0.3, 0.6, 0.2, 0.8) -> premul (0.24, 0.48, 0.16, 0.8)
    // Top straight    = (0.7, 0.25, 0.9, 0.7) -> premul (0.49, 0.175, 0.63, 0.7)
    // Also test byte straight colors with exact u8 values.
    let bot_s = [0.3_f32, 0.6, 0.2, 0.8];
    let top_s = [0.7_f32, 0.25, 0.9, 0.7];
    let bot_p = [bot_s[0] * bot_s[3], bot_s[1] * bot_s[3], bot_s[2] * bot_s[3], bot_s[3]];
    let top_p = [top_s[0] * top_s[3], top_s[1] * top_s[3], top_s[2] * top_s[3], top_s[3]];
    let bot_u8 = [76u8, 153, 51, 204];
    let top_u8 = [178u8, 64, 230, 178];

    let mut f32_entries = Vec::new();
    let mut u8_entries = Vec::new();
    for (name, m) in modes {
        for fac in [0.65_f32, 1.0_f32] {
            let pf = blend_pixel_float(m, fac, bot_p, top_p);
            let pb = blend_pixel_byte(m, fac, bot_u8, top_u8);
            let key = format!("{name}__{}", (fac * 100.0).round() as i32);
            f32_entries.push(format!("\"{key}\":{}", fmt_f32_4(pf)));
            u8_entries.push(format!("\"{key}\":{}", fmt_u8_4(pb)));
        }
    }

    // Opacity sweep on ALPHA_OVER & CROSS
    let mut op_entries = Vec::new();
    for (mname, m) in [("ALPHA_OVER", VseBlendMode::AlphaOver), ("CROSS", VseBlendMode::Cross)] {
        for fac in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let p = blend_pixel_float(m, fac, bot_p, top_p);
            op_entries.push(format!("\"{mname}_{}\":{}", (fac * 100.0).round() as i32, fmt_f32_4(p)));
        }
    }

    // Transform check: 8x8 quadrant image placed onto 16x16 canvas
    let mut src_px = Vec::with_capacity(64);
    for y in 0..8 {
        for x in 0..8 {
            let c = match (x < 4, y < 4) {
                (true, true) => [1.0, 0.1, 0.1, 1.0],
                (false, true) => [0.1, 1.0, 0.1, 1.0],
                (true, false) => [0.1, 0.1, 1.0, 1.0],
                (false, false) => [1.0, 1.0, 0.1, 1.0],
            };
            src_px.push(c);
        }
    }
    let src_img = ImageBufferF32::from_straight(8, 8, &src_px);
    let tr_nearest = StripTransform {
        offset_x: 2.0,
        offset_y: -1.0,
        scale_x: 1.0,
        scale_y: 1.0,
        rotation_rad: 0.0,
        origin_x: 0.5,
        origin_y: 0.5,
        filter: TransformFilter::Nearest,
    };
    let out_tr_near = composite_stack_float(
        16,
        16,
        &[VseLayerF32 {
            image: src_img.clone(),
            blend_mode: VseBlendMode::AlphaOver,
            blend_alpha: 1.0,
            transform: tr_nearest,
            muted: false,
        }],
    );
    let tr_rot = StripTransform {
        offset_x: 1.0,
        offset_y: 2.0,
        scale_x: 1.5,
        scale_y: 0.75,
        rotation_rad: 0.4,
        origin_x: 0.5,
        origin_y: 0.5,
        filter: TransformFilter::Bilinear,
    };
    let out_tr_rot = src_img.transform(16, 16, &tr_rot);
    let near_px: Vec<String> = out_tr_near.pixels.iter().map(|&p| fmt_f32_4(p)).collect();
    let rot_px: Vec<String> = out_tr_rot.pixels.iter().map(|&p| fmt_f32_4(p)).collect();

    // Speed control target frames
    let sp_mul = SpeedControlStrip {
        frame_start: 1.0,
        frame_end: 21.0,
        source_start: 1.0,
        source_start_offset: 0.0,
        source_length: 20.0,
        mode: SpeedControlMode::Multiply { speed_factor: 1.5 },
        use_frame_interpolation: true,
    };
    let sp_neg = SpeedControlStrip {
        mode: SpeedControlMode::Multiply { speed_factor: -0.5 },
        use_frame_interpolation: false,
        ..sp_mul.clone()
    };
    let sp_fn = SpeedControlStrip {
        mode: SpeedControlMode::FrameNumber { frame: 7.5 },
        use_frame_interpolation: false,
        ..sp_mul.clone()
    };
    let sp_stretch = SpeedControlStrip {
        mode: SpeedControlMode::Stretch,
        use_frame_interpolation: false,
        ..sp_mul.clone()
    };
    let sp_frames = [1.0, 2.0, 3.0, 5.0, 10.0, 15.0];
    let fmt_vec = |xs: Vec<f32>| -> String {
        format!("[{}]", xs.iter().map(|v| format!("{v:.6}")).collect::<Vec<_>>().join(","))
    };

    println!(
        "{{\"blends_f32\":{{{}}},\"blends_u8\":{{{}}},\"opacity\":{{{}}},\"tr_near\":[{}],\"tr_rot\":[{}],\"speed\":{{\"mul_0\":{},\"mul_1\":{},\"mul_fac\":{},\"neg\":{},\"frame_num\":{},\"stretch\":{}}}}}",
        f32_entries.join(","),
        u8_entries.join(","),
        op_entries.join(","),
        near_px.join(","),
        rot_px.join(","),
        fmt_vec(sp_frames.iter().map(|&f| sp_mul.target_frame(f, 0)).collect()),
        fmt_vec(sp_frames.iter().map(|&f| sp_mul.target_frame(f, 1)).collect()),
        fmt_vec(sp_frames.iter().map(|&f| sp_mul.interpolation_ratio(f)).collect()),
        fmt_vec(sp_frames.iter().map(|&f| sp_neg.target_frame(f, 0)).collect()),
        fmt_vec(sp_frames.iter().map(|&f| sp_fn.target_frame(f, 0)).collect()),
        fmt_vec(sp_frames.iter().map(|&f| sp_stretch.target_frame(f, 0)).collect()),
    );
}

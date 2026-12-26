use aether_animation::easing_w287::{
    CyclesMode, CyclesModifier, EasingFCurve, EasingInterpolation, EasingKeyframe, EasingMode,
};
use aether_animation::Extrapolation;

fn fmt_f64_vec(xs: &[f64]) -> String {
    let s: Vec<String> = xs.iter().map(|v| format!("{v:.10}")).collect();
    format!("[{}]", s.join(","))
}

fn eval_pair(
    ip: EasingInterpolation,
    em: EasingMode,
    back: f32,
    amp: f32,
    per: f32,
    frames: &[f64],
) -> Vec<f64> {
    let mut fc = EasingFCurve::new("location", 0);
    fc.insert_keyframe(
        EasingKeyframe::new(0.0, 2.0, ip, em)
            .with_back(back)
            .with_elastic(amp, per),
    );
    fc.insert_keyframe(EasingKeyframe::new(10.0, 10.0, EasingInterpolation::Linear, EasingMode::Auto));
    frames.iter().map(|&t| fc.evaluate(t)).collect()
}

fn eval_cycles(mod_data: CyclesModifier, frames: &[f64]) -> Vec<f64> {
    let mut fc = EasingFCurve::new("location", 0);
    fc.extrapolation = Extrapolation::Constant;
    fc.insert_keyframe(EasingKeyframe::new(2.0, 1.0, EasingInterpolation::Linear, EasingMode::Auto));
    fc.insert_keyframe(EasingKeyframe::new(4.0, 4.0, EasingInterpolation::Linear, EasingMode::Auto));
    fc.insert_keyframe(EasingKeyframe::new(6.0, 5.0, EasingInterpolation::Linear, EasingMode::Auto));
    fc.cycles = Some(mod_data);
    frames.iter().map(|&t| fc.evaluate(t)).collect()
}

fn main() {
    let sample_frames = [0.0, 1.25, 2.5, 4.0, 5.0, 6.75, 8.5, 9.5, 10.0];
    let interps = [
        ("SINE", EasingInterpolation::Sine),
        ("QUAD", EasingInterpolation::Quad),
        ("CUBIC", EasingInterpolation::Cubic),
        ("QUART", EasingInterpolation::Quart),
        ("QUINT", EasingInterpolation::Quint),
        ("EXPO", EasingInterpolation::Expo),
        ("CIRC", EasingInterpolation::Circ),
        ("BACK", EasingInterpolation::Back),
        ("BOUNCE", EasingInterpolation::Bounce),
        ("ELASTIC", EasingInterpolation::Elastic),
    ];
    let modes = [
        ("AUTO", EasingMode::Auto),
        ("EASE_IN", EasingMode::EaseIn),
        ("EASE_OUT", EasingMode::EaseOut),
        ("EASE_IN_OUT", EasingMode::EaseInOut),
    ];

    let mut easings_json = Vec::new();
    for (iname, ip) in interps {
        for (mname, em) in modes {
            let vals = eval_pair(ip, em, 1.70158, 0.0, 0.0, &sample_frames);
            easings_json.push(format!("\"{iname}__{mname}\":{}", fmt_f64_vec(&vals)));
        }
    }
    // Custom back & elastic parameters (including amp < |change| elastic_blend branch!)
    for (tag, ip, em, back, amp, per) in [
        ("BACK_CUSTOM_IN", EasingInterpolation::Back, EasingMode::EaseIn, 2.8, 0.0, 0.0),
        ("BACK_CUSTOM_OUT", EasingInterpolation::Back, EasingMode::EaseOut, 3.1, 0.0, 0.0),
        ("BACK_CUSTOM_INOUT", EasingInterpolation::Back, EasingMode::EaseInOut, 2.4, 0.0, 0.0),
        ("ELASTIC_AMP_GT_IN", EasingInterpolation::Elastic, EasingMode::EaseIn, 1.70158, 12.0, 4.0),
        ("ELASTIC_AMP_GT_OUT", EasingInterpolation::Elastic, EasingMode::EaseOut, 1.70158, 12.0, 3.5),
        ("ELASTIC_AMP_GT_INOUT", EasingInterpolation::Elastic, EasingMode::EaseInOut, 1.70158, 10.0, 5.0),
        ("ELASTIC_AMP_LT_BLEND_IN", EasingInterpolation::Elastic, EasingMode::EaseIn, 1.70158, 3.0, 3.0),
        ("ELASTIC_AMP_LT_BLEND_OUT", EasingInterpolation::Elastic, EasingMode::EaseOut, 1.70158, 3.0, 3.0),
        ("ELASTIC_AMP_LT_BLEND_INOUT", EasingInterpolation::Elastic, EasingMode::EaseInOut, 1.70158, 3.0, 4.0),
    ] {
        let vals = eval_pair(ip, em, back, amp, per, &sample_frames);
        easings_json.push(format!("\"{tag}\":{}", fmt_f64_vec(&vals)));
    }

    let cyc_frames = [-10.0, -7.0, -6.0, -5.0, -3.0, -2.0, -0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.5, 10.0, 11.5, 14.0, 15.0, 18.0];
    let mut cycles_json = Vec::new();
    for (tag, md) in [
        (
            "REPEAT_INF",
            CyclesModifier { mode_before: CyclesMode::Repeat, cycles_before: 0, mode_after: CyclesMode::Repeat, cycles_after: 0 },
        ),
        (
            "REPEAT_OFFSET_INF",
            CyclesModifier { mode_before: CyclesMode::RepeatOffset, cycles_before: 0, mode_after: CyclesMode::RepeatOffset, cycles_after: 0 },
        ),
        (
            "MIRROR_INF",
            CyclesModifier { mode_before: CyclesMode::Mirror, cycles_before: 0, mode_after: CyclesMode::Mirror, cycles_after: 0 },
        ),
        (
            "MIX_OFFSET_BEFORE_MIRROR_AFTER_FINITE",
            CyclesModifier { mode_before: CyclesMode::RepeatOffset, cycles_before: 2, mode_after: CyclesMode::Mirror, cycles_after: 2 },
        ),
        (
            "REPEAT_FINITE_1_2",
            CyclesModifier { mode_before: CyclesMode::Repeat, cycles_before: 1, mode_after: CyclesMode::Repeat, cycles_after: 2 },
        ),
        (
            "NONE_BEFORE_MIRROR_AFTER",
            CyclesModifier { mode_before: CyclesMode::None, cycles_before: 0, mode_after: CyclesMode::Mirror, cycles_after: 0 },
        ),
    ] {
        let vals = eval_cycles(md, &cyc_frames);
        cycles_json.push(format!("\"{tag}\":{}", fmt_f64_vec(&vals)));
    }

    println!(
        "{{\"easing_frames\":{},\"easings\":{{{}}},\"cycles_frames\":{},\"cycles\":{{{}}}}}",
        fmt_f64_vec(&sample_frames),
        easings_json.join(","),
        fmt_f64_vec(&cyc_frames),
        cycles_json.join(","),
    );
}

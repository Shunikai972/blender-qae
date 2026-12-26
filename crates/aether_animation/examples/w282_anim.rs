use aether_animation::codex_w2_nla::*;
use aether_animation::codex_w2_slots::{SlotHandle, SlottedAction, TargetKind};
use aether_animation::{
    analyze_trajectory, evaluate_nla_vec3, Action, Extrapolation, FCurve, Interpolation, Keyframe,
    NlaStrip,
};

fn fmt_f64_slice(xs: &[f64]) -> String {
    let inner: Vec<String> = xs.iter().map(|v| format!("{v:.17}")).collect();
    format!("[{}]", inner.join(","))
}

fn fmt_vec_list(rows: &[Vec<f64>]) -> String {
    let inner: Vec<String> = rows.iter().map(|r| fmt_f64_slice(r)).collect();
    format!("[{}]", inner.join(","))
}

fn fmt_arr3_list(rows: &[[f64; 3]]) -> String {
    let inner: Vec<String> = rows.iter().map(|r| fmt_f64_slice(r)).collect();
    format!("[{}]", inner.join(","))
}

fn fmt_arr4_list(rows: &[[f64; 4]]) -> String {
    let inner: Vec<String> = rows.iter().map(|r| fmt_f64_slice(r)).collect();
    format!("[{}]", inner.join(","))
}

fn make_lin_action(path: &str, values: &[(usize, [f64; 2])]) -> Action {
    let mut a = Action::new(path);
    for &(i, [v, w]) in values {
        a.set_keyframe(path, i, Keyframe::linear(2.0, v));
        a.set_keyframe(path, i, Keyframe::linear(6.0, w));
    }
    a
}

fn base_clip(a: &Action, mode: Blend) -> Clip<'_> {
    Clip {
        action: a,
        scene_start: 0.0,
        scene_end: 12.0,
        action_start: 2.0,
        action_end: 6.0,
        scale: 1.5,
        repeat: 2.0,
        reverse: false,
        hold: Hold::Forward,
        blend: mode,
        influence: 1.0,
        blend_in: 0.0,
        blend_out: 0.0,
    }
}

fn main() {
    // 1. CONSTANT (incl. +/- 5e-5 around key 4.0)
    let mut fc_const = FCurve::new("location", 0);
    for (f, v) in [(1.0, 2.0), (4.0, 8.0), (9.0, -3.0)] {
        fc_const.insert_keyframe(Keyframe::constant(f, v));
    }
    let const_t = [0.0, 1.0, 2.5, 3.99995, 4.0, 4.00005, 6.5, 9.0, 12.0];
    let const_v: Vec<f64> = const_t.iter().map(|&t| fc_const.evaluate(t)).collect();

    // 2. LINEAR with CONSTANT and LINEAR extrapolation
    let mut fc_lin = FCurve::new("location", 0);
    for (f, v) in [(1.0, 2.0), (4.0, 8.0), (9.0, -2.0)] {
        fc_lin.insert_keyframe(Keyframe::linear(f, v));
    }
    let lin_t = [-2.0, 1.0, 2.25, 4.0, 6.5, 9.0, 12.0];
    let lin_const_v: Vec<f64> = lin_t
        .iter()
        .map(|&t| fc_lin.evaluate_with_extrapolation(t, Extrapolation::Constant))
        .collect();
    let lin_ext_v: Vec<f64> = lin_t
        .iter()
        .map(|&t| fc_lin.evaluate_with_extrapolation(t, Extrapolation::Linear))
        .collect();

    // 3. BEZIER asymmetric non-uniform with overshoot
    let mut fc_bez_over = FCurve::new("location", 0);
    fc_bez_over.insert_keyframe(Keyframe {
        frame: 1.0,
        value: 0.0,
        interpolation: Interpolation::Bezier,
        handle_left: [-1.0, -2.0],
        handle_right: [3.0, 18.0],
    });
    fc_bez_over.insert_keyframe(Keyframe {
        frame: 9.0,
        value: 4.0,
        interpolation: Interpolation::Bezier,
        handle_left: [7.5, -14.0],
        handle_right: [12.0, 7.0],
    });
    let bez_over_t = [-3.0, 0.0, 1.0, 2.0, 3.25, 5.0, 6.75, 8.0, 9.0, 11.0, 15.0];
    let bez_over_v: Vec<f64> = bez_over_t
        .iter()
        .map(|&t| fc_bez_over.evaluate_with_extrapolation(t, Extrapolation::Linear))
        .collect();

    // 4. BEZIER BKE_fcurve_correct_bezpart (both handles > span)
    let mut fc_bez_both = FCurve::new("location", 0);
    fc_bez_both.insert_keyframe(Keyframe {
        frame: 1.0,
        value: 2.0,
        interpolation: Interpolation::Bezier,
        handle_left: [-1.0, -3.0],
        handle_right: [18.0, 13.0],
    });
    fc_bez_both.insert_keyframe(Keyframe {
        frame: 9.0,
        value: 6.0,
        interpolation: Interpolation::Bezier,
        handle_left: [-8.0, -13.0],
        handle_right: [12.0, 4.0],
    });
    let bez_both_t = [-3.0, 0.0, 1.0, 2.0, 3.25, 5.0, 7.75, 9.0, 10.0, 15.0];
    let bez_both_v: Vec<f64> = bez_both_t
        .iter()
        .map(|&t| fc_bez_both.evaluate_with_extrapolation(t, Extrapolation::Linear))
        .collect();

    // 5. BEZIER asymmetric correct_bezpart (only left handle > span)
    let mut fc_bez_asym = FCurve::new("location", 0);
    fc_bez_asym.insert_keyframe(Keyframe {
        frame: 2.0,
        value: 1.0,
        interpolation: Interpolation::Bezier,
        handle_left: [0.0, 0.0],
        handle_right: [22.0, 25.0],
    });
    fc_bez_asym.insert_keyframe(Keyframe {
        frame: 10.0,
        value: 5.0,
        interpolation: Interpolation::Bezier,
        handle_left: [8.0, 3.0],
        handle_right: [12.0, 6.0],
    });
    let bez_asym_t = [2.0, 3.0, 5.0, 7.0, 9.0, 10.0];
    let bez_asym_v: Vec<f64> = bez_asym_t
        .iter()
        .map(|&t| fc_bez_asym.evaluate_with_extrapolation(t, Extrapolation::Constant))
        .collect();

    // 6. BEZIER flat-value optimization
    let mut fc_bez_flat = FCurve::new("location", 0);
    fc_bez_flat.insert_keyframe(Keyframe {
        frame: 1.0,
        value: 3.5,
        interpolation: Interpolation::Bezier,
        handle_left: [0.0, 3.5],
        handle_right: [4.0, 3.5],
    });
    fc_bez_flat.insert_keyframe(Keyframe {
        frame: 9.0,
        value: 3.5,
        interpolation: Interpolation::Bezier,
        handle_left: [6.0, 3.5],
        handle_right: [10.0, 3.5],
    });
    let bez_flat_t = [1.0, 3.0, 5.0, 7.0, 9.0];
    let bez_flat_v: Vec<f64> = bez_flat_t.iter().map(|&t| fc_bez_flat.evaluate(t)).collect();

    // 7. BEZIER reversed handles (handle_right.x < k0.x, handle_left.x > k1.x)
    let mut fc_bez_rev = FCurve::new("location", 0);
    fc_bez_rev.insert_keyframe(Keyframe {
        frame: 1.0,
        value: 0.0,
        interpolation: Interpolation::Bezier,
        handle_left: [0.0, -1.0],
        handle_right: [-1.0, 2.0],
    });
    fc_bez_rev.insert_keyframe(Keyframe {
        frame: 9.0,
        value: 10.0,
        interpolation: Interpolation::Bezier,
        handle_left: [11.0, 8.0],
        handle_right: [10.0, 11.0],
    });
    let bez_rev_t = [1.0, 2.0, 5.0, 8.0, 9.0];
    let bez_rev_v: Vec<f64> = bez_rev_t.iter().map(|&t| fc_bez_rev.evaluate(t)).collect();

    // 8. Single-keyframe BEZIER linear extrapolation (Wave 282 Bug #1 fix)
    let mut fc_single_bez = FCurve::new("location", 0);
    fc_single_bez.insert_keyframe(Keyframe {
        frame: 5.0,
        value: 2.0,
        interpolation: Interpolation::Bezier,
        handle_left: [4.0, 0.0],
        handle_right: [6.0, 4.0],
    });
    let single_t = [3.0, 5.0, 7.0];
    let single_lin_v: Vec<f64> = single_t
        .iter()
        .map(|&t| fc_single_bez.evaluate_with_extrapolation(t, Extrapolation::Linear))
        .collect();
    let single_const_v: Vec<f64> = single_t
        .iter()
        .map(|&t| fc_single_bez.evaluate_with_extrapolation(t, Extrapolation::Constant))
        .collect();

    // 9. Extrapolation::Cycle vs CYCLES REPEAT (Wave 282 Bug #2 fix)
    let mut fc_cyc = FCurve::new("location", 2);
    fc_cyc.insert_keyframe(Keyframe::linear(2.0, 1.0));
    fc_cyc.insert_keyframe(Keyframe::linear(6.0, 5.0));
    let cyc_t = [-2.0, 0.0, 1.999, 2.0, 3.0, 5.999, 6.0, 7.0, 10.0];
    let cyc_v: Vec<f64> = cyc_t
        .iter()
        .map(|&t| fc_cyc.evaluate_with_extrapolation(t, Extrapolation::Cycle))
        .collect();

    // 10. CONSTANT endpoint inside LINEAR extrapolation curve
    let mut fc_cext = FCurve::new("location", 0);
    fc_cext.insert_keyframe(Keyframe::constant(2.0, 4.0));
    fc_cext.insert_keyframe(Keyframe::linear(6.0, 10.0));
    fc_cext.insert_keyframe(Keyframe::constant(10.0, -1.0));
    let cext_t = [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 14.0];
    let cext_v: Vec<f64> = cext_t
        .iter()
        .map(|&t| fc_cext.evaluate_with_extrapolation(t, Extrapolation::Linear))
        .collect();

    // 11. lib.rs NlaStrip / evaluate_nla_vec3
    let act_lib = make_lin_action("location", &[(0, [1.0, 5.0]), (1, [2.0, -2.0])]);
    let lib_strips = vec![NlaStrip {
        name: "S".into(),
        action: act_lib.clone(),
        frame_start: 0.0,
        frame_end: 12.0,
        scale: 1.5,
        repeat: 2.0,
        influence: 0.4,
    }];
    let lib_t = [-1.0, 0.0, 1.5, 4.0, 6.0, 7.5, 12.0, 13.0];
    let lib_nla_v: Vec<[f64; 3]> = lib_t
        .iter()
        .map(|&t| evaluate_nla_vec3(&lib_strips, "location", t, [0.0, 0.0, 30.0]))
        .collect();

    // 12. codex_w2_nla forward/reverse/fractional repeat/hold/mute/multi-clip
    let act_loc = make_lin_action("location", &[(0, [1.0, 5.0])]);
    let nla_t = [-1.0, 0.0, 1.25, 4.0, 6.0, 7.25, 12.0, 13.0];
    let forward: Vec<f64> = nla_t
        .iter()
        .map(|&t| {
            evaluate_channel(
                &[Track {
                    clips: vec![base_clip(&act_loc, Blend::Replace)],
                    mute: false,
                }],
                "location",
                ChannelKind::Additive,
                &[0.0; 3],
                t,
            )
            .unwrap()[0]
        })
        .collect();
    let reverse: Vec<f64> = nla_t
        .iter()
        .map(|&t| {
            evaluate_channel(
                &[Track {
                    clips: vec![Clip {
                        reverse: true,
                        ..base_clip(&act_loc, Blend::Replace)
                    }],
                    mute: false,
                }],
                "location",
                ChannelKind::Additive,
                &[0.0; 3],
                t,
            )
            .unwrap()[0]
        })
        .collect();
    let frac_t = [0.0, 4.0, 6.0, 8.0, 10.0];
    let frac_rep: Vec<f64> = frac_t
        .iter()
        .map(|&t| {
            let mut c = base_clip(&act_loc, Blend::Replace);
            c.scene_end = 10.0;
            c.scale = 1.0;
            c.repeat = 2.5;
            evaluate_channel(
                &[Track {
                    clips: vec![c],
                    mute: false,
                }],
                "location",
                ChannelKind::Additive,
                &[0.0; 3],
                t,
            )
            .unwrap()[0]
        })
        .collect();
    let hold_both: Vec<f64> = [-2.0, 0.0, 6.0, 12.0, 15.0]
        .iter()
        .map(|&t| {
            let mut c = base_clip(&act_loc, Blend::Replace);
            c.hold = Hold::Both;
            evaluate_channel(
                &[Track {
                    clips: vec![c],
                    mute: false,
                }],
                "location",
                ChannelKind::Additive,
                &[0.0; 3],
                t,
            )
            .unwrap()[0]
        })
        .collect();
    let muted_v = evaluate_channel(
        &[Track {
            clips: vec![base_clip(&act_loc, Blend::Replace)],
            mute: true,
        }],
        "location",
        ChannelKind::Additive,
        &[3.0, 4.0, 5.0],
        4.0,
    )
    .unwrap();

    // 13. blend_in / blend_out (non-overlapping and clamped)
    let act_ten = make_lin_action("location", &[(0, [10.0, 10.0])]);
    let bio_t = [-1.0, 0.0, 1.5, 3.0, 6.0, 8.0, 10.0, 12.0, 14.0];
    let bio_v: Vec<f64> = bio_t
        .iter()
        .map(|&t| {
            let mut c = base_clip(&act_ten, Blend::Replace);
            c.blend_in = 3.0;
            c.blend_out = 4.0;
            evaluate_channel(
                &[Track {
                    clips: vec![c],
                    mute: false,
                }],
                "location",
                ChannelKind::Additive,
                &[0.0; 3],
                t,
            )
            .unwrap()[0]
        })
        .collect();
    // Overlapping blend_in=8, blend_out=8 direct API (matches anim_sys.cc precedence)
    let bio_ov_v: Vec<f64> = [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0]
        .iter()
        .map(|&t| {
            let mut c = base_clip(&act_ten, Blend::Replace);
            c.blend_in = 8.0;
            c.blend_out = 8.0;
            evaluate_channel(
                &[Track {
                    clips: vec![c],
                    mute: false,
                }],
                "location",
                ChannelKind::Additive,
                &[0.0; 3],
                t,
            )
            .unwrap()[0]
        })
        .collect();

    // 14. All 5 NLA blend modes on location
    let upper_loc = make_lin_action("location", &[(0, [-0.2, 0.8]), (1, [2.0, -3.0])]);
    let blend_t = [1.25, 4.0, 6.0, 7.25, 12.0];
    let blend_modes = [
        ("REPLACE", Blend::Replace),
        ("ADD", Blend::Add),
        ("SUBTRACT", Blend::Subtract),
        ("MULTIPLY", Blend::Multiply),
        ("COMBINE", Blend::Combine),
    ];
    let mut blend_json = Vec::new();
    for (name, mode) in blend_modes {
        let rows: Vec<Vec<f64>> = blend_t
            .iter()
            .map(|&t| {
                let mut u = base_clip(&upper_loc, mode);
                u.influence = 0.37;
                evaluate_channel(
                    &[
                        Track {
                            clips: vec![base_clip(&act_loc, Blend::Replace)],
                            mute: false,
                        },
                        Track {
                            clips: vec![u],
                            mute: false,
                        },
                    ],
                    "location",
                    ChannelKind::Additive,
                    &[0.0; 3],
                    t,
                )
                .unwrap()
            })
            .collect();
        blend_json.push(format!("\"{name}\":{}", fmt_vec_list(&rows)));
    }

    // 15. Multiplicative COMBINE on scale
    let lower_s = make_lin_action("scale", &[(0, [1.5, 2.0]), (1, [0.5, 1.0]), (2, [1.0, 3.0])]);
    let upper_s = make_lin_action("scale", &[(0, [2.0, 4.0]), (2, [0.25, 0.5])]);
    let scale_rows: Vec<Vec<f64>> = blend_t
        .iter()
        .map(|&t| {
            let mut u = base_clip(&upper_s, Blend::Combine);
            u.influence = 0.37;
            evaluate_channel(
                &[
                    Track {
                        clips: vec![base_clip(&lower_s, Blend::Replace)],
                        mute: false,
                    },
                    Track {
                        clips: vec![u],
                        mute: false,
                    },
                ],
                "scale",
                ChannelKind::Multiplicative,
                &[1.0; 3],
                t,
            )
            .unwrap()
        })
        .collect();

    // 16. Quaternion COMBINE (+q and -q hemisphere sign)
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let q_low = make_lin_action(
        "rotation_quaternion",
        &[(0, [h, h]), (1, [h, h]), (2, [0.0, 0.0]), (3, [0.0, 0.0])],
    );
    let q_pos: Vec<[f64; 4]> = blend_t
        .iter()
        .map(|&t| {
            let qu = make_lin_action(
                "rotation_quaternion",
                &[(0, [h, h]), (1, [0.0, 0.0]), (2, [0.0, 0.0]), (3, [h, h])],
            );
            let mut u = base_clip(&qu, Blend::Combine);
            u.influence = 0.37;
            let v = evaluate_channel(
                &[
                    Track {
                        clips: vec![base_clip(&q_low, Blend::Replace)],
                        mute: false,
                    },
                    Track {
                        clips: vec![u],
                        mute: false,
                    },
                ],
                "rotation_quaternion",
                ChannelKind::Quaternion,
                &[1.0, 0.0, 0.0, 0.0],
                t,
            )
            .unwrap();
            [v[0], v[1], v[2], v[3]]
        })
        .collect();
    let q_neg: Vec<[f64; 4]> = blend_t
        .iter()
        .map(|&t| {
            let qu = make_lin_action(
                "rotation_quaternion",
                &[
                    (0, [-h, -h]),
                    (1, [0.0, 0.0]),
                    (2, [0.0, 0.0]),
                    (3, [-h, -h]),
                ],
            );
            let mut u = base_clip(&qu, Blend::Combine);
            u.influence = 0.37;
            let v = evaluate_channel(
                &[
                    Track {
                        clips: vec![base_clip(&q_low, Blend::Replace)],
                        mute: false,
                    },
                    Track {
                        clips: vec![u],
                        mute: false,
                    },
                ],
                "rotation_quaternion",
                ChannelKind::Quaternion,
                &[1.0, 0.0, 0.0, 0.0],
                t,
            )
            .unwrap();
            [v[0], v[1], v[2], v[3]]
        })
        .collect();

    // 17. SlottedAction multi-slot + collision suffix + copy_curve_from
    let mut sa = SlottedAction::new("W282Slots");
    sa.create_layer("Layer").unwrap();
    sa.create_keyframe_strip().unwrap();
    let dup_layer_err = sa.create_layer("L2").is_err();
    let dup_strip_err = sa.create_keyframe_strip().is_err();
    let s1 = sa.create_slot(TargetKind::Object, "Actor").unwrap();
    let s2 = sa.create_slot(TargetKind::Object, "Actor").unwrap();
    let s3 = sa.create_slot(TargetKind::Armature, "Rig").unwrap();
    sa.keyframe(s1, "location", 0, Keyframe::linear(1.0, 1.0)).unwrap();
    sa.keyframe(s1, "location", 0, Keyframe::linear(5.0, 9.0)).unwrap();
    sa.keyframe(s2, "location", 1, Keyframe::linear(1.0, -2.0)).unwrap();
    sa.keyframe(s2, "location", 1, Keyframe::linear(5.0, 6.0)).unwrap();
    let kind_mismatch_err = sa
        .evaluate_vec3(s3, TargetKind::Object, "location", 3.0, [0.0; 3])
        .is_err();
    let s1_eval = [1.0, 3.0, 5.0].map(|t| sa.evaluate_vec3(s1, TargetKind::Object, "location", t, [0.0; 3]).unwrap());
    let s2_eval = [1.0, 3.0, 5.0].map(|t| sa.evaluate_vec3(s2, TargetKind::Object, "location", t, [0.0; 3]).unwrap());

    let mut sa_dst = SlottedAction::new("Dst");
    sa_dst.insert_slot(SlotHandle(7), TargetKind::Object, "Copied").unwrap();
    let copied_first = sa_dst
        .copy_curve_from(&sa, s1, TargetKind::Object, "location", 0, SlotHandle(7), TargetKind::Object, "location")
        .unwrap();
    let copied_second = sa_dst
        .copy_curve_from(&sa, s2, TargetKind::Object, "location", 0, SlotHandle(7), TargetKind::Object, "location")
        .unwrap_or(false);
    let copied_skip = sa_dst
        .copy_curve_from(&sa, s1, TargetKind::Object, "location", 0, SlotHandle(7), TargetKind::Object, "location")
        .unwrap();
    let dst_val = sa_dst.evaluate_vec3(SlotHandle(7), TargetKind::Object, "location", 3.0, [0.0; 3]).unwrap()[0];

    // 18. Trajectory diagnostics analytic check
    let traj = analyze_trajectory(
        &[
            (1.0, [0.0, 0.0, 0.5]),
            (2.0, [1.0, 0.0, -0.25]),
            (3.0, [11.0, 0.0, 0.5]),
        ],
        24.0,
        0.0,
        100.0,
    );
    let traj_has_ground = traj.anomalies.iter().any(|a| a.kind == "ground_penetration");
    let traj_has_tp = traj.anomalies.iter().any(|a| a.kind == "velocity_spike_or_teleport");

    println!(
        "{{\
\"const_t\":{const_t},\"const_v\":{const_v},\
\"lin_t\":{lin_t},\"lin_const_v\":{lin_const_v},\"lin_ext_v\":{lin_ext_v},\
\"bez_over_t\":{bez_over_t},\"bez_over_v\":{bez_over_v},\
\"bez_both_t\":{bez_both_t},\"bez_both_v\":{bez_both_v},\
\"bez_asym_t\":{bez_asym_t},\"bez_asym_v\":{bez_asym_v},\
\"bez_flat_t\":{bez_flat_t},\"bez_flat_v\":{bez_flat_v},\
\"bez_rev_t\":{bez_rev_t},\"bez_rev_v\":{bez_rev_v},\
\"single_t\":{single_t},\"single_lin_v\":{single_lin_v},\"single_const_v\":{single_const_v},\
\"cyc_t\":{cyc_t},\"cyc_v\":{cyc_v},\
\"cext_t\":{cext_t},\"cext_v\":{cext_v},\
\"lib_t\":{lib_t},\"lib_nla_v\":{lib_nla_v},\
\"nla_t\":{nla_t},\"forward\":{forward},\"reverse\":{reverse},\
\"frac_t\":{frac_t},\"frac_rep\":{frac_rep},\
\"hold_both\":{hold_both},\"muted_v\":{muted_v},\
\"bio_t\":{bio_t},\"bio_v\":{bio_v},\"bio_ov_v\":{bio_ov_v},\
\"blend\":{{{blend}}},\
\"scale\":{scale_rows},\
\"q_pos\":{q_pos},\"q_neg\":{q_neg},\
\"slots\":{{\"s1_id\":\"{}\",\"s2_id\":\"{}\",\"s3_id\":\"{}\",\"dup_layer_err\":{dup_layer_err},\"dup_strip_err\":{dup_strip_err},\"kind_mismatch_err\":{kind_mismatch_err},\"s1_eval\":{},\"s2_eval\":{},\"copied_first\":{copied_first},\"copied_second\":{copied_second},\"copied_skip\":{copied_skip},\"dst_val\":{dst_val:.17}}},\
\"traj\":{{\"total_dist\":{:.17},\"max_speed\":{:.17},\"max_accel\":{:.17},\"has_ground\":{traj_has_ground},\"has_tp\":{traj_has_tp}}}\
}}",
        sa.slot(s1).unwrap().identifier,
        sa.slot(s2).unwrap().identifier,
        sa.slot(s3).unwrap().identifier,
        fmt_arr3_list(&s1_eval),
        fmt_arr3_list(&s2_eval),
        traj.total_distance_m,
        traj.max_speed_mps,
        traj.max_accel_mps2,
        const_t = fmt_f64_slice(&const_t),
        const_v = fmt_f64_slice(&const_v),
        lin_t = fmt_f64_slice(&lin_t),
        lin_const_v = fmt_f64_slice(&lin_const_v),
        lin_ext_v = fmt_f64_slice(&lin_ext_v),
        bez_over_t = fmt_f64_slice(&bez_over_t),
        bez_over_v = fmt_f64_slice(&bez_over_v),
        bez_both_t = fmt_f64_slice(&bez_both_t),
        bez_both_v = fmt_f64_slice(&bez_both_v),
        bez_asym_t = fmt_f64_slice(&bez_asym_t),
        bez_asym_v = fmt_f64_slice(&bez_asym_v),
        bez_flat_t = fmt_f64_slice(&bez_flat_t),
        bez_flat_v = fmt_f64_slice(&bez_flat_v),
        bez_rev_t = fmt_f64_slice(&bez_rev_t),
        bez_rev_v = fmt_f64_slice(&bez_rev_v),
        single_t = fmt_f64_slice(&single_t),
        single_lin_v = fmt_f64_slice(&single_lin_v),
        single_const_v = fmt_f64_slice(&single_const_v),
        cyc_t = fmt_f64_slice(&cyc_t),
        cyc_v = fmt_f64_slice(&cyc_v),
        cext_t = fmt_f64_slice(&cext_t),
        cext_v = fmt_f64_slice(&cext_v),
        lib_t = fmt_f64_slice(&lib_t),
        lib_nla_v = fmt_arr3_list(&lib_nla_v),
        nla_t = fmt_f64_slice(&nla_t),
        forward = fmt_f64_slice(&forward),
        reverse = fmt_f64_slice(&reverse),
        frac_t = fmt_f64_slice(&frac_t),
        frac_rep = fmt_f64_slice(&frac_rep),
        hold_both = fmt_f64_slice(&hold_both),
        muted_v = fmt_f64_slice(&muted_v),
        bio_t = fmt_f64_slice(&bio_t),
        bio_v = fmt_f64_slice(&bio_v),
        bio_ov_v = fmt_f64_slice(&bio_ov_v),
        blend = blend_json.join(","),
        scale_rows = fmt_vec_list(&scale_rows),
        q_pos = fmt_arr4_list(&q_pos),
        q_neg = fmt_arr4_list(&q_neg),
    );
}

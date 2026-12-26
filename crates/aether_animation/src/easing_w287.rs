//! Blender 5.2.2 LTS F-Curve easing interpolations and `CYCLES` modifier.
//!
//! Reference sources (read-only in `upstream/blender/`):
//! - `source/blender/blenlib/intern/easing.cc` (`BLI_easing_*`, lines 1-365)
//! - `source/blender/blenkernel/intern/fcurve.cc` (`fcurve_eval_keyframes_interpolate`, lines 2036-2297)
//! - `source/blender/blenkernel/intern/fmodifier.cc` (`fcm_cycles_time` / `fcm_cycles_evaluate`, lines 620-778)

use crate::{eval_bezier_segment, Extrapolation, Interpolation, Keyframe};
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI};

/// Full Blender 5.2.2 LTS keyframe interpolation enum (superset of [`Interpolation`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EasingInterpolation {
    Constant,
    Linear,
    Bezier,
    Sine,
    Quad,
    Cubic,
    Quart,
    Quint,
    Expo,
    Circ,
    Back,
    Bounce,
    Elastic,
}

/// Blender 5.2.2 LTS keyframe easing type (`BEZT_IPO_EASE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EasingMode {
    #[default]
    Auto,
    EaseIn,
    EaseOut,
    EaseInOut,
}

/// Keyframe with full Blender easing parameters (`back`, `amplitude`, `period`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct EasingKeyframe {
    pub frame: f64,
    pub value: f64,
    pub interpolation: EasingInterpolation,
    pub easing: EasingMode,
    pub handle_left: [f64; 2],
    pub handle_right: [f64; 2],
    /// Overshoot factor for `BACK` interpolation (Blender default `1.70158`).
    pub back: f32,
    /// Amplitude for `ELASTIC` interpolation (`0.0` uses `change`).
    pub amplitude: f32,
    /// Period for `ELASTIC` interpolation (`0.0` uses `duration * 0.3` or `duration * 0.45` for in-out).
    pub period: f32,
}

impl EasingKeyframe {
    pub const DEFAULT_BACK: f32 = 1.70158;

    pub fn new(frame: f64, value: f64, interpolation: EasingInterpolation, easing: EasingMode) -> Self {
        Self {
            frame,
            value,
            interpolation,
            easing,
            handle_left: [frame - 1.0, value],
            handle_right: [frame + 1.0, value],
            back: Self::DEFAULT_BACK,
            amplitude: 0.0,
            period: 0.0,
        }
    }

    pub fn with_back(mut self, back: f32) -> Self {
        self.back = back;
        self
    }

    pub fn with_elastic(mut self, amplitude: f32, period: f32) -> Self {
        self.amplitude = amplitude;
        self.period = period;
        self
    }

    fn as_base_keyframe(self) -> Keyframe {
        let interpolation = match self.interpolation {
            EasingInterpolation::Constant => Interpolation::Constant,
            EasingInterpolation::Linear => Interpolation::Linear,
            EasingInterpolation::Bezier => Interpolation::Bezier,
            _ => Interpolation::Linear,
        };
        Keyframe {
            frame: self.frame,
            value: self.value,
            interpolation,
            handle_left: self.handle_left,
            handle_right: self.handle_right,
        }
    }
}

/// Blender `FMod_Cycles` mode (`FCM_EXTRAPOLATE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CyclesMode {
    #[default]
    None,
    Repeat,
    RepeatOffset,
    Mirror,
}

/// Blender `FMod_Cycles` modifier matching `fmodifier.cc:620-778`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CyclesModifier {
    pub mode_before: CyclesMode,
    /// `0` means infinite cycles before first keyframe; `> 0` limits cycle count.
    pub cycles_before: i32,
    pub mode_after: CyclesMode,
    /// `0` means infinite cycles after last keyframe; `> 0` limits cycle count.
    pub cycles_after: i32,
}

/// F-Curve supporting all Blender easing modes and an optional `CYCLES` modifier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EasingFCurve {
    pub data_path: String,
    pub array_index: usize,
    pub keyframes: Vec<EasingKeyframe>,
    #[serde(default)]
    pub extrapolation: Extrapolation,
    #[serde(default)]
    pub cycles: Option<CyclesModifier>,
}

impl EasingFCurve {
    pub fn new(data_path: impl Into<String>, array_index: usize) -> Self {
        Self {
            data_path: data_path.into(),
            array_index,
            keyframes: Vec::new(),
            extrapolation: Extrapolation::Constant,
            cycles: None,
        }
    }

    pub fn insert_keyframe(&mut self, kf: EasingKeyframe) {
        if let Some(existing) = self.keyframes.iter_mut().find(|k| (k.frame - kf.frame).abs() < 1e-9) {
            *existing = kf;
        } else {
            self.keyframes.push(kf);
            self.keyframes.sort_by(|a, b| a.frame.total_cmp(&b.frame));
        }
    }

    /// Evaluate the F-Curve at `frame`, applying `CYCLES` modifier before/after if present.
    pub fn evaluate(&self, frame: f64) -> f64 {
        if self.keyframes.is_empty() {
            return 0.0;
        }
        let first = &self.keyframes[0];
        let last = &self.keyframes[self.keyframes.len() - 1];
        let mut eval_t = frame as f32;
        let mut cycyofs = 0.0_f32;

        if let Some(cyc) = self.cycles {
            let (mapped_t, yofs) = fcm_cycles_time(
                first.frame as f32,
                first.value as f32,
                last.frame as f32,
                last.value as f32,
                &cyc,
                eval_t,
            );
            eval_t = mapped_t;
            cycyofs = yofs;
        }

        let val = self.eval_keyframes(eval_t as f64);
        (val as f32 + cycyofs) as f64
    }

    fn eval_keyframes(&self, frame: f64) -> f64 {
        let n = self.keyframes.len();
        let first = &self.keyframes[0];
        let last = &self.keyframes[n - 1];

        if frame <= first.frame {
            return match self.extrapolation {
                Extrapolation::Constant | Extrapolation::Cycle => first.value,
                Extrapolation::Linear => {
                    let slope = match first.interpolation {
                        EasingInterpolation::Bezier => {
                            let dx = first.handle_left[0] - first.frame;
                            if dx.abs() > 1e-9 {
                                (first.handle_left[1] - first.value) / dx
                            } else {
                                0.0
                            }
                        }
                        EasingInterpolation::Linear if n >= 2 => {
                            let next = &self.keyframes[1];
                            (next.value - first.value) / (next.frame - first.frame).max(1e-12)
                        }
                        _ => 0.0,
                    };
                    first.value + slope * (frame - first.frame)
                }
            };
        }

        if frame >= last.frame {
            return match self.extrapolation {
                Extrapolation::Constant | Extrapolation::Cycle => last.value,
                Extrapolation::Linear => {
                    let slope = match last.interpolation {
                        EasingInterpolation::Bezier => {
                            let dx = last.handle_right[0] - last.frame;
                            if dx.abs() > 1e-9 {
                                (last.handle_right[1] - last.value) / dx
                            } else {
                                0.0
                            }
                        }
                        EasingInterpolation::Linear if n >= 2 => {
                            let prev = &self.keyframes[n - 2];
                            (last.value - prev.value) / (last.frame - prev.frame).max(1e-12)
                        }
                        _ => 0.0,
                    };
                    last.value + slope * (frame - last.frame)
                }
            };
        }

        // Exact keyframe check matching `BKE_fcurve_bezt_binarysearch_index_ex(..., 0.0001, &exact)`.
        let at = self.keyframes.partition_point(|k| k.frame < frame);
        if at < n && (self.keyframes[at].frame - frame).abs() < 1e-4 {
            return self.keyframes[at].value;
        }
        if at > 0 && (self.keyframes[at - 1].frame - frame).abs() < 1e-4 {
            return self.keyframes[at - 1].value;
        }

        let prev = &self.keyframes[at.saturating_sub(1)];
        let next = &self.keyframes[at.min(n - 1)];
        let begin = prev.value as f32;
        let change = (next.value - prev.value) as f32;
        let duration = (next.frame - prev.frame) as f32;
        let time = (frame - prev.frame) as f32;

        if duration == 0.0 || prev.interpolation == EasingInterpolation::Constant {
            return prev.value;
        }
        if prev.interpolation == EasingInterpolation::Bezier {
            return eval_bezier_segment(&prev.as_base_keyframe(), &next.as_base_keyframe(), frame);
        }
        eval_easing(
            prev.interpolation,
            prev.easing,
            time,
            begin,
            change,
            duration,
            prev.back,
            prev.amplitude,
            prev.period,
        ) as f64
    }
}

/// Exact port of `fmodifier.cc::fcm_cycles_time` (lines 620-768).
/// Returns `(remapped_evaltime, y_offset)`.
pub fn fcm_cycles_time(
    first_x: f32,
    first_y: f32,
    last_x: f32,
    last_y: f32,
    mod_data: &CyclesModifier,
    mut evaltime: f32,
) -> (f32, f32) {
    let side: i32;
    let mode: CyclesMode;
    let cycles: i32;
    let ofs: f32;

    if evaltime < first_x {
        if mod_data.mode_before == CyclesMode::None {
            return (evaltime, 0.0);
        }
        side = -1;
        mode = mod_data.mode_before;
        cycles = mod_data.cycles_before;
        ofs = first_x;
    } else if evaltime > last_x {
        if mod_data.mode_after == CyclesMode::None {
            return (evaltime, 0.0);
        }
        side = 1;
        mode = mod_data.mode_after;
        cycles = mod_data.cycles_after;
        ofs = last_x;
    } else {
        return (evaltime, 0.0);
    }

    let cycdx = last_x - first_x;
    let cycdy = last_y - first_y;
    if cycdx == 0.0 {
        return (evaltime, 0.0);
    }

    // Double precision cycle calculation per Blender #119360.
    let cycle = (side as f64) * (evaltime as f64 - ofs as f64) / (cycdx as f64);
    let cyct = (evaltime - ofs) % cycdx; // matches C fmodf/fmod

    if cycles != 0 && cycle > (cycles as f64) {
        return (evaltime, 0.0);
    }

    let mut cycyofs = 0.0_f32;
    if mode == CyclesMode::RepeatOffset {
        cycyofs = if side < 0 {
            ((evaltime - ofs) / cycdx).floor()
        } else {
            ((evaltime - ofs) / cycdx).ceil()
        };
        cycyofs *= cycdy;
    }

    if cyct == 0.0 {
        evaltime = if side == 1 { last_x } else { first_x };
        if mode == CyclesMode::Mirror && ((cycle as i32) % 2 != 0) {
            evaltime = if side == 1 { first_x } else { last_x };
        }
    } else if mode == CyclesMode::Mirror && (((cycle + 1.0) as i32) % 2 != 0) {
        evaltime = if side < 0 {
            first_x - cyct
        } else {
            last_x - cyct
        };
    } else {
        evaltime = first_x + cyct;
    }

    if evaltime < first_x {
        evaltime += cycdx;
    }

    let out_yofs = if mode == CyclesMode::RepeatOffset {
        cycyofs
    } else {
        0.0
    };
    (evaltime, out_yofs)
}

/// Evaluate any Blender 5.2.2 LTS easing curve (`blenlib/intern/easing.cc` + `fcurve.cc`).
#[allow(clippy::too_many_arguments)]
pub fn eval_easing(
    interp: EasingInterpolation,
    easing: EasingMode,
    time: f32,
    begin: f32,
    change: f32,
    duration: f32,
    back: f32,
    amplitude: f32,
    period: f32,
) -> f32 {
    let resolved = resolve_auto_easing(interp, easing);
    match interp {
        EasingInterpolation::Constant => begin,
        EasingInterpolation::Linear | EasingInterpolation::Bezier => {
            change * time / duration + begin
        }
        EasingInterpolation::Back => match resolved {
            EasingMode::EaseIn => back_ease_in(time, begin, change, duration, back),
            EasingMode::EaseOut => back_ease_out(time, begin, change, duration, back),
            _ => back_ease_in_out(time, begin, change, duration, back),
        },
        EasingInterpolation::Bounce => match resolved {
            EasingMode::EaseIn => bounce_ease_in(time, begin, change, duration),
            EasingMode::EaseOut => bounce_ease_out(time, begin, change, duration),
            _ => bounce_ease_in_out(time, begin, change, duration),
        },
        EasingInterpolation::Circ => match resolved {
            EasingMode::EaseIn => circ_ease_in(time, begin, change, duration),
            EasingMode::EaseOut => circ_ease_out(time, begin, change, duration),
            _ => circ_ease_in_out(time, begin, change, duration),
        },
        EasingInterpolation::Cubic => match resolved {
            EasingMode::EaseIn => cubic_ease_in(time, begin, change, duration),
            EasingMode::EaseOut => cubic_ease_out(time, begin, change, duration),
            _ => cubic_ease_in_out(time, begin, change, duration),
        },
        EasingInterpolation::Elastic => match resolved {
            EasingMode::EaseIn => {
                elastic_ease_in(time, begin, change, duration, amplitude, period)
            }
            EasingMode::EaseOut => {
                elastic_ease_out(time, begin, change, duration, amplitude, period)
            }
            _ => elastic_ease_in_out(time, begin, change, duration, amplitude, period),
        },
        EasingInterpolation::Expo => match resolved {
            EasingMode::EaseIn => expo_ease_in(time, begin, change, duration),
            EasingMode::EaseOut => expo_ease_out(time, begin, change, duration),
            _ => expo_ease_in_out(time, begin, change, duration),
        },
        EasingInterpolation::Quad => match resolved {
            EasingMode::EaseIn => quad_ease_in(time, begin, change, duration),
            EasingMode::EaseOut => quad_ease_out(time, begin, change, duration),
            _ => quad_ease_in_out(time, begin, change, duration),
        },
        EasingInterpolation::Quart => match resolved {
            EasingMode::EaseIn => quart_ease_in(time, begin, change, duration),
            EasingMode::EaseOut => quart_ease_out(time, begin, change, duration),
            _ => quart_ease_in_out(time, begin, change, duration),
        },
        EasingInterpolation::Quint => match resolved {
            EasingMode::EaseIn => quint_ease_in(time, begin, change, duration),
            EasingMode::EaseOut => quint_ease_out(time, begin, change, duration),
            _ => quint_ease_in_out(time, begin, change, duration),
        },
        EasingInterpolation::Sine => match resolved {
            EasingMode::EaseIn => sine_ease_in(time, begin, change, duration),
            EasingMode::EaseOut => sine_ease_out(time, begin, change, duration),
            _ => sine_ease_in_out(time, begin, change, duration),
        },
    }
}

/// Match `fcurve.cc:2152-2290` `AUTO` easing resolution.
pub fn resolve_auto_easing(interp: EasingInterpolation, easing: EasingMode) -> EasingMode {
    if easing != EasingMode::Auto {
        return easing;
    }
    match interp {
        EasingInterpolation::Back | EasingInterpolation::Bounce | EasingInterpolation::Elastic => {
            EasingMode::EaseOut
        }
        _ => EasingMode::EaseIn,
    }
}

fn back_ease_in(mut t: f32, b: f32, c: f32, d: f32, overshoot: f32) -> f32 {
    t /= d;
    c * t * t * ((overshoot + 1.0) * t - overshoot) + b
}

fn back_ease_out(mut t: f32, b: f32, c: f32, d: f32, overshoot: f32) -> f32 {
    t = t / d - 1.0;
    c * (t * t * ((overshoot + 1.0) * t + overshoot) + 1.0) + b
}

fn back_ease_in_out(mut t: f32, b: f32, c: f32, d: f32, mut overshoot: f32) -> f32 {
    overshoot *= 1.525;
    t /= d / 2.0;
    if t < 1.0 {
        return c / 2.0 * (t * t * ((overshoot + 1.0) * t - overshoot)) + b;
    }
    t -= 2.0;
    c / 2.0 * (t * t * ((overshoot + 1.0) * t + overshoot) + 2.0) + b
}

fn bounce_ease_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d;
    if t < (1.0 / 2.75) {
        return c * (7.5625 * t * t) + b;
    }
    if t < (2.0 / 2.75) {
        t -= 1.5 / 2.75;
        return c * ((7.5625 * t) * t + 0.75) + b;
    }
    if t < (2.5 / 2.75) {
        t -= 2.25 / 2.75;
        return c * ((7.5625 * t) * t + 0.9375) + b;
    }
    t -= 2.625 / 2.75;
    c * ((7.5625 * t) * t + 0.984375) + b
}

fn bounce_ease_in(t: f32, b: f32, c: f32, d: f32) -> f32 {
    c - bounce_ease_out(d - t, 0.0, c, d) + b
}

fn bounce_ease_in_out(t: f32, b: f32, c: f32, d: f32) -> f32 {
    if t < d / 2.0 {
        return bounce_ease_in(t * 2.0, 0.0, c, d) * 0.5 + b;
    }
    bounce_ease_out(t * 2.0 - d, 0.0, c, d) * 0.5 + c * 0.5 + b
}

fn circ_ease_in(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d;
    -c * ((1.0 - t * t).sqrt() - 1.0) + b
}

fn circ_ease_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t = t / d - 1.0;
    c * (1.0 - t * t).sqrt() + b
}

fn circ_ease_in_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d / 2.0;
    if t < 1.0 {
        return -c / 2.0 * ((1.0 - t * t).sqrt() - 1.0) + b;
    }
    t -= 2.0;
    c / 2.0 * ((1.0 - t * t).sqrt() + 1.0) + b
}

fn cubic_ease_in(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d;
    c * t * t * t + b
}

fn cubic_ease_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t = t / d - 1.0;
    c * (t * t * t + 1.0) + b
}

fn cubic_ease_in_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d / 2.0;
    if t < 1.0 {
        return c / 2.0 * t * t * t + b;
    }
    t -= 2.0;
    c / 2.0 * (t * t * t + 2.0) + b
}

fn elastic_blend(t: f32, c: f32, d: f32, amplitude: f32, s: f32, mut f: f32) -> f32 {
    if c != 0.0 {
        let th = s.abs();
        if amplitude != 0.0 {
            f *= amplitude / c.abs();
        } else {
            f = 0.0;
        }
        let abs_td = (t * d).abs();
        if abs_td < th {
            let l = abs_td / th;
            f = (f * l) + (1.0 - l);
        }
    }
    f
}

fn elastic_ease_in(mut t: f32, b: f32, c: f32, d: f32, mut amp: f32, mut per: f32) -> f32 {
    if t == 0.0 {
        return b;
    }
    t /= d;
    if t == 1.0 {
        return b + c;
    }
    t -= 1.0;
    if per == 0.0 {
        per = d * 0.3;
    }
    let mut f = 1.0_f32;
    let s = if amp == 0.0 || amp < c.abs() {
        let s = per / 4.0;
        f = elastic_blend(t, c, d, amp, s, f);
        amp = c;
        s
    } else {
        per / (2.0 * PI) * (c / amp).asin()
    };
    (-f * (amp * 2.0_f32.powf(10.0 * t) * ((t * d - s) * (2.0 * PI) / per).sin())) + b
}

fn elastic_ease_out(mut t: f32, b: f32, c: f32, d: f32, mut amp: f32, mut per: f32) -> f32 {
    if t == 0.0 {
        return b;
    }
    t /= d;
    if t == 1.0 {
        return b + c;
    }
    t = -t;
    if per == 0.0 {
        per = d * 0.3;
    }
    let mut f = 1.0_f32;
    let s = if amp == 0.0 || amp < c.abs() {
        let s = per / 4.0;
        f = elastic_blend(t, c, d, amp, s, f);
        amp = c;
        s
    } else {
        per / (2.0 * PI) * (c / amp).asin()
    };
    (f * (amp * 2.0_f32.powf(10.0 * t) * ((t * d - s) * (2.0 * PI) / per).sin())) + c + b
}

fn elastic_ease_in_out(mut t: f32, b: f32, c: f32, d: f32, mut amp: f32, mut per: f32) -> f32 {
    if t == 0.0 {
        return b;
    }
    t /= d / 2.0;
    if t == 2.0 {
        return b + c;
    }
    t -= 1.0;
    if per == 0.0 {
        per = d * (0.3 * 1.5);
    }
    let mut f = 1.0_f32;
    let s = if amp == 0.0 || amp < c.abs() {
        let s = per / 4.0;
        f = elastic_blend(t, c, d, amp, s, f);
        amp = c;
        s
    } else {
        per / (2.0 * PI) * (c / amp).asin()
    };
    if t < 0.0 {
        f *= -0.5;
        return (f * (amp * 2.0_f32.powf(10.0 * t) * ((t * d - s) * (2.0 * PI) / per).sin())) + b;
    }
    t = -t;
    f *= 0.5;
    (f * (amp * 2.0_f32.powf(10.0 * t) * ((t * d - s) * (2.0 * PI) / per).sin())) + c + b
}

const POW_MIN: f32 = 0.0009765625; // 2^(-10)
const POW_SCALE: f32 = 1.0 / (1.0 - POW_MIN);

fn expo_ease_in(t: f32, b: f32, c: f32, d: f32) -> f32 {
    if t == 0.0 {
        return b;
    }
    c * (2.0_f32.powf(10.0 * (t / d - 1.0)) - POW_MIN) * POW_SCALE + b
}

fn expo_ease_out(t: f32, b: f32, c: f32, d: f32) -> f32 {
    if t == 0.0 {
        return b;
    }
    c * (1.0 - (2.0_f32.powf(-10.0 * t / d) - POW_MIN) * POW_SCALE) + b
}

fn expo_ease_in_out(t: f32, b: f32, c: f32, d: f32) -> f32 {
    let dh = d / 2.0;
    let ch = c / 2.0;
    if t <= dh {
        return expo_ease_in(t, b, ch, dh);
    }
    expo_ease_out(t - dh, b + ch, ch, dh)
}

fn quad_ease_in(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d;
    c * t * t + b
}

fn quad_ease_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d;
    -c * t * (t - 2.0) + b
}

fn quad_ease_in_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d / 2.0;
    if t < 1.0 {
        return c / 2.0 * t * t + b;
    }
    t -= 1.0;
    -c / 2.0 * (t * (t - 2.0) - 1.0) + b
}

fn quart_ease_in(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d;
    c * t * t * t * t + b
}

fn quart_ease_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t = t / d - 1.0;
    -c * (t * t * t * t - 1.0) + b
}

fn quart_ease_in_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d / 2.0;
    if t < 1.0 {
        return c / 2.0 * t * t * t * t + b;
    }
    t -= 2.0;
    -c / 2.0 * (t * t * t * t - 2.0) + b
}

fn quint_ease_in(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d;
    c * t * t * t * t * t + b
}

fn quint_ease_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t = t / d - 1.0;
    c * (t * t * t * t * t + 1.0) + b
}

fn quint_ease_in_out(mut t: f32, b: f32, c: f32, d: f32) -> f32 {
    t /= d / 2.0;
    if t < 1.0 {
        return c / 2.0 * t * t * t * t * t + b;
    }
    t -= 2.0;
    c / 2.0 * (t * t * t * t * t + 2.0) + b
}

fn sine_ease_in(t: f32, b: f32, c: f32, d: f32) -> f32 {
    -c * (t / d * FRAC_PI_2).cos() + c + b
}

fn sine_ease_out(t: f32, b: f32, c: f32, d: f32) -> f32 {
    c * (t / d * FRAC_PI_2).sin() + b
}

fn sine_ease_in_out(t: f32, b: f32, c: f32, d: f32) -> f32 {
    -c / 2.0 * ((PI * t / d).cos() - 1.0) + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_easings_hit_endpoints_and_auto_defaults() {
        let interps = [
            EasingInterpolation::Sine,
            EasingInterpolation::Quad,
            EasingInterpolation::Cubic,
            EasingInterpolation::Quart,
            EasingInterpolation::Quint,
            EasingInterpolation::Expo,
            EasingInterpolation::Circ,
            EasingInterpolation::Back,
            EasingInterpolation::Bounce,
            EasingInterpolation::Elastic,
        ];
        let modes = [
            EasingMode::Auto,
            EasingMode::EaseIn,
            EasingMode::EaseOut,
            EasingMode::EaseInOut,
        ];
        for &ip in &interps {
            for &m in &modes {
                let v0 = eval_easing(ip, m, 0.0, 2.0, 8.0, 10.0, 1.70158, 0.0, 0.0);
                let v1 = eval_easing(ip, m, 10.0, 2.0, 8.0, 10.0, 1.70158, 0.0, 0.0);
                let vm = eval_easing(ip, m, 5.0, 2.0, 8.0, 10.0, 1.70158, 0.0, 0.0);
                assert!((v0 - 2.0).abs() < 1e-4, "{ip:?}/{m:?} v0={v0}");
                assert!((v1 - 10.0).abs() < 1e-4, "{ip:?}/{m:?} v1={v1}");
                assert!(vm.is_finite(), "{ip:?}/{m:?} vm={vm}");
            }
        }
        assert_eq!(resolve_auto_easing(EasingInterpolation::Back, EasingMode::Auto), EasingMode::EaseOut);
        assert_eq!(resolve_auto_easing(EasingInterpolation::Bounce, EasingMode::Auto), EasingMode::EaseOut);
        assert_eq!(resolve_auto_easing(EasingInterpolation::Elastic, EasingMode::Auto), EasingMode::EaseOut);
        assert_eq!(resolve_auto_easing(EasingInterpolation::Cubic, EasingMode::Auto), EasingMode::EaseIn);
    }

    #[test]
    fn cycles_repeat_offset_mirror_and_finite_counts() {
        let mut fc = EasingFCurve::new("location", 0);
        fc.insert_keyframe(EasingKeyframe::new(2.0, 1.0, EasingInterpolation::Linear, EasingMode::Auto));
        fc.insert_keyframe(EasingKeyframe::new(6.0, 5.0, EasingInterpolation::Linear, EasingMode::Auto));
        fc.cycles = Some(CyclesModifier {
            mode_before: CyclesMode::RepeatOffset,
            cycles_before: 2,
            mode_after: CyclesMode::Mirror,
            cycles_after: 2,
        });
        // Before first key: 1 cycle back at -1 -> 1.0 + (-4.0) + 1.0 = -2.0
        assert!((fc.evaluate(-1.0) - (-2.0)).abs() < 1e-5);
        // Past finite cycles_before=2 (frame -7 -> cycle=2.25 > 2): falls back to constant 1.0
        assert!((fc.evaluate(-7.0) - 1.0).abs() < 1e-5);
        // After last key: mirror cycle 1 reversed at 7 -> frame 5 -> value 4.0
        assert!((fc.evaluate(7.0) - 4.0).abs() < 1e-5);
        // Mirror boundary at 10 -> cycle=1 -> first key value 1.0
        assert!((fc.evaluate(10.0) - 1.0).abs() < 1e-5);
        // Past finite cycles_after=2 (frame 15 -> cycle=2.25 > 2): falls back to constant 5.0
        assert!((fc.evaluate(15.0) - 5.0).abs() < 1e-5);
    }
}

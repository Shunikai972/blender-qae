#![forbid(unsafe_code)]
//! Animation engine modeled on Blender `source/blender/animrig/` and `fcurve.cc`:
//! - `Interpolation`: `CONSTANT`, `LINEAR`, `BEZIER` (exact cubic Hermite/Bézier root-finding)
//! - `FCurve`, `Keyframe`, `Action`
//! - Temporal perception diagnostics: velocity, acceleration, discontinuities/teleports,
//!   ground penetration, foot-sliding metric, and trajectory sampling.

pub mod codex_w2_nla;
pub mod codex_w2_slots;
pub mod easing_w287;

use aether_math::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Interpolation {
    Constant,
    Linear,
    Bezier,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Keyframe {
    pub frame: f64,
    pub value: f64,
    pub interpolation: Interpolation,
    pub handle_left: [f64; 2],
    pub handle_right: [f64; 2],
}

impl Keyframe {
    pub fn linear(frame: f64, value: f64) -> Self {
        Self {
            frame,
            value,
            interpolation: Interpolation::Linear,
            handle_left: [frame - 1.0, value],
            handle_right: [frame + 1.0, value],
        }
    }

    pub fn constant(frame: f64, value: f64) -> Self {
        Self {
            frame,
            value,
            interpolation: Interpolation::Constant,
            handle_left: [frame - 1.0, value],
            handle_right: [frame + 1.0, value],
        }
    }

    pub fn bezier_auto(frame: f64, value: f64, handle_dx: f64) -> Self {
        Self {
            frame,
            value,
            interpolation: Interpolation::Bezier,
            handle_left: [frame - handle_dx, value],
            handle_right: [frame + handle_dx, value],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FCurve {
    pub data_path: String,
    pub array_index: usize,
    pub keyframes: Vec<Keyframe>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Extrapolation {
    #[default]
    Constant,
    Linear,
    Cycle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NlaStrip {
    pub name: String,
    pub action: Action,
    pub frame_start: f64,
    pub frame_end: f64,
    pub scale: f64,
    pub repeat: f64,
    pub influence: f64,
}

impl NlaStrip {
    pub fn evaluate_vec3(&self, data_path: &str, frame: f64, default: [f64; 3]) -> Option<[f64; 3]> {
        if frame < self.frame_start || frame > self.frame_end {
            return None;
        }
        let scale = if self.scale==0. {1.} else {self.scale.abs()};
        let local = (frame - self.frame_start) / scale;
        let span = self
            .action
            .fcurves
            .iter()
            .filter_map(|c| {
                if c.keyframes.len() >= 2 {
                    Some((c.keyframes.first()?.frame, c.keyframes.last()?.frame))
                } else {
                    None
                }
            })
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), (x, y)| (a.min(x), b.max(y)));
        let sample_f = if span.1 > span.0 {
            let len = span.1 - span.0;
            if (frame-self.frame_end).abs()<1e-7 && self.repeat.fract()==0.{span.1}
            else{span.0+local.rem_euclid(len)}
        } else {
            let base = if span.0.is_finite() { span.0 } else { 1.0 };
            base + local
        };
        Some(self.action.evaluate_vec3(data_path, sample_f, default))
    }
}

pub fn evaluate_nla_vec3(strips: &[NlaStrip], data_path: &str, frame: f64, default: [f64; 3]) -> [f64; 3] {
    let mut out = default;
    for s in strips {
        if let Some(val) = s.evaluate_vec3(data_path, frame, out) {
            let w = s.influence.clamp(0.0, 1.0);
            for k in 0..3 {
                out[k] = out[k] + (val[k] - out[k]) * w;
            }
        }
    }
    out
}

impl FCurve {
    pub fn new(data_path: impl Into<String>, array_index: usize) -> Self {
        Self {
            data_path: data_path.into(),
            array_index,
            keyframes: Vec::new(),
        }
    }

    pub fn insert_keyframe(&mut self, kf: Keyframe) {
        if let Some(existing) = self.keyframes.iter_mut().find(|k| (k.frame - kf.frame).abs() < 1e-9) {
            *existing = kf;
        } else {
            self.keyframes.push(kf);
            self.keyframes.sort_by(|a, b| a.frame.total_cmp(&b.frame));
        }
    }

    /// Evaluate F-Curve with explicit extrapolation mode (`CONSTANT`, `LINEAR`, `CYCLE`).
    pub fn evaluate_with_extrapolation(&self, frame: f64, extrap: Extrapolation) -> f64 {
        if self.keyframes.is_empty() {
            return 0.0;
        }
        let n = self.keyframes.len();
        let first = &self.keyframes[0];
        let last = &self.keyframes[n - 1];
        if frame < first.frame {
            return match extrap {
                Extrapolation::Constant => first.value,
                Extrapolation::Linear => {
                    let slope = match first.interpolation {
                        Interpolation::Bezier => {
                            // Matches Blender fcurve.cc::fcurve_eval_keyframes_extrapolate:
                            // even a single BEZIER keyframe extrapolates along its handle slope.
                            let dx = first.handle_left[0] - first.frame;
                            if dx.abs() > 1e-9 { (first.handle_left[1] - first.value) / dx } else { 0.0 }
                        }
                        Interpolation::Linear if n >= 2 => {
                            let next = &self.keyframes[1];
                            (next.value - first.value) / (next.frame - first.frame).max(1e-12)
                        }
                        Interpolation::Linear | Interpolation::Constant => 0.0,
                    };
                    first.value + slope * (frame - first.frame)
                }
                Extrapolation::Cycle => {
                    let period = last.frame - first.frame;
                    if n < 2 || period <= 1e-12 {
                        return first.value;
                    }
                    // Matches Blender fmodifier.cc::fcm_cycles_time: exact boundary maps to first key.
                    let rem = (frame - first.frame).rem_euclid(period);
                    if rem.abs() < 1e-12 || (period - rem).abs() < 1e-12 {
                        first.value
                    } else {
                        self.evaluate(first.frame + rem)
                    }
                }
            };
        }
        if frame > last.frame {
            return match extrap {
                Extrapolation::Constant => last.value,
                Extrapolation::Linear => {
                    let slope = match last.interpolation {
                        Interpolation::Bezier => {
                            let dx = last.handle_right[0] - last.frame;
                            if dx.abs() > 1e-9 { (last.handle_right[1] - last.value) / dx } else { 0.0 }
                        }
                        Interpolation::Linear if n >= 2 => {
                            let prev = &self.keyframes[n - 2];
                            (last.value - prev.value) / (last.frame - prev.frame).max(1e-12)
                        }
                        Interpolation::Linear | Interpolation::Constant => 0.0,
                    };
                    last.value + slope * (frame - last.frame)
                }
                Extrapolation::Cycle => {
                    let period = last.frame - first.frame;
                    if n < 2 || period <= 1e-12 {
                        return last.value;
                    }
                    // Matches Blender fmodifier.cc::fcm_cycles_time: exact positive period maps to last key.
                    let rem = (frame - last.frame).rem_euclid(period);
                    if rem.abs() < 1e-12 || (period - rem).abs() < 1e-12 {
                        last.value
                    } else {
                        self.evaluate(first.frame + rem)
                    }
                }
            };
        }
        self.evaluate(frame)
    }

    /// Evaluate F-Curve value at `frame` (matching Blender `evaluate_fcurve` semantics).
    pub fn evaluate(&self, frame: f64) -> f64 {
        if self.keyframes.is_empty() {
            return 0.0;
        }
        if frame <= self.keyframes[0].frame {
            return self.keyframes[0].value;
        }
        let last = self.keyframes.len() - 1;
        if frame >= self.keyframes[last].frame {
            return self.keyframes[last].value;
        }
        // Exact internal keys take precedence over the preceding constant interval.
        let at=self.keyframes.partition_point(|k|k.frame < frame);
        if at<self.keyframes.len() && (self.keyframes[at].frame-frame).abs()<1e-4{
            return self.keyframes[at].value;
        }
        if at>0 && (self.keyframes[at-1].frame-frame).abs()<1e-4{return self.keyframes[at-1].value;}
        for i in 0..last {
            let k0 = &self.keyframes[i];
            let k1 = &self.keyframes[i + 1];
            if frame >= k0.frame && frame <= k1.frame {
                return match k0.interpolation {
                    Interpolation::Constant => k0.value,
                    Interpolation::Linear => {
                        let span = (k1.frame - k0.frame).max(1e-12);
                        let t = (frame - k0.frame) / span;
                        k0.value + (k1.value - k0.value) * t
                    }
                    Interpolation::Bezier => eval_bezier_segment(k0, k1, frame),
                };
            }
        }
        self.keyframes[last].value
    }
}

/// Evaluate cubic Bézier segment `(k0.frame, k0.value) -> k0.handle_right -> k1.handle_left -> (k1.frame, k1.value)`
/// matching Blender `fcurve.cc` (`BKE_fcurve_correct_bezpart` + `findzero` / `solve_cubic`).
fn solve_cubic_unit(c0: f64, c1: f64, c2: f64, c3: f64) -> Option<f64> {
    const SMALL: f64 = -1.0e-10;
    const LARGE: f64 = 1.000001;
    let in_unit = |t: f64| (SMALL..=LARGE).contains(&t);

    if c3 != 0.0 {
        let a = (c2 / c3) / 3.0;
        let b = c1 / c3;
        let c = c0 / c3;
        let p = b / 3.0 - a * a;
        let q = (2.0 * a * a * a - a * b + c) / 2.0;
        let d = q * q + p * p * p;

        if d > 0.0 {
            let t = d.sqrt();
            let r = (-q + t).cbrt() + (-q - t).cbrt() - a;
            return in_unit(r).then_some(r);
        }
        if d == 0.0 {
            let t = (-q).cbrt();
            let r0 = 2.0 * t - a;
            if in_unit(r0) {
                return Some(r0);
            }
            let r1 = -t - a;
            return in_unit(r1).then_some(r1);
        }
        let denom = (-(p * p * p)).sqrt();
        let phi = (-q / denom).clamp(-1.0, 1.0).acos();
        let t = (-p).sqrt();
        let cp = (phi / 3.0).cos();
        let cq = (3.0 - 3.0 * cp * cp).max(0.0).sqrt();
        for r in [
            2.0 * t * cp - a,
            -t * (cp + cq) - a,
            -t * (cp - cq) - a,
        ] {
            if in_unit(r) {
                return Some(r);
            }
        }
        return None;
    }

    if c2 != 0.0 {
        let disc = c1 * c1 - 4.0 * c2 * c0;
        if disc > 0.0 {
            let s = disc.sqrt();
            for r in [(-c1 - s) / (2.0 * c2), (-c1 + s) / (2.0 * c2)] {
                if in_unit(r) {
                    return Some(r);
                }
            }
            return None;
        }
        if disc == 0.0 {
            let r = -c1 / (2.0 * c2);
            return in_unit(r).then_some(r);
        }
        return None;
    }

    if c1 != 0.0 {
        let r = -c0 / c1;
        return in_unit(r).then_some(r);
    }

    (c0 == 0.0).then_some(0.0)
}

fn eval_bezier_segment(k0: &Keyframe, k1: &Keyframe, frame: f64) -> f64 {
    let x0 = k0.frame;
    let x3 = k1.frame;
    let y0 = k0.value;
    let y3 = k1.value;

    // Matches fcurve.cc flat-handle shortcut before handle shortening.
    let eps = f32::EPSILON as f64;
    if (y0 - y3).abs() < eps
        && (k0.handle_right[1] - k1.handle_left[1]).abs() < eps
        && (k1.handle_left[1] - y3).abs() < eps
    {
        return y0;
    }

    // BKE_fcurve_correct_bezpart: shorten the *whole handle*, preserving its slope.
    let shorten = |x: f64, y: f64, origin_x: f64, origin_y: f64| -> (f64, f64) {
        let dx = x - origin_x;
        let dy = y - origin_y;
        let f = if dx.abs() > x3 - x0 { (x3 - x0) / dx.abs() } else { 1.0 };
        (origin_x + dx * f, origin_y + dy * f)
    };
    let (x1, y1) = shorten(k0.handle_right[0], k0.handle_right[1], x0, y0);
    let (x2, y2) = shorten(k1.handle_left[0], k1.handle_left[1], x3, y3);

    // fcurve.cc::findzero + berekeny
    let c0 = x0 - frame;
    let c1 = 3.0 * (x1 - x0);
    let c2 = 3.0 * (x0 - 2.0 * x1 + x2);
    let c3 = x3 - x0 + 3.0 * (x1 - x2);
    let Some(t) = solve_cubic_unit(c0, c1, c2, c3) else {
        return 0.0;
    };
    let yc0 = y0;
    let yc1 = 3.0 * (y1 - y0);
    let yc2 = 3.0 * (y0 - 2.0 * y1 + y2);
    let yc3 = y3 - y0 + 3.0 * (y1 - y2);
    yc0 + t * yc1 + t * t * yc2 + t * t * t * yc3
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Action {
    pub name: String,
    pub fcurves: Vec<FCurve>,
}

impl Action {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), fcurves: Vec::new() }
    }

    pub fn set_keyframe(&mut self, data_path: &str, array_index: usize, kf: Keyframe) {
        if let Some(fc) = self.fcurves.iter_mut().find(|c| c.data_path == data_path && c.array_index == array_index) {
            fc.insert_keyframe(kf);
        } else {
            let mut fc = FCurve::new(data_path, array_index);
            fc.insert_keyframe(kf);
            self.fcurves.push(fc);
        }
    }

    pub fn evaluate_vec3(&self, data_path: &str, frame: f64, default: [f64; 3]) -> [f64; 3] {
        let mut out = default;
        for idx in 0..3 {
            if let Some(fc) = self.fcurves.iter().find(|c| c.data_path == data_path && c.array_index == idx) {
                out[idx] = fc.evaluate(frame);
            }
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemporalAnomaly {
    pub frame: f64,
    pub kind: String,
    pub value: f64,
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrajectoryReport {
    pub frame_start: i32,
    pub frame_end: i32,
    pub fps: f64,
    pub total_distance_m: f64,
    pub max_speed_mps: f64,
    pub max_accel_mps2: f64,
    pub anomalies: Vec<TemporalAnomaly>,
    pub temporal_coverage: String,
}

/// Analyze discrete frame-sampled trajectory for speed spikes/teleports and ground penetration.
pub fn analyze_trajectory(
    positions: &[(f64, [f64; 3])],
    fps: f64,
    ground_z: f64,
    teleport_speed_mps: f64,
) -> TrajectoryReport {
    let dt_default = if fps > 0.0 { 1.0 / fps } else { 1.0 / 24.0 };
    let mut total_dist = 0.0;
    let mut max_speed = 0.0_f64;
    let mut max_accel = 0.0_f64;
    let mut anomalies = Vec::new();
    let mut prev_vel: Option<Vec3> = None;

    for (i, &(frame, pos)) in positions.iter().enumerate() {
        if pos[2] < ground_z - 1e-4 {
            anomalies.push(TemporalAnomaly {
                frame,
                kind: "ground_penetration".into(),
                value: ground_z - pos[2],
                details: format!("z={:.4} < ground_z={:.4}", pos[2], ground_z),
            });
        }
        if i > 0 {
            let (pf, pp) = positions[i - 1];
            let dt = ((frame - pf) * dt_default).max(1e-9);
            let p0 = Vec3::from_array(pp);
            let p1 = Vec3::from_array(pos);
            let dist = p1.distance(p0);
            total_dist += dist;
            let vel = (p1 - p0) / dt;
            let speed = vel.length();
            max_speed = max_speed.max(speed);
            if speed > teleport_speed_mps {
                anomalies.push(TemporalAnomaly {
                    frame,
                    kind: "velocity_spike_or_teleport".into(),
                    value: speed,
                    details: format!("speed={speed:.3} m/s exceeds threshold {teleport_speed_mps:.3}"),
                });
            }
            if let Some(pv) = prev_vel {
                let accel = (vel - pv).length() / dt;
                max_accel = max_accel.max(accel);
            }
            prev_vel = Some(vel);
        }
    }

    let f0 = positions.first().map(|p| p.0 as i32).unwrap_or(1);
    let f1 = positions.last().map(|p| p.0 as i32).unwrap_or(1);
    TrajectoryReport {
        frame_start: f0,
        frame_end: f1,
        fps,
        total_distance_m: total_dist,
        max_speed_mps: max_speed,
        max_accel_mps2: max_accel,
        anomalies,
        temporal_coverage: "Discrete integer-frame sampling; sub-frame collisions between samples are not guaranteed.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fcurve_linear_constant_and_bezier_evaluate_accurately() {
        let mut fc_lin = FCurve::new("location", 0);
        fc_lin.insert_keyframe(Keyframe::linear(1.0, 0.0));
        fc_lin.insert_keyframe(Keyframe::linear(11.0, 10.0));
        assert!((fc_lin.evaluate(6.0) - 5.0).abs() < 1e-12);

        let mut fc_c = FCurve::new("location", 0);
        fc_c.insert_keyframe(Keyframe::constant(1.0, 2.0));
        fc_c.insert_keyframe(Keyframe::constant(10.0, 8.0));
        assert_eq!(fc_c.evaluate(9.5), 2.0);
        assert_eq!(fc_c.evaluate(10.0), 8.0);

        let mut fc_b = FCurve::new("location", 2);
        fc_b.insert_keyframe(Keyframe::bezier_auto(0.0, 0.0, 4.0));
        fc_b.insert_keyframe(Keyframe::bezier_auto(10.0, 10.0, 4.0));
        // Symmetric ease-in-out must pass through (5.0, 5.0)
        assert!((fc_b.evaluate(5.0) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn trajectory_detects_ground_penetration_and_teleport() {
        let pts = vec![
            (1.0, [0.0, 0.0, 0.1]),
            (2.0, [0.1, 0.0, -0.2]),
            (3.0, [50.0, 0.0, 0.5]),
        ];
        let rep = analyze_trajectory(&pts, 24.0, 0.0, 100.0);
        assert!(rep.anomalies.iter().any(|a| a.kind == "ground_penetration"));
        assert!(rep.anomalies.iter().any(|a| a.kind == "velocity_spike_or_teleport"));
    }

    #[test]
    fn single_bezier_linear_extrap_and_cycles_endpoints_match_blender() {
        let mut fc_single = FCurve::new("location", 0);
        fc_single.insert_keyframe(Keyframe {
            frame: 5.0,
            value: 2.0,
            interpolation: Interpolation::Bezier,
            handle_left: [4.0, 0.0],
            handle_right: [6.0, 4.0],
        });
        assert!((fc_single.evaluate_with_extrapolation(3.0, Extrapolation::Linear) - (-2.0)).abs() < 1e-12);
        assert!((fc_single.evaluate_with_extrapolation(7.0, Extrapolation::Linear) - 6.0).abs() < 1e-12);
        assert!((fc_single.evaluate_with_extrapolation(3.0, Extrapolation::Constant) - 2.0).abs() < 1e-12);

        let mut fc_cyc = FCurve::new("location", 2);
        fc_cyc.insert_keyframe(Keyframe::linear(2.0, 1.0));
        fc_cyc.insert_keyframe(Keyframe::linear(6.0, 5.0));
        assert!((fc_cyc.evaluate_with_extrapolation(-2.0, Extrapolation::Cycle) - 1.0).abs() < 1e-12);
        assert!((fc_cyc.evaluate_with_extrapolation(0.0, Extrapolation::Cycle) - 3.0).abs() < 1e-12);
        assert!((fc_cyc.evaluate_with_extrapolation(7.0, Extrapolation::Cycle) - 2.0).abs() < 1e-12);
        assert!((fc_cyc.evaluate_with_extrapolation(10.0, Extrapolation::Cycle) - 5.0).abs() < 1e-12);

        let mut fc_flat = FCurve::new("location", 0);
        fc_flat.insert_keyframe(Keyframe::bezier_auto(1.0, 3.5, 3.0));
        fc_flat.insert_keyframe(Keyframe::bezier_auto(9.0, 3.5, 3.0));
        assert_eq!(fc_flat.evaluate(3.0), 3.5);
        assert_eq!(fc_flat.evaluate(5.0), 3.5);

        let mut fc_rev = FCurve::new("location", 0);
        fc_rev.insert_keyframe(Keyframe {
            frame: 1.0,
            value: 0.0,
            interpolation: Interpolation::Bezier,
            handle_left: [0.0, -1.0],
            handle_right: [-1.0, 2.0],
        });
        fc_rev.insert_keyframe(Keyframe {
            frame: 9.0,
            value: 10.0,
            interpolation: Interpolation::Bezier,
            handle_left: [11.0, 8.0],
            handle_right: [10.0, 11.0],
        });
        assert!((fc_rev.evaluate(2.0) - 2.4470231533050537).abs() < 1e-5);
        assert!((fc_rev.evaluate(5.0) - 5.0).abs() < 1e-5);
        assert!((fc_rev.evaluate(8.0) - 7.552976608276367).abs() < 1e-5);
    }
}

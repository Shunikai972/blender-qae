#![forbid(unsafe_code)]
//! Cinematic production hierarchy and automated framing/continuity analysis:
//! `Production -> Sequence -> Scene -> Shot -> Camera -> Frame`.

use aether_core::ObjectId;
use aether_math::Vec3;
use aether_render::{Camera, RenderBuffer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shot {
    pub id: String,
    pub name: String,
    pub frame_start: i32,
    pub frame_end: i32,
    pub camera: Camera,
    pub subject_names: Vec<String>,
    pub artistic_intent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CinematicScene {
    pub id: String,
    pub name: String,
    pub shots: Vec<Shot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sequence {
    pub id: String,
    pub name: String,
    pub scenes: Vec<CinematicScene>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Production {
    pub name: String,
    pub fps: f64,
    pub width: u32,
    pub height: u32,
    pub sequences: Vec<Sequence>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FramingMetrics {
    pub subject_id: ObjectId,
    pub visible_fraction: f64,
    pub projected_bounds_px: Option<[[f64; 2]; 2]>,
    pub camera_distance_m: f64,
    pub headroom_fraction: Option<f64>,
    pub rule_of_thirds_offset: Option<f64>,
    pub in_frame: bool,
}

pub fn analyze_subject_framing(
    buf: &RenderBuffer,
    camera: &Camera,
    subject_id: ObjectId,
    subject_world_center: [f64; 3],
) -> FramingMetrics {
    let mut min_x = u32::MAX;
    let mut max_x = 0u32;
    let mut min_y = u32::MAX;
    let mut max_y = 0u32;
    let mut hits = 0usize;
    for y in 0..buf.height {
        for x in 0..buf.width {
            if buf.object_ids[(y * buf.width + x) as usize] == Some(subject_id) {
                hits += 1;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    let total = (buf.width as usize * buf.height as usize).max(1) as f64;
    let dist = Vec3::from_array(camera.position).distance(Vec3::from_array(subject_world_center));
    if hits == 0 {
        return FramingMetrics {
            subject_id,
            visible_fraction: 0.0,
            projected_bounds_px: None,
            camera_distance_m: dist,
            headroom_fraction: None,
            rule_of_thirds_offset: None,
            in_frame: false,
        };
    }
    let cx = ((min_x + max_x) as f64 * 0.5) / buf.width.max(1) as f64;
    let cy = ((min_y + max_y) as f64 * 0.5) / buf.height.max(1) as f64;
    let mut best_third = f64::INFINITY;
    for tx in [1.0 / 3.0, 2.0 / 3.0] {
        for ty in [1.0 / 3.0, 2.0 / 3.0] {
            let d = ((cx - tx).powi(2) + (cy - ty).powi(2)).sqrt();
            best_third = best_third.min(d);
        }
    }
    FramingMetrics {
        subject_id,
        visible_fraction: hits as f64 / total,
        projected_bounds_px: Some([[min_x as f64, min_y as f64], [max_x as f64, max_y as f64]]),
        camera_distance_m: dist,
        headroom_fraction: Some(min_y as f64 / buf.height.max(1) as f64),
        rule_of_thirds_offset: Some(best_third),
        in_frame: true,
    }
}

/// Check spatial continuity (180-degree line crossing angle) between two consecutive shots.
pub fn check_axis_continuity(shot_a: &Camera, shot_b: &Camera, subject_pos: [f64; 3]) -> f64 {
    let s = Vec3::from_array(subject_pos);
    let da = (Vec3::from_array(shot_a.position) - s).normalize();
    let db = (Vec3::from_array(shot_b.position) - s).normalize();
    da.dot(db).clamp(-1.0, 1.0).acos().to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::Mesh;
    use aether_materials::PrincipledBsdf;
    use aether_render::{render_multipass, RenderObject};

    #[test]
    fn framing_metrics_report_visibility_and_continuity() {
        let obj = RenderObject::new(ObjectId(7), "Actor", Mesh::create_box("Actor", [2.0, 2.0, 2.0]), 0, PrincipledBsdf::default());
        let cam_a = Camera::default();
        let cam_b = Camera { position: [5.0, -4.0, 3.8], ..Camera::default() };
        let buf = render_multipass(&[obj], &[], &cam_a, 32, 24, 0);
        let m = analyze_subject_framing(&buf, &cam_a, ObjectId(7), [0.0, 0.0, 0.0]);
        assert!(m.in_frame && m.visible_fraction > 0.05);
        assert!(check_axis_continuity(&cam_a, &cam_b, [0.0, 0.0, 0.0]) < 20.0);
    }
}

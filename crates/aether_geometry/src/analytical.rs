//! Analytical geometry primitives preserved separately from polygonal discretizations.

use aether_math::Vec3;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AnalyticalPrimitive {
    Plane { size: [f64; 2] },
    Box { size: [f64; 3] },
    Sphere { radius: f64 },
    Cylinder { radius: f64, depth: f64 },
    Cone { radius1: f64, radius2: f64, depth: f64 },
}

impl AnalyticalPrimitive {
    pub fn exact_volume(&self) -> Option<f64> {
        match *self {
            AnalyticalPrimitive::Plane { .. } => Some(0.0),
            AnalyticalPrimitive::Box { size } => Some(size[0] * size[1] * size[2]),
            AnalyticalPrimitive::Sphere { radius } => Some((4.0 / 3.0) * PI * radius.powi(3)),
            AnalyticalPrimitive::Cylinder { radius, depth } => Some(PI * radius * radius * depth),
            AnalyticalPrimitive::Cone { radius1, radius2, depth } => {
                Some((PI * depth / 3.0) * (radius1 * radius1 + radius1 * radius2 + radius2 * radius2))
            }
        }
    }

    /// Exact local-space signed distance function (negative inside, positive outside).
    pub fn local_sdf(&self, p: Vec3) -> f64 {
        match *self {
            AnalyticalPrimitive::Plane { size } => {
                let dx = (p.x.abs() - size[0] * 0.5).max(0.0);
                let dy = (p.y.abs() - size[1] * 0.5).max(0.0);
                (dx * dx + dy * dy + p.z * p.z).sqrt()
            }
            AnalyticalPrimitive::Box { size } => {
                let q = Vec3::new(p.x.abs(), p.y.abs(), p.z.abs())
                    - Vec3::new(size[0] * 0.5, size[1] * 0.5, size[2] * 0.5);
                let out = Vec3::new(q.x.max(0.0), q.y.max(0.0), q.z.max(0.0)).length();
                let inside = q.x.max(q.y.max(q.z)).min(0.0);
                out + inside
            }
            AnalyticalPrimitive::Sphere { radius } => p.length() - radius,
            AnalyticalPrimitive::Cylinder { radius, depth } => {
                let d_xy = (p.x * p.x + p.y * p.y).sqrt() - radius;
                let d_z = p.z.abs() - depth * 0.5;
                let out = Vec3::new(d_xy.max(0.0), d_z.max(0.0), 0.0).length();
                let inside = d_xy.max(d_z).min(0.0);
                out + inside
            }
            AnalyticalPrimitive::Cone { radius1, radius2, depth } => {
                // Bounded frustum approximation along Z axis
                let hz = depth * 0.5;
                let t = ((p.z + hz) / depth).clamp(0.0, 1.0);
                let r = radius1 + (radius2 - radius1) * t;
                let d_xy = (p.x * p.x + p.y * p.y).sqrt() - r;
                let d_z = p.z.abs() - hz;
                let out = Vec3::new(d_xy.max(0.0), d_z.max(0.0), 0.0).length();
                out + d_xy.max(d_z).min(0.0)
            }
        }
    }
}

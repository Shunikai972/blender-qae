#![forbid(unsafe_code)]
//! Linear algebra and exact/toleranced computational geometry primitives.
//!
//! Conventions match Blender (`source/blender/blenlib/BLI_math_*.hh`):
//! right-handed `+Z` up, `-Y` forward, column-vector transforms `M * v`,
//! default Euler order `XYZ` (`R = Rz * Ry * Rx`).

use serde::{Deserialize, Serialize};
use std::ops::{Add, Div, Mul, Neg, Sub};

pub const EPS: f64 = 1e-12;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const ONE: Self = Self { x: 1.0, y: 1.0, z: 1.0 };
    pub const X: Self = Self { x: 1.0, y: 0.0, z: 0.0 };
    pub const Y: Self = Self { x: 0.0, y: 1.0, z: 0.0 };
    pub const Z: Self = Self { x: 0.0, y: 0.0, z: 1.0 };

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub const fn from_array(a: [f64; 3]) -> Self {
        Self { x: a[0], y: a[1], z: a[2] }
    }

    pub const fn to_array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }

    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Self) -> Self {
        Self {
            x: self.y * o.z - self.z * o.y,
            y: self.z * o.x - self.x * o.z,
            z: self.x * o.y - self.y * o.x,
        }
    }

    pub fn length_sq(self) -> f64 {
        self.dot(self)
    }

    pub fn length(self) -> f64 {
        self.length_sq().sqrt()
    }

    pub fn distance(self, o: Self) -> f64 {
        (self - o).length()
    }

    pub fn distance_sq(self, o: Self) -> f64 {
        (self - o).length_sq()
    }

    pub fn normalize(self) -> Self {
        let len = self.length();
        if len > EPS {
            self / len
        } else {
            Self::ZERO
        }
    }

    pub fn try_normalize(self) -> Option<Self> {
        let len = self.length();
        if len > EPS {
            Some(self / len)
        } else {
            None
        }
    }

    pub fn min(self, o: Self) -> Self {
        Self::new(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }

    pub fn max(self, o: Self) -> Self {
        Self::new(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }

    pub fn abs(self) -> Self {
        Self::new(self.x.abs(), self.y.abs(), self.z.abs())
    }

    pub fn component(self, axis: usize) -> f64 {
        match axis {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        Self::new(self.x + r.x, self.y + r.y, self.z + r.z)
    }
}
impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        Self::new(self.x - r.x, self.y - r.y, self.z - r.z)
    }
}
impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
}
impl Mul<Vec3> for f64 {
    type Output = Vec3;
    fn mul(self, v: Vec3) -> Vec3 {
        v * self
    }
}
impl Div<f64> for Vec3 {
    type Output = Self;
    fn div(self, s: f64) -> Self {
        Self::new(self.x / s, self.y / s, self.z / s)
    }
}
impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vec4 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Vec4 {
    pub const fn new(x: f64, y: f64, z: f64, w: f64) -> Self {
        Self { x, y, z, w }
    }
}

/// Row-major 4x4 matrix representing column-vector affine transforms (`M * v`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Mat4 {
    pub m: [[f64; 4]; 4],
}

impl Mat4 {
    pub const IDENTITY: Self = Self {
        m: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    pub fn from_translation(t: Vec3) -> Self {
        let mut out = Self::IDENTITY;
        out.m[0][3] = t.x;
        out.m[1][3] = t.y;
        out.m[2][3] = t.z;
        out
    }

    pub fn from_scale(s: Vec3) -> Self {
        Self {
            m: [
                [s.x, 0.0, 0.0, 0.0],
                [0.0, s.y, 0.0, 0.0],
                [0.0, 0.0, s.z, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// Blender default Euler XYZ rotation matrix: `Rz(z) * Ry(y) * Rx(x)`.
    pub fn from_euler_xyz(e: Vec3) -> Self {
        let (sx, cx) = e.x.sin_cos();
        let (sy, cy) = e.y.sin_cos();
        let (sz, cz) = e.z.sin_cos();
        Self {
            m: [
                [cy * cz, cz * sx * sy - cx * sz, cx * cz * sy + sx * sz, 0.0],
                [cy * sz, cx * cz + sx * sy * sz, cx * sy * sz - cz * sx, 0.0],
                [-sy, cy * sx, cx * cy, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn from_trs(location: Vec3, rotation_euler_xyz: Vec3, scale: Vec3) -> Self {
        let r = Self::from_euler_xyz(rotation_euler_xyz);
        let s = Self::from_scale(scale);
        let t = Self::from_translation(location);
        t.mul_mat(r.mul_mat(s))
    }

    pub fn mul_mat(self, b: Self) -> Self {
        let mut out = [[0.0; 4]; 4];
        for i in 0..4 {
            for j in 0..4 {
                out[i][j] = (0..4).map(|k| self.m[i][k] * b.m[k][j]).sum();
            }
        }
        Self { m: out }
    }

    pub fn transform_point(self, p: Vec3) -> Vec3 {
        let x = self.m[0][0] * p.x + self.m[0][1] * p.y + self.m[0][2] * p.z + self.m[0][3];
        let y = self.m[1][0] * p.x + self.m[1][1] * p.y + self.m[1][2] * p.z + self.m[1][3];
        let z = self.m[2][0] * p.x + self.m[2][1] * p.y + self.m[2][2] * p.z + self.m[2][3];
        let w = self.m[3][0] * p.x + self.m[3][1] * p.y + self.m[3][2] * p.z + self.m[3][3];
        if (w - 1.0).abs() > EPS && w.abs() > EPS {
            Vec3::new(x / w, y / w, z / w)
        } else {
            Vec3::new(x, y, z)
        }
    }

    pub fn transform_vector(self, v: Vec3) -> Vec3 {
        Vec3::new(
            self.m[0][0] * v.x + self.m[0][1] * v.y + self.m[0][2] * v.z,
            self.m[1][0] * v.x + self.m[1][1] * v.y + self.m[1][2] * v.z,
            self.m[2][0] * v.x + self.m[2][1] * v.y + self.m[2][2] * v.z,
        )
    }

    pub fn determinant_3x3(self) -> f64 {
        let a = self.m;
        a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
            - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
    }

    /// Invert an affine 4x4 matrix (returns None if singular).
    pub fn inverse_affine(self) -> Option<Self> {
        let det = self.determinant_3x3();
        if det.abs() < EPS {
            return None;
        }
        let inv_det = 1.0 / det;
        let a = self.m;
        let r00 = (a[1][1] * a[2][2] - a[1][2] * a[2][1]) * inv_det;
        let r01 = (a[0][2] * a[2][1] - a[0][1] * a[2][2]) * inv_det;
        let r02 = (a[0][1] * a[1][2] - a[0][2] * a[1][1]) * inv_det;
        let r10 = (a[1][2] * a[2][0] - a[1][0] * a[2][2]) * inv_det;
        let r11 = (a[0][0] * a[2][2] - a[0][2] * a[2][0]) * inv_det;
        let r12 = (a[0][2] * a[1][0] - a[0][0] * a[1][2]) * inv_det;
        let r20 = (a[1][0] * a[2][1] - a[1][1] * a[2][0]) * inv_det;
        let r21 = (a[0][1] * a[2][0] - a[0][0] * a[2][1]) * inv_det;
        let r22 = (a[0][0] * a[1][1] - a[0][1] * a[1][0]) * inv_det;
        let tx = a[0][3];
        let ty = a[1][3];
        let tz = a[2][3];
        Some(Self {
            m: [
                [r00, r01, r02, -(r00 * tx + r01 * ty + r02 * tz)],
                [r10, r11, r12, -(r10 * tx + r11 * ty + r12 * tz)],
                [r20, r21, r22, -(r20 * tx + r21 * ty + r22 * tz)],
                [0.0, 0.0, 0.0, 1.0],
            ],
        })
    }

    pub fn transform_normal(self, n: Vec3) -> Vec3 {
        if let Some(inv) = self.inverse_affine() {
            Vec3::new(
                inv.m[0][0] * n.x + inv.m[1][0] * n.y + inv.m[2][0] * n.z,
                inv.m[0][1] * n.x + inv.m[1][1] * n.y + inv.m[2][1] * n.z,
                inv.m[0][2] * n.x + inv.m[1][2] * n.y + inv.m[2][2] * n.z,
            )
            .normalize()
        } else {
            self.transform_vector(n).normalize()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub location: [f64; 3],
    pub rotation_euler: [f64; 3],
    pub scale: [f64; 3],
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            location: [0.0, 0.0, 0.0],
            rotation_euler: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl Transform {
    pub fn to_matrix(&self) -> Mat4 {
        Mat4::from_trs(
            Vec3::from_array(self.location),
            Vec3::from_array(self.rotation_euler),
            Vec3::from_array(self.scale),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Quat {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Quat {
    pub const IDENTITY: Self = Self { w: 1.0, x: 0.0, y: 0.0, z: 0.0 };

    pub fn from_axis_angle(axis: Vec3, angle: f64) -> Self {
        let n = axis.normalize();
        let (s, c) = (angle * 0.5).sin_cos();
        Self { w: c, x: n.x * s, y: n.y * s, z: n.z * s }
    }

    pub fn rotate(self, v: Vec3) -> Vec3 {
        let qv = Vec3::new(self.x, self.y, self.z);
        let t = 2.0 * qv.cross(v);
        v + t * self.w + qv.cross(t)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn empty() -> Self {
        Self {
            min: Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            max: Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        }
    }

    pub fn from_points(pts: impl IntoIterator<Item = Vec3>) -> Self {
        let mut out = Self::empty();
        for p in pts {
            out.expand_point(p);
        }
        out
    }

    pub fn is_valid(&self) -> bool {
        self.min.x <= self.max.x && self.min.y <= self.max.y && self.min.z <= self.max.z
    }

    pub fn expand_point(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    pub fn union(self, o: Self) -> Self {
        Self {
            min: self.min.min(o.min),
            max: self.max.max(o.max),
        }
    }

    pub fn center(self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn size(self) -> Vec3 {
        if self.is_valid() { self.max - self.min } else { Vec3::ZERO }
    }

    pub fn volume(self) -> f64 {
        let s = self.size();
        s.x * s.y * s.z
    }

    pub fn intersects(self, o: Self, tol: f64) -> bool {
        self.min.x <= o.max.x + tol
            && self.max.x >= o.min.x - tol
            && self.min.y <= o.max.y + tol
            && self.max.y >= o.min.y - tol
            && self.min.z <= o.max.z + tol
            && self.max.z >= o.min.z - tol
    }

    pub fn contains_point(self, p: Vec3, tol: f64) -> bool {
        p.x >= self.min.x - tol
            && p.x <= self.max.x + tol
            && p.y >= self.min.y - tol
            && p.y <= self.max.y + tol
            && p.z >= self.min.z - tol
            && p.z <= self.max.z + tol
    }

    pub fn distance_sq_to_point(self, p: Vec3) -> f64 {
        let cx = p.x.clamp(self.min.x, self.max.x);
        let cy = p.y.clamp(self.min.y, self.max.y);
        let cz = p.z.clamp(self.min.z, self.max.z);
        p.distance_sq(Vec3::new(cx, cy, cz))
    }

    pub fn distance_sq_to_aabb(self, o: Self) -> f64 {
        let dx = (self.min.x - o.max.x).max(o.min.x - self.max.x).max(0.0);
        let dy = (self.min.y - o.max.y).max(o.min.y - self.max.y).max(0.0);
        let dz = (self.min.z - o.max.z).max(o.min.z - self.max.z).max(0.0);
        dx * dx + dy * dy + dz * dz
    }

    pub fn ray_intersect_dist(self, ray: Ray) -> Option<f64> {
        let mut tmin = 0.0_f64;
        let mut tmax = f64::INFINITY;
        for axis in 0..3 {
            let origin = ray.origin.component(axis);
            let dir = ray.direction.component(axis);
            let bmin = self.min.component(axis);
            let bmax = self.max.component(axis);
            if dir.abs() < EPS {
                if origin < bmin || origin > bmax {
                    return None;
                }
            } else {
                let inv = 1.0 / dir;
                let mut t1 = (bmin - origin) * inv;
                let mut t2 = (bmax - origin) * inv;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                tmin = tmin.max(t1);
                tmax = tmax.min(t2);
                if tmin > tmax {
                    return None;
                }
            }
        }
        Some(tmin)
    }

    pub fn longest_axis(self) -> usize {
        let s = self.size();
        if s.x >= s.y && s.x >= s.z {
            0
        } else if s.y >= s.z {
            1
        } else {
            2
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub point: Vec3,
    pub normal: Vec3,
}

impl Plane {
    pub fn signed_distance(self, p: Vec3) -> f64 {
        (p - self.point).dot(self.normal)
    }
}

/// Möller-Trumbore ray-triangle intersection. Returns `(t, u, v)`.
pub fn ray_triangle_intersect(ray: Ray, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<(f64, f64, f64)> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = ray.direction.cross(e2);
    let a = e1.dot(h);
    if a.abs() < EPS {
        return None;
    }
    let f = 1.0 / a;
    let s = ray.origin - v0;
    let u = f * s.dot(h);
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * ray.direction.dot(q);
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    let t = f * e2.dot(q);
    if t > 1e-9 {
        Some((t, u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)))
    } else {
        None
    }
}

/// Exact closest point on triangle `(a, b, c)` to point `p` (Christer Ericson algorithm).
pub fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }

    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

/// Closest points between line segments `(p1, q1)` and `(p2, q2)`.
pub fn closest_points_segment_segment(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (Vec3, Vec3) {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);

    let (s, t) = if a <= EPS && e <= EPS {
        (0.0, 0.0)
    } else if a <= EPS {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= EPS {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom != 0.0 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    (p1 + d1 * s, p2 + d2 * t)
}

/// Closest point pair and distance between two triangles `t1` and `t2`.
/// If triangles intersect (or touch within `EPS`), returns distance `0.0` with a contact witness.
pub fn triangle_triangle_closest(t1: [Vec3; 3], t2: [Vec3; 3]) -> (Vec3, Vec3, f64, bool) {
    if triangle_triangle_intersect(t1, t2, 0.0) {
        let c = (t1[0] + t1[1] + t1[2] + t2[0] + t2[1] + t2[2]) / 6.0;
        return (c, c, 0.0, true);
    }

    let mut best_d2 = f64::INFINITY;
    let mut best_a = t1[0];
    let mut best_b = t2[0];

    // Vertex of t1 against face t2
    for &p in &t1 {
        let q = closest_point_on_triangle(p, t2[0], t2[1], t2[2]);
        let d2 = p.distance_sq(q);
        if d2 < best_d2 {
            best_d2 = d2;
            best_a = p;
            best_b = q;
        }
    }
    // Vertex of t2 against face t1
    for &q in &t2 {
        let p = closest_point_on_triangle(q, t1[0], t1[1], t1[2]);
        let d2 = p.distance_sq(q);
        if d2 < best_d2 {
            best_d2 = d2;
            best_a = p;
            best_b = q;
        }
    }
    // All 9 edge-edge pairs
    let e1 = [(t1[0], t1[1]), (t1[1], t1[2]), (t1[2], t1[0])];
    let e2 = [(t2[0], t2[1]), (t2[1], t2[2]), (t2[2], t2[0])];
    for &(a0, a1) in &e1 {
        for &(b0, b1) in &e2 {
            let (p, q) = closest_points_segment_segment(a0, a1, b0, b1);
            let d2 = p.distance_sq(q);
            if d2 < best_d2 {
                best_d2 = d2;
                best_a = p;
                best_b = q;
            }
        }
    }

    (best_a, best_b, best_d2.sqrt(), best_d2 <= 1e-18)
}

fn sat_separated(t1: [Vec3; 3], t2: [Vec3; 3], axis: Vec3, tol: f64) -> bool {
    let len2 = axis.length_sq();
    if len2 < 1e-24 {
        return false;
    }
    let inv_len = 1.0 / len2.sqrt();
    let n = axis * inv_len;
    let (mut min1, mut max1) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut min2, mut max2) = (f64::INFINITY, f64::NEG_INFINITY);
    for &p in &t1 {
        let d = p.dot(n);
        min1 = min1.min(d);
        max1 = max1.max(d);
    }
    for &p in &t2 {
        let d = p.dot(n);
        min2 = min2.min(d);
        max2 = max2.max(d);
    }
    max1 < min2 - tol || max2 < min1 - tol
}

/// Exact Separating Axis Theorem triangle-triangle intersection test (handles coplanar cases).
pub fn triangle_triangle_intersect(t1: [Vec3; 3], t2: [Vec3; 3], tol: f64) -> bool {
    let e1 = [t1[1] - t1[0], t1[2] - t1[1], t1[0] - t1[2]];
    let e2 = [t2[1] - t2[0], t2[2] - t2[1], t2[0] - t2[2]];
    let n1 = e1[0].cross(t1[2] - t1[0]);
    let n2 = e2[0].cross(t2[2] - t2[0]);

    if sat_separated(t1, t2, n1, tol) || sat_separated(t1, t2, n2, tol) {
        return false;
    }
    // 9 edge cross products
    for &a in &e1 {
        for &b in &e2 {
            if sat_separated(t1, t2, a.cross(b), tol) {
                return false;
            }
        }
    }
    // In-plane edge normals for coplanar overlap precision
    for &a in &e1 {
        if sat_separated(t1, t2, n1.cross(a), tol) {
            return false;
        }
    }
    for &b in &e2 {
        if sat_separated(t1, t2, n2.cross(b), tol) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mat4_trs_and_inverse() {
        let m = Mat4::from_trs(
            Vec3::new(1.5, -2.0, 3.25),
            Vec3::new(0.2, -0.4, 0.7),
            Vec3::new(2.0, 0.5, 1.5),
        );
        let p = Vec3::new(0.3, -0.7, 1.1);
        let world = m.transform_point(p);
        let inv = m.inverse_affine().unwrap();
        let back = inv.transform_point(world);
        assert!(back.distance(p) < 1e-11);
    }

    #[test]
    fn tri_tri_intersect_detects_crossing_coplanar_and_disjoint() {
        let a = [Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0), Vec3::new(0.0, 2.0, 0.0)];
        let b_cross = [Vec3::new(0.5, 0.5, -1.0), Vec3::new(0.5, 0.5, 1.0), Vec3::new(0.5, -1.0, 0.0)];
        let c_coplanar = [Vec3::new(0.5, 0.5, 0.0), Vec3::new(3.0, 0.5, 0.0), Vec3::new(0.5, 3.0, 0.0)];
        let d_disjoint = [Vec3::new(0.0, 0.0, 1.0), Vec3::new(2.0, 0.0, 1.0), Vec3::new(0.0, 2.0, 1.0)];
        assert!(triangle_triangle_intersect(a, b_cross, 0.0));
        assert!(triangle_triangle_intersect(a, c_coplanar, 0.0));
        assert!(!triangle_triangle_intersect(a, d_disjoint, 0.0));
        let (_, _, dist, hit) = triangle_triangle_closest(a, d_disjoint);
        assert!(!hit);
        assert!((dist - 1.0).abs() < 1e-12);
    }

    #[test]
    fn closest_point_on_triangle_handles_all_regions() {
        let a = Vec3::new(0.0, 0.0, 0.0);
        let b = Vec3::new(1.0, 0.0, 0.0);
        let c = Vec3::new(0.0, 1.0, 0.0);
        assert!(closest_point_on_triangle(Vec3::new(-1.0, -1.0, 2.0), a, b, c).distance(a) < 1e-12);
        assert!(closest_point_on_triangle(Vec3::new(0.25, 0.25, 3.0), a, b, c).distance(Vec3::new(0.25, 0.25, 0.0)) < 1e-12);
        assert!(closest_point_on_triangle(Vec3::new(0.5, -0.5, 0.0), a, b, c).distance(Vec3::new(0.5, 0.0, 0.0)) < 1e-12);
    }
}

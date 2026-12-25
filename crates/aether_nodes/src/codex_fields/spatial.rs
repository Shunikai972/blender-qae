use super::*;
use aether_math::Vec3;
fn segment(a: Vec3, b: Vec3, q: Vec3) -> Vec3 {
    let d = b - a;
    let n = d.length_sq();
    if n == 0. {
        a
    } else {
        a + d * ((q - a).dot(d) / n).clamp(0., 1.)
    }
}
/// Return the closest point's barycentric coordinates, classifying the triangle's Voronoi regions.
fn closest(a: Vec3, b: Vec3, c: Vec3, q: Vec3) -> Option<([f64; 3], f64)> {
    let ab = b - a;
    let ac = c - a;
    if ab.cross(ac).length_sq() == 0. {
        return None;
    }
    let ap = q - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    let bp = q - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    let cp = q - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    let va = d3 * d6 - d5 * d4;
    let vb = d5 * d2 - d1 * d6;
    let vc = d1 * d4 - d3 * d2;
    let w = if d1 <= 0. && d2 <= 0. {
        [1., 0., 0.]
    } else if d3 >= 0. && d4 <= d3 {
        [0., 1., 0.]
    } else if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let t = d1 / (d1 - d3);
        [1. - t, t, 0.]
    } else if d6 >= 0. && d5 <= d6 {
        [0., 0., 1.]
    } else if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let t = d2 / (d2 - d6);
        [1. - t, 0., t]
    } else if va <= 0. && d4 >= d3 && d5 >= d6 {
        let t = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        [0., 1. - t, t]
    } else {
        let t = 1. / (va + vb + vc);
        let y = vb * t;
        let z = vc * t;
        [1. - y - z, y, z]
    };
    let d = (q - (a * w[0] + b * w[1] + c * w[2])).length_sq();
    d.is_finite().then_some((w, d))
}
impl Context<'_> {
    /// Face index, source corner indices of the selected triangle, and closest-point barycentrics.
    fn closest_face(
        &self,
        q: Vec3,
        groups: Option<&[Value]>,
        group: i32,
    ) -> Option<Option<(usize, [usize; 3], [f64; 3])>> {
        let mut best = None;
        let mut distance = f64::INFINITY;
        let mut start = 0;
        for (i, f) in self.mesh.faces.iter().enumerate() {
            let base = start;
            start += f.vertices.len();
            if groups.is_some_and(|g| g.get(i) != Some(&Int(group))) {
                continue;
            }
            let point = |k: usize| Vec3::from_array(self.mesh.vertices[f.vertices[k] as usize]);
            let (triples, count) = match f.vertices.len() {
                3 => ([[0, 1, 2], [0, 0, 0]], 1),
                4 => {
                    // Blender mesh_tessellate.cc, is_quad_flip_v3_first_third_fast. It is not a shortest-diagonal rule.
                    let p = |i: usize| point(i).to_array().map(|x| x as f32);
                    let sub =
                        |a: [f32; 3], b: [f32; 3]| std::array::from_fn::<_, 3, _>(|k| a[k] - b[k]);
                    let cross = |a: [f32; 3], b: [f32; 3]| {
                        [
                            a[1] * b[2] - a[2] * b[1],
                            a[2] * b[0] - a[0] * b[2],
                            a[0] * b[1] - a[1] * b[0],
                        ]
                    };
                    let d02 = sub(p(2), p(0));
                    let a = cross(sub(p(1), p(0)), d02);
                    let b = cross(sub(p(3), p(0)), d02);
                    let flip = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] > 0.;
                    (
                        if flip {
                            [[0, 1, 3], [1, 2, 3]]
                        } else {
                            [[0, 1, 2], [0, 2, 3]]
                        },
                        2,
                    )
                }
                _ => return None,
            };
            for &corners in &triples[..count] {
                let [a, b, c] = corners;
                let (w, d) = closest(point(a), point(b), point(c), q)?;
                if d < distance {
                    distance = d;
                    best = Some((i, corners.map(|j| base + j), w));
                }
            }
        }
        Some(best)
    }
    pub fn nearest(&self, domain: Domain, q: [f64; 3]) -> Option<Option<usize>> {
        if q.iter().any(|x| !x.is_finite()) {
            return None;
        }
        let q = Vec3::from_array(q);
        let point = |i: usize| Vec3::from_array(self.mesh.vertices[i]);
        if !matches!(self.component, Component::Mesh) {
            return None;
        }
        Some(match domain {
            Curve | Instance => return None,
            Point => (0..self.len(Point)).min_by(|&a, &b| {
                (point(a) - q)
                    .length_sq()
                    .total_cmp(&(point(b) - q).length_sq())
            }),
            Edge => self
                .mesh
                .edges
                .iter()
                .enumerate()
                .map(|(i, &[a, b])| {
                    (
                        i,
                        (segment(point(a as usize), point(b as usize), q) - q).length_sq(),
                    )
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i),
            Face => self.closest_face(q, None, 0)?.map(|(i, _, _)| i),
            Corner => self.closest_face(q, None, 0)?.and_then(|(i, _, _)| {
                let base = self.mesh.faces[..i]
                    .iter()
                    .map(|f| f.vertices.len())
                    .sum::<usize>();
                self.mesh.faces[i]
                    .vertices
                    .iter()
                    .enumerate()
                    .map(|(j, &p)| (base + j, (point(p as usize) - q).length_sq()))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(j, _)| j)
            }),
        })
    }
    pub fn sample_surface(
        &self,
        expr: &Expr,
        q: [f64; 3],
        groups: &Expr,
        group: i32,
    ) -> Option<(Value, bool)> {
        if q.iter().any(|x| !x.is_finite()) {
            return None;
        }
        let attr = self.evaluate(expr, Corner)?;
        let ids = self.evaluate(groups, Face)?;
        if !matches!(ids.prototype, Int(_)) {
            return None;
        }
        let Some((_, corners, w)) =
            self.closest_face(Vec3::from_array(q), Some(&ids.values), group)?
        else {
            return Some((attr.prototype, false));
        };
        let c: [f64; 3] = std::array::from_fn(|k| {
            (0..3)
                .map(|j| w[j] * attr.values[corners[j]].channels()[k])
                .sum()
        });
        let value = match attr.prototype {
            Bool(_) => Bool(c[0] >= 0.5),
            proto => proto.from_channels(c),
        };
        value.finite().then_some((value, true))
    }
}

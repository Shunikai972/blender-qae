use super::*;
use aether_math::Vec3;
impl Context<'_> {
    pub(super) fn normals(&self, d: Domain) -> Option<Data> {
        let m = self.mesh;
        if m.custom_attributes.iter().any(|a| {
            matches!(
                a.name.as_str(),
                "custom_normal" | "sharp_edge" | "sharp_face"
            )
        }) {
            return None;
        }
        let mut face = Vec::with_capacity(m.faces.len());
        let mut vertex = vec![Vec3::ZERO; m.vertices.len()];
        let mut connected = vec![false; m.vertices.len()];
        for f in &m.faces {
            let vs = &f.vertices;
            let n = vs.len();
            let p = |i: usize| Vec3::from_array(m.vertices[vs[i % n] as usize]);
            let mut normal = Vec3::ZERO;
            for j in 0..n {
                normal = normal + p(j).cross(p(j + 1))
            }
            let normal = normal.try_normalize().unwrap_or(Vec3::Z);
            face.push(normal);
            for (j, &v) in vs.iter().enumerate() {
                let v = v as usize;
                connected[v] = true;
                let prev = (p(j + n - 1) - p(j)).try_normalize().unwrap_or(Vec3::ZERO);
                let next = (p(j + 1) - p(j)).try_normalize().unwrap_or(Vec3::ZERO);
                // Match safe_acos_approx from BLI_math_base.hh, including f32's denormal crush.
                let dot = prev.dot(next).clamp(-1., 1.) as f32;
                let mag = dot.abs();
                let m = if mag < 1. { 1. - (1. - mag) } else { 1. };
                let a = (1. - m).sqrt()
                    * (1.5707963267 + m * (-0.213300989 + m * (0.077980478 + m * (-0.02164095))));
                let angle = if dot < 0. {
                    std::f32::consts::PI - a
                } else {
                    a
                };
                vertex[v] = vertex[v] + normal * (angle as f64);
            }
        }
        for (i, v) in vertex.iter_mut().enumerate() {
            if !connected[i] {
                *v = Vec3::from_array(m.vertices[i])
            }
            *v = v.try_normalize().unwrap_or(Vec3::ZERO)
        }
        let v = match d {
            Face => face,
            Point => vertex,
            Edge => m
                .edges
                .iter()
                .map(|&[a, b]| {
                    (vertex[a as usize] + vertex[b as usize])
                        .try_normalize()
                        .unwrap_or(Vec3::ZERO)
                })
                .collect(),
            Corner if m.faces.iter().all(|f| !f.smooth) => m
                .faces
                .iter()
                .zip(face)
                .flat_map(|(f, n)| std::iter::repeat_n(n, f.vertices.len()))
                .collect(),
            // Mixed smoothing, split fans and custom loop normals need the real fan resolver.
            _ => return None,
        };
        Data::new(
            Vector([0.; 3]),
            v.into_iter()
                .map(|v| Vector(v.to_array().map(|x| x as f32)))
                .collect(),
        )
    }
}

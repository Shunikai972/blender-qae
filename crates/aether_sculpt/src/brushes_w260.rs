//! Pure-Rust Blender 5.2.2 LTS sculpt brushes ported directly from:
//! - `editors/sculpt_paint/mesh/brushes/multiplane_scrape.cc`
//! - `editors/sculpt_paint/mesh/brushes/clay_thumb.cc`
//! - `editors/sculpt_paint/mesh/brushes/snake_hook.cc`
use crate::BrushFalloff;
use aether_geometry::Mesh;
use aether_math::Vec3;

fn validate_common(
    mesh: &Mesh,
    mask: &[f32],
    center: [f64; 3],
    normal: [f64; 3],
    grab_delta: [f64; 3],
    radius: f64,
    bstrength: f64,
    hardness: f64,
) -> Result<(Vec3, Vec3, Vec3), String> {
    if mesh.vertices.len() > 250_000
        || mesh.vertices.iter().flatten().any(|x| !x.is_finite())
        || mask.len() != mesh.vertices.len()
        || mask.iter().any(|m| !m.is_finite() || !(0.0..=1.0).contains(m))
        || center.iter().chain(&normal).chain(&grab_delta).any(|x| !x.is_finite())
        || !radius.is_finite()
        || radius <= 0.0
        || !bstrength.is_finite()
        || !hardness.is_finite()
        || !(0.0..=1.0).contains(&hardness)
    {
        return Err("invalid sculpt brush parameters".into());
    }
    let n = Vec3::from_array(normal)
        .try_normalize()
        .ok_or("zero sculpt area normal")?;
    let c = Vec3::from_array(center);
    let d = Vec3::from_array(grab_delta);
    Ok((c, n, d))
}

fn rotate_around_axis(v: Vec3, axis_unit: Vec3, angle_rad: f64) -> Vec3 {
    let (s, c) = angle_rad.sin_cos();
    v * c + axis_unit.cross(v) * s + axis_unit * (axis_unit.dot(v) * (1.0 - c))
}

fn apply_hardness_falloff(dist: f64, radius: f64, hardness: f64, falloff: BrushFalloff) -> f64 {
    if dist >= radius {
        return 0.0;
    }
    let plateau = radius * hardness;
    let d_eff = if dist <= plateau {
        0.0
    } else {
        (dist - plateau) / (1.0 - hardness).max(1e-12)
    };
    falloff.evaluate(d_eff, radius)
}

/// Parameters for `multiplane_scrape.cc` (`do_multiplane_scrape_brush`, lines 554-685).
#[derive(Debug, Clone, Copy)]
pub struct MultiplaneScrapeDab {
    pub center: [f64; 3],
    pub area_normal: [f64; 3],
    pub grab_delta: [f64; 3],
    pub radius: f64,
    pub angle_deg: f64,
    pub bstrength: f64,
    pub hardness: f64,
    pub falloff: BrushFalloff,
}

pub fn apply_multiplane_scrape_dab(
    original: &Mesh,
    mask: &[f32],
    p: MultiplaneScrapeDab,
) -> Result<Mesh, String> {
    let (center, area_n, grab_d) = validate_common(
        original, mask, p.center, p.area_normal, p.grab_delta, p.radius, p.bstrength, p.hardness,
    )?;
    if !p.angle_deg.is_finite() {
        return Err("non-finite multiplane scrape angle".into());
    }
    if grab_d.length() <= 1e-12 {
        return Ok(original.clone());
    }
    let x_axis = area_n
        .cross(grab_d)
        .try_normalize()
        .ok_or("grab delta parallel to area normal")?;
    let y_axis = area_n
        .cross(x_axis)
        .try_normalize()
        .ok_or("degenerate multiplane scrape basis")?;
    let half_rad = (p.angle_deg * 0.5).to_radians();
    let strength = p.bstrength.abs();
    let angle = if p.bstrength < 0.0 { -p.angle_deg } else { p.angle_deg };
    // `plane_0` (`local.x <= 0`) rotated +half_rad, `plane_1` (`local.x > 0`) rotated -half_rad around local y.
    let n0 = rotate_around_axis(area_n, y_axis, if p.bstrength < 0.0 { -half_rad } else { half_rad }).normalize();
    let n1 = rotate_around_axis(area_n, y_axis, if p.bstrength < 0.0 { half_rad } else { -half_rad }).normalize();

    let mut out = original.clone();
    for (i, co) in out.vertices.iter_mut().enumerate() {
        if mask[i] >= 1.0 {
            continue;
        }
        let pos = Vec3::from_array(*co);
        let rel = pos - center;
        let d_sphere = rel.length();
        if d_sphere >= p.radius {
            continue;
        }
        let lx = rel.dot(x_axis);
        let ly = rel.dot(y_axis);
        let lz = rel.dot(area_n);
        let plane_n = if lx <= 0.0 { n0 } else { n1 };
        let signed = rel.dot(plane_n);
        // `filter_plane_side_factors` (`multiplane_scrape.cc:83-88`).
        if angle >= 0.0 && signed <= 0.0 {
            continue;
        }
        // `calc_distances` (`multiplane_scrape.cc:100-102`).
        let dist_deformed = (lx * lx + (ly * 2.0) * (ly * 2.0) + lz * lz).sqrt();
        if dist_deformed >= p.radius {
            continue;
        }
        let fade = (1.0 - mask[i] as f64)
            * apply_hardness_falloff(dist_deformed, p.radius, p.hardness, p.falloff)
            * strength;
        let trans = plane_n * (-signed * fade);
        *co = (pos + trans).to_array();
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

/// Parameters for `clay_thumb.cc` (`do_clay_thumb_brush`, lines 143-206).
#[derive(Debug, Clone, Copy)]
pub struct ClayThumbDab {
    pub center: [f64; 3],
    pub area_normal: [f64; 3],
    pub grab_delta: [f64; 3],
    pub radius: f64,
    pub front_angle_deg: f64,
    pub bstrength: f64,
    pub hardness: f64,
    pub falloff: BrushFalloff,
}

pub fn apply_clay_thumb_dab(
    original: &Mesh,
    mask: &[f32],
    p: ClayThumbDab,
) -> Result<Mesh, String> {
    let (center, area_n, grab_d) = validate_common(
        original, mask, p.center, p.area_normal, p.grab_delta, p.radius, p.bstrength, p.hardness,
    )?;
    if !p.front_angle_deg.is_finite() {
        return Err("non-finite clay thumb front angle".into());
    }
    if grab_d.length() <= 1e-12 {
        return Ok(original.clone());
    }
    let x_axis = area_n
        .cross(grab_d)
        .try_normalize()
        .ok_or("grab delta parallel to area normal")?;
    let angle_clamped = p.front_angle_deg.clamp(0.0, 60.0);
    let plane_n = rotate_around_axis(area_n, x_axis, -angle_clamped.to_radians()).normalize();

    let mut out = original.clone();
    for (i, co) in out.vertices.iter_mut().enumerate() {
        if mask[i] >= 1.0 {
            continue;
        }
        let pos = Vec3::from_array(*co);
        let rel = pos - center;
        let d = rel.length();
        if d >= p.radius {
            continue;
        }
        let fade = (1.0 - mask[i] as f64)
            * apply_hardness_falloff(d, p.radius, p.hardness, p.falloff)
            * p.bstrength;
        let signed = rel.dot(plane_n);
        *co = (pos + plane_n * (-signed * fade)).to_array();
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

/// Parameters for `snake_hook.cc` (`calc_pinch_influence` + translation, lines 86-215).
#[derive(Debug, Clone, Copy)]
pub struct SnakeHookDab {
    pub center: [f64; 3],
    pub grab_delta: [f64; 3],
    pub radius: f64,
    pub bstrength: f64,
    pub crease_pinch_factor: f64,
    pub hardness: f64,
    pub falloff: BrushFalloff,
}

pub fn apply_snake_hook_dab(
    original: &Mesh,
    mask: &[f32],
    p: SnakeHookDab,
) -> Result<Mesh, String> {
    let (center, _, grab_d) = validate_common(
        original, mask, p.center, [0.0, 0.0, 1.0], p.grab_delta, p.radius, p.bstrength, p.hardness,
    )?;
    if !p.crease_pinch_factor.is_finite() {
        return Err("non-finite pinch factor".into());
    }
    let gd_len = grab_d.length();
    if gd_len <= 1e-12 {
        return Ok(original.clone());
    }
    let pinch = 2.0 * (0.5 - p.crease_pinch_factor) * gd_len / p.radius;
    let inv_len_sq = -1.0 / (gd_len * gd_len);

    let mut out = original.clone();
    for (i, co) in out.vertices.iter_mut().enumerate() {
        if mask[i] >= 1.0 {
            continue;
        }
        let pos = Vec3::from_array(*co);
        let d = (pos - center).length();
        if d >= p.radius {
            continue;
        }
        let factor = (1.0 - mask[i] as f64)
            * apply_hardness_falloff(d, p.radius, p.hardness, p.falloff)
            * p.bstrength;
        let mut trans = grab_d * factor;
        if (p.crease_pinch_factor - 0.5).abs() > 1e-12 {
            // Exact `calc_pinch_influence` (`snake_hook.cc:104-127`).
            let raw = (pos - center) + grab_d;
            let dp_init = raw + grab_d * (raw.dot(grab_d) * inv_len_sq);
            let mut pinch_fade = pinch * factor;
            if pinch > 0.0 {
                let s = (dp_init.length() / p.radius).min(1.0);
                pinch_fade *= s * s;
            }
            let dp_scaled = dp_init * (1.0 + pinch_fade);
            trans = trans + (dp_init - dp_scaled);
        }
        *co = (pos + trans).to_array();
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::Face;

    fn grid_plane(n: usize) -> Mesh {
        let mut verts = Vec::new();
        let mut faces = Vec::new();
        for iy in 0..=n {
            for ix in 0..=n {
                let x = ix as f64 / n as f64 * 2.0 - 1.0;
                let y = iy as f64 / n as f64 * 2.0 - 1.0;
                verts.push([x, y, 0.0]);
            }
        }
        let row = n + 1;
        for iy in 0..n {
            for ix in 0..n {
                let a = (iy * row + ix) as u32;
                let b = a + 1;
                let c = b + row as u32;
                let d = a + row as u32;
                faces.push(Face { vertices: vec![a, b, c, d], material_index: 0, smooth: false });
            }
        }
        Mesh::new("Grid", verts, faces)
    }

    #[test]
    fn multiplane_scrape_creases_symmetrically_along_stroke() {
        let mut m = grid_plane(8);
        // Concave trough (slope 0.8 > tan(10 deg)) so both sides lie above the planes centered at z=0.
        for v in &mut m.vertices {
            v[2] = 0.8 * v[0].abs();
        }
        let mask = vec![0.0; m.vertices.len()];
        let out = apply_multiplane_scrape_dab(
            &m,
            &mask,
            MultiplaneScrapeDab {
                center: [0.0, 0.0, 0.0],
                area_normal: [0.0, 0.0, 1.0],
                grab_delta: [0.0, 0.1, 0.0],
                radius: 0.9,
                angle_deg: 20.0,
                bstrength: 0.8,
                hardness: 0.0,
                falloff: BrushFalloff::Smooth,
            },
        )
        .unwrap();
        let mut moved = 0;
        for (a, b) in m.vertices.iter().zip(&out.vertices) {
            if (b[2] - a[2]).abs() > 1e-6 {
                moved += 1;
            }
        }
        assert!(moved > 0, "expected multiplane scrape displacement");
        let i_neg = m.vertices.iter().position(|v| (v[0] + 0.25).abs() < 1e-9 && v[1].abs() < 1e-9).unwrap();
        let i_pos = m.vertices.iter().position(|v| (v[0] - 0.25).abs() < 1e-9 && v[1].abs() < 1e-9).unwrap();
        assert!((out.vertices[i_neg][2] - out.vertices[i_pos][2]).abs() < 1e-12);
    }

    #[test]
    fn clay_thumb_tilts_plane_forward_and_clamps_angle() {
        let m = grid_plane(8);
        let mask = vec![0.0; m.vertices.len()];
        let out = apply_clay_thumb_dab(
            &m,
            &mask,
            ClayThumbDab {
                center: [0.0, 0.0, 0.0],
                area_normal: [0.0, 0.0, 1.0],
                grab_delta: [0.0, 0.2, 0.0],
                radius: 0.8,
                front_angle_deg: 90.0, // clamped to 60 deg per clay_thumb.cc:175
                bstrength: 1.0,
                hardness: 0.0,
                falloff: BrushFalloff::Smooth,
            },
        )
        .unwrap();
        let out60 = apply_clay_thumb_dab(
            &m,
            &mask,
            ClayThumbDab {
                center: [0.0, 0.0, 0.0],
                area_normal: [0.0, 0.0, 1.0],
                grab_delta: [0.0, 0.2, 0.0],
                radius: 0.8,
                front_angle_deg: 60.0,
                bstrength: 1.0,
                hardness: 0.0,
                falloff: BrushFalloff::Smooth,
            },
        )
        .unwrap();
        for (a, b) in out.vertices.iter().zip(&out60.vertices) {
            assert_eq!(a, b);
        }
        // Opposite sides along stroke move in opposite vertical directions around the tilted plane.
        let i_front = m.vertices.iter().position(|v| v[0].abs() < 1e-9 && (v[1] - 0.25).abs() < 1e-9).unwrap();
        let i_back = m.vertices.iter().position(|v| v[0].abs() < 1e-9 && (v[1] + 0.25).abs() < 1e-9).unwrap();
        let z_front = out.vertices[i_front][2];
        let z_back = out.vertices[i_back][2];
        assert!(z_front * z_back < 0.0, "expected tilted plane sign flip: {z_front} vs {z_back}");
    }

    #[test]
    fn snake_hook_pulls_along_delta_with_pinch_and_respects_mask() {
        let m = grid_plane(8);
        let mut mask = vec![0.0; m.vertices.len()];
        let center_idx = m.vertices.iter().position(|v| v[0].abs() < 1e-9 && v[1].abs() < 1e-9).unwrap();
        let side_idx = m.vertices.iter().position(|v| (v[0] - 0.25).abs() < 1e-9 && v[1].abs() < 1e-9).unwrap();
        mask[center_idx] = 1.0;
        let out = apply_snake_hook_dab(
            &m,
            &mask,
            SnakeHookDab {
                center: [0.0, 0.0, 0.0],
                grab_delta: [0.0, 0.0, 0.5],
                radius: 0.8,
                bstrength: 1.0,
                crease_pinch_factor: 0.9, // negative pinch -> pinches inward when > 0.5? Wait: 2*(0.5-0.9) < 0 expands radially!
                hardness: 0.0,
                falloff: BrushFalloff::Smooth,
            },
        )
        .unwrap();
        assert_eq!(out.vertices[center_idx], m.vertices[center_idx]);
        assert!(out.vertices[side_idx][2] > 0.3, "expected vertical snake hook pull");
        assert!((out.vertices[side_idx][0] - m.vertices[side_idx][0]).abs() > 1e-3, "expected radial pinch influence");
    }
}

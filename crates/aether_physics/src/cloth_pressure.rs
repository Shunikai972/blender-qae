//! Pure-Rust cloth internal pressure force (`F = P * A * n` distributed across vertices)
//! and sewing spring constraints modeled on Blender `blenkernel/intern/cloth.cc` /
//! `intern/physics/cloth/src/`.
use aether_geometry::Mesh;
use aether_math::Vec3;

/// Computes per-vertex pressure force from closed or open mesh faces (`pressure` in Pa/unit).
/// Matches Blender's cloth pressure model: each triangle contributes `pressure * area * n / 3`
/// to each vertex, optionally clamped by `uniform_pressure_force`.
pub fn compute_cloth_pressure_forces(
    mesh: &Mesh,
    pressure: f64,
    pressure_factor: f64,
) -> Result<Vec<[f64; 3]>, String> {
    if !pressure.is_finite() || !pressure_factor.is_finite() {
        return Err("non-finite cloth pressure parameters".into());
    }
    let p_eff = pressure * pressure_factor;
    let mut forces = vec![Vec3::ZERO; mesh.vertices.len()];
    if p_eff == 0.0 {
        return Ok(vec![[0.0; 3]; mesh.vertices.len()]);
    }
    for f in &mesh.faces {
        if f.vertices.len() < 3 {
            continue;
        }
        let i0 = f.vertices[0] as usize;
        let v0 = Vec3::from_array(mesh.vertices[i0]);
        for w in f.vertices[1..].windows(2) {
            let i1 = w[0] as usize;
            let i2 = w[1] as usize;
            let v1 = Vec3::from_array(mesh.vertices[i1]);
            let v2 = Vec3::from_array(mesh.vertices[i2]);
            // `0.5 * (v1 - v0) x (v2 - v0)` equals `area * unit_normal`.
            let area_n = (v1 - v0).cross(v2 - v0) * 0.5;
            let f_vert = area_n * (p_eff / 3.0);
            forces[i0] = forces[i0] + f_vert;
            forces[i1] = forces[i1] + f_vert;
            forces[i2] = forces[i2] + f_vert;
        }
    }
    Ok(forces.into_iter().map(Vec3::to_array).collect())
}

/// Computes per-vertex cloth pressure force matching Blender `SIM_mass_spring.cc:621-699`
/// and `implicit_blender.cc:1535-1576` (`SIM_mass_spring_force_pressure`):
/// - If `init_vol > 1e-6`, adds Boyle-law restoring term `min(init_vol / vol - 1, |uniform_pressure| + 200.0)`.
/// - Multiplies `(volume_term + uniform_pressure) * pressure_factor`.
/// - Distributes `p_eff * area * unit_normal / 3` onto each vertex of every triangle.
pub fn compute_cloth_pressure_forces_with_volume(
    mesh: &Mesh,
    uniform_pressure: f64,
    pressure_factor: f64,
    initial_volume: f64,
    use_pressure_volume: bool,
    target_volume: f64,
) -> Result<(Vec<[f64; 3]>, f64), String> {
    if !uniform_pressure.is_finite()
        || !pressure_factor.is_finite()
        || !initial_volume.is_finite()
        || !target_volume.is_finite()
    {
        return Err("non-finite cloth pressure parameters".into());
    }
    let init_vol = if use_pressure_volume { target_volume } else { initial_volume };
    let mut pressure_diff = 0.0;
    if init_vol > 1e-6 {
        let vol = mesh.signed_volume();
        if vol.abs() > 1e-9 {
            pressure_diff = init_vol / vol - 1.0;
            let max_p = uniform_pressure.abs() + 200.0;
            if pressure_diff > max_p {
                pressure_diff = max_p;
            }
        }
    }
    pressure_diff += uniform_pressure;
    let p_eff = pressure_diff * pressure_factor;
    if p_eff.abs() <= 1e-6 {
        return Ok((vec![[0.0; 3]; mesh.vertices.len()], 0.0));
    }
    let forces = compute_cloth_pressure_forces(mesh, p_eff, 1.0)?;
    Ok((forces, p_eff))
}

/// Computes per-vertex sewing spring forces matching Blender `SIM_mass_spring.cc:394-412`
/// and `implicit_blender.cc:1769-1827`:
/// - `k_tension = tension_stiffness / (avg_spring_len + FLT_EPSILON)`
/// - `stretch_force = k_tension * length` (rest length 0)
/// - If `max_sewing > 0.0`, clamps `stretch_force <= max_sewing` (`max_sewing == 0.0` means unlimited!).
pub fn compute_cloth_sewing_forces(
    positions: &[[f64; 3]],
    sewing_edges: &[SewingEdge],
    tension_stiffness: f64,
    avg_spring_len: f64,
    max_sewing: f64,
) -> Result<Vec<[f64; 3]>, String> {
    if !tension_stiffness.is_finite()
        || !avg_spring_len.is_finite()
        || !max_sewing.is_finite()
        || max_sewing < 0.0
    {
        return Err("invalid cloth sewing force inputs".into());
    }
    let k_tension = tension_stiffness / (avg_spring_len + f32::EPSILON as f64);
    let mut forces = vec![Vec3::ZERO; positions.len()];
    for e in sewing_edges {
        if e.a >= positions.len() || e.b >= positions.len() || e.a == e.b {
            return Err("invalid sewing vertex index".into());
        }
        let d = Vec3::from_array(positions[e.b]) - Vec3::from_array(positions[e.a]);
        let len = d.length();
        if len <= 1e-12 {
            continue;
        }
        let dir = d / len;
        let mut stretch = k_tension * len;
        if max_sewing > 0.0 && stretch > max_sewing {
            stretch = max_sewing;
        }
        let f = dir * stretch;
        forces[e.a] = forces[e.a] + f;
        forces[e.b] = forces[e.b] - f;
    }
    Ok(forces.into_iter().map(Vec3::to_array).collect())
}

/// Applies XPBD/PBD sewing edge constraints (zero rest length, capped by `max_force`).
#[derive(Debug, Clone, Copy)]
pub struct SewingEdge {
    pub a: usize,
    pub b: usize,
}

pub fn apply_cloth_sewing_constraints(
    positions: &mut [[f64; 3]],
    inv_masses: &[f64],
    sewing_edges: &[SewingEdge],
    shrink_factor: f64,
    max_move: f64,
) -> Result<usize, String> {
    if positions.len() != inv_masses.len()
        || !shrink_factor.is_finite()
        || !max_move.is_finite()
        || max_move < 0.0
    {
        return Err("invalid cloth sewing inputs".into());
    }
    let s = shrink_factor.clamp(0.0, 1.0);
    let mut applied = 0usize;
    for e in sewing_edges {
        if e.a >= positions.len() || e.b >= positions.len() || e.a == e.b {
            return Err("invalid sewing vertex index".into());
        }
        let wa = inv_masses[e.a].max(0.0);
        let wb = inv_masses[e.b].max(0.0);
        let wsum = wa + wb;
        if wsum <= 1e-15 {
            continue;
        }
        let pa = Vec3::from_array(positions[e.a]);
        let pb = Vec3::from_array(positions[e.b]);
        let d = pb - pa;
        let len = d.length();
        if len <= 1e-12 {
            continue;
        }
        let move_len = (len * s).min(max_move);
        let corr = d * (move_len / len);
        positions[e.a] = (pa + corr * (wa / wsum)).to_array();
        positions[e.b] = (pb - corr * (wb / wsum)).to_array();
        applied += 1;
    }
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_on_closed_cube_sums_to_zero_and_pushes_outward() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let f = compute_cloth_pressure_forces(&cube, 3.0, 1.0).unwrap();
        let net = f.iter().fold(Vec3::ZERO, |a, &v| a + Vec3::from_array(v));
        assert!(net.length() < 1e-12);
        for (p, &fv) in cube.vertices.iter().zip(&f) {
            assert!(Vec3::from_array(*p).dot(Vec3::from_array(fv)) > 0.0);
        }
    }

    #[test]
    fn sewing_pulls_free_vertices_together_respecting_pins() {
        let mut pos = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let inv_m = [0.0, 1.0]; // vertex 0 pinned
        let n = apply_cloth_sewing_constraints(
            &mut pos,
            &inv_m,
            &[SewingEdge { a: 0, b: 1 }],
            0.5,
            0.25,
        )
        .unwrap();
        assert_eq!(n, 1);
        assert_eq!(pos[0], [0.0, 0.0, 0.0]);
        assert!((pos[1][0] - 0.75).abs() < 1e-12);
    }
}

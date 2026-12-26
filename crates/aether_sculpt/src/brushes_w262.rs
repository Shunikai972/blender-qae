//! Pure-Rust Blender 5.2.2 LTS sculpt brushes ported directly from:
//! - `editors/sculpt_paint/mesh/brushes/thumb.cc`
//! - `editors/sculpt_paint/mesh/brushes/surface_smooth.cc` + `sculpt_smooth.cc` (HC Smooth)
//! - `editors/sculpt_paint/mesh/brushes/enhance_details.cc`
//! - `editors/sculpt_paint/mesh/brushes/bmesh_topology_rake.cc` + `sculpt_smooth.cc`
//! - `editors/sculpt_paint/mesh/brushes/relax.cc` + `sculpt_smooth.cc`
//! - `editors/sculpt_paint/mesh/brushes/smooth_mask.cc`
//! - `editors/sculpt_paint/mesh/brushes/multires_displacement_smear.cc`
use crate::BrushFalloff;
use aether_geometry::Mesh;
use aether_math::Vec3;
use std::collections::{BTreeMap, BTreeSet};

const MAX_VERTS: usize = 250_000;
const MAX_INCIDENCE: usize = 2_000_000;

fn validate_mesh_and_mask(mesh: &Mesh, mask: &[f32]) -> Result<(), String> {
    let n = mesh.vertices.len();
    if n > MAX_VERTS
        || mesh.faces.len() > MAX_VERTS
        || mesh.vertices.iter().flatten().any(|x| !x.is_finite())
        || mask.len() != n
        || mask.iter().any(|m| !m.is_finite() || !(0.0..=1.0).contains(m))
        || mesh
            .faces
            .iter()
            .any(|f| f.vertices.len() < 3 || f.vertices.iter().any(|&v| v as usize >= n))
    {
        return Err("invalid sculpt mesh or mask".into());
    }
    Ok(())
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

fn validate_center_radius(
    center: [f64; 3],
    radius: f64,
    bstrength: f64,
    hardness: f64,
) -> Result<Vec3, String> {
    if center.iter().any(|x| !x.is_finite())
        || !radius.is_finite()
        || radius <= 0.0
        || !bstrength.is_finite()
        || !hardness.is_finite()
        || !(0.0..=1.0).contains(&hardness)
    {
        return Err("invalid sculpt dab parameters".into());
    }
    Ok(Vec3::from_array(center))
}

fn build_neighbors(mesh: &Mesh, hidden_faces: &[bool]) -> Result<Vec<Vec<usize>>, String> {
    let n = mesh.vertices.len();
    if !hidden_faces.is_empty() && hidden_faces.len() != mesh.faces.len() {
        return Err("hidden_faces length mismatch".into());
    }
    let mut sets = vec![BTreeSet::new(); n];
    let mut incidence = 0usize;
    for (fi, f) in mesh.faces.iter().enumerate() {
        if hidden_faces.get(fi) == Some(&true) {
            continue;
        }
        incidence = incidence.checked_add(f.vertices.len()).ok_or("neighbor budget")?;
        if incidence > MAX_INCIDENCE {
            return Err("neighbor budget exceeded".into());
        }
        let m = f.vertices.len();
        for j in 0..m {
            let a = f.vertices[j] as usize;
            let b = f.vertices[(j + 1) % m] as usize;
            if a != b {
                sets[a].insert(b);
                sets[b].insert(a);
            }
        }
    }
    Ok(sets.into_iter().map(|s| s.into_iter().collect()).collect())
}

fn ordered_edge(a: usize, b: usize) -> (usize, usize) {
    if a < b { (a, b) } else { (b, a) }
}

fn build_boundary_info(
    mesh: &Mesh,
    hidden_faces: &[bool],
) -> Result<(Vec<bool>, BTreeSet<(usize, usize)>), String> {
    let n = mesh.vertices.len();
    let mut edge_counts: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        if hidden_faces.get(fi) == Some(&true) {
            continue;
        }
        let m = f.vertices.len();
        for j in 0..m {
            let a = f.vertices[j] as usize;
            let b = f.vertices[(j + 1) % m] as usize;
            if a != b {
                *edge_counts.entry(ordered_edge(a, b)).or_insert(0) += 1;
            }
        }
    }
    let mut boundary_verts = vec![false; n];
    let mut boundary_edges = BTreeSet::new();
    for (edge, count) in edge_counts {
        if count == 1 {
            boundary_verts[edge.0] = true;
            boundary_verts[edge.1] = true;
            boundary_edges.insert(edge);
        }
    }
    Ok((boundary_verts, boundary_edges))
}

fn build_vert_to_face_sets(mesh: &Mesh, face_sets: &[i32]) -> Result<Vec<bool>, String> {
    let n = mesh.vertices.len();
    if face_sets.is_empty() {
        return Ok(vec![false; n]);
    }
    if face_sets.len() != mesh.faces.len() {
        return Err("face_sets length mismatch".into());
    }
    let mut first: Vec<Option<i32>> = vec![None; n];
    let mut unique = vec![false; n];
    for (fi, f) in mesh.faces.iter().enumerate() {
        let fs = face_sets[fi];
        for &v in &f.vertices {
            let vi = v as usize;
            match first[vi] {
                None => first[vi] = Some(fs),
                Some(prev) if prev != fs => unique[vi] = true,
                _ => {}
            }
        }
    }
    Ok(unique)
}

fn vertex_normals(mesh: &Mesh) -> Vec<Vec3> {
    let n = mesh.vertices.len();
    let mut acc = vec![Vec3::ZERO; n];
    for f in &mesh.faces {
        if f.vertices.len() < 3 {
            continue;
        }
        let v0 = Vec3::from_array(mesh.vertices[f.vertices[0] as usize]);
        let mut fn_sum = Vec3::ZERO;
        for w in f.vertices[1..].windows(2) {
            let v1 = Vec3::from_array(mesh.vertices[w[0] as usize]);
            let v2 = Vec3::from_array(mesh.vertices[w[1] as usize]);
            fn_sum = fn_sum + (v1 - v0).cross(v2 - v0);
        }
        for &vi in &f.vertices {
            acc[vi as usize] = acc[vi as usize] + fn_sum;
        }
    }
    acc.into_iter()
        .map(|v| v.try_normalize().unwrap_or(Vec3::ZERO))
        .collect()
}

fn compute_factors(
    orig: &Mesh,
    mask: &[f32],
    hidden_verts: &[bool],
    center: Vec3,
    radius: f64,
    hardness: f64,
    falloff: BrushFalloff,
    strength: f64,
) -> Result<Vec<f64>, String> {
    if !hidden_verts.is_empty() && hidden_verts.len() != orig.vertices.len() {
        return Err("hidden_verts length mismatch".into());
    }
    Ok(orig
        .vertices
        .iter()
        .enumerate()
        .map(|(i, co)| {
            if hidden_verts.get(i) == Some(&true) || mask[i] >= 1.0 {
                return 0.0;
            }
            let d = Vec3::from_array(*co).distance(center);
            if d >= radius {
                return 0.0;
            }
            (1.0 - mask[i] as f64)
                * apply_hardness_falloff(d, radius, hardness, falloff)
                * strength
        })
        .collect())
}

/// Parameters for `brushes/thumb.cc` (`do_thumb_brush`, lines 134-146).
#[derive(Debug, Clone, Copy)]
pub struct ThumbDab {
    pub center: [f64; 3],
    pub area_normal: [f64; 3],
    pub grab_delta: [f64; 3],
    pub radius: f64,
    pub bstrength: f64,
    pub hardness: f64,
    pub falloff: BrushFalloff,
}

pub fn apply_thumb_dab(original: &Mesh, current: &Mesh, mask: &[f32], p: ThumbDab) -> Result<Mesh, String> {
    validate_mesh_and_mask(original, mask)?;
    if current.vertices.len() != original.vertices.len() {
        return Err("thumb current/original vertex mismatch".into());
    }
    let center = validate_center_radius(p.center, p.radius, p.bstrength, p.hardness)?;
    if p.area_normal.iter().chain(&p.grab_delta).any(|x| !x.is_finite()) {
        return Err("non-finite thumb vector".into());
    }
    let normal = Vec3::from_array(p.area_normal)
        .try_normalize()
        .ok_or("zero thumb area normal")?;
    let grab_delta = Vec3::from_array(p.grab_delta);
    // `thumb.cc:146`: offset = cross(cross(normal, grab_delta), normal) * bstrength
    let offset = normal.cross(grab_delta).cross(normal) * p.bstrength;
    let factors = compute_factors(original, mask, &[], center, p.radius, p.hardness, p.falloff, 1.0)?;
    let mut out = current.clone();
    for (i, co) in out.vertices.iter_mut().enumerate() {
        if factors[i] > 0.0 {
            let pos = Vec3::from_array(*co) + offset * factors[i];
            *co = pos.to_array();
        }
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

/// Parameters for `brushes/surface_smooth.cc` (HC Smooth, `sculpt_smooth.cc:420-456`).
#[derive(Debug, Clone, Copy)]
pub struct SurfaceSmoothDab {
    pub center: [f64; 3],
    pub radius: f64,
    pub bstrength: f64,
    pub hardness: f64,
    pub falloff: BrushFalloff,
    pub shape_preservation: f64, // alpha
    pub current_vertex: f64,     // beta
    pub iterations: usize,
}

pub fn apply_surface_smooth_dab(
    original: &Mesh,
    current: &Mesh,
    mask: &[f32],
    hidden_faces: &[bool],
    p: SurfaceSmoothDab,
) -> Result<Mesh, String> {
    validate_mesh_and_mask(original, mask)?;
    if current.vertices.len() != original.vertices.len() {
        return Err("surface_smooth current/original vertex mismatch".into());
    }
    if !p.shape_preservation.is_finite()
        || !(0.0..=1.0).contains(&p.shape_preservation)
        || !p.current_vertex.is_finite()
        || !(0.0..=1.0).contains(&p.current_vertex)
        || p.iterations > 64
    {
        return Err("invalid surface_smooth parameters".into());
    }
    let center = validate_center_radius(p.center, p.radius, p.bstrength, p.hardness)?;
    let neighbors = build_neighbors(current, hidden_faces)?;
    let factors: Vec<f64> = compute_factors(
        current,
        mask,
        &[],
        center,
        p.radius,
        p.hardness,
        p.falloff,
        p.bstrength,
    )?
    .into_iter()
    .map(|f| f.clamp(0.0, 1.0))
    .collect();

    let n = current.vertices.len();
    let alpha = p.shape_preservation;
    let beta = p.current_vertex;
    let mut out = current.clone();
    let mut lap_disp = vec![Vec3::ZERO; n];
    let mut next_pos = vec![Vec3::ZERO; n];
    let mut next_disp = vec![Vec3::ZERO; n];

    for _ in 0..p.iterations {
        // Step 1: `surface_smooth_laplacian_step` (`sculpt_smooth.cc:420-440`).
        for i in 0..n {
            if neighbors[i].is_empty() {
                next_pos[i] = Vec3::from_array(out.vertices[i]);
                lap_disp[i] = Vec3::ZERO;
                continue;
            }
            let avg = neighbors[i]
                .iter()
                .fold(Vec3::ZERO, |a, &j| a + Vec3::from_array(out.vertices[j]))
                / (neighbors[i].len() as f64);
            let pos = Vec3::from_array(out.vertices[i]);
            let orig_p = Vec3::from_array(original.vertices[i]);
            let d = orig_p * alpha + pos * (1.0 - alpha);
            lap_disp[i] = avg - d;
            next_pos[i] = pos + (avg - pos) * factors[i];
        }
        for i in 0..n {
            out.vertices[i] = next_pos[i].to_array();
        }
        // Step 2: `surface_smooth_displace_step` (`sculpt_smooth.cc:442-456`).
        for i in 0..n {
            if neighbors[i].is_empty() || factors[i] == 0.0 {
                next_disp[i] = Vec3::ZERO;
                continue;
            }
            let avg_lap = neighbors[i]
                .iter()
                .fold(Vec3::ZERO, |a, &j| a + lap_disp[j])
                / (neighbors[i].len() as f64);
            let b_cur = avg_lap * (1.0 - beta) + lap_disp[i] * beta;
            next_disp[i] = (-b_cur) * factors[i];
        }
        for i in 0..n {
            let pos = Vec3::from_array(out.vertices[i]) + next_disp[i];
            out.vertices[i] = pos.to_array();
        }
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

/// Computes `detail_directions` as in `enhance_details.cc:133-160` (`avg - pos`).
pub fn calc_enhance_detail_directions(mesh: &Mesh, hidden_faces: &[bool]) -> Result<Vec<[f64; 3]>, String> {
    let mask = vec![0.0f32; mesh.vertices.len()];
    validate_mesh_and_mask(mesh, &mask)?;
    let neighbors = build_neighbors(mesh, hidden_faces)?;
    let mut dirs = Vec::with_capacity(mesh.vertices.len());
    for (i, co) in mesh.vertices.iter().enumerate() {
        let p = Vec3::from_array(*co);
        if neighbors[i].is_empty() {
            dirs.push([0.0; 3]);
        } else {
            let avg = neighbors[i]
                .iter()
                .fold(Vec3::ZERO, |a, &j| a + Vec3::from_array(mesh.vertices[j]))
                / (neighbors[i].len() as f64);
            dirs.push((avg - p).to_array());
        }
    }
    Ok(dirs)
}

/// Applies `brushes/enhance_details.cc` (`do_enhance_details_brush`, lines 200-277).
/// Note: positive `bstrength` moves along cached `avg - pos` (smooths); negative enhances details.
#[derive(Debug, Clone, Copy)]
pub struct EnhanceDetailsDab {
    pub center: [f64; 3],
    pub radius: f64,
    pub bstrength: f64,
    pub hardness: f64,
    pub falloff: BrushFalloff,
}

pub fn apply_enhance_details_dab(
    mesh: &Mesh,
    mask: &[f32],
    detail_directions: &[[f64; 3]],
    p: EnhanceDetailsDab,
) -> Result<Mesh, String> {
    validate_mesh_and_mask(mesh, mask)?;
    if detail_directions.len() != mesh.vertices.len()
        || detail_directions.iter().flatten().any(|x| !x.is_finite())
    {
        return Err("invalid detail_directions".into());
    }
    let center = validate_center_radius(p.center, p.radius, p.bstrength, p.hardness)?;
    let strength = p.bstrength.clamp(-1.0, 1.0);
    let factors = compute_factors(mesh, mask, &[], center, p.radius, p.hardness, p.falloff, strength)?;
    let mut out = mesh.clone();
    for (i, co) in out.vertices.iter_mut().enumerate() {
        let d = Vec3::from_array(detail_directions[i]) * factors[i];
        *co = (Vec3::from_array(*co) + d).to_array();
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

/// Parameters for `brushes/bmesh_topology_rake.cc` + `sculpt_smooth.cc:351-393`.
#[derive(Debug, Clone, Copy)]
pub struct TopologyRakeDab {
    pub center: [f64; 3],
    pub area_normal: [f64; 3],
    pub grab_delta: [f64; 3],
    pub radius: f64,
    pub bstrength: f64,
    pub pressure: f64,
    pub hardness: f64,
    pub falloff: BrushFalloff,
}

pub fn apply_topology_rake_dab(
    mesh: &Mesh,
    mask: &[f32],
    hidden_faces: &[bool],
    p: TopologyRakeDab,
) -> Result<Mesh, String> {
    validate_mesh_and_mask(mesh, mask)?;
    let center = validate_center_radius(p.center, p.radius, p.bstrength, p.hardness)?;
    if p.area_normal.iter().chain(&p.grab_delta).any(|x| !x.is_finite())
        || !p.pressure.is_finite()
        || !(0.0..=1.0).contains(&p.pressure)
    {
        return Err("invalid topology rake parameters".into());
    }
    let area_n = Vec3::from_array(p.area_normal)
        .try_normalize()
        .ok_or("zero area normal")?;
    let mut dir = Vec3::from_array(p.grab_delta);
    dir = dir - area_n * area_n.dot(dir);
    let Some(dir) = dir.try_normalize() else {
        return Ok(mesh.clone());
    };
    let strength = p.bstrength.clamp(0.0, 1.0);
    let iterations = 3.0;
    let count = (iterations * strength + 1.0) as usize;
    let step_factor = (iterations * strength / count as f64) * p.pressure;

    let neighbors = build_neighbors(mesh, hidden_faces)?;
    let (boundary_verts, _) = build_boundary_info(mesh, hidden_faces)?;
    let mut out = mesh.clone();

    for _ in 0..count {
        let vnorms = vertex_normals(&out);
        let factors = compute_factors(&out, mask, &[], center, p.radius, p.hardness, p.falloff, step_factor)?;
        let snapshot = out.vertices.clone();
        for i in 0..out.vertices.len() {
            if factors[i] == 0.0 || boundary_verts[i] || neighbors[i].is_empty() {
                continue;
            }
            let pos = Vec3::from_array(snapshot[i]);
            let vn = vnorms[i];
            let mut avg_co = Vec3::ZERO;
            let mut tot_co = 0.0;
            for &j in &neighbors[i] {
                let nb = Vec3::from_array(snapshot[j]);
                let mut vec = nb - pos;
                vec = vec - vn * vec.dot(vn);
                let Some(vec_u) = vec.try_normalize() else {
                    continue;
                };
                // `sculpt_smooth.cc:372-376`
                let mut fac = vec_u.dot(dir);
                fac = fac * fac - 0.5;
                fac *= fac;
                avg_co = avg_co + nb * fac;
                tot_co += fac;
            }
            if tot_co > 0.0 {
                let mut avg = avg_co / tot_co;
                // Preserve volume (`sculpt_smooth.cc:384-388`).
                let disp = avg - pos;
                avg = pos + (disp - vn * disp.dot(vn));
                out.vertices[i] = (pos + (avg - pos) * factors[i]).to_array();
            }
        }
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

/// Parameters for `brushes/relax.cc` (`do_topology_relax_brush` / `do_relax_face_sets_brush`).
#[derive(Debug, Clone, Copy)]
pub struct TopologyRelaxDab {
    pub center: [f64; 3],
    pub radius: f64,
    pub bstrength: f64,
    pub hardness: f64,
    pub falloff: BrushFalloff,
    pub filter_boundary_face_sets: bool,
    pub first_step: bool,
    pub iterations: usize,
}

pub fn apply_topology_relax_dab(
    original: &Mesh,
    current: &Mesh,
    mask: &[f32],
    hidden_faces: &[bool],
    face_sets: &[i32],
    p: TopologyRelaxDab,
) -> Result<Mesh, String> {
    validate_mesh_and_mask(original, mask)?;
    if current.vertices.len() != original.vertices.len() || p.iterations > 16 {
        return Err("invalid topology relax context".into());
    }
    let center = validate_center_radius(p.center, p.radius, p.bstrength, p.hardness)?;
    if p.first_step {
        return Ok(current.clone());
    }
    let neighbors = build_neighbors(current, hidden_faces)?;
    let (boundary_verts, boundary_edges) = build_boundary_info(current, hidden_faces)?;
    let unique_fs = build_vert_to_face_sets(current, face_sets)?;
    let factors = compute_factors(
        original,
        mask,
        &[],
        center,
        p.radius,
        p.hardness,
        p.falloff,
        p.bstrength,
    )?;

    let mut out = current.clone();
    let iters = if p.iterations == 0 { 4 } else { p.iterations };
    for _ in 0..iters {
        let vnorms = vertex_normals(&out);
        let snapshot = out.vertices.clone();
        for i in 0..out.vertices.len() {
            if factors[i] == 0.0 || neighbors[i].len() <= 2 {
                continue;
            }
            let is_boundary = boundary_verts[i];
            let filtered: Vec<usize> = neighbors[i]
                .iter()
                .copied()
                .filter(|&nb| !is_boundary || boundary_edges.contains(&ordered_edge(i, nb)))
                .filter(|&nb| !p.filter_boundary_face_sets || !unique_fs[nb])
                .collect();
            if filtered.is_empty() {
                continue;
            }
            let cur = Vec3::from_array(snapshot[i]);
            let smoothed = filtered
                .iter()
                .fold(Vec3::ZERO, |a, &j| a + Vec3::from_array(snapshot[j]))
                / (filtered.len() as f64);
            let normal = if is_boundary && filtered.len() == 2 {
                let mut sum = Vec3::ZERO;
                for &nb in &filtered {
                    if let Some(u) = (Vec3::from_array(snapshot[nb]) - cur).try_normalize() {
                        sum = sum + u;
                    }
                }
                let Some(n) = sum.try_normalize() else {
                    continue;
                };
                n
            } else {
                vnorms[i]
            };
            // `translation_to_plane` (`sculpt_smooth.cc:458-469`).
            let d = smoothed - cur;
            let trans = d - normal * d.dot(normal);
            out.vertices[i] = (cur + trans * factors[i]).to_array();
        }
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

/// Parameters for `brushes/smooth_mask.cc` (`iteration_strengths` + `mix_new_masks`).
#[derive(Debug, Clone, Copy)]
pub struct SmoothMaskDab {
    pub center: [f64; 3],
    pub radius: f64,
    pub bstrength: f64,
    pub hardness: f64,
    pub falloff: BrushFalloff,
}

pub fn apply_smooth_mask_dab(
    mesh: &Mesh,
    mask: &[f32],
    hidden_faces: &[bool],
    p: SmoothMaskDab,
) -> Result<Vec<f32>, String> {
    validate_mesh_and_mask(mesh, mask)?;
    if p.bstrength < 0.0 {
        return Err("smooth_mask strength must be non-negative".into());
    }
    let center = validate_center_radius(p.center, p.radius, p.bstrength, p.hardness)?;
    let neighbors = build_neighbors(mesh, hidden_faces)?;
    let clamped = p.bstrength.min(1.0);
    let max_iters = 4.0;
    let count = (clamped * max_iters) as usize;
    let last = max_iters * (clamped - (count as f64) / max_iters);
    let mut strengths = vec![1.0; count];
    if last > 1e-12 {
        strengths.push(last);
    }

    let mut out = mask.to_vec();
    for s in strengths {
        let factors = compute_factors(mesh, &vec![0.0f32; mesh.vertices.len()], &[], center, p.radius, p.hardness, p.falloff, s)?;
        let prev = out.clone();
        for i in 0..out.len() {
            if factors[i] == 0.0 || neighbors[i].is_empty() {
                continue;
            }
            let avg = neighbors[i].iter().map(|&j| prev[j] as f64).sum::<f64>()
                / (neighbors[i].len() as f64);
            let f = factors[i].clamp(0.0, 1.0);
            out[i] = ((prev[i] as f64) * (1.0 - f) + avg * f).clamp(0.0, 1.0) as f32;
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmearDeformType {
    Drag,
    Pinch,
    Expand,
}

/// Parameters for `brushes/multires_displacement_smear.cc` (`calc_node`, lines 33-116).
#[derive(Debug, Clone, Copy)]
pub struct DisplacementSmearDab {
    pub center: [f64; 3],
    pub last_center: [f64; 3],
    pub radius: f64,
    pub bstrength: f64,
    pub hardness: f64,
    pub falloff: BrushFalloff,
    pub deform_type: SmearDeformType,
}

pub fn apply_displacement_smear_dab(
    mesh: &Mesh,
    limit_surface_co: &[[f64; 3]],
    mask: &[f32],
    hidden_faces: &[bool],
    p: DisplacementSmearDab,
) -> Result<Mesh, String> {
    validate_mesh_and_mask(mesh, mask)?;
    if limit_surface_co.len() != mesh.vertices.len()
        || limit_surface_co.iter().flatten().any(|x| !x.is_finite())
        || p.last_center.iter().any(|x| !x.is_finite())
    {
        return Err("invalid displacement smear limit surface".into());
    }
    let center = validate_center_radius(p.center, p.radius, p.bstrength, p.hardness)?;
    let last_center = Vec3::from_array(p.last_center);
    let neighbors = build_neighbors(mesh, hidden_faces)?;
    let factors = compute_factors(mesh, mask, &[], center, p.radius, p.hardness, p.falloff, p.bstrength)?;
    let prev_disp: Vec<Vec3> = mesh
        .vertices
        .iter()
        .zip(limit_surface_co)
        .map(|(co, lim)| Vec3::from_array(*co) - Vec3::from_array(*lim))
        .collect();

    let mut out = mesh.clone();
    for i in 0..mesh.vertices.len() {
        let f = factors[i].clamp(0.0, 1.0);
        if f == 0.0 {
            continue;
        }
        let cur = Vec3::from_array(mesh.vertices[i]);
        let cur_disp = match p.deform_type {
            SmearDeformType::Drag => center - last_center,
            SmearDeformType::Pinch => center - cur,
            SmearDeformType::Expand => cur - center,
        };
        let Some(cur_dir) = cur_disp.try_normalize() else {
            continue;
        };
        let mut interp = prev_disp[i];
        let mut w_acc = 1.0;
        let lim_i = Vec3::from_array(limit_surface_co[i]);
        for &j in &neighbors[i] {
            let Some(v_dir) = (Vec3::from_array(limit_surface_co[j]) - lim_i).try_normalize() else {
                continue;
            };
            let dot = cur_dir.dot(v_dir);
            if dot >= 0.0 {
                continue;
            }
            let w = (-dot).clamp(0.0, 1.0);
            interp = interp + prev_disp[j] * w;
            w_acc += w;
        }
        let new_co = lim_i + interp / w_acc;
        out.vertices[i] = (cur * (1.0 - f) + new_co * f).to_array();
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::Face;

    fn grid_mesh(n: usize) -> Mesh {
        let mut vertices = Vec::new();
        let mut faces = Vec::new();
        for y in 0..=n {
            for x in 0..=n {
                vertices.push([(x as f64 / n as f64) * 2.0 - 1.0, (y as f64 / n as f64) * 2.0 - 1.0, 0.0]);
            }
        }
        let w = n + 1;
        for y in 0..n {
            for x in 0..n {
                let a = (y * w + x) as u32;
                let b = (y * w + x + 1) as u32;
                let c = ((y + 1) * w + x + 1) as u32;
                let d = ((y + 1) * w + x) as u32;
                faces.push(Face { vertices: vec![a, b, c, d], material_index: 0, smooth: true });
            }
        }
        let mut m = Mesh::new("Grid", vertices, faces);
        m.recompute_normals();
        m
    }

    #[test]
    fn thumb_projects_grab_tangent_to_normal() {
        let m = grid_mesh(4);
        let mask = vec![0.0; m.vertices.len()];
        let out = apply_thumb_dab(
            &m,
            &m,
            &mask,
            ThumbDab {
                center: [0.0, 0.0, 0.0],
                area_normal: [0.0, 0.0, 1.0],
                grab_delta: [0.2, 0.0, 0.5],
                radius: 0.75,
                bstrength: 1.0,
                hardness: 0.0,
                falloff: BrushFalloff::Smooth,
            },
        )
        .unwrap();
        let c = out.vertices[2 * 5 + 2];
        assert!((c[0] - 0.2).abs() < 1e-12);
        assert!(c[1].abs() < 1e-12);
        assert!(c[2].abs() < 1e-12);
    }

    #[test]
    fn surface_smooth_reduces_spike_while_preserving_neighbors() {
        let mut m = grid_mesh(4);
        let center_id = 2 * 5 + 2;
        m.vertices[center_id][2] = 0.5;
        let orig = m.clone();
        let mask = vec![0.0; m.vertices.len()];
        let out = apply_surface_smooth_dab(
            &orig,
            &m,
            &mask,
            &[],
            SurfaceSmoothDab {
                center: [0.0, 0.0, 0.5],
                radius: 1.5,
                bstrength: 0.8,
                hardness: 0.0,
                falloff: BrushFalloff::Smooth,
                shape_preservation: 0.5,
                current_vertex: 0.5,
                iterations: 3,
            },
        )
        .unwrap();
        assert!(out.vertices[center_id][2] < 0.4 && out.vertices[center_id][2] > 0.0);
    }

    #[test]
    fn enhance_details_sharpens_on_negative_strength() {
        let mut m = grid_mesh(4);
        let c = 2 * 5 + 2;
        m.vertices[c][2] = 0.2;
        let dirs = calc_enhance_detail_directions(&m, &[]).unwrap();
        let mask = vec![0.0; m.vertices.len()];
        let sharpened = apply_enhance_details_dab(
            &m,
            &mask,
            &dirs,
            EnhanceDetailsDab {
                center: [0.0, 0.0, 0.2],
                radius: 1.0,
                bstrength: -0.5,
                hardness: 0.0,
                falloff: BrushFalloff::Smooth,
            },
        )
        .unwrap();
        assert!(sharpened.vertices[c][2] > 0.2);
    }

    #[test]
    fn topology_rake_moves_interior_in_plane_and_keeps_border() {
        let mut m = grid_mesh(4);
        let c = 2 * 5 + 2;
        m.vertices[c][0] += 0.1;
        let mask = vec![0.0; m.vertices.len()];
        let out = apply_topology_rake_dab(
            &m,
            &mask,
            &[],
            TopologyRakeDab {
                center: [0.0, 0.0, 0.0],
                area_normal: [0.0, 0.0, 1.0],
                grab_delta: [1.0, 0.0, 0.0],
                radius: 1.2,
                bstrength: 0.8,
                pressure: 1.0,
                hardness: 0.0,
                falloff: BrushFalloff::Smooth,
            },
        )
        .unwrap();
        assert_eq!(out.vertices[0], m.vertices[0]);
        assert!(out.vertices[c][0] < m.vertices[c][0]);
        assert!(out.vertices[c][2].abs() < 1e-12);
    }

    #[test]
    fn topology_relax_slides_off_center_vertex_tangent_to_plane() {
        let mut m = grid_mesh(4);
        let c = 2 * 5 + 2;
        m.vertices[c][0] = 0.2;
        let orig = m.clone();
        let mask = vec![0.0; m.vertices.len()];
        let out = apply_topology_relax_dab(
            &orig,
            &m,
            &mask,
            &[],
            &[],
            TopologyRelaxDab {
                center: [0.0, 0.0, 0.0],
                radius: 1.5,
                bstrength: 0.5,
                hardness: 0.0,
                falloff: BrushFalloff::Linear,
                filter_boundary_face_sets: false,
                first_step: false,
                iterations: 4,
            },
        )
        .unwrap();
        assert!(out.vertices[c][0] < 0.2 && out.vertices[c][0] >= 0.0);
        assert!(out.vertices[c][2].abs() < 1e-12);
    }

    #[test]
    fn smooth_mask_blends_isolated_peak() {
        let m = grid_mesh(4);
        let mut mask = vec![0.0f32; m.vertices.len()];
        let c = 2 * 5 + 2;
        mask[c] = 1.0;
        let out = apply_smooth_mask_dab(
            &m,
            &mask,
            &[],
            SmoothMaskDab {
                center: [0.0, 0.0, 0.0],
                radius: 1.5,
                bstrength: 0.5,
                hardness: 0.0,
                falloff: BrushFalloff::Smooth,
            },
        )
        .unwrap();
        assert!(out[c] < 1.0 && out[c] > 0.0);
        assert!(out[2 * 5 + 1] > 0.0);
    }

    #[test]
    fn displacement_smear_advects_upstream_bump() {
        let limit = grid_mesh(4);
        let mut m = limit.clone();
        // Bump behind the stroke direction (+X), at x=-0.5, y=0.
        m.vertices[2 * 5 + 1][2] = 0.4;
        let mask = vec![0.0; m.vertices.len()];
        let out = apply_displacement_smear_dab(
            &m,
            &limit.vertices,
            &mask,
            &[],
            DisplacementSmearDab {
                center: [0.0, 0.0, 0.0],
                last_center: [-0.5, 0.0, 0.0],
                radius: 1.0,
                bstrength: 1.0,
                hardness: 0.0,
                falloff: BrushFalloff::Smooth,
                deform_type: SmearDeformType::Drag,
            },
        )
        .unwrap();
        // Center vertex picks up displacement from neighbor at x=-0.5.
        assert!(out.vertices[2 * 5 + 2][2] > 0.15);
    }
}

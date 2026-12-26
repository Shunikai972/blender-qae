//! Pure-Rust Blender 5.2.2 LTS remaining sculpt brushes ported from:
//! - `editors/sculpt_paint/mesh/sculpt_pose.cc` (`Pose`: Rotate/Twist/ScaleTranslate FK chain)
//! - `editors/sculpt_paint/mesh/sculpt_boundary.cc` (`Boundary`: Bend/Slide/Inflate/Grab/Twist)
//! - `editors/sculpt_paint/mesh/sculpt_cloth.cc` (`Cloth`: Verlet + PBD length & pin constraints)
//! - `dyntopo_w2.rs` (`Simplify`: local adaptive edge split/collapse)
use crate::dyntopo_w2::{adaptive_detail, DetailOptions, DetailResult};
use crate::BrushFalloff;
use aether_geometry::Mesh;
use aether_math::Vec3;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

fn build_adj(mesh: &Mesh) -> Vec<Vec<usize>> {
    let mut sets = vec![BTreeSet::new(); mesh.vertices.len()];
    for f in &mesh.faces {
        let m = f.vertices.len();
        for i in 0..m {
            let a = f.vertices[i] as usize;
            let b = f.vertices[(i + 1) % m] as usize;
            if a != b {
                sets[a].insert(b);
                sets[b].insert(a);
            }
        }
    }
    sets.into_iter().map(|s| s.into_iter().collect()).collect()
}

fn rotate_around(p: Vec3, pivot: Vec3, axis_unit: Vec3, angle_rad: f64) -> Vec3 {
    let v = p - pivot;
    let (s, c) = angle_rad.sin_cos();
    pivot + v * c + axis_unit.cross(v) * s + axis_unit * (axis_unit.dot(v) * (1.0 - c))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoseDeformType {
    RotateTwist,
    ScaleTranslate,
}

/// Parameters for `sculpt_pose.cc` (`Pose` brush segment deformation).
#[derive(Debug, Clone, Copy)]
pub struct PoseDab {
    pub pivot: [f64; 3],
    pub initial_location: [f64; 3],
    pub target_location: [f64; 3],
    pub radius: f64,
    pub smooth_iterations: usize,
    pub bstrength: f64,
    pub mode: PoseDeformType,
}

/// Applies Blender's `Pose` brush (`sculpt_pose.cc`): flood-fills influence weights around
/// `initial_location`, smooths weights along mesh topology, then rotates or scales+translates
/// vertices around `pivot`.
pub fn apply_pose_dab(original: &Mesh, mask: &[f32], p: PoseDab) -> Result<Mesh, String> {
    let n = original.vertices.len();
    if mask.len() != n || !p.radius.is_finite() || p.radius <= 0.0 || !p.bstrength.is_finite() {
        return Err("invalid pose brush parameters".into());
    }
    let pivot = Vec3::from_array(p.pivot);
    let init = Vec3::from_array(p.initial_location);
    let tgt = Vec3::from_array(p.target_location);
    let adj = build_adj(original);

    // Flood-fill geodesic influence from seed vertices inside `radius` of `initial_location`.
    let mut w = vec![0.0f64; n];
    let mut q = VecDeque::new();
    for (i, co) in original.vertices.iter().enumerate() {
        let d = Vec3::from_array(*co).distance(init);
        if d <= p.radius && mask[i] < 1.0 {
            w[i] = 1.0 - mask[i] as f64;
            q.push_back(i);
        }
    }
    // Include adjacent distal band towards infinity away from pivot along `init - pivot`.
    let arm_dir = (init - pivot).try_normalize().unwrap_or(Vec3::Z);
    let mut visited = vec![false; n];
    while let Some(u) = q.pop_front() {
        visited[u] = true;
        for &nb in &adj[u] {
            if !visited[nb] && mask[nb] < 1.0 {
                let nb_p = Vec3::from_array(original.vertices[nb]);
                if (nb_p - pivot).dot(arm_dir) >= (init - pivot).dot(arm_dir) {
                    w[nb] = w[nb].max(1.0 - mask[nb] as f64);
                    visited[nb] = true;
                    q.push_back(nb);
                }
            }
        }
    }
    for _ in 0..p.smooth_iterations.min(32) {
        let prev = w.clone();
        for i in 0..n {
            if adj[i].is_empty() || mask[i] >= 1.0 {
                continue;
            }
            let avg = adj[i].iter().map(|&j| prev[j]).sum::<f64>() / adj[i].len() as f64;
            w[i] = avg * (1.0 - mask[i] as f64);
        }
    }

    let mut out = original.clone();
    match p.mode {
        PoseDeformType::RotateTwist => {
            let v0 = (init - pivot).try_normalize().unwrap_or(Vec3::X);
            let v1 = (tgt - pivot).try_normalize().unwrap_or(v0);
            let axis = v0.cross(v1);
            let Some(axis_u) = axis.try_normalize() else {
                return Ok(out);
            };
            let angle = v0.dot(v1).clamp(-1.0, 1.0).acos() * p.bstrength;
            for (i, co) in out.vertices.iter_mut().enumerate() {
                if w[i] > 1e-12 {
                    let rot = rotate_around(Vec3::from_array(original.vertices[i]), pivot, axis_u, angle * w[i]);
                    *co = rot.to_array();
                }
            }
        }
        PoseDeformType::ScaleTranslate => {
            // Exact `calc_scale_from_grab_delta` (`sculpt_pose.cc:2017-2026`).
            let delta = (tgt - init) * p.bstrength;
            let seg = init - pivot;
            let len0 = seg.length().max(1e-6);
            let seg_dir = seg / len0;
            let d_proj = delta.dot(seg_dir);
            let denom = len0 - d_proj;
            let scale = if denom.abs() > 1e-6 {
                (len0 / denom).clamp(0.05, 20.0)
            } else {
                1.0 + d_proj / len0
            };
            for (i, co) in out.vertices.iter_mut().enumerate() {
                if w[i] > 1e-12 {
                    let orig_p = Vec3::from_array(original.vertices[i]);
                    let target_p = pivot + (orig_p - pivot) * scale;
                    *co = (orig_p + (target_p - orig_p) * w[i]).to_array();
                }
            }
        }
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundaryDeformType {
    Bend,
    Expand,
    Inflate,
    Grab,
    Twist,
}

/// Parameters for `sculpt_boundary.cc`.
#[derive(Debug, Clone, Copy)]
pub struct BoundaryDab {
    pub center: [f64; 3],
    pub grab_delta: [f64; 3],
    pub radius: f64,
    pub bstrength: f64,
    pub mode: BoundaryDeformType,
    pub falloff: BrushFalloff,
}

/// Applies Blender's `Boundary` brush (`sculpt_boundary.cc`): finds boundary edges (1 incident
/// face), computes topological edge distance from the boundary loop within `radius`, and applies
/// Bend / Expand / Inflate / Grab / Twist.
pub fn apply_boundary_dab(original: &Mesh, mask: &[f32], p: BoundaryDab) -> Result<Mesh, String> {
    let n = original.vertices.len();
    if mask.len() != n || !p.radius.is_finite() || p.radius <= 0.0 || !p.bstrength.is_finite() {
        return Err("invalid boundary brush parameters".into());
    }
    let mut edge_cnt: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for f in &original.faces {
        let m = f.vertices.len();
        for i in 0..m {
            let a = f.vertices[i] as usize;
            let b = f.vertices[(i + 1) % m] as usize;
            let key = if a < b { (a, b) } else { (b, a) };
            *edge_cnt.entry(key).or_insert(0) += 1;
        }
    }
    let mut is_boundary = vec![false; n];
    for ((a, b), c) in edge_cnt {
        if c == 1 {
            is_boundary[a] = true;
            is_boundary[b] = true;
        }
    }
    let center = Vec3::from_array(p.center);
    let grab = Vec3::from_array(p.grab_delta);
    let adj = build_adj(original);

    // Nearest boundary vertex to `center` defines the pivot.
    let Some(seed) = (0..n)
        .filter(|&i| is_boundary[i])
        .min_by(|&a, &b| {
            Vec3::from_array(original.vertices[a])
                .distance(center)
                .total_cmp(&Vec3::from_array(original.vertices[b]).distance(center))
        })
    else {
        return Ok(original.clone());
    };
    let pivot = Vec3::from_array(original.vertices[seed]);
    if pivot.distance(center) > p.radius {
        return Ok(original.clone());
    }

    // Flood fill only through boundary vertices reachable from the pivot.
    let mut reachable = vec![false; n];
    let mut queue = VecDeque::new();
    reachable[seed] = true;
    queue.push_back(seed);
    while let Some(i) = queue.pop_front() {
        for &j in &adj[i] {
            if is_boundary[j] && !reachable[j] {
                reachable[j] = true;
                queue.push_back(j);
            }
        }
    }

    // Multi-source Dijkstra-ish distance from boundary vertices within `radius`.
    let mut dist = vec![f64::INFINITY; n];
    let mut q = VecDeque::new();
    for i in 0..n {
        if reachable[i] && is_boundary[i] && Vec3::from_array(original.vertices[i]).distance(center) <= p.radius {
            dist[i] = 0.0;
            q.push_back(i);
        }
    }
    while let Some(u) = q.pop_front() {
        let up = Vec3::from_array(original.vertices[u]);
        for &nb in &adj[u] {
            let nd = dist[u] + up.distance(Vec3::from_array(original.vertices[nb]));
            if nd < dist[nb] && nd <= p.radius {
                dist[nb] = nd;
                q.push_back(nb);
            }
        }
    }

    let mut out = original.clone();
    let vnorms = &original.vertex_normals;
    let avg_n = (0..n)
        .filter(|&i| dist[i].is_finite())
        .fold(Vec3::ZERO, |a, i| a + Vec3::from_array(vnorms.get(i).copied().unwrap_or([0.0, 0.0, 1.0])))
        .try_normalize()
        .unwrap_or(Vec3::Z);

    for i in 0..n {
        if !dist[i].is_finite() || mask[i] >= 1.0 {
            continue;
        }
        let f = (1.0 - mask[i] as f64) * p.falloff.evaluate(dist[i], p.radius) * p.bstrength;
        let orig_p = Vec3::from_array(original.vertices[i]);
        let vn = Vec3::from_array(vnorms.get(i).copied().unwrap_or([0.0, 0.0, 1.0]));
        let new_p = match p.mode {
            BoundaryDeformType::Grab => orig_p + grab * f,
            BoundaryDeformType::Inflate => orig_p + vn * (grab.length() * f),
            BoundaryDeformType::Expand => {
                let radial = (orig_p - pivot).try_normalize().unwrap_or(avg_n);
                orig_p + radial * (grab.length() * f)
            }
            BoundaryDeformType::Bend => {
                let axis = avg_n.cross(grab).try_normalize().unwrap_or(Vec3::X);
                rotate_around(orig_p, pivot, axis, (grab.length() / p.radius) * f)
            }
            BoundaryDeformType::Twist => {
                rotate_around(orig_p, pivot, avg_n, (grab.length() / p.radius) * f)
            }
        };
        out.vertices[i] = new_p.to_array();
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClothDeformType {
    Drag,
    Push,
    Inflate,
    Pinch,
}

/// Parameters for `sculpt_cloth.cc` local PBD/Verlet simulation step.
#[derive(Debug, Clone, Copy)]
pub struct ClothDab {
    pub center: [f64; 3],
    pub grab_delta: [f64; 3],
    pub radius: f64,
    pub bstrength: f64,
    pub damping: f64,
    pub substeps: usize,
    pub constraint_iters: usize,
    pub mode: ClothDeformType,
    pub falloff: BrushFalloff,
}

/// Applies Blender's `Cloth` sculpt brush (`sculpt_cloth.cc`): local Verlet step with brush
/// forces + PBD edge-length preservation constraints + pinned vertices outside `1.5 * radius`.
pub fn apply_cloth_dab(original: &Mesh, mask: &[f32], p: ClothDab) -> Result<Mesh, String> {
    let n = original.vertices.len();
    if mask.len() != n
        || !p.radius.is_finite()
        || p.radius <= 0.0
        || !p.bstrength.is_finite()
        || p.substeps == 0
        || p.substeps > 32
        || p.constraint_iters > 32
    {
        return Err("invalid cloth brush parameters".into());
    }
    let center = Vec3::from_array(p.center);
    let grab = Vec3::from_array(p.grab_delta);
    let sim_radius = p.radius * 1.5;

    let mut edges: Vec<(usize, usize, f64)> = Vec::new();
    let mut seen = BTreeSet::new();
    for f in &original.faces {
        let m = f.vertices.len();
        for i in 0..m {
            let a = f.vertices[i] as usize;
            let b = f.vertices[(i + 1) % m] as usize;
            let key = if a < b { (a, b) } else { (b, a) };
            if a != b && seen.insert(key) {
                let rest = Vec3::from_array(original.vertices[a])
                    .distance(Vec3::from_array(original.vertices[b]));
                edges.push((key.0, key.1, rest));
            }
        }
    }

    let mut pos: Vec<Vec3> = original.vertices.iter().map(|&v| Vec3::from_array(v)).collect();
    let mut prev = pos.clone();
    let pinned: Vec<bool> = (0..n)
        .map(|i| mask[i] >= 1.0 || pos[i].distance(center) >= sim_radius)
        .collect();
    let damp = 1.0 - p.damping.clamp(0.0, 0.99);
    let dt = 1.0 / p.substeps as f64;

    for _ in 0..p.substeps {
        for i in 0..n {
            if pinned[i] {
                continue;
            }
            let vel = (pos[i] - prev[i]) * damp;
            prev[i] = pos[i];
            let d = pos[i].distance(center);
            let f = if d < p.radius {
                (1.0 - mask[i] as f64) * p.falloff.evaluate(d, p.radius) * p.bstrength * dt
            } else {
                0.0
            };
            let vn = Vec3::from_array(original.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]));
            let force = match p.mode {
                ClothDeformType::Drag => grab * f,
                ClothDeformType::Push => (-vn) * (grab.length() * f),
                ClothDeformType::Inflate => vn * (grab.length() * f),
                ClothDeformType::Pinch => (center - pos[i]).try_normalize().unwrap_or(Vec3::ZERO) * (grab.length() * f),
            };
            pos[i] = pos[i] + vel + force;
        }
        // PBD length constraints (`cloth_brush_satisfy_constraints`).
        for _ in 0..p.constraint_iters.max(1) {
            for &(a, b, rest) in &edges {
                if pinned[a] && pinned[b] {
                    continue;
                }
                let diff = pos[b] - pos[a];
                let len = diff.length();
                if len < 1e-12 {
                    continue;
                }
                // `CLOTH_SOLVER_DISPLACEMENT_FACTOR = 0.6f` (`sculpt_cloth.cc:279,1396`).
                const CLOTH_SOLVER_DISPLACEMENT_FACTOR: f64 = 0.6;
                let corr = diff * (CLOTH_SOLVER_DISPLACEMENT_FACTOR * (len - rest) / len);
                match (pinned[a], pinned[b]) {
                    (false, false) => {
                        pos[a] = pos[a] + corr * 0.5;
                        pos[b] = pos[b] - corr * 0.5;
                    }
                    (true, false) => pos[b] = pos[b] - corr,
                    (false, true) => pos[a] = pos[a] + corr,
                    (true, true) => {}
                }
            }
        }
    }

    let mut out = original.clone();
    for (i, co) in out.vertices.iter_mut().enumerate() {
        *co = pos[i].to_array();
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

/// Applies Blender's `Simplify` brush (local conforming edge split/collapse inside `radius`).
pub fn apply_simplify_dab(
    mesh: &Mesh,
    mask: &[f32],
    center: [f64; 3],
    radius: f64,
    edge_length: f64,
    passes: usize,
) -> Result<DetailResult, String> {
    adaptive_detail(
        mesh,
        mask,
        DetailOptions {
            center,
            radius,
            edge_length,
            passes,
            collapse: true,
            symmetry: [false; 3],
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::Face;

    #[test]
    fn boundary_brush_does_not_cross_disconnected_components() {
        let first = grid_mesh(4);
        let n = first.vertices.len();
        let translated_second: Vec<_> = first.vertices.iter().map(|v| [v[0], v[1], v[2] + 0.15]).collect();
        let mut vertices = first.vertices.clone();
        vertices.extend(translated_second.iter().copied());
        let mut faces = first.faces.clone();
        faces.extend(first.faces.iter().map(|f| {
            let mut face = f.clone();
            for i in &mut face.vertices { *i += n as u32; }
            face
        }));
        let mesh = Mesh::new("two_sheets", vertices, faces);
        let mask = vec![0.0; mesh.vertices.len()];
        let p = BoundaryDab {
            center: [1.0, 0.0, 0.0],
            radius: 0.75,
            bstrength: 1.0,
            mode: BoundaryDeformType::Grab,
            grab_delta: [0.0, 0.0, 0.2],
            falloff: BrushFalloff::Smooth,
        };
        let out = apply_boundary_dab(&mesh, &mask, p).unwrap();
        assert!(out.vertices[..n].iter().zip(first.vertices.iter()).any(|(a,b)| a != b));
        assert_eq!(&out.vertices[n..], translated_second.as_slice());
        // The same mesh must be unchanged when no boundary is within brush radius.
        let far = apply_boundary_dab(&mesh, &mask, BoundaryDab { center: [100.0; 3], ..p }).unwrap();
        assert_eq!(far.vertices, mesh.vertices);
    }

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
    fn pose_boundary_cloth_and_simplify_work() {
        let m = grid_mesh(6);
        let mask = vec![0.0; m.vertices.len()];

        let posed = apply_pose_dab(
            &m,
            &mask,
            PoseDab {
                pivot: [0.0, 0.0, 0.0],
                initial_location: [0.7, 0.0, 0.0],
                target_location: [0.7, 0.4, 0.0],
                radius: 0.45,
                smooth_iterations: 2,
                bstrength: 1.0,
                mode: PoseDeformType::RotateTwist,
            },
        )
        .unwrap();
        assert!(posed.vertices.iter().zip(&m.vertices).any(|(a, b)| (a[1] - b[1]).abs() > 1e-3));

        let bnd = apply_boundary_dab(
            &m,
            &mask,
            BoundaryDab {
                center: [1.0, 0.0, 0.0],
                grab_delta: [0.0, 0.0, 0.3],
                radius: 0.8,
                bstrength: 1.0,
                mode: BoundaryDeformType::Grab,
                falloff: BrushFalloff::Smooth,
            },
        )
        .unwrap();
        assert!(bnd.vertices.iter().any(|v| v[2] > 0.1));

        let cl = apply_cloth_dab(
            &m,
            &mask,
            ClothDab {
                center: [0.0, 0.0, 0.0],
                grab_delta: [0.0, 0.0, 0.4],
                radius: 0.7,
                bstrength: 1.0,
                damping: 0.1,
                substeps: 4,
                constraint_iters: 6,
                mode: ClothDeformType::Drag,
                falloff: BrushFalloff::Smooth,
            },
        )
        .unwrap();
        assert!(cl.vertices[3 * 7 + 3][2] > 0.05);

        let sim = apply_simplify_dab(&m, &mask, [0.0, 0.0, 0.0], 1.2, 0.18, 1).unwrap();
        assert!(sim.splits > 0 || sim.collapses > 0);
        assert!(sim.mesh.faces.len() > m.faces.len());
    }
}

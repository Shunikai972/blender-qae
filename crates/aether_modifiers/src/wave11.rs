//! Wave 11 pure-Rust modifiers ported from `upstream/blender/source/blender/`:
//! - `apply_weight_vg_proximity` (`modifiers/intern/MOD_weightvgproximity.cc`)
//! - `apply_curve_deform` (`blenkernel/intern/curve_deform.cc`)
//! - `apply_explode` (`modifiers/intern/MOD_explode.cc`)
//! - `apply_ocean_gerstner` (`modifiers/intern/MOD_ocean.cc`)
//! - `apply_solidify_complex_shell` (`modifiers/intern/MOD_solidify_nonmanifold.cc`)
//! - `apply_surface_deform_bind` / `apply_surface_deform` (`modifiers/intern/MOD_surfacedeform.cc`)
//! - `apply_laplacian_deform` (`modifiers/intern/MOD_laplaciandeform.cc`)
//! - `apply_data_transfer_nearest` (`modifiers/intern/MOD_datatransfer.cc`)
//! - `apply_volume_to_mesh` / `apply_mesh_to_volume_sdf` (`MOD_volume_to_mesh.cc` / `MOD_mesh_to_volume.cc`)

use aether_geometry::{Bvh, Face, Mesh};
use aether_math::{Quat, Vec3};
use aether_volumes::SparseSdfGrid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProximityMode {
    /// Exact Blender `MOD_WVG_PROXIMITY_OBJECT` (`get_ob2ob_distance(ob_origin, target_origin)`).
    Object,
    /// Exact Blender `MOD_WVG_PROXIMITY_GEOMETRY` with no geometry flags (`get_vert2ob_distance`).
    GeometryOrigin,
    GeometryVertex,
    GeometryFace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProximityFalloff {
    Linear,
    Sharp,
    Smooth,
    Root,
    Sphere,
    Step,
}

/// Exact distance-to-weight mapping ported from `do_map` in `MOD_weightvgproximity.cc`.
pub fn apply_weight_vg_proximity(
    mesh: &Mesh,
    mode: ProximityMode,
    target_origin: [f64; 3],
    target_mesh: Option<&Mesh>,
    min_dist: f64,
    max_dist: f64,
    falloff: ProximityFalloff,
    invert_mapping: bool,
) -> Vec<f64> {
    let tgt_o = Vec3::from_array(target_origin);
    let bvh = if matches!(mode, ProximityMode::GeometryFace) {
        target_mesh.map(Bvh::from_mesh)
    } else {
        None
    };

    let mut weights: Vec<f64> = mesh
        .vertices
        .iter()
        .map(|&v| {
            let p = Vec3::from_array(v);
            match mode {
                ProximityMode::Object => Vec3::ZERO.distance(tgt_o),
                ProximityMode::GeometryOrigin => p.distance(tgt_o),
                ProximityMode::GeometryVertex => target_mesh
                    .map(|tm| {
                        tm.vertices
                            .iter()
                            .map(|&tv| p.distance(Vec3::from_array(tv)))
                            .fold(f64::INFINITY, f64::min)
                    })
                    .unwrap_or_else(|| p.distance(tgt_o)),
                ProximityMode::GeometryFace => bvh
                    .as_ref()
                    .and_then(|b| b.nearest_point(p).map(|h| h.distance))
                    .unwrap_or_else(|| p.distance(tgt_o)),
            }
        })
        .collect();

    // Linear normalization matching `do_map` in `MOD_weightvgproximity.cc` lines 251-283
    let diff = max_dist - min_dist;
    if diff == 0.0 {
        for w in &mut weights {
            *w = if *w >= max_dist { 1.0 } else { 0.0 };
        }
    } else if diff > 0.0 {
        let inv = 1.0 / diff;
        for w in &mut weights {
            *w = if *w >= max_dist {
                1.0
            } else if *w <= min_dist {
                0.0
            } else {
                (*w - min_dist) * inv
            };
        }
    } else {
        let inv = 1.0 / diff;
        for w in &mut weights {
            *w = if *w <= max_dist {
                1.0
            } else if *w >= min_dist {
                0.0
            } else {
                (*w - min_dist) * inv
            };
        }
    }

    for w in &mut weights {
        let mut x = w.clamp(0.0, 1.0);
        x = match falloff {
            ProximityFalloff::Linear => x,
            ProximityFalloff::Sharp => x * x,
            ProximityFalloff::Smooth => 3.0 * x * x - 2.0 * x * x * x,
            ProximityFalloff::Root => x.sqrt(),
            ProximityFalloff::Sphere => (2.0 * x - x * x).max(0.0).sqrt(),
            ProximityFalloff::Step => if x >= 0.5 { 1.0 } else { 0.0 },
        };
        if invert_mapping {
            x = 1.0 - x;
        }
        *w = x;
    }
    weights
}

/// Curve deformation along a sampled polyline curve (`blenkernel/intern/curve_deform.cc`).
/// `axis`: `0=+X, 1=+Y, 2=+Z, 3=-X, 4=-Y, 5=-Z`.
pub fn apply_curve_deform(
    mesh: &Mesh,
    curve_points: &[[f64; 3]],
    axis: u8,
    stretch: bool,
    curve_radii: Option<&[f64]>,
) -> (Mesh, String) {
    if curve_points.len() < 2 || mesh.vertices.is_empty() {
        return (mesh.clone(), "CurveDeform no-op".into());
    }
    let mut accum = Vec::with_capacity(curve_points.len());
    accum.push(0.0_f64);
    for i in 1..curve_points.len() {
        let a = Vec3::from_array(curve_points[i - 1]);
        let b = Vec3::from_array(curve_points[i]);
        accum.push(accum[i - 1] + a.distance(b));
    }
    let total_len = *accum.last().unwrap_or(&0.0);
    if total_len < 1e-9 {
        return (mesh.clone(), "CurveDeform degenerate curve".into());
    }

    let b = mesh.bounds();
    let dmin = b.min.to_array();
    let dmax = b.max.to_array();
    let is_neg = axis >= 3;
    let idx = (axis % 3) as usize;
    let span = (dmax[idx] - dmin[idx]).max(1e-9);

    let sample_curve = |fac: f64| -> (Vec3, Vec3, f64) {
        let target_s = fac.clamp(0.0, 1.0) * total_len;
        let mut seg = 0usize;
        while seg + 2 < accum.len() && accum[seg + 1] < target_s {
            seg += 1;
        }
        let s0 = accum[seg];
        let s1 = accum[seg + 1];
        let t = ((target_s - s0) / (s1 - s0).max(1e-12)).clamp(0.0, 1.0);
        let p0 = Vec3::from_array(curve_points[seg]);
        let p1 = Vec3::from_array(curve_points[seg + 1]);
        let pos = p0 + (p1 - p0) * t;
        let tang = (p1 - p0).try_normalize().unwrap_or(Vec3::X);
        let rad = curve_radii
            .map(|rs| {
                let r0 = rs.get(seg).copied().unwrap_or(1.0);
                let r1 = rs.get(seg + 1).copied().unwrap_or(r0);
                r0 + (r1 - r0) * t
            })
            .unwrap_or(1.0);
        // Extrapolate linearly beyond curve ends matching Blender `BKE_where_on_path`
        if fac < 0.0 {
            (p0 + tang * (fac * total_len), tang, curve_radii.and_then(|r| r.first().copied()).unwrap_or(1.0))
        } else if fac > 1.0 {
            (p1 + tang * ((fac - 1.0) * total_len), tang, curve_radii.and_then(|r| r.last().copied()).unwrap_or(1.0))
        } else {
            (pos, tang, rad)
        }
    };

    let base_axis = match idx {
        0 => if is_neg { -Vec3::X } else { Vec3::X },
        1 => if is_neg { -Vec3::Y } else { Vec3::Y },
        _ => if is_neg { -Vec3::Z } else { Vec3::Z },
    };

    let mut out = mesh.clone();
    for v in &mut out.vertices {
        let co = *v;
        let fac = if is_neg {
            let denom = if stretch { span } else { total_len };
            -(co[idx] - dmax[idx]) / denom
        } else {
            let denom = if stretch { span } else { total_len };
            (co[idx] - dmin[idx]) / denom
        };
        let (loc, tang, rad) = sample_curve(fac);
        let rot = quat_between_vectors(base_axis, tang);
        let mut cent = co;
        cent[idx] = 0.0;
        let off = rot.rotate(Vec3::from_array(cent) * rad);
        *v = (loc + off).to_array();
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("CurveDeform axis={axis} stretch={stretch} len={total_len:.4}"))
}

fn quat_between_vectors(from: Vec3, to: Vec3) -> Quat {
    let a = from.normalize();
    let b = to.normalize();
    let d = a.dot(b).clamp(-1.0, 1.0);
    if d > 1.0 - 1e-12 {
        return Quat::IDENTITY;
    }
    if d < -1.0 + 1e-12 {
        let ortho = if a.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        let axis = a.cross(ortho).normalize();
        return Quat { w: 0.0, x: axis.x, y: axis.y, z: axis.z };
    }
    let axis = a.cross(b);
    let q = Quat { w: 1.0 + d, x: axis.x, y: axis.y, z: axis.z };
    let len = (q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z).sqrt().max(1e-12);
    Quat { w: q.w / len, x: q.x / len, y: q.y / len, z: q.z / len }
}

/// Face-detachment explode modifier modeled on `MOD_explode.cc`.
/// Separates faces into independent shards displaced along face normals & radial direction.
pub fn apply_explode(
    mesh: &Mesh,
    factor: f64,
    normal_speed: f64,
    radial_speed: f64,
    seed: u64,
    protect_weights: Option<&[f64]>,
) -> (Mesh, String) {
    let centroid = mesh.bounds().center();
    let mut out_v = Vec::new();
    let mut out_f = Vec::with_capacity(mesh.faces.len());
    let mut rng = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut next_rand = || -> f64 {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((rng >> 33) as f64) / ((1u64 << 31) as f64)
    };

    for (fi, f) in mesh.faces.iter().enumerate() {
        if f.vertices.len() < 3 { continue; }
        let mut fc = Vec3::ZERO;
        for &vi in &f.vertices {
            fc = fc + Vec3::from_array(mesh.vertices[vi as usize]);
        }
        fc = fc / (f.vertices.len() as f64);
        let n = Vec3::from_array(mesh.face_normals.get(fi).copied().unwrap_or([0.0, 0.0, 1.0]));
        let rad = (fc - centroid).try_normalize().unwrap_or(n);
        let jitter = 0.7 + 0.6 * next_rand();
        let disp = (n * normal_speed + rad * radial_speed) * (factor * jitter);
        let base = out_v.len() as u32;
        for &vi in &f.vertices {
            let p = Vec3::from_array(mesh.vertices[vi as usize]);
            let protect = protect_weights.and_then(|ws| ws.get(vi as usize).copied()).unwrap_or(0.0).clamp(0.0, 1.0);
            out_v.push((p + disp * (1.0 - protect)).to_array());
        }
        out_f.push(Face {
            vertices: (base..out_v.len() as u32).collect(),
            material_index: f.material_index,
            smooth: false,
        });
    }
    let nf = out_f.len();
    (Mesh::new(format!("{}_Explode", mesh.name), out_v, out_f), format!("Explode shards={nf} fac={factor:.3}"))
}

/// Ocean wave surface generator modeled on `MOD_ocean.cc` (`generate_ocean_geometry` + Gerstner waves).
/// Returns `(mesh, foam_per_vertex)`.
#[allow(clippy::too_many_arguments)]
pub fn apply_ocean_gerstner(
    resolution: usize,
    spatial_size: f64,
    time: f64,
    wave_scale: f64,
    chop_amount: f64,
    wind_dir_rad: f64,
    repeat_x: usize,
    repeat_y: usize,
) -> (Mesh, Vec<f32>, String) {
    let res = resolution.max(2);
    let rx = repeat_x.max(1);
    let ry = repeat_y.max(1);
    let nx = res * rx;
    let ny = res * ry;
    let sx = spatial_size.max(0.1) * rx as f64;
    let sy = spatial_size.max(0.1) * ry as f64;
    let ox = -sx * 0.5;
    let oy = -sy * 0.5;
    let dx = sx / nx as f64;
    let dy = sy / ny as f64;

    // 6 deterministic directional Gerstner wave octaves aligned around `wind_dir_rad`
    let wave_specs = [
        (0.0_f64, 0.35_f64, 1.0_f64),
        (0.28, 0.22, 1.7),
        (-0.33, 0.17, 2.3),
        (0.71, 0.12, 3.4),
        (-0.65, 0.09, 4.9),
        (1.12, 0.05, 7.1),
    ];

    let mut verts = Vec::with_capacity((nx + 1) * (ny + 1));
    let mut foam = Vec::with_capacity((nx + 1) * (ny + 1));
    let base_k = std::f64::consts::TAU / spatial_size.max(0.5);
    for iy in 0..=ny {
        for ix in 0..=nx {
            let x0 = ox + ix as f64 * dx;
            let y0 = oy + iy as f64 * dy;
            let mut px = x0;
            let mut py = y0;
            let mut pz = 0.0_f64;
            let mut jac = 1.0_f64;
            for &(ang_off, amp_rel, freq_mul) in &wave_specs {
                let ang = wind_dir_rad + ang_off;
                let dir_x = ang.cos();
                let dir_y = ang.sin();
                let k = base_k * freq_mul;
                let omega = (9.81 * k).sqrt();
                let amp = amp_rel * wave_scale / freq_mul;
                let phase = k * (dir_x * x0 + dir_y * y0) - omega * time;
                let s = phase.sin();
                let c = phase.cos();
                let q = chop_amount.clamp(0.0, 2.0) * amp;
                px -= dir_x * q * s;
                py -= dir_y * q * s;
                pz += amp * c;
                jac -= k * q * c;
            }
            verts.push([px, py, pz]);
            foam.push((1.0 - jac).clamp(0.0, 1.0) as f32);
        }
    }

    let mut faces = Vec::with_capacity(nx * ny);
    for iy in 0..ny {
        for ix in 0..nx {
            let vi = (iy * (nx + 1) + ix) as u32;
            faces.push(Face {
                vertices: vec![vi, vi + 1, vi + 1 + (nx + 1) as u32, vi + (nx + 1) as u32],
                material_index: 0,
                smooth: true,
            });
        }
    }
    let msg = format!("Ocean Gerstner ({nx}x{ny}) size={spatial_size} t={time:.2}");
    (Mesh::new("Ocean", verts, faces), foam, msg)
}

/// Complex/non-manifold solidify shell builder inspired by `MOD_solidify_nonmanifold.cc`.
/// Safely duplicates every face with consistent offset along vertex normals and stitches open rims.
pub fn apply_solidify_complex_shell(mesh: &Mesh, thickness: f64, offset: f64, use_rim: bool) -> (Mesh, String) {
    let nv = mesh.vertices.len();
    if nv == 0 || mesh.faces.is_empty() || thickness.abs() < 1e-12 {
        return (mesh.clone(), "SolidifyComplex no-op".into());
    }
    let off_out = thickness * (offset + 1.0) * 0.5;
    let off_in = thickness * (offset - 1.0) * 0.5;

    let mut out_v = Vec::with_capacity(nv * 2);
    for i in 0..nv {
        let p = Vec3::from_array(mesh.vertices[i]);
        let n = Vec3::from_array(mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]));
        out_v.push((p + n * off_out).to_array());
    }
    for i in 0..nv {
        let p = Vec3::from_array(mesh.vertices[i]);
        let n = Vec3::from_array(mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]));
        out_v.push((p + n * off_in).to_array());
    }

    let mut out_f = Vec::with_capacity(mesh.faces.len() * 2);
    let mut edge_counts: BTreeMap<[u32; 2], (u32, u32, usize)> = BTreeMap::new();
    for f in &mesh.faces {
        out_f.push(f.clone());
        let mut inner: Vec<u32> = f.vertices.iter().map(|&v| v + nv as u32).collect();
        inner.reverse();
        out_f.push(Face { vertices: inner, material_index: f.material_index, smooth: f.smooth });
        if use_rim {
            let n = f.vertices.len();
            for i in 0..n {
                let a = f.vertices[i];
                let b = f.vertices[(i + 1) % n];
                let key = if a < b { [a, b] } else { [b, a] };
                let entry = edge_counts.entry(key).or_insert((a, b, 0));
                entry.2 += 1;
            }
        }
    }
    if use_rim {
        for &(a, b, cnt) in edge_counts.values() {
            if cnt == 1 {
                out_f.push(Face {
                    vertices: vec![b, a, a + nv as u32, b + nv as u32],
                    material_index: 0,
                    smooth: false,
                });
            }
        }
    }
    (Mesh::new(format!("{}_SolidComplex", mesh.name), out_v, out_f), format!("SolidifyComplex t={thickness} rim={use_rim}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceDeformBinding {
    pub face_index: usize,
    pub local_coords: [f64; 3], // barycentric (u, v) on first triangle + normal distance d
}

/// Bind vertices of `mesh` onto nearest surface faces of `target` (`MOD_surfacedeform.cc`).
pub fn apply_surface_deform_bind(mesh: &Mesh, target: &Mesh) -> Vec<SurfaceDeformBinding> {
    let bvh = Bvh::from_mesh(target);
    mesh.vertices
        .iter()
        .map(|&v| {
            let p = Vec3::from_array(v);
            if let Some(hit) = bvh.nearest_point(p) {
                let fi = hit.face_index as usize;
                let f = &target.faces[fi];
                let p0 = Vec3::from_array(target.vertices[f.vertices[0] as usize]);
                let p1 = Vec3::from_array(target.vertices[f.vertices[1] as usize]);
                let p2 = Vec3::from_array(target.vertices[f.vertices[2] as usize]);
                let (u, w) = barycentric_2d_proj(Vec3::from_array(hit.point), p0, p1, p2);
                let n = Vec3::from_array(target.face_normals.get(fi).copied().unwrap_or([0.0, 0.0, 1.0]));
                let d = (p - Vec3::from_array(hit.point)).dot(n);
                SurfaceDeformBinding { face_index: fi, local_coords: [u, w, d] }
            } else {
                SurfaceDeformBinding { face_index: 0, local_coords: [0.0, 0.0, 0.0] }
            }
        })
        .collect()
}

/// Evaluate surface deform using previously computed `bindings` on deformed `target` (`MOD_surfacedeform.cc`).
pub fn apply_surface_deform(
    mesh: &Mesh,
    target_deformed: &Mesh,
    bindings: &[SurfaceDeformBinding],
    strength: f64,
) -> (Mesh, String) {
    let mut out = mesh.clone();
    for (vi, b) in bindings.iter().enumerate() {
        if vi >= out.vertices.len() || b.face_index >= target_deformed.faces.len() {
            continue;
        }
        let f = &target_deformed.faces[b.face_index];
        if f.vertices.len() < 3 { continue; }
        let p0 = Vec3::from_array(target_deformed.vertices[f.vertices[0] as usize]);
        let p1 = Vec3::from_array(target_deformed.vertices[f.vertices[1] as usize]);
        let p2 = Vec3::from_array(target_deformed.vertices[f.vertices[2] as usize]);
        let [u, v, d] = b.local_coords;
        let w = 1.0 - u - v;
        let n = (p1 - p0).cross(p2 - p0).try_normalize().unwrap_or(Vec3::Z);
        let mapped = p0 * w + p1 * u + p2 * v + n * d;
        let orig = Vec3::from_array(mesh.vertices[vi]);
        out.vertices[vi] = (orig + (mapped - orig) * strength).to_array();
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("SurfaceDeform bound={} str={strength}", bindings.len()))
}

fn barycentric_2d_proj(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (f64, f64) {
    let v0 = b - a;
    let v1 = c - a;
    let v2 = p - a;
    let d00 = v0.dot(v0);
    let d01 = v0.dot(v1);
    let d11 = v1.dot(v1);
    let d20 = v2.dot(v0);
    let d21 = v2.dot(v1);
    let denom = d00 * d11 - d01 * d01;
    if denom.abs() < 1e-15 {
        return (0.0, 0.0);
    }
    let u = (d11 * d20 - d01 * d21) / denom;
    let v = (d00 * d21 - d01 * d20) / denom;
    (u, v)
}

/// Anchor-pinned differential Laplacian deformation modeled on `MOD_laplaciandeform.cc`.
/// Preserves rest differential coordinates `L * v_rest` while fitting moved `anchors`.
pub fn apply_laplacian_deform(
    mesh: &Mesh,
    anchors: &[(usize, [f64; 3])],
    iterations: u32,
) -> (Mesh, String) {
    let nv = mesh.vertices.len();
    if nv == 0 || anchors.is_empty() {
        return (mesh.clone(), "LaplacianDeform no-op".into());
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nv];
    for &[a, b] in &mesh.edges {
        adj[a as usize].push(b as usize);
        adj[b as usize].push(a as usize);
    }
    // Rest differential coordinates `delta_i = v_i - avg(neighbors)`
    let rest_delta: Vec<Vec3> = (0..nv)
        .map(|i| {
            let p = Vec3::from_array(mesh.vertices[i]);
            if adj[i].is_empty() {
                Vec3::ZERO
            } else {
                let mut avg = Vec3::ZERO;
                for &nb in &adj[i] { avg = avg + Vec3::from_array(mesh.vertices[nb]); }
                avg = avg / (adj[i].len() as f64);
                p - avg
            }
        })
        .collect();

    let mut is_anchor = vec![false; nv];
    let mut x: Vec<Vec3> = mesh.vertices.iter().map(|&v| Vec3::from_array(v)).collect();
    for &(idx, pos) in anchors {
        if idx < nv {
            is_anchor[idx] = true;
            x[idx] = Vec3::from_array(pos);
        }
    }
    let iters = iterations.max(8);
    for _ in 0..iters {
        for i in 0..nv {
            if is_anchor[i] || adj[i].is_empty() { continue; }
            let mut avg = Vec3::ZERO;
            for &nb in &adj[i] { avg = avg + x[nb]; }
            avg = avg / (adj[i].len() as f64);
            x[i] = avg + rest_delta[i];
        }
    }
    let mut out = mesh.clone();
    for i in 0..nv {
        out.vertices[i] = x[i].to_array();
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("LaplacianDeform anchors={} iters={iters}", anchors.len()))
}

/// Nearest-surface vertex scalar & normal transfer modeled on `MOD_datatransfer.cc`.
pub fn apply_data_transfer_nearest(
    dst: &Mesh,
    src: &Mesh,
    src_weights: Option<&[f64]>,
    transfer_normals: bool,
) -> (Mesh, Vec<f64>, String) {
    let bvh = Bvh::from_mesh(src);
    let mut out = dst.clone();
    let mut transferred = Vec::with_capacity(dst.vertices.len());
    for (vi, &v) in dst.vertices.iter().enumerate() {
        let p = Vec3::from_array(v);
        if let Some(hit) = bvh.nearest_point(p) {
            if transfer_normals && vi < out.vertex_normals.len() {
                if let Some(&fnrm) = src.face_normals.get(hit.face_index as usize) {
                    out.vertex_normals[vi] = fnrm;
                }
            }
            if let Some(ws) = src_weights {
                let fi = hit.face_index as usize;
                let f = &src.faces[fi];
                let mut best_w = 0.0;
                let mut best_d = f64::INFINITY;
                for &sv in &f.vertices {
                    let d = p.distance_sq(Vec3::from_array(src.vertices[sv as usize]));
                    if d < best_d {
                        best_d = d;
                        best_w = ws.get(sv as usize).copied().unwrap_or(0.0);
                    }
                }
                transferred.push(best_w);
            } else {
                transferred.push(0.0);
            }
        } else {
            transferred.push(0.0);
        }
    }
    (out, transferred, format!("DataTransfer nearest normals={transfer_normals}"))
}

/// Mesh-to-Volume sparse SDF bake (`MOD_mesh_to_volume.cc` -> `aether_volumes`).
pub fn apply_mesh_to_volume_sdf(mesh: &Mesh, voxel_size: f64, bandwidth_voxels: usize) -> SparseSdfGrid {
    SparseSdfGrid::bake_from_mesh(mesh, voxel_size, bandwidth_voxels)
}

/// Volume-to-Mesh Surface Nets extraction (`MOD_volume_to_mesh.cc` -> `aether_volumes`).
pub fn apply_volume_to_mesh(grid: &SparseSdfGrid, name: &str, iso_value: f64) -> (Mesh, String) {
    let m = grid.extract_surface_nets(name, iso_value as f32);
    (m, format!("VolumeToMesh iso={iso_value} dims={:?}", grid.dims))
}

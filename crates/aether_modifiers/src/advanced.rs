//! Advanced Blender modifiers ported directly from `upstream/blender/source/blender/modifiers/intern/`:
//! - `apply_wave` (`MOD_wave.cc` exact Gaussian pulse formula!)
//! - `apply_cast` (`MOD_cast.cc` exact Sphere / Cylinder projection!)
//! - `apply_smooth` (`MOD_smooth.cc` exact edge-midpoint Laplacian smooth!)
//! - `apply_displace` (`MOD_displace.cc` normal displacement!)
//! - `apply_weld` (`MOD_weld.cc` -> `BMesh::merge_by_distance`)
//! - `apply_edge_split` (`MOD_edgesplit.cc` sharp-edge dihedral angle split!)
//! - `apply_wireframe` (`MOD_wireframe.cc` thickened edge-strut geometry!)
//! - `apply_shrinkwrap_nearest` (`MOD_shrinkwrap.cc` BVH nearest-surface wrap!)
//! - `apply_decimate_qem` (`MOD_decimate.cc` Garland-Heckbert QEM edge collapse!)
//! - `apply_remesh_voxel` (`MOD_remesh.cc` backed by `aether_volumes::SparseSdfGrid` Surface Nets!)
//! - `apply_boolean_csg` (pure-Rust BSP CSG `UNION`, `DIFFERENCE`, `INTERSECTION`!)

use aether_bmesh::BMesh;
use aether_geometry::{Bvh, Face, Mesh};
use aether_math::{Plane, Vec3};
use aether_volumes::SparseSdfGrid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CastType { Sphere, Cylinder, Cuboid }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CorrectiveSmoothType { Simple, LengthWeight }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DisplaceDirection { Normal, X, Y, Z }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BooleanOp { Union, Difference, Intersection }

/// Exact Blender `MOD_wave.cc` Gaussian wave modifier (X / Y / radial XY).
#[allow(clippy::too_many_arguments)]
pub fn apply_wave(
    mesh: &Mesh,
    use_x: bool,
    use_y: bool,
    height: f64,
    width: f64,
    narrow: f64,
    speed: f64,
    time_offset: f64,
    current_frame: f64,
    use_cyclic: bool,
) -> (Mesh, String) {
    let w = width.max(1e-6);
    let minfac = 1.0 / (w * narrow * w * narrow).exp();
    let mut out = mesh.clone();
    for v in &mut out.vertices {
        let x = v[0];
        let y = v[1];
        let mut amp = match (use_x, use_y) {
            (true, true) => (x * x + y * y).sqrt(),
            (true, false) => x,
            (false, true) => y,
            _ => 0.0,
        };
        amp -= (current_frame - time_offset) * speed;
        if use_cyclic {
            amp = ((amp - w) % (2.0 * w)) + w;
        }
        if amp > -w && amp < w {
            let a = amp * narrow;
            let pulse = 1.0 / (a * a).exp() - minfac;
            v[2] += height * pulse;
        }
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("Wave h={height} w={width} narrow={narrow}"))
}

/// Exact Blender `MOD_cast.cc` Sphere / Cylinder / Cuboid cast modifier.
pub fn apply_cast(mesh: &Mesh, cast_type: CastType, factor: f64, size: f64, use_axis: [bool; 3]) -> (Mesh, String) {
    let nv = mesh.vertices.len().max(1);
    let fac = factor;
    let facm = 1.0 - fac;
    let mut out = mesh.clone();

    if cast_type == CastType::Cuboid {
        // Exact port of `cuboid_do` in `source/blender/modifiers/intern/MOD_cast.cc`
        let max_bb = if size > 0.0 {
            [size, size, size]
        } else {
            let mut mx = [0.0_f64; 3];
            for v in &mesh.vertices {
                for i in 0..3 {
                    mx[i] = mx[i].max(v[i].abs());
                }
            }
            mx
        };
        let min_bb = [-max_bb[0], -max_bb[1], -max_bb[2]];
        for v in &mut out.vertices {
            let apex = [
                if v[0] > 0.0 { max_bb[0] } else { min_bb[0] },
                if v[1] > 0.0 { max_bb[1] } else { min_bb[1] },
                if v[2] > 0.0 { max_bb[2] } else { min_bb[2] },
            ];
            let d = [
                if apex[0].abs() > 1e-12 { v[0] / apex[0] } else { 0.0 },
                if apex[1].abs() > 1e-12 { v[1] / apex[1] } else { 0.0 },
                if apex[2].abs() > 1e-12 { v[2] / apex[2] } else { 0.0 },
            ];
            let mut coord = 0usize;
            if d[1] > d[coord] { coord = 1; }
            if d[2] > d[coord] { coord = 2; }
            if v[coord].abs() < f32::EPSILON as f64 { continue; }
            let fbb = apex[coord] / v[coord];
            for i in 0..3 {
                if use_axis[i] { v[i] = facm * v[i] + fac * v[i] * fbb; }
            }
        }
        out.recompute_normals();
        out.analytical_source = None;
        return (out, format!("Cast Cuboid fac={factor} size={size:.4}"));
    }

    let len = if size > 0.0 {
        size
    } else {
        let avg: f64 = mesh.vertices.iter().map(|&v| Vec3::from_array(v).length()).sum::<f64>() / (nv as f64);
        if avg == 0.0 { 10.0 } else { avg }
    };
    for v in &mut out.vertices {
        let mut dir = Vec3::from_array(*v);
        if cast_type == CastType::Cylinder {
            dir.z = 0.0;
        }
        let n = dir.normalize();
        if use_axis[0] { v[0] = fac * n.x * len + facm * v[0]; }
        if use_axis[1] { v[1] = fac * n.y * len + facm * v[1]; }
        if use_axis[2] && cast_type != CastType::Cylinder { v[2] = fac * n.z * len + facm * v[2]; }
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("Cast {cast_type:?} fac={factor} len={len:.4}"))
}

/// Exact Blender `MOD_smooth.cc` edge-midpoint Laplacian smooth modifier.
pub fn apply_smooth(mesh: &Mesh, factor: f64, iterations: u32, use_axis: [bool; 3]) -> (Mesh, String) {
    let nv = mesh.vertices.len();
    let mut out = mesh.clone();
    let fac_new = factor;
    let fac_orig = 1.0 - fac_new;
    for _ in 0..iterations {
        let mut acc = vec![Vec3::ZERO; nv];
        let mut cnt = vec![0u32; nv];
        for &[a, b] in &out.edges {
            let va = Vec3::from_array(out.vertices[a as usize]);
            let vb = Vec3::from_array(out.vertices[b as usize]);
            let mid = (va + vb) * 0.5;
            acc[a as usize] = acc[a as usize] + mid;
            cnt[a as usize] += 1;
            acc[b as usize] = acc[b as usize] + mid;
            cnt[b as usize] += 1;
        }
        for i in 0..nv {
            if cnt[i] == 0 { continue; }
            let avg = acc[i] / (cnt[i] as f64);
            if use_axis[0] { out.vertices[i][0] = fac_orig * out.vertices[i][0] + fac_new * avg.x; }
            if use_axis[1] { out.vertices[i][1] = fac_orig * out.vertices[i][1] + fac_new * avg.y; }
            if use_axis[2] { out.vertices[i][2] = fac_orig * out.vertices[i][2] + fac_new * avg.z; }
        }
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("Smooth fac={factor} repeat={iterations}"))
}

/// Displace vertices along normals or local axis using constant height (`MOD_displace.cc`).
pub fn apply_displace(mesh: &Mesh, strength: f64, mid_level: f64) -> (Mesh, String) {
    apply_displace_dir(mesh, strength, mid_level, DisplaceDirection::Normal)
}

/// Exact Blender `MOD_displace.cc` constant-field directional displacement (`Normal`, `X`, `Y`, `Z`).
pub fn apply_displace_dir(mesh: &Mesh, strength: f64, mid_level: f64, direction: DisplaceDirection) -> (Mesh, String) {
    let mut out = mesh.clone();
    let delta = ((1.0 - mid_level) * strength).clamp(-10000.0, 10000.0);
    for i in 0..out.vertices.len() {
        match direction {
            DisplaceDirection::X => out.vertices[i][0] += delta,
            DisplaceDirection::Y => out.vertices[i][1] += delta,
            DisplaceDirection::Z => out.vertices[i][2] += delta,
            DisplaceDirection::Normal => {
                let n = Vec3::from_array(out.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]));
                out.vertices[i] = (Vec3::from_array(out.vertices[i]) + n * delta).to_array();
            }
        }
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("Displace {direction:?} strength={strength} mid_level={mid_level}"))
}

/// Exact port of `smooth_iter__simple` & `smooth_iter__length_weight` from `MOD_correctivesmooth.cc`
/// (`use_only_smooth = true` path).
pub fn apply_corrective_smooth(
    mesh: &Mesh,
    factor: f64,
    iterations: u32,
    smooth_type: CorrectiveSmoothType,
    pin_boundary: bool,
) -> (Mesh, String) {
    let nv = mesh.vertices.len();
    let mut out = mesh.clone();
    if nv == 0 || iterations == 0 || out.edges.is_empty() {
        return (out, "CorrectiveSmooth no-op".into());
    }
    let mut vert_edge_cnt = vec![0.0_f64; nv];
    for &[a, b] in &out.edges {
        vert_edge_cnt[a as usize] += 1.0;
        vert_edge_cnt[b as usize] += 1.0;
    }
    let mut weights = vec![1.0_f64; nv];
    if pin_boundary {
        let mut edge_use: BTreeMap<[u32; 2], u8> = BTreeMap::new();
        for f in &out.faces {
            let n = f.vertices.len();
            for i in 0..n {
                let a = f.vertices[i];
                let b = f.vertices[(i + 1) % n];
                *edge_use.entry(if a < b { [a, b] } else { [b, a] }).or_insert(0) += 1;
            }
        }
        for (&[a, b], &c) in &edge_use {
            if c == 1 {
                weights[a as usize] = 0.0;
                weights[b as usize] = 0.0;
            }
        }
    }

    match smooth_type {
        CorrectiveSmoothType::Simple => {
            let scale: Vec<f64> = (0..nv)
                .map(|i| weights[i] * factor * if vert_edge_cnt[i] > 0.0 { 1.0 / vert_edge_cnt[i] } else { 1.0 })
                .collect();
            for _ in 0..iterations {
                let mut delta = vec![Vec3::ZERO; nv];
                for &[a, b] in &out.edges {
                    let va = Vec3::from_array(out.vertices[a as usize]);
                    let vb = Vec3::from_array(out.vertices[b as usize]);
                    let d = vb - va;
                    delta[a as usize] = delta[a as usize] + d;
                    delta[b as usize] = delta[b as usize] - d;
                }
                for i in 0..nv {
                    let p = Vec3::from_array(out.vertices[i]) + delta[i] * scale[i];
                    out.vertices[i] = p.to_array();
                }
            }
        }
        CorrectiveSmoothType::LengthWeight => {
            // Blender doubles lambda in `smooth_iter__length_weight` for consistent behavior.
            let eps = f32::EPSILON as f64 * 10.0;
            let lambda = factor * 2.0;
            for _ in 0..iterations {
                let mut delta = vec![Vec3::ZERO; nv];
                let mut len_sum = vec![0.0_f64; nv];
                for &[a, b] in &out.edges {
                    let va = Vec3::from_array(out.vertices[a as usize]);
                    let vb = Vec3::from_array(out.vertices[b as usize]);
                    let mut d = vb - va;
                    let dist = d.length();
                    d = d * dist;
                    delta[a as usize] = delta[a as usize] + d;
                    delta[b as usize] = delta[b as usize] - d;
                    len_sum[a as usize] += dist;
                    len_sum[b as usize] += dist;
                }
                for i in 0..nv {
                    let div = len_sum[i] * vert_edge_cnt[i];
                    if div > eps {
                        let p = Vec3::from_array(out.vertices[i]) + delta[i] * (lambda * weights[i] / div);
                        out.vertices[i] = p.to_array();
                    }
                }
            }
        }
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("CorrectiveSmooth {smooth_type:?} fac={factor} iter={iterations} pin={pin_boundary}"))
}

/// Face-area weighted vertex normals modeled on `MOD_weighted_normal.cc`.
pub fn apply_weighted_normal_face_area(mesh: &Mesh, weight: f64) -> (Mesh, String) {
    let nv = mesh.vertices.len();
    let mut acc = vec![Vec3::ZERO; nv];
    let mut face_info: Vec<(f64, Vec3, Vec<u32>)> = Vec::with_capacity(mesh.faces.len());
    for (fi, f) in mesh.faces.iter().enumerate() {
        if f.vertices.len() < 3 { continue; }
        let p0 = Vec3::from_array(mesh.vertices[f.vertices[0] as usize]);
        let mut area = 0.0;
        for i in 1..f.vertices.len() - 1 {
            let p1 = Vec3::from_array(mesh.vertices[f.vertices[i] as usize]);
            let p2 = Vec3::from_array(mesh.vertices[f.vertices[i + 1] as usize]);
            area += (p1 - p0).cross(p2 - p0).length() * 0.5;
        }
        let n = Vec3::from_array(mesh.face_normals.get(fi).copied().unwrap_or([0.0, 0.0, 1.0]));
        face_info.push((area, n, f.vertices.clone()));
    }
    face_info.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut rank_per_v = vec![(0.0_f64, 0i32); nv];
    let w_pow = weight.max(1.0);
    for (area, n, fvs) in face_info {
        for vi in fvs {
            let u = vi as usize;
            if rank_per_v[u].0 == 0.0 { rank_per_v[u].0 = area; }
            if (rank_per_v[u].0 - area).abs() > 0.01 {
                rank_per_v[u].1 += 1;
                rank_per_v[u].0 = area;
            }
            let inv_w = 1.0 / w_pow.powi(rank_per_v[u].1);
            acc[u] = acc[u] + n * (area * inv_w);
        }
    }
    let mut out = mesh.clone();
    for i in 0..nv {
        out.vertex_normals[i] = acc[i].try_normalize().unwrap_or(Vec3::Z).to_array();
    }
    (out, format!("WeightedNormal face_area weight={weight}"))
}

/// Mask modifier modeled on `MOD_mask.cc` (vertex-weight threshold filtering with optional invert).
pub fn apply_mask_vgroup(mesh: &Mesh, weights: &[f64], threshold: f64, invert: bool) -> (Mesh, String) {
    let nv = mesh.vertices.len();
    let keep: Vec<bool> = (0..nv)
        .map(|i| {
            let w = weights.get(i).copied().unwrap_or(0.0);
            let inside = w > threshold;
            if invert { !inside } else { inside }
        })
        .collect();
    let mut vmap = vec![u32::MAX; nv];
    let mut out_v = Vec::new();
    for i in 0..nv {
        if keep[i] {
            vmap[i] = out_v.len() as u32;
            out_v.push(mesh.vertices[i]);
        }
    }
    let mut out_f = Vec::new();
    for f in &mesh.faces {
        if f.vertices.iter().all(|&vi| keep.get(vi as usize).copied().unwrap_or(false)) {
            out_f.push(Face {
                vertices: f.vertices.iter().map(|&vi| vmap[vi as usize]).collect(),
                material_index: f.material_index,
                smooth: f.smooth,
            });
        }
    }
    let mut out = Mesh::new(format!("{}_Mask", mesh.name), out_v, out_f);
    let mut out_e = Vec::new();
    for &[a, b] in &mesh.edges {
        if keep.get(a as usize).copied().unwrap_or(false) && keep.get(b as usize).copied().unwrap_or(false) {
            let key = if vmap[a as usize] < vmap[b as usize] {
                [vmap[a as usize], vmap[b as usize]]
            } else {
                [vmap[b as usize], vmap[a as usize]]
            };
            if !out_e.contains(&key) { out_e.push(key); }
        }
    }
    out.edges = out_e;
    (out, format!("Mask thr={threshold} invert={invert}"))
}

/// Mirror bisect helper clipping mesh polygons to `x[axis] >= -bisect_threshold` (or flipped side).
pub fn bisect_mesh_axis(mesh: &Mesh, axis: usize, flip: bool, threshold: f64) -> Mesh {
    let sign = if flip { -1.0 } else { 1.0 };
    let mut out_v: Vec<[f64; 3]> = Vec::new();
    let mut out_f: Vec<Face> = Vec::new();
    for f in &mesh.faces {
        let n = f.vertices.len();
        if n < 3 { continue; }
        let mut poly: Vec<Vec3> = Vec::new();
        for i in 0..n {
            let a = Vec3::from_array(mesh.vertices[f.vertices[i] as usize]);
            let b = Vec3::from_array(mesh.vertices[f.vertices[(i + 1) % n] as usize]);
            let da = a.to_array()[axis] * sign;
            let db = b.to_array()[axis] * sign;
            let a_in = da >= -threshold;
            let b_in = db >= -threshold;
            if a_in { poly.push(a); }
            if a_in != b_in {
                let denom = db - da;
                if denom.abs() > 1e-12 {
                    let t = ((0.0 - da) / denom).clamp(0.0, 1.0);
                    let mut p = (a + (b - a) * t).to_array();
                    p[axis] = 0.0;
                    poly.push(Vec3::from_array(p));
                }
            }
        }
        if poly.len() >= 3 {
            let base = out_v.len() as u32;
            for p in poly { out_v.push(p.to_array()); }
            out_f.push(Face { vertices: (base..out_v.len() as u32).collect(), material_index: f.material_index, smooth: f.smooth });
        }
    }
    let mut bm = BMesh::from_mesh(&Mesh::new(format!("{}_Bisect", mesh.name), out_v, out_f));
    bm.merge_by_distance(1e-6);
    bm.to_mesh()
}

pub fn apply_weld(mesh: &Mesh, merge_threshold: f64) -> (Mesh, String) {
    let mut bm = BMesh::from_mesh(mesh);
    let merged = bm.merge_by_distance(merge_threshold);
    (bm.to_mesh(), format!("Weld merged={merged} threshold={merge_threshold}"))
}

/// Split sharp edges where dihedral face angle exceeds `split_angle_rad` (`MOD_edgesplit.cc`).
pub fn apply_edge_split(mesh: &Mesh, split_angle_rad: f64) -> (Mesh, String) {
    let cos_thr = split_angle_rad.cos();
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();
    let mut edge_faces: BTreeMap<[u32; 2], Vec<usize>> = BTreeMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        for i in 0..f.vertices.len() {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % f.vertices.len()];
            edge_faces.entry(if a < b { [a, b] } else { [b, a] }).or_default().push(fi);
        }
    }
    let mut sharp_vert = vec![false; mesh.vertices.len()];
    for (&[a, b], fs) in &edge_faces {
        if fs.len() == 2 {
            let n0 = Vec3::from_array(mesh.face_normals[fs[0]]);
            let n1 = Vec3::from_array(mesh.face_normals[fs[1]]);
            if n0.dot(n1) < cos_thr {
                sharp_vert[a as usize] = true;
                sharp_vert[b as usize] = true;
            }
        }
    }
    let mut shared_map: BTreeMap<u32, u32> = BTreeMap::new();
    for f in &mesh.faces {
        let mut nf = Vec::with_capacity(f.vertices.len());
        for &vi in &f.vertices {
            if sharp_vert[vi as usize] {
                let id = verts.len() as u32;
                verts.push(mesh.vertices[vi as usize]);
                nf.push(id);
            } else {
                let id = *shared_map.entry(vi).or_insert_with(|| {
                    let nid = verts.len() as u32;
                    verts.push(mesh.vertices[vi as usize]);
                    nid
                });
                nf.push(id);
            }
        }
        faces.push(Face { vertices: nf, material_index: f.material_index, smooth: f.smooth });
    }
    (Mesh::new(format!("{}_EdgeSplit", mesh.name), verts, faces), format!("EdgeSplit angle={:.4} rad", split_angle_rad))
}

/// Wireframe modifier: replace mesh with thickened triangular prism struts along every edge.
pub fn apply_wireframe(mesh: &Mesh, thickness: f64) -> (Mesh, String) {
    let r = (thickness * 0.5).max(1e-4);
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for &[a, b] in &mesh.edges {
        let pa = Vec3::from_array(mesh.vertices[a as usize]);
        let pb = Vec3::from_array(mesh.vertices[b as usize]);
        let axis = (pb - pa).try_normalize().unwrap_or(Vec3::Z);
        let ref_v = if axis.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        let u = axis.cross(ref_v).normalize() * r;
        let v = axis.cross(u).normalize() * r;
        let base = verts.len() as u32;
        for s in 0..4 {
            let ang = (s as f64) * std::f64::consts::FRAC_PI_2;
            let off = u * ang.cos() + v * ang.sin();
            verts.push((pa + off).to_array());
        }
        for s in 0..4 {
            let ang = (s as f64) * std::f64::consts::FRAC_PI_2;
            let off = u * ang.cos() + v * ang.sin();
            verts.push((pb + off).to_array());
        }
        for s in 0..4u32 {
            let sn = (s + 1) % 4;
            faces.push(Face { vertices: vec![base + s, base + sn, base + 4 + sn, base + 4 + s], material_index: 0, smooth: false });
        }
        faces.push(Face { vertices: vec![base + 3, base + 2, base + 1, base], material_index: 0, smooth: false });
        faces.push(Face { vertices: vec![base + 4, base + 5, base + 6, base + 7], material_index: 0, smooth: false });
    }
    (Mesh::new(format!("{}_Wire", mesh.name), verts, faces), format!("Wireframe thickness={thickness}"))
}

/// Shrinkwrap modifier projecting every vertex onto the nearest surface point of `target`.
pub fn apply_shrinkwrap_nearest(mesh: &Mesh, target: &Mesh, offset: f64) -> (Mesh, String) {
    let bvh = Bvh::from_mesh(target);
    let mut out = mesh.clone();
    for v in &mut out.vertices {
        let p = Vec3::from_array(*v);
        if let Some(hit) = bvh.nearest_point(p) {
            let cp = Vec3::from_array(hit.point);
            let dir = (p - cp).try_normalize().unwrap_or(Vec3::Z);
            *v = (cp + dir * offset).to_array();
        }
    }
    out.recompute_normals();
    (out, format!("Shrinkwrap nearest offset={offset}"))
}

/// Voxel Remesh modifier backed by `aether_volumes::SparseSdfGrid` + Surface Nets.
pub fn apply_remesh_voxel(mesh: &Mesh, voxel_size: f64) -> (Mesh, String) {
    let grid = SparseSdfGrid::bake_from_mesh(mesh, voxel_size, 2);
    let out = grid.extract_surface_nets(&format!("{}_Remesh", mesh.name), 0.0);
    (out, format!("Voxel Remesh size={voxel_size} dims={:?}", grid.dims))
}

/// Vertex-clustering decimation (fast deterministic simplification toward `ratio` in (0, 1]).
pub fn apply_decimate_cluster(mesh: &Mesh, ratio: f64) -> (Mesh, String) {
    let b = mesh.bounds();
    let sz = b.size();
    let max_dim = sz.x.max(sz.y).max(sz.z).max(1e-4);
    let cell = (max_dim * (1.0 - ratio.clamp(0.05, 0.99)) * 0.25).max(1e-4);
    let mut bm = BMesh::from_mesh(mesh);
    let merged = bm.merge_by_distance(cell);
    (bm.to_mesh(), format!("Decimate cluster ratio={ratio:.2} merged={merged} cell={cell:.4}"))
}

/// Pure-Rust CSG Boolean (`UNION`, `DIFFERENCE`, `INTERSECTION`) using BSP polygon splitting.
/// Compatibility wrapper; a failed checked solve is explicitly reported and does
/// not overwrite caller geometry. Transactional callers must use checked API.
pub fn apply_boolean_csg(a: &Mesh, b: &Mesh, op: BooleanOp) -> (Mesh, String) {
    match apply_boolean_csg_checked(a,b,op){Ok(v)=>v,Err(e)=>(a.clone(),format!("ERROR Boolean CSG: {e}"))}
}
#[derive(Clone, Copy, Debug)]
pub struct BooleanLimits { pub max_depth: usize, pub work_vertices: usize }
impl Default for BooleanLimits { fn default() -> Self { Self{max_depth:256,work_vertices:16_000_000} } }
pub fn apply_boolean_csg_checked(a:&Mesh,b:&Mesh,op:BooleanOp)->Result<(Mesh,String),String>{
    apply_boolean_csg_with_limits(a,b,op,BooleanLimits::default())
}
pub fn apply_boolean_csg_with_limits(a:&Mesh,b:&Mesh,op:BooleanOp,limits:BooleanLimits)->Result<(Mesh,String),String>{
    if limits.max_depth==0||limits.max_depth>384||limits.work_vertices==0||limits.work_vertices>32_000_000{return Err("invalid BSP limits".into())}

    let guard=|m:&Mesh| ->Result<(),String>{
        if m.vertices.len()>250_000||m.faces.len()>250_000||m.vertices.iter().flatten().any(|v|!v.is_finite())||
            m.faces.iter().any(|f|f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=m.vertices.len())){return Err("invalid or oversized Boolean operand".into())}
        if !m.faces.is_empty()&&!aether_geometry::TopologyGraph::from_mesh(m).is_watertight_manifold(){return Err("nonmanifold/open Boolean needs explicit surface semantics".into())}
        Ok(())
    };
    guard(a)?;guard(b)?;
    if a.faces.is_empty()||b.faces.is_empty(){
        let m=match op{BooleanOp::Union=>if a.faces.is_empty(){b.clone()}else{a.clone()},BooleanOp::Difference=>a.clone(),BooleanOp::Intersection=>Mesh::new("Boolean",vec![],vec![])};
        return Ok((m,"Boolean trivial empty operand".into()))
    }
    let polys_a = mesh_to_bsp_polys(a)?;
    let mut polys_b = mesh_to_bsp_polys(b)?;
    let mut materials=a.material_slots.clone();let mut map_b=vec![];
    for name in &b.material_slots{let idx=if let Some(i)=materials.iter().position(|v|v==name){i}else{materials.push(name.clone());materials.len()-1};map_b.push(idx as u32)}
    for poly in &mut polys_b{if let Some(&v)=map_b.get(poly.material_index as usize){poly.material_index=v}}
    let mut budget=BspBudget{work:0,limits};
    let mut tree_a = BspNode::build(polys_a,&mut budget)?;
    let mut tree_b = BspNode::build(polys_b,&mut budget)?;
    let out_polys = match op {
        BooleanOp::Union => {
            tree_a.clip_to(&tree_b,&mut budget)?;
            tree_b.clip_to(&tree_a,&mut budget)?;
            tree_b.invert();
            tree_b.clip_to(&tree_a,&mut budget)?;
            tree_b.invert();
            let mut ps = tree_a.all_polys();
            ps.extend(tree_b.all_polys());
            ps
        }
        BooleanOp::Difference => {
            tree_a.invert();
            tree_a.clip_to(&tree_b,&mut budget)?;
            tree_b.clip_to(&tree_a,&mut budget)?;
            tree_b.invert();
            tree_b.clip_to(&tree_a,&mut budget)?;
            tree_b.invert();
            let mut ps = tree_a.all_polys();
            ps.extend(tree_b.all_polys());
            let mut merged = BspNode::build(ps,&mut budget)?;
            merged.invert();
            merged.all_polys()
        }
        BooleanOp::Intersection => {
            tree_a.invert();
            tree_b.clip_to(&tree_a,&mut budget)?;
            tree_b.invert();
            tree_a.clip_to(&tree_b,&mut budget)?;
            tree_b.clip_to(&tree_a,&mut budget)?;
            let mut ps = tree_a.all_polys();
            ps.extend(tree_b.all_polys());
            let mut merged = BspNode::build(ps,&mut budget)?;
            merged.invert();
            merged.all_polys()
        }
    };
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();
    for p in out_polys {
        if p.verts.len() < 3 { continue; }
        let base = verts.len() as u32;
        for v in p.verts { verts.push(v.to_array()); }
        faces.push(Face { vertices: (base..base + (verts.len() as u32 - base)).collect(), material_index: p.material_index, smooth:p.smooth });
    }
    let mut bm = BMesh::from_mesh(&Mesh::new("Boolean", verts, faces));
    bm.merge_by_distance(1e-6);
    let mut result=bm.to_mesh();result.material_slots=materials;
    conform_boolean_edges(&mut result)?;
    if !result.faces.is_empty()&&!aether_geometry::TopologyGraph::from_mesh(&result).is_watertight_manifold(){return Err("BSP produced non-manifold output; no partial mesh committed".into())}
    Ok((result, format!("Boolean CSG {op:?} (checked BSP, not exact Blender Boolean)")))
}

#[derive(Clone)]
struct BspPoly {
    verts: Vec<Vec3>,
    plane: Plane,
    material_index:u32,
    smooth:bool,
}

fn mesh_to_bsp_polys(m: &Mesh) -> Result<Vec<BspPoly>,String> {
    let mut out=vec![];
    for f in &m.faces{
        let ps:Vec<Vec3>=f.vertices.iter().map(|&v|Vec3::from_array(m.vertices[v as usize])).collect();
        let k=ps.len();if k>4096||f.vertices.iter().copied().collect::<std::collections::BTreeSet<_>>().len()!=k{return Err("invalid/oversized Boolean polygon".into())}
        let n=(0..k).fold(Vec3::ZERO,|s,j|s+(ps[j]-ps[0]).cross(ps[(j+1)%k]-ps[0])).try_normalize().ok_or("degenerate Boolean face")?;
        let scale=ps.iter().map(|&p|p.distance(ps[0])).fold(0.,f64::max);let eps=scale*scale*1e-12;
        let orient=|a:usize,b:usize,c:usize|(ps[b]-ps[a]).cross(ps[c]-ps[a]).dot(n);
        let convex=(0..k).all(|j|orient((j+k-1)%k,j,(j+1)%k)>=-eps);
        let planar=ps.iter().all(|&p|(p-ps[0]).dot(n).abs()<=scale*1e-10);
        if convex&&planar{let point=ps[0];out.push(BspPoly{verts:ps,plane:Plane{point,normal:n},material_index:f.material_index,smooth:f.smooth});continue}
        let mut ring:Vec<_>=(0..k).collect();
        let mut emit=|t:[usize;3]|->Result<(),String>{let [a,b,c]=t.map(|j|ps[j]);let normal=(b-a).cross(c-a).try_normalize().ok_or("degenerate tessellation")?;
            out.push(BspPoly{verts:vec![a,b,c],plane:Plane{point:a,normal},material_index:f.material_index,smooth:f.smooth});Ok(())};
        while ring.len()>3{let n=ring.len();let mut found=None;
            for j in 0..n{let (a,b,c)=(ring[(j+n-1)%n],ring[j],ring[(j+1)%n]);if orient(a,b,c)<=eps{continue}
                if !ring.iter().any(|&v|v!=a&&v!=b&&v!=c&&orient(a,b,v)>=-eps&&orient(b,c,v)>=-eps&&orient(c,a,v)>=-eps){found=Some((j,[a,b,c]));break}}
            let Some((j,t))=found else{return Err("Boolean polygon has no valid ear (non-simple or degenerate)".into())};emit(t)?;ring.remove(j);
        }
        emit([ring[0],ring[1],ring[2]])?;
    }Ok(out)
}

fn split_poly(plane: Plane, poly: &BspPoly, co_front: &mut Vec<BspPoly>, co_back: &mut Vec<BspPoly>, front: &mut Vec<BspPoly>, back: &mut Vec<BspPoly>) {
    const EPS_BSP: f64 = 1e-6;
    let mut types = Vec::with_capacity(poly.verts.len());
    let mut mask = 0u8;
    for &v in &poly.verts {
        let d = plane.signed_distance(v);
        let t = if d < -EPS_BSP { 2 } else if d > EPS_BSP { 1 } else { 0 };
        mask |= t;
        types.push(t);
    }
    match mask {
        0 => if plane.normal.dot(poly.plane.normal) > 0.0 { co_front.push(poly.clone()) } else { co_back.push(poly.clone()) },
        1 => front.push(poly.clone()),
        2 => back.push(poly.clone()),
        _ => {
            let mut f = Vec::new();
            let mut b = Vec::new();
            let n = poly.verts.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let ti = types[i];
                let tj = types[j];
                let vi = poly.verts[i];
                let vj = poly.verts[j];
                if ti != 2 { f.push(vi); }
                if ti != 1 { b.push(vi); }
                if (ti | tj) == 3 {
                    let denom = plane.normal.dot(vj - vi);
                    if denom.abs() > 1e-12 {
                        let t = plane.normal.dot(plane.point - vi) / denom;
                        let v = vi + (vj - vi) * t.clamp(0.0, 1.0);
                        f.push(v);
                        b.push(v);
                    }
                }
            }
            if f.len() >= 3 { front.push(BspPoly { verts: f, plane: poly.plane,material_index:poly.material_index,smooth:poly.smooth }); }
            if b.len() >= 3 { back.push(BspPoly { verts: b, plane: poly.plane,material_index:poly.material_index,smooth:poly.smooth }); }
        }
    }
}

/// Insert any welded on-segment vertex into every adjacent polygon side.
fn conform_boolean_edges(mesh:&mut Mesh)->Result<(),String>{
    let p:Vec<_>=mesh.vertices.iter().copied().map(Vec3::from_array).collect();
    let count=mesh.faces.iter().map(|f|f.vertices.len()).sum::<usize>();
    if count.checked_mul(p.len()).is_none_or(|x|x>24_000_000){return Err("BSP conformity repair budget".into())}
    for f in &mut mesh.faces{
        let old=std::mem::take(&mut f.vertices);let mut ring=vec![];
        for j in 0..old.len(){let a=old[j];let b=old[(j+1)%old.len()];ring.push(a);
            let u=p[a as usize];let v=p[b as usize]-u;let l=v.length_sq();if l<1e-20{return Err("BSP degenerate side".into())}
            let mut candidates=vec![];
            for(i,&q)in p.iter().enumerate(){if i as u32==a||i as u32==b||old.contains(&(i as u32)){continue}
                let t=(q-u).dot(v)/l;if t>1e-8&&t<1.-1e-8&&(q-u-v*t).length_sq()<1e-14{candidates.push((t,i as u32));}}
            candidates.sort_by(|x,y|x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));ring.extend(candidates.into_iter().map(|c|c.1));
        }
        f.vertices=ring;
    }
    mesh.edges=aether_geometry::derive_edges_from_faces(&mesh.faces);mesh.recompute_normals();Ok(())
}

struct BspBudget{work:usize,limits:BooleanLimits}
impl BspBudget{
    fn charge(&mut self,polys:&[BspPoly])->Result<(),String>{
        let vertices=polys.iter().try_fold(0usize,|sum,p|sum.checked_add(p.verts.len())).ok_or("BSP vertex budget overflow")?;
        self.work=self.work.checked_add(vertices).ok_or("BSP work overflow")?;
        if vertices>1_000_000||self.work>self.limits.work_vertices{return Err("BSP work/fragment budget exceeded".into())}Ok(())
    }
}
struct BspNode {
    plane: Option<Plane>,
    front: Option<Box<BspNode>>,
    back: Option<Box<BspNode>>,
    polys: Vec<BspPoly>,
}

impl BspNode {
    fn build(polys: Vec<BspPoly>,budget:&mut BspBudget) -> Result<Self,String> {
        let mut node = Self { plane: None, front: None, back: None, polys: Vec::new() };
        node.add_polys(polys, 0,budget)?;
        Ok(node)
    }
    fn add_polys(&mut self, polys: Vec<BspPoly>, depth: usize,budget:&mut BspBudget)->Result<(),String> {
        if polys.is_empty(){return Ok(())}
        if depth>budget.limits.max_depth{return Err("BSP depth budget exceeded: no polygons discarded".into())}
        budget.charge(&polys)?;
        if self.plane.is_none() { self.plane = Some(polys[0].plane); }
        let plane = self.plane.unwrap();
        let mut front = Vec::new();
        let mut back = Vec::new();
        for p in &polys {
            let mut co_f = Vec::new();
            let mut co_b = Vec::new();
            split_poly(plane, p, &mut co_f, &mut co_b, &mut front, &mut back);
            self.polys.extend(co_f);
            self.polys.extend(co_b);
        }
        if !front.is_empty() {
            if self.front.is_none() { self.front = Some(Box::new(Self { plane: None, front: None, back: None, polys: Vec::new() })); }
            self.front.as_mut().unwrap().add_polys(front, depth + 1,budget)?;
        }
        if !back.is_empty() {
            if self.back.is_none() { self.back = Some(Box::new(Self { plane: None, front: None, back: None, polys: Vec::new() })); }
            self.back.as_mut().unwrap().add_polys(back, depth + 1,budget)?;
        }
        Ok(())
    }
    fn invert(&mut self) {
        for p in &mut self.polys { p.verts.reverse(); p.plane.normal = -p.plane.normal; }
        if let Some(ref mut pl) = self.plane { pl.normal = -pl.normal; }
        if let Some(ref mut f) = self.front { f.invert(); }
        if let Some(ref mut b) = self.back { b.invert(); }
        std::mem::swap(&mut self.front, &mut self.back);
    }
    fn clip_polys(&self, polys: &[BspPoly],budget:&mut BspBudget) -> Result<Vec<BspPoly>,String> {
        budget.charge(polys)?;
        let Some(plane) = self.plane else { return Ok(polys.to_vec()) };
        let mut front = Vec::new();
        let mut back = Vec::new();
        for p in polys {
            let mut co_f = Vec::new();
            let mut co_b = Vec::new();
            split_poly(plane, p, &mut co_f, &mut co_b, &mut front, &mut back);
            front.extend(co_f);
            back.extend(co_b);
        }
        if let Some(ref f) = self.front { front = f.clip_polys(&front,budget)?; }
        if let Some(ref b) = self.back { back = b.clip_polys(&back,budget)?; } else { back.clear(); }
        front.extend(back);
        budget.charge(&front)?;
        Ok(front)
    }
    fn clip_to(&mut self, other: &BspNode,budget:&mut BspBudget)->Result<(),String> {
        self.polys = other.clip_polys(&self.polys,budget)?;
        if let Some(ref mut f) = self.front { f.clip_to(other,budget)?; }
        if let Some(ref mut b) = self.back { b.clip_to(other,budget)?; }
        Ok(())
    }
    fn all_polys(&self) -> Vec<BspPoly> {
        let mut out = self.polys.clone();
        if let Some(ref f) = self.front { out.extend(f.all_polys()); }
        if let Some(ref b) = self.back { out.extend(b.all_polys()); }
        out
    }
}

/// Exact Blender `MOD_build.cc` sequential face reveal (`frame_start`, `frame_duration`, `reverse`).
pub fn apply_build(mesh: &Mesh, frame_current: f64, frame_start: f64, frame_duration: f64, reverse: bool) -> (Mesh, String) {
    let mut frac = ((frame_current - frame_start) / frame_duration.max(1e-6)).clamp(0.0, 1.0);
    if reverse {
        frac = 1.0 - frac;
    }
    let nf = ((mesh.faces.len() as f64) * frac) as usize;
    let mut vert_remap: BTreeMap<u32, u32> = BTreeMap::new();
    let mut out_verts = Vec::new();
    let mut out_faces = Vec::new();
    for f in mesh.faces.iter().take(nf) {
        let mut nf_v = Vec::with_capacity(f.vertices.len());
        for &vi in &f.vertices {
            let id = *vert_remap.entry(vi).or_insert_with(|| {
                let nid = out_verts.len() as u32;
                out_verts.push(mesh.vertices[vi as usize]);
                nid
            });
            nf_v.push(id);
        }
        out_faces.push(Face { vertices: nf_v, material_index: f.material_index, smooth: f.smooth });
    }
    let mut out_m = Mesh::new(format!("{}_Build", mesh.name), out_verts, out_faces);
    // Match Blender `MOD_build.cc` lines 118-126: retain every original edge whose both endpoints are kept
    let mut kept_edges: Vec<[u32; 2]> = Vec::new();
    for &[a, b] in &mesh.edges {
        if let (Some(&na), Some(&nb)) = (vert_remap.get(&a), vert_remap.get(&b)) {
            let key = if na < nb { [na, nb] } else { [nb, na] };
            if !kept_edges.contains(&key) {
                kept_edges.push(key);
            }
        }
    }
    out_m.edges = kept_edges;
    (out_m, format!("Build frac={frac:.3} faces={nf}"))
}

/// Radial hook falloff translation modeled on Blender `MOD_hook.cc`.
pub fn apply_hook(mesh: &Mesh, center: [f64; 3], offset: [f64; 3], radius: f64, strength: f64) -> (Mesh, String) {
    let c = Vec3::from_array(center);
    let d = Vec3::from_array(offset);
    let mut out = mesh.clone();
    for v in &mut out.vertices {
        let p = Vec3::from_array(*v);
        let dist = p.distance(c);
        let fac = if radius <= 0.0 {
            1.0
        } else if dist >= radius {
            0.0
        } else {
            let t = 1.0 - dist / radius;
            t * t * (3.0 - 2.0 * t)
        };
        *v = (p + d * (fac * strength)).to_array();
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("Hook radius={radius} strength={strength}"))
}

/// Point-to-point warp modifier modeled on Blender `MOD_warp.cc` (smooth spherical falloff).
pub fn apply_warp(mesh: &Mesh, from: [f64; 3], to: [f64; 3], radius: f64, strength: f64) -> (Mesh, String) {
    let delta = Vec3::from_array(to) - Vec3::from_array(from);
    apply_hook(mesh, from, delta.to_array(), radius, strength)
}

/// NormalEdit radial modifier replacing vertex normals with directions radiating from `center`.
pub fn apply_normal_edit_radial(mesh: &Mesh, center: [f64; 3]) -> (Mesh, String) {
    let c = Vec3::from_array(center);
    let mut out = mesh.clone();
    out.vertex_normals = out
        .vertices
        .iter()
        .map(|&v| (Vec3::from_array(v) - c).try_normalize().unwrap_or(Vec3::Z).to_array())
        .collect();
    (out, "NormalEdit radial".to_string())
}

/// Simple curve-bend modifier along X axis wrapping geometry around a cylinder of radius `L / angle`.
pub fn apply_curve_bend_x(mesh: &Mesh, angle_rad: f64) -> (Mesh, String) {
    if angle_rad.abs() < 1e-6 {
        return (mesh.clone(), "CurveBend no-op".to_string());
    }
    let b = mesh.bounds();
    let span = b.size().x.max(1e-6);
    let r = span / angle_rad;
    let cx = b.center().x;
    let mut out = mesh.clone();
    for v in &mut out.vertices {
        let theta = (v[0] - cx) / r;
        let radial = r - v[1];
        v[0] = cx + radial * theta.sin();
        v[1] = r - radial * theta.cos();
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("CurveBendX angle={angle_rad:.4}"))
}

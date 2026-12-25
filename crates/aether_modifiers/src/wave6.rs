//! Wave 6 pure-Rust modifiers ported directly from `upstream/blender/source/blender/`:
//! - `apply_wireframe_manifold` (`bmesh/tools/bmesh_wireframe.cc`)
//! - `apply_lattice_deform` (`blenkernel/intern/lattice_deform.cc`)
//! - `apply_laplacian_smooth` (`modifiers/intern/MOD_laplaciansmooth.cc`)
//! - `apply_weight_vg_mix` (`modifiers/intern/MOD_weightvgmix.cc`)
//! - `apply_weight_vg_edit` (`modifiers/intern/MOD_weightvgedit.cc`)
//! - `apply_uv_project_planar` (`modifiers/intern/MOD_uvproject.cc`)
//! - `apply_armature_modifier` (`modifiers/intern/MOD_armature.cc` -> `aether_rigging`)
//! - `apply_decimate_qem` (Garland-Heckbert quadric error metric collapse)

use aether_geometry::{Face, Mesh};
use aether_math::{Mat4, Vec3};
use aether_rigging::{Armature, SkinningMethod};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LatticeInterp {
    Linear,
    BSpline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WeightMixMode {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Dif,
    Avg,
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WeightFalloff {
    None,
    Linear,
    Smoothstep,
    Step,
}

/// Exact port of `BM_mesh_wireframe` (`source/blender/bmesh/tools/bmesh_wireframe.cc`).
/// Creates a manifold solid wireframe cage around every face corner loop.
pub fn apply_wireframe_manifold(
    mesh: &Mesh,
    thickness: f64,
    offset_fac: f64,
    use_replace: bool,
    use_boundary: bool,
    use_even_offset: bool,
) -> (Mesh, String) {
    let nv = mesh.vertices.len();
    if nv == 0 || mesh.faces.is_empty() || thickness <= 0.0 {
        return (mesh.clone(), "WireframeManifold no-op".into());
    }
    let ofs_orig = -(((-offset_fac + 1.0) * 0.5) * thickness);
    let ofs_new = thickness + ofs_orig;
    let inset = thickness * 0.5;

    let mut out_v: Vec<[f64; 3]> = Vec::new();
    let mut out_f: Vec<Face> = Vec::new();
    if !use_replace {
        out_v.extend_from_slice(&mesh.vertices);
        out_f.extend(mesh.faces.clone());
    }

    // Count directed edges to detect boundary edges
    let mut dir_count: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for f in &mesh.faces {
        let n = f.vertices.len();
        for i in 0..n {
            *dir_count.entry((f.vertices[i], f.vertices[(i + 1) % n])).or_insert(0) += 1;
        }
    }
    let is_boundary_edge = |a: u32, b: u32| !dir_count.contains_key(&(b, a));

    // Create offset neg/pos vertices for every source vertex along vertex normal
    let mut verts_neg = vec![0u32; nv];
    let mut verts_pos = vec![0u32; nv];
    for i in 0..nv {
        let p = Vec3::from_array(mesh.vertices[i]);
        let n = Vec3::from_array(mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]));
        verts_neg[i] = out_v.len() as u32;
        out_v.push((p + n * ofs_orig).to_array());
        verts_pos[i] = out_v.len() as u32;
        out_v.push((p + n * ofs_new).to_array());
    }

    let mut verts_loop: Vec<Vec<u32>> = Vec::with_capacity(mesh.faces.len());
    let mut verts_boundary: BTreeMap<u32, u32> = BTreeMap::new();

    for (fi, f) in mesh.faces.iter().enumerate() {
        let n = f.vertices.len();
        let fnrm = Vec3::from_array(mesh.face_normals.get(fi).copied().unwrap_or([0.0, 0.0, 1.0]));
        let mut loop_ids = Vec::with_capacity(n);
        for i in 0..n {
            let v_prev = Vec3::from_array(mesh.vertices[f.vertices[(i + n - 1) % n] as usize]);
            let v_cur = Vec3::from_array(mesh.vertices[f.vertices[i] as usize]);
            let v_next = Vec3::from_array(mesh.vertices[f.vertices[(i + 1) % n] as usize]);
            let e_prev = (v_prev - v_cur).normalize();
            let e_next = (v_next - v_cur).normalize();
            // Inward tangent along angle bisector (`BM_loop_calc_face_tangent`)
            let t_prev = fnrm.cross(e_prev).normalize();
            let t_next = e_next.cross(fnrm).normalize();
            let mut tang = (t_prev + t_next).try_normalize().unwrap_or((e_prev + e_next).normalize());
            if tang.dot(e_prev) + tang.dot(e_next) < 0.0 {
                tang = -tang;
            }
            let mut fac_shell = 1.0;
            if use_even_offset {
                let cos_ang = e_prev.dot(e_next).clamp(-1.0, 1.0);
                let half_ang = cos_ang.acos() * 0.5;
                let s = half_ang.sin().max(0.15);
                fac_shell = 1.0 / s;
            }
            let id = out_v.len() as u32;
            out_v.push((v_cur + tang * (inset * fac_shell)).to_array());
            loop_ids.push(id);

            if use_boundary && (is_boundary_edge(f.vertices[i], f.vertices[(i + 1) % n]) || is_boundary_edge(f.vertices[(i + n - 1) % n], f.vertices[i])) {
                let bv = f.vertices[i];
                verts_boundary.entry(bv).or_insert_with(|| {
                    let bp = Vec3::from_array(mesh.vertices[bv as usize]);
                    let bid = out_v.len() as u32;
                    out_v.push((bp - tang * (inset * fac_shell)).to_array());
                    bid
                });
            }
        }
        verts_loop.push(loop_ids);
    }

    for (fi, f) in mesh.faces.iter().enumerate() {
        let n = f.vertices.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let i1 = f.vertices[i] as usize;
            let i2 = f.vertices[j] as usize;
            let vl1 = verts_loop[fi][i];
            let vl2 = verts_loop[fi][j];
            let vn1 = verts_neg[i1];
            let vn2 = verts_neg[i2];
            let vp1 = verts_pos[i1];
            let vp2 = verts_pos[i2];
            out_f.push(Face { vertices: vec![vl1, vl2, vn2, vn1], material_index: f.material_index, smooth: false });
            out_f.push(Face { vertices: vec![vl2, vl1, vp1, vp2], material_index: f.material_index, smooth: false });
            if use_boundary && is_boundary_edge(f.vertices[i], f.vertices[j]) {
                if let (Some(&vb1), Some(&vb2)) = (verts_boundary.get(&f.vertices[i]), verts_boundary.get(&f.vertices[j])) {
                    out_f.push(Face { vertices: vec![vb2, vb1, vn1, vn2], material_index: f.material_index, smooth: false });
                    out_f.push(Face { vertices: vec![vb1, vb2, vp2, vp1], material_index: f.material_index, smooth: false });
                }
            }
        }
    }

    (
        Mesh::new(format!("{}_Wire", mesh.name), out_v, out_f),
        format!("WireframeManifold t={thickness} ofs={offset_fac} replace={use_replace} bnd={use_boundary}"),
    )
}

fn basis_weights(t: f64, interp: LatticeInterp) -> [f64; 4] {
    match interp {
        LatticeInterp::Linear => [0.0, 1.0 - t, t, 0.0],
        LatticeInterp::BSpline => {
            let t2 = t * t;
            let t3 = t2 * t;
            let fc = 1.0 / 6.0;
            [
                (-t3 + 3.0 * t2 - 3.0 * t + 1.0) * fc,
                (3.0 * t3 - 6.0 * t2 + 4.0) * fc,
                (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) * fc,
                t3 * fc,
            ]
        }
    }
}

/// Pure-Rust 3D FFD Lattice deformation modeled on `blenkernel/intern/lattice_deform.cc`.
/// `offsets` holds `pu * pv * pw` displacement vectors `[dx, dy, dz]` indexed `w*(pu*pv) + v*pu + u`.
#[allow(clippy::too_many_arguments)]
pub fn apply_lattice_deform(
    mesh: &Mesh,
    pu: usize,
    pv: usize,
    pw: usize,
    bounds_min: [f64; 3],
    bounds_max: [f64; 3],
    offsets: &[[f64; 3]],
    interp: LatticeInterp,
    strength: f64,
) -> (Mesh, String) {
    let expected = pu * pv * pw;
    if pu < 1 || pv < 1 || pw < 1 || offsets.len() < expected {
        return (mesh.clone(), "Lattice invalid dimensions".into());
    }
    let du = if pu > 1 { (bounds_max[0] - bounds_min[0]) / (pu - 1) as f64 } else { 1.0 };
    let dv = if pv > 1 { (bounds_max[1] - bounds_min[1]) / (pv - 1) as f64 } else { 1.0 };
    let dw = if pw > 1 { (bounds_max[2] - bounds_min[2]) / (pw - 1) as f64 } else { 1.0 };
    let mut out = mesh.clone();

    let axis_eval = |val: f64, f0: f64, step: f64, n: usize| -> (i32, [f64; 4]) {
        if n <= 1 {
            return (0, [0.0, 1.0, 0.0, 0.0]);
        }
        let u_raw = ((val - f0) / step.max(1e-9)).clamp(-2.0, n as f64);
        let ui = u_raw.floor() as i32;
        let frac = u_raw - ui as f64;
        (ui, basis_weights(frac, interp))
    };

    for p in &mut out.vertices {
        let (ui, tu) = axis_eval(p[0], bounds_min[0], du, pu);
        let (vi, tv) = axis_eval(p[1], bounds_min[1], dv, pv);
        let (wi, tw) = axis_eval(p[2], bounds_min[2], dw, pw);
        let mut disp = Vec3::ZERO;
        for ww in (wi - 1)..=(wi + 2) {
            let cw = tw[(ww - wi + 1) as usize];
            let iw = ww.clamp(0, (pw - 1) as i32) as usize;
            for vv in (vi - 1)..=(vi + 2) {
                let cv = cw * tv[(vv - vi + 1) as usize];
                let iv = vv.clamp(0, (pv - 1) as i32) as usize;
                for uu in (ui - 1)..=(ui + 2) {
                    let cu = cv * tu[(uu - ui + 1) as usize];
                    let iu = uu.clamp(0, (pu - 1) as i32) as usize;
                    let idx = iw * (pu * pv) + iv * pu + iu;
                    disp = disp + Vec3::from_array(offsets[idx]) * (cu * strength);
                }
            }
        }
        p[0] += disp.x;
        p[1] += disp.y;
        p[2] += disp.z;
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("Lattice ({pu}x{pv}x{pw}) {interp:?} str={strength}"))
}

fn cotangent_weight(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let u = a - p;
    let v = b - p;
    let cross_len = u.cross(v).length();
    if cross_len < 1e-12 {
        0.0
    } else {
        (u.dot(v) / cross_len).max(0.0)
    }
}

/// Pure-Rust Laplacian Smooth modifier ported from `MOD_laplaciansmooth.cc`:
/// cotangent weights (`fweights`/`vweights`), normalized or area-weighted implicit solve
/// (Gauss-Seidel relaxation), axis mask, and `preserve_volume` cubic-root scaling.
pub fn apply_laplacian_smooth(
    mesh: &Mesh,
    lambda_factor: f64,
    iterations: u32,
    use_axis: [bool; 3],
    normalized: bool,
    preserve_volume: bool,
) -> (Mesh, String) {
    let nv = mesh.vertices.len();
    if nv == 0 || iterations == 0 || mesh.faces.is_empty() {
        return (mesh.clone(), "LaplacianSmooth no-op".into());
    }
    let mut out = mesh.clone();
    let centroid = {
        let mut c = Vec3::ZERO;
        for &v in &out.vertices { c = c + Vec3::from_array(v); }
        c / (nv as f64)
    };
    let calc_vol = |m: &Mesh| -> f64 {
        let mut v = 0.0;
        for f in &m.faces {
            if f.vertices.len() < 3 { continue; }
            let p0 = Vec3::from_array(m.vertices[f.vertices[0] as usize]) - centroid;
            for i in 1..(f.vertices.len() - 1) {
                let p1 = Vec3::from_array(m.vertices[f.vertices[i] as usize]) - centroid;
                let p2 = Vec3::from_array(m.vertices[f.vertices[i + 1] as usize]) - centroid;
                v += p0.dot(p1.cross(p2)) / 6.0;
            }
        }
        v.abs()
    };
    let v_ini = if preserve_volume { calc_vol(&out) } else { 0.0 };

    // Build symmetric cotangent weights once from initial mesh
    let mut adj: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); nv];
    let mut ring_area = vec![0.0_f64; nv];
    for f in &out.faces {
        let n = f.vertices.len();
        if n < 3 { continue; }
        let v0 = f.vertices[0] as usize;
        for i in 1..(n - 1) {
            let v1 = f.vertices[i] as usize;
            let v2 = f.vertices[i + 1] as usize;
            let p0 = Vec3::from_array(out.vertices[v0]);
            let p1 = Vec3::from_array(out.vertices[v1]);
            let p2 = Vec3::from_array(out.vertices[v2]);
            let area = (p1 - p0).cross(p2 - p0).length() * 0.5;
            ring_area[v0] += area;
            ring_area[v1] += area;
            ring_area[v2] += area;
            let w0 = cotangent_weight(p0, p1, p2) * 0.5;
            let w1 = cotangent_weight(p1, p2, p0) * 0.5;
            let w2 = cotangent_weight(p2, p0, p1) * 0.5;
            *adj[v1].entry(v2).or_insert(0.0) += w0;
            *adj[v2].entry(v1).or_insert(0.0) += w0;
            *adj[v0].entry(v2).or_insert(0.0) += w1;
            *adj[v2].entry(v0).or_insert(0.0) += w1;
            *adj[v0].entry(v1).or_insert(0.0) += w2;
            *adj[v1].entry(v0).or_insert(0.0) += w2;
        }
    }

    let lam_abs = lambda_factor.abs();
    let sign = if lambda_factor >= 0.0 { 1.0 } else { -1.0 };

    for _ in 0..iterations {
        let rhs: Vec<Vec3> = out.vertices.iter().map(|&v| Vec3::from_array(v)).collect();
        let mut x = rhs.clone();
        // Solve implicit system `(I + lambda * L) x = rhs` via 32 Gauss-Seidel sweeps
        for _ in 0..32 {
            for i in 0..nv {
                let w_sum: f64 = adj[i].values().sum();
                if w_sum <= 1e-12 { continue; }
                let scale = if normalized { lam_abs / w_sum } else { lam_abs / (4.0 * w_sum * ring_area[i].max(1e-8)) };
                let diag = 1.0 + w_sum * scale;
                let mut acc = rhs[i];
                for (&nb, &w) in &adj[i] {
                    acc = acc + x[nb] * (w * scale);
                }
                x[i] = acc / diag;
            }
        }
        for i in 0..nv {
            let cur = Vec3::from_array(out.vertices[i]);
            let nxt = cur + (x[i] - cur) * sign;
            if use_axis[0] { out.vertices[i][0] = nxt.x; }
            if use_axis[1] { out.vertices[i][1] = nxt.y; }
            if use_axis[2] { out.vertices[i][2] = nxt.z; }
        }
        if preserve_volume && v_ini > 1e-12 {
            let v_end = calc_vol(&out);
            if v_end > 1e-12 {
                let beta = (v_ini / v_end).cbrt();
                for v in &mut out.vertices {
                    if use_axis[0] { v[0] = (v[0] - centroid.x) * beta + centroid.x; }
                    if use_axis[1] { v[1] = (v[1] - centroid.y) * beta + centroid.y; }
                    if use_axis[2] { v[2] = (v[2] - centroid.z) * beta + centroid.z; }
                }
            }
        }
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("LaplacianSmooth lam={lambda_factor} iter={iterations} norm={normalized} vol={preserve_volume}"))
}

/// Exact port of `mix_weight` in `source/blender/modifiers/intern/MOD_weightvgmix.cc`.
pub fn apply_weight_vg_mix(weights_a: &[f64], weights_b: &[f64], mode: WeightMixMode, mask_constant: f64) -> Vec<f64> {
    const ZERO_FLOOR: f64 = 1e-10;
    let n = weights_a.len().max(weights_b.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = weights_a.get(i).copied().unwrap_or(0.0);
        let b = weights_b.get(i).copied().unwrap_or(0.0);
        let mixed = match mode {
            WeightMixMode::Set => b,
            WeightMixMode::Add => a + b,
            WeightMixMode::Sub => a - b,
            WeightMixMode::Mul => a * b,
            WeightMixMode::Div => {
                let denom = if b < 0.0 && b > -ZERO_FLOOR {
                    -ZERO_FLOOR
                } else if b >= 0.0 && b < ZERO_FLOOR {
                    ZERO_FLOOR
                } else {
                    b
                };
                a / denom
            }
            WeightMixMode::Dif => (a - b).abs(),
            WeightMixMode::Avg => (a + b) * 0.5,
            WeightMixMode::Min => a.min(b),
            WeightMixMode::Max => a.max(b),
        };
        let w = mask_constant.clamp(0.0, 1.0);
        out.push((a * (1.0 - w) + mixed * w).clamp(0.0, 1.0));
    }
    out
}

/// VertexWeightEdit modifier modeled on `MOD_weightvgedit.cc`.
pub fn apply_weight_vg_edit(weights: &[f64], falloff: WeightFalloff, invert: bool, threshold: f64) -> Vec<f64> {
    weights
        .iter()
        .map(|&raw| {
            let mut w = raw.clamp(0.0, 1.0);
            w = match falloff {
                WeightFalloff::None | WeightFalloff::Linear => w,
                WeightFalloff::Smoothstep => w * w * (3.0 - 2.0 * w),
                WeightFalloff::Step => if w >= threshold { 1.0 } else { 0.0 },
            };
            if invert { 1.0 - w } else { w }
        })
        .collect()
}

/// UV Project modifier modeled on `MOD_uvproject.cc` (matrix transform + `[0.5, 0.5]` offset).
pub fn apply_uv_project_planar(mesh: &Mesh, projector_world_inv: Mat4, scale_x: f64, scale_y: f64) -> (Vec<[f32; 2]>, String) {
    let mut uvs = Vec::with_capacity(mesh.faces.iter().map(|f| f.vertices.len()).sum());
    for f in &mesh.faces {
        for &vi in &f.vertices {
            let p = Vec3::from_array(mesh.vertices[vi as usize]);
            let t = projector_world_inv.transform_point(p);
            let u = t.x * 0.5 * scale_x + 0.5;
            let v = t.y * 0.5 * scale_y + 0.5;
            uvs.push([u as f32, v as f32]);
        }
    }
    (uvs, format!("UVProject planar corners={}", mesh.faces.iter().map(|f| f.vertices.len()).sum::<usize>()))
}

/// Armature modifier bridging directly into `aether_rigging` (`MOD_armature.cc`).
pub fn apply_armature_modifier(mesh: &Mesh, armature: &Armature, method: SkinningMethod) -> (Mesh, String) {
    let weights = armature.auto_weights(mesh);
    let out = armature.deform_mesh(mesh, &weights, method);
    (out, format!("Armature '{}' ({method:?})", armature.name))
}

/// Garland-Heckbert QEM edge-collapse decimation (`MOD_decimate.cc` Collapse mode).
pub fn apply_decimate_qem(mesh: &Mesh, ratio: f64) -> (Mesh, String) {
    let target_verts = ((mesh.vertices.len() as f64) * ratio.clamp(0.05, 1.0)).ceil() as usize;
    let nv = mesh.vertices.len();
    if nv <= target_verts || nv < 4 {
        return (mesh.clone(), "Decimate QEM no-op".into());
    }
    // Symmetric 4x4 quadric stored as upper-triangular 10 floats:
    // [a00, a01, a02, a03, a11, a12, a13, a22, a23, a33]
    let mut quadrics = vec![[0.0_f64; 10]; nv];
    for (fi, f) in mesh.faces.iter().enumerate() {
        if f.vertices.len() < 3 { continue; }
        let n = Vec3::from_array(mesh.face_normals.get(fi).copied().unwrap_or([0.0, 0.0, 1.0]));
        let p0 = Vec3::from_array(mesh.vertices[f.vertices[0] as usize]);
        let d = -n.dot(p0);
        let q = [
            n.x * n.x, n.x * n.y, n.x * n.z, n.x * d,
            n.y * n.y, n.y * n.z, n.y * d,
            n.z * n.z, n.z * d, d * d,
        ];
        for &vi in &f.vertices {
            for k in 0..10 { quadrics[vi as usize][k] += q[k]; }
        }
    }
    let eval_q = |q: &[f64; 10], p: Vec3| -> f64 {
        q[0] * p.x * p.x + 2.0 * q[1] * p.x * p.y + 2.0 * q[2] * p.x * p.z + 2.0 * q[3] * p.x
            + q[4] * p.y * p.y + 2.0 * q[5] * p.y * p.z + 2.0 * q[6] * p.y
            + q[7] * p.z * p.z + 2.0 * q[8] * p.z + q[9]
    };

    let mut verts = mesh.vertices.clone();
    let mut alive_v = vec![true; nv];
    let mut remap: Vec<usize> = (0..nv).collect();
    let mut faces: Vec<Vec<u32>> = mesh.faces.iter().map(|f| f.vertices.clone()).collect();
    let mut alive_count = nv;
    let mut collapsed = 0usize;

    while alive_count > target_verts {
        let mut edges = BTreeSet::new();
        for f in &faces {
            if f.len() < 3 { continue; }
            for i in 0..f.len() {
                let a = f[i] as usize;
                let b = f[(i + 1) % f.len()] as usize;
                if a != b && alive_v[a] && alive_v[b] {
                    edges.insert(if a < b { (a, b) } else { (b, a) });
                }
            }
        }
        let mut best: Option<(f64, usize, usize, Vec3)> = None;
        for (a, b) in edges {
            let mut q = [0.0; 10];
            for k in 0..10 { q[k] = quadrics[a][k] + quadrics[b][k]; }
            let mid = (Vec3::from_array(verts[a]) + Vec3::from_array(verts[b])) * 0.5;
            let err = eval_q(&q, mid).max(0.0);
            if best.as_ref().map_or(true, |(be, _, _, _)| err < *be) {
                best = Some((err, a, b, mid));
            }
        }
        let Some((_, a, b, mid)) = best else { break };
        verts[a] = mid.to_array();
        for k in 0..10 { quadrics[a][k] += quadrics[b][k]; }
        alive_v[b] = false;
        remap[b] = a;
        alive_count -= 1;
        collapsed += 1;
        for f in &mut faces {
            for vi in f.iter_mut() {
                let u = *vi as usize;
                if u == b { *vi = a as u32; }
            }
            f.dedup();
            if f.len() > 1 && f.first() == f.last() { f.pop(); }
        }
        faces.retain(|f| f.len() >= 3 && { let s: BTreeSet<u32> = f.iter().copied().collect(); s.len() == f.len() });
    }

    let mut compact = vec![u32::MAX; nv];
    let mut out_v = Vec::new();
    for i in 0..nv {
        if alive_v[i] {
            compact[i] = out_v.len() as u32;
            out_v.push(verts[i]);
        }
    }
    let out_f: Vec<Face> = faces
        .into_iter()
        .map(|fv| Face { vertices: fv.into_iter().map(|vi| compact[vi as usize]).collect(), material_index: 0, smooth: false })
        .collect();
    let _ = remap;
    (Mesh::new(format!("{}_QEM", mesh.name), out_v, out_f), format!("Decimate QEM collapsed={collapsed} ratio={ratio:.2}"))
}

/// Exact port of `uv_warp_from_mat4_pair` in `source/blender/modifiers/intern/MOD_uvwarp.cc`.
pub fn apply_uv_warp(uvs: &mut [[f32; 2]], offset: [f32; 2], scale: [f32; 2], rotation_rad: f32, center: [f32; 2]) {
    let (s, c) = rotation_rad.sin_cos();
    for uv in uvs.iter_mut() {
        let px = (uv[0] - center[0]) * scale[0];
        let py = (uv[1] - center[1]) * scale[1];
        uv[0] = px * c - py * s + center[0] + offset[0];
        uv[1] = px * s + py * c + center[1] + offset[1];
    }
}

/// Tubular edge-skeleton skinning inspired by `MOD_skin.cc`: wraps a square prism strut around each edge.
pub fn apply_skin_tubes(mesh: &Mesh, radius: f64) -> (Mesh, String) {
    let r = radius.max(1e-4);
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
        for &p in &[pa, pb] {
            for s in 0..4 {
                let ang = (s as f64) * std::f64::consts::FRAC_PI_2;
                verts.push((p + u * ang.cos() + v * ang.sin()).to_array());
            }
        }
        for s in 0..4u32 {
            let sn = (s + 1) % 4;
            faces.push(Face { vertices: vec![base + s, base + sn, base + 4 + sn, base + 4 + s], material_index: 0, smooth: false });
        }
        faces.push(Face { vertices: vec![base + 3, base + 2, base + 1, base], material_index: 0, smooth: false });
        faces.push(Face { vertices: vec![base + 4, base + 5, base + 6, base + 7], material_index: 0, smooth: false });
    }
    (Mesh::new(format!("{}_Skin", mesh.name), verts, faces), format!("Skin radius={r}"))
}

//! Blender 5.2.2 LTS constraint evaluators ported from `source/blender/blenkernel/intern/constraint.cc`:
//! `DampedTrack`, `LockedTrack`, `StretchTo`, `CopyTransforms`, `ChildOf`, and `LimitRotation`.
//! Pure Rust, `#![forbid(unsafe_code)]`, row-major `Mat4` with column-vector convention (`m[row][col]`).

use aether_core::AetherError;
use aether_math::{Mat4, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackDir {
    X,
    Y,
    Z,
    NegX,
    NegY,
    NegZ,
}

impl TrackDir {
    fn local_vec(self) -> Vec3 {
        match self {
            Self::X => Vec3::new(1.0, 0.0, 0.0),
            Self::Y => Vec3::new(0.0, 1.0, 0.0),
            Self::Z => Vec3::new(0.0, 0.0, 1.0),
            Self::NegX => Vec3::new(-1.0, 0.0, 0.0),
            Self::NegY => Vec3::new(0.0, -1.0, 0.0),
            Self::NegZ => Vec3::new(0.0, 0.0, -1.0),
        }
    }
    fn axis_index(self) -> usize {
        match self {
            Self::X | Self::NegX => 0,
            Self::Y | Self::NegY => 1,
            Self::Z | Self::NegZ => 2,
        }
    }
    fn is_neg(self) -> bool {
        matches!(self, Self::NegX | Self::NegY | Self::NegZ)
    }
    fn next_axis(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::Z,
            Self::Z => Self::NegX,
            Self::NegX => Self::NegY,
            Self::NegY => Self::NegZ,
            Self::NegZ => Self::X,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StretchVolume {
    Xz,
    X,
    Z,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StretchPlane {
    PlaneX,
    PlaneZ,
    SwingY,
}

#[derive(Debug, Clone, Copy)]
pub struct StretchToParams {
    pub rest_length: f64,
    pub bulge: f64,
    pub use_bulge_min: bool,
    pub bulge_min: f64,
    pub use_bulge_max: bool,
    pub bulge_max: f64,
    pub bulge_smooth: f64,
    pub volume: StretchVolume,
    pub plane: StretchPlane,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyTransformsMix {
    Replace,
    BeforeFull,
    AfterFull,
}

fn col(m: &Mat4, c: usize) -> Vec3 {
    Vec3::new(m.m[0][c], m.m[1][c], m.m[2][c])
}

fn set_col(m: &mut Mat4, c: usize, v: Vec3) {
    m.m[0][c] = v.x;
    m.m[1][c] = v.y;
    m.m[2][c] = v.z;
}

fn loc(m: &Mat4) -> Vec3 {
    Vec3::new(m.m[0][3], m.m[1][3], m.m[2][3])
}

fn set_loc(m: &mut Mat4, v: Vec3) {
    m.m[0][3] = v.x;
    m.m[1][3] = v.y;
    m.m[2][3] = v.z;
}

fn scales_of(m: &Mat4) -> [f64; 3] {
    [col(m, 0).length(), col(m, 1).length(), col(m, 2).length()]
}

fn normalize_cols(m: &Mat4) -> (Mat4, [f64; 3]) {
    let mut out = *m;
    let s = scales_of(m);
    for c in 0..3 {
        if s[c] > 0.0 {
            let v = col(m, c);
            set_col(&mut out, c, Vec3::new(v.x / s[c], v.y / s[c], v.z / s[c]));
        }
    }
    (out, s)
}

fn rescale_cols(m: &mut Mat4, s: [f64; 3]) {
    for c in 0..3 {
        let v = col(m, c);
        set_col(m, c, Vec3::new(v.x * s[c], v.y * s[c], v.z * s[c]));
    }
}

fn mul_mat3_vec(m: &Mat4, v: Vec3) -> Vec3 {
    Vec3::new(
        m.m[0][0] * v.x + m.m[0][1] * v.y + m.m[0][2] * v.z,
        m.m[1][0] * v.x + m.m[1][1] * v.y + m.m[1][2] * v.z,
        m.m[2][0] * v.x + m.m[2][1] * v.y + m.m[2][2] * v.z,
    )
}

fn axis_angle_mat3(axis: Vec3, angle: f64) -> [[f64; 3]; 3] {
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    let (x, y, z) = (axis.x, axis.y, axis.z);
    [
        [t * x * x + c, t * x * y - z * s, t * x * z + y * s],
        [t * x * y + z * s, t * y * y + c, t * y * z - x * s],
        [t * x * z - y * s, t * y * z + x * s, t * z * z + c],
    ]
}

fn mul3_m4(r: [[f64; 3]; 3], m: &Mat4) -> Mat4 {
    let mut out = *m;
    for c in 0..3 {
        let v = col(m, c);
        set_col(
            &mut out,
            c,
            Vec3::new(
                r[0][0] * v.x + r[0][1] * v.y + r[0][2] * v.z,
                r[1][0] * v.x + r[1][1] * v.y + r[1][2] * v.z,
                r[2][0] * v.x + r[2][1] * v.y + r[2][2] * v.z,
            ),
        );
    }
    out
}

fn validate_mat(m: &Mat4) -> Result<(), AetherError> {
    if m.m.iter().flatten().any(|v| !v.is_finite()) {
        return Err(AetherError::InvalidInput("Non-finite constraint matrix".into()));
    }
    Ok(())
}

fn quat_from_rot(m: &Mat4) -> [f64; 4] {
    let a = m.m;
    let tr = a[0][0] + a[1][1] + a[2][2];
    let q = if tr > 0.0 {
        let s = 2.0 * (tr + 1.0).sqrt();
        [s / 4.0, (a[2][1] - a[1][2]) / s, (a[0][2] - a[2][0]) / s, (a[1][0] - a[0][1]) / s]
    } else if a[0][0] > a[1][1] && a[0][0] > a[2][2] {
        let s = 2.0 * (1.0 + a[0][0] - a[1][1] - a[2][2]).max(0.0).sqrt();
        [(a[2][1] - a[1][2]) / s, s / 4.0, (a[0][1] + a[1][0]) / s, (a[0][2] + a[2][0]) / s]
    } else if a[1][1] > a[2][2] {
        let s = 2.0 * (1.0 + a[1][1] - a[0][0] - a[2][2]).max(0.0).sqrt();
        [(a[0][2] - a[2][0]) / s, (a[0][1] + a[1][0]) / s, s / 4.0, (a[1][2] + a[2][1]) / s]
    } else {
        let s = 2.0 * (1.0 + a[2][2] - a[0][0] - a[1][1]).max(0.0).sqrt();
        [(a[1][0] - a[0][1]) / s, (a[0][2] + a[2][0]) / s, (a[1][2] + a[2][1]) / s, s / 4.0]
    };
    let n = q.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-30);
    q.map(|x| x / n)
}

fn mat_from_quat(q: [f64; 4]) -> Mat4 {
    let [w, x, y, z] = q;
    Mat4 {
        m: [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y), 0.0],
            [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x), 0.0],
            [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y), 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    }
}

fn blend_trs(a: &Mat4, b: &Mat4, influence: f64) -> Mat4 {
    let w = influence.clamp(0.0, 1.0);
    if w <= 0.0 {
        return *a;
    }
    if w >= 1.0 {
        return *b;
    }
    let (na, sa) = normalize_cols(a);
    let (nb, sb) = normalize_cols(b);
    let qa = quat_from_rot(&na);
    let mut qb = quat_from_rot(&nb);
    let mut dot = qa.iter().zip(qb).map(|(x, y)| x * y).sum::<f64>();
    if dot < 0.0 {
        dot = -dot;
        qb = qb.map(|x| -x);
    }
    let th = dot.clamp(-1.0, 1.0).acos();
    let sn = th.sin();
    let (u, v) = if sn.abs() > 1e-8 { (((1.0 - w) * th).sin() / sn, (w * th).sin() / sn) } else { (1.0 - w, w) };
    let q = std::array::from_fn::<_, 4, _>(|i| u * qa[i] + v * qb[i]);
    let qn = q.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-30);
    let mut out = mat_from_quat(q.map(|x| x / qn));
    rescale_cols(&mut out, [0, 1, 2].map(|i| sa[i] * (1.0 - w) + sb[i] * w));
    let la = loc(a);
    let lb = loc(b);
    set_loc(&mut out, Vec3::new(la.x * (1.0 - w) + lb.x * w, la.y * (1.0 - w) + lb.y * w, la.z * (1.0 - w) + lb.z * w));
    out
}

fn damped_track_do(mut mat: Mat4, tarvec_in: Vec3, track: TrackDir) -> Mat4 {
    let Some(tarvec) = tarvec_in.try_normalize() else { return mat };
    let ob_raw = mul_mat3_vec(&mat, track.local_vec());
    let obvec = ob_raw.try_normalize().unwrap_or_else(|| track.local_vec());
    let mut raxis = obvec.cross(tarvec);
    let mut rangle = obvec.dot(tarvec).clamp(-1.0, 1.0).acos();
    let norm = raxis.length();
    if norm < f32::EPSILON as f64 {
        if rangle.abs() < std::f64::consts::PI - 0.01 {
            return mat;
        }
        rangle = std::f64::consts::PI;
        let tmp = mul_mat3_vec(&mat, track.next_axis().local_vec());
        let Some(alt) = obvec.cross(tmp).try_normalize() else { return mat };
        raxis = alt;
    } else {
        raxis = Vec3::new(raxis.x / norm, raxis.y / norm, raxis.z / norm);
        if norm < 0.1 {
            rangle = if rangle > std::f64::consts::FRAC_PI_2 {
                std::f64::consts::PI - norm.asin()
            } else {
                norm.asin()
            };
        }
    }
    let obloc = loc(&mat);
    mat = mul3_m4(axis_angle_mat3(raxis, rangle), &mat);
    set_loc(&mut mat, obloc);
    mat
}

/// Blender `damptrack_evaluate` (`constraint.cc:4530-4625`).
pub fn damped_track_world(owner: Mat4, target_loc: [f64; 3], track: TrackDir, influence: f64) -> Result<Mat4, AetherError> {
    validate_mat(&owner)?;
    let tar = Vec3::from_array(target_loc) - loc(&owner);
    let solved = damped_track_do(owner, tar, track);
    Ok(blend_trs(&owner, &solved, influence))
}

/// Blender `locktrack_evaluate` (`constraint.cc:3069-3310`).
pub fn locked_track_world(
    owner: Mat4,
    target_loc: [f64; 3],
    track: TrackDir,
    lock_axis: usize,
    influence: f64,
) -> Result<Mat4, AetherError> {
    validate_mat(&owner)?;
    if lock_axis > 2 || track.axis_index() == lock_axis {
        return Err(AetherError::InvalidInput("LockedTrack requires lock_axis in 0..3 distinct from track_axis".into()));
    }
    let (_, sizes) = normalize_cols(&owner);
    let lock_v = col(&owner, lock_axis).try_normalize().ok_or_else(|| AetherError::InvalidInput("Degenerate lock axis".into()))?;
    let vec = Vec3::from_array(target_loc) - loc(&owner);
    let proj = vec - lock_v * vec.dot(lock_v);
    let Some(mut t_v) = proj.try_normalize() else { return Ok(owner) };
    if track.is_neg() {
        t_v = -t_v;
    }
    let ta = track.axis_index();
    let other = 3 - lock_axis - ta;
    let mut cols = [Vec3::ZERO; 3];
    cols[lock_axis] = lock_v;
    cols[ta] = t_v;
    // Right-handed frame matching `locktrack_evaluate` cross-product signs.
    cols[other] = match (lock_axis, ta) {
        (0, 1) => cols[0].cross(cols[1]),
        (0, 2) => cols[2].cross(cols[0]),
        (1, 0) => cols[1].cross(cols[0]),
        (1, 2) => cols[1].cross(cols[2]),
        (2, 0) => cols[0].cross(cols[2]),
        _ => cols[2].cross(cols[1]),
    };
    let mut solved = owner;
    for c in 0..3 {
        set_col(&mut solved, c, cols[c]);
    }
    // Preserve positive handedness matching `locktrack_evaluate` (Z = X x Y, etc.)
    let det = cols[0].dot(cols[1].cross(cols[2]));
    if det < 0.0 {
        set_col(&mut solved, other, -cols[other]);
    }
    rescale_cols(&mut solved, sizes);
    Ok(blend_trs(&owner, &solved, influence))
}

/// Blender `stretchto_evaluate` (`constraint.cc:3539-3685`).
pub fn stretch_to_world(
    owner: Mat4,
    target_loc: [f64; 3],
    params: StretchToParams,
    influence: f64,
) -> Result<Mat4, AetherError> {
    validate_mat(&owner)?;
    if params.rest_length <= 0.0 || !params.rest_length.is_finite() {
        return Err(AetherError::InvalidInput("StretchTo requires finite positive rest_length".into()));
    }
    let (mut mat, mut size) = normalize_cols(&owner);
    let xx = col(&mat, 0);
    let zz = col(&mat, 2);
    let raw = Vec3::from_array(target_loc) - loc(&mat);
    let dist_raw = raw.length();
    let Some(dir) = raw.try_normalize() else { return Ok(owner) };
    let dist = if size[1].abs() > 1e-12 { dist_raw / size[1] } else { return Ok(owner) };
    let mut scale = [1.0; 3];
    scale[1] = dist / params.rest_length;
    let mut bulge = (params.rest_length / dist).powf(params.bulge);
    let half_pi = std::f64::consts::FRAC_PI_2;
    if bulge > 1.0 && params.use_bulge_max {
        let bmax = params.bulge_max.max(1.0);
        let hard = bulge.min(bmax);
        let range = bmax - 1.0;
        let soft = 1.0 + range * ((bulge - 1.0) / range.max(1e-12)).atan() / half_pi;
        let sm = params.bulge_smooth.clamp(0.0, 1.0);
        bulge = soft * (1.0 - sm) + hard * sm;
    }
    if bulge < 1.0 && params.use_bulge_min {
        let bmin = params.bulge_min.clamp(0.0, 1.0);
        let hard = bulge.max(bmin);
        let range = 1.0 - bmin;
        let soft = 1.0 - range * ((1.0 - bulge) / range.max(1e-12)).atan() / half_pi;
        let sm = params.bulge_smooth.clamp(0.0, 1.0);
        bulge = soft * (1.0 - sm) + hard * sm;
    }
    match params.volume {
        StretchVolume::Xz => {
            scale[0] = bulge.max(0.0).sqrt();
            scale[2] = scale[0];
        }
        StretchVolume::X => {
            scale[0] = bulge;
            scale[2] = 1.0;
        }
        StretchVolume::Z => {
            scale[0] = 1.0;
            scale[2] = bulge;
        }
        StretchVolume::None => {}
    }
    for i in 0..3 {
        size[i] *= scale[i];
    }
    match params.plane {
        StretchPlane::SwingY => {
            mat = damped_track_do(mat, dir, TrackDir::Y);
        }
        StretchPlane::PlaneX => {
            set_col(&mut mat, 1, dir);
            let orth = xx.cross(dir).try_normalize().unwrap_or(Vec3::Z);
            set_col(&mut mat, 2, orth);
            let nx = dir.cross(orth).try_normalize().unwrap_or(Vec3::X);
            set_col(&mut mat, 0, nx);
        }
        StretchPlane::PlaneZ => {
            set_col(&mut mat, 1, dir);
            let orth = zz.cross(dir).try_normalize().unwrap_or(Vec3::X);
            set_col(&mut mat, 0, -orth);
            let nz = dir.cross(orth).try_normalize().unwrap_or(Vec3::Z);
            set_col(&mut mat, 2, nz);
        }
    }
    rescale_cols(&mut mat, size);
    Ok(blend_trs(&owner, &mat, influence))
}

fn mul_mat4(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut m = [[0.0f64; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            m[r][c] = (0..4).map(|k| a.m[r][k] * b.m[k][c]).sum();
        }
    }
    Mat4 { m }
}

/// Blender `translike_evaluate` (`constraint.cc:2366-2421`).
pub fn copy_transforms_world(owner: Mat4, target: Mat4, mix: CopyTransformsMix, influence: f64) -> Result<Mat4, AetherError> {
    validate_mat(&owner)?;
    validate_mat(&target)?;
    let solved = match mix {
        CopyTransformsMix::Replace => target,
        CopyTransformsMix::BeforeFull => mul_mat4(&target, &owner),
        CopyTransformsMix::AfterFull => mul_mat4(&owner, &target),
    };
    Ok(blend_trs(&owner, &solved, influence))
}

/// Blender `childof_evaluate` (`constraint.cc:1037-1135`, full matrix mode).
pub fn child_of_world(owner: Mat4, target: Mat4, inverse_matrix: Mat4, influence: f64) -> Result<Mat4, AetherError> {
    validate_mat(&owner)?;
    validate_mat(&target)?;
    validate_mat(&inverse_matrix)?;
    let solved = mul_mat4(&mul_mat4(&target, &inverse_matrix), &owner);
    Ok(blend_trs(&owner, &solved, influence))
}

fn mat3_to_eul_xyz(m: &Mat4) -> [f64; 3] {
    let r = &m.m;
    let cy = (r[0][0] * r[0][0] + r[1][0] * r[1][0]).sqrt();
    if cy > 1e-6 {
        [r[2][1].atan2(r[2][2]), (-r[2][0]).atan2(cy), r[1][0].atan2(r[0][0])]
    } else {
        [(-r[1][2]).atan2(r[1][1]), (-r[2][0]).atan2(cy), 0.0]
    }
}

fn eul_xyz_to_mat3(e: [f64; 3]) -> Mat4 {
    let (sx, cx) = e[0].sin_cos();
    let (sy, cy) = e[1].sin_cos();
    let (sz, cz) = e[2].sin_cos();
    Mat4 {
        m: [
            [cy * cz, cz * sx * sy - cx * sz, cx * cz * sy + sx * sz, 0.0],
            [cy * sz, cx * cz + sx * sy * sz, cx * sy * sz - cz * sx, 0.0],
            [-sy, cy * sx, cx * cy, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    }
}

fn wrap_angle_pi(mut a: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    a = (a + std::f64::consts::PI).rem_euclid(tau) - std::f64::consts::PI;
    a
}

fn clamp_angle_blender(angle: f64, lo: f64, hi: f64) -> f64 {
    if hi - lo >= std::f64::consts::TAU {
        return angle;
    }
    let mid = 0.5 * (lo + hi);
    let half = 0.5 * (hi - lo);
    let delta = wrap_angle_pi(angle - mid);
    if delta.abs() <= half {
        angle
    } else if delta > 0.0 {
        hi
    } else {
        lo
    }
}

/// Blender `rotlimit_evaluate` (`constraint.cc:1771-1850`, XYZ Euler order).
pub fn limit_rotation_world(
    owner: Mat4,
    use_limit: [bool; 3],
    min_rad: [f64; 3],
    max_rad: [f64; 3],
    legacy: bool,
    influence: f64,
) -> Result<Mat4, AetherError> {
    validate_mat(&owner)?;
    let (nm, sizes) = normalize_cols(&owner);
    let mut eul = mat3_to_eul_xyz(&nm);
    for i in 0..3 {
        if use_limit[i] {
            eul[i] = if legacy {
                eul[i].clamp(min_rad[i], max_rad[i])
            } else {
                clamp_angle_blender(eul[i], min_rad[i], max_rad[i])
            };
        }
    }
    let mut solved = eul_xyz_to_mat3(eul);
    rescale_cols(&mut solved, sizes);
    set_loc(&mut solved, loc(&owner));
    Ok(blend_trs(&owner, &solved, influence))
}

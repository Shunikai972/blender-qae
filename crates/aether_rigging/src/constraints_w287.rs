//! Blender 5.2.2 LTS remaining constraint parity evaluators (`source/blender/blenkernel/intern/constraint.cc`):
//! - `CHILD_OF`: per-channel flags (`use_location_{x,y,z}`, `use_rotation_{x,y,z}`, `use_scale_{x,y,z}`),
//!   `inverse_matrix`, rotation orders, partial `influence`.
//! - `COPY_TRANSFORMS`: all Blender 5.2.2 LTS `mix_mode` variants (`REPLACE`, `BEFORE`, `AFTER`,
//!   `BEFORE_FULL`, `AFTER_FULL`, `BEFORE_SPLIT`, `AFTER_SPLIT`, plus `ALIGNED` alias for `BEFORE`),
//!   optional `remove_target_shear`, partial `influence`.
//! - `LIMIT_ROTATION`: all 6 Euler orders (`XYZ`, `XZY`, `YXZ`, `YZX`, `ZXY`, `ZYX`), `min`/`max`
//!   cyclic clamping (`clamp_angle`) and `legacy` mode, `use_transform_limit`, `owner_space`
//!   (`WORLD`, `POSE`, `LOCAL`), partial `influence`.
//!
//! Row-major `Mat4` with column-vector convention (`m[row][col]`), `#![forbid(unsafe_code)]`.

use aether_core::AetherError;
use aether_math::{Mat4, Vec3};

/// Blender `EULER_HYPOT_EPSILON` (`source/blender/blenlib/intern/math_rotation_c.cc:35`).
const EULER_HYPOT_EPSILON: f64 = 0.0000375;

/// Blender Euler rotation order (`eRotationModes` / `RotOrderInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EulerOrder {
    Xyz,
    Xzy,
    Yxz,
    Yzx,
    Zxy,
    Zyx,
}

impl EulerOrder {
    /// `(axis[0], axis[1], axis[2], parity)` matching `math_rotation_c.cc::ROT_ORDER_INFO`.
    fn info(self) -> ([usize; 3], bool) {
        match self {
            Self::Xyz => ([0, 1, 2], false),
            Self::Xzy => ([0, 2, 1], true),
            Self::Yxz => ([1, 0, 2], true),
            Self::Yzx => ([1, 2, 0], false),
            Self::Zxy => ([2, 0, 1], false),
            Self::Zyx => ([2, 1, 0], true),
        }
    }
}

/// Blender constraint space (`eConstraintSpaceTypes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintSpace {
    World,
    Pose,
    Local,
}

/// Per-channel flags for `CHILD_OF` (`CHILDOF_LOCX`..`CHILDOF_SIZEZ`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChildOfFlags {
    pub use_location: [bool; 3],
    pub use_rotation: [bool; 3],
    pub use_scale: [bool; 3],
}

impl ChildOfFlags {
    pub const ALL: Self = Self {
        use_location: [true; 3],
        use_rotation: [true; 3],
        use_scale: [true; 3],
    };

    pub fn is_all(self) -> bool {
        self.use_location == [true; 3]
            && self.use_rotation == [true; 3]
            && self.use_scale == [true; 3]
    }
}

/// Blender 5.2.2 LTS `COPY_TRANSFORMS` `mix_mode` (`rna_constraint.cc:1718-1767`).
/// `Aligned` maps to Blender's `"BEFORE"` (`mul_m4_m4m4_aligned_scale(target, owner)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyTransformsMixMode {
    Replace,
    Before,
    After,
    BeforeFull,
    AfterFull,
    BeforeSplit,
    AfterSplit,
    Aligned,
}

/// Minimal bone context for `BKE_constraint_mat_convertspace` (`WORLD` / `POSE` / `LOCAL`).
#[derive(Debug, Clone, Copy)]
pub struct PoseBoneSpaceContext {
    pub object_to_world: Mat4,
    /// Bone rest matrix in armature space (`bone->arm_mat`).
    pub bone_rest_arm_mat: Mat4,
    /// Parent rest matrix in armature space (`None` if root bone).
    pub parent_rest_arm_mat: Option<Mat4>,
    /// Parent evaluated pose matrix in armature space (`None` if root bone).
    pub parent_pose_mat: Option<Mat4>,
}

impl PoseBoneSpaceContext {
    /// Pose-space offset mapping bone local matrix to pose matrix (`BKE_armature_mat_bone_to_pose`
    /// for full-inherit parent bone).
    fn parent_offset_in_pose(&self) -> Mat4 {
        match (self.parent_rest_arm_mat, self.parent_pose_mat) {
            (Some(pr), Some(pp)) => {
                let pr_inv = invert_mat4(&pr).unwrap_or(Mat4::IDENTITY);
                mul_mat4(&pp, &mul_mat4(&pr_inv, &self.bone_rest_arm_mat))
            }
            _ => self.bone_rest_arm_mat,
        }
    }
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

fn mul_mat4(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut m = [[0.0_f64; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            m[r][c] = (0..4).map(|k| a.m[r][k] * b.m[k][c]).sum();
        }
    }
    Mat4 { m }
}

fn mul_mat4_point(m: &Mat4, p: Vec3) -> Vec3 {
    Vec3::new(
        m.m[0][0] * p.x + m.m[0][1] * p.y + m.m[0][2] * p.z + m.m[0][3],
        m.m[1][0] * p.x + m.m[1][1] * p.y + m.m[1][2] * p.z + m.m[1][3],
        m.m[2][0] * p.x + m.m[2][1] * p.y + m.m[2][2] * p.z + m.m[2][3],
    )
}

fn invert_mat4(m: &Mat4) -> Result<Mat4, AetherError> {
    m.inverse_affine()
        .ok_or_else(|| AetherError::InvalidInput("Singular constraint matrix".into()))
}

fn validate_mat(m: &Mat4) -> Result<(), AetherError> {
    if m.m.iter().flatten().any(|v| !v.is_finite()) {
        return Err(AetherError::InvalidInput("Non-finite constraint matrix".into()));
    }
    Ok(())
}

fn normalize_cols(m: &Mat4) -> (Mat4, [f64; 3]) {
    let mut out = *m;
    let mut s = [0.0_f64; 3];
    for c in 0..3 {
        let v = col(m, c);
        let len = v.length();
        s[c] = len;
        if len > 0.0 {
            set_col(&mut out, c, Vec3::new(v.x / len, v.y / len, v.z / len));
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

/// Gram-Schmidt stable orthogonalization around axis `main_axis` (default Y=1 for bones),
/// matching `orthogonalize_m4_stable(mat, 1, false)`.
fn orthogonalize_y_stable(m: &mut Mat4) {
    let (nm, sizes) = normalize_cols(m);
    let y = col(&nm, 1).try_normalize().unwrap_or(Vec3::Y);
    let x0 = col(&nm, 0);
    let z0 = col(&nm, 2);
    // Right-handed frame keeping Y fixed and preserving original X/Z orientation:
    // X x Y = Z, then Y x Z = X.
    let z = x0.cross(y).try_normalize().unwrap_or(z0);
    let x = y.cross(z).try_normalize().unwrap_or(x0);
    let mut out = *m;
    set_col(&mut out, 0, x);
    set_col(&mut out, 1, y);
    set_col(&mut out, 2, z);
    // Preserve original handedness.
    let det_orig = col(&nm, 0).dot(col(&nm, 1).cross(col(&nm, 2)));
    let det_new = x.dot(y.cross(z));
    if det_orig * det_new < 0.0 {
        set_col(&mut out, 0, -x);
    }
    rescale_cols(&mut out, sizes);
    *m = out;
}

/// Exact port of `math_rotation_c.cc::eulO_to_mat3` (transposed from Blender col-major to row-major).
pub fn eul_to_mat4(e: [f64; 3], order: EulerOrder) -> Mat4 {
    let ([i, j, k], parity) = order.info();
    let (ti, tj, th) = if parity {
        (-e[i], -e[j], -e[k])
    } else {
        (e[i], e[j], e[k])
    };
    let (si, ci) = ti.sin_cos();
    let (sj, cj) = tj.sin_cos();
    let (sh, ch) = th.sin_cos();
    let cc = ci * ch;
    let cs = ci * sh;
    let sc = si * ch;
    let ss = si * sh;

    let mut m = Mat4::IDENTITY;
    m.m[i][i] = cj * ch;
    m.m[i][j] = sj * sc - cs;
    m.m[i][k] = sj * cc + ss;
    m.m[j][i] = cj * sh;
    m.m[j][j] = sj * ss + cc;
    m.m[j][k] = sj * cs - sc;
    m.m[k][i] = -sj;
    m.m[k][j] = cj * si;
    m.m[k][k] = cj * ci;
    m
}

/// Exact port of `math_rotation_c.cc::mat3_normalized_to_eulO` / `mat4_to_eulO`.
pub fn mat4_to_eul(mat: &Mat4, order: EulerOrder) -> [f64; 3] {
    let (nm, _) = normalize_cols(mat);
    let m = &nm.m;
    let ([i, j, k], parity) = order.info();
    let cy = m[i][i].hypot(m[j][i]);
    let mut e1 = [0.0_f64; 3];
    let mut e2 = [0.0_f64; 3];
    if cy > EULER_HYPOT_EPSILON {
        e1[i] = m[k][j].atan2(m[k][k]);
        e1[j] = (-m[k][i]).atan2(cy);
        e1[k] = m[j][i].atan2(m[i][i]);

        e2[i] = (-m[k][j]).atan2(-m[k][k]);
        e2[j] = (-m[k][i]).atan2(-cy);
        e2[k] = (-m[j][i]).atan2(-m[i][i]);
    } else {
        e1[i] = (-m[j][k]).atan2(m[j][j]);
        e1[j] = (-m[k][i]).atan2(cy);
        e1[k] = 0.0;
        e2 = e1;
    }
    if parity {
        e1 = e1.map(|x| -x);
        e2 = e2.map(|x| -x);
    }
    let d1 = e1[0].abs() + e1[1].abs() + e1[2].abs();
    let d2 = e2[0].abs() + e2[1].abs() + e2[2].abs();
    if d1 > d2 { e2 } else { e1 }
}

fn loc_eul_size_to_mat4(l: [f64; 3], e: [f64; 3], s: [f64; 3], order: EulerOrder) -> Mat4 {
    let mut m = eul_to_mat4(e, order);
    rescale_cols(&mut m, s);
    set_loc(&mut m, Vec3::from_array(l));
    m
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

fn invert_mat3(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = m[1][2] * m[2][0] - m[1][0] * m[2][2];
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if det.abs() < 1e-18 {
        return None;
    }
    let inv = 1.0 / det;
    Some([
        [
            c00 * inv,
            (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * inv,
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv,
        ],
        [
            c01 * inv,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv,
            (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * inv,
        ],
        [
            c02 * inv,
            (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * inv,
            (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv,
        ],
    ])
}

fn mat3_mul(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut r = [[0.0_f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    r
}

fn mat3_t(a: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [
        [a[0][0], a[1][0], a[2][0]],
        [a[0][1], a[1][1], a[2][1]],
        [a[0][2], a[1][2], a[2][2]],
    ]
}

fn det_mat3(m: [[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// Polar decomposition `M = U * P` matching `math_matrix_c.cc::interp_m3_m3m3` (lines 2239-2256).
fn polar_decompose_mat3(m: [[f64; 3]; 3]) -> ([[f64; 3]; 3], [[f64; 3]; 3]) {
    let mut u = m;
    for _ in 0..16 {
        let Some(inv) = invert_mat3(u) else {
            return ([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], m);
        };
        let inv_t = mat3_t(inv);
        let mut next = [[0.0_f64; 3]; 3];
        let mut diff = 0.0_f64;
        for i in 0..3 {
            for j in 0..3 {
                next[i][j] = 0.5 * (u[i][j] + inv_t[i][j]);
                diff = diff.max((next[i][j] - u[i][j]).abs());
            }
        }
        u = next;
        if diff < 1e-13 {
            break;
        }
    }
    let mut p = mat3_mul(mat3_t(u), m);
    // Ensure positive determinant (`#77154` fix in `interp_m3_m3m3`).
    if det_mat3(u) < 0.0 {
        for i in 0..3 {
            for j in 0..3 {
                u[i][j] = -u[i][j];
                p[i][j] = -p[i][j];
            }
        }
    }
    (u, p)
}

/// Exact port of `math_matrix_c.cc::interp_m4_m4m4` (polar decomposition + quat slerp + P lerp + loc lerp).
fn blend_trs(a: &Mat4, b: &Mat4, influence: f64) -> Mat4 {
    let w = influence.clamp(0.0, 1.0);
    if w <= 0.0 {
        return *a;
    }
    if w >= 1.0 {
        return *b;
    }
    let a3 = std::array::from_fn(|r| std::array::from_fn(|c| a.m[r][c]));
    let b3 = std::array::from_fn(|r| std::array::from_fn(|c| b.m[r][c]));
    let (ua, pa) = polar_decompose_mat3(a3);
    let (ub, pb) = polar_decompose_mat3(b3);
    let ua4 = Mat4 {
        m: [
            [ua[0][0], ua[0][1], ua[0][2], 0.0],
            [ua[1][0], ua[1][1], ua[1][2], 0.0],
            [ua[2][0], ua[2][1], ua[2][2], 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };
    let ub4 = Mat4 {
        m: [
            [ub[0][0], ub[0][1], ub[0][2], 0.0],
            [ub[1][0], ub[1][1], ub[1][2], 0.0],
            [ub[2][0], ub[2][1], ub[2][2], 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };
    let qa = quat_from_rot(&ua4);
    let mut qb = quat_from_rot(&ub4);
    let mut dot = qa.iter().zip(qb).map(|(x, y)| x * y).sum::<f64>();
    if dot < 0.0 {
        dot = -dot;
        qb = qb.map(|x| -x);
    }
    let th = dot.clamp(-1.0, 1.0).acos();
    let sn = th.sin();
    let (u_w, v_w) = if sn.abs() > 1e-8 {
        (((1.0 - w) * th).sin() / sn, (w * th).sin() / sn)
    } else {
        (1.0 - w, w)
    };
    let q = std::array::from_fn::<_, 4, _>(|i| u_w * qa[i] + v_w * qb[i]);
    let qn = q.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-30);
    let u_mat = mat_from_quat(q.map(|x| x / qn));
    let u3 = std::array::from_fn(|r| std::array::from_fn(|c| u_mat.m[r][c]));
    let p3 = std::array::from_fn(|r| std::array::from_fn(|c| pa[r][c] * (1.0 - w) + pb[r][c] * w));
    let r3 = mat3_mul(u3, p3);
    let la = loc(a);
    let lb = loc(b);
    Mat4 {
        m: [
            [r3[0][0], r3[0][1], r3[0][2], la.x * (1.0 - w) + lb.x * w],
            [r3[1][0], r3[1][1], r3[1][2], la.y * (1.0 - w) + lb.y * w],
            [r3[2][0], r3[2][1], r3[2][2], la.z * (1.0 - w) + lb.z * w],
            [0.0, 0.0, 0.0, 1.0],
        ],
    }
}

/// Convert a pose-bone matrix between `WORLD`, `POSE`, and `LOCAL` spaces
/// matching `constraint.cc::BKE_constraint_mat_convertspace` (lines 263-389).
pub fn convert_space_pose_bone(
    ctx: &PoseBoneSpaceContext,
    mut mat: Mat4,
    from: ConstraintSpace,
    to: ConstraintSpace,
) -> Result<Mat4, AetherError> {
    validate_mat(&mat)?;
    if from == to {
        return Ok(mat);
    }
    // Step 1: convert `from` -> `POSE`.
    let pose_mat = match from {
        ConstraintSpace::Pose => mat,
        ConstraintSpace::World => {
            let ob_inv = invert_mat4(&ctx.object_to_world)?;
            mul_mat4(&ob_inv, &mat)
        }
        ConstraintSpace::Local => {
            let offs = ctx.parent_offset_in_pose();
            mul_mat4(&offs, &mat)
        }
    };
    // Step 2: convert `POSE` -> `to`.
    mat = match to {
        ConstraintSpace::Pose => pose_mat,
        ConstraintSpace::World => mul_mat4(&ctx.object_to_world, &pose_mat),
        ConstraintSpace::Local => {
            let offs_inv = invert_mat4(&ctx.parent_offset_in_pose())?;
            mul_mat4(&offs_inv, &pose_mat)
        }
    };
    Ok(mat)
}

/// Exact port of `constraint.cc::childof_evaluate` (lines 1037-1156) with per-channel flags,
/// rotation orders, `inverse_matrix`, and partial `influence`.
pub fn child_of_w287(
    owner: Mat4,
    target: Mat4,
    inverse_matrix: Mat4,
    flags: ChildOfFlags,
    owner_rot_order: EulerOrder,
    target_rot_order: EulerOrder,
    influence: f64,
) -> Result<Mat4, AetherError> {
    validate_mat(&owner)?;
    validate_mat(&target)?;
    validate_mat(&inverse_matrix)?;

    let (parmat, invmat) = if flags.is_all() {
        (target, inverse_matrix)
    } else {
        let mut l = loc(&target).to_array();
        let mut e = mat4_to_eul(&target, target_rot_order);
        let (_, mut s) = normalize_cols(&target);

        let mut lo = loc(&inverse_matrix).to_array();
        let mut eo = mat4_to_eul(&inverse_matrix, owner_rot_order);
        let (_, mut so) = normalize_cols(&inverse_matrix);

        for i in 0..3 {
            if !flags.use_location[i] {
                l[i] = 0.0;
                lo[i] = 0.0;
            }
            if !flags.use_rotation[i] {
                e[i] = 0.0;
                eo[i] = 0.0;
            }
            if !flags.use_scale[i] {
                s[i] = 1.0;
                so[i] = 1.0;
            }
        }
        (
            loc_eul_size_to_mat4(l, e, s, target_rot_order),
            loc_eul_size_to_mat4(lo, eo, so, owner_rot_order),
        )
    };

    let mut solved = mul_mat4(&mul_mat4(&parmat, &invmat), &owner);
    // Restore disabled translation axes from original owner matrix (`constraint.cc:1147-1155`).
    for i in 0..3 {
        if !flags.use_location[i] {
            solved.m[i][3] = owner.m[i][3];
        }
    }
    Ok(blend_trs(&owner, &solved, influence))
}

/// Exact port of `math_matrix_c.cc::mul_m4_m4m4_aligned_scale`.
fn mul_aligned_scale(a: &Mat4, b: &Mat4) -> Mat4 {
    let (ra, sa) = normalize_cols(a);
    let (rb, sb) = normalize_cols(b);
    let loc_b = loc(b);
    let loc_r = mul_mat4_point(a, loc_b);
    let mut rot_r = mul_mat4(&ra, &rb);
    set_loc(&mut rot_r, loc_r);
    rescale_cols(&mut rot_r, [sa[0] * sb[0], sa[1] * sb[1], sa[2] * sb[2]]);
    rot_r
}

/// Exact port of `math_matrix_c.cc::mul_m4_m4m4_split_channels`.
fn mul_split_channels(a: &Mat4, b: &Mat4) -> Mat4 {
    let (ra, sa) = normalize_cols(a);
    let (rb, sb) = normalize_cols(b);
    let loc_r = loc(a) + loc(b);
    let mut rot_r = mul_mat4(&ra, &rb);
    set_loc(&mut rot_r, loc_r);
    rescale_cols(&mut rot_r, [sa[0] * sb[0], sa[1] * sb[1], sa[2] * sb[2]]);
    rot_r
}

/// Exact port of `constraint.cc::translike_evaluate` (lines 2366-2421).
pub fn copy_transforms_w287(
    owner: Mat4,
    mut target: Mat4,
    mix_mode: CopyTransformsMixMode,
    remove_target_shear: bool,
    influence: f64,
) -> Result<Mat4, AetherError> {
    validate_mat(&owner)?;
    validate_mat(&target)?;
    if remove_target_shear {
        orthogonalize_y_stable(&mut target);
    }
    let solved = match mix_mode {
        CopyTransformsMixMode::Replace => target,
        CopyTransformsMixMode::BeforeFull => mul_mat4(&target, &owner),
        CopyTransformsMixMode::AfterFull => mul_mat4(&owner, &target),
        CopyTransformsMixMode::Before | CopyTransformsMixMode::Aligned => {
            mul_aligned_scale(&target, &owner)
        }
        CopyTransformsMixMode::After => mul_aligned_scale(&owner, &target),
        CopyTransformsMixMode::BeforeSplit => mul_split_channels(&target, &owner),
        CopyTransformsMixMode::AfterSplit => mul_split_channels(&owner, &target),
    };
    Ok(blend_trs(&owner, &solved, influence))
}

fn wrap_rad_angle(a: f64) -> f64 {
    let pi = std::f64::consts::PI;
    let tau = std::f64::consts::TAU;
    (a + pi).rem_euclid(tau) - pi
}

/// Exact port of `constraint.cc::clamp_angle` (lines 1732-1769).
pub fn clamp_angle_blender(angle: f64, min: f64, max: f64) -> f64 {
    if max - min >= std::f64::consts::TAU {
        return angle;
    }
    if max <= min {
        return min;
    }
    let min_w = wrap_rad_angle(min - angle);
    let max_w = wrap_rad_angle(max - angle);
    if min_w < max_w {
        return angle + 0.0_f64.clamp(min_w, max_w);
    }
    if max_w >= 0.0 || min_w <= 0.0 {
        return angle;
    }
    if max_w.abs() < min_w.abs() {
        angle + max_w
    } else {
        angle + min_w
    }
}

/// Exact port of `constraint.cc::rotlimit_evaluate` (lines 1771-1843) with all 6 Euler orders,
/// `legacy` vs cyclic clamping, `owner_space` (`WORLD`/`POSE`/`LOCAL`), `use_transform_limit`, and `influence`.
#[allow(clippy::too_many_arguments)]
pub fn limit_rotation_w287(
    owner_world: Mat4,
    ctx: &PoseBoneSpaceContext,
    owner_space: ConstraintSpace,
    euler_order: EulerOrder,
    use_limit: [bool; 3],
    min_rad: [f64; 3],
    max_rad: [f64; 3],
    legacy: bool,
    use_transform_limit: bool,
    influence: f64,
) -> Result<Mat4, AetherError> {
    validate_mat(&owner_world)?;
    let _ = use_transform_limit; // affects inverse user transform editing, not depsgraph eval
    let mut mat = convert_space_pose_bone(ctx, owner_world, ConstraintSpace::World, owner_space)?;

    // `constraint.cc:1783`
    orthogonalize_y_stable(&mut mat);
    if use_limit.iter().any(|&on| on) {
        let l = loc(&mat).to_array();
        let (_, sizes) = normalize_cols(&mat);
        let mut eul = mat4_to_eul(&mat, euler_order);
        for i in 0..3 {
            if use_limit[i] {
                eul[i] = if legacy {
                    eul[i].clamp(min_rad[i], max_rad[i])
                } else {
                    clamp_angle_blender(eul[i], min_rad[i], max_rad[i])
                };
            }
        }
        mat = loc_eul_size_to_mat4(l, eul, sizes, euler_order);
    }

    let solved_world = convert_space_pose_bone(ctx, mat, owner_space, ConstraintSpace::World)?;
    Ok(blend_trs(&owner_world, &solved_world, influence))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn euler_roundtrip_all_six_orders() {
        let angles = [0.35, -0.45, 0.7];
        for order in [
            EulerOrder::Xyz,
            EulerOrder::Xzy,
            EulerOrder::Yxz,
            EulerOrder::Yzx,
            EulerOrder::Zxy,
            EulerOrder::Zyx,
        ] {
            let m = eul_to_mat4(angles, order);
            let back = mat4_to_eul(&m, order);
            let m2 = eul_to_mat4(back, order);
            for r in 0..4 {
                for c in 0..4 {
                    assert!((m.m[r][c] - m2.m[r][c]).abs() < 1e-12, "{order:?} mismatch");
                }
            }
        }
    }

    #[test]
    fn child_of_per_channel_and_copy_transforms_split_work() {
        let owner = loc_eul_size_to_mat4([1.0, 2.0, 3.0], [0.1, 0.2, 0.3], [1.0, 1.0, 1.0], EulerOrder::Xyz);
        let target = loc_eul_size_to_mat4([4.0, 5.0, 6.0], [0.4, -0.2, 0.5], [2.0, 1.5, 0.5], EulerOrder::Xyz);
        let res = child_of_w287(
            owner,
            target,
            Mat4::IDENTITY,
            ChildOfFlags {
                use_location: [true, false, true],
                use_rotation: [false, false, false],
                use_scale: [false, false, false],
            },
            EulerOrder::Xyz,
            EulerOrder::Xyz,
            1.0,
        )
        .unwrap();
        // X and Z shifted by target X/Z; Y preserved from owner.
        assert!((res.m[0][3] - 5.0).abs() < 1e-12);
        assert!((res.m[1][3] - 2.0).abs() < 1e-12);
        assert!((res.m[2][3] - 9.0).abs() < 1e-12);

        let split = copy_transforms_w287(owner, target, CopyTransformsMixMode::BeforeSplit, false, 1.0).unwrap();
        assert!((split.m[0][3] - 5.0).abs() < 1e-12);
        assert!((split.m[1][3] - 7.0).abs() < 1e-12);
        assert!((split.m[2][3] - 9.0).abs() < 1e-12);
    }
}

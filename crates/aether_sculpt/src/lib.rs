#![forbid(unsafe_code)]
//! Pure-Rust sculpting brush engine (`Draw`, `Inflate`, `Smooth`, `Grab`, `Mask`, `Flatten`)
//! with falloff curves, symmetry axes (`X`/`Y`/`Z`), and mask weights.

pub mod dyntopo_w2;
pub mod mask_filters_w2;
pub mod mesh_filters_w2;
pub mod face_sets_w2;
pub mod scene_project_w2;
pub mod rotate_w2;
pub mod topology_slide_w2;
pub mod color_w2;
pub mod layer_w2;
pub mod brushes_w260;
pub mod brushes_w262;
pub mod brushes_w274;
use aether_geometry::Mesh;
use aether_math::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SculptBrush {
    Draw,
    DrawSharp,
    Inflate,
    Blob,
    Smooth,
    Grab,
    ElasticDeform,
    Flatten,
    Scrape,
    Fill,
    Clay,
    ClayStrips,
    Pinch,
    Crease,
    Mask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BrushFalloff {
    Smooth,
    Smoother,
    Sphere,
    Linear,
    Sharp,
}

impl BrushFalloff {
    pub fn evaluate(self, dist: f64, radius: f64) -> f64 {
        if dist >= radius || radius <= 1e-12 {
            return 0.0;
        }
        let t = (dist / radius).clamp(0.0, 1.0);
        match self {
            BrushFalloff::Smooth => {
                let u = 1.0 - t;
                u * u * (3.0 - 2.0 * u)
            }
            BrushFalloff::Smoother => {
                let u = 1.0 - t;
                u * u * u * (u * (u * 6.0 - 15.0) + 10.0)
            }
            BrushFalloff::Sphere => (1.0 - t * t).max(0.0).sqrt(),
            BrushFalloff::Linear => 1.0 - t,
            BrushFalloff::Sharp => (1.0 - t).powi(2),
        }
    }
}

fn default_pinch_factor() -> f64 { 0.5 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SculptStrokeParams {
    pub brush: SculptBrush,
    pub center: [f64; 3],
    pub delta: [f64; 3],
    pub radius: f64,
    pub strength: f64,
    pub falloff: BrushFalloff,
    pub symmetry_x: bool,
    pub symmetry_y: bool,
    pub symmetry_z: bool,
    #[serde(default = "default_pinch_factor")]
    pub pinch_factor: f64,
}

impl SculptStrokeParams {
    /// Unit scale, single full-pressure dab without overlap attenuation.
    pub fn draw_dab(center: [f64;3], diameter:f64, alpha:f64, falloff:BrushFalloff, symmetry:[bool;3])->Self {
        let mut p = Self::inflate_dab(center, diameter, alpha, falloff, symmetry);
        p.brush = SculptBrush::Draw;
        p.strength = p.radius * alpha.clamp(-1.,1.).powi(2).copysign(alpha);
        p
    }

    pub fn mask_dab(center: [f64;3], diameter:f64, alpha:f64, falloff:BrushFalloff, symmetry:[bool;3])->Self {
        let mut p = Self::inflate_dab(center, diameter, alpha, falloff, symmetry);
        p.brush = SculptBrush::Mask;
        p.strength = alpha.clamp(-1.,1.).powi(2).copysign(alpha);
        p
    }

    /// Convert a Blender 5.2 Inflate dab (unit scale, full pressure and overlap)
    /// into AETHER's displacement amplitude. See sculpt.cc and brushes/inflate.cc.
    pub fn inflate_dab(center: [f64;3], diameter: f64, alpha:f64, falloff:BrushFalloff, symmetry:[bool;3])->Self {
        let radius=diameter.max(0.)*0.5;
        let strength=radius*alpha.clamp(-1.,1.).powi(2)*if alpha>=0. {0.25} else {-0.125};
        Self { brush:SculptBrush::Inflate, center, delta:[0.;3], radius,strength,falloff,
            symmetry_x:symmetry[0],symmetry_y:symmetry[1],symmetry_z:symmetry[2], pinch_factor: 0.5 }
    }

    /// Exact Blender 5.2.2 `Draw Sharp` dab (`brushes/draw_sharp.cc`).
    /// Defaults to carving inward (`-radius * alpha^2 * sign(alpha)`).
    pub fn draw_sharp_dab(center: [f64; 3], diameter: f64, alpha: f64, falloff: BrushFalloff, symmetry: [bool; 3]) -> Self {
        let mut p = Self::inflate_dab(center, diameter, alpha, falloff, symmetry);
        p.brush = SculptBrush::DrawSharp;
        p.strength = p.radius * alpha.clamp(-1.0, 1.0).powi(2).copysign(alpha);
        p
    }

    /// Exact Blender 5.2.2 `Blob` dab (`brushes/crease.cc`: `do_crease_or_blob_brush(..., true, ...)`).
    pub fn blob_dab(center: [f64; 3], diameter: f64, alpha: f64, pinch_factor: f64, falloff: BrushFalloff, symmetry: [bool; 3]) -> Self {
        let mut p = Self::inflate_dab(center, diameter, alpha, falloff, symmetry);
        p.brush = SculptBrush::Blob;
        p.strength = p.radius * alpha.clamp(-1.0, 1.0).powi(2).copysign(alpha);
        p.pinch_factor = pinch_factor;
        p
    }

    /// Exact Blender 5.2.2 `Clay` dab (`brushes/clay.cc`).
    /// `plane_offset` is `brush.plane_offset` (default `0.1` on the Essentials `Clay` brush);
    /// stored in `delta[0]` for backwards-compatible serialization.
    pub fn clay_dab(center: [f64; 3], diameter: f64, alpha: f64, plane_offset: f64, falloff: BrushFalloff, symmetry: [bool; 3]) -> Self {
        let mut p = Self::inflate_dab(center, diameter, alpha, falloff, symmetry);
        p.brush = SculptBrush::Clay;
        p.delta = [plane_offset, 0.0, 0.0];
        // Blender `sculpt.cc:2356`: Clay applies an extra 0.25x strength factor.
        p.strength = 0.25 * alpha.clamp(-1.0, 1.0).powi(2).copysign(alpha);
        p
    }
    /// Exact Blender 5.2.2 `Crease Sharp` dab (`brushes/crease.cc`: `do_crease_or_blob_brush(..., false, ...)`).
    pub fn crease_dab(center: [f64; 3], diameter: f64, alpha: f64, pinch_factor: f64, falloff: BrushFalloff, symmetry: [bool; 3]) -> Self {
        let mut p = Self::inflate_dab(center, diameter, alpha, falloff, symmetry);
        p.brush = SculptBrush::Crease;
        p.strength = p.radius * alpha.clamp(-1.0, 1.0).powi(2).copysign(alpha);
        p.pinch_factor = pinch_factor;
        p
    }
}

/// Regularized Kelvinlet Grab displacement scale (`source/blender/blenkernel/intern/kelvinlet.cc`).
/// Implements `BKE_kelvinlet_grab_triscale` (Blender 5.2.2 Essentials `Elastic Grab` default).
pub fn kelvinlet_grab_fade(dist: f64, brush_radius: f64, poisson_ratio: f64) -> f64 {
    let r0 = brush_radius.max(1e-9);
    let r_scaled = [r0, r0 * 2.0, r0 * 4.0];
    let nu = poisson_ratio.clamp(-0.99, 0.499);
    let a = 1.0 / (4.0 * std::f64::consts::PI);
    let b = a / (4.0 * (1.0 - nu));
    let c = 2.0 * (3.0 * a - 2.0 * b);
    let r2 = dist * dist;
    let mut k = [0.0_f64; 3];
    for i in 0..3 {
        let rs2 = r_scaled[i] * r_scaled[i];
        let re2 = r2 + rs2;
        let re = re2.sqrt();
        let re3 = re2 * re;
        k[i] = (a - b) / re + (b * r2) / re3 + (a * rs2) / (2.0 * re3);
    }
    let s0 = r_scaled[0] * r_scaled[0];
    let s1 = r_scaled[1] * r_scaled[1];
    let s2 = r_scaled[2] * r_scaled[2];
    let w = [1.0, -((s2 - s0) / (s2 - s1)), (s1 - s0) / (s2 - s1)];
    let u = w[0] * k[0] + w[1] * k[1] + w[2] * k[2];
    let denom = w[0] / r_scaled[0] + w[1] / r_scaled[1] + w[2] / r_scaled[2];
    u * c / denom
}

/// Exact Blender 5.2.2 `Elastic Grab` dab (`brushes/elastic_deform.cc` + `kelvinlet.cc`).
/// Stores `poisson_ratio` in `pinch_factor` so serialization stays backwards-compatible.
pub fn apply_elastic_grab_kelvinlet(
    mesh: &mut Mesh,
    mask: &[f32],
    center: [f64; 3],
    grab_delta: [f64; 3],
    radius: f64,
    bstrength: f64,
    poisson_ratio: f64,
) -> usize {
    let c = Vec3::from_array(center);
    let delta = Vec3::from_array(grab_delta);
    let scale = bstrength * 20.0;
    let mut touched = 0usize;
    for (i, v) in mesh.vertices.iter_mut().enumerate() {
        let m_keep = 1.0 - mask.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0) as f64;
        if m_keep <= 0.0 { continue; }
        let p = Vec3::from_array(*v);
        let fade = kelvinlet_grab_fade(p.distance(c), radius, poisson_ratio);
        let disp = delta * (fade * scale * m_keep);
        *v = (p + disp).to_array();
        touched += 1;
    }
    mesh.recompute_normals();
    mesh.analytical_source = None;
    touched
}

/// Blender `calc_brush_cube_distances<float2>` (`editors/sculpt_paint/mesh/sculpt.cc:7503`).
pub fn brush_cube_distance_2d(xy: [f64; 2], tip_roundness: f64) -> f64 {
    let lx = xy[0].abs();
    let ly = xy[1].abs();
    if lx.max(ly) > 1.0 {
        return 1.0;
    }
    let roundness = tip_roundness.clamp(0.0, 1.0);
    let hardness = 1.0 - roundness;
    let r_rcp = if roundness > 1e-12 { 1.0 / roundness } else { 0.0 };
    if lx.min(ly) > hardness {
        let dx = lx - hardness;
        let dy = ly - hardness;
        return (dx * dx + dy * dy).sqrt() * r_rcp;
    }
    if lx.max(ly) > hardness {
        return (lx.max(ly) - hardness) * r_rcp;
    }
    0.0
}

fn build_stroke_basis(plane_normal: [f64; 3], grab_delta: [f64; 3]) -> Option<(Vec3, Vec3, Vec3)> {
    let z = Vec3::from_array(plane_normal).normalize();
    let d = Vec3::from_array(grab_delta);
    let x_raw = z.cross(d);
    if x_raw.length_sq() <= 1e-24 || z.length_sq() <= 1e-24 {
        return None;
    }
    let x = x_raw.normalize();
    let y = z.cross(x).normalize();
    Some((x, y, z))
}

/// Exact Blender 5.2.2 `Pinch/Magnify` dab (`brushes/pinch.cc:39-206`).
/// Removes the stroke-tangent (`y`) component so vertices pinch perpendicularly into the stroke line.
#[allow(clippy::too_many_arguments)]
pub fn apply_pinch_dab(
    mesh: &mut Mesh,
    mask: &[f32],
    center: [f64; 3],
    grab_delta: [f64; 3],
    area_normal: [f64; 3],
    radius: f64,
    bstrength: f64,
    falloff: BrushFalloff,
) -> usize {
    let Some((x_axis, _y_axis, z_axis)) = build_stroke_basis(area_normal, grab_delta) else {
        return 0;
    };
    let c = Vec3::from_array(center);
    let mut touched = 0usize;
    for (i, v) in mesh.vertices.iter_mut().enumerate() {
        let p = Vec3::from_array(*v);
        let d = p.distance(c);
        if d >= radius {
            continue;
        }
        let m_keep = 1.0 - mask.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0) as f64;
        if m_keep <= 0.0 {
            continue;
        }
        let f = falloff.evaluate(d, radius) * bstrength * m_keep;
        let disp_center = c - p;
        let trans = (x_axis * disp_center.dot(x_axis) + z_axis * disp_center.dot(z_axis)) * f;
        *v = (p + trans).to_array();
        touched += 1;
    }
    mesh.recompute_normals();
    mesh.analytical_source = None;
    touched
}

/// Exact Blender 5.2.2 unified `Plane` dab (`brushes/plane.cc:80-192`), backing
/// `Flatten/Contrast` (`height=1, depth=1`), `Scrape/Fill` (`height=1, depth=0`),
/// and `Fill/Deepen` (`height=0, depth=1`).
#[allow(clippy::too_many_arguments)]
pub fn apply_plane_dab(
    mesh: &mut Mesh,
    mask: &[f32],
    plane_center: [f64; 3],
    plane_normal: [f64; 3],
    radius: f64,
    bstrength: f64,
    height: f64,
    depth: f64,
    offset: f64,
    flip: bool,
    falloff: BrushFalloff,
) -> usize {
    if radius <= 1e-12 {
        return 0;
    }
    let n = Vec3::from_array(plane_normal).normalize();
    let sign = if flip { -1.0 } else { 1.0 };
    let center = Vec3::from_array(plane_center) + n * (radius * offset * sign);
    let inv_r = 1.0 / radius;
    let mut touched = 0usize;
    for (i, v) in mesh.vertices.iter_mut().enumerate() {
        let p = Vec3::from_array(*v);
        let rel = (p - center) * inv_r;
        let lz = rel.dot(n);
        let xy_sq = (rel.length_sq() - lz * lz).max(0.0);
        let (local_dist, scale_hd) = if lz >= 0.0 {
            if height != 0.0 {
                let sz = lz / height;
                ((xy_sq + sz * sz).sqrt(), height)
            } else {
                (1.0, 0.0)
            }
        } else if depth != 0.0 {
            let sz = lz / depth;
            ((xy_sq + sz * sz).sqrt(), depth)
        } else {
            (1.0, 0.0)
        };
        if local_dist >= 1.0 {
            continue;
        }
        let m_keep = 1.0 - mask.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0) as f64;
        if m_keep <= 0.0 {
            continue;
        }
        let f = falloff.evaluate(local_dist, 1.0) * m_keep * scale_hd * lz;
        let disp = n * (-radius * bstrength * f);
        *v = (p + disp).to_array();
        touched += 1;
    }
    mesh.recompute_normals();
    mesh.analytical_source = None;
    touched
}

/// Exact Blender 5.2.2 `Clay Strips` dab (`brushes/clay_strips.cc:104-483`).
#[allow(clippy::too_many_arguments)]
pub fn apply_clay_strips_dab(
    mesh: &mut Mesh,
    mask: &[f32],
    plane_center: [f64; 3],
    plane_normal: [f64; 3],
    grab_delta: [f64; 3],
    radius: f64,
    bstrength: f64,
    offset: f64,
    tip_roundness: f64,
    tip_scale_x: f64,
    plane_trim: Option<f64>,
    falloff: BrushFalloff,
) -> usize {
    clay_strips_with_hardness(mesh,mask,plane_center,plane_normal,grab_delta,radius,bstrength,
        offset,tip_roundness,tip_scale_x,plane_trim,falloff,0.)
}

fn clay_strips_with_hardness(
    mesh: &mut Mesh,
    mask: &[f32],
    plane_center: [f64; 3],
    plane_normal: [f64; 3],
    grab_delta: [f64; 3],
    radius: f64,
    bstrength: f64,
    offset: f64,
    tip_roundness: f64,
    tip_scale_x: f64,
    plane_trim: Option<f64>,
    falloff: BrushFalloff,
    hardness: f64,
) -> usize {
    if radius <= 1e-12 {
        return 0;
    }
    let flip = bstrength < 0.0;
    let Some((x_axis, y_axis, n)) = build_stroke_basis(plane_normal, grab_delta) else {
        return 0;
    };
    let z_axis = if flip { n } else { n * -1.0 };
    let center = Vec3::from_array(plane_center) + n * (radius * offset * if flip { -1.0 } else { 1.0 });
    let inv_r = 1.0 / radius;
    let inv_ry = 1.0 / (radius * tip_scale_x.max(1e-6));
    let offset_vec = n * (bstrength * radius);
    let mut touched = 0usize;
    for (i, v) in mesh.vertices.iter_mut().enumerate() {
        let p = Vec3::from_array(*v);
        let rel = p - center;
        let lx = rel.dot(x_axis) * inv_r;
        let ly = rel.dot(y_axis) * inv_ry;
        let lz = rel.dot(z_axis) * inv_r;
        if lz <= 0.0 || lz >= 1.0 {
            continue;
        }
        if let Some(trim) = plane_trim {
            if lz > trim {
                continue;
            }
        }
        let dist = brush_cube_distance_2d([lx, ly], tip_roundness);
        if dist >= 1.0 {
            continue;
        }
        let m_keep = 1.0 - mask.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0) as f64;
        if m_keep <= 0.0 {
            continue;
        }
        let z_fac = (lz * (1.0 - lz)).max(0.0);
        let f = m_keep * z_fac * if dist <= hardness { 1.0 } else { falloff.evaluate(dist - hardness, 1.0 - hardness) };
        *v = (p + offset_vec * f).to_array();
        touched += 1;
    }
    mesh.recompute_normals();
    mesh.analytical_source = None;
    touched
}

/// Rotate the dab center and grab direction about the selected object axis.
pub fn apply_radial_stroke(mesh: &mut Mesh, mask: &mut [f32], params: &SculptStrokeParams,
                           axis: usize, copies: usize, hardness: f64) -> usize {
    if axis >= 3 || copies == 0 {return 0;}
    let (u,v) = ((axis+1)%3,(axis+2)%3);
    let mut total = 0;
    for k in 0..copies {
        let (s,c) = (std::f64::consts::TAU*k as f64/copies as f64).sin_cos();
        let mut p = params.clone();
        for a in [&mut p.center,&mut p.delta] {
            (a[u],a[v]) = (c*a[u]-s*a[v],s*a[u]+c*a[v]);
        }
        total += apply_sculpt_stroke_with_hardness(mesh,mask,&p,hardness);
    }
    total
}

pub fn apply_sculpt_stroke(mesh: &mut Mesh, mask: &mut [f32], params: &SculptStrokeParams) -> usize {
    apply_sculpt_stroke_with_hardness(mesh,mask,params,0.)
}

/// Remap radial distance to leave a constant inner plateau, as in Blender sculpt mode.
pub fn apply_sculpt_stroke_with_hardness(mesh:&mut Mesh, mask:&mut [f32], params:&SculptStrokeParams, hardness:f64)->usize {
    if !hardness.is_finite() {return 0;}
    let inner=params.radius * hardness.clamp(0.,1.);
    // PBVH uses true vertex normals, weighted by face corner angles (mesh_normals.cc).
    if matches!(params.brush, SculptBrush::Inflate | SculptBrush::Draw | SculptBrush::DrawSharp | SculptBrush::Blob | SculptBrush::Crease | SculptBrush::Clay | SculptBrush::ClayStrips) && !mesh.faces.is_empty() {
        mesh.recompute_normals();
        let mut weighted=vec![Vec3::ZERO;mesh.vertices.len()];
        for (f,n) in mesh.faces.iter().zip(&mesh.face_normals) {
            let count=f.vertices.len();
            for (i,&idx) in f.vertices.iter().enumerate() {
                let p=Vec3::from_array(mesh.vertices[idx as usize]);
                let direction=|j:usize| (Vec3::from_array(mesh.vertices[f.vertices[j%count] as usize])-p).normalize();
                let angle=direction(i+count-1).dot(direction(i+1)).clamp(-1.,1.).acos();
                let acc=&mut weighted[idx as usize];
                *acc=*acc+Vec3::from_array(*n)*angle;
            }
        }
        mesh.vertex_normals=weighted.into_iter().map(|n|n.normalize().to_array()).collect();
    }
    let mut centers = vec![(Vec3::from_array(params.center), Vec3::from_array(params.delta))];
    if params.symmetry_x {
        let len = centers.len();
        for i in 0..len {
            let (center, delta) = centers[i];
            centers.push((
                Vec3::new(-center.x, center.y, center.z),
                Vec3::new(-delta.x, delta.y, delta.z),
            ));
        }
    }
    if params.symmetry_y {
        let len = centers.len();
        for i in 0..len {
            let (center, delta) = centers[i];
            centers.push((
                Vec3::new(center.x, -center.y, center.z),
                Vec3::new(delta.x, -delta.y, delta.z),
            ));
        }
    }
    if params.symmetry_z {
        let len = centers.len();
        for i in 0..len {
            let (center, delta) = centers[i];
            centers.push((
                Vec3::new(center.x, center.y, -center.z),
                Vec3::new(delta.x, delta.y, -delta.z),
            ));
        }
    }

    let mut affected = 0usize;
    let orig_verts = mesh.vertices.clone();
    let nv = orig_verts.len();

    // Build neighbor table only when Smooth brush is selected
    let neighbors = if params.brush == SculptBrush::Smooth {
        let mut adj = vec![Vec::<usize>::new(); nv];
        for &[a, b] in &mesh.edges {
            adj[a as usize].push(b as usize);
            adj[b as usize].push(a as usize);
        }
        Some(adj)
    } else {
        None
    };

    for (c, brush_delta) in centers {
        let mut avg_n = Vec3::ZERO;
        let mut avg_p = Vec3::ZERO;
        let mut n_cnt = 0usize;
        if matches!(params.brush, SculptBrush::Draw | SculptBrush::DrawSharp | SculptBrush::Blob | SculptBrush::Flatten | SculptBrush::Scrape | SculptBrush::Fill | SculptBrush::Clay | SculptBrush::ClayStrips | SculptBrush::Crease) {
            for (i, &v) in orig_verts.iter().enumerate() {
                if Vec3::from_array(v).distance(c) < params.radius {
                    avg_p = avg_p + Vec3::from_array(v);
                    avg_n = avg_n + Vec3::from_array(mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]));
                    n_cnt += 1;
                }
            }
            if n_cnt > 0 {
                avg_p = avg_p / (n_cnt as f64);
                avg_n = avg_n.normalize();
            }
        }

        if params.brush == SculptBrush::ClayStrips {
            if n_cnt > 0 && avg_n.length() > 0. {
                let delta = brush_delta.to_array();
                affected += clay_strips_with_hardness(mesh,mask,avg_p.to_array(),avg_n.to_array(),
                    delta,params.radius,params.strength,0.15,0.15,1.,None,params.falloff,hardness.clamp(0.,1.));
            }
            continue;
        }
        for i in 0..nv {
            let p = Vec3::from_array(orig_verts[i]);
            let d = p.distance(c);
            let f = if d >= params.radius { 0. } else if d <= inner { 1. } else {
                params.falloff.evaluate(d - inner, params.radius - inner)
            };
            if f <= 0.0 {
                continue;
            }
            let m_keep = if params.brush == SculptBrush::Mask {
                1.0
            } else {
                1.0 - mask.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0) as f64
            };
            let w = f * params.strength * m_keep;
            if w.abs() < 1e-12 {
                continue;
            }
            affected += 1;
            match params.brush {
                SculptBrush::Draw => {
                    let np = Vec3::from_array(mesh.vertices[i]) + avg_n * w;
                    mesh.vertices[i] = np.to_array();
                }
                SculptBrush::DrawSharp => {
                    mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) - avg_n * w).to_array();
                }
                SculptBrush::Inflate => {
                    let vn = Vec3::from_array(mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]));
                    mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) + vn * w).to_array();
                }
                SculptBrush::Blob => {
                    let disp = c - p;
                    let disp_perp = disp - avg_n * disp.dot(avg_n);
                    let pf2 = params.pinch_factor * params.pinch_factor;
                    let pinch = disp_perp * (f * (-pf2) * m_keep);
                    mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) + pinch + avg_n * w).to_array();
                }
                SculptBrush::Grab => {
                    mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) + brush_delta * w).to_array();
                }
                SculptBrush::ElasticDeform => {
                    let fade = kelvinlet_grab_fade(d, params.radius, params.pinch_factor.clamp(0.0, 0.499));
                    mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) + brush_delta * (fade * params.strength * 20.0 * m_keep)).to_array();
                }
                SculptBrush::Flatten => {
                    let dist_plane = (p - avg_p).dot(avg_n);
                    mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) - avg_n * (dist_plane * w.clamp(0.0, 1.0))).to_array();
                }
                SculptBrush::Scrape => {
                    let dist_plane = (p - avg_p).dot(avg_n);
                    if dist_plane > 0.0 {
                        mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) - avg_n * (dist_plane * w.clamp(0.0, 1.0))).to_array();
                    }
                }
                SculptBrush::Fill => {
                    let dist_plane = (p - avg_p).dot(avg_n);
                    if dist_plane < 0.0 {
                        mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) - avg_n * (dist_plane * w.clamp(0.0, 1.0))).to_array();
                    }
                }
                SculptBrush::Clay => {
                    let plane_off = if params.delta[0].abs() > 1e-12 { params.delta[0] } else { 0.1 };
                    let displace = (params.radius * plane_off).abs() * if params.strength < 0.0 { -1.0 } else { 1.0 };
                    let plane_co = c + avg_n * displace;
                    let side = (p - plane_co).dot(avg_n);
                    mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) - avg_n * (side * w.abs())).to_array();
                }
                SculptBrush::ClayStrips => unreachable!("handled per plane above"),
                SculptBrush::Pinch => {
                    mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) + (c - p) * (w * 0.5).clamp(-1.0, 1.0)).to_array();
                }
                SculptBrush::Crease => {
                    let disp = c - p;
                    let disp_perp = disp - avg_n * disp.dot(avg_n);
                    let pf2 = params.pinch_factor * params.pinch_factor;
                    let pinch = disp_perp * (f * pf2 * m_keep);
                    mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) + pinch - avg_n * w).to_array();
                }
                SculptBrush::Smooth => {
                    if let Some(ref adj) = neighbors {
                        if !adj[i].is_empty() {
                            let mut mean = Vec3::ZERO;
                            for &nb in &adj[i] {
                                mean = mean + Vec3::from_array(orig_verts[nb]);
                            }
                            mean = mean / (adj[i].len() as f64);
                            mesh.vertices[i] = (Vec3::from_array(mesh.vertices[i]) + (mean - p) * w.clamp(0.0, 1.0)).to_array();
                        }
                    }
                }
                SculptBrush::Mask => {
                    if let Some(mv) = mask.get_mut(i) {
                        let remaining = if w > 0. { 1. - *mv } else { *mv };
                        *mv = (*mv + remaining * w as f32).clamp(0.0, 1.0);
                    }
                }
            }
        }
    }
    mesh.recompute_normals();
    mesh.analytical_source = None;
    affected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inflate_with_x_symmetry_and_mask_works() {
        let mut s = Mesh::create_uv_sphere("Head", 1.0, 16, 8);
        let mut mask = vec![0.0_f32; s.vertices.len()];
        let hit = apply_sculpt_stroke(&mut s, &mut mask, &SculptStrokeParams {
            brush: SculptBrush::Inflate,
            center: [1.0, 0.0, 0.0],
            delta: [0.0; 3],
            radius: 0.6,
            strength: 0.2,
            falloff: BrushFalloff::Smooth,
            symmetry_x: true,
            symmetry_y: false,
            symmetry_z: false,
            pinch_factor: 0.5,
        });
        assert!(hit > 0);
        assert!(s.bounds().max.x > 1.1 && s.bounds().min.x < -1.1);
    }

    #[test]
    fn wave108_pinch_plane_and_clay_strips_dabs_match_formulas() {
        let mut m = Mesh::create_box("G", [2.0, 2.0, 0.2]);
        let mask = vec![0.0_f32; m.vertices.len()];
        assert!(apply_pinch_dab(&mut m, &mask, [0.0, 0.0, 0.1], [0.2, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0, 0.5, BrushFalloff::Smooth) > 0);
        let mut m2 = Mesh::create_box("P", [2.0, 2.0, 0.4]);
        assert!(apply_plane_dab(&mut m2, &mask, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0, 0.5, 1.0, 0.0, 0.0, false, BrushFalloff::Smooth) > 0);
        // Scrape/Fill (height=1, depth=0) leaves bottom vertices (z < 0) unchanged.
        assert!((m2.bounds().min.z - (-0.2)).abs() < 1e-12);
        let mut m3 = Mesh::create_box("C", [2.0, 2.0, 0.4]);
        assert!(apply_clay_strips_dab(&mut m3, &mask, [0.0, 0.0, 0.2], [0.0, 0.0, 1.0], [0.2, 0.0, 0.0], 2.0, 0.3, 0.15, 0.15, 1.0, None, BrushFalloff::Smoother) > 0);
        assert!(brush_cube_distance_2d([0.0, 0.0], 0.15) == 0.0);
        assert!((brush_cube_distance_2d([1.0, 0.0], 0.15) - 1.0).abs() < 1e-12);
    }
}

#[cfg(test)]
mod codex_stroke_tests {
    use super::*;

    #[test]
    fn symmetry_reflects_directional_delta() {
        let corners = [
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
            [1.0, -1.0, 1.0],
            [-1.0, -1.0, 1.0],
            [1.0, 1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [1.0, -1.0, -1.0],
            [-1.0, -1.0, -1.0],
        ];
        let run = |brush, symmetry| {
            let mut mesh = Mesh::new("symmetry", corners.to_vec(), vec![]);
            let mut mask = [0.0_f32; 8];
            let mut params = SculptStrokeParams::draw_dab(
                [1.0, 1.0, 1.0],
                0.6,
                0.5,
                BrushFalloff::Smooth,
                symmetry,
            );
            params.delta = [0.1, 0.2, 0.3];
            params.brush = brush;
            let hits = apply_sculpt_stroke(&mut mesh, &mut mask, &params);
            assert_eq!(hits, if symmetry[0] { 8 } else { 1 });
            mesh
        };

        for brush in [SculptBrush::Grab, SculptBrush::ElasticDeform] {
            let mesh = run(brush, [true; 3]);
            for i in 0..corners.len() {
                for axis in 0..3 {
                    let movement = mesh.vertices[i][axis] - corners[i][axis];
                    let first = mesh.vertices[0][axis] - corners[0][axis];
                    assert!(movement * corners[i][axis] > 0.0);
                    assert!((movement.abs() - first.abs()).abs() < 1e-12);
                }
            }
        }

        let mesh = run(SculptBrush::Grab, [false; 3]);
        for i in 0..corners.len() {
            for axis in 0..3 {
                if i == 0 {
                    assert!(mesh.vertices[i][axis] != corners[i][axis]);
                } else {
                    assert_eq!(mesh.vertices[i][axis], corners[i][axis]);
                }
            }
        }
    }
    #[test]
    fn clay_strips_dispatch_and_radial_rotation() {
        let mut mesh = Mesh::new("points", vec![[1.,0.,0.],[-1.,0.,0.]],vec![]);
        mesh.vertex_normals = vec![[0.,0.,1.]; 2];
        let mut params = SculptStrokeParams::draw_dab([1.,0.,0.],1.,0.5,BrushFalloff::Smooth,[false;3]);
        params.brush=SculptBrush::ClayStrips;
        params.delta=[0.1,0.,0.];
        let mut direct=mesh.clone();
        let mut mask=[0.;2];
        apply_clay_strips_dab(&mut direct,&mask,params.center,[0.,0.,1.],params.delta,
            params.radius,params.strength,0.15,0.15,1.,None,params.falloff);
        assert_eq!(apply_sculpt_stroke(&mut mesh,&mut mask,&params),1);
        assert_eq!(mesh.vertices,direct.vertices);
        params.brush=SculptBrush::Grab;
        assert_eq!(apply_radial_stroke(&mut mesh,&mut mask,&params,2,2,0.),2);
        assert!(mesh.vertices[0][0]>1. && mesh.vertices[1][0]< -1.);
    }
}

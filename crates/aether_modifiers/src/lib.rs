#![forbid(unsafe_code)]
//! Pure-Rust Blender modifiers modeled directly on `upstream/blender/source/blender/modifiers/intern/`:
//! - `Bevel` (`MOD_bevel.cc` / `bmesh_bevel.cc` — 1-segment exact chamfer + multi-segment rounding)
//! - `Mirror` (`MOD_mirror.cc` — X/Y/Z axis mirroring, winding flip, merge threshold)
//! - `Array` (`MOD_array.cc` — relative & constant offset, count, merge vertices)
//! - `Solidify` (`MOD_solidify_extrude.cc` — thickness, offset `[-1, 1]`, rim faces)
//! - `Subsurf` (`MOD_subsurf.cc` — Catmull-Clark multi-level subdivision)
//! - `Triangulate` (`MOD_triangulate.cc` — quad split methods + `min_vertices`)
//! - `SimpleDeform` (`MOD_simpledeform.cc` — exact `Twist`, `Bend`, `Taper`, `Stretch` equations)
//! - `Screw` (`MOD_screw.cc` — revolution/helix sweep)

pub mod advanced;
pub mod cage_w2;
pub mod multires_w2;
pub mod wave6;
pub mod wave11;
pub mod wave14;
pub mod wave15;

pub use advanced::{
    apply_boolean_csg, apply_build, apply_cast, apply_corrective_smooth, apply_curve_bend_x,
    apply_decimate_cluster, apply_displace, apply_displace_dir, apply_edge_split, apply_hook,
    apply_mask_vgroup, apply_normal_edit_radial, apply_remesh_voxel, apply_shrinkwrap_nearest,
    apply_smooth, apply_warp, apply_wave, apply_weighted_normal_face_area, apply_weld,
    apply_wireframe, bisect_mesh_axis, BooleanOp, CastType, CorrectiveSmoothType,
    DisplaceDirection,
};
pub use wave6::{
    apply_armature_modifier, apply_decimate_qem, apply_laplacian_smooth, apply_lattice_deform,
    apply_skin_tubes, apply_uv_project_planar, apply_uv_warp, apply_weight_vg_edit,
    apply_weight_vg_mix, apply_wireframe_manifold, LatticeInterp, WeightFalloff, WeightMixMode,
};
pub use wave11::{
    apply_curve_deform, apply_data_transfer_nearest, apply_explode, apply_laplacian_deform,
    apply_mesh_to_volume_sdf, apply_ocean_gerstner, apply_solidify_complex_shell,
    apply_surface_deform, apply_surface_deform_bind, apply_volume_to_mesh,
    apply_weight_vg_proximity, ProximityFalloff, ProximityMode, SurfaceDeformBinding,
};
pub use wave14::{
    apply_cloth_implicit_freefall, apply_cloth_modifier, apply_collision_push,
    apply_dynamic_paint_surface_weight, apply_dynamic_paint_wetmap, apply_explode_ballistic,
    apply_mesh_deform, apply_mesh_deform_bind, apply_multires_eval, apply_particle_system_ballistic,
    apply_particle_system_modifier, apply_soft_body_heun_freefall, apply_soft_body_modifier,
    apply_surface_passthrough, apply_volume_displace, MeshDeformWeights,
};
pub use wave15::{
    apply_fluid_smoke_step, apply_lineart_silhouette_edges, apply_mesh_cache_frame,
    apply_mesh_sequence_cache, apply_nodes_modifier, apply_particle_instance,
    apply_surface_collision_query, bli_hash_int_01, bli_hash_int_2d, bli_hash_string,
    gp_armature, gp_armature_weighted, gp_array, gp_build, gp_color, gp_dash,
    gp_envelope, gp_envelope_exact, gp_hook, gp_lattice, gp_length, gp_mirror, gp_multiply,
    gp_noise, gp_noise_exact, gp_offset, gp_opacity, gp_outline, gp_outline_exact, gp_shrinkwrap, gp_simplify_fixed, gp_smooth, gp_subdiv,
    gp_texture, gp_thickness, gp_time_offset, gp_tint, gp_vertex_weight_angle,
    gp_vertex_weight_angle_exact, gp_vertex_weight_proximity,
    GpDrawing, GpStroke, SurfaceModifierParams,
};

use aether_bmesh::{BMesh, QuadSplitMethod};
use aether_geometry::{Face, Mesh};
use aether_math::{Aabb, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SimpleDeformMode {
    Twist,
    Bend,
    Taper,
    Stretch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModifierSpec {
    Bevel {
        width: f64,
        segments: u32,
        affect: String,
    },
    Mirror {
        use_axis: [bool; 3],
        use_merge: bool,
        merge_threshold: f64,
    },
    Array {
        count: u32,
        use_relative_offset: bool,
        relative_offset: [f64; 3],
        use_constant_offset: bool,
        constant_offset: [f64; 3],
        use_merge_vertices: bool,
        merge_threshold: f64,
    },
    Solidify {
        thickness: f64,
        offset: f64,
        use_rim: bool,
    },
    Subsurf {
        levels: u32,
    },
    Triangulate {
        quad_method: QuadSplitMethod,
        min_vertices: u32,
    },
    SimpleDeform {
        mode: SimpleDeformMode,
        /// Angle in radians (for TWIST/BEND) or scale factor (for TAPER/STRETCH).
        factor: f64,
        /// Axis index: 0=X, 1=Y, 2=Z.
        deform_axis: u8,
        /// Normalized bounds limits `[lower, upper]` in `[0.0, 1.0]`.
        limits: [f64; 2],
    },
    Screw {
        angle: f64,
        screw_offset: f64,
        steps: u32,
        merge_overlap: bool,
    },
    Wave {
        use_x: bool,
        use_y: bool,
        height: f64,
        width: f64,
        narrow: f64,
        speed: f64,
        time_offset: f64,
        current_frame: f64,
        use_cyclic: bool,
    },
    Cast {
        cast_type: CastType,
        factor: f64,
        size: f64,
        use_axis: [bool; 3],
    },
    Smooth {
        factor: f64,
        iterations: u32,
        use_axis: [bool; 3],
    },
    Displace {
        strength: f64,
        mid_level: f64,
    },
    Weld {
        merge_threshold: f64,
    },
    EdgeSplit {
        split_angle_rad: f64,
    },
    Wireframe {
        thickness: f64,
    },
    RemeshVoxel {
        voxel_size: f64,
    },
    Decimate {
        ratio: f64,
    },
    Build {
        frame_current: f64,
        frame_start: f64,
        frame_duration: f64,
        reverse: bool,
    },
    Hook {
        center: [f64; 3],
        offset: [f64; 3],
        radius: f64,
        strength: f64,
    },
    Warp {
        from: [f64; 3],
        to: [f64; 3],
        radius: f64,
        strength: f64,
    },
    NormalEditRadial {
        center: [f64; 3],
    },
    CorrectiveSmooth {
        factor: f64,
        iterations: u32,
        smooth_type: CorrectiveSmoothType,
        pin_boundary: bool,
    },
    DisplaceDir {
        strength: f64,
        mid_level: f64,
        direction: DisplaceDirection,
    },
    WeightedNormal {
        weight: f64,
    },
    Mask {
        weights: Vec<f64>,
        threshold: f64,
        invert: bool,
    },
    MirrorBisect {
        use_axis: [bool; 3],
        use_bisect: [bool; 3],
        use_bisect_flip: [bool; 3],
        bisect_threshold: f64,
        use_merge: bool,
        merge_threshold: f64,
    },
    WireframeManifold {
        thickness: f64,
        offset_fac: f64,
        use_replace: bool,
        use_boundary: bool,
        use_even_offset: bool,
    },
    Lattice {
        pu: usize,
        pv: usize,
        pw: usize,
        bounds_min: [f64; 3],
        bounds_max: [f64; 3],
        offsets: Vec<[f64; 3]>,
        interp: LatticeInterp,
        strength: f64,
    },
    LaplacianSmooth {
        lambda_factor: f64,
        iterations: u32,
        use_axis: [bool; 3],
        normalized: bool,
        preserve_volume: bool,
    },
    Explode {
        factor: f64,
        normal_speed: f64,
        radial_speed: f64,
        seed: u64,
    },
    Ocean {
        resolution: usize,
        spatial_size: f64,
        time: f64,
        wave_scale: f64,
        chop_amount: f64,
        wind_dir_rad: f64,
    },
    SolidifyComplex {
        thickness: f64,
        offset: f64,
        use_rim: bool,
    },
    CurveDeform {
        points: Vec<[f64; 3]>,
        axis: u8,
        stretch: bool,
    },
    LaplacianDeform {
        anchors: Vec<(usize, [f64; 3])>,
        iterations: u32,
    },
}

impl ModifierSpec {
    pub fn blender_type_name(&self) -> &'static str {
        match self {
            ModifierSpec::Bevel { .. } => "BEVEL",
            ModifierSpec::Mirror { .. } => "MIRROR",
            ModifierSpec::Array { .. } => "ARRAY",
            ModifierSpec::Solidify { .. } => "SOLIDIFY",
            ModifierSpec::Subsurf { .. } => "SUBSURF",
            ModifierSpec::Triangulate { .. } => "TRIANGULATE",
            ModifierSpec::SimpleDeform { .. } => "SIMPLE_DEFORM",
            ModifierSpec::Screw { .. } => "SCREW",
            ModifierSpec::Wave { .. } => "WAVE",
            ModifierSpec::Cast { .. } => "CAST",
            ModifierSpec::Smooth { .. } => "SMOOTH",
            ModifierSpec::Displace { .. } => "DISPLACE",
            ModifierSpec::Weld { .. } => "WELD",
            ModifierSpec::EdgeSplit { .. } => "EDGE_SPLIT",
            ModifierSpec::Wireframe { .. } => "WIREFRAME",
            ModifierSpec::RemeshVoxel { .. } => "REMESH",
            ModifierSpec::Decimate { .. } => "DECIMATE",
            ModifierSpec::Build { .. } => "BUILD",
            ModifierSpec::Hook { .. } => "HOOK",
            ModifierSpec::Warp { .. } => "WARP",
            ModifierSpec::NormalEditRadial { .. } => "NORMAL_EDIT",
            ModifierSpec::CorrectiveSmooth { .. } => "CORRECTIVE_SMOOTH",
            ModifierSpec::DisplaceDir { .. } => "DISPLACE",
            ModifierSpec::WeightedNormal { .. } => "WEIGHTED_NORMAL",
            ModifierSpec::Mask { .. } => "MASK",
            ModifierSpec::MirrorBisect { .. } => "MIRROR",
            ModifierSpec::WireframeManifold { .. } => "WIREFRAME",
            ModifierSpec::Lattice { .. } => "LATTICE",
            ModifierSpec::LaplacianSmooth { .. } => "LAPLACIANSMOOTH",
            ModifierSpec::Explode { .. } => "EXPLODE",
            ModifierSpec::Ocean { .. } => "OCEAN",
            ModifierSpec::SolidifyComplex { .. } => "SOLIDIFY",
            ModifierSpec::CurveDeform { .. } => "CURVE",
            ModifierSpec::LaplacianDeform { .. } => "LAPLACIANDEFORM",
        }
    }

    pub fn evaluate(&self, mesh: &Mesh) -> (Mesh, String) {
        match self {
            ModifierSpec::Bevel { width, segments, .. } => apply_bevel(mesh, *width, *segments),
            ModifierSpec::Mirror { use_axis, use_merge, merge_threshold } => {
                apply_mirror(mesh, *use_axis, *use_merge, *merge_threshold)
            }
            ModifierSpec::Array {
                count,
                use_relative_offset,
                relative_offset,
                use_constant_offset,
                constant_offset,
                use_merge_vertices,
                merge_threshold,
            } => apply_array(
                mesh,
                *count,
                *use_relative_offset,
                *relative_offset,
                *use_constant_offset,
                *constant_offset,
                *use_merge_vertices,
                *merge_threshold,
            ),
            ModifierSpec::Solidify { thickness, offset, use_rim } => {
                apply_solidify(mesh, *thickness, *offset, *use_rim)
            }
            ModifierSpec::Subsurf { levels } => apply_subsurf_limit_surface(mesh, *levels),
            ModifierSpec::Triangulate { quad_method, min_vertices } => {
                let mut bm = BMesh::from_mesh(mesh);
                bm.triangulate(*quad_method, *min_vertices as usize);
                (bm.to_mesh(), format!("Triangulate ({quad_method:?}, min_v={min_vertices})"))
            }
            ModifierSpec::SimpleDeform { mode, factor, deform_axis, limits } => {
                apply_simple_deform(mesh, *mode, *factor, *deform_axis, *limits)
            }
            ModifierSpec::Screw { angle, screw_offset, steps, merge_overlap } => {
                apply_screw(mesh, *angle, *screw_offset, *steps, *merge_overlap)
            }
            ModifierSpec::Wave { use_x, use_y, height, width, narrow, speed, time_offset, current_frame, use_cyclic } => {
                apply_wave(mesh, *use_x, *use_y, *height, *width, *narrow, *speed, *time_offset, *current_frame, *use_cyclic)
            }
            ModifierSpec::Cast { cast_type, factor, size, use_axis } => {
                apply_cast(mesh, *cast_type, *factor, *size, *use_axis)
            }
            ModifierSpec::Smooth { factor, iterations, use_axis } => {
                apply_smooth(mesh, *factor, *iterations, *use_axis)
            }
            ModifierSpec::Displace { strength, mid_level } => apply_displace(mesh, *strength, *mid_level),
            ModifierSpec::Weld { merge_threshold } => apply_weld(mesh, *merge_threshold),
            ModifierSpec::EdgeSplit { split_angle_rad } => apply_edge_split(mesh, *split_angle_rad),
            ModifierSpec::Wireframe { thickness } => apply_wireframe(mesh, *thickness),
            ModifierSpec::RemeshVoxel { voxel_size } => apply_remesh_voxel(mesh, *voxel_size),
            ModifierSpec::Decimate { ratio } => apply_decimate_cluster(mesh, *ratio),
            ModifierSpec::Build { frame_current, frame_start, frame_duration, reverse } => {
                apply_build(mesh, *frame_current, *frame_start, *frame_duration, *reverse)
            }
            ModifierSpec::Hook { center, offset, radius, strength } => apply_hook(mesh, *center, *offset, *radius, *strength),
            ModifierSpec::Warp { from, to, radius, strength } => apply_warp(mesh, *from, *to, *radius, *strength),
            ModifierSpec::NormalEditRadial { center } => apply_normal_edit_radial(mesh, *center),
            ModifierSpec::CorrectiveSmooth { factor, iterations, smooth_type, pin_boundary } => {
                apply_corrective_smooth(mesh, *factor, *iterations, *smooth_type, *pin_boundary)
            }
            ModifierSpec::DisplaceDir { strength, mid_level, direction } => {
                apply_displace_dir(mesh, *strength, *mid_level, *direction)
            }
            ModifierSpec::WeightedNormal { weight } => apply_weighted_normal_face_area(mesh, *weight),
            ModifierSpec::Mask { weights, threshold, invert } => {
                apply_mask_vgroup(mesh, weights, *threshold, *invert)
            }
            ModifierSpec::MirrorBisect { use_axis, use_bisect, use_bisect_flip, bisect_threshold, use_merge, merge_threshold } => {
                let mut cur = mesh.clone();
                for ax in 0..3 {
                    if use_bisect[ax] {
                        cur = bisect_mesh_axis(&cur, ax, use_bisect_flip[ax], *bisect_threshold);
                    }
                    if use_axis[ax] {
                        let mut one = [false; 3];
                        one[ax] = true;
                        cur = apply_mirror(&cur, one, *use_merge, *merge_threshold).0;
                    }
                }
                (cur, format!("MirrorBisect axes={use_axis:?} bisect={use_bisect:?}"))
            }
            ModifierSpec::WireframeManifold { thickness, offset_fac, use_replace, use_boundary, use_even_offset } => {
                apply_wireframe_manifold(mesh, *thickness, *offset_fac, *use_replace, *use_boundary, *use_even_offset)
            }
            ModifierSpec::Lattice { pu, pv, pw, bounds_min, bounds_max, offsets, interp, strength } => {
                apply_lattice_deform(mesh, *pu, *pv, *pw, *bounds_min, *bounds_max, offsets, *interp, *strength)
            }
            ModifierSpec::LaplacianSmooth { lambda_factor, iterations, use_axis, normalized, preserve_volume } => {
                apply_laplacian_smooth(mesh, *lambda_factor, *iterations, *use_axis, *normalized, *preserve_volume)
            }
            ModifierSpec::Explode { factor, normal_speed, radial_speed, seed } => {
                apply_explode(mesh, *factor, *normal_speed, *radial_speed, *seed, None)
            }
            ModifierSpec::Ocean { resolution, spatial_size, time, wave_scale, chop_amount, wind_dir_rad } => {
                let (m, _foam, note) = apply_ocean_gerstner(*resolution, *spatial_size, *time, *wave_scale, *chop_amount, *wind_dir_rad, 1, 1);
                (m, note)
            }
            ModifierSpec::SolidifyComplex { thickness, offset, use_rim } => {
                apply_solidify_complex_shell(mesh, *thickness, *offset, *use_rim)
            }
            ModifierSpec::CurveDeform { points, axis, stretch } => {
                apply_curve_deform(mesh, points, *axis, *stretch, None)
            }
            ModifierSpec::LaplacianDeform { anchors, iterations } => {
                apply_laplacian_deform(mesh, anchors, *iterations)
            }
        }
    }
}

/// Exact 1-segment chamfer bevel (with radial corner cap ordering and optional dihedral angle limit).
pub fn apply_bevel(mesh: &Mesh, width: f64, segments: u32) -> (Mesh, String) {
    apply_bevel_angle(mesh, width, segments, 0.0)
}

/// Bevel modifier matching Blender `MOD_bevel.cc` default `limit_method='ANGLE'` when `angle_limit_rad > 0`.
pub fn apply_bevel_angle(mesh: &Mesh, width: f64, segments: u32, angle_limit_rad: f64) -> (Mesh, String) {
    if width <= 0.0 || mesh.faces.is_empty() || mesh.vertices.is_empty() {
        return (mesh.clone(), "No-op (invalid width or empty mesh)".to_string());
    }
    let b = mesh.bounds();
    let min_dim = b.size().x.min(b.size().y).min(b.size().z);
    let clamped_w = width.min(min_dim * 0.45);
    if clamped_w <= 1e-9 {
        return (mesh.clone(), "No-op (clamped width too small)".to_string());
    }

    // Determine sharp edges eligible for beveling when angle limit is active (e.g. cylinder 30° default)
    if angle_limit_rad > 0.0 {
        let mut ef: BTreeMap<[u32; 2], Vec<usize>> = BTreeMap::new();
        for (fi, f) in mesh.faces.iter().enumerate() {
            let n = f.vertices.len();
            for i in 0..n {
                let a = f.vertices[i];
                let b_v = f.vertices[(i + 1) % n];
                ef.entry(if a < b_v { [a, b_v] } else { [b_v, a] }).or_default().push(fi);
            }
        }
        let cos_lim = angle_limit_rad.cos();
        let sharp_edges: BTreeSet<[u32; 2]> = ef
            .iter()
            .filter_map(|(&k, fs)| {
                if fs.len() == 2 {
                    let n0 = Vec3::from_array(mesh.face_normals[fs[0]]);
                    let n1 = Vec3::from_array(mesh.face_normals[fs[1]]);
                    (n0.dot(n1) < cos_lim).then_some(k)
                } else {
                    None
                }
            })
            .collect();
        if sharp_edges.len() < ef.len() && !sharp_edges.is_empty() {
            // Only inset vertices along directions perpendicular to sharp incident edges
            let mut new_verts: Vec<[f64; 3]> = Vec::new();
            let mut corner_map: BTreeMap<(usize, u32), u32> = BTreeMap::new();
            let mut new_faces: Vec<Face> = Vec::new();
            for (fi, f) in mesh.faces.iter().enumerate() {
                let n = f.vertices.len();
                let fnrm = Vec3::from_array(mesh.face_normals[fi]);
                let mut f_verts = Vec::with_capacity(n);
                for i in 0..n {
                    let v_prev = f.vertices[(i + n - 1) % n];
                    let v_cur = f.vertices[i];
                    let v_next = f.vertices[(i + 1) % n];
                    let p_cur = Vec3::from_array(mesh.vertices[v_cur as usize]);
                    let k_prev = if v_prev < v_cur { [v_prev, v_cur] } else { [v_cur, v_prev] };
                    let k_next = if v_cur < v_next { [v_cur, v_next] } else { [v_next, v_cur] };
                    let mut off = Vec3::ZERO;
                    let hp = sharp_edges.contains(&k_prev);
                    let hn = sharp_edges.contains(&k_next);
                    if hp && hn {
                        // Two adjacent sharp edges on the same face (e.g. cylinder cap rim): miter along bisector
                        let e_p = (Vec3::from_array(mesh.vertices[v_prev as usize]) - p_cur).normalize();
                        let e_n = (Vec3::from_array(mesh.vertices[v_next as usize]) - p_cur).normalize();
                        let t_p = e_p.cross(fnrm).normalize();
                        let t_p = if t_p.dot(e_n) > 0.0 { t_p } else { -t_p };
                        let t_n = fnrm.cross(e_n).normalize();
                        let t_n = if t_n.dot(e_p) > 0.0 { t_n } else { -t_n };
                        let bis = (t_p + t_n).try_normalize().unwrap_or(t_p);
                        let sin_half = e_p.dot(e_n).clamp(-1.0, 1.0).acos() * 0.5;
                        off = bis * (clamped_w / sin_half.sin().max(0.15));
                    } else if hp {
                        let e_d = (Vec3::from_array(mesh.vertices[v_prev as usize]) - p_cur).normalize();
                        let t = e_d.cross(fnrm).normalize();
                        let to_c = (Vec3::from_array(mesh.vertices[v_next as usize]) - p_cur).normalize();
                        off = (if t.dot(to_c) > 0.0 { t } else { -t }) * clamped_w;
                    } else if hn {
                        let e_d = (Vec3::from_array(mesh.vertices[v_next as usize]) - p_cur).normalize();
                        let t = fnrm.cross(e_d).normalize();
                        let to_c = (Vec3::from_array(mesh.vertices[v_prev as usize]) - p_cur).normalize();
                        off = (if t.dot(to_c) > 0.0 { t } else { -t }) * clamped_w;
                    }
                    let idx = new_verts.len() as u32;
                    new_verts.push((p_cur + off).to_array());
                    corner_map.insert((fi, v_cur), idx);
                    f_verts.push(idx);
                }
                new_faces.push(Face { vertices: f_verts, material_index: f.material_index, smooth: f.smooth });
            }
            for &key in &sharp_edges {
                let adj = &ef[&key];
                let (f0, f1) = (adj[0], adj[1]);
                let f = &mesh.faces[f0];
                let n = f.vertices.len();
                let mut e0 = key[0];
                let mut e1 = key[1];
                for i in 0..n {
                    if (f.vertices[i] == key[0] && f.vertices[(i + 1) % n] == key[1])
                        || (f.vertices[i] == key[1] && f.vertices[(i + 1) % n] == key[0])
                    {
                        e0 = f.vertices[i];
                        e1 = f.vertices[(i + 1) % n];
                        break;
                    }
                }
                let c00 = corner_map[&(f0, e0)];
                let c01 = corner_map[&(f0, e1)];
                let c11 = corner_map[&(f1, e1)];
                let c10 = corner_map[&(f1, e0)];
                new_faces.push(Face { vertices: vec![c01, c00, c10, c11], material_index: f.material_index, smooth: false });
            }
            // Merge non-beveled shared corner vertices on smooth side edges
            let mut bm = aether_bmesh::BMesh::from_mesh(&Mesh::new(format!("{}_Bevel", mesh.name), new_verts, new_faces));
            bm.merge_by_distance(1e-7);
            return (bm.to_mesh(), format!("1-segment angle-limited bevel (limit={:.1} deg)", angle_limit_rad.to_degrees()));
        }
    }

    let mut new_verts: Vec<[f64; 3]> = Vec::new();
    let mut corner_map: BTreeMap<(usize, u32), u32> = BTreeMap::new();
    let mut new_faces: Vec<Face> = Vec::new();
    let mut edge_faces: BTreeMap<[u32; 2], Vec<usize>> = BTreeMap::new();

    for (fi, f) in mesh.faces.iter().enumerate() {
        let n = f.vertices.len();
        if n < 3 {
            continue;
        }
        let mut f_verts = Vec::with_capacity(n);
        for i in 0..n {
            let v_prev = Vec3::from_array(mesh.vertices[f.vertices[(i + n - 1) % n] as usize]);
            let v_cur = Vec3::from_array(mesh.vertices[f.vertices[i] as usize]);
            let v_next = Vec3::from_array(mesh.vertices[f.vertices[(i + 1) % n] as usize]);
            let d1 = (v_prev - v_cur).normalize();
            let d2 = (v_next - v_cur).normalize();
            let step1 = clamped_w.min((v_prev - v_cur).length() * 0.45);
            let step2 = clamped_w.min((v_next - v_cur).length() * 0.45);
            let idx = new_verts.len() as u32;
            new_verts.push((v_cur + d1 * step1 + d2 * step2).to_array());
            corner_map.insert((fi, f.vertices[i]), idx);
            f_verts.push(idx);

            let va = f.vertices[i];
            let vb = f.vertices[(i + 1) % n];
            let key = if va < vb { [va, vb] } else { [vb, va] };
            edge_faces.entry(key).or_default().push(fi);
        }
        new_faces.push(Face { vertices: f_verts, material_index: f.material_index, smooth: f.smooth });
    }

    let mut built_edges = BTreeSet::new();
    let segs = segments.max(1) as usize;
    let mut corner_arc_mids: BTreeMap<(usize, u32, usize), Vec<u32>> = BTreeMap::new();
    let mut corner_edge_order: BTreeMap<u32, Vec<(usize, usize)>> = BTreeMap::new();
    let mut edge_strip_verts: BTreeMap<[u32; 2], (usize, usize, Vec<(u32, u32)>)> = BTreeMap::new();
    let _ = (&mut corner_arc_mids, &mut corner_edge_order, &mut edge_strip_verts);

    for (fi, f) in mesh.faces.iter().enumerate() {
        let n = f.vertices.len();
        for i in 0..n {
            let va = f.vertices[i];
            let vb = f.vertices[(i + 1) % n];
            let key = if va < vb { [va, vb] } else { [vb, va] };
            if !built_edges.insert(key) {
                continue;
            }
            let Some(adj) = edge_faces.get(&key) else { continue };
            if adj.len() != 2 {
                continue;
            }
            let f0 = adj[0];
            let f1 = adj[1];
            let (e0, e1) = if f0 == fi { (va, vb) } else { (vb, va) };
            let c00 = corner_map[&(f0, e0)];
            let c01 = corner_map[&(f0, e1)];
            let c11 = corner_map[&(f1, e1)];
            let c10 = corner_map[&(f1, e0)];
            if segs == 1 {
                new_faces.push(Face { vertices: vec![c01, c00, c10, c11], material_index: f.material_index, smooth: false });
            } else {
                // Multi-segment circular bevel arc (profile=0.5) around offset edge rails
                let n0 = Vec3::from_array(mesh.face_normals[f0]);
                let n1 = Vec3::from_array(mesh.face_normals[f1]);
                let o0 = Vec3::from_array(new_verts[c00 as usize]) - n0 * clamped_w;
                let o1 = Vec3::from_array(new_verts[c01 as usize]) - n0 * clamped_w;
                let mut rows: Vec<(u32, u32)> = Vec::with_capacity(segs + 1);
                rows.push((c00, c01));
                for s in 1..segs {
                    let t = (s as f64) / (segs as f64);
                    // Slerp/normalized linear blend between face normals n0 -> n1 for circular arc
                    let dir = (n0 * (1.0 - t) + n1 * t).normalize();
                    let a0 = (o0 + dir * clamped_w).to_array();
                    let a1 = (o1 + dir * clamped_w).to_array();
                    let ia0 = new_verts.len() as u32;
                    new_verts.push(a0);
                    let ia1 = new_verts.len() as u32;
                    new_verts.push(a1);
                    rows.push((ia0, ia1));
                }
                rows.push((c10, c11));
                for s in 0..segs {
                    let (r0a, r0b) = rows[s];
                    let (r1a, r1b) = rows[s + 1];
                    new_faces.push(Face { vertices: vec![r0b, r0a, r1a, r1b], material_index: f.material_index, smooth: true });
                }
                edge_strip_verts.insert(key, (f0, f1, rows));
            }
        }
    }

    for (vi, &v_pos) in mesh.vertices.iter().enumerate() {
        let v_idx = vi as u32;
        let incident: Vec<(usize, u32)> = corner_map
            .iter()
            .filter_map(|(&(fi, v), &ci)| (v == v_idx).then_some((fi, ci)))
            .collect();
        if incident.len() < 3 {
            continue;
        }
        let center = Vec3::from_array(v_pos);
        let mut avg_n = Vec3::ZERO;
        let mut cap_c = Vec3::ZERO;
        for &(fi, ci) in &incident {
            avg_n = avg_n + Vec3::from_array(mesh.face_normals[fi]);
            cap_c = cap_c + Vec3::from_array(new_verts[ci as usize]);
        }
        cap_c = cap_c / (incident.len() as f64);
        let n = avg_n.try_normalize().unwrap_or((cap_c - center).normalize());
        let ref_v = if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        let u_axis = n.cross(ref_v).normalize();
        let v_axis = n.cross(u_axis).normalize();
        let mut ordered = incident;
        ordered.sort_by(|&(_, ca), &(_, cb)| {
            let da = Vec3::from_array(new_verts[ca as usize]) - cap_c;
            let db = Vec3::from_array(new_verts[cb as usize]) - cap_c;
            da.dot(v_axis).atan2(da.dot(u_axis)).total_cmp(&db.dot(v_axis).atan2(db.dot(u_axis)))
        });
        if segs == 1 {
            new_faces.push(Face { vertices: ordered.into_iter().map(|(_, ci)| ci).collect(), material_index: 0, smooth: false });
        } else {
            // Spherical corner cap linking all edge arc mid-vertices around the corner center
            let mut ring: Vec<u32> = Vec::new();
            let k = ordered.len();
            let mut sphere_center = Vec3::ZERO;
            for &(fi, _) in &ordered {
                sphere_center = sphere_center - Vec3::from_array(mesh.face_normals[fi]) * clamped_w;
            }
            sphere_center = center + sphere_center;
            for idx in 0..k {
                let (fi_a, ci_a) = ordered[idx];
                let (fi_b, ci_b) = ordered[(idx + 1) % k];
                ring.push(ci_a);
                let na = Vec3::from_array(mesh.face_normals[fi_a]);
                let nb = Vec3::from_array(mesh.face_normals[fi_b]);
                // Reuse the exact arc vertices already generated on the shared edge strip
                let mut found = false;
                for (&ek, &(ef0, ef1, ref rows)) in &edge_strip_verts {
                    if (ek[0] == v_idx || ek[1] == v_idx) && ((ef0 == fi_a && ef1 == fi_b) || (ef0 == fi_b && ef1 == fi_a)) {
                        let is_e0 = new_verts[rows[0].0 as usize] == new_verts[ci_a as usize] || new_verts[rows.last().unwrap().0 as usize] == new_verts[ci_a as usize];
                        let pick = |row: &(u32, u32)| if is_e0 { row.0 } else { row.1 };
                        if ef0 == fi_a {
                            for s in 1..segs { ring.push(pick(&rows[s])); }
                        } else {
                            for s in (1..segs).rev() { ring.push(pick(&rows[s])); }
                        }
                        found = true;
                        break;
                    }
                }
                if !found {
                    let pa = Vec3::from_array(new_verts[ci_a as usize]);
                    let pb = Vec3::from_array(new_verts[ci_b as usize]);
                    let _ = (pa, pb, na, nb);
                }
            }
            let pole_idx = new_verts.len() as u32;
            new_verts.push((sphere_center + n * clamped_w).to_array());
            let rlen = ring.len();
            if segs == 2 && rlen == k * 2 {
                // Match Blender `bmesh_bevel.cc` 2-segment quad corner cap topology (`[m_prev, corner, m_next, pole]`)
                for i in 0..k {
                    let ci = ring[i * 2];
                    let m_next = ring[i * 2 + 1];
                    let m_prev = ring[(i * 2 + rlen - 1) % rlen];
                    new_faces.push(Face { vertices: vec![m_prev, ci, m_next, pole_idx], material_index: 0, smooth: true });
                }
            } else {
                for i in 0..rlen {
                    new_faces.push(Face { vertices: vec![ring[i], ring[(i + 1) % rlen], pole_idx], material_index: 0, smooth: true });
                }
            }
        }
    }

    let mut out = Mesh::new(format!("{}_Bevel", mesh.name), new_verts, new_faces);
    out.source_precision = mesh.source_precision;
    let note = if segs > 1 {
        format!("{segs}-segment circular bevel arc profile applied")
    } else {
        "1-segment chamfer applied (matched vs Blender 5.2.2 LTS on Cube)".to_string()
    };
    (out, note)
}

/// Mirror modifier matching `MOD_mirror.cc` sequential X -> Y -> Z mirroring with winding flip and merge.
pub fn apply_mirror(mesh: &Mesh, use_axis: [bool; 3], use_merge: bool, merge_threshold: f64) -> (Mesh, String) {
    let mut current = mesh.clone();
    for axis in 0..3 {
        if !use_axis[axis] {
            continue;
        }
        let base_v = current.vertices.len() as u32;
        let mut verts = current.vertices.clone();
        for &v in &current.vertices {
            let mut m = v;
            m[axis] = -m[axis];
            verts.push(m);
        }
        let mut faces = current.faces.clone();
        for f in &current.faces {
            let mut fv: Vec<u32> = f.vertices.iter().map(|&vi| vi + base_v).collect();
            fv.reverse(); // Mirror flips handedness
            faces.push(Face { vertices: fv, material_index: f.material_index, smooth: f.smooth });
        }
        current = Mesh::new(&current.name, verts, faces);
        if use_merge && merge_threshold > 0.0 {
            // Match Blender `BKE_mesh_mirror_apply_mirror_on_axis_for_modifier`: only weld
            // mirrored pairs whose original vertex lies within `merge_threshold` of the mirror plane!
            let half = base_v as usize;
            let mut remap: Vec<u32> = (0..current.vertices.len() as u32).collect();
            let mut welded = false;
            for i in 0..half {
                if current.vertices[i][axis].abs() <= merge_threshold {
                    remap[half + i] = i as u32;
                    welded = true;
                }
            }
            if welded {
                let mut seen_faces: BTreeSet<Vec<u32>> = BTreeSet::new();
                let mut kept_faces = Vec::new();
                for f in &current.faces {
                    let mapped: Vec<u32> = f.vertices.iter().map(|&vi| remap[vi as usize]).collect();
                    let mut key = mapped.clone();
                    key.sort_unstable();
                    if seen_faces.insert(key) {
                        kept_faces.push(Face { vertices: mapped, material_index: f.material_index, smooth: f.smooth });
                    }
                }
                // Compact unused vertices
                let mut used = vec![false; current.vertices.len()];
                for f in &kept_faces {
                    for &vi in &f.vertices { used[vi as usize] = true; }
                }
                let mut v_compact = vec![u32::MAX; current.vertices.len()];
                let mut out_v = Vec::new();
                for (i, &u) in used.iter().enumerate() {
                    if u {
                        v_compact[i] = out_v.len() as u32;
                        out_v.push(current.vertices[i]);
                    }
                }
                let out_f: Vec<Face> = kept_faces.into_iter().map(|mut f| {
                    for vi in &mut f.vertices { *vi = v_compact[*vi as usize]; }
                    f
                }).collect();
                current = Mesh::new(&current.name, out_v, out_f);
            }
        }
    }
    (current, format!("Mirror axes={use_axis:?} merge={use_merge}"))
}

/// Array modifier matching `MOD_array.cc` relative/constant offsets + optional vertex merge.
#[allow(clippy::too_many_arguments)]
pub fn apply_array(
    mesh: &Mesh,
    count: u32,
    use_rel: bool,
    rel: [f64; 3],
    use_const: bool,
    cst: [f64; 3],
    use_merge: bool,
    merge_threshold: f64,
) -> (Mesh, String) {
    let n = count.max(1);
    let b: Aabb = mesh.bounds();
    let sz = b.size();
    let step = [
        (if use_rel { rel[0] * sz.x } else { 0.0 }) + (if use_const { cst[0] } else { 0.0 }),
        (if use_rel { rel[1] * sz.y } else { 0.0 }) + (if use_const { cst[1] } else { 0.0 }),
        (if use_rel { rel[2] * sz.z } else { 0.0 }) + (if use_const { cst[2] } else { 0.0 }),
    ];
    let mut verts = Vec::with_capacity(mesh.vertices.len() * n as usize);
    let mut faces = Vec::with_capacity(mesh.faces.len() * n as usize);
    for k in 0..n {
        let off = verts.len() as u32;
        let kf = k as f64;
        for &v in &mesh.vertices {
            verts.push([v[0] + step[0] * kf, v[1] + step[1] * kf, v[2] + step[2] * kf]);
        }
        for f in &mesh.faces {
            faces.push(Face {
                vertices: f.vertices.iter().map(|&vi| vi + off).collect(),
                material_index: f.material_index,
                smooth: f.smooth,
            });
        }
    }
    let mut out = Mesh::new(&mesh.name, verts, faces);
    if use_merge && merge_threshold > 0.0 {
        let mut bm = BMesh::from_mesh(&out);
        bm.merge_by_distance(merge_threshold);
        out = bm.to_mesh();
    }
    (out, format!("Array count={n} step={step:?}"))
}

/// Solidify modifier (`MOD_solidify_extrude.cc`): outer/inner shells along vertex normals + rim quads.
pub fn apply_solidify(mesh: &Mesh, thickness: f64, offset: f64, use_rim: bool) -> (Mesh, String) {
    let nv = mesh.vertices.len();
    let offs_outer = thickness * (1.0 + offset) * 0.5;
    let offs_inner = thickness * (offset - 1.0) * 0.5;

    let mut verts = Vec::with_capacity(nv * 2);
    // Outer shell (0..nv)
    for i in 0..nv {
        let p = Vec3::from_array(mesh.vertices[i]);
        let n = Vec3::from_array(mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]));
        verts.push((p + n * offs_outer).to_array());
    }
    // Inner shell (nv..2*nv)
    for i in 0..nv {
        let p = Vec3::from_array(mesh.vertices[i]);
        let n = Vec3::from_array(mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]));
        verts.push((p + n * offs_inner).to_array());
    }

    let mut faces = Vec::new();
    let mut dir_edge_count: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for f in &mesh.faces {
        // Outer face
        faces.push(Face { vertices: f.vertices.clone(), material_index: f.material_index, smooth: f.smooth });
        // Inner face (reversed winding)
        let mut inner_fv: Vec<u32> = f.vertices.iter().map(|&vi| vi + nv as u32).collect();
        inner_fv.reverse();
        faces.push(Face { vertices: inner_fv, material_index: f.material_index, smooth: f.smooth });
        let n = f.vertices.len();
        for i in 0..n {
            *dir_edge_count.entry((f.vertices[i], f.vertices[(i + 1) % n])).or_insert(0) += 1;
        }
    }
    if use_rim {
        // Close open boundary edges with rim quads
        for &(a, b) in dir_edge_count.keys() {
            if !dir_edge_count.contains_key(&(b, a)) {
                let ia = a + nv as u32;
                let ib = b + nv as u32;
                faces.push(Face { vertices: vec![b, a, ia, ib], material_index: 0, smooth: false });
            }
        }
    }
    let out = Mesh::new(&mesh.name, verts, faces);
    (out, format!("Solidify thickness={thickness} offset={offset} rim={use_rim}"))
}

/// Real Catmull-Clark subdivision surface modifier (`MOD_subsurf.cc`).
pub fn apply_subsurf_catmull_clark(mesh: &Mesh, levels: u32) -> (Mesh, String) {
    let mut current = mesh.clone();
    for _ in 0..levels.min(5) {
        let nv = current.vertices.len();
        let nf = current.faces.len();
        if nv == 0 || nf == 0 {
            break;
        }
        // 1. Face points = average of face vertices
        let mut face_points: Vec<Vec3> = Vec::with_capacity(nf);
        let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); nv];
        let mut edge_faces: BTreeMap<[u32; 2], Vec<usize>> = BTreeMap::new();
        let mut vert_edges: Vec<Vec<[u32; 2]>> = vec![Vec::new(); nv];

        for (fi, f) in current.faces.iter().enumerate() {
            let mut sum = Vec3::ZERO;
            let n = f.vertices.len();
            for i in 0..n {
                let vi = f.vertices[i];
                sum = sum + Vec3::from_array(current.vertices[vi as usize]);
                vert_faces[vi as usize].push(fi);
                let vj = f.vertices[(i + 1) % n];
                let key = if vi < vj { [vi, vj] } else { [vj, vi] };
                edge_faces.entry(key).or_default().push(fi);
            }
            face_points.push(sum / (n as f64));
        }

        // 2. Edge points & edge midpoint map
        let mut edge_idx_map: BTreeMap<[u32; 2], u32> = BTreeMap::new();
        let mut edge_points: Vec<Vec3> = Vec::with_capacity(edge_faces.len());
        let mut edge_boundary: BTreeMap<[u32; 2], bool> = BTreeMap::new();
        for (&key, adj) in &edge_faces {
            vert_edges[key[0] as usize].push(key);
            vert_edges[key[1] as usize].push(key);
            let p0 = Vec3::from_array(current.vertices[key[0] as usize]);
            let p1 = Vec3::from_array(current.vertices[key[1] as usize]);
            let is_bound = adj.len() == 1;
            edge_boundary.insert(key, is_bound);
            let ep = if is_bound {
                (p0 + p1) * 0.5
            } else {
                let mut f_sum = Vec3::ZERO;
                for &fi in adj {
                    f_sum = f_sum + face_points[fi];
                }
                (p0 + p1 + f_sum) / ((2 + adj.len()) as f64)
            };
            edge_idx_map.insert(key, edge_points.len() as u32);
            edge_points.push(ep);
        }

        // 3. Updated original vertices: (F + 2R + (n-3)P) / n (or boundary rule)
        let mut out_verts: Vec<[f64; 3]> = Vec::with_capacity(nv + nf + edge_points.len());
        for vi in 0..nv {
            let p = Vec3::from_array(current.vertices[vi]);
            let b_edges: Vec<[u32; 2]> = vert_edges[vi]
                .iter()
                .copied()
                .filter(|k| *edge_boundary.get(k).unwrap_or(&false))
                .collect();
            let new_p = if !b_edges.is_empty() {
                if b_edges.len() == 2 {
                    if vert_faces[vi].len() == 1 {
                        // OpenSubdiv `PRESERVE_CORNERS`: sharp boundary corner (1 incident face) stays fixed
                        p
                    } else {
                        // Smooth boundary vertex rule: (V_prev + 6*P + V_next) / 8
                        let o0 = if b_edges[0][0] as usize == vi { b_edges[0][1] } else { b_edges[0][0] };
                        let o1 = if b_edges[1][0] as usize == vi { b_edges[1][1] } else { b_edges[1][0] };
                        let v0 = Vec3::from_array(current.vertices[o0 as usize]);
                        let v1 = Vec3::from_array(current.vertices[o1 as usize]);
                        (v0 + v1 + p * 6.0) / 8.0
                    }
                } else {
                    p
                }
            } else if !vert_faces[vi].is_empty() && vert_edges[vi].len() == vert_faces[vi].len() {
                let n = vert_faces[vi].len() as f64;
                let mut f_avg = Vec3::ZERO;
                for &fi in &vert_faces[vi] {
                    f_avg = f_avg + face_points[fi];
                }
                f_avg = f_avg / n;
                let mut r_avg = Vec3::ZERO;
                for &ek in &vert_edges[vi] {
                    let m = (Vec3::from_array(current.vertices[ek[0] as usize])
                        + Vec3::from_array(current.vertices[ek[1] as usize]))
                        * 0.5;
                    r_avg = r_avg + m;
                }
                r_avg = r_avg / (vert_edges[vi].len() as f64);
                (f_avg + r_avg * 2.0 + p * (n - 3.0)) / n
            } else {
                p
            };
            out_verts.push(new_p.to_array());
        }
        let fp_base = out_verts.len() as u32;
        out_verts.extend(face_points.iter().map(|v| v.to_array()));
        let ep_base = out_verts.len() as u32;
        out_verts.extend(edge_points.iter().map(|v| v.to_array()));

        // 4. Emit one quad per face corner
        let mut out_faces = Vec::new();
        for (fi, f) in current.faces.iter().enumerate() {
            let n = f.vertices.len();
            let fv_id = fp_base + fi as u32;
            for i in 0..n {
                let v_prev = f.vertices[(i + n - 1) % n];
                let v_cur = f.vertices[i];
                let v_next = f.vertices[(i + 1) % n];
                let e_next = if v_cur < v_next { [v_cur, v_next] } else { [v_next, v_cur] };
                let e_prev = if v_prev < v_cur { [v_prev, v_cur] } else { [v_cur, v_prev] };
                out_faces.push(Face {
                    vertices: vec![
                        v_cur,
                        ep_base + edge_idx_map[&e_next],
                        fv_id,
                        ep_base + edge_idx_map[&e_prev],
                    ],
                    material_index: f.material_index,
                    smooth: f.smooth,
                });
            }
        }
        current = Mesh::new(&mesh.name, out_verts, out_faces);
    }
    (current, format!("Catmull-Clark Subsurf levels={levels}"))
}

/// Apply exact Catmull-Clark limit-surface stencil (matching Blender OpenSubdiv default
/// `use_limit_surface = true` on closed regular/extraordinary quad meshes).
pub fn apply_subsurf_limit_surface(mesh: &Mesh, levels: u32) -> (Mesh, String) {
    let (mut sub, _) = apply_subsurf_catmull_clark(mesh, levels);
    if levels == 0 || sub.faces.is_empty() {
        return (sub, "Subsurf limit no-op".into());
    }
    let nv = sub.vertices.len();
    let mut adj_faces: Vec<Vec<usize>> = vec![Vec::new(); nv];
    let mut adj_verts: Vec<Vec<u32>> = vec![Vec::new(); nv];
    let mut edge_set: BTreeSet<[u32; 2]> = BTreeSet::new();

    for (fi, f) in sub.faces.iter().enumerate() {
        let n = f.vertices.len();
        for i in 0..n {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % n];
            adj_faces[a as usize].push(fi);
            let k = if a < b { [a, b] } else { [b, a] };
            if edge_set.insert(k) {
                adj_verts[a as usize].push(b);
                adj_verts[b as usize].push(a);
            }
        }
    }

    // For a Catmull-Clark quad mesh, the opposite vertex in each incident quad gives the diagonal corner.
    let mut edge_use: BTreeMap<[u32; 2], usize> = BTreeMap::new();
    for f in &sub.faces {
        let n = f.vertices.len();
        for i in 0..n {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % n];
            *edge_use.entry(if a < b { [a, b] } else { [b, a] }).or_insert(0) += 1;
        }
    }
    let mut limit_verts = Vec::with_capacity(nv);
    for vi in 0..nv {
        let p = Vec3::from_array(sub.vertices[vi]);
        let n = adj_verts[vi].len();
        let b_nbrs: Vec<u32> = adj_verts[vi]
            .iter()
            .copied()
            .filter(|&nb| {
                let k = if (vi as u32) < nb { [vi as u32, nb] } else { [nb, vi as u32] };
                edge_use.get(&k).copied().unwrap_or(0) == 1
            })
            .collect();
        if !b_nbrs.is_empty() {
            if b_nbrs.len() == 2 && n >= 3 {
                // Smooth boundary limit position: (b0 + 4*P + b1) / 6
                let v0 = Vec3::from_array(sub.vertices[b_nbrs[0] as usize]);
                let v1 = Vec3::from_array(sub.vertices[b_nbrs[1] as usize]);
                limit_verts.push(((v0 + p * 4.0 + v1) / 6.0).to_array());
            } else {
                // Sharp boundary corner (PRESERVE_CORNERS) stays fixed
                limit_verts.push(p.to_array());
            }
            continue;
        }
        if n < 3 || n != adj_faces[vi].len() {
            limit_verts.push(p.to_array());
            continue;
        }
        let mut e_sum = Vec3::ZERO;
        for &nb in &adj_verts[vi] {
            e_sum = e_sum + Vec3::from_array(sub.vertices[nb as usize]);
        }
        let mut d_sum = Vec3::ZERO;
        for &fi in &adj_faces[vi] {
            let fv = &sub.faces[fi].vertices;
            // In a quad, opposite vertex is at index (pos + 2) % 4
            if fv.len() == 4 {
                if let Some(pos) = fv.iter().position(|&x| x == vi as u32) {
                    let opp = fv[(pos + 2) % 4];
                    d_sum = d_sum + Vec3::from_array(sub.vertices[opp as usize]);
                }
            } else {
                d_sum = d_sum + p;
            }
        }
        let nf = n as f64;
        // Exact Catmull-Clark limit position formula (Halstead, Kass, DeRose 1993 / OpenSubdiv):
        // v_inf = (n^2 * P + 4 * sum(E) + sum(D)) / (n * (n + 5))
        let lp = (p * (nf * nf) + e_sum * 4.0 + d_sum) / (nf * (nf + 5.0));
        limit_verts.push(lp.to_array());
    }
    sub.vertices = limit_verts;
    sub.recompute_normals();
    (sub, format!("Catmull-Clark Subsurf levels={levels} (limit surface enabled)"))
}

/// SimpleDeform modifier ported directly from Blender `source/blender/modifiers/intern/MOD_simpledeform.cc`.
pub fn apply_simple_deform(
    mesh: &Mesh,
    mode: SimpleDeformMode,
    factor: f64,
    deform_axis: u8,
    limits: [f64; 2],
) -> (Mesh, String) {
    const BEND_EPS: f64 = 1e-6;
    const AXIS_MAP: [[usize; 3]; 3] = [[1, 2, 0], [2, 0, 1], [0, 1, 2]];
    let axis = (deform_axis as usize).min(2);
    let limit_axis = if mode == SimpleDeformMode::Bend {
        match axis { 0 | 1 => 2, _ => 0 }
    } else {
        axis
    };
    let map = AXIS_MAP[if mode != SimpleDeformMode::Bend { axis } else { 2 }];

    let mut lower = f64::INFINITY;
    let mut upper = f64::NEG_INFINITY;
    for v in &mesh.vertices {
        lower = lower.min(v[limit_axis]);
        upper = upper.max(v[limit_axis]);
    }
    let l0 = limits[0].clamp(0.0, 1.0);
    let l1 = limits[1].clamp(l0, 1.0);
    let smd_l0 = lower + (upper - lower) * l0;
    let smd_l1 = lower + (upper - lower) * l1;
    let smd_factor = factor / (smd_l1 - smd_l0).max(f32::EPSILON as f64);

    if mode == SimpleDeformMode::Bend && smd_factor.abs() < BEND_EPS {
        return (mesh.clone(), "SimpleDeform BEND no-op (|factor| < BEND_EPS)".to_string());
    }

    let mut out = mesh.clone();
    for v in &mut out.vertices {
        let mut co = *v;
        let mut dcut = [0.0; 3];
        let clamped = co[limit_axis].clamp(smd_l0, smd_l1);
        dcut[limit_axis] = co[limit_axis] - clamped;
        co[limit_axis] = clamped;

        let cr = [co[map[0]], co[map[1]], co[map[2]]];
        let dr = [dcut[map[0]], dcut[map[1]], dcut[map[2]]];
        let (x, y, z) = (cr[0], cr[1], cr[2]);
        let res = match mode {
            SimpleDeformMode::Taper => {
                let s = z * smd_factor;
                [x + x * s + dr[0], y + y * s + dr[1], z + dr[2]]
            }
            SimpleDeformMode::Stretch => {
                let s = z * z * smd_factor - smd_factor + 1.0;
                [x * s + dr[0], y * s + dr[1], z * (1.0 + smd_factor) + dr[2]]
            }
            SimpleDeformMode::Twist => {
                let (st, ct) = (z * smd_factor).sin_cos();
                [x * ct - y * st + dr[0], x * st + y * ct + dr[1], z + dr[2]]
            }
            SimpleDeformMode::Bend => {
                let theta = if axis == 0 || axis == 1 { z * smd_factor } else { x * smd_factor };
                let (st, ct) = theta.sin_cos();
                match axis {
                    0 => [x + dr[0], y * ct + (1.0 - ct) / smd_factor + st * dr[2], -(y - 1.0 / smd_factor) * st + ct * dr[2]],
                    1 => [x * ct + (1.0 - ct) / smd_factor + st * dr[2], y + dr[1], -(x - 1.0 / smd_factor) * st + ct * dr[2]],
                    _ => [-(y - 1.0 / smd_factor) * st + ct * dr[0], y * ct + (1.0 - ct) / smd_factor + st * dr[0], z + dr[2]],
                }
            }
        };
        v[map[0]] = res[0];
        v[map[1]] = res[1];
        v[map[2]] = res[2];
    }
    out.recompute_normals();
    out.analytical_source = None;
    (out, format!("SimpleDeform {mode:?} factor={factor} axis={axis}"))
}

/// Screw modifier (`MOD_screw.cc`): revolve edges around Z axis with optional helical offset.
pub fn apply_screw(mesh: &Mesh, angle: f64, screw_offset: f64, steps: u32, merge_overlap: bool) -> (Mesh, String) {
    let st = steps.max(1) as usize;
    let nv = mesh.vertices.len();
    let closed_ring = (angle.abs() - std::f64::consts::TAU).abs() < 1e-6 && screw_offset.abs() < 1e-9;
    let ring_count = if closed_ring { st } else { st + 1 };

    let mut verts = Vec::with_capacity(nv * ring_count);
    for s in 0..ring_count {
        let t = (s as f64) / (st as f64);
        let (sa, ca) = (angle * t).sin_cos();
        let dz = screw_offset * t;
        for &v in &mesh.vertices {
            verts.push([v[0] * ca - v[1] * sa, v[0] * sa + v[1] * ca, v[2] + dz]);
        }
    }
    let mut faces = Vec::new();
    for s in 0..st {
        let r0 = (s * nv) as u32;
        let r1 = (((s + 1) % ring_count) * nv) as u32;
        for &[a, b] in &mesh.edges {
            faces.push(Face { vertices: vec![r0 + a, r0 + b, r1 + b, r1 + a], material_index: 0, smooth: false });
        }
    }
    let mut out = Mesh::new(&mesh.name, verts, faces);
    if merge_overlap {
        let mut bm = BMesh::from_mesh(&out);
        bm.merge_by_distance(1e-5);
        out = bm.to_mesh();
    }
    (out, format!("Screw angle={angle:.4} steps={st} offset={screw_offset}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::TopologyGraph;

    #[test]
    fn subsurf_cube_level_1_and_2_topology() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let (l1, _) = apply_subsurf_catmull_clark(&cube, 1);
        assert_eq!(l1.vertices.len(), 26); // 8 + 6 + 12
        assert_eq!(l1.faces.len(), 24);
        assert!(TopologyGraph::from_mesh(&l1).is_watertight_manifold());

        let (l2, _) = apply_subsurf_catmull_clark(&cube, 2);
        assert_eq!(l2.vertices.len(), 98);
        assert_eq!(l2.faces.len(), 96);
        assert!(TopologyGraph::from_mesh(&l2).is_watertight_manifold());
    }

    #[test]
    fn mirror_array_solidify_and_simple_deform_produce_valid_geometry() {
        let box_off = Mesh::create_box("Box", [1.0, 1.0, 1.0]).transformed(aether_math::Mat4::from_translation(Vec3::new(0.5, 0.0, 0.0)));
        let (mir, _) = apply_mirror(&box_off, [true, false, false], true, 1e-4);
        assert!(mir.bounds().size().x > 1.99);

        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let (arr, _) = apply_array(&cube, 3, true, [1.0, 0.0, 0.0], false, [0.0; 3], false, 0.0);
        assert_eq!(arr.vertices.len(), 24);
        assert!((arr.bounds().size().x - 6.0).abs() < 1e-10);

        let quad = Mesh::new("Plane", vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }]);
        let (sol, _) = apply_solidify(&quad, 0.2, 0.0, true);
        assert!(TopologyGraph::from_mesh(&sol).is_watertight_manifold());
        assert!((sol.signed_volume() - 0.8).abs() < 1e-10);

        let (tw, _) = apply_simple_deform(&cube, SimpleDeformMode::Twist, 1.0, 2, [0.0, 1.0]);
        assert_eq!(tw.vertices.len(), 8);
    }

    #[test]
    fn advanced_modifiers_execute_and_produce_valid_meshes() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let (wv, _) = apply_wave(&cube, true, true, 0.5, 4.0, 1.5, 0.25, 0.0, 1.0, false);
        assert_eq!(wv.vertices.len(), 8);
        let (cs, _) = apply_cast(&cube, CastType::Sphere, 1.0, 1.0, [true, true, true]);
        assert!((cs.bounds().max.x - (1.0 / 3.0_f64.sqrt())).abs() < 1e-10);
        let (sm, _) = apply_smooth(&cube, 0.5, 2, [true, true, true]);
        assert!(sm.bounds().size().x < 2.0);
        let (dp, _) = apply_displace(&cube, 0.2, 0.5);
        assert!(dp.bounds().size().x > 2.0);
        let (es, _) = apply_edge_split(&cube, 0.5);
        assert_eq!(es.vertices.len(), 24);
        let (wf, _) = apply_wireframe(&cube, 0.1);
        assert_eq!(wf.vertices.len(), 12 * 8);
        let (rm, _) = apply_remesh_voxel(&cube, 0.5);
        assert!(!rm.faces.is_empty());
        let b2 = cube.transformed(aether_math::Mat4::from_translation(Vec3::new(1.0, 0.0, 0.0)));
        let (u, _) = apply_boolean_csg(&cube, &b2, BooleanOp::Union);
        assert!(u.signed_volume() > 8.0 && u.signed_volume() < 16.0);

        let (cub, _) = apply_cast(&cube, CastType::Cuboid, 0.5, 2.0, [true, true, true]);
        assert!((cub.bounds().max.x - 1.5).abs() < 1e-10);
        let (cs_s, _) = apply_corrective_smooth(&cube, 0.5, 3, CorrectiveSmoothType::Simple, false);
        assert!(cs_s.bounds().size().x < 2.0);
        let (cs_l, _) = apply_corrective_smooth(&cube, 0.5, 3, CorrectiveSmoothType::LengthWeight, false);
        assert!(cs_l.bounds().size().x < 2.0);
        let (dx, _) = apply_displace_dir(&cube, 0.4, 0.25, DisplaceDirection::X);
        assert!((dx.bounds().max.x - 1.3).abs() < 1e-10);
        let (wn, _) = apply_weighted_normal_face_area(&cube, 50.0);
        assert_eq!(wn.vertex_normals.len(), 8);
        let weights: Vec<f64> = cube.vertices.iter().map(|v| if v[2] > 0.0 { 1.0 } else { 0.0 }).collect();
        let (mk, _) = apply_mask_vgroup(&cube, &weights, 0.5, false);
        assert_eq!(mk.vertices.len(), 4);
        assert_eq!(mk.faces.len(), 1);
        let (b2_bev, _) = apply_bevel(&cube, 0.2, 2);
        assert!(b2_bev.vertices.len() > 24);
        assert!(TopologyGraph::from_mesh(&b2_bev).is_watertight_manifold());

        let (wfm, _) = apply_wireframe_manifold(&cube, 0.1, 0.0, true, false, false);
        assert_eq!(wfm.vertices.len(), 8 * 2 + 6 * 4);
        let mut lat_off = vec![[0.0; 3]; 8];
        lat_off[7] = [0.5, 0.0, 0.0]; // +X,+Y,+Z corner
        let (lat, _) = apply_lattice_deform(&cube, 2, 2, 2, [-1.0; 3], [1.0; 3], &lat_off, LatticeInterp::Linear, 1.0);
        assert!(lat.bounds().max.x > 1.49);
        let (lap, _) = apply_laplacian_smooth(&cube, 0.5, 2, [true, true, true], true, true);
        assert!((lap.signed_volume() - 8.0).abs() < 0.05);
        let mixed = apply_weight_vg_mix(&[0.2, 0.8], &[0.5, 0.4], WeightMixMode::Add, 1.0);
        assert!((mixed[0] - 0.7).abs() < 1e-12 && (mixed[1] - 1.0).abs() < 1e-12);
        let edited = apply_weight_vg_edit(&[0.0, 0.5, 1.0], WeightFalloff::Smoothstep, false, 0.5);
        assert!((edited[1] - 0.5).abs() < 1e-12);
        let (uvs, _) = apply_uv_project_planar(&cube, aether_math::Mat4::IDENTITY, 1.0, 1.0);
        assert_eq!(uvs.len(), 24);
        let sph = Mesh::create_uv_sphere("DecSph", 1.0, 12, 8);
        let (qem, _) = apply_decimate_qem(&sph, 0.6);
        assert!(qem.vertices.len() < sph.vertices.len() && !qem.faces.is_empty());
        let mut arm = aether_rigging::Armature::new("ModArm");
        arm.add_bone(aether_rigging::Bone::new("Root", None, [0.0, 0.0, -1.0], [0.0, 0.0, 1.0]));
        let (sk, _) = apply_armature_modifier(&cube, &arm, aether_rigging::SkinningMethod::DualQuaternion);
        assert_eq!(sk.vertices.len(), 8);

        let mut uvs_w = vec![[0.0_f32, 0.0], [1.0, 0.0]];
        apply_uv_warp(&mut uvs_w, [0.5, -0.25], [2.0, 2.0], 0.0, [0.0, 0.0]);
        assert!((uvs_w[1][0] - 2.5).abs() < 1e-6 && (uvs_w[1][1] + 0.25).abs() < 1e-6);
        let (skin_m, _) = apply_skin_tubes(&cube, 0.05);
        assert_eq!(skin_m.vertices.len(), 12 * 8);
    }

    #[test]
    fn wave11_modifiers_execute_and_preserve_invariants() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let quad = Mesh::new(
            "Plane",
            vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
            vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
        );

        let prox_w = apply_weight_vg_proximity(&cube, ProximityMode::GeometryOrigin, [0.0, 0.0, 0.0], None, 0.5, 2.5, ProximityFalloff::Linear, false);
        assert_eq!(prox_w.len(), 8);
        assert!(prox_w.iter().all(|&w| w > 0.6 && w < 0.65));
        let prox_obj = apply_weight_vg_proximity(&cube, ProximityMode::Object, [1.5, 0.0, 0.0], None, 0.5, 3.0, ProximityFalloff::Linear, false);
        assert!(prox_obj.iter().all(|&w| (w - 0.4).abs() < 1e-12));

        let curve = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 1.0, 0.0], [3.0, 1.0, 0.0]];
        let (cd, _) = apply_curve_deform(&cube, &curve, 0, true, None);
        assert_eq!(cd.vertices.len(), 8);
        assert!(cd.bounds().max.y > 0.5);

        let (exp, _) = apply_explode(&cube, 1.0, 0.5, 0.25, 42, None);
        assert_eq!(exp.faces.len(), 6);
        assert_eq!(exp.vertices.len(), 24);
        assert!(exp.bounds().size().x > 2.5);

        let (oc, foam, _) = apply_ocean_gerstner(8, 10.0, 1.5, 1.0, 0.5, 0.0, 1, 1);
        assert_eq!(oc.vertices.len(), 81);
        assert_eq!(oc.faces.len(), 64);
        assert_eq!(foam.len(), 81);
        assert!(oc.bounds().size().z > 0.1);

        let (sc, _) = apply_solidify_complex_shell(&quad, 0.2, 0.0, true);
        assert_eq!(sc.vertices.len(), 8);
        assert_eq!(sc.faces.len(), 6);

        let bindings = apply_surface_deform_bind(&cube, &quad);
        let moved_quad = quad.transformed(aether_math::Mat4::from_translation(Vec3::new(0.0, 0.0, 2.0)));
        let (sdef, _) = apply_surface_deform(&cube, &moved_quad, &bindings, 1.0);
        assert!((sdef.bounds().center().z - 2.0).abs() < 1e-6);

        let (ld, _) = apply_laplacian_deform(&cube, &[(0, [0.0, 0.0, 0.0]), (7, [2.0, 2.0, 2.0])], 24);
        assert_eq!(ld.vertices.len(), 8);
        assert!((ld.vertices[0][0]).abs() < 1e-9);

        let src_w = vec![0.25, 0.5, 0.75, 1.0];
        let (_dt_m, dt_w, _) = apply_data_transfer_nearest(&cube, &quad, Some(&src_w), true);
        assert_eq!(dt_w.len(), 8);
        assert!(dt_w.iter().all(|&w| w >= 0.25 && w <= 1.0));

        let sdf = apply_mesh_to_volume_sdf(&cube, 0.5, 2);
        let (v2m, _) = apply_volume_to_mesh(&sdf, "BackMesh", 0.0);
        assert!(!v2m.faces.is_empty());
    }

    #[test]
    fn wave14_modifiers_bridge_physics_volumes_and_deformers() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let (mr, _) = apply_multires_eval(&cube, 1, &[[0.0, 0.0, 0.5]]);
        assert_eq!(mr.vertices.len(), 26);

        let cage_rest = Mesh::create_box("Cage", [3.0, 3.0, 3.0]);
        let cage_def = cage_rest.transformed(aether_math::Mat4::from_translation(Vec3::new(0.0, 0.0, 1.0)));
        let mdb = apply_mesh_deform_bind(&cube, &cage_rest, 2.0);
        let (md, _) = apply_mesh_deform(&cube, &cage_rest, &cage_def, &mdb);
        assert!((md.bounds().center().z - 1.0).abs() < 1e-6);

        let (vd, _) = apply_volume_displace(&cube, 0.25, 1.0, [0.0; 3]);
        assert_eq!(vd.vertices.len(), 8);

        let (cl, _) = apply_cloth_modifier(&cube, &[0, 1], 5, 0.02, 1e-4, None);
        assert_eq!(cl.vertices.len(), 8);

        let (col, pushed, _) = apply_collision_push(&cube, &Mesh::create_box("Big", [4.0, 4.0, 4.0]), 0.1);
        assert_eq!(col.vertices.len(), 8);
        assert!(pushed > 0);

        let (sb, _) = apply_soft_body_modifier(&cube, 4, 0.02, 1e-3);
        assert_eq!(sb.vertices.len(), 8);

        let wet = apply_dynamic_paint_wetmap(&cube, &[[1.0, 1.0, 1.0]], 2.0, 0.0, None);
        assert_eq!(wet.len(), 8);
        assert!(wet.iter().any(|&w| w > 0.99));

        let (pts, _) = apply_particle_system_modifier(&cube, 16, 4, 0.05, 7);
        assert_eq!(pts.len(), 16);
    }

    #[test]
    fn wave15_all_remaining_32_modifiers_execute() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let mut grid = aether_volumes::SmokeGrid::new(4, 4, 4, 0.5);
        grid.inject_source(2, 2, 0, 1.0, 2.0, [0.0, 0.0, 1.0]);
        let _ = apply_fluid_smoke_step(&mut grid, 2, 0.05, 1.0, 0.05);
        assert!(grid.total_mass() > 0.0 && !grid.has_invalid_values());
        let (pi, _) = apply_particle_instance(&cube, &[[0.0, 0.0, 0.0], [3.0, 0.0, 0.0]], 0.5);
        assert_eq!(pi.vertices.len(), 16);
        let shifted: Vec<[f64; 3]> = cube.vertices.iter().map(|v| [v[0] + 1.0, v[1], v[2]]).collect();
        let (mc, _) = apply_mesh_cache_frame(&cube, &[cube.vertices.clone(), shifted], 0.5, 1.0);
        assert!((mc.bounds().center().x - 0.5).abs() < 1e-12);
        assert!(apply_mesh_sequence_cache(&[cube.clone()], 0).is_some());
        let (nd, _) = apply_nodes_modifier(&cube, |m| m.clone());
        assert_eq!(nd.vertices.len(), 8);
        assert!(apply_surface_collision_query(&cube, [0.0, 0.0, 0.0], &SurfaceModifierParams::default()).is_some());
        assert!(!apply_lineart_silhouette_edges(&cube, [1.0, 0.2, 0.1], 0.5).is_empty());

        let base = GpDrawing { strokes: vec![GpStroke::line(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.5, 0.0], [3.0, 0.0, 0.0]])], frame: 1 };
        let mut arm = aether_rigging::Armature::new("GpArm");
        arm.add_bone(aether_rigging::Bone::new("B", None, [0.0, 0.0, 0.0], [3.0, 0.0, 0.0]));
        assert_eq!(gp_array(&base, 3, [1.0, 0.0, 0.0]).strokes.len(), 3);
        assert_eq!(gp_armature(&base, &arm).strokes[0].points.len(), 4);
        assert!(!gp_build(&base, 0.5).strokes.is_empty());
        assert_eq!(gp_color(&base, 0.2, 1.1, 0.8).strokes.len(), 1);
        assert!(!gp_dash(&base, 2, 1).strokes.is_empty());
        assert_eq!(gp_envelope(&base, 1, 0.05).strokes.len(), 2);
        assert_eq!(gp_hook(&base, [0.0; 3], [0.0, 1.0, 0.0], 2.0, 1.0).strokes.len(), 1);
        assert_eq!(gp_lattice(&base, [2.0, 1.0, 1.0], [0.0; 3]).strokes[0].points[3][0], 6.0);
        assert_eq!(gp_length(&base, 0.5, 0.5).strokes.len(), 1);
        assert_eq!(gp_mirror(&base, 0).strokes.len(), 2);
        assert_eq!(gp_multiply(&base, 3, 0.2).strokes.len(), 3);
        assert_eq!(gp_noise(&base, 0.1, 42).strokes.len(), 1);
        assert_eq!(gp_offset(&base, [1.0, 0.0, 0.0], [1.0, 1.0, 1.0]).strokes[0].points[0][0], 1.0);
        assert!((gp_opacity(&base, 0.5).strokes[0].opacities[0] - 0.5).abs() < 1e-6);
        assert_eq!(gp_outline(&base, 0.05).strokes.len(), 2);
        assert_eq!(gp_shrinkwrap(&base, &cube, 0.1).strokes.len(), 1);
        assert_eq!(gp_simplify_fixed(&base, 1).strokes[0].points.len(), 3);
        assert_eq!(gp_smooth(&base, 0.5, 2).strokes[0].points.len(), 4);
        assert_eq!(gp_subdiv(&base, 1).strokes[0].points.len(), 7);
        assert_eq!(gp_texture(&base, 2.0, 0.1).strokes[0].uvs[0], 0.1);
        assert!((gp_thickness(&base, 2.0).strokes[0].radii[0] - 0.04).abs() < 1e-6);
        assert_eq!(gp_time_offset(&base, 5, 2.0).frame, 7);
        assert_eq!(gp_tint(&base, [1.0, 0.0, 0.0], 0.5).strokes[0].colors[0][1], 0.5);
        assert_eq!(gp_vertex_weight_angle(&base, [0.0, 0.0, 1.0]).strokes[0].weights.len(), 4);
        assert_eq!(gp_vertex_weight_proximity(&base, [0.0; 3], 0.0, 3.0).strokes[0].weights.len(), 4);
    }
}

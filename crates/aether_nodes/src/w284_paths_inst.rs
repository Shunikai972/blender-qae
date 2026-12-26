#![forbid(unsafe_code)]
//! Wave 284: Blender 5.2.2 LTS Geometry Nodes — shortest edge paths, path-to-selection/curves,
//! points-to-curves, split-to-instances, instances-to-points, and full 4x4 instance transforms.
//!
//! Ported from:
//! - `node_geo_input_shortest_edge_paths.cc`
//! - `node_geo_edge_paths_to_selection.cc`
//! - `node_geo_edge_paths_to_curves.cc`
//! - `node_geo_points_to_curves.cc`
//! - `node_geo_split_to_instances.cc`
//! - `node_geo_instances_to_points.cc`
//! - `node_geo_translate_instances.cc`
//! - `node_geo_rotate_instances.cc`
//! - `node_geo_scale_instances.cc`
//! - `node_geo_set_instance_transform.cc`
//! - `node_geo_input_instance_transform.cc`
//! - `node_geo_input_instance_rotation.cc`
//! - `node_geo_input_instance_scale.cc`
//! - `node_geo_input_instance_bounds.cc`
//! - `node_geo_input_instance_reference.cc`

use aether_geometry::{AttributeValues as A, CustomAttribute, Face, Mesh};
use aether_math::{Mat4, Quat, Vec3};
use std::cmp::Ordering;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

#[derive(Debug, Clone, Copy)]
struct OrdF32(f32);

impl PartialEq for OrdF32 {
    fn eq(&self, other: &Self) -> bool {
        self.0.total_cmp(&other.0) == Ordering::Equal
    }
}
impl Eq for OrdF32 {}
impl PartialOrd for OrdF32 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for OrdF32 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// Full 4x4 matrix-based instance collection matching Blender `bke::Instances`.
#[derive(Debug, Clone)]
pub struct InstanceSet {
    pub references: Vec<Mesh>,
    pub reference_handles: Vec<i32>,
    /// Row-major column-vector affine transforms (`M * v`), matching `aether_math::Mat4`.
    pub transforms: Vec<Mat4>,
    pub ids: Option<Vec<i32>>,
}

impl InstanceSet {
    pub fn len(&self) -> usize {
        self.transforms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.transforms.is_empty()
    }
}

/// `Mat4` helper: convert unit quaternion `[w, x, y, z]` to rotation matrix.
pub fn mat4_from_quat(q: Quat) -> Mat4 {
    let n = (q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z).sqrt();
    let (w, x, y, z) = if n > 1e-18 {
        (q.w / n, q.x / n, q.y / n, q.z / n)
    } else {
        (1.0, 0.0, 0.0, 0.0)
    };
    Mat4 {
        m: [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y), 0.0],
            [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x), 0.0],
            [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y), 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    }
}

/// Convert row-major rotation matrix (or upper 3x3 of normalized transform) to `[w, x, y, z]`.
pub fn mat4_to_quat(m: Mat4) -> [f64; 4] {
    let c0 = Vec3::new(m.m[0][0], m.m[1][0], m.m[2][0]);
    let c1 = Vec3::new(m.m[0][1], m.m[1][1], m.m[2][1]);
    let c2 = Vec3::new(m.m[0][2], m.m[1][2], m.m[2][2]);
    let n0 = c0.normalize();
    let n1 = c1.normalize();
    let n2 = c2.normalize();
    let r = [
        [n0.x, n1.x, n2.x],
        [n0.y, n1.y, n2.y],
        [n0.z, n1.z, n2.z],
    ];
    let trace = r[0][0] + r[1][1] + r[2][2];
    let (w, x, y, z) = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        (0.25 * s, (r[2][1] - r[1][2]) / s, (r[0][2] - r[2][0]) / s, (r[1][0] - r[0][1]) / s)
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        ((r[2][1] - r[1][2]) / s, 0.25 * s, (r[0][1] + r[1][0]) / s, (r[0][2] + r[2][0]) / s)
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        ((r[0][2] - r[2][0]) / s, (r[0][1] + r[1][0]) / s, 0.25 * s, (r[1][2] + r[2][1]) / s)
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        ((r[1][0] - r[0][1]) / s, (r[0][2] + r[2][0]) / s, (r[1][2] + r[2][1]) / s, 0.25 * s)
    };
    let len = (w * w + x * x + y * y + z * z).sqrt();
    let (w, x, y, z) = if len > 1e-18 {
        (w / len, x / len, y / len, z / len)
    } else {
        (1.0, 0.0, 0.0, 0.0)
    };
    // Canonical sign matching Blender (w >= 0 when non-zero).
    if w < 0.0 { [-w, -x, -y, -z] } else { [w, x, y, z] }
}

fn quat_to_euler_xyz(q: Quat) -> Vec3 {
    let m = mat4_from_quat(q).m;
    let sy = (-m[2][0]).clamp(-1.0, 1.0);
    let y = sy.asin();
    let (x, z) = if (1.0 - sy.abs()) > 1e-7 {
        (m[2][1].atan2(m[2][2]), m[1][0].atan2(m[0][0]))
    } else {
        ((-m[1][2]).atan2(m[1][1]), 0.0)
    };
    Vec3::new(x, y, z)
}

fn mat4_from_axis_angle(axis: Vec3, angle: f64) -> Mat4 {
    let n = axis.normalize();
    if n.length_sq() < 1e-18 {
        return Mat4::IDENTITY;
    }
    let h = 0.5 * angle;
    let (sh, ch) = h.sin_cos();
    mat4_from_quat(Quat { w: ch, x: n.x * sh, y: n.y * sh, z: n.z * sh })
}

fn mat4_col(m: Mat4, c: usize) -> Vec3 {
    Vec3::new(m.m[0][c], m.m[1][c], m.m[2][c])
}

fn mat4_det3(m: Mat4) -> f64 {
    let c0 = mat4_col(m, 0);
    let c1 = mat4_col(m, 1);
    let c2 = mat4_col(m, 2);
    c0.dot(c1.cross(c2))
}

fn rescale_m4(m: &mut Mat4, s: Vec3) {
    for r in 0..3 {
        m.m[r][0] *= s.x;
        m.m[r][1] *= s.y;
        m.m[r][2] *= s.z;
    }
}

pub fn mat4_to_flat(m: Mat4) -> [f64; 16] {
    [
        m.m[0][0], m.m[0][1], m.m[0][2], m.m[0][3],
        m.m[1][0], m.m[1][1], m.m[1][2], m.m[1][3],
        m.m[2][0], m.m[2][1], m.m[2][2], m.m[2][3],
        m.m[3][0], m.m[3][1], m.m[3][2], m.m[3][3],
    ]
}

pub fn mat4_from_flat(a: [f64; 16]) -> Mat4 {
    Mat4 {
        m: [
            [a[0], a[1], a[2], a[3]],
            [a[4], a[5], a[6], a[7]],
            [a[8], a[9], a[10], a[11]],
            [a[12], a[13], a[14], a[15]],
        ],
    }
}

/// Ensure undirected edge list matching mesh.edges or derived from faces.
fn mesh_edges(m: &Mesh) -> Vec<[u32; 2]> {
    if !m.edges.is_empty() {
        return m.edges.clone();
    }
    let mut seen = BTreeMap::<[u32; 2], ()>::new();
    let mut out = Vec::new();
    for f in &m.faces {
        let n = f.vertices.len();
        for j in 0..n {
            let a = f.vertices[j];
            let b = f.vertices[(j + 1) % n];
            let k = [a.min(b), a.max(b)];
            if seen.insert(k, ()).is_none() {
                out.push(k);
            }
        }
    }
    out
}

/// Exact port of `GeometryNodeInputShortestEdgePaths` (`node_geo_input_shortest_edge_paths.cc`).
/// Returns `(next_vertex_index, total_cost)` per vertex.
pub fn shortest_edge_paths(
    mesh: &Mesh,
    end_selection: &[bool],
    edge_costs: Option<&[f32]>,
) -> (Vec<i32>, Vec<f32>) {
    let nv = mesh.vertices.len();
    let edges = mesh_edges(mesh);
    let any_end = end_selection.iter().take(nv).any(|&b| b);
    if !any_end {
        return ((0..nv as i32).collect(), vec![0.0; nv]);
    }

    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); nv];
    for (ei, &[a, b]) in edges.iter().enumerate() {
        let (ua, ub) = (a as usize, b as usize);
        if ua < nv && ub < nv {
            adj[ua].push((ub, ei));
            adj[ub].push((ua, ei));
        }
    }

    let mut next_index = vec![-1i32; nv];
    let mut cost = vec![f32::MAX; nv];
    let mut visited = vec![false; nv];
    let mut heap: BinaryHeap<Reverse<(OrdF32, usize)>> = BinaryHeap::new();

    for (vi, &is_end) in end_selection.iter().take(nv).enumerate() {
        if is_end {
            cost[vi] = 0.0;
            heap.push(Reverse((OrdF32(0.0), vi)));
        }
    }

    while let Some(Reverse((OrdF32(cost_i), vi))) = heap.pop() {
        if visited[vi] {
            continue;
        }
        visited[vi] = true;
        for &(nbr, ei) in &adj[vi] {
            if visited[nbr] {
                continue;
            }
            let ec = edge_costs
                .and_then(|c| c.get(ei).copied())
                .unwrap_or(1.0)
                .max(0.0);
            let new_cost = cost_i + ec;
            if new_cost < cost[nbr] {
                cost[nbr] = new_cost;
                next_index[nbr] = vi as i32;
                heap.push(Reverse((OrdF32(new_cost), nbr)));
            }
        }
    }

    for i in 0..nv {
        if next_index[i] == -1 {
            next_index[i] = i as i32;
        }
        if cost[i] == f32::MAX {
            cost[i] = 0.0;
        }
    }
    (next_index, cost)
}

/// Exact port of `GeometryNodeEdgePathsToSelection` (`node_geo_edge_paths_to_selection.cc`).
/// Returns boolean mask on edges.
pub fn edge_paths_to_selection(
    mesh: &Mesh,
    start_vertices: &[bool],
    next_indices: &[i32],
) -> Vec<bool> {
    let nv = mesh.vertices.len();
    let edges = mesh_edges(mesh);
    if !start_vertices.iter().take(nv).any(|&b| b) {
        return vec![false; edges.len()];
    }
    let mut vert_sel = vec![false; nv];
    for (start_v, &is_start) in start_vertices.iter().take(nv).enumerate() {
        if !is_start {
            continue;
        }
        let mut cur = start_v as i32;
        while cur >= 0 && (cur as usize) < nv {
            let u = cur as usize;
            if vert_sel[u] {
                break;
            }
            vert_sel[u] = true;
            cur = next_indices.get(u).copied().unwrap_or(-1);
        }
    }
    edges
        .iter()
        .map(|&[a, b]| {
            let (ua, ub) = (a as usize, b as usize);
            if ua >= nv || ub >= nv || !(vert_sel[ua] && vert_sel[ub]) {
                return false;
            }
            let na = next_indices.get(ua).copied().unwrap_or(-1);
            let nb = next_indices.get(ub).copied().unwrap_or(-1);
            na == ub as i32 || nb == ua as i32
        })
        .collect()
}

/// Exact port of `GeometryNodeEdgePathsToCurves` (`node_geo_edge_paths_to_curves.cc`).
/// Returns `(per_spline_vertex_indices, flattened_curve_mesh)`.
pub fn edge_paths_to_curves(
    mesh: &Mesh,
    start_vertices: &[bool],
    next_indices: &[i32],
) -> (Vec<Vec<usize>>, Mesh) {
    let nv = mesh.vertices.len();
    let mut visited = vec![false; nv];
    let mut splines = Vec::new();
    let mut verts = Vec::new();
    let mut edges = Vec::new();

    for (first, &is_start) in start_vertices.iter().take(nv).enumerate() {
        if !is_start {
            continue;
        }
        let second = next_indices.get(first).copied().unwrap_or(-1);
        if second == first as i32 || second < 0 || second as usize >= nv {
            continue;
        }
        let base = verts.len() as u32;
        let mut cur = first as i32;
        let mut path = Vec::new();
        while cur >= 0 && (cur as usize) < nv {
            let u = cur as usize;
            if visited[u] {
                break;
            }
            visited[u] = true;
            path.push(u);
            verts.push(mesh.vertices[u]);
            let nxt = next_indices.get(u).copied().unwrap_or(-1);
            if nxt < 0 || nxt as usize >= nv {
                break;
            }
            cur = nxt;
        }
        for &u in &path {
            visited[u] = false;
        }
        for k in 1..path.len() as u32 {
            edges.push([base + k - 1, base + k]);
        }
        splines.push(path);
    }

    let mut out = Mesh::new("EdgePathCurves", verts, vec![]);
    out.edges = edges;
    (splines, out)
}

/// Exact port of `GeometryNodePointsToCurves` (`node_geo_points_to_curves.cc`).
/// Returns `(group_order_with_point_indices, curve_mesh)`.
pub fn points_to_curves(
    points: &Mesh,
    group_ids: Option<&[i32]>,
    weights: Option<&[f32]>,
) -> (Vec<Vec<usize>>, Mesh) {
    let n = points.vertices.len();
    if n == 0 {
        return (Vec::new(), Mesh::new("Curves", vec![], vec![]));
    }
    let mut group_to_slot = BTreeMap::<i32, usize>::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..n {
        let gid = group_ids.and_then(|g| g.get(i).copied()).unwrap_or(0);
        let slot = *group_to_slot.entry(gid).or_insert_with(|| {
            let idx = groups.len();
            groups.push(Vec::new());
            idx
        });
        groups[slot].push(i);
    }
    if let Some(ws) = weights {
        for g in &mut groups {
            g.sort_by(|&a, &b| {
                let wa = ws.get(a).copied().unwrap_or(0.0);
                let wb = ws.get(b).copied().unwrap_or(0.0);
                wa.total_cmp(&wb).then_with(|| a.cmp(&b))
            });
        }
    }
    let mut verts = Vec::with_capacity(n);
    let mut edges = Vec::new();
    for g in &groups {
        let base = verts.len() as u32;
        for &pi in g {
            verts.push(points.vertices[pi]);
        }
        for k in 1..g.len() as u32 {
            edges.push([base + k - 1, base + k]);
        }
    }
    let mut out = Mesh::new("PointsCurves", verts, vec![]);
    out.edges = edges;
    (groups, out)
}

/// Exact port of `GeometryNodeSplitToInstances` (`node_geo_split_to_instances.cc`).
/// Supports `POINT`, `EDGE`, `FACE`, `CURVE` domains.
/// Returns `(instances, group_ids)` ordered by distinct group ID.
pub fn split_to_instances(
    mesh: &Mesh,
    domain: &str,
    selection: Option<&[bool]>,
    group_ids: Option<&[i32]>,
) -> (InstanceSet, Vec<i32>) {
    let mut grouped = BTreeMap::<i32, Vec<usize>>::new();
    match domain {
        "EDGE" => {
            let edges = mesh_edges(mesh);
            for (ei, _) in edges.iter().enumerate() {
                if !selection.and_then(|s| s.get(ei).copied()).unwrap_or(true) {
                    continue;
                }
                let gid = group_ids.and_then(|g| g.get(ei).copied()).unwrap_or(0);
                grouped.entry(gid).or_default().push(ei);
            }
            let mut refs = Vec::with_capacity(grouped.len());
            let mut out_gids = Vec::with_capacity(grouped.len());
            for (gid, eidxs) in grouped {
                let mut remap = BTreeMap::<u32, u32>::new();
                let mut verts = Vec::new();
                let mut sub_edges = Vec::with_capacity(eidxs.len());
                for ei in eidxs {
                    let [a, b] = edges[ei];
                    let na = *remap.entry(a).or_insert_with(|| {
                        let id = verts.len() as u32;
                        verts.push(mesh.vertices[a as usize]);
                        id
                    });
                    let nb = *remap.entry(b).or_insert_with(|| {
                        let id = verts.len() as u32;
                        verts.push(mesh.vertices[b as usize]);
                        id
                    });
                    sub_edges.push([na, nb]);
                }
                let mut sub = Mesh::new(format!("Group_{gid}"), verts, vec![]);
                sub.edges = sub_edges;
                refs.push(sub);
                out_gids.push(gid);
            }
            let n = refs.len();
            return (
                InstanceSet {
                    references: refs,
                    reference_handles: (0..n as i32).collect(),
                    transforms: vec![Mat4::IDENTITY; n],
                    ids: None,
                },
                out_gids,
            );
        }
        "FACE" => {
            for (fi, _) in mesh.faces.iter().enumerate() {
                if !selection.and_then(|s| s.get(fi).copied()).unwrap_or(true) {
                    continue;
                }
                let gid = group_ids.and_then(|g| g.get(fi).copied()).unwrap_or(0);
                grouped.entry(gid).or_default().push(fi);
            }
            let mut refs = Vec::with_capacity(grouped.len());
            let mut out_gids = Vec::with_capacity(grouped.len());
            for (gid, fidxs) in grouped {
                let mut remap = BTreeMap::<u32, u32>::new();
                let mut verts = Vec::new();
                let mut faces = Vec::with_capacity(fidxs.len());
                for fi in fidxs {
                    let fc = &mesh.faces[fi];
                    let nv: Vec<u32> = fc
                        .vertices
                        .iter()
                        .map(|&vi| {
                            *remap.entry(vi).or_insert_with(|| {
                                let id = verts.len() as u32;
                                verts.push(mesh.vertices[vi as usize]);
                                id
                            })
                        })
                        .collect();
                    faces.push(Face {
                        vertices: nv,
                        material_index: fc.material_index,
                        smooth: fc.smooth,
                    });
                }
                refs.push(Mesh::new(format!("Group_{gid}"), verts, faces));
                out_gids.push(gid);
            }
            let n = refs.len();
            return (
                InstanceSet {
                    references: refs,
                    reference_handles: (0..n as i32).collect(),
                    transforms: vec![Mat4::IDENTITY; n],
                    ids: None,
                },
                out_gids,
            );
        }
        "CURVE" => {
            let runs = crate::curve_eval::ranges(mesh);
            for (ci, _) in runs.iter().enumerate() {
                if !selection.and_then(|s| s.get(ci).copied()).unwrap_or(true) {
                    continue;
                }
                let gid = group_ids.and_then(|g| g.get(ci).copied()).unwrap_or(0);
                grouped.entry(gid).or_default().push(ci);
            }
            let mut refs = Vec::with_capacity(grouped.len());
            let mut out_gids = Vec::with_capacity(grouped.len());
            for (gid, cidxs) in grouped {
                let mut verts = Vec::new();
                let mut edges = Vec::new();
                for ci in cidxs {
                    let (ref r, cyclic) = runs[ci];
                    let base = verts.len() as u32;
                    verts.extend_from_slice(&mesh.vertices[r.clone()]);
                    for k in 1..r.len() as u32 {
                        edges.push([base + k - 1, base + k]);
                    }
                    if cyclic && r.len() >= 3 {
                        edges.push([base + r.len() as u32 - 1, base]);
                    }
                }
                let mut sub = Mesh::new(format!("Group_{gid}"), verts, vec![]);
                sub.edges = edges;
                refs.push(sub);
                out_gids.push(gid);
            }
            let n = refs.len();
            return (
                InstanceSet {
                    references: refs,
                    reference_handles: (0..n as i32).collect(),
                    transforms: vec![Mat4::IDENTITY; n],
                    ids: None,
                },
                out_gids,
            );
        }
        _ => {
            // POINT domain
            for vi in 0..mesh.vertices.len() {
                if !selection.and_then(|s| s.get(vi).copied()).unwrap_or(true) {
                    continue;
                }
                let gid = group_ids.and_then(|g| g.get(vi).copied()).unwrap_or(0);
                grouped.entry(gid).or_default().push(vi);
            }
            let mut refs = Vec::with_capacity(grouped.len());
            let mut out_gids = Vec::with_capacity(grouped.len());
            for (gid, vidxs) in grouped {
                let mut keep = vec![false; mesh.vertices.len()];
                let mut remap = vec![u32::MAX; mesh.vertices.len()];
                let mut verts = Vec::with_capacity(vidxs.len());
                for &vi in &vidxs {
                    keep[vi] = true;
                    remap[vi] = verts.len() as u32;
                    verts.push(mesh.vertices[vi]);
                }
                let faces: Vec<Face> = mesh
                    .faces
                    .iter()
                    .filter(|f| f.vertices.iter().all(|&vi| keep[vi as usize]))
                    .map(|f| Face {
                        vertices: f.vertices.iter().map(|&vi| remap[vi as usize]).collect(),
                        material_index: f.material_index,
                        smooth: f.smooth,
                    })
                    .collect();
                let edges: Vec<[u32; 2]> = mesh_edges(mesh)
                    .into_iter()
                    .filter(|&[a, b]| keep[a as usize] && keep[b as usize])
                    .map(|[a, b]| [remap[a as usize], remap[b as usize]])
                    .collect();
                let mut sub = Mesh::new(format!("Group_{gid}"), verts, faces);
                if !edges.is_empty() {
                    sub.edges = edges;
                }
                refs.push(sub);
                out_gids.push(gid);
            }
            let n = refs.len();
            (
                InstanceSet {
                    references: refs,
                    reference_handles: (0..n as i32).collect(),
                    transforms: vec![Mat4::IDENTITY; n],
                    ids: None,
                },
                out_gids,
            )
        }
    }
}

/// Exact port of `GeometryNodeInstancesToPoints` (`node_geo_instances_to_points.cc`).
pub fn instances_to_points(
    instances: &InstanceSet,
    selection: Option<&[bool]>,
    position_override: Option<&[[f64; 3]]>,
    radius: Option<&[f32]>,
) -> Mesh {
    let mut verts = Vec::new();
    let mut radii = Vec::new();
    for (i, tf) in instances.transforms.iter().enumerate() {
        if !selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            continue;
        }
        let pos = position_override
            .and_then(|p| p.get(i).copied())
            .unwrap_or([tf.m[0][3], tf.m[1][3], tf.m[2][3]]);
        verts.push(pos);
        radii.push(radius.and_then(|r| r.get(i).copied()).unwrap_or(0.05));
    }
    let mut pts = Mesh::new("Points", verts, vec![]);
    pts.custom_attributes.push(CustomAttribute {
        name: "radius".into(),
        domain: "POINT".into(),
        values: A::Float(radii),
    });
    pts
}

/// Exact port of `GeometryNodeTranslateInstances` (`node_geo_translate_instances.cc`).
pub fn translate_instances(
    instances: &mut InstanceSet,
    selection: Option<&[bool]>,
    translations: &[[f64; 3]],
    local_space: &[bool],
) {
    for (i, tf) in instances.transforms.iter_mut().enumerate() {
        if !selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            continue;
        }
        let t = Vec3::from_array(translations.get(i).copied().or_else(|| translations.first().copied()).unwrap_or([0.0; 3]));
        let local = local_space.get(i).copied().or_else(|| local_space.first().copied()).unwrap_or(true);
        if local {
            *tf = tf.mul_mat(Mat4::from_translation(t));
        } else {
            tf.m[0][3] += t.x;
            tf.m[1][3] += t.y;
            tf.m[2][3] += t.z;
        }
    }
}

/// Exact port of `GeometryNodeRotateInstances` (`node_geo_rotate_instances.cc`).
/// `rotations_quat` stores `[w, x, y, z]`.
pub fn rotate_instances(
    instances: &mut InstanceSet,
    selection: Option<&[bool]>,
    rotations_quat: &[[f64; 4]],
    pivots: &[[f64; 3]],
    local_space: &[bool],
) {
    for (i, tf) in instances.transforms.iter_mut().enumerate() {
        if !selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            continue;
        }
        let q_arr = rotations_quat.get(i).copied().or_else(|| rotations_quat.first().copied()).unwrap_or([1.0, 0.0, 0.0, 0.0]);
        let q = Quat { w: q_arr[0], x: q_arr[1], y: q_arr[2], z: q_arr[3] };
        let pivot = Vec3::from_array(pivots.get(i).copied().or_else(|| pivots.first().copied()).unwrap_or([0.0; 3]));
        let local = local_space.get(i).copied().or_else(|| local_space.first().copied()).unwrap_or(true);

        let (rot_mat, used_pivot) = if local {
            let e = quat_to_euler_xyz(q);
            let rx = mat4_from_axis_angle(mat4_col(*tf, 0).normalize(), e.x);
            let ry = mat4_from_axis_angle(mat4_col(*tf, 1).normalize(), e.y);
            let rz = mat4_from_axis_angle(mat4_col(*tf, 2).normalize(), e.z);
            (rz.mul_mat(ry.mul_mat(rx)), tf.transform_point(pivot))
        } else {
            (mat4_from_quat(q), pivot)
        };
        tf.m[0][3] -= used_pivot.x;
        tf.m[1][3] -= used_pivot.y;
        tf.m[2][3] -= used_pivot.z;
        *tf = rot_mat.mul_mat(*tf);
        tf.m[0][3] += used_pivot.x;
        tf.m[1][3] += used_pivot.y;
        tf.m[2][3] += used_pivot.z;
    }
}

/// Exact port of `GeometryNodeScaleInstances` (`node_geo_scale_instances.cc`).
pub fn scale_instances(
    instances: &mut InstanceSet,
    selection: Option<&[bool]>,
    scales: &[[f64; 3]],
    centers: &[[f64; 3]],
    local_space: &[bool],
) {
    for (i, tf) in instances.transforms.iter_mut().enumerate() {
        if !selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            continue;
        }
        let s = Vec3::from_array(scales.get(i).copied().or_else(|| scales.first().copied()).unwrap_or([1.0; 3]));
        let pivot = Vec3::from_array(centers.get(i).copied().or_else(|| centers.first().copied()).unwrap_or([0.0; 3]));
        let local = local_space.get(i).copied().or_else(|| local_space.first().copied()).unwrap_or(true);
        if local {
            *tf = tf.mul_mat(Mat4::from_translation(pivot));
            rescale_m4(tf, s);
            *tf = tf.mul_mat(Mat4::from_translation(-pivot));
        } else {
            let orig = *tf;
            let mut m = Mat4::from_translation(pivot);
            rescale_m4(&mut m, s);
            m = m.mul_mat(Mat4::from_translation(-pivot));
            *tf = m.mul_mat(orig);
        }
    }
}

/// Exact port of `GeometryNodeSetInstanceTransform` (`node_geo_set_instance_transform.cc`).
pub fn set_instance_transform(
    instances: &mut InstanceSet,
    selection: Option<&[bool]>,
    transforms: &[Mat4],
) {
    for (i, tf) in instances.transforms.iter_mut().enumerate() {
        if !selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            continue;
        }
        if let Some(&m) = transforms.get(i).or_else(|| transforms.first()) {
            *tf = m;
        }
    }
}

/// Exact port of `GeometryNodeInstanceTransform`.
pub fn instance_transform(instances: &InstanceSet) -> Vec<[f64; 16]> {
    instances.transforms.iter().copied().map(mat4_to_flat).collect()
}

/// Exact port of `GeometryNodeInputInstanceRotation` (`math::to_quaternion(math::normalize(M))`).
pub fn input_instance_rotation(instances: &InstanceSet) -> Vec<[f64; 4]> {
    instances.transforms.iter().copied().map(mat4_to_quat).collect()
}

/// Exact port of `GeometryNodeInputInstanceScale` (`math::to_scale<true>(M)`).
pub fn input_instance_scale(instances: &InstanceSet) -> Vec<[f64; 3]> {
    instances
        .transforms
        .iter()
        .copied()
        .map(|m| {
            let sign = if mat4_det3(m) < 0.0 { -1.0 } else { 1.0 };
            [
                mat4_col(m, 0).length() * sign,
                mat4_col(m, 1).length() * sign,
                mat4_col(m, 2).length() * sign,
            ]
        })
        .collect()
}

/// Exact port of `GeometryNodeInputInstanceBounds` (`node_geo_input_instance_bounds.cc`).
/// Returns `(min_bounds, max_bounds)` in each instance reference's local space.
pub fn input_instance_bounds(
    instances: &InstanceSet,
    use_radius: bool,
) -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    let ref_bounds: Vec<([f64; 3], [f64; 3])> = instances
        .references
        .iter()
        .map(|m| {
            if m.vertices.is_empty() {
                return ([0.0; 3], [0.0; 3]);
            }
            let radii = if use_radius {
                m.custom_attributes
                    .iter()
                    .find(|a| a.name == "radius" && a.domain == "POINT")
                    .and_then(|a| match &a.values {
                        A::Float(v) => Some(v.as_slice()),
                        _ => None,
                    })
            } else {
                None
            };
            let mut mn = [f64::INFINITY; 3];
            let mut mx = [f64::NEG_INFINITY; 3];
            for (vi, p) in m.vertices.iter().enumerate() {
                let r = radii
                    .and_then(|rs| rs.get(vi).copied())
                    .unwrap_or(0.0)
                    .max(0.0) as f64;
                for k in 0..3 {
                    mn[k] = mn[k].min(p[k] - r);
                    mx[k] = mx[k].max(p[k] + r);
                }
            }
            (mn, mx)
        })
        .collect();
    let mut mins = Vec::with_capacity(instances.len());
    let mut maxs = Vec::with_capacity(instances.len());
    for i in 0..instances.len() {
        let h = instances.reference_handles.get(i).copied().unwrap_or(0) as usize;
        let (mn, mx) = ref_bounds.get(h).copied().unwrap_or(([0.0; 3], [0.0; 3]));
        mins.push(mn);
        maxs.push(mx);
    }
    (mins, maxs)
}

/// Exact port of `GeometryNodeInputInstanceReference` (`.reference_index`).
pub fn input_instance_reference(instances: &InstanceSet) -> Vec<i32> {
    instances.reference_handles.clone()
}

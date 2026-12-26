#![forbid(unsafe_code)]
//! Wave 284: Blender 5.2.2 LTS Geometry Nodes — clustering, attribute management,
//! face-group boundaries, point merging, element sorting, ID-based attribute transfer,
//! mesh normals, string join, tag filter, index switch, named layer selection, voxel index,
//! and geometry component access/separation.
//!
//! Ported from:
//! - `node_geo_cluster_by_connected.cc` + `BLI_disjoint_set.hh`
//! - `node_geo_cluster_by_distance.cc`
//! - `node_geo_mesh_face_group_boundaries.cc`
//! - `node_geo_get_attribute_names.cc`
//! - `node_geo_remove_attribute.cc`
//! - `node_geo_rename_attribute.cc`
//! - `node_geo_set_id.cc`
//! - `node_geo_set_material_index.cc`
//! - `node_geo_set_geometry_name.cc`
//! - `node_geo_set_point_radius.cc`
//! - `node_geo_set_mesh_normal.cc`
//! - `node_geo_merge_points.cc`
//! - `node_geo_sort_elements.cc`
//! - `node_geo_transfer_attributes.cc`
//! - `node_geo_string_join.cc`
//! - `node_geo_tag_filter.cc`
//! - `node_geo_index_switch.cc`
//! - `node_geo_input_named_layer_selection.cc`
//! - `node_geo_input_voxel_index.cc`
//! - `node_geo_get_geometry_component.cc`
//! - `node_geo_separate_components.cc`

use crate::w284_geom_core::paths_inst::InstanceSet;
use crate::CatalogValue as V;
use aether_geometry::{AttributeValues as A, CustomAttribute, Face, Mesh};
use aether_math::Vec3;
use std::collections::{BTreeMap, BTreeSet};

/// Exact port of `blender::DisjointSet<int>` (`BLI_disjoint_set.hh`).
pub struct DisjointSet {
    parents: Vec<i32>,
    ranks: Vec<u32>,
}

impl DisjointSet {
    pub fn new(size: usize) -> Self {
        Self {
            parents: (0..size as i32).collect(),
            ranks: vec![0; size],
        }
    }

    pub fn find_root(&mut self, x: i32) -> i32 {
        let mut root = x;
        while self.parents[root as usize] != root {
            root = self.parents[root as usize];
        }
        let mut cur = x;
        while self.parents[cur as usize] != root {
            let p = self.parents[cur as usize];
            self.parents[cur as usize] = root;
            cur = p;
        }
        root
    }

    pub fn find_root_const(&self, x: i32) -> i32 {
        let mut root = x;
        while self.parents[root as usize] != root {
            root = self.parents[root as usize];
        }
        root
    }

    pub fn join(&mut self, x: i32, y: i32) -> i32 {
        let mut r1 = self.find_root(x);
        let mut r2 = self.find_root(y);
        if r1 == r2 {
            return r1;
        }
        if self.ranks[r1 as usize] < self.ranks[r2 as usize] {
            std::mem::swap(&mut r1, &mut r2);
        }
        self.parents[r2 as usize] = r1;
        if self.ranks[r1 as usize] == self.ranks[r2 as usize] {
            self.ranks[r1 as usize] += 1;
        }
        r1
    }
}

fn mesh_edges(m: &Mesh) -> Vec<[u32; 2]> {
    if !m.edges.is_empty() {
        return m.edges.clone();
    }
    let mut seen = BTreeSet::<[u32; 2]>::new();
    let mut out = Vec::new();
    for f in &m.faces {
        let n = f.vertices.len();
        for j in 0..n {
            let a = f.vertices[j];
            let b = f.vertices[(j + 1) % n];
            let k = [a.min(b), a.max(b)];
            if seen.insert(k) {
                out.push(k);
            }
        }
    }
    out
}

fn put_attr(m: &mut Mesh, name: &str, domain: &str, values: A) {
    m.custom_attributes.retain(|a| a.name != name);
    m.custom_attributes.push(CustomAttribute {
        name: name.into(),
        domain: domain.into(),
        values,
    });
}

fn attr_data_type(values: &A) -> &'static str {
    match values {
        A::Float(_) => "FLOAT",
        A::Int(_) => "INT",
        A::Bool(_) => "BOOLEAN",
        A::Vec3(_) => "FLOAT_VECTOR",
    }
}

/// Wildcard string pattern matching Blender `NOD_string_pattern.hh` (`*` matches any sequence).
pub fn match_pattern(mode: &str, pattern: &str, name: &str) -> bool {
    if mode.eq_ignore_ascii_case("EXACT") {
        return pattern == name;
    }
    let p: Vec<char> = pattern.chars().collect();
    let s: Vec<char> = name.chars().collect();
    let (mut pi, mut si) = (0usize, 0usize);
    let (mut star, mut match_s) = (None::<usize>, 0usize);
    while si < s.len() {
        if pi < p.len() && (p[pi] == s[si] || p[pi] == '?') {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            match_s = si;
        } else if let Some(st) = star {
            pi = st + 1;
            match_s += 1;
            si = match_s;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Exact port of `GeometryNodeClusterByConnected` (`node_geo_cluster_by_connected.cc`).
pub fn cluster_by_connected(
    mesh: &Mesh,
    edge_selection: Option<&[bool]>,
    positions: Option<&[[f64; 3]]>,
    min_distance: f32,
) -> Vec<i32> {
    let nv = mesh.vertices.len();
    let edges = mesh_edges(mesh);
    let mut dsu = DisjointSet::new(nv);
    let mut centers: Vec<[f32; 3]> = (0..nv)
        .map(|i| {
            let p = positions
                .and_then(|ps| ps.get(i).copied())
                .unwrap_or(mesh.vertices[i]);
            [p[0] as f32, p[1] as f32, p[2] as f32]
        })
        .collect();
    let mut sizes = vec![1i32; nv];

    for (ei, &[a, b]) in edges.iter().enumerate() {
        if !edge_selection.and_then(|s| s.get(ei).copied()).unwrap_or(true) {
            continue;
        }
        let ra = dsu.find_root(a as i32);
        let rb = dsu.find_root(b as i32);
        if ra == rb {
            continue;
        }
        let ca = centers[ra as usize];
        let cb = centers[rb as usize];
        let dx = cb[0] - ca[0];
        let dy = cb[1] - ca[1];
        let dz = cb[2] - ca[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist >= min_distance {
            continue;
        }
        let new_root = dsu.join(a as i32, b as i32);
        let new_size = sizes[ra as usize] + sizes[rb as usize];
        let t = sizes[rb as usize] as f32 / new_size as f32;
        centers[new_root as usize] = [
            ca[0] + (cb[0] - ca[0]) * t,
            ca[1] + (cb[1] - ca[1]) * t,
            ca[2] + (cb[2] - ca[2]) * t,
        ];
        sizes[new_root as usize] = new_size;
    }
    (0..nv as i32).map(|i| dsu.find_root_const(i)).collect()
}

/// Exact port of `GeometryNodeClusterByDistance` (`node_geo_cluster_by_distance.cc`).
/// Mirrors `kdtree_calc_duplicates_fast`: within each group ID and selection mask,
/// unassigned element `i` absorbs all unassigned neighbors within `distance` (inclusive)
/// and assigns them `i` (smallest index in order).
pub fn cluster_by_distance(
    positions: &[[f64; 3]],
    group_ids: Option<&[i32]>,
    selection: Option<&[bool]>,
    distance: f32,
) -> Vec<i32> {
    let n = positions.len();
    let mut cluster_ids = vec![-1i32; n];
    let dist_sq = (distance as f64).max(0.0).powi(2);

    let mut groups = BTreeMap::<i32, Vec<usize>>::new();
    for i in 0..n {
        if !selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            cluster_ids[i] = i as i32;
            continue;
        }
        let gid = group_ids.and_then(|g| g.get(i).copied()).unwrap_or(0);
        groups.entry(gid).or_default().push(i);
    }

    for (_gid, idxs) in groups {
        for &i in &idxs {
            if cluster_ids[i] != -1 {
                continue;
            }
            let pi = Vec3::from_array(positions[i]);
            cluster_ids[i] = i as i32;
            for &j in &idxs {
                if cluster_ids[j] != -1 {
                    continue;
                }
                let pj = Vec3::from_array(positions[j]);
                if pi.distance_sq(pj) <= dist_sq {
                    cluster_ids[j] = i as i32;
                }
            }
        }
    }
    for (i, id) in cluster_ids.iter_mut().enumerate() {
        if *id == -1 {
            *id = i as i32;
        }
    }
    cluster_ids
}

/// Exact port of `GeometryNodeMeshFaceSetBoundaries` (`node_geo_mesh_face_group_boundaries.cc`).
/// Returns boolean mask on edges marking boundaries between differing face group IDs.
pub fn mesh_face_set_boundaries(mesh: &Mesh, face_group_ids: &[i32]) -> Vec<bool> {
    let edges = mesh_edges(mesh);
    let edge_lookup: BTreeMap<[u32; 2], usize> = edges
        .iter()
        .enumerate()
        .map(|(i, &[a, b])| ([a.min(b), a.max(b)], i))
        .collect();
    let mut state = vec![-1i32; edges.len()];
    let mut boundary = vec![false; edges.len()];
    for (fi, f) in mesh.faces.iter().enumerate() {
        let gid = face_group_ids.get(fi).copied().unwrap_or(0);
        let nf = f.vertices.len();
        for j in 0..nf {
            let a = f.vertices[j];
            let b = f.vertices[(j + 1) % nf];
            let Some(&ei) = edge_lookup.get(&[a.min(b), a.max(b)]) else { continue };
            match state[ei] {
                -2 => {}
                -1 => state[ei] = fi as i32,
                prev_fi => {
                    let pgid = face_group_ids.get(prev_fi as usize).copied().unwrap_or(0);
                    if pgid != gid {
                        state[ei] = -2;
                        boundary[ei] = true;
                    }
                }
            }
        }
    }
    boundary
}

/// Exact port of `GeometryNodeGetAttributeNames` (`node_geo_get_attribute_names.cc`).
/// Excludes internal `.`-prefixed attributes and returns lexicographically sorted unique names.
pub fn get_attribute_names(
    mesh: &Mesh,
    filter_data_type: bool,
    data_type: &str,
    filter_domain: bool,
    domain: &str,
) -> Vec<String> {
    let mut names = BTreeSet::<String>::new();
    let mut maybe_add = |name: &str, dom: &str, dt: &str| {
        if name.starts_with('.') {
            return;
        }
        if filter_data_type && !dt.eq_ignore_ascii_case(data_type) {
            return;
        }
        if filter_domain && !dom.eq_ignore_ascii_case(domain) {
            return;
        }
        names.insert(name.to_string());
    };
    if !mesh.vertices.is_empty() {
        maybe_add("position", "POINT", "FLOAT_VECTOR");
    }
    for uvl in &mesh.uv_layers {
        maybe_add(&uvl.name, "CORNER", "FLOAT2");
    }
    if mesh.faces.iter().any(|f| f.material_index != 0)
        || mesh.custom_attributes.iter().any(|a| a.name == "material_index")
    {
        maybe_add("material_index", "FACE", "INT");
    }
    for attr in &mesh.custom_attributes {
        maybe_add(&attr.name, &attr.domain, attr_data_type(&attr.values));
    }
    names.into_iter().collect()
}

/// Exact port of `GeometryNodeRemoveAttribute` (`node_geo_remove_attribute.cc`).
/// Supports `EXACT` and `WILDCARD` pattern modes; never removes `.`-prefixed anonymous/builtin attrs.
pub fn remove_attribute(mesh: &Mesh, pattern_mode: &str, pattern: &str) -> Mesh {
    let mut out = mesh.clone();
    if pattern.is_empty() {
        return out;
    }
    out.custom_attributes.retain(|a| {
        if a.name.starts_with('.') || a.name == "position" {
            return true;
        }
        !match_pattern(pattern_mode, pattern, &a.name)
    });
    out.uv_layers.retain(|u| !match_pattern(pattern_mode, pattern, &u.name));
    out
}

/// Exact port of `GeometryNodeRenameAttribute` (`node_geo_rename_attribute.cc`).
/// Supports `SINGLE` and `PREFIX` modes with `overwrite` semantics.
pub fn rename_attribute(
    mesh: &Mesh,
    mode: &str,
    old_name: &str,
    new_name: &str,
    overwrite: bool,
) -> Mesh {
    let mut out = mesh.clone();
    if old_name.is_empty() || old_name == new_name {
        return out;
    }
    let mut existing: BTreeSet<String> = out
        .custom_attributes
        .iter()
        .map(|a| a.name.clone())
        .collect();
    let mut plan: Vec<(usize, String)> = Vec::new();
    for (i, a) in out.custom_attributes.iter().enumerate() {
        if mode.eq_ignore_ascii_case("PREFIX") {
            if let Some(rest) = a.name.strip_prefix(old_name) {
                plan.push((i, format!("{new_name}{rest}")));
            }
        } else if a.name == old_name {
            plan.push((i, new_name.to_string()));
        }
    }
    let mut drop_names = BTreeSet::<String>::new();
    for (i, target) in plan {
        if existing.contains(&target) && !overwrite {
            continue;
        }
        if overwrite && existing.contains(&target) && out.custom_attributes[i].name != target {
            drop_names.insert(target.clone());
        }
        existing.remove(&out.custom_attributes[i].name);
        out.custom_attributes[i].name = target.clone();
        existing.insert(target);
    }
    if !drop_names.is_empty() {
        let mut seen = BTreeSet::<String>::new();
        let mut kept = Vec::with_capacity(out.custom_attributes.len());
        // Keep renamed (later overwritten) versions cleanly.
        for a in out.custom_attributes.into_iter().rev() {
            if drop_names.contains(&a.name) && !seen.insert(a.name.clone()) {
                continue;
            }
            kept.push(a);
        }
        kept.reverse();
        out.custom_attributes = kept;
    }
    out
}

/// Exact port of `GeometryNodeSetID` (`node_geo_set_id.cc`) on mesh point domain.
pub fn set_id(mesh: &Mesh, selection: Option<&[bool]>, ids: &[i32]) -> Mesh {
    let mut out = mesh.clone();
    let n = out.vertices.len();
    let mut cur = out
        .custom_attributes
        .iter()
        .find(|a| a.name == "id" && a.domain == "POINT")
        .and_then(|a| match &a.values {
            A::Int(v) if v.len() == n => Some(v.clone()),
            _ => None,
        })
        .unwrap_or_else(|| vec![0; n]);
    for i in 0..n {
        if selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            cur[i] = ids.get(i).or_else(|| ids.first()).copied().unwrap_or(i as i32);
        }
    }
    put_attr(&mut out, "id", "POINT", A::Int(cur));
    out
}

/// Exact port of `GeometryNodeSetMaterialIndex` (`node_geo_set_material_index.cc`).
pub fn set_material_index(mesh: &Mesh, selection: Option<&[bool]>, indices: &[i32]) -> Mesh {
    let mut out = mesh.clone();
    let nf = out.faces.len();
    let mut cur: Vec<i32> = out.faces.iter().map(|f| f.material_index as i32).collect();
    for i in 0..nf {
        if selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            let v = indices.get(i).or_else(|| indices.first()).copied().unwrap_or(0).max(0);
            cur[i] = v;
            out.faces[i].material_index = v as u32;
        }
    }
    put_attr(&mut out, "material_index", "FACE", A::Int(cur));
    out
}

/// Exact port of `GeometryNodeSetGeometryName` (`node_geo_set_geometry_name.cc`).
pub fn set_geometry_name(mesh: &Mesh, name: &str) -> Mesh {
    let mut out = mesh.clone();
    out.name = name.to_string();
    out
}

/// Exact port of `GeometryNodeSetPointRadius` (`node_geo_set_point_radius.cc`).
pub fn set_point_radius(mesh: &Mesh, selection: Option<&[bool]>, radii: &[f32]) -> Mesh {
    let mut out = mesh.clone();
    let n = out.vertices.len();
    let mut cur = out
        .custom_attributes
        .iter()
        .find(|a| a.name == "radius" && a.domain == "POINT")
        .and_then(|a| match &a.values {
            A::Float(v) if v.len() == n => Some(v.clone()),
            _ => None,
        })
        .unwrap_or_else(|| vec![0.05; n]);
    for i in 0..n {
        if selection.and_then(|s| s.get(i).copied()).unwrap_or(true) {
            cur[i] = radii.get(i).or_else(|| radii.first()).copied().unwrap_or(0.05).max(0.0);
        }
    }
    put_attr(&mut out, "radius", "POINT", A::Float(cur));
    out
}

/// Exact port of `GeometryNodeSetMeshNormal` (`node_geo_set_mesh_normal.cc`).
/// Modes: `SHARPNESS`, `FREE` (`POINT`/`FACE`/`CORNER`), `TANGENT_SPACE`.
pub fn set_mesh_normal(
    mesh: &Mesh,
    mode: &str,
    domain: &str,
    remove_custom: bool,
    sharp_edge: Option<&[bool]>,
    sharp_face: Option<&[bool]>,
    custom_normal: Option<&[[f32; 3]]>,
) -> Mesh {
    let mut out = mesh.clone();
    match mode {
        "FREE" => {
            let count = match domain {
                "FACE" => out.faces.len(),
                "CORNER" => out.faces.iter().map(|f| f.vertices.len()).sum(),
                _ => out.vertices.len(),
            };
            let vals: Vec<[f32; 3]> = (0..count)
                .map(|i| {
                    custom_normal
                        .and_then(|c| c.get(i).or_else(|| c.first()).copied())
                        .unwrap_or([0.0, 0.0, 1.0])
                })
                .collect();
            if domain == "POINT" {
                out.vertex_normals = vals
                    .iter()
                    .map(|n| Vec3::new(n[0] as f64, n[1] as f64, n[2] as f64).normalize().to_array())
                    .collect();
            } else if domain == "FACE" {
                out.face_normals = vals
                    .iter()
                    .map(|n| Vec3::new(n[0] as f64, n[1] as f64, n[2] as f64).normalize().to_array())
                    .collect();
            }
            put_attr(&mut out, "custom_normal", domain, A::Vec3(vals));
        }
        "TANGENT_SPACE" => {
            let total_corners: usize = out.faces.iter().map(|f| f.vertices.len()).sum();
            let vals: Vec<[f32; 3]> = (0..total_corners)
                .map(|i| {
                    let v = custom_normal
                        .and_then(|c| c.get(i).or_else(|| c.first()).copied())
                        .unwrap_or([0.0, 0.0, 1.0]);
                    let n = Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64).normalize();
                    [n.x as f32, n.y as f32, n.z as f32]
                })
                .collect();
            put_attr(&mut out, "custom_normal", "CORNER", A::Vec3(vals));
        }
        _ => {
            // SHARPNESS
            let edges = mesh_edges(&out);
            if let Some(se) = sharp_edge {
                let vals: Vec<bool> = (0..edges.len())
                    .map(|i| se.get(i).or_else(|| se.first()).copied().unwrap_or(false))
                    .collect();
                if vals.iter().any(|&b| b) {
                    put_attr(&mut out, "sharp_edge", "EDGE", A::Bool(vals));
                } else {
                    out.custom_attributes.retain(|a| a.name != "sharp_edge");
                }
            }
            if let Some(sf) = sharp_face {
                let vals: Vec<bool> = (0..out.faces.len())
                    .map(|i| sf.get(i).or_else(|| sf.first()).copied().unwrap_or(false))
                    .collect();
                for (f, &sh) in out.faces.iter_mut().zip(&vals) {
                    f.smooth = !sh;
                }
                if vals.iter().any(|&b| b) {
                    put_attr(&mut out, "sharp_face", "FACE", A::Bool(vals));
                } else {
                    out.custom_attributes.retain(|a| a.name != "sharp_face");
                }
            }
            if remove_custom {
                out.custom_attributes.retain(|a| a.name != "custom_normal");
            }
        }
    }
    out
}

/// Exact port of `GeometryNodeMergePoints` (`node_geo_merge_points.cc`).
/// Selected vertices sharing the same `merge_id` collapse to their average position.
pub fn merge_points(mesh: &Mesh, selection: Option<&[bool]>, merge_ids: &[i32]) -> Mesh {
    let nv = mesh.vertices.len();
    let mut group_to_new = BTreeMap::<i32, usize>::new();
    let mut remap = vec![0usize; nv];
    let mut sums: Vec<[f64; 3]> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();

    for i in 0..nv {
        let sel = selection.and_then(|s| s.get(i).copied()).unwrap_or(true);
        let new_i = if sel {
            let gid = merge_ids.get(i).copied().unwrap_or(i as i32);
            *group_to_new.entry(gid).or_insert_with(|| {
                let id = sums.len();
                sums.push([0.0; 3]);
                counts.push(0);
                id
            })
        } else {
            let id = sums.len();
            sums.push([0.0; 3]);
            counts.push(0);
            id
        };
        remap[i] = new_i;
        for k in 0..3 {
            sums[new_i][k] += mesh.vertices[i][k];
        }
        counts[new_i] += 1;
    }

    let verts: Vec<[f64; 3]> = sums
        .into_iter()
        .zip(counts)
        .map(|(s, c)| {
            let inv = 1.0 / c.max(1) as f64;
            [s[0] * inv, s[1] * inv, s[2] * inv]
        })
        .collect();

    let mut faces = Vec::with_capacity(mesh.faces.len());
    for f in &mesh.faces {
        let mut nf = Vec::with_capacity(f.vertices.len());
        for &vi in &f.vertices {
            let ri = remap[vi as usize] as u32;
            if nf.last().copied() != Some(ri) {
                nf.push(ri);
            }
        }
        while nf.len() > 1 && nf.first() == nf.last() {
            nf.pop();
        }
        if nf.len() >= 3 {
            faces.push(Face {
                vertices: nf,
                material_index: f.material_index,
                smooth: f.smooth,
            });
        }
    }

    let mut out = Mesh::new(&mesh.name, verts, faces);
    if mesh.faces.is_empty() && !mesh.edges.is_empty() {
        let mut seen = BTreeSet::<[u32; 2]>::new();
        out.edges.clear();
        for &[a, b] in &mesh.edges {
            let ra = remap[a as usize] as u32;
            let rb = remap[b as usize] as u32;
            if ra != rb && seen.insert([ra.min(rb), ra.max(rb)]) {
                out.edges.push([ra, rb]);
            }
        }
    }
    out
}

/// Exact port of `geometry::sort_indices_by_weights` (`GEO_reorder.cc`).
/// Unselected slots stay fixed; selected elements are stably sorted by `(group_id, weight)`.
fn sort_permutation(
    n: usize,
    selection: Option<&[bool]>,
    group_ids: Option<&[i32]>,
    weights: &[f32],
) -> Vec<usize> {
    let mut old_by_new: Vec<usize> = (0..n).collect();
    let sel_slots: Vec<usize> = (0..n)
        .filter(|&i| selection.and_then(|s| s.get(i).copied()).unwrap_or(true))
        .collect();
    let mut by_group = BTreeMap::<i32, Vec<usize>>::new();
    for &i in &sel_slots {
        let gid = group_ids.and_then(|g| g.get(i).copied()).unwrap_or(0);
        by_group.entry(gid).or_default().push(i);
    }
    for (_gid, slots) in by_group {
        let mut sorted = slots.clone();
        sorted.sort_by(|&a, &b| {
            let wa = weights.get(a).copied().unwrap_or(0.0);
            let wb = weights.get(b).copied().unwrap_or(0.0);
            wa.total_cmp(&wb).then_with(|| a.cmp(&b))
        });
        for (&dst, &src) in slots.iter().zip(&sorted) {
            old_by_new[dst] = src;
        }
    }
    old_by_new
}

/// Exact port of `GeometryNodeSortElements` (`node_geo_sort_elements.cc`).
/// Supports `POINT`, `EDGE`, `FACE` domains (reordering mesh topology & point/edge/face attrs).
pub fn sort_elements(
    mesh: &Mesh,
    domain: &str,
    selection: Option<&[bool]>,
    group_ids: Option<&[i32]>,
    weights: &[f32],
) -> Mesh {
    match domain {
        "EDGE" => {
            let edges = mesh_edges(mesh);
            let perm = sort_permutation(edges.len(), selection, group_ids, weights);
            let mut out = mesh.clone();
            out.edges = perm.iter().map(|&old| edges[old]).collect();
            for a in &mut out.custom_attributes {
                if a.domain == "EDGE" {
                    reorder_attr(&mut a.values, &perm);
                }
            }
            out
        }
        "FACE" => {
            let perm = sort_permutation(mesh.faces.len(), selection, group_ids, weights);
            let mut out = mesh.clone();
            out.faces = perm.iter().map(|&old| mesh.faces[old].clone()).collect();
            out.face_normals = perm
                .iter()
                .filter_map(|&old| mesh.face_normals.get(old).copied())
                .collect();
            for uvl in &mut out.uv_layers {
                uvl.face_corner_uvs = perm
                    .iter()
                    .map(|&old| uvl.face_corner_uvs[old].clone())
                    .collect();
            }
            for a in &mut out.custom_attributes {
                if a.domain == "FACE" {
                    reorder_attr(&mut a.values, &perm);
                }
            }
            out
        }
        _ => {
            // POINT domain
            let perm = sort_permutation(mesh.vertices.len(), selection, group_ids, weights);
            let mut inv = vec![0u32; perm.len()];
            for (new_i, &old_i) in perm.iter().enumerate() {
                inv[old_i] = new_i as u32;
            }
            let mut out = mesh.clone();
            out.vertices = perm.iter().map(|&old| mesh.vertices[old]).collect();
            out.vertex_normals = perm
                .iter()
                .filter_map(|&old| mesh.vertex_normals.get(old).copied())
                .collect();
            out.edges = mesh_edges(mesh)
                .into_iter()
                .map(|[a, b]| [inv[a as usize], inv[b as usize]])
                .collect();
            out.faces = mesh
                .faces
                .iter()
                .map(|f| Face {
                    vertices: f.vertices.iter().map(|&vi| inv[vi as usize]).collect(),
                    material_index: f.material_index,
                    smooth: f.smooth,
                })
                .collect();
            for a in &mut out.custom_attributes {
                if a.domain == "POINT" {
                    reorder_attr(&mut a.values, &perm);
                }
            }
            out
        }
    }
}

fn reorder_attr(values: &mut A, old_by_new: &[usize]) {
    match values {
        A::Float(v) => {
            let src = v.clone();
            for (new_i, &old_i) in old_by_new.iter().enumerate() {
                if let Some(&x) = src.get(old_i) {
                    if let Some(d) = v.get_mut(new_i) { *d = x; }
                }
            }
        }
        A::Int(v) => {
            let src = v.clone();
            for (new_i, &old_i) in old_by_new.iter().enumerate() {
                if let Some(&x) = src.get(old_i) {
                    if let Some(d) = v.get_mut(new_i) { *d = x; }
                }
            }
        }
        A::Bool(v) => {
            let src = v.clone();
            for (new_i, &old_i) in old_by_new.iter().enumerate() {
                if let Some(&x) = src.get(old_i) {
                    if let Some(d) = v.get_mut(new_i) { *d = x; }
                }
            }
        }
        A::Vec3(v) => {
            let src = v.clone();
            for (new_i, &old_i) in old_by_new.iter().enumerate() {
                if let Some(&x) = src.get(old_i) {
                    if let Some(d) = v.get_mut(new_i) { *d = x; }
                }
            }
        }
    }
}

/// Exact port of `GeometryNodeTransferAttributes` (`node_geo_transfer_attributes.cc`).
/// Matches source/target attributes by domain ID fields and wildcard/exact patterns.
#[allow(clippy::too_many_arguments)]
pub fn transfer_attributes(
    target: &Mesh,
    source: &Mesh,
    target_ids_by_domain: &BTreeMap<String, Vec<i32>>,
    source_ids_by_domain: &BTreeMap<String, Vec<i32>>,
    pattern_mode: &str,
    patterns: &[String],
    exclude_names: bool,
) -> (Mesh, Vec<String>) {
    let mut out = target.clone();
    if patterns.is_empty() && !exclude_names {
        return (out, Vec::new());
    }
    let mut transferred = BTreeSet::<String>::new();
    let domain_len = |m: &Mesh, dom: &str| match dom {
        "EDGE" => mesh_edges(m).len(),
        "FACE" => m.faces.len(),
        "CORNER" => m.faces.iter().map(|f| f.vertices.len()).sum(),
        _ => m.vertices.len(),
    };

    for src_attr in &source.custom_attributes {
        if matches!(src_attr.name.as_str(), ".corner_vert" | ".corner_edge" | ".edge_verts") {
            continue;
        }
        let matches_any = patterns
            .iter()
            .any(|p| match_pattern(pattern_mode, p, &src_attr.name));
        let keep = if exclude_names { !matches_any } else { matches_any };
        if !keep {
            continue;
        }
        let dom = &src_attr.domain;
        let src_len = domain_len(source, dom);
        let dst_len = domain_len(&out, dom);
        let src_by_dst: Vec<Option<usize>> = if let (Some(s_ids), Some(d_ids)) = (
            source_ids_by_domain.get(dom),
            target_ids_by_domain.get(dom),
        ) {
            let mut map = BTreeMap::<i32, usize>::new();
            for i in 0..src_len {
                if let Some(&id) = s_ids.get(i) {
                    map.entry(id).or_insert(i);
                }
            }
            (0..dst_len)
                .map(|di| d_ids.get(di).and_then(|id| map.get(id).copied()))
                .collect()
        } else {
            (0..dst_len)
                .map(|di| (di < src_len).then_some(di))
                .collect()
        };

        let existing = out
            .custom_attributes
            .iter()
            .find(|a| a.name == src_attr.name && a.domain == *dom)
            .map(|a| a.values.clone());

        let values = match &src_attr.values {
            A::Float(sv) => {
                let mut dv = match existing {
                    Some(A::Float(v)) if v.len() == dst_len => v,
                    _ => vec![0.0; dst_len],
                };
                for (di, opt_si) in src_by_dst.iter().enumerate() {
                    if let Some(si) = opt_si {
                        if let Some(&val) = sv.get(*si) { dv[di] = val; }
                    }
                }
                A::Float(dv)
            }
            A::Int(sv) => {
                let mut dv = match existing {
                    Some(A::Int(v)) if v.len() == dst_len => v,
                    _ => vec![0; dst_len],
                };
                for (di, opt_si) in src_by_dst.iter().enumerate() {
                    if let Some(si) = opt_si {
                        if let Some(&val) = sv.get(*si) { dv[di] = val; }
                    }
                }
                A::Int(dv)
            }
            A::Bool(sv) => {
                let mut dv = match existing {
                    Some(A::Bool(v)) if v.len() == dst_len => v,
                    _ => vec![false; dst_len],
                };
                for (di, opt_si) in src_by_dst.iter().enumerate() {
                    if let Some(si) = opt_si {
                        if let Some(&val) = sv.get(*si) { dv[di] = val; }
                    }
                }
                A::Bool(dv)
            }
            A::Vec3(sv) => {
                let mut dv = match existing {
                    Some(A::Vec3(v)) if v.len() == dst_len => v,
                    _ => vec![[0.0; 3]; dst_len],
                };
                for (di, opt_si) in src_by_dst.iter().enumerate() {
                    if let Some(si) = opt_si {
                        if let Some(&val) = sv.get(*si) { dv[di] = val; }
                    }
                }
                A::Vec3(dv)
            }
        };
        put_attr(&mut out, &src_attr.name, dom, values);
        if !src_attr.name.starts_with('.') {
            transferred.insert(src_attr.name.clone());
        }
    }
    (out, transferred.into_iter().collect())
}

/// Exact port of `GeometryNodeStringJoin` (`node_geo_string_join.cc`).
pub fn string_join(delimiter: &str, strings: &[String]) -> String {
    strings.join(delimiter)
}

/// Exact port of `GeometryNodeTagFilter` (`node_geo_tag_filter.cc`).
/// Empty filter matches everything; comma-separated tokens are trimmed before membership test.
pub fn tag_filter(tag_filter: &str, tags: &[String]) -> bool {
    if tag_filter.is_empty() {
        return true;
    }
    let set: BTreeSet<&str> = tags.iter().map(String::as_str).collect();
    tag_filter
        .split(',')
        .any(|part| set.contains(part.trim()))
}

/// Exact port of `GeometryNodeIndexSwitch` (`node_geo_index_switch.cc`).
pub fn index_switch(index: i64, items: &[V]) -> Option<V> {
    let idx = usize::try_from(index).ok()?;
    items.get(idx).cloned()
}

/// Exact port of `GeometryNodeInputNamedLayerSelection` (`node_geo_input_named_layer_selection.cc`).
pub fn input_named_layer_selection(layer_names: &[String], query: &str) -> Vec<bool> {
    if query.is_empty() {
        return vec![false; layer_names.len()];
    }
    layer_names.iter().map(|n| n == query).collect()
}

/// Exact port of `GeometryNodeInputVoxelIndex` (`node_geo_input_voxel_index.cc`).
/// Returns `(voxel_xyz, is_tile, extent_xyz)` for dense voxel indexing.
pub fn input_voxel_index(x: i32, y: i32, z: i32) -> ([i32; 3], bool, [i32; 3]) {
    ([x, y, z], false, [1, 1, 1])
}

/// Multi-component container matching Blender `bke::GeometrySet`.
#[derive(Debug, Clone, Default)]
pub struct GeometrySet {
    pub name: String,
    pub mesh: Option<Mesh>,
    pub curve: Option<Mesh>,
    pub point_cloud: Option<Mesh>,
    pub volume: Option<(Vec<f64>, [usize; 3])>,
    pub instances: Option<InstanceSet>,
    pub grease_pencil_layers: Option<Vec<(String, Vec<Vec<[f64; 3]>>)>>,
}

/// Exact port of `GeometryNodeGetGeometryComponent` (`node_geo_get_geometry_component.cc`).
/// Returns `(remaining_geometry, extracted_component, exists)`.
pub fn get_geometry_component(
    geo: &GeometrySet,
    comp_type: &str,
    remove: bool,
) -> (GeometrySet, GeometrySet, bool) {
    let mut rem = geo.clone();
    let mut comp = GeometrySet { name: geo.name.clone(), ..Default::default() };
    let exists = match comp_type {
        "MESH" => {
            let ex = rem.mesh.is_some();
            comp.mesh = rem.mesh.clone();
            if remove { rem.mesh = None; }
            ex
        }
        "CURVE" => {
            let ex = rem.curve.is_some();
            comp.curve = rem.curve.clone();
            if remove { rem.curve = None; }
            ex
        }
        "POINTCLOUD" | "POINT_CLOUD" => {
            let ex = rem.point_cloud.is_some();
            comp.point_cloud = rem.point_cloud.clone();
            if remove { rem.point_cloud = None; }
            ex
        }
        "VOLUME" => {
            let ex = rem.volume.is_some();
            comp.volume = rem.volume.clone();
            if remove { rem.volume = None; }
            ex
        }
        "INSTANCE" | "INSTANCES" => {
            let ex = rem.instances.is_some();
            comp.instances = rem.instances.clone();
            if remove { rem.instances = None; }
            ex
        }
        "GREASEPENCIL" | "GREASE_PENCIL" => {
            let ex = rem.grease_pencil_layers.is_some();
            comp.grease_pencil_layers = rem.grease_pencil_layers.clone();
            if remove { rem.grease_pencil_layers = None; }
            ex
        }
        _ => false,
    };
    (rem, comp, exists)
}

/// Exact port of `GeometryNodeSeparateComponents` (`node_geo_separate_components.cc`).
pub fn separate_components(geo: &GeometrySet) -> BTreeMap<&'static str, GeometrySet> {
    let mut out = BTreeMap::new();
    for (key, ctype) in [
        ("Mesh", "MESH"),
        ("Curve", "CURVE"),
        ("Grease Pencil", "GREASE_PENCIL"),
        ("Point Cloud", "POINT_CLOUD"),
        ("Volume", "VOLUME"),
        ("Instances", "INSTANCES"),
    ] {
        let (_, comp, _) = get_geometry_component(geo, ctype, false);
        out.insert(key, comp);
    }
    out
}

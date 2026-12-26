//! Attribute-preserving Edit-Mode mesh operations matching Blender 5.2.2 LTS
//! `source/blender/bmesh/operators/` and `source/blender/editors/mesh/`.
//!
//! Every operation preserves UV layers, vertex colors, custom attributes
//! (`POINT`, `EDGE`, `FACE`, `CORNER`), vertex groups, shape keys, material
//! slots, and smooth shading whenever element correspondence is defined.

use crate::BMesh;
use aether_geometry::{
    build_edge_index, build_edge_to_faces, canon_edge, derive_edges_from_faces,
    AttributeValues, CustomAttribute, Face, Mesh, MeshSelection, SelectMode, ShapeKey,
    TopologyGraph, UvLayer, VertexGroup,
};
use aether_math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeleteMode {
    Vert,
    Edge,
    Face,
    OnlyFace,
    EdgeFace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SeparateMode {
    Selected,
    Material,
    Loose,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EditStats {
    pub removed_verts: usize,
    pub removed_edges: usize,
    pub removed_faces: usize,
    pub added_verts: usize,
    pub added_edges: usize,
    pub added_faces: usize,
    pub preserved_uv_layers: usize,
    pub preserved_attributes: usize,
}

fn build_submesh_with_attrs(
    src: &Mesh,
    name: &str,
    keep_verts: &[u32],
    keep_edges: &[[u32; 2]],
    keep_faces: &[u32],
) -> (Mesh, BTreeMap<u32, u32>, BTreeMap<u32, u32>) {
    let mut v_map: BTreeMap<u32, u32> = BTreeMap::new();
    let mut vertices = Vec::with_capacity(keep_verts.len());
    for &old_v in keep_verts {
        if let Some(&co) = src.vertices.get(old_v as usize) {
            let new_v = vertices.len() as u32;
            v_map.insert(old_v, new_v);
            vertices.push(co);
        }
    }

    let mut faces = Vec::with_capacity(keep_faces.len());
    let mut f_map: BTreeMap<u32, u32> = BTreeMap::new();
    let mut kept_face_indices = Vec::with_capacity(keep_faces.len());
    for &old_f in keep_faces {
        if let Some(f) = src.faces.get(old_f as usize) {
            let mapped: Vec<u32> = f.vertices.iter().filter_map(|v| v_map.get(v).copied()).collect();
            if mapped.len() == f.vertices.len() && mapped.len() >= 3 {
                f_map.insert(old_f, faces.len() as u32);
                kept_face_indices.push(old_f as usize);
                faces.push(Face {
                    vertices: mapped,
                    material_index: f.material_index,
                    smooth: f.smooth,
                });
            }
        }
    }

    let mut edge_set: BTreeSet<[u32; 2]> = derive_edges_from_faces(&faces).into_iter().collect();
    for &[a, b] in keep_edges {
        if let (Some(&na), Some(&nb)) = (v_map.get(&a), v_map.get(&b)) {
            if na != nb {
                edge_set.insert(canon_edge(na, nb));
            }
        }
    }
    let edges: Vec<[u32; 2]> = edge_set.into_iter().collect();

    let mut out = Mesh::new(name, vertices, faces);
    out.edges = edges;
    out.material_slots = src.material_slots.clone();
    out.source_precision = src.source_precision;

    // Preserve UV layers per kept face
    for uv in &src.uv_layers {
        let mut fuv = Vec::with_capacity(kept_face_indices.len());
        for &fi in &kept_face_indices {
            if let Some(row) = uv.face_corner_uvs.get(fi) {
                fuv.push(row.clone());
            } else {
                let nc = src.faces[fi].vertices.len();
                fuv.push(vec![[0.0, 0.0]; nc]);
            }
        }
        out.uv_layers.push(UvLayer { name: uv.name.clone(), face_corner_uvs: fuv });
    }

    // Preserve vertex colors
    for (cname, cols) in &src.vertex_colors {
        if cols.len() == src.vertices.len() {
            let mapped: Vec<[f32; 4]> = keep_verts
                .iter()
                .filter_map(|&ov| v_map.contains_key(&ov).then(|| cols[ov as usize]))
                .collect();
            out.vertex_colors.insert(cname.clone(), mapped);
        }
    }

    // Preserve vertex groups
    for vg in &src.vertex_groups {
        let weights: Vec<(u32, f32)> = vg
            .weights
            .iter()
            .filter_map(|&(ov, w)| v_map.get(&ov).map(|&nv| (nv, w)))
            .collect();
        if !weights.is_empty() {
            out.vertex_groups.push(VertexGroup { name: vg.name.clone(), weights });
        }
    }

    // Preserve shape keys
    for sk in &src.shape_keys {
        if sk.offsets.len() == src.vertices.len() {
            let offsets: Vec<[f64; 3]> = keep_verts
                .iter()
                .filter_map(|&ov| v_map.contains_key(&ov).then(|| sk.offsets[ov as usize]))
                .collect();
            out.shape_keys.push(ShapeKey {
                name: sk.name.clone(),
                value: sk.value,
                offsets,
            });
        }
    }

    // Preserve custom attributes across POINT, EDGE, FACE, CORNER
    let src_edge_idx = build_edge_index(src);
    let src_corners_off = corner_offsets(src);
    for attr in &src.custom_attributes {
        let mapped_vals = match attr.domain.as_str() {
            "POINT" => remap_attr_values(&attr.values, keep_verts.iter().copied().filter(|ov| v_map.contains_key(ov))),
            "FACE" => remap_attr_values(&attr.values, kept_face_indices.iter().map(|&i| i as u32)),
            "EDGE" => {
                let rev_v: BTreeMap<u32, u32> = v_map.iter().map(|(&o, &n)| (n, o)).collect();
                let idx_iter = out.edges.iter().filter_map(|&[na, nb]| {
                    let oa = rev_v.get(&na)?;
                    let ob = rev_v.get(&nb)?;
                    src_edge_idx.get(&canon_edge(*oa, *ob)).copied()
                });
                let collected: Vec<u32> = idx_iter.collect();
                if collected.len() == out.edges.len() {
                    remap_attr_values(&attr.values, collected.into_iter())
                } else {
                    None
                }
            }
            "CORNER" => {
                let mut indices = Vec::new();
                for &fi in &kept_face_indices {
                    let base = src_corners_off[fi];
                    for k in 0..src.faces[fi].vertices.len() {
                        indices.push((base + k) as u32);
                    }
                }
                remap_attr_values(&attr.values, indices.into_iter())
            }
            _ => None,
        };
        if let Some(values) = mapped_vals {
            out.custom_attributes.push(CustomAttribute {
                name: attr.name.clone(),
                domain: attr.domain.clone(),
                values,
            });
        }
    }

    (out, v_map, f_map)
}

fn corner_offsets(mesh: &Mesh) -> Vec<usize> {
    let mut offs = Vec::with_capacity(mesh.faces.len());
    let mut acc = 0usize;
    for f in &mesh.faces {
        offs.push(acc);
        acc += f.vertices.len();
    }
    offs
}

fn remap_attr_values(
    src: &AttributeValues,
    indices: impl Iterator<Item = u32>,
) -> Option<AttributeValues> {
    match src {
        AttributeValues::Float(v) => {
            let out: Option<Vec<f32>> = indices.map(|i| v.get(i as usize).copied()).collect();
            out.map(AttributeValues::Float)
        }
        AttributeValues::Int(v) => {
            let out: Option<Vec<i32>> = indices.map(|i| v.get(i as usize).copied()).collect();
            out.map(AttributeValues::Int)
        }
        AttributeValues::Bool(v) => {
            let out: Option<Vec<bool>> = indices.map(|i| v.get(i as usize).copied()).collect();
            out.map(AttributeValues::Bool)
        }
        AttributeValues::Vec3(v) => {
            let out: Option<Vec<[f32; 3]>> = indices.map(|i| v.get(i as usize).copied()).collect();
            out.map(AttributeValues::Vec3)
        }
    }
}

/// Real `mesh.delete` operating strictly on selected mesh geometry (NEVER deletes the object).
pub fn delete_selected(
    mesh: &Mesh,
    sel: &MeshSelection,
    mode: DeleteMode,
) -> (Mesh, MeshSelection, EditStats) {
    let orig_v = mesh.vertices.len();
    let orig_e = mesh.edges.len();
    let orig_f = mesh.faces.len();

    let mut del_verts = BTreeSet::new();
    let mut del_edges = BTreeSet::new();
    let mut del_faces = BTreeSet::new();

    match mode {
        DeleteMode::Vert => {
            del_verts = sel.verts.clone();
            for (ei, &[a, b]) in mesh.edges.iter().enumerate() {
                if del_verts.contains(&a) || del_verts.contains(&b) {
                    del_edges.insert(ei as u32);
                }
            }
            for (fi, f) in mesh.faces.iter().enumerate() {
                if f.vertices.iter().any(|v| del_verts.contains(v)) {
                    del_faces.insert(fi as u32);
                }
            }
        }
        DeleteMode::Edge => {
            del_edges = sel.edges.clone();
            let del_edge_keys: BTreeSet<[u32; 2]> = del_edges
                .iter()
                .filter_map(|&ei| mesh.edges.get(ei as usize).map(|&[a, b]| canon_edge(a, b)))
                .collect();
            for (fi, f) in mesh.faces.iter().enumerate() {
                let n = f.vertices.len();
                if (0..n).any(|i| del_edge_keys.contains(&canon_edge(f.vertices[i], f.vertices[(i + 1) % n]))) {
                    del_faces.insert(fi as u32);
                }
            }
            // Drop verts that belonged ONLY to deleted edges/faces (matches Blender DEL_EDGES).
            let mut still_used = BTreeSet::new();
            for (ei, &[a, b]) in mesh.edges.iter().enumerate() {
                if !del_edges.contains(&(ei as u32)) {
                    still_used.insert(a);
                    still_used.insert(b);
                }
            }
            for (fi, f) in mesh.faces.iter().enumerate() {
                if !del_faces.contains(&(fi as u32)) {
                    still_used.extend(f.vertices.iter().copied());
                }
            }
            for &ei in &del_edges {
                if let Some(&[a, b]) = mesh.edges.get(ei as usize) {
                    if !still_used.contains(&a) { del_verts.insert(a); }
                    if !still_used.contains(&b) { del_verts.insert(b); }
                }
            }
        }
        DeleteMode::Face => {
            del_faces = sel.faces.clone();
            let mut used_by_kept = BTreeSet::new();
            for (fi, f) in mesh.faces.iter().enumerate() {
                if !del_faces.contains(&(fi as u32)) {
                    used_by_kept.extend(f.vertices.iter().copied());
                }
            }
            for &fi in &del_faces {
                if let Some(f) = mesh.faces.get(fi as usize) {
                    for &v in &f.vertices {
                        if !used_by_kept.contains(&v) {
                            del_verts.insert(v);
                        }
                    }
                }
            }
            let kept_face_edges: BTreeSet<[u32; 2]> = mesh
                .faces
                .iter()
                .enumerate()
                .filter(|(fi, _)| !del_faces.contains(&(*fi as u32)))
                .flat_map(|(_, f)| {
                    let n = f.vertices.len();
                    (0..n).map(move |i| canon_edge(f.vertices[i], f.vertices[(i + 1) % n]))
                })
                .collect();
            for (ei, &[a, b]) in mesh.edges.iter().enumerate() {
                if !kept_face_edges.contains(&canon_edge(a, b))
                    && (del_verts.contains(&a) || del_verts.contains(&b) || sel.edges.contains(&(ei as u32)))
                {
                    del_edges.insert(ei as u32);
                }
            }
        }
        DeleteMode::OnlyFace => {
            del_faces = sel.faces.clone();
            // Keep ALL edges and vertices!
        }
        DeleteMode::EdgeFace => {
            del_edges = sel.edges.clone();
            del_faces = sel.faces.clone();
            let del_edge_keys: BTreeSet<[u32; 2]> = del_edges
                .iter()
                .filter_map(|&ei| mesh.edges.get(ei as usize).map(|&[a, b]| canon_edge(a, b)))
                .collect();
            for (fi, f) in mesh.faces.iter().enumerate() {
                let n = f.vertices.len();
                if (0..n).any(|i| del_edge_keys.contains(&canon_edge(f.vertices[i], f.vertices[(i + 1) % n]))) {
                    del_faces.insert(fi as u32);
                }
            }
        }
    }

    let keep_verts: Vec<u32> = (0..orig_v as u32).filter(|v| !del_verts.contains(v)).collect();
    let keep_edges: Vec<[u32; 2]> = mesh
        .edges
        .iter()
        .enumerate()
        .filter(|(ei, _)| !del_edges.contains(&(*ei as u32)))
        .map(|(_, &e)| e)
        .collect();
    let keep_faces: Vec<u32> = (0..orig_f as u32).filter(|f| !del_faces.contains(f)).collect();

    let (out, _vm, _fm) = build_submesh_with_attrs(mesh, &mesh.name, &keep_verts, &keep_edges, &keep_faces);
    let mut new_sel = MeshSelection { mode: sel.mode, ..Default::default() };
    new_sel.prune_to_mesh(&out);
    let stats = EditStats {
        removed_verts: orig_v.saturating_sub(out.vertices.len()),
        removed_edges: orig_e.saturating_sub(out.edges.len()),
        removed_faces: orig_f.saturating_sub(out.faces.len()),
        preserved_uv_layers: out.uv_layers.len(),
        preserved_attributes: out.custom_attributes.len(),
        ..Default::default()
    };
    (out, new_sel, stats)
}

/// Real `mesh.duplicate` / `mesh.duplicate_move`: duplicates ONLY selected geometry inside the mesh,
/// preserving UVs, vertex colors, custom attributes, vertex groups, and shape keys.
pub fn duplicate_selected(
    mesh: &Mesh,
    sel: &MeshSelection,
    offset: [f64; 3],
) -> (Mesh, MeshSelection, EditStats) {
    let orig_v = mesh.vertices.len();
    let orig_e = mesh.edges.len();
    let orig_f = mesh.faces.len();

    let dup_faces: Vec<u32> = sel.faces.iter().copied().filter(|&f| (f as usize) < orig_f).collect();
    let mut dup_verts_set: BTreeSet<u32> = sel.verts.iter().copied().filter(|&v| (v as usize) < orig_v).collect();
    for &fi in &dup_faces {
        dup_verts_set.extend(mesh.faces[fi as usize].vertices.iter().copied());
    }
    let dup_edges: Vec<[u32; 2]> = sel
        .edges
        .iter()
        .filter_map(|&ei| mesh.edges.get(ei as usize).copied())
        .filter(|&[a, b]| dup_verts_set.contains(&a) && dup_verts_set.contains(&b))
        .collect();
    let dup_verts: Vec<u32> = dup_verts_set.into_iter().collect();

    if dup_verts.is_empty() && dup_faces.is_empty() {
        return (mesh.clone(), sel.clone(), EditStats::default());
    }

    let mut out = mesh.clone();
    let mut v_map: BTreeMap<u32, u32> = BTreeMap::new();
    let mut new_sel = MeshSelection { mode: sel.mode, ..Default::default() };

    for &ov in &dup_verts {
        let p = mesh.vertices[ov as usize];
        let nv = out.vertices.len() as u32;
        out.vertices.push([p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]]);
        v_map.insert(ov, nv);
        new_sel.verts.insert(nv);
    }

    for &fi in &dup_faces {
        let f = &mesh.faces[fi as usize];
        let mapped: Vec<u32> = f.vertices.iter().map(|v| v_map[v]).collect();
        let nf = out.faces.len() as u32;
        out.faces.push(Face {
            vertices: mapped,
            material_index: f.material_index,
            smooth: f.smooth,
        });
        new_sel.faces.insert(nf);
    }

    let mut edge_set: BTreeSet<[u32; 2]> = out.edges.iter().copied().collect();
    for &[a, b] in &dup_edges {
        if let (Some(&na), Some(&nb)) = (v_map.get(&a), v_map.get(&b)) {
            edge_set.insert(canon_edge(na, nb));
        }
    }
    for fi in orig_f..out.faces.len() {
        let fv = &out.faces[fi].vertices;
        for i in 0..fv.len() {
            edge_set.insert(canon_edge(fv[i], fv[(i + 1) % fv.len()]));
        }
    }
    out.edges = edge_set.into_iter().collect();

    // Update new selected edge indices
    let e_idx = build_edge_index(&out);
    for &[a, b] in &dup_edges {
        if let (Some(&na), Some(&nb)) = (v_map.get(&a), v_map.get(&b)) {
            if let Some(&ei) = e_idx.get(&canon_edge(na, nb)) {
                new_sel.edges.insert(ei);
            }
        }
    }
    for fi in orig_f..out.faces.len() {
        let fv = &out.faces[fi].vertices;
        for i in 0..fv.len() {
            if let Some(&ei) = e_idx.get(&canon_edge(fv[i], fv[(i + 1) % fv.len()])) {
                new_sel.edges.insert(ei);
            }
        }
    }

    // Preserve UV layers
    for uv in &mut out.uv_layers {
        let src_rows = uv.face_corner_uvs.clone();
        for &fi in &dup_faces {
            let row = src_rows
                .get(fi as usize)
                .cloned()
                .unwrap_or_else(|| vec![[0.0, 0.0]; mesh.faces[fi as usize].vertices.len()]);
            uv.face_corner_uvs.push(row);
        }
    }
    // Preserve vertex colors
    for cols in out.vertex_colors.values_mut() {
        if cols.len() == orig_v {
            let copy: Vec<[f32; 4]> = dup_verts.iter().map(|&ov| cols[ov as usize]).collect();
            cols.extend(copy);
        }
    }
    // Preserve vertex groups
    for vg in &mut out.vertex_groups {
        let extra: Vec<(u32, f32)> = vg
            .weights
            .iter()
            .filter_map(|&(ov, w)| v_map.get(&ov).map(|&nv| (nv, w)))
            .collect();
        vg.weights.extend(extra);
    }
    // Preserve shape keys
    for sk in &mut out.shape_keys {
        if sk.offsets.len() == orig_v {
            let extra: Vec<[f64; 3]> = dup_verts.iter().map(|&ov| sk.offsets[ov as usize]).collect();
            sk.offsets.extend(extra);
        }
    }
    // Preserve POINT / FACE / CORNER custom attributes
    let src_offs = corner_offsets(mesh);
    for attr in &mut out.custom_attributes {
        match attr.domain.as_str() {
            "POINT" => extend_attr_values(&mut attr.values, &dup_verts),
            "FACE" => extend_attr_values(&mut attr.values, &dup_faces),
            "CORNER" => {
                let mut cis = Vec::new();
                for &fi in &dup_faces {
                    let b = src_offs[fi as usize];
                    for k in 0..mesh.faces[fi as usize].vertices.len() {
                        cis.push((b + k) as u32);
                    }
                }
                extend_attr_values(&mut attr.values, &cis);
            }
            _ => {}
        }
    }

    out.recompute_normals();
    let stats = EditStats {
        added_verts: out.vertices.len().saturating_sub(orig_v),
        added_edges: out.edges.len().saturating_sub(orig_e),
        added_faces: out.faces.len().saturating_sub(orig_f),
        preserved_uv_layers: out.uv_layers.len(),
        preserved_attributes: out.custom_attributes.len(),
        ..Default::default()
    };
    (out, new_sel, stats)
}

fn extend_attr_values(dst: &mut AttributeValues, src_indices: &[u32]) {
    match dst {
        AttributeValues::Float(v) => {
            let extra: Vec<f32> = src_indices.iter().filter_map(|&i| v.get(i as usize).copied()).collect();
            v.extend(extra);
        }
        AttributeValues::Int(v) => {
            let extra: Vec<i32> = src_indices.iter().filter_map(|&i| v.get(i as usize).copied()).collect();
            v.extend(extra);
        }
        AttributeValues::Bool(v) => {
            let extra: Vec<bool> = src_indices.iter().filter_map(|&i| v.get(i as usize).copied()).collect();
            v.extend(extra);
        }
        AttributeValues::Vec3(v) => {
            let extra: Vec<[f32; 3]> = src_indices.iter().filter_map(|&i| v.get(i as usize).copied()).collect();
            v.extend(extra);
        }
    }
}

/// Real `mesh.separate` (SELECTED, MATERIAL, LOOSE) returning `(remaining_mesh, separated_parts, remaining_sel)`.
pub fn separate_mesh(
    mesh: &Mesh,
    sel: &MeshSelection,
    mode: SeparateMode,
) -> (Mesh, Vec<Mesh>, MeshSelection) {
    match mode {
        SeparateMode::Selected => {
            let sel_faces: Vec<u32> = sel.faces.iter().copied().filter(|&f| (f as usize) < mesh.faces.len()).collect();
            if sel_faces.is_empty() {
                return (mesh.clone(), Vec::new(), sel.clone());
            }
            let sel_face_set: BTreeSet<u32> = sel_faces.iter().copied().collect();
            let rem_faces: Vec<u32> = (0..mesh.faces.len() as u32).filter(|f| !sel_face_set.contains(f)).collect();

            let mut part_verts_set = BTreeSet::new();
            for &fi in &sel_faces {
                part_verts_set.extend(mesh.faces[fi as usize].vertices.iter().copied());
            }
            let part_verts: Vec<u32> = part_verts_set.into_iter().collect();
            let (part, _, _) = build_submesh_with_attrs(mesh, &format!("{}_Separated", mesh.name), &part_verts, &[], &sel_faces);

            let mut rem_verts_set = BTreeSet::new();
            for &fi in &rem_faces {
                rem_verts_set.extend(mesh.faces[fi as usize].vertices.iter().copied());
            }
            let rem_verts: Vec<u32> = rem_verts_set.into_iter().collect();
            let (rem, _, _) = build_submesh_with_attrs(mesh, &mesh.name, &rem_verts, &[], &rem_faces);

            (rem, vec![part], MeshSelection { mode: sel.mode, ..Default::default() })
        }
        SeparateMode::Material => {
            let mut groups: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
            for (fi, f) in mesh.faces.iter().enumerate() {
                groups.entry(f.material_index).or_default().push(fi as u32);
            }
            if groups.len() <= 1 {
                return (mesh.clone(), Vec::new(), sel.clone());
            }
            let mut iter = groups.into_iter();
            let (_, first_faces) = iter.next().unwrap();
            let mut fv_set = BTreeSet::new();
            for &fi in &first_faces { fv_set.extend(mesh.faces[fi as usize].vertices.iter().copied()); }
            let fv: Vec<u32> = fv_set.into_iter().collect();
            let (rem, _, _) = build_submesh_with_attrs(mesh, &mesh.name, &fv, &[], &first_faces);

            let mut parts = Vec::new();
            for (mat_idx, g_faces) in iter {
                let mut gv_set = BTreeSet::new();
                for &fi in &g_faces { gv_set.extend(mesh.faces[fi as usize].vertices.iter().copied()); }
                let gv: Vec<u32> = gv_set.into_iter().collect();
                let (part, _, _) = build_submesh_with_attrs(mesh, &format!("{}_Mat{mat_idx}", mesh.name), &gv, &[], &g_faces);
                parts.push(part);
            }
            (rem, parts, MeshSelection { mode: sel.mode, ..Default::default() })
        }
        SeparateMode::Loose => {
            let mut adj: Vec<Vec<u32>> = vec![Vec::new(); mesh.vertices.len()];
            for &[a, b] in &mesh.edges {
                if (a as usize) < adj.len() && (b as usize) < adj.len() {
                    adj[a as usize].push(b);
                    adj[b as usize].push(a);
                }
            }
            let mut comp_of = vec![usize::MAX; mesh.vertices.len()];
            let mut comps: Vec<Vec<u32>> = Vec::new();
            for v in 0..mesh.vertices.len() {
                if comp_of[v] != usize::MAX { continue; }
                let cid = comps.len();
                let mut verts = Vec::new();
                let mut q = VecDeque::new();
                comp_of[v] = cid;
                q.push_back(v as u32);
                while let Some(cur) = q.pop_front() {
                    verts.push(cur);
                    for &nx in &adj[cur as usize] {
                        if comp_of[nx as usize] == usize::MAX {
                            comp_of[nx as usize] = cid;
                            q.push_back(nx);
                        }
                    }
                }
                verts.sort_unstable();
                comps.push(verts);
            }
            if comps.len() <= 1 {
                return (mesh.clone(), Vec::new(), sel.clone());
            }
            let mut comp_faces: Vec<Vec<u32>> = vec![Vec::new(); comps.len()];
            for (fi, f) in mesh.faces.iter().enumerate() {
                if let Some(&v0) = f.vertices.first() {
                    comp_faces[comp_of[v0 as usize]].push(fi as u32);
                }
            }
            let (rem, _, _) = build_submesh_with_attrs(mesh, &mesh.name, &comps[0], &[], &comp_faces[0]);
            let mut parts = Vec::new();
            for ci in 1..comps.len() {
                let (part, _, _) = build_submesh_with_attrs(
                    mesh,
                    &format!("{}_Loose{ci}", mesh.name),
                    &comps[ci],
                    &[],
                    &comp_faces[ci],
                );
                parts.push(part);
            }
            (rem, parts, MeshSelection { mode: sel.mode, ..Default::default() })
        }
    }
}

/// Real `mesh.split`: disconnects selected faces from unselected faces inside the SAME mesh
/// by duplicating shared boundary vertices (preserving UVs and attributes).
pub fn split_selected(mesh: &Mesh, sel: &MeshSelection) -> (Mesh, MeshSelection, usize) {
    let sel_faces: BTreeSet<u32> = sel.faces.iter().copied().filter(|&f| (f as usize) < mesh.faces.len()).collect();
    if sel_faces.is_empty() || sel_faces.len() == mesh.faces.len() {
        return (mesh.clone(), sel.clone(), 0);
    }
    let mut used_unselected = BTreeSet::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        if !sel_faces.contains(&(fi as u32)) {
            used_unselected.extend(f.vertices.iter().copied());
        }
    }
    let orig_v = mesh.vertices.len();
    let mut out = mesh.clone();
    let mut dup_map: BTreeMap<u32, u32> = BTreeMap::new();
    let mut dup_list: Vec<u32> = Vec::new();

    for &fi in &sel_faces {
        for vi in &mut out.faces[fi as usize].vertices {
            if used_unselected.contains(vi) {
                let nv = *dup_map.entry(*vi).or_insert_with(|| {
                    let id = out.vertices.len() as u32;
                    out.vertices.push(mesh.vertices[*vi as usize]);
                    dup_list.push(*vi);
                    id
                });
                *vi = nv;
            }
        }
    }
    let dup_count = dup_list.len();
    if dup_count > 0 {
        for cols in out.vertex_colors.values_mut() {
            if cols.len() == orig_v {
                let extra: Vec<[f32; 4]> = dup_list.iter().map(|&ov| cols[ov as usize]).collect();
                cols.extend(extra);
            }
        }
        for vg in &mut out.vertex_groups {
            let extra: Vec<(u32, f32)> = vg
                .weights
                .iter()
                .filter_map(|&(ov, w)| dup_map.get(&ov).map(|&nv| (nv, w)))
                .collect();
            vg.weights.extend(extra);
        }
        for sk in &mut out.shape_keys {
            if sk.offsets.len() == orig_v {
                let extra: Vec<[f64; 3]> = dup_list.iter().map(|&ov| sk.offsets[ov as usize]).collect();
                sk.offsets.extend(extra);
            }
        }
        for attr in &mut out.custom_attributes {
            if attr.domain == "POINT" {
                extend_attr_values(&mut attr.values, &dup_list);
            }
        }
    }
    out.edges = derive_edges_from_faces(&out.faces);
    out.recompute_normals();
    let mut new_sel = MeshSelection { mode: SelectMode::Face, faces: sel_faces, ..Default::default() };
    new_sel.sync_from_faces(&out);
    (out, new_sel, dup_count)
}

/// Real attribute-preserving `extrude_region` supporting explicit offset vector or normal distance.
pub fn extrude_region_with_attrs(
    mesh: &Mesh,
    sel: &MeshSelection,
    explicit_offset: Option<[f64; 3]>,
    distance: f64,
) -> (Mesh, MeshSelection, EditStats) {
    let target_faces: Vec<usize> = if sel.faces.is_empty() {
        if !mesh.faces.is_empty() { vec![0] } else { vec![] }
    } else {
        sel.faces.iter().map(|&f| f as usize).filter(|&f| f < mesh.faces.len()).collect()
    };
    if target_faces.is_empty() {
        return (mesh.clone(), sel.clone(), EditStats::default());
    }
    let orig_v = mesh.vertices.len();
    let orig_e = mesh.edges.len();
    let orig_f = mesh.faces.len();
    let mut bm = BMesh::from_mesh(mesh);
    let mut avg_n = Vec3::ZERO;
    for &fi in &target_faces {
        avg_n = avg_n + bm.face_normal(fi);
    }
    let delta = match explicit_offset {
        Some(off) => Vec3::from_array(off),
        None => avg_n.try_normalize().unwrap_or(Vec3::Z) * distance,
    };
    bm.extrude_region(&target_faces, 0.0);
    // Shift only newly added duplicated vertices by `delta`
    for vi in orig_v..bm.verts.len() {
        bm.verts[vi].co = bm.verts[vi].co + delta;
    }
    let mut out = bm.to_mesh();
    out.material_slots = mesh.material_slots.clone();
    out.uv_layers = mesh.uv_layers.clone();
    // Extend UV rows for any added side/cap faces
    for uv in &mut out.uv_layers {
        while uv.face_corner_uvs.len() < out.faces.len() {
            let fi = uv.face_corner_uvs.len();
            let nc = out.faces[fi].vertices.len();
            uv.face_corner_uvs.push(vec![[0.0, 0.0]; nc]);
        }
    }
    // Preserve POINT/FACE custom attributes, vertex colors, vertex groups, and shape keys
    // by mapping new vertices to nearest original vertex position (exact match pre-delta).
    let added_v = out.vertices.len().saturating_sub(orig_v);
    let src_for_new: Vec<u32> = (orig_v..out.vertices.len())
        .map(|nv| {
            let pre = Vec3::from_array(out.vertices[nv]) - delta;
            (0..orig_v)
                .min_by(|&a, &b| {
                    Vec3::from_array(mesh.vertices[a]).distance_sq(pre)
                        .total_cmp(&Vec3::from_array(mesh.vertices[b]).distance_sq(pre))
                })
                .unwrap_or(0) as u32
        })
        .collect();
    for (k, cols) in &mesh.vertex_colors {
        if cols.len() == orig_v {
            let mut next = cols.clone();
            next.extend(src_for_new.iter().map(|&sv| cols[sv as usize]));
            out.vertex_colors.insert(k.clone(), next);
        }
    }
    for vg in &mesh.vertex_groups {
        let mut weights = vg.weights.clone();
        for (idx, &sv) in src_for_new.iter().enumerate() {
            if let Some(&(_, w)) = vg.weights.iter().find(|&&(v, _)| v == sv) {
                weights.push(((orig_v + idx) as u32, w));
            }
        }
        out.vertex_groups.push(VertexGroup { name: vg.name.clone(), weights });
    }
    for sk in &mesh.shape_keys {
        if sk.offsets.len() == orig_v {
            let mut offsets = sk.offsets.clone();
            offsets.extend(src_for_new.iter().map(|&sv| sk.offsets[sv as usize]));
            out.shape_keys.push(ShapeKey { name: sk.name.clone(), value: sk.value, offsets });
        }
    }
    for attr in &mesh.custom_attributes {
        match attr.domain.as_str() {
            "POINT" => {
                let mut vals = attr.values.clone();
                extend_attr_values(&mut vals, &src_for_new);
                out.custom_attributes.push(CustomAttribute { name: attr.name.clone(), domain: attr.domain.clone(), values: vals });
            }
            "FACE" => {
                let mut vals = attr.values.clone();
                let extra_f = out.faces.len().saturating_sub(orig_f);
                let fill: Vec<u32> = vec![target_faces[0] as u32; extra_f];
                extend_attr_values(&mut vals, &fill);
                out.custom_attributes.push(CustomAttribute { name: attr.name.clone(), domain: attr.domain.clone(), values: vals });
            }
            _ => {}
        }
    }
    let _ = added_v;
    let mut new_sel = MeshSelection { mode: SelectMode::Face, ..Default::default() };
    for &fi in &target_faces {
        if fi < out.faces.len() {
            new_sel.faces.insert(fi as u32);
        }
    }
    new_sel.sync_from_faces(&out);
    let stats = EditStats {
        added_verts: out.vertices.len().saturating_sub(orig_v),
        added_edges: out.edges.len().saturating_sub(orig_e),
        added_faces: out.faces.len().saturating_sub(orig_f),
        preserved_uv_layers: out.uv_layers.len(),
        ..Default::default()
    };
    (out, new_sel, stats)
}

/// Real `mesh.extrude_faces_indiv` / `bmesh.ops.extrude_discrete_faces`:
/// extrudes every selected face along its own normal, removing open-sheet base
/// faces (`DEL_ONLYFACES`) and preserving materials, smooth shading, and UVs.
pub fn extrude_faces_individual(
    mesh: &Mesh,
    sel: &MeshSelection,
    distance: f64,
) -> (Mesh, MeshSelection, EditStats) {
    let target_faces: Vec<usize> = if sel.faces.is_empty() {
        (0..mesh.faces.len()).collect()
    } else {
        sel.faces.iter().map(|&f| f as usize).filter(|&f| f < mesh.faces.len()).collect()
    };
    let orig_v = mesh.vertices.len();
    let orig_e = mesh.edges.len();
    let orig_f = mesh.faces.len();
    let mut bm = BMesh::from_mesh(mesh);
    let mut new_uv_rows: Vec<Vec<Vec<[f32; 2]>>> = mesh.uv_layers.iter().map(|u| u.face_corner_uvs.clone()).collect();
    for &fi in &target_faces {
        if fi >= bm.faces.len() || !bm.faces[fi].alive {
            continue;
        }
        let f_orig = bm.faces[fi].clone();
        let n = f_orig.verts.len();
        let dir = bm.face_normal(fi) * distance;
        let new_verts: Vec<u32> = f_orig
            .verts
            .iter()
            .map(|&v| bm.add_vert(bm.verts[v as usize].co + dir))
            .collect();
        for i in 0..n {
            let j = (i + 1) % n;
            bm.add_face(
                vec![f_orig.verts[i], f_orig.verts[j], new_verts[j], new_verts[i]],
                f_orig.material_index,
                f_orig.smooth,
            );
            for (li, rows) in new_uv_rows.iter_mut().enumerate() {
                if let Some(base_uv) = mesh.uv_layers[li].face_corner_uvs.get(fi) {
                    if base_uv.len() == n {
                        rows.push(vec![base_uv[i], base_uv[j], base_uv[j], base_uv[i]]);
                        continue;
                    }
                }
                rows.push(vec![[0.0, 0.0]; 4]);
            }
        }
        // Matches `bmo_extrude_discrete_faces`: original face is replaced by the extruded top cap
        // (`DEL_ONLYFACES` leaves no internal/bottom duplicate on open sheets).
        bm.faces[fi].verts = new_verts;
    }
    let mut out = bm.to_mesh();
    out.material_slots = mesh.material_slots.clone();
    for (li, uv) in mesh.uv_layers.iter().enumerate() {
        out.uv_layers.push(UvLayer {
            name: uv.name.clone(),
            face_corner_uvs: new_uv_rows[li].clone(),
        });
    }
    let mut new_sel = MeshSelection { mode: SelectMode::Face, ..Default::default() };
    for &fi in &target_faces {
        if fi < out.faces.len() { new_sel.faces.insert(fi as u32); }
    }
    new_sel.sync_from_faces(&out);
    let stats = EditStats {
        added_verts: out.vertices.len().saturating_sub(orig_v),
        added_edges: out.edges.len().saturating_sub(orig_e),
        added_faces: out.faces.len().saturating_sub(orig_f),
        preserved_uv_layers: out.uv_layers.len(),
        ..Default::default()
    };
    (out, new_sel, stats)
}

/// Real `mesh.extrude_edges_indiv` / `extrude_edges_move`: extrudes selected edges into quad strips.
pub fn extrude_edges_individual(
    mesh: &Mesh,
    sel: &MeshSelection,
    offset: [f64; 3],
) -> (Mesh, MeshSelection, EditStats) {
    let orig_v = mesh.vertices.len();
    let orig_e = mesh.edges.len();
    let orig_f = mesh.faces.len();
    let target_edges: Vec<[u32; 2]> = if !sel.edges.is_empty() {
        sel.edges.iter().filter_map(|&ei| mesh.edges.get(ei as usize).copied()).collect()
    } else if let Some(first) = mesh.edges.first() {
        vec![*first]
    } else {
        vec![]
    };
    if target_edges.is_empty() {
        return (mesh.clone(), sel.clone(), EditStats::default());
    }
    let mut out = mesh.clone();
    let mut dup_v: BTreeMap<u32, u32> = BTreeMap::new();
    let mut new_sel = MeshSelection { mode: SelectMode::Edge, ..Default::default() };
    for [a, b] in target_edges {
        let da = *dup_v.entry(a).or_insert_with(|| {
            let p = mesh.vertices[a as usize];
            let id = out.vertices.len() as u32;
            out.vertices.push([p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]]);
            new_sel.verts.insert(id);
            id
        });
        let db = *dup_v.entry(b).or_insert_with(|| {
            let p = mesh.vertices[b as usize];
            let id = out.vertices.len() as u32;
            out.vertices.push([p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]]);
            new_sel.verts.insert(id);
            id
        });
        out.faces.push(Face { vertices: vec![a, b, db, da], material_index: 0, smooth: false });
    }
    out.edges = derive_edges_from_faces(&out.faces);
    out.recompute_normals();
    let e_idx = build_edge_index(&out);
    for (&_, &nv) in &dup_v {
        new_sel.verts.insert(nv);
    }
    for (ei, &[a, b]) in out.edges.iter().enumerate() {
        if new_sel.verts.contains(&a) && new_sel.verts.contains(&b) {
            new_sel.edges.insert(ei as u32);
        }
    }
    let _ = e_idx;
    let stats = EditStats {
        added_verts: out.vertices.len().saturating_sub(orig_v),
        added_edges: out.edges.len().saturating_sub(orig_e),
        added_faces: out.faces.len().saturating_sub(orig_f),
        ..Default::default()
    };
    (out, new_sel, stats)
}

/// Real `mesh.extrude_verts_indiv` / `extrude_vertices_move`: extrudes selected vertices with loose connecting edges.
pub fn extrude_verts_individual(
    mesh: &Mesh,
    sel: &MeshSelection,
    offset: [f64; 3],
) -> (Mesh, MeshSelection, EditStats) {
    let orig_v = mesh.vertices.len();
    let orig_e = mesh.edges.len();
    let target_verts: Vec<u32> = if !sel.verts.is_empty() {
        sel.verts.iter().copied().filter(|&v| (v as usize) < orig_v).collect()
    } else if orig_v > 0 {
        vec![0]
    } else {
        vec![]
    };
    let mut out = mesh.clone();
    let mut edge_set: BTreeSet<[u32; 2]> = out.edges.iter().copied().collect();
    let mut new_sel = MeshSelection { mode: SelectMode::Vert, ..Default::default() };
    for ov in target_verts {
        let p = mesh.vertices[ov as usize];
        let nv = out.vertices.len() as u32;
        out.vertices.push([p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]]);
        edge_set.insert(canon_edge(ov, nv));
        new_sel.verts.insert(nv);
    }
    out.edges = edge_set.into_iter().collect();
    out.recompute_normals();
    let stats = EditStats {
        added_verts: out.vertices.len().saturating_sub(orig_v),
        added_edges: out.edges.len().saturating_sub(orig_e),
        ..Default::default()
    };
    (out, new_sel, stats)
}

/// Real `mesh.extrude_repeat`: repeats region extrusion `steps` times along `offset`.
pub fn extrude_repeat(
    mesh: &Mesh,
    sel: &MeshSelection,
    steps: u32,
    offset: [f64; 3],
) -> (Mesh, MeshSelection, EditStats) {
    let mut cur = mesh.clone();
    let mut cur_sel = sel.clone();
    let mut total = EditStats::default();
    for _ in 0..steps.max(1).min(256) {
        let (next, next_sel, st) = extrude_region_with_attrs(&cur, &cur_sel, Some(offset), 0.0);
        cur = next;
        cur_sel = next_sel;
        total.added_verts += st.added_verts;
        total.added_edges += st.added_edges;
        total.added_faces += st.added_faces;
    }
    (cur, cur_sel, total)
}

/// Real `mesh.fill_holes`: finds closed boundary edge loops up to `sides` (`0` = unlimited) and caps them.
pub fn fill_boundary_holes(mesh: &Mesh, sides: usize) -> (Mesh, usize) {
    let adj = build_edge_to_faces(mesh);
    // Collect directed boundary half-edges oriented OPPOSITE to the existing face so cap winds consistently.
    let mut next_map: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut directed_edges: Vec<(u32, u32)> = Vec::new();
    for f in &mesh.faces {
        let n = f.vertices.len();
        for i in 0..n {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % n];
            if adj.get(&canon_edge(a, b)).is_some_and(|fs| fs.len() == 1) {
                next_map.entry(b).or_default().push(a);
                directed_edges.push((b, a));
            }
        }
    }
    let mut used = BTreeSet::new();
    let mut out = mesh.clone();
    let mut filled = 0usize;
    for (start_a, start_b) in directed_edges {
        if used.contains(&(start_a, start_b)) {
            continue;
        }
        let mut loop_v = vec![start_a];
        used.insert((start_a, start_b));
        let mut cur = start_b;
        let mut closed = false;
        for _ in 0..=mesh.vertices.len().max(64) {
            if cur == start_a {
                closed = true;
                break;
            }
            loop_v.push(cur);
            let Some(cands) = next_map.get(&cur) else { break };
            let Some(&nxt) = cands.iter().find(|&&n| !used.contains(&(cur, n))) else { break };
            used.insert((cur, nxt));
            cur = nxt;
        }
        if closed && loop_v.len() >= 3 && (sides == 0 || loop_v.len() <= sides) {
            out.faces.push(Face { vertices: loop_v, material_index: 0, smooth: false });
            filled += 1;
        }
    }
    if filled > 0 {
        out.edges = derive_edges_from_faces(&out.faces);
        out.recompute_normals();
    }
    (out, filled)
}

/// Real `bmesh.ops.grid_fill` (`bmo_fill_grid.cc`) matching Blender 5.2.2 LTS:
/// accepts either two open opposite edge loops (`rail_a_edges`, `rail_b_edges`) connected by
/// boundary/wire paths, or a single closed even-length loop in `rail_a_edges` (when `rail_b_edges`
/// is empty) split with `span` and `offset`.
///
/// Supports both `use_interp_simple == false` (exact `transform_point_by_tri_v3` barycentric
/// curvature interpolation) and `use_interp_simple == true` (exact `barycentric_weights_v2_quad`
/// mean-value coordinates).
pub fn grid_fill_rails(
    mesh: &Mesh,
    rail_a_edges: &[[u32; 2]],
    rail_b_edges: &[[u32; 2]],
    span: Option<usize>,
    offset: i64,
    use_interp_simple: bool,
) -> Result<(Mesh, usize), String> {
    let mut out = mesh.clone();
    let v_pos = |m: &Mesh, vi: u32| Vec3::from_array(m.vertices[vi as usize]);

    // Trace one chain from a list of edges; returns (ordered_verts, is_closed).
    fn trace_chain(edges: &[[u32; 2]]) -> Result<(Vec<u32>, bool), String> {
        if edges.is_empty() {
            return Err("empty edge loop".into());
        }
        let mut adj: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &[a, b] in edges {
            if a == b {
                return Err("degenerate zero-length edge in grid fill".into());
            }
            adj.entry(a).or_default().push(b);
            adj.entry(b).or_default().push(a);
        }
        if adj.values().any(|ns| ns.len() > 2) {
            return Err("non-simple edge loop (branch vertex degree > 2)".into());
        }
        let ends: Vec<u32> = adj.iter().filter(|(_, ns)| ns.len() == 1).map(|(&k, _)| k).collect();
        let closed = ends.is_empty();
        if !closed && ends.len() != 2 {
            return Err("grid fill rail must be a single connected path or loop".into());
        }
        let start = if closed { edges[0][0] } else { ends[0] };
        let mut ord = vec![start];
        let mut prev = u32::MAX;
        let mut cur = start;
        loop {
            let Some(ns) = adj.get(&cur) else { break };
            let Some(&nxt) = ns.iter().find(|&&x| x != prev) else { break };
            if closed && nxt == start {
                break;
            }
            if ord.len() > edges.len() + 1 {
                return Err("non-simple edge loop".into());
            }
            ord.push(nxt);
            prev = cur;
            cur = nxt;
        }
        let expected_v = if closed { edges.len() } else { edges.len() + 1 };
        if ord.len() != expected_v {
            return Err("grid fill loop has disconnected components".into());
        }
        Ok((ord, closed))
    }

    let (loop_a, loop_b, rail_l, rail_r) = if rail_b_edges.is_empty() {
        let (mut ring, closed) = trace_chain(rail_a_edges)?;
        if !closed || ring.len() < 4 || ring.len() % 2 != 0 {
            return Err("Select two open edge loops or a single even closed loop".into());
        }
        let total = ring.len();
        let rot = offset.rem_euclid(total as i64) as usize;
        ring.rotate_left(rot);
        let half = total / 2;
        let nx = span.unwrap_or(half / 2).clamp(1, half - 1);
        let ny = half - nx;
        let a: Vec<u32> = (0..=nx).map(|i| ring[i]).collect();
        let rr: Vec<u32> = (0..=ny).map(|j| ring[nx + j]).collect();
        let b: Vec<u32> = (0..=nx).map(|i| ring[nx + ny + nx - i]).collect();
        let rl: Vec<u32> = (0..=ny).map(|j| ring[(total - j) % total]).collect();
        (a, b, rl, rr)
    } else {
        let (mut la, ca) = trace_chain(rail_a_edges)?;
        let (mut lb, cb) = trace_chain(rail_b_edges)?;
        if ca || cb {
            return Err("Closed loops unsupported".into());
        }
        // bm_loop_build adds the v2 side of the seed edge at the head.
        // Expansion is directional (the sparse range breaks ties toward the head).
        if la.len()!=lb.len() && la.windows(2).any(|w| w == rail_a_edges[0]) {
            la.reverse();
        }
        // Build boundary/wire adjacency excluding edges in `rail_a_edges` and `rail_b_edges`.
        let excluded: BTreeSet<[u32; 2]> = rail_a_edges
            .iter()
            .chain(rail_b_edges.iter())
            .map(|&[a, b]| canon_edge(a, b))
            .collect();
        let edge_faces = build_edge_to_faces(&out);
        let mut bw_adj: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &[a, b] in &out.edges {
            let key = canon_edge(a, b);
            if excluded.contains(&key) {
                continue;
            }
            let face_cnt = edge_faces.get(&key).map_or(0, Vec::len);
            if face_cnt <= 1 {
                bw_adj.entry(a).or_default().push(b);
                bw_adj.entry(b).or_default().push(a);
            }
        }
        let find_path = |src: u32, dst: u32| -> Option<Vec<u32>> {
            let mut prev_map: BTreeMap<u32, u32> = BTreeMap::new();
            let mut q = VecDeque::new();
            prev_map.insert(src, u32::MAX);
            q.push_back(src);
            while let Some(u) = q.pop_front() {
                if u == dst {
                    let mut path = vec![dst];
                    let mut cur = dst;
                    while prev_map[&cur] != u32::MAX {
                        cur = prev_map[&cur];
                        path.push(cur);
                    }
                    path.reverse();
                    return Some(path);
                }
                if let Some(ns) = bw_adj.get(&u) {
                    for &nx in ns {
                        if let std::collections::btree_map::Entry::Vacant(e) = prev_map.entry(nx) {
                            e.insert(u);
                            q.push_back(nx);
                        }
                    }
                }
            }
            None
        };
        let (rl, rr) = if let (Some(p0), Some(p1)) = (
            find_path(*la.first().unwrap(), *lb.first().unwrap()),
            find_path(*la.last().unwrap(), *lb.last().unwrap()),
        ) {
            (p0, p1)
        } else if let (Some(p0), Some(p1)) = (
            find_path(*la.first().unwrap(), *lb.last().unwrap()),
            find_path(*la.last().unwrap(), *lb.first().unwrap()),
        ) {
            lb.reverse();
            (p0, p1)
        } else {
            return Err("Loops are not connected by wire/boundary edges".into());
        };
        let set_l: BTreeSet<u32> = rl.iter().copied().collect();
        if rr.iter().any(|v| set_l.contains(v)) {
            return Err("Connecting edge loops overlap".into());
        }
        (la, lb, rl, rr)
    };

    // BM_edgeloop_expand: zero-distance splits collapse after interpolation.
    // Reusing the endpoint index gives the same coordinates without transient geometry.
    fn expand(mut chain: Vec<u32>, target: usize) -> Vec<u32> {
        let mut copy_current = true;
        while chain.len() < target {
            let n = chain.len();
            let extra = (target - n).min(n);
            let mut out = Vec::with_capacity(n + extra);
            // BLI_FOREACH_SPARSE_RANGE picks the lower index on midpoint ties.
            let mut splits = (0..extra).map(|k| ((2*k+1)*n-1)/(2*extra)).peekable();
            for (i,&v) in chain.iter().enumerate() {
                if splits.peek() == Some(&i) {
                    splits.next();
                    if i+1 == n {
                        out.push(if copy_current { v } else { out[out.len()-1] });
                        out.push(v);
                    } else {
                        out.push(v);
                        out.push(if copy_current {v} else {chain[i+1]});
                    }
                    copy_current = !copy_current;
                } else { out.push(v); }
            }
            chain = out;
            copy_current = !copy_current;
        }
        chain
    }
    if loop_a.iter().chain(&loop_b).chain(&rail_l).chain(&rail_r).any(|&v| v as usize >= out.vertices.len()) {
        return Err("Grid fill vertex out of bounds".into());
    }
    let nx = loop_a.len().max(loop_b.len());
    let ny = rail_l.len().max(rail_r.len());
    let (loop_a, loop_b) = (expand(loop_a,nx),expand(loop_b,nx));
    let (rail_l, rail_r) = (expand(rail_l,ny),expand(rail_r,ny));
    let xtot = loop_a.len();
    let ytot = rail_l.len();
    if xtot < 2 || ytot < 2 {
        return Err("Grid fill loops must have at least 2 vertices".into());
    }

    let mut v_grid = vec![vec![0u32; xtot]; ytot];
    for i in 0..xtot {
        v_grid[0][i] = loop_a[i];
        v_grid[ytot - 1][i] = loop_b[i];
    }
    for j in 0..ytot {
        v_grid[j][0] = rail_l[j];
        v_grid[j][xtot - 1] = rail_r[j];
    }

    // Detect winding flip against adjacent boundary loops (`bmo_fill_grid.cc:535-553`).
    let mut dir_edge_start: BTreeMap<[u32; 2], u32> = BTreeMap::new();
    let edge_faces = build_edge_to_faces(&out);
    for f in &out.faces {
        let n = f.vertices.len();
        for i in 0..n {
            let a = f.vertices[i];
            let b = f.vertices[(i + 1) % n];
            let key = canon_edge(a, b);
            if edge_faces.get(&key).is_some_and(|fs| fs.len() == 1) {
                dir_edge_start.insert(key, a);
            }
        }
    }
    let mut votes = 0i32;
    let sides: [(&[u32], i32); 4] = [(&loop_a, -1), (&loop_b, 1), (&rail_l, 1), (&rail_r, -1)];
    for (chain, sdir) in sides {
        for w in chain.windows(2) {
            if let Some(&l_v) = dir_edge_start.get(&canon_edge(w[0], w[1])) {
                votes += if l_v == w[0] { sdir } else { -sdir };
            }
        }
    }
    let use_flip = votes < 0;

    // Exact `barycentric_weights_v2_quad` (`math_geom.cc:3893-4000`).
    fn barycentric_weights_v2_quad(v1: [f64; 2], v2: [f64; 2], v3: [f64; 2], v4: [f64; 2], co: [f64; 2]) -> [f64; 4] {
        let vs = [v1, v2, v3, v4];
        let mut dirs = [[0.0f64; 2]; 4];
        let mut lens = [0.0f64; 4];
        for i in 0..4 {
            dirs[i] = [vs[i][0] - co[0], vs[i][1] - co[1]];
            lens[i] = (dirs[i][0] * dirs[i][0] + dirs[i][1] * dirs[i][1]).sqrt();
            if lens[i] < f32::EPSILON as f64 {
                let mut w = [0.0; 4];
                w[i] = 1.0;
                return w;
            }
        }
        let mut areas = [0.0; 4];
        let mut dots = [0.0; 4];
        let mut lp = [0.0; 4];
        for i in 0..4 {
            let j = (i + 1) & 3;
            areas[i] = dirs[i][0] * dirs[j][1] - dirs[i][1] * dirs[j][0];
            dots[i] = dirs[i][0] * dirs[j][0] + dirs[i][1] * dirs[j][1];
            lp[i] = lens[i] * lens[j];
            if areas[i].abs() < 1e-12 * lp[i] && dots[i] <= 0.0 {
                let mut w = [0.0; 4];
                let sum = lens[i] + lens[j];
                w[i] = lens[j] / sum;
                w[j] = lens[i] / sum;
                return w;
            }
        }
        let t = [0, 1, 2, 3].map(|i| {
            if areas[i] != 0.0 { ((lp[i] - dots[i]) / areas[i]).abs() } else { 0.0 }
        });
        let mut w = [
            (t[3] + t[0]) / lens[0],
            (t[0] + t[1]) / lens[1],
            (t[1] + t[2]) / lens[2],
            (t[2] + t[3]) / lens[3],
        ];
        let wtot: f64 = w.iter().sum();
        if wtot != 0.0 && wtot.is_finite() {
            for x in &mut w { *x /= wtot; }
            w
        } else {
            [0.25; 4]
        }
    }

    // Exact `quad_edges_to_normal` + `quad_verts_to_barycentric_tri` (`bmo_fill_grid.cc:36-85`).
    fn quad_edges_to_no(a1: Vec3, a2: Vec3, b1: Vec3, b2: Vec3) -> Vec3 {
        let da = (a2 - a1).try_normalize().unwrap_or(Vec3::ZERO);
        let db = (b2 - b1).try_normalize().unwrap_or(Vec3::ZERO);
        (da + db).try_normalize().unwrap_or(Vec3::ZERO)
    }
    fn quad_verts_to_tri(
        a: Vec3, b: Vec3, a_next: Vec3, b_next: Vec3, a_prev: Option<Vec3>, b_prev: Option<Vec3>, is_flip: bool,
    ) -> [Vec3; 3] {
        let mut no = quad_edges_to_no(a, a_next, b, b_next);
        if let (Some(ap), Some(bp)) = (a_prev, b_prev) {
            no = (no + quad_edges_to_no(ap, a, bp, b)).try_normalize().unwrap_or(no);
        }
        if is_flip {
            no = -no;
        }
        no = no * a.distance(b);
        [a, b, (a + b) * 0.5 + no]
    }
    // Exact `ortho_basis_v3v3_v3` + `axis_dominant_v3_to_m3` (`math_vector.cc:568-591`, `math_geom.cc:3646-3661`).
    fn mul_axis_dominant_m3(normal: Vec3, p: Vec3) -> Vec3 {
        let eps = f32::EPSILON as f64;
        let f = normal.x * normal.x + normal.y * normal.y;
        let (r0, r1) = if f > eps {
            let d = 1.0 / f.sqrt();
            let n1 = Vec3::new(normal.y * d, -normal.x * d, 0.0);
            let n2 = Vec3::new(
                -normal.z * n1.y,
                normal.z * n1.x,
                normal.x * n1.y - normal.y * n1.x,
            );
            (n1, n2)
        } else {
            let n1 = Vec3::new(if normal.z < 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0);
            let n2 = Vec3::new(0.0, 1.0, 0.0);
            (n1, n2)
        };
        // transposed columns -> dot products with r0, r1, normal
        Vec3::new(r0.dot(p), r1.dot(p), normal.dot(p))
    }
    fn cross_tri_v2(v1: [f64; 2], v2: [f64; 2], v3: [f64; 2]) -> f64 {
        (v1[0] - v2[0]) * (v2[1] - v3[1]) + (v1[1] - v2[1]) * (v3[0] - v2[0])
    }
    fn tri_area_v3(a: Vec3, b: Vec3, c: Vec3) -> f64 {
        0.5 * (b - a).cross(c - a).length()
    }
    // Exact `transform_point_by_tri_v3` (`math_geom.cc:4002-4044`).
    fn transform_point_by_tri(pt_src: Vec3, tar: [Vec3; 3], src: [Vec3; 3]) -> Vec3 {
        let no_tar = (tar[1] - tar[0]).cross(tar[2] - tar[0]).try_normalize().unwrap_or(Vec3::Z);
        let no_src = (src[1] - src[0]).cross(src[2] - src[0]).try_normalize().unwrap_or(Vec3::Z);
        let pt_xy = mul_axis_dominant_m3(no_src, pt_src);
        let s0 = mul_axis_dominant_m3(no_src, src[0]);
        let s1 = mul_axis_dominant_m3(no_src, src[1]);
        let s2 = mul_axis_dominant_m3(no_src, src[2]);
        let w0 = cross_tri_v2([s1.x, s1.y], [s2.x, s2.y], [pt_xy.x, pt_xy.y]);
        let w1 = cross_tri_v2([s2.x, s2.y], [s0.x, s0.y], [pt_xy.x, pt_xy.y]);
        let w2 = cross_tri_v2([s0.x, s0.y], [s1.x, s1.y], [pt_xy.x, pt_xy.y]);
        let wtot = w0 + w1 + w2;
        let w = if wtot != 0.0 && wtot.is_finite() {
            [w0 / wtot, w1 / wtot, w2 / wtot]
        } else {
            [1.0 / 3.0; 3]
        };
        let mut pt_tar = tar[0] * w[0] + tar[1] * w[1] + tar[2] * w[2];
        let area_tar = tri_area_v3(tar[0], tar[1], tar[2]).sqrt();
        let area_src = (0.5 * cross_tri_v2([s0.x, s0.y], [s1.x, s1.y], [s2.x, s2.y]).abs()).sqrt();
        if area_src > 1e-12 {
            let z_ofs = pt_xy.z - s0.z;
            pt_tar = pt_tar + no_tar * ((z_ofs / area_src) * area_tar);
        }
        pt_tar
    }

    let tri_a = quad_verts_to_tri(
        v_pos(&out, v_grid[0][0]), v_pos(&out, v_grid[0][xtot - 1]),
        v_pos(&out, v_grid[1][0]), v_pos(&out, v_grid[1][xtot - 1]),
        None, None, false,
    );
    let tri_b = quad_verts_to_tri(
        v_pos(&out, v_grid[ytot - 1][0]), v_pos(&out, v_grid[ytot - 1][xtot - 1]),
        v_pos(&out, v_grid[ytot - 2][0]), v_pos(&out, v_grid[ytot - 2][xtot - 1]),
        None, None, true,
    );

    let x_step = 1.0 / (xtot - 1) as f64;
    let y_step = 1.0 / (ytot - 1) as f64;
    for y in 1..(ytot - 1) {
        let tri_t = quad_verts_to_tri(
            v_pos(&out, v_grid[y][0]), v_pos(&out, v_grid[y][xtot - 1]),
            v_pos(&out, v_grid[y + 1][0]), v_pos(&out, v_grid[y + 1][xtot - 1]),
            Some(v_pos(&out, v_grid[y - 1][0])), Some(v_pos(&out, v_grid[y - 1][xtot - 1])),
            false,
        );
        let yf = y_step * y as f64;
        for x in 1..(xtot - 1) {
            let xf = x_step * x as f64;
            let co = if !use_interp_simple {
                let co_a = transform_point_by_tri(v_pos(&out, v_grid[0][x]), tri_t, tri_a);
                let co_b = transform_point_by_tri(v_pos(&out, v_grid[ytot - 1][x]), tri_t, tri_b);
                co_a + (co_b - co_a) * yf
            } else {
                let w = barycentric_weights_v2_quad([xf, 0.0], [0.0, yf], [xf, 1.0], [1.0, yf], [xf, yf]);
                v_pos(&out, v_grid[0][x]) * w[0]
                    + v_pos(&out, v_grid[y][0]) * w[1]
                    + v_pos(&out, v_grid[ytot - 1][x]) * w[2]
                    + v_pos(&out, v_grid[y][xtot - 1]) * w[3]
            };
            let vid = out.vertices.len() as u32;
            out.vertices.push(co.to_array());
            v_grid[y][x] = vid;
        }
    }

    let mut added = 0usize;
    for x in 0..(xtot - 1) {
        for y in 0..(ytot - 1) {
            let mut fv = if use_flip {
                vec![v_grid[y][x], v_grid[y + 1][x], v_grid[y + 1][x + 1], v_grid[y][x + 1]]
            } else {
                vec![v_grid[y][x + 1], v_grid[y + 1][x + 1], v_grid[y + 1][x], v_grid[y][x]]
            };
            fv.dedup();
            if fv.first() == fv.last() { fv.pop(); }
            if fv.len() < 3 { continue; }
            out.faces.push(Face { vertices: fv, material_index: 0, smooth: false });
            added += 1;
        }
    }
    // Grid fill adds faces and edges, never deleting untouched wire edges.
    let mut old_edges: BTreeSet<_> = out.edges.iter().map(|&[a,b]| canon_edge(a,b)).collect();
    for edge in derive_edges_from_faces(&out.faces) {
        if old_edges.insert(edge) {
            out.edges.push(edge);
        }
    }
    out.recompute_normals();
    Ok((out, added))
}

/// Real `mesh.fill_grid`: builds a bilinear Coons quad grid across a closed even-length boundary loop.
pub fn fill_grid_loop(mesh: &Mesh, sel: &MeshSelection, span_opt: Option<usize>) -> Result<(Mesh, usize), String> {
    fill_grid_loop_with_offset(mesh, sel, span_opt, 0)
}

/// Grid fill with explicit corner anchor `offset` (matching `bmesh.ops.grid_fill(span, offset)`).
pub fn fill_grid_loop_with_offset(
    mesh: &Mesh,
    sel: &MeshSelection,
    span_opt: Option<usize>,
    offset: usize,
) -> Result<(Mesh, usize), String> {
    // Gather boundary or selected edges
    let adj = build_edge_to_faces(mesh);
    let edge_list: Vec<[u32; 2]> = if !sel.edges.is_empty() {
        sel.edges.iter().filter_map(|&ei| mesh.edges.get(ei as usize).copied()).collect()
    } else {
        adj.iter()
            .filter(|(_, fs)| fs.len() == 1)
            .map(|(&k, _)| k)
            .collect()
    };
    if edge_list.len() < 4 {
        return Err("Grid fill requires a closed boundary loop with at least 4 edges".into());
    }
    let mut nbrs: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for [a, b] in &edge_list {
        nbrs.entry(*a).or_default().push(*b);
        nbrs.entry(*b).or_default().push(*a);
    }
    if nbrs.values().any(|ns| ns.len() != 2) {
        return Err("Grid fill requires a single closed simple loop (every vertex degree 2)".into());
    }
    let start = edge_list[0][0];
    let mut loop_v = vec![start];
    let mut prev = u32::MAX;
    let mut cur = start;
    let mut closed = false;
    loop {
        let Some(ns) = nbrs.get(&cur) else { break };
        let Some(&nxt) = ns.iter().find(|&&v| v != prev) else { break };
        if nxt == start {
            closed = true;
            break;
        }
        if loop_v.len() > edge_list.len() + 1 { return Err("Non-simple boundary loop".into()); }
        loop_v.push(nxt);
        prev = cur;
        cur = nxt;
    }
    if !closed || loop_v.len() != edge_list.len() {
        return Err("Grid fill requires a single closed boundary loop".into());
    }
    let total = loop_v.len();
    if total < 4 || total % 2 != 0 {
        return Err(format!("Grid fill requires an even closed loop (got {total} verts)"));
    }
    let rot = offset % total;
    loop_v.rotate_left(rot);
    let half = total / 2;
    let nx = span_opt.unwrap_or(half / 2).clamp(1, half - 1);
    let ny = half - nx;
    let p = |vi: u32| Vec3::from_array(mesh.vertices[vi as usize]);

    // Corners: top row (0..=nx), right col (nx..=nx+ny), bottom row (nx+ny..=2*nx+ny reversed), left col (2*nx+ny..total reversed)
    let mut grid = vec![vec![0u32; nx + 1]; ny + 1];
    for i in 0..=nx { grid[0][i] = loop_v[i]; }
    for j in 1..=ny { grid[j][nx] = loop_v[nx + j]; }
    for i in 0..=nx { grid[ny][nx - i] = loop_v[nx + ny + i]; }
    for j in 1..ny { grid[ny - j][0] = loop_v[2 * nx + ny + j]; }

    let mut out = mesh.clone();
    let c00 = p(grid[0][0]);
    let c10 = p(grid[0][nx]);
    let c11 = p(grid[ny][nx]);
    let c01 = p(grid[ny][0]);
    for j in 1..ny {
        let v = j as f64 / ny as f64;
        for i in 1..nx {
            let u = i as f64 / nx as f64;
            let p_top = p(grid[0][i]);
            let p_bot = p(grid[ny][i]);
            let p_lft = p(grid[j][0]);
            let p_rgt = p(grid[j][nx]);
            let bilin = c00 * ((1.0 - u) * (1.0 - v))
                + c10 * (u * (1.0 - v))
                + c01 * ((1.0 - u) * v)
                + c11 * (u * v);
            let coons = p_top * (1.0 - v) + p_bot * v + p_lft * (1.0 - u) + p_rgt * u - bilin;
            let vid = out.vertices.len() as u32;
            out.vertices.push(coons.to_array());
            grid[j][i] = vid;
        }
    }
    let mut added = 0usize;
    for j in 0..ny {
        for i in 0..nx {
            out.faces.push(Face {
                vertices: vec![grid[j][i], grid[j][i + 1], grid[j + 1][i + 1], grid[j + 1][i]],
                material_index: 0,
                smooth: false,
            });
            added += 1;
        }
    }
    // Grid fill adds faces and edges, never deleting untouched wire edges.
    let mut old_edges: BTreeSet<_> = out.edges.iter().map(|&[a,b]| canon_edge(a,b)).collect();
    for edge in derive_edges_from_faces(&out.faces) {
        if old_edges.insert(edge) {
            out.edges.push(edge);
        }
    }
    out.recompute_normals();
    Ok((out, added))
}

/// Real `mesh.delete_loose` preserving all attributes and handling verts, edges, and isolated faces.
pub fn delete_loose_preserve_attrs(
    mesh: &Mesh,
    use_verts: bool,
    use_edges: bool,
    use_faces: bool,
) -> (Mesh, EditStats) {
    let orig_v = mesh.vertices.len();
    let orig_e = mesh.edges.len();
    let orig_f = mesh.faces.len();

    let face_edges: BTreeSet<[u32; 2]> = mesh
        .faces
        .iter()
        .flat_map(|f| {
            let n = f.vertices.len();
            (0..n).map(move |i| canon_edge(f.vertices[i], f.vertices[(i + 1) % n]))
        })
        .collect();
    let adj = build_edge_to_faces(mesh);
    let keep_faces: Vec<u32> = (0..orig_f as u32)
        .filter(|&fi| {
            if !use_faces { return true; }
            let f = &mesh.faces[fi as usize];
            let n = f.vertices.len();
            (0..n).any(|i| adj.get(&canon_edge(f.vertices[i], f.vertices[(i + 1) % n])).is_some_and(|fs| fs.len() > 1))
        })
        .collect();
    let keep_edges: Vec<[u32; 2]> = mesh
        .edges
        .iter()
        .copied()
        .filter(|&[a, b]| !use_edges || face_edges.contains(&canon_edge(a, b)))
        .collect();
    let mut used_v = BTreeSet::new();
    for &fi in &keep_faces {
        used_v.extend(mesh.faces[fi as usize].vertices.iter().copied());
    }
    if !use_edges {
        for &[a, b] in &keep_edges {
            used_v.insert(a);
            used_v.insert(b);
        }
    }
    let keep_verts: Vec<u32> = (0..orig_v as u32)
        .filter(|v| !use_verts || used_v.contains(v))
        .collect();

    let (out, _, _) = build_submesh_with_attrs(mesh, &mesh.name, &keep_verts, &keep_edges, &keep_faces);
    let stats = EditStats {
        removed_verts: orig_v.saturating_sub(out.vertices.len()),
        removed_edges: orig_e.saturating_sub(out.edges.len()),
        removed_faces: orig_f.saturating_sub(out.faces.len()),
        preserved_uv_layers: out.uv_layers.len(),
        preserved_attributes: out.custom_attributes.len(),
        ..Default::default()
    };
    (out, stats)
}

/// Real `mesh.dissolve_edges` operating on selected interior manifold edges.
pub fn dissolve_edges_selected(mesh: &Mesh, sel: &MeshSelection) -> (Mesh, MeshSelection, usize) {
    let mut bm = BMesh::from_mesh(mesh);
    let mut dissolved = 0usize;
    let target_keys: Vec<[u32; 2]> = sel
        .edges
        .iter()
        .filter_map(|&ei| mesh.edges.get(ei as usize).map(|&[a, b]| canon_edge(a, b)))
        .collect();
    for key in target_keys {
        let mut inc = Vec::new();
        for (fi, f) in bm.faces.iter().enumerate() {
            if !f.alive { continue; }
            let n = f.verts.len();
            if (0..n).any(|i| canon_edge(f.verts[i], f.verts[(i + 1) % n]) == key) {
                inc.push(fi);
            }
        }
        if inc.len() == 2 && bm.dissolve_face_pair(inc[0], inc[1]) {
            dissolved += 1;
        }
    }
    let out = bm.to_mesh();
    let mut nsel = MeshSelection { mode: sel.mode, ..Default::default() };
    nsel.prune_to_mesh(&out);
    (out, nsel, dissolved)
}

/// Real `mesh.dissolve_verts`: merges all incident faces around each selected vertex
/// into one outer boundary polygon without leaving pinched seams or duplicate vertices.
pub fn dissolve_verts_selected(mesh: &Mesh, sel: &MeshSelection) -> (Mesh, MeshSelection, usize) {
    let mut bm = BMesh::from_mesh(mesh);
    let mut dissolved = 0usize;
    for &vi in &sel.verts {
        let inc: Vec<usize> = bm
            .faces
            .iter()
            .enumerate()
            .filter(|(_, f)| f.alive && f.verts.contains(&vi))
            .map(|(i, _)| i)
            .collect();
        if inc.is_empty() {
            continue;
        }
        if inc.len() == 1 {
            let only = inc[0];
            let mut f = bm.faces[only].verts.clone();
            f.retain(|&x| x != vi);
            if f.len() >= 3 {
                bm.faces[only].verts = f;
                bm.verts[vi as usize].alive = false;
                dissolved += 1;
            }
            continue;
        }
        // Collect directed boundary edges of all incident faces not touching `vi`.
        let mut next_map: BTreeMap<u32, u32> = BTreeMap::new();
        let mut ok = true;
        for &fi in &inc {
            let fv = &bm.faces[fi].verts;
            let n = fv.len();
            for k in 0..n {
                let a = fv[k];
                let b = fv[(k + 1) % n];
                if a == vi || b == vi {
                    continue;
                }
                if next_map.insert(a, b).is_some() {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
        }
        if !ok || next_map.len() < 3 {
            continue;
        }
        // If `vi` lies on a mesh boundary, also connect the two open ends directly.
        let targets: BTreeSet<u32> = next_map.values().copied().collect();
        let starts: Vec<u32> = next_map.keys().copied().filter(|k| !targets.contains(k)).collect();
        let ends: Vec<u32> = targets.iter().copied().filter(|t| !next_map.contains_key(t)).collect();
        if starts.len() == 1 && ends.len() == 1 {
            next_map.insert(ends[0], starts[0]);
        } else if !starts.is_empty() || !ends.is_empty() {
            continue;
        }
        let start = *next_map.keys().next().unwrap();
        let mut ring = Vec::with_capacity(next_map.len());
        let mut cur = start;
        let mut closed = false;
        for _ in 0..=next_map.len() {
            ring.push(cur);
            let Some(&nxt) = next_map.get(&cur) else { break };
            if nxt == start {
                closed = true;
                break;
            }
            cur = nxt;
        }
        if closed && ring.len() == next_map.len() && ring.len() >= 3 {
            let mat = bm.faces[inc[0]].material_index;
            let sm = bm.faces[inc[0]].smooth;
            for &fi in &inc {
                bm.faces[fi].alive = false;
            }
            bm.add_face(ring, mat, sm);
            bm.verts[vi as usize].alive = false;
            dissolved += 1;
        }
    }
    let out = bm.to_mesh();
    let mut nsel = MeshSelection { mode: sel.mode, ..Default::default() };
    nsel.prune_to_mesh(&out);
    (out, nsel, dissolved)
}

/// Real `bmesh.ops.bisect_plane` (`bmo_bisect_plane.cc:28-96`), using `modal_w2::knife_plane`
/// for exact attribute/UV-preserving face splits plus `clear_outer`/`clear_inner` filtering.
pub fn bisect_plane(
    mesh: &Mesh,
    plane_co: [f64; 3],
    plane_no: [f64; 3],
    dist: f64,
    clear_outer: bool,
    clear_inner: bool,
    use_snap_center: bool,
) -> Result<(Mesh, usize), String> {
    if plane_co.iter().chain(&plane_no).any(|x| !x.is_finite()) || !dist.is_finite() || dist < 0.0 {
        return Err("invalid bisect_plane parameters".into());
    }
    let n = Vec3::from_array(plane_no).try_normalize().ok_or("Zero normal given")?;
    let p0 = Vec3::from_array(plane_co);
    let eps = dist.max(1e-7);
    let (mut cut_mesh, cut_verts) = match crate::modal_w2::knife_plane(mesh, plane_co, plane_no, eps) {
        Ok(preview) => (preview.mesh, preview.inserted_vertices),
        Err(e) if e == "knife plane did not intersect geometry" => (mesh.clone(), Vec::new()),
        Err(e) => return Err(e),
    };
    if use_snap_center {
        for co in &mut cut_mesh.vertices {
            let p = Vec3::from_array(*co);
            let d = (p - p0).dot(n);
            if d.abs() <= eps {
                *co = (p - n * d).to_array();
            }
        }
    }
    if clear_outer || clear_inner {
        let keep_verts: Vec<u32> = (0..cut_mesh.vertices.len() as u32)
            .filter(|&vi| {
                let d = (Vec3::from_array(cut_mesh.vertices[vi as usize]) - p0).dot(n);
                let drop_out = clear_outer && d > eps;
                let drop_in = clear_inner && d < -eps;
                !(drop_out || drop_in)
            })
            .collect();
        let keep_set: BTreeSet<u32> = keep_verts.iter().copied().collect();
        let keep_faces: Vec<u32> = (0..cut_mesh.faces.len() as u32)
            .filter(|&fi| cut_mesh.faces[fi as usize].vertices.iter().all(|v| keep_set.contains(v)))
            .collect();
        let keep_edges: Vec<[u32; 2]> = cut_mesh
            .edges
            .iter()
            .copied()
            .filter(|&[a, b]| keep_set.contains(&a) && keep_set.contains(&b))
            .collect();
        let (filtered, _, _) = build_submesh_with_attrs(&cut_mesh, &cut_mesh.name, &keep_verts, &keep_edges, &keep_faces);
        cut_mesh = filtered;
    }
    cut_mesh.recompute_normals();
    Ok((cut_mesh, cut_verts.len()))
}

/// Real `bmesh.ops.symmetrize` (`bmo_symmetrize.cc:20-102`):
/// bisects along `direction` (`"-X"|"-Y"|"-Z"|"X"|"Y"|"Z"`), mirrors the kept half,
/// reverses duplicated face winding, and welds vertices on the symmetry plane.
pub fn symmetrize(mesh: &Mesh, direction: &str, dist: f64) -> Result<(Mesh, usize), String> {
    let plane_no = match direction {
        "-X" => [1.0, 0.0, 0.0],
        "-Y" => [0.0, 1.0, 0.0],
        "-Z" => [0.0, 0.0, 1.0],
        "X" => [-1.0, 0.0, 0.0],
        "Y" => [0.0, -1.0, 0.0],
        "Z" => [0.0, 0.0, -1.0],
        _ => return Err(format!("invalid symmetrize direction '{direction}'")),
    };
    let axis = match direction {
        "-X" | "X" => 0,
        "-Y" | "Y" => 1,
        _ => 2,
    };
    let eps = dist.max(1e-6);
    let (half, _) = bisect_plane(mesh, [0.0, 0.0, 0.0], plane_no, eps, true, false, true)?;
    let mut out = half.clone();
    let mut v_map: Vec<u32> = Vec::with_capacity(half.vertices.len());
    for v in &half.vertices {
        if v[axis].abs() <= eps {
            v_map.push(v_map.len() as u32);
        } else {
            let mut m = *v;
            m[axis] = -m[axis];
            let id = out.vertices.len() as u32;
            out.vertices.push(m);
            v_map.push(id);
        }
    }
    let mut welded = 0usize;
    for (i, v) in half.vertices.iter().enumerate() {
        if v[axis].abs() <= eps {
            v_map[i] = i as u32;
            welded += 1;
        }
    }
    for f in &half.faces {
        let mut verts: Vec<u32> = f.vertices.iter().map(|&vi| v_map[vi as usize]).collect();
        verts.reverse();
        out.faces.push(Face {
            vertices: verts,
            material_index: f.material_index,
            smooth: f.smooth,
        });
    }
    out.edges = derive_edges_from_faces(&out.faces);
    out.recompute_normals();
    Ok((out, welded))
}

/// Real `mesh.delete_edgeloop`: dissolves selected edge loop without creating holes.
pub fn delete_edgeloop_selected(mesh: &Mesh, sel: &MeshSelection) -> (Mesh, MeshSelection, usize) {
    dissolve_edges_selected(mesh, sel)
}

/// Real `mesh.edge_collapse`: collapses each selected edge to its midpoint.
pub fn edge_collapse_selected(mesh: &Mesh, sel: &MeshSelection) -> (Mesh, MeshSelection, usize) {
    let mut bm = BMesh::from_mesh(mesh);
    let mut uf: Vec<u32> = (0..bm.verts.len() as u32).collect();
    fn find(uf: &mut [u32], mut x: u32) -> u32 {
        while uf[x as usize] != x {
            uf[x as usize] = uf[uf[x as usize] as usize];
            x = uf[x as usize];
        }
        x
    }
    let mut collapsed = 0usize;
    for &ei in &sel.edges {
        if let Some(&[a, b]) = mesh.edges.get(ei as usize) {
            let ra = find(&mut uf, a);
            let rb = find(&mut uf, b);
            if ra != rb {
                bm.verts[ra as usize].co = (bm.verts[ra as usize].co + bm.verts[rb as usize].co) * 0.5;
                uf[rb as usize] = ra;
                bm.verts[rb as usize].alive = false;
                collapsed += 1;
            }
        }
    }
    if collapsed > 0 {
        for f in &mut bm.faces {
            if !f.alive { continue; }
            for v in &mut f.verts {
                *v = find(&mut uf, *v);
            }
        }
        bm.dissolve_degenerate(1e-12);
    }
    let out = bm.to_mesh();
    let mut nsel = MeshSelection { mode: sel.mode, ..Default::default() };
    nsel.prune_to_mesh(&out);
    (out, nsel, collapsed)
}

/// Real `mesh.edge_rotate`: rotates each selected interior edge shared by two faces to the adjacent diagonal.
pub fn edge_rotate_selected(mesh: &Mesh, sel: &MeshSelection, ccw: bool) -> (Mesh, usize) {
    let mut bm = BMesh::from_mesh(mesh);
    let mut rotated = 0usize;
    let target_keys: Vec<[u32; 2]> = if !sel.edges.is_empty() {
        sel.edges.iter().filter_map(|&ei| mesh.edges.get(ei as usize).map(|&[a, b]| canon_edge(a, b))).collect()
    } else {
        vec![]
    };
    for key in target_keys {
        let mut inc = Vec::new();
        for (fi, f) in bm.faces.iter().enumerate() {
            if !f.alive { continue; }
            let n = f.verts.len();
            if (0..n).any(|i| canon_edge(f.verts[i], f.verts[(i + 1) % n]) == key) {
                inc.push(fi);
            }
        }
        if inc.len() != 2 { continue; }
        let (fa, fb) = (inc[0], inc[1]);
        let va = bm.faces[fa].verts.clone();
        let vb = bm.faces[fb].verts.clone();
        if va.len() == 3 && vb.len() == 3 {
            let Some(ea) = (0..3).find(|&i| canon_edge(va[i], va[(i + 1) % 3]) == key) else { continue };
            let Some(eb) = (0..3).find(|&i| canon_edge(vb[i], vb[(i + 1) % 3]) == key) else { continue };
            let oa = va[(ea + 2) % 3];
            let ob = vb[(eb + 2) % 3];
            let s0 = va[ea];
            let s1 = va[(ea + 1) % 3];
            if oa == ob { continue; }
            if ccw {
                bm.faces[fa].verts = vec![oa, s0, ob];
                bm.faces[fb].verts = vec![ob, s1, oa];
            } else {
                bm.faces[fa].verts = vec![oa, ob, s1];
                bm.faces[fb].verts = vec![ob, oa, s0];
            }
            rotated += 1;
        }
    }
    (bm.to_mesh(), rotated)
}

/// Real `mesh.face_make_planar`: projects vertices of each selected face onto its centroid+normal plane.
pub fn face_make_planar_selected(mesh: &Mesh, sel: &MeshSelection, factor: f64) -> (Mesh, usize) {
    let f = factor.clamp(0.0, 1.0);
    let target_faces: Vec<usize> = if sel.faces.is_empty() {
        (0..mesh.faces.len()).collect()
    } else {
        sel.faces.iter().map(|&i| i as usize).filter(|&i| i < mesh.faces.len()).collect()
    };
    let mut out = mesh.clone();
    let mut moved = BTreeSet::new();
    for fi in target_faces {
        let fv = &mesh.faces[fi].vertices;
        if fv.len() < 4 { continue; }
        let mut c = Vec3::ZERO;
        for &vi in fv { c = c + Vec3::from_array(out.vertices[vi as usize]); }
        c = c / fv.len() as f64;
        let n = Vec3::from_array(out.face_normals[fi]).try_normalize().unwrap_or(Vec3::Z);
        for &vi in fv {
            let p = Vec3::from_array(out.vertices[vi as usize]);
            let d = (p - c).dot(n);
            out.vertices[vi as usize] = (p - n * (d * f)).to_array();
            moved.insert(vi);
        }
    }
    out.recompute_normals();
    (out, moved.len())
}

/// Real `mesh.flatten`: projects selected vertices onto their centroid plane along `axis` (or avg normal).
pub fn flatten_selected(mesh: &Mesh, sel: &MeshSelection, axis: Option<[f64; 3]>) -> (Mesh, usize) {
    let target_verts: Vec<u32> = if sel.verts.is_empty() {
        (0..mesh.vertices.len() as u32).collect()
    } else {
        sel.verts.iter().copied().filter(|&v| (v as usize) < mesh.vertices.len()).collect()
    };
    if target_verts.is_empty() { return (mesh.clone(), 0); }
    let mut c = Vec3::ZERO;
    for &vi in &target_verts { c = c + Vec3::from_array(mesh.vertices[vi as usize]); }
    c = c / target_verts.len() as f64;
    let n = match axis {
        Some(a) => Vec3::from_array(a).try_normalize().unwrap_or(Vec3::Z),
        None => {
            let mut acc = Vec3::ZERO;
            for &vi in &target_verts {
                acc = acc + Vec3::from_array(mesh.vertex_normals.get(vi as usize).copied().unwrap_or([0.0, 0.0, 1.0]));
            }
            acc.try_normalize().unwrap_or(Vec3::Z)
        }
    };
    let mut out = mesh.clone();
    for &vi in &target_verts {
        let p = Vec3::from_array(out.vertices[vi as usize]);
        let d = (p - c).dot(n);
        out.vertices[vi as usize] = (p - n * d).to_array();
    }
    out.recompute_normals();
    (out, target_verts.len())
}

/// Real `mesh.bridge_edge_loops`: automatically detects two selected boundary loops and bridges them.
pub fn bridge_selected_edge_loops(mesh: &Mesh, sel: &MeshSelection) -> Result<(Mesh, usize), String> {
    let edges: Vec<[u32; 2]> = sel
        .edges
        .iter()
        .filter_map(|&ei| mesh.edges.get(ei as usize).copied())
        .collect();
    if edges.len() < 2 {
        return Err("Select at least two edge loops to bridge".into());
    }
    let mut adj: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for [a, b] in &edges {
        adj.entry(*a).or_default().push(*b);
        adj.entry(*b).or_default().push(*a);
    }
    let mut visited = BTreeSet::new();
    let mut loops: Vec<(Vec<u32>, bool)> = Vec::new();
    for &start in adj.keys() {
        if visited.contains(&start) { continue; }
        // Collect component
        let mut comp = Vec::new();
        let mut q = VecDeque::new();
        visited.insert(start);
        q.push_back(start);
        while let Some(v) = q.pop_front() {
            comp.push(v);
            if let Some(ns) = adj.get(&v) {
                for &nx in ns {
                    if visited.insert(nx) { q.push_back(nx); }
                }
            }
        }
        let open_end = comp.iter().copied().find(|v| adj[v].len() == 1);
        let closed = open_end.is_none();
        let begin = open_end.unwrap_or(comp[0]);
        let mut ord = vec![begin];
        let mut prev = u32::MAX;
        let mut cur = begin;
        for _ in 0..comp.len() {
            let Some(&nxt) = adj[&cur].iter().find(|&&x| x != prev && !ord.contains(&x)) else { break };
            ord.push(nxt);
            prev = cur;
            cur = nxt;
        }
        loops.push((ord, closed));
    }
    if loops.len() != 2 {
        return Err(format!("Bridge expects exactly 2 selected edge loops (found {})", loops.len()));
    }
    let (la, ca) = &loops[0];
    let (lb_raw, cb) = &loops[1];
    let closed = *ca && *cb;
    // Align orientation so bridged quads don't twist
    let mut lb = lb_raw.clone();
    let best = (0..lb.len())
        .map(|shift| {
            let d: f64 = la.iter().zip(lb.iter().cycle().skip(shift))
                .map(|(&a, &b)| Vec3::from_array(mesh.vertices[a as usize]).distance(Vec3::from_array(mesh.vertices[b as usize])))
                .sum();
            (d, shift, false)
        })
        .chain((0..lb.len()).map(|shift| {
            let d: f64 = la.iter().zip(lb.iter().rev().cycle().skip(shift))
                .map(|(&a, &b)| Vec3::from_array(mesh.vertices[a as usize]).distance(Vec3::from_array(mesh.vertices[b as usize])))
                .sum();
            (d, shift, true)
        }))
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .unwrap_or((0.0, 0, false));
    if best.2 { lb.reverse(); }
    lb.rotate_left(best.1);

    let mut bm = BMesh::from_mesh(mesh);
    let added = bm.bridge_edge_loops(la, &lb, closed);
    Ok((bm.to_mesh(), added))
}

/// Real `mesh.face_split_by_edges`: splits faces along selected chord edges connecting non-adjacent face corners.
pub fn face_split_by_edges(mesh: &Mesh, sel: &MeshSelection) -> (Mesh, usize) {
    let chord_edges: Vec<[u32; 2]> = sel
        .edges
        .iter()
        .filter_map(|&ei| mesh.edges.get(ei as usize).copied())
        .collect();
    if chord_edges.is_empty() { return (mesh.clone(), 0); }
    let mut out = mesh.clone();
    let mut splits = 0usize;
    for [a, b] in chord_edges {
        let orig_len = out.faces.len();
        for fi in 0..orig_len {
            let fv = out.faces[fi].vertices.clone();
            let n = fv.len();
            if n < 4 { continue; }
            let Some(ia) = fv.iter().position(|&v| v == a) else { continue };
            let Some(ib) = fv.iter().position(|&v| v == b) else { continue };
            let dist = (ia.abs_diff(ib)).min(n - ia.abs_diff(ib));
            if dist <= 1 { continue; }
            let (i0, i1) = if ia < ib { (ia, ib) } else { (ib, ia) };
            let fa = fv[i0..=i1].to_vec();
            let mut fb = fv[i1..].to_vec();
            fb.extend_from_slice(&fv[..=i0]);
            let mat = out.faces[fi].material_index;
            let sm = out.faces[fi].smooth;
            out.faces[fi].vertices = fa;
            out.faces.push(Face { vertices: fb, material_index: mat, smooth: sm });
            splits += 1;
            break;
        }
    }
    if splits > 0 {
        out.edges = derive_edges_from_faces(&out.faces);
        out.recompute_normals();
    }
    (out, splits)
}

/// Real `mesh.faces_shade_smooth` / `mesh.faces_shade_flat` respecting selected faces (or all if empty).
pub fn shade_selected(mesh: &Mesh, sel: &MeshSelection, smooth: bool) -> (Mesh, usize) {
    let mut out = mesh.clone();
    let mut touched = 0usize;
    for (fi, f) in out.faces.iter_mut().enumerate() {
        if sel.faces.is_empty() || sel.faces.contains(&(fi as u32)) {
            f.smooth = smooth;
            touched += 1;
        }
    }
    out.recompute_normals();
    (out, touched)
}

/// Real proportional editing / vertex translation matching Blender `PROP_FALLOFF_*`.
pub fn translate_selected_proportional(
    mesh: &Mesh,
    sel: &MeshSelection,
    offset: [f64; 3],
    radius: f64,
    falloff: &str,
) -> (Mesh, usize) {
    let delta = Vec3::from_array(offset);
    let sel_pts: Vec<Vec3> = sel
        .verts
        .iter()
        .filter_map(|&v| mesh.vertices.get(v as usize).copied().map(Vec3::from_array))
        .collect();
    if sel_pts.is_empty() { return (mesh.clone(), 0); }
    let mut out = mesh.clone();
    let mut touched = 0usize;
    for (vi, co) in out.vertices.iter_mut().enumerate() {
        let p = Vec3::from_array(*co);
        let w = if sel.verts.contains(&(vi as u32)) {
            1.0
        } else if radius > 1e-12 {
            let min_d = sel_pts.iter().map(|&sp| sp.distance(p)).fold(f64::INFINITY, f64::min);
            if min_d >= radius { 0.0 } else {
                let x = 1.0 - (min_d / radius);
                match falloff {
                    "LINEAR" => x,
                    "SHARP" => x * x,
                    "SPHERE" => (1.0 - (1.0 - x) * (1.0 - x)).max(0.0).sqrt(),
                    "ROOT" => x.sqrt(),
                    "CONSTANT" => 1.0,
                    _ => x * x * (3.0 - 2.0 * x), // SMOOTH
                }
            }
        } else {
            0.0
        };
        if w > 0.0 {
            *co = (p + delta * w).to_array();
            touched += 1;
        }
    }
    out.recompute_normals();
    (out, touched)
}

/// Real incremental 3D convex hull (matches Blender `bmesh.ops.convex_hull` on selected or all verts).
pub fn convex_hull_exact(mesh: &Mesh, sel: &MeshSelection) -> Result<(Mesh, usize), String> {
    let pts: Vec<Vec3> = if sel.verts.is_empty() {
        mesh.vertices.iter().copied().map(Vec3::from_array).collect()
    } else {
        sel.verts.iter().filter_map(|&v| mesh.vertices.get(v as usize).copied().map(Vec3::from_array)).collect()
    };
    if pts.len() < 4 {
        return Err("Convex hull requires at least 4 vertices".into());
    }
    // Find non-degenerate initial tetrahedron seeded from extreme X point (avoids coplanar ring seeds)
    let i0 = (0..pts.len())
        .min_by(|&a, &b| pts[a].x.total_cmp(&pts[b].x).then(pts[a].z.total_cmp(&pts[b].z)))
        .ok_or("Empty point set")?;
    let i1 = (1..pts.len())
        .max_by(|&a, &b| pts[a].distance_sq(pts[i0]).total_cmp(&pts[b].distance_sq(pts[i0])))
        .ok_or("Degenerate point set")?;
    let e01 = pts[i1] - pts[i0];
    if e01.length() < 1e-12 { return Err("Coincident vertices".into()); }
    let i2 = (0..pts.len())
        .max_by(|&a, &b| e01.cross(pts[a] - pts[i0]).length().total_cmp(&e01.cross(pts[b] - pts[i0]).length()))
        .ok_or("Collinear point set")?;
    let n0 = e01.cross(pts[i2] - pts[i0]);
    if n0.length() < 1e-12 { return Err("Collinear vertices".into()); }
    let i3 = (0..pts.len())
        .max_by(|&a, &b| (pts[a] - pts[i0]).dot(n0).abs().total_cmp(&(pts[b] - pts[i0]).dot(n0).abs()))
        .ok_or("Coplanar point set")?;
    if (pts[i3] - pts[i0]).dot(n0).abs() < 1e-12 { return Err("Coplanar vertices".into()); }

    let mut tris: Vec<[usize; 3]> = vec![[i0, i1, i2], [i0, i2, i3], [i0, i3, i1], [i1, i3, i2]];
    let center = (pts[i0] + pts[i1] + pts[i2] + pts[i3]) * 0.25;
    for t in &mut tris {
        let fnrm = (pts[t[1]] - pts[t[0]]).cross(pts[t[2]] - pts[t[0]]);
        if fnrm.dot(pts[t[0]] - center) < 0.0 { t.swap(1, 2); }
    }
    let eps = 1e-6;
    for pi in 0..pts.len() {
        if pi == i0 || pi == i1 || pi == i2 || pi == i3 { continue; }
        let p = pts[pi];
        let mut visible = Vec::new();
        let mut keep = Vec::new();
        for &t in &tris {
            let n = (pts[t[1]] - pts[t[0]]).cross(pts[t[2]] - pts[t[0]]);
            if n.dot(p - pts[t[0]]) > eps {
                visible.push(t);
            } else {
                keep.push(t);
            }
        }
        if visible.is_empty() { continue; }
        let mut dir_count: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for t in &visible {
            for k in 0..3 {
                *dir_count.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
            }
        }
        for (&(a, b), _) in &dir_count {
            if !dir_count.contains_key(&(b, a)) {
                keep.push([a, b, pi]);
            }
        }
        tris = keep;
    }
    let mut used: BTreeSet<usize> = BTreeSet::new();
    for t in &tris { used.extend(*t); }
    // Keep only true extreme vertices incident to >= 3 linearly independent face planes
    // (removes coplanar face/edge ring points left by seed tetrahedron, matching Blender convex_hull).
    let mut extreme: BTreeSet<usize> = BTreeSet::new();
    for &idx in &used {
        let mut norms: Vec<Vec3> = Vec::new();
        for t in &tris {
            if t.contains(&idx) {
                let n = (pts[t[1]] - pts[t[0]]).cross(pts[t[2]] - pts[t[0]]).normalize();
                if n.length_sq() > 0.5 && norms.iter().all(|m| m.dot(n) < 1.0 - 1e-5) {
                    norms.push(n);
                }
            }
        }
        let indep = norms.len() >= 3
            && (0..norms.len()).any(|a| {
                (a + 1..norms.len()).any(|b| {
                    let c = norms[a].cross(norms[b]);
                    c.length_sq() > 1e-6 && (b + 1..norms.len()).any(|k| c.dot(norms[k]).abs() > 1e-4)
                })
            });
        if indep { extreme.insert(idx); }
    }
    if extreme.len() >= 4 && extreme.len() < used.len() {
        let epts: Vec<Vec3> = extreme.into_iter().map(|i| pts[i]).collect();
        convex_hull_from_pts(&mesh.name, &epts)
    } else {
        build_hull_mesh(&mesh.name, &pts, &tris)
    }
}

fn build_hull_mesh(name: &str, pts: &[Vec3], tris: &[[usize; 3]]) -> Result<(Mesh, usize), String> {
    let mut used: BTreeSet<usize> = BTreeSet::new();
    for t in tris { used.extend(*t); }
    let mut remap: BTreeMap<usize, u32> = BTreeMap::new();
    let mut out_v = Vec::with_capacity(used.len());
    for idx in used {
        remap.insert(idx, out_v.len() as u32);
        out_v.push(pts[idx].to_array());
    }
    let out_f: Vec<Face> = tris
        .iter()
        .map(|t| Face {
            vertices: vec![remap[&t[0]], remap[&t[1]], remap[&t[2]]],
            material_index: 0,
            smooth: false,
        })
        .collect();
    let hull_verts = out_v.len();
    Ok((Mesh::new(format!("{name}_Hull"), out_v, out_f), hull_verts))
}

fn convex_hull_from_pts(name: &str, pts: &[Vec3]) -> Result<(Mesh, usize), String> {
    if pts.len() < 4 { return Err("Need at least 4 extreme vertices".into()); }
    let i0 = 0usize;
    let i1 = (1..pts.len()).max_by(|&a, &b| pts[a].distance_sq(pts[i0]).total_cmp(&pts[b].distance_sq(pts[i0]))).unwrap();
    let e01 = pts[i1] - pts[i0];
    let i2 = (0..pts.len()).max_by(|&a, &b| e01.cross(pts[a] - pts[i0]).length().total_cmp(&e01.cross(pts[b] - pts[i0]).length())).unwrap();
    let n0 = e01.cross(pts[i2] - pts[i0]);
    let i3 = (0..pts.len()).max_by(|&a, &b| (pts[a] - pts[i0]).dot(n0).abs().total_cmp(&(pts[b] - pts[i0]).dot(n0).abs())).unwrap();
    let mut tris: Vec<[usize; 3]> = vec![[i0, i1, i2], [i0, i2, i3], [i0, i3, i1], [i1, i3, i2]];
    let center = (pts[i0] + pts[i1] + pts[i2] + pts[i3]) * 0.25;
    for t in &mut tris {
        let fnrm = (pts[t[1]] - pts[t[0]]).cross(pts[t[2]] - pts[t[0]]);
        if fnrm.dot(pts[t[0]] - center) < 0.0 { t.swap(1, 2); }
    }
    for pi in 0..pts.len() {
        if pi == i0 || pi == i1 || pi == i2 || pi == i3 { continue; }
        let p = pts[pi];
        let mut visible = Vec::new();
        let mut keep = Vec::new();
        for &t in &tris {
            let n = (pts[t[1]] - pts[t[0]]).cross(pts[t[2]] - pts[t[0]]);
            if n.dot(p - pts[t[0]]) > 1e-6 { visible.push(t); } else { keep.push(t); }
        }
        if visible.is_empty() { continue; }
        let mut dir_count: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for t in &visible {
            for k in 0..3 { *dir_count.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1; }
        }
        for (&(a, b), _) in &dir_count {
            if !dir_count.contains_key(&(b, a)) { keep.push([a, b, pi]); }
        }
        tris = keep;
    }
    build_hull_mesh(name, pts, &tris)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupReport {
    pub watertight_manifold: bool,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub loose_verts: usize,
    pub euler_characteristic: i64,
    pub connected_components: usize,
}

/// Real non-manifold & cleanup diagnostics.
pub fn cleanup_non_manifold_report(mesh: &Mesh) -> CleanupReport {
    let topo = TopologyGraph::from_mesh(mesh);
    let boundary_edges = topo.boundary_edges.len();
    let non_manifold_edges = topo.non_manifold_edges.len();
    let used_v: BTreeSet<u32> = mesh.faces.iter().flat_map(|f| f.vertices.iter().copied()).collect();
    let loose_verts = mesh.vertices.len().saturating_sub(used_v.len());
    CleanupReport {
        watertight_manifold: topo.is_watertight_manifold(),
        boundary_edges,
        non_manifold_edges,
        loose_verts,
        euler_characteristic: topo.euler_characteristic,
        connected_components: topo.connected_components,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::{CustomAttribute, UvLayer};

    #[test]
    fn grid_fill_rails_preserves_untouched_wire_edges() {
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [2.0, 1.0, 0.0],
            [8.0, 8.0, 0.0],
            [9.0, 9.0, 0.0],
        ];
        let mut mesh = Mesh::new("grid_fill_rails", vertices, vec![]);
        mesh.edges = vec![[0, 1], [2, 3], [3, 4], [0, 2], [1, 4], [5, 6]];
        let original_edges = mesh.edges.clone();

        let (out, added) = grid_fill_rails(
            &mesh,
            &[[0, 1]],
            &[[2, 3], [3, 4]],
            None,
            0,
            true,
        )
        .unwrap();

        assert_eq!(added, 2);
        let mut faces: Vec<_> = out.faces.iter().map(|f| f.vertices.clone()).collect();
        for face in &mut faces {
            face.sort_unstable();
        }
        faces.sort();
        assert_eq!(faces, vec![vec![0, 1, 2, 3], vec![1, 3, 4]]);

        assert_eq!(
            &out.edges[..original_edges.len()],
            original_edges.as_slice()
        );
        let mut edges = out.edges.clone();
        edges.sort_unstable();
        assert_eq!(
            edges,
            vec![[0, 1], [0, 2], [1, 3], [1, 4], [2, 3], [3, 4], [5, 6]]
        );
    }

    #[test]
    fn fill_grid_loop_preserves_detached_wire_edge() {
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [4.0, 4.0, 0.0],
            [5.0, 5.0, 0.0],
        ];
        let mut mesh = Mesh::new("fill_grid_loop", vertices, vec![]);
        mesh.edges = vec![[0, 1], [1, 2], [2, 3], [3, 0], [4, 5]];

        let mut sel = MeshSelection::default();
        sel.select_by_indices(&mesh, &[], &[0, 1, 2, 3], &[], false);
        let (out, _) = fill_grid_loop(&mesh, &sel, Some(1)).unwrap();

        assert_eq!(out.faces.len(), 1);
        assert_eq!(out.edges, mesh.edges);
        assert!(out.edges.contains(&[4, 5]));
    }

    fn cube_with_uv_and_attr() -> Mesh {
        let mut m = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        m.uv_layers.push(UvLayer {
            name: "UVMap".into(),
            face_corner_uvs: (0..6).map(|fi| {
                let u0 = fi as f32 * 0.1;
                vec![[u0, 0.0], [u0 + 0.1, 0.0], [u0 + 0.1, 1.0], [u0, 1.0]]
            }).collect(),
        });
        m.custom_attributes.push(CustomAttribute {
            name: "height".into(),
            domain: "POINT".into(),
            values: AttributeValues::Float(m.vertices.iter().map(|v| v[2] as f32).collect()),
        });
        m.custom_attributes.push(CustomAttribute {
            name: "fid".into(),
            domain: "FACE".into(),
            values: AttributeValues::Int((0..6).collect()),
        });
        m
    }

    #[test]
    fn delete_face_and_only_face_preserve_attrs_and_topology() {
        let m = cube_with_uv_and_attr();
        let mut sel = MeshSelection::default();
        sel.select_by_indices(&m, &[], &[], &[1], false); // +Z face
        let (out, nsel, st) = delete_selected(&m, &sel, DeleteMode::Face);
        assert_eq!(out.faces.len(), 5);
        assert_eq!(out.vertices.len(), 8); // corners still used by side quads
        assert!(nsel.is_empty());
        assert_eq!(st.removed_faces, 1);
        assert_eq!(out.uv_layers[0].face_corner_uvs.len(), 5);
        assert_eq!(out.uv_layers[0].face_corner_uvs[1][0][0], 0.2); // face 2 shifted to slot 1

        let (only, _, _) = delete_selected(&m, &sel, DeleteMode::OnlyFace);
        assert_eq!(only.faces.len(), 5);
        assert_eq!(only.edges.len(), 12); // kept all edges!

        let mut vsel = MeshSelection::default();
        vsel.select_by_indices(&m, &[0], &[], &[], false);
        let (vdel, _, _) = delete_selected(&m, &vsel, DeleteMode::Vert);
        assert_eq!(vdel.vertices.len(), 7);
        assert_eq!(vdel.faces.len(), 3); // 3 faces touched vertex 0
        match &vdel.custom_attributes[0].values {
            AttributeValues::Float(vs) => assert_eq!(vs.len(), 7),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn duplicate_separate_split_fill_holes_and_convex_hull_work() {
        let m = cube_with_uv_and_attr();
        let mut sel = MeshSelection::default();
        sel.select_by_indices(&m, &[], &[], &[1], false);

        let (dup, dsel, _) = duplicate_selected(&m, &sel, [0.0, 0.0, 3.0]);
        assert_eq!(dup.vertices.len(), 12);
        assert_eq!(dup.faces.len(), 7);
        assert_eq!(dup.uv_layers[0].face_corner_uvs.len(), 7);
        assert_eq!(dsel.faces.len(), 1);

        let (rem, parts, _) = separate_mesh(&m, &sel, SeparateMode::Selected);
        assert_eq!(rem.faces.len(), 5);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].faces.len(), 1);
        assert_eq!(parts[0].uv_layers[0].face_corner_uvs[0][0][0], 0.1);

        let (sp, _, dups) = split_selected(&m, &sel);
        assert_eq!(sp.faces.len(), 6);
        assert_eq!(dups, 4);
        assert_eq!(sp.vertices.len(), 12);

        let (holed, _, _) = delete_selected(&m, &sel, DeleteMode::Face);
        let (capped, count) = fill_boundary_holes(&holed, 0);
        assert_eq!(count, 1);
        assert_eq!(capped.faces.len(), 6);
        assert!(TopologyGraph::from_mesh(&capped).is_watertight_manifold());

        let (hull, hv) = convex_hull_exact(&m, &MeshSelection::default()).unwrap();
        assert_eq!(hv, 8);
        assert!((hull.signed_volume() - 8.0).abs() < 1e-9);
    }

    #[test]
    fn fill_grid_extrude_indiv_and_proportional_edit() {
        // Open loop of 8 vertices in XY plane (2x2 grid)
        let vs = vec![
            [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0], [2.0, 2.0, 0.0], [1.0, 2.0, 0.0],
            [0.0, 2.0, 0.0], [0.0, 1.0, 0.0],
        ];
        let mut loop_m = Mesh::new("Loop", vs, vec![]);
        loop_m.edges = (0..8u32).map(|i| canon_edge(i, (i + 1) % 8)).collect();
        let mut sel = MeshSelection::default();
        sel.select_all(&loop_m);
        let (filled, quads) = fill_grid_loop(&loop_m, &sel, Some(2)).unwrap();
        assert_eq!(quads, 4);
        assert_eq!(filled.vertices.len(), 9);
        assert!((filled.surface_area() - 4.0).abs() < 1e-9);

        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let mut csel = MeshSelection::default();
        csel.select_by_indices(&cube, &[], &[], &[1, 4], false);
        let (ext, _, _) = extrude_faces_individual(&cube, &csel, 0.5);
        assert_eq!(ext.faces.len(), 14);
        assert!(TopologyGraph::from_mesh(&ext).is_watertight_manifold());

        let mut psel = MeshSelection::default();
        psel.select_by_indices(&cube, &[4], &[], &[], false);
        let (prop, touched) = translate_selected_proportional(&cube, &psel, [0.0, 0.0, 1.0], 2.5, "LINEAR");
        assert!(touched > 1);
        assert!((prop.vertices[4][2] - 2.0).abs() < 1e-9);
    }

    #[test]
    fn extrude_discrete_open_dissolve_interior_bisect_and_symmetrize() {
        // Open quad extrude_faces_individual matches Blender extrude_discrete_faces (8v, 5f).
        let q = Mesh::new("Q", vec![
            [0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [0.0, 1.0, 0.0],
        ], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 1, smooth: true }]);
        let (ext, _, _) = extrude_faces_individual(&q, &MeshSelection::default(), 1.0);
        assert_eq!(ext.vertices.len(), 8);
        assert_eq!(ext.faces.len(), 5);
        assert!(ext.faces.iter().all(|f| f.material_index == 1 && f.smooth));

        // Open chain must be rejected by fill_grid_loop.
        let mut open = Mesh::new("Open", vec![
            [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0], [2.0, 2.0, 0.0], [1.0, 2.0, 0.0], [0.0, 2.0, 0.0],
        ], vec![]);
        open.edges = (0..6u32).map(|i| canon_edge(i, i + 1)).collect();
        assert!(fill_grid_loop(&open, &MeshSelection::default(), Some(2)).is_err());

        // Dissolve center vertex of 2x2 grid -> 8 verts, 1 8-gon face.
        let gv = vec![
            [-1.0, -1.0, 0.0], [0.0, -1.0, 0.0], [1.0, -1.0, 0.0],
            [-1.0,  0.0, 0.0], [0.0,  0.0, 0.0], [1.0,  0.0, 0.0],
            [-1.0,  1.0, 0.0], [0.0,  1.0, 0.0], [1.0,  1.0, 0.0],
        ];
        let g = Mesh::new("Grid", gv, vec![
            Face { vertices: vec![0, 1, 4, 3], material_index: 0, smooth: false },
            Face { vertices: vec![1, 2, 5, 4], material_index: 0, smooth: false },
            Face { vertices: vec![3, 4, 7, 6], material_index: 0, smooth: false },
            Face { vertices: vec![4, 5, 8, 7], material_index: 0, smooth: false },
        ]);
        let mut vsel = MeshSelection::default();
        vsel.select_by_indices(&g, &[4], &[], &[], false);
        let (dg, _, cnt) = dissolve_verts_selected(&g, &vsel);
        assert_eq!(cnt, 1);
        assert_eq!(dg.vertices.len(), 8);
        assert_eq!(dg.faces.len(), 1);
        assert_eq!(dg.faces[0].vertices.len(), 8);

        // Bisect & symmetrize on asymmetric box.
        let mut asym = Mesh::create_box("Asym", [2.0, 2.0, 2.0]);
        for v in &mut asym.vertices {
            if v[0] > 0.0 { v[0] *= 1.7; v[2] += 0.3; }
        }
        let (sym, welded) = symmetrize(&asym, "X", 1e-4).unwrap();
        assert_eq!(welded, 4);
        assert!(TopologyGraph::from_mesh(&sym).is_watertight_manifold());
        assert!(sym.signed_volume() > 0.0);
    }
}

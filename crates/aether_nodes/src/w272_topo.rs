#![forbid(unsafe_code)]
//! Wave 272 Lot A: Pure-Rust Blender 5.2.2 LTS Geometry Nodes mesh topology,
//! material, smoothing, and element-scaling kernels ported from:
//! - `node_geo_mesh_topology_edges_of_vertex.cc`
//! - `node_geo_input_mesh_edge_vertices.cc`
//! - `node_geo_mesh_topology_corners_of_edge.cc`
//! - `node_geo_mesh_topology_edges_of_corner.cc`
//! - `node_geo_mesh_topology_offset_corner_in_face.cc`
//! - `node_geo_input_edge_smooth.cc`
//! - `node_geo_set_shade_smooth.cc`
//! - `node_geo_material_selection.cc`
//! - `node_geo_set_material.cc`
//! - `node_geo_scale_elements.cc`

use crate::CatalogValue as V;
use aether_geometry::{AttributeValues as A, CustomAttribute, Mesh};
use std::collections::BTreeMap;

type P = BTreeMap<String, V>;
type R<T> = Result<T, String>;

fn ekey(a: u32, b: u32) -> [u32; 2] {
    [a.min(b), a.max(b)]
}

/// Ensure edge list exists (in deterministic discovery order) and return corner -> edge index map.
pub fn mesh_corner_edges(mesh: &Mesh) -> (Vec<[u32; 2]>, Vec<usize>, Vec<usize>) {
    let edges = if !mesh.edges.is_empty() {
        mesh.edges.clone()
    } else {
        let mut seen: BTreeMap<[u32; 2], usize> = BTreeMap::new();
        let mut built = Vec::new();
        for f in &mesh.faces {
            let n = f.vertices.len();
            for j in 0..n {
                let k = ekey(f.vertices[j], f.vertices[(j + 1) % n]);
                seen.entry(k).or_insert_with(|| {
                    let id = built.len();
                    built.push(k);
                    id
                });
            }
        }
        built
    };
    let lookup: BTreeMap<[u32; 2], usize> = edges
        .iter()
        .enumerate()
        .map(|(i, &[a, b])| (ekey(a, b), i))
        .collect();
    let mut face_offsets = Vec::with_capacity(mesh.faces.len() + 1);
    face_offsets.push(0);
    let mut corner_edges = Vec::new();
    for f in &mesh.faces {
        let n = f.vertices.len();
        for j in 0..n {
            let a = f.vertices[j];
            let b = f.vertices[(j + 1) % n];
            let ei = lookup.get(&ekey(a, b)).copied().unwrap_or(0);
            corner_edges.push(ei);
        }
        face_offsets.push(corner_edges.len());
    }
    (edges, face_offsets, corner_edges)
}

fn find_corner_face(face_offsets: &[usize], corner: usize) -> Option<(usize, usize, usize)> {
    if face_offsets.len() < 2 {
        return None;
    }
    let total = *face_offsets.last()?;
    if corner >= total {
        return None;
    }
    let fi = face_offsets.partition_point(|&off| off <= corner) - 1;
    Some((fi, face_offsets[fi], face_offsets[fi + 1]))
}

/// `GeometryNodeEdgesOfVertex` -> `(Edge Index, Total)`.
pub fn edges_of_vertex(
    mesh: &Mesh,
    vert_index: i32,
    sort_index: i32,
    edge_weights: Option<&[f32]>,
) -> (i32, i32) {
    let (edges, _, _) = mesh_corner_edges(mesh);
    if vert_index < 0 || (vert_index as usize) >= mesh.vertices.len() {
        return (0, 0);
    }
    let vi = vert_index as u32;
    let inc: Vec<usize> = edges
        .iter()
        .enumerate()
        .filter_map(|(ei, &[a, b])| (a == vi || b == vi).then_some(ei))
        .collect();
    if inc.is_empty() {
        return (0, 0);
    }
    let wrapped = sort_index.rem_euclid(inc.len() as i32) as usize;
    let chosen = if let Some(ws) = edge_weights.filter(|w| w.len() == edges.len()) {
        let mut order: Vec<usize> = (0..inc.len()).collect();
        order.sort_by(|&a, &b| ws[inc[a]].total_cmp(&ws[inc[b]]));
        inc[order[wrapped]]
    } else {
        inc[wrapped]
    };
    (chosen as i32, inc.len() as i32)
}

/// `GeometryNodeInputMeshEdgeVertices` -> `(v1, v2, pos1, pos2)`.
pub fn input_mesh_edge_vertices(mesh: &Mesh, edge_index: i32) -> (i32, i32, [f64; 3], [f64; 3]) {
    let (edges, _, _) = mesh_corner_edges(mesh);
    let Ok(ei) = usize::try_from(edge_index) else {
        return (0, 0, [0.0; 3], [0.0; 3]);
    };
    let Some(&[v1, v2]) = edges.get(ei) else {
        return (0, 0, [0.0; 3], [0.0; 3]);
    };
    let p1 = mesh.vertices.get(v1 as usize).copied().unwrap_or([0.0; 3]);
    let p2 = mesh.vertices.get(v2 as usize).copied().unwrap_or([0.0; 3]);
    (v1 as i32, v2 as i32, p1, p2)
}

/// `GeometryNodeCornersOfEdge` -> `(Corner Index, Total)`.
pub fn corners_of_edge(
    mesh: &Mesh,
    edge_index: i32,
    sort_index: i32,
    corner_weights: Option<&[f32]>,
) -> (i32, i32) {
    let (edges, _, corner_edges) = mesh_corner_edges(mesh);
    let Ok(ei) = usize::try_from(edge_index) else {
        return (0, 0);
    };
    if ei >= edges.len() {
        return (0, 0);
    }
    let inc: Vec<usize> = corner_edges
        .iter()
        .enumerate()
        .filter_map(|(ci, &ce)| (ce == ei).then_some(ci))
        .collect();
    if inc.is_empty() {
        return (0, 0);
    }
    let wrapped = sort_index.rem_euclid(inc.len() as i32) as usize;
    let chosen = if let Some(ws) = corner_weights.filter(|w| w.len() == corner_edges.len()) {
        let mut order: Vec<usize> = (0..inc.len()).collect();
        order.sort_by(|&a, &b| ws[inc[a]].total_cmp(&ws[inc[b]]));
        inc[order[wrapped]]
    } else {
        inc[wrapped]
    };
    (chosen as i32, inc.len() as i32)
}

/// `GeometryNodeEdgesOfCorner` -> `(Next Edge Index, Previous Edge Index)`.
/// Matches `node_geo_mesh_topology_edges_of_corner.cc`.
pub fn edges_of_corner(mesh: &Mesh, corner_index: i32) -> (i32, i32) {
    let (_, face_offsets, corner_edges) = mesh_corner_edges(mesh);
    let Ok(ci) = usize::try_from(corner_index) else {
        return (0, 0);
    };
    let Some((_, start, end)) = find_corner_face(&face_offsets, ci) else {
        return (0, 0);
    };
    let next_ei = corner_edges[ci];
    let prev_ci = if ci == start { end - 1 } else { ci - 1 };
    let prev_ei = corner_edges[prev_ci];
    (next_ei as i32, prev_ei as i32)
}

/// `GeometryNodeOffsetCornerInFace` -> offset corner index wrapped within the face.
pub fn offset_corner_in_face(mesh: &Mesh, corner_index: i32, offset: i32) -> i32 {
    let (_, face_offsets, _) = mesh_corner_edges(mesh);
    let Ok(ci) = usize::try_from(corner_index) else {
        return 0;
    };
    let Some((_, start, end)) = find_corner_face(&face_offsets, ci) else {
        return 0;
    };
    let len = (end - start) as i32;
    let local = (ci - start) as i32;
    (start as i32) + (local.wrapping_add(offset)).rem_euclid(len)
}

fn find_bool_attr<'a>(mesh: &'a Mesh, name: &str, domain: &str) -> Option<&'a [bool]> {
    mesh.custom_attributes
        .iter()
        .find(|a| a.name == name && a.domain == domain)
        .and_then(|a| match &a.values {
            A::Bool(v) => Some(v.as_slice()),
            _ => None,
        })
}

fn put_attr(mesh: &mut Mesh, name: &str, domain: &str, values: A) {
    mesh.custom_attributes.retain(|a| a.name != name);
    mesh.custom_attributes.push(CustomAttribute {
        name: name.into(),
        domain: domain.into(),
        values,
    });
}

/// `GeometryNodeInputEdgeSmooth`: returns `!sharp_edge` (true when attribute absent).
pub fn input_edge_smooth(mesh: &Mesh, edge_index: i32) -> bool {
    let Ok(ei) = usize::try_from(edge_index) else {
        return false;
    };
    let (edges, _, _) = mesh_corner_edges(mesh);
    if ei >= edges.len() {
        return false;
    }
    match find_bool_attr(mesh, "sharp_edge", "EDGE") {
        Some(v) if v.len() == edges.len() => !v[ei],
        _ => true,
    }
}

/// `GeometryNodeInputShadeSmooth`: returns `!sharp_face` (falls back to `face.smooth`).
pub fn input_shade_smooth(mesh: &Mesh, face_index: i32) -> bool {
    let Ok(fi) = usize::try_from(face_index) else {
        return false;
    };
    if fi >= mesh.faces.len() {
        return false;
    }
    match find_bool_attr(mesh, "sharp_face", "FACE") {
        Some(v) if v.len() == mesh.faces.len() => !v[fi],
        _ => mesh.faces[fi].smooth,
    }
}

/// `GeometryNodeSetShadeSmooth` on `FACE` or `EDGE` domain.
/// Matches `node_geo_set_shade_smooth.cc`: stores inverted `sharp_face`/`sharp_edge`,
/// and keeps `Face::smooth` synchronized on `FACE`.
pub fn set_shade_smooth(
    mesh: &Mesh,
    domain: &str,
    selection: Option<&[bool]>,
    smooth_vals: &[bool],
) -> R<Mesh> {
    let mut out = mesh.clone();
    match domain {
        "FACE" => {
            let n = out.faces.len();
            if n == 0 {
                return Ok(out);
            }
            if smooth_vals.len() != n {
                return Err("SetShadeSmooth FACE value length mismatch".into());
            }
            if let Some(sel) = selection {
                if sel.len() != n {
                    return Err("SetShadeSmooth FACE selection length mismatch".into());
                }
            }
            let mut sharp: Vec<bool> = match find_bool_attr(&out, "sharp_face", "FACE") {
                Some(v) if v.len() == n => v.to_vec(),
                _ => out.faces.iter().map(|f| !f.smooth).collect(),
            };
            for i in 0..n {
                if selection.is_none_or(|s| s[i]) {
                    sharp[i] = !smooth_vals[i];
                    out.faces[i].smooth = smooth_vals[i];
                }
            }
            if sharp.iter().all(|&s| !s) {
                out.custom_attributes.retain(|a| a.name != "sharp_face");
            } else {
                put_attr(&mut out, "sharp_face", "FACE", A::Bool(sharp));
            }
            out.recompute_normals();
            Ok(out)
        }
        "EDGE" => {
            let (edges, _, _) = mesh_corner_edges(&out);
            let n = edges.len();
            if n == 0 {
                return Ok(out);
            }
            if out.edges.is_empty() {
                out.edges = edges;
            }
            if smooth_vals.len() != n {
                return Err("SetShadeSmooth EDGE value length mismatch".into());
            }
            if let Some(sel) = selection {
                if sel.len() != n {
                    return Err("SetShadeSmooth EDGE selection length mismatch".into());
                }
            }
            let mut sharp: Vec<bool> = match find_bool_attr(&out, "sharp_edge", "EDGE") {
                Some(v) if v.len() == n => v.to_vec(),
                _ => vec![false; n],
            };
            for i in 0..n {
                if selection.is_none_or(|s| s[i]) {
                    sharp[i] = !smooth_vals[i];
                }
            }
            if sharp.iter().all(|&s| !s) {
                out.custom_attributes.retain(|a| a.name != "sharp_edge");
            } else {
                put_attr(&mut out, "sharp_edge", "EDGE", A::Bool(sharp));
            }
            Ok(out)
        }
        _ => Err("SetShadeSmooth domain must be FACE or EDGE".into()),
    }
}

/// `GeometryNodeInputMaterialIndex` on `FACE`.
pub fn input_material_index(mesh: &Mesh, face_index: i32) -> i32 {
    let Ok(fi) = usize::try_from(face_index) else {
        return 0;
    };
    if fi >= mesh.faces.len() {
        return 0;
    }
    if let Some(attr) = mesh
        .custom_attributes
        .iter()
        .find(|a| a.name == "material_index" && a.domain == "FACE")
    {
        if let A::Int(v) = &attr.values {
            if let Some(&val) = v.get(fi) {
                return val;
            }
        }
    }
    mesh.faces[fi].material_index as i32
}

/// `GeometryNodeMaterialSelection`: returns FACE-domain selection mask matching material name.
pub fn material_selection(mesh: &Mesh, material_name: &str) -> Vec<bool> {
    let slots: Vec<i32> = mesh
        .material_slots
        .iter()
        .enumerate()
        .filter_map(|(i, nm)| (nm == material_name).then_some(i as i32))
        .collect();
    if slots.is_empty() {
        return vec![false; mesh.faces.len()];
    }
    (0..mesh.faces.len())
        .map(|fi| slots.contains(&input_material_index(mesh, fi as i32)))
        .collect()
}

/// `GeometryNodeSetMaterial`: matches `node_geo_set_material.cc`.
pub fn set_material(mesh: &Mesh, selection: Option<&[bool]>, material_name: &str) -> R<Mesh> {
    let mut out = mesh.clone();
    let n = out.faces.len();
    if n == 0 {
        return Ok(out);
    }
    if let Some(sel) = selection {
        if sel.len() != n {
            return Err("SetMaterial selection length mismatch".into());
        }
    }
    let selected_count = match selection {
        None => n,
        Some(sel) => sel.iter().filter(|&&b| b).count(),
    };
    if selected_count != n && out.material_slots.is_empty() {
        out.material_slots.push(String::new());
    }
    let slot_idx = match out.material_slots.iter().position(|s| s == material_name) {
        Some(i) => i,
        None => {
            let i = out.material_slots.len();
            out.material_slots.push(material_name.to_string());
            i
        }
    };
    let mut indices: Vec<i32> = (0..n).map(|fi| input_material_index(&out, fi as i32)).collect();
    for i in 0..n {
        if selection.is_none_or(|s| s[i]) {
            indices[i] = slot_idx as i32;
            out.faces[i].material_index = slot_idx as u32;
        }
    }
    put_attr(&mut out, "material_index", "FACE", A::Int(indices));
    Ok(out)
}

/// `GeometryNodeReplaceMaterial`: replaces slot entries equal to `old_mat` with `new_mat`.
pub fn replace_material(mesh: &Mesh, old_mat: &str, new_mat: &str) -> Mesh {
    let mut out = mesh.clone();
    for slot in &mut out.material_slots {
        if slot == old_mat {
            *slot = new_mat.to_string();
        }
    }
    out
}

fn uf_find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        let next = parent[x];
        parent[x] = parent[next];
        x = next;
    }
    x
}

fn uf_union(parent: &mut [usize], a: usize, b: usize) {
    let ra = uf_find(parent, a);
    let rb = uf_find(parent, b);
    if ra != rb {
        if ra < rb {
            parent[rb] = ra;
        } else {
            parent[ra] = rb;
        }
    }
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn mul3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm3(a: [f32; 3]) -> [f32; 3] {
    let len = dot3(a, a).sqrt();
    if len > 0.0 {
        mul3(a, 1.0 / len)
    } else {
        [0.0; 3]
    }
}

fn scale_single_axis_point(pos: [f32; 3], center: [f32; 3], axis: [f32; 3], scale: f32) -> [f32; 3] {
    let fixed_axis = if dot3(axis, axis) == 0.0 {
        [1.0, 0.0, 0.0]
    } else {
        axis
    };
    let x_axis = norm3(fixed_axis);
    let mut y_axis = cross3(x_axis, [0.0, 0.0, 1.0]);
    if dot3(y_axis, y_axis) == 0.0 {
        y_axis = cross3(x_axis, [0.0, 1.0, 0.0]);
    }
    let y_axis = norm3(y_axis);
    let z_axis = cross3(x_axis, y_axis);

    let d = sub3(pos, center);
    // Project into orthonormal frame, scale along x_axis, rotate back, translate by center.
    let px = dot3(d, x_axis) * scale;
    let py = dot3(d, y_axis);
    let pz = dot3(d, z_axis);
    add3(
        center,
        add3(add3(mul3(x_axis, px), mul3(y_axis, py)), mul3(z_axis, pz)),
    )
}

/// `GeometryNodeScaleElements` matching `node_geo_scale_elements.cc` exactly.
/// Supports `domain` = `"FACE"` | `"EDGE"`, `mode` = `"UNIFORM"` | `"SINGLE_AXIS"`.
/// When `centers` is `None`, computes each element's position average (face centroid or edge midpoint).
pub fn scale_elements(
    mesh: &Mesh,
    domain: &str,
    mode: &str,
    selection: Option<&[bool]>,
    scales: &[f32],
    centers: Option<&[[f32; 3]]>,
    axes: Option<&[[f32; 3]]>,
) -> R<Mesh> {
    if !matches!(mode, "UNIFORM" | "SINGLE_AXIS") {
        return Err("ScaleElements mode must be UNIFORM or SINGLE_AXIS".into());
    }
    let (edges, _, _) = mesh_corner_edges(mesh);
    let elem_count = match domain {
        "FACE" => mesh.faces.len(),
        "EDGE" => edges.len(),
        _ => return Err("ScaleElements domain must be FACE or EDGE".into()),
    };
    if elem_count == 0 {
        return Ok(mesh.clone());
    }
    if scales.len() != elem_count {
        return Err("ScaleElements scale length mismatch".into());
    }
    if let Some(sel) = selection {
        if sel.len() != elem_count {
            return Err("ScaleElements selection length mismatch".into());
        }
    }
    if let Some(cs) = centers {
        if cs.len() != elem_count {
            return Err("ScaleElements center length mismatch".into());
        }
    }
    if let Some(ax) = axes {
        if ax.len() != elem_count {
            return Err("ScaleElements axis length mismatch".into());
        }
    }

    let selected_elems: Vec<usize> = (0..elem_count)
        .filter(|&i| selection.is_none_or(|s| s[i]))
        .collect();
    if selected_elems.is_empty() {
        return Ok(mesh.clone());
    }

    let nv = mesh.vertices.len();
    let mut vert_used = vec![false; nv];
    let elem_verts = |ei: usize| -> Vec<usize> {
        match domain {
            "FACE" => mesh.faces[ei].vertices.iter().map(|&v| v as usize).collect(),
            _ => vec![edges[ei][0] as usize, edges[ei][1] as usize],
        }
    };
    for &ei in &selected_elems {
        for v in elem_verts(ei) {
            vert_used[v] = true;
        }
    }
    let mut v_to_pos = vec![usize::MAX; nv];
    let mut active_verts = Vec::new();
    for (v, &used) in vert_used.iter().enumerate() {
        if used {
            v_to_pos[v] = active_verts.len();
            active_verts.push(v);
        }
    }
    let mut parent: Vec<usize> = (0..active_verts.len()).collect();
    for &ei in &selected_elems {
        let vs = elem_verts(ei);
        if let Some(&first) = vs.first() {
            let p0 = v_to_pos[first];
            for &v in vs.iter().skip(1) {
                uf_union(&mut parent, p0, v_to_pos[v]);
            }
        }
    }

    let mut root_to_island: BTreeMap<usize, usize> = BTreeMap::new();
    let mut island_verts: Vec<Vec<usize>> = Vec::new();
    let mut island_elems: Vec<Vec<usize>> = Vec::new();
    for (pos, &vi) in active_verts.iter().enumerate() {
        let r = uf_find(&mut parent, pos);
        let id = *root_to_island.entry(r).or_insert_with(|| {
            let k = island_verts.len();
            island_verts.push(Vec::new());
            island_elems.push(Vec::new());
            k
        });
        island_verts[id].push(vi);
    }
    for &ei in &selected_elems {
        let first = elem_verts(ei)[0];
        let r = uf_find(&mut parent, v_to_pos[first]);
        let id = root_to_island[&r];
        island_elems[id].push(ei);
    }

    let elem_center = |ei: usize| -> [f32; 3] {
        if let Some(cs) = centers {
            return cs[ei];
        }
        let vs = elem_verts(ei);
        let mut acc = [0.0f32; 3];
        for &v in &vs {
            let p = mesh.vertices[v];
            acc[0] += p[0] as f32;
            acc[1] += p[1] as f32;
            acc[2] += p[2] as f32;
        }
        let inv = 1.0 / (vs.len().max(1) as f32);
        mul3(acc, inv)
    };

    let mut out = mesh.clone();
    for id in 0..island_elems.len() {
        let elems = &island_elems[id];
        let cnt = elems.len() as f32;
        let mean_scale = elems.iter().map(|&ei| scales[ei]).sum::<f32>() / cnt;
        let mut mean_center = [0.0f32; 3];
        let mut mean_axis = [0.0f32; 3];
        for &ei in elems {
            mean_center = add3(mean_center, elem_center(ei));
            if mode == "SINGLE_AXIS" {
                let ax = axes.map(|a| a[ei]).unwrap_or([1.0, 0.0, 0.0]);
                mean_axis = add3(mean_axis, ax);
            }
        }
        mean_center = mul3(mean_center, 1.0 / cnt);
        mean_axis = mul3(mean_axis, 1.0 / cnt);
        for &vi in &island_verts[id] {
            let pos = [
                out.vertices[vi][0] as f32,
                out.vertices[vi][1] as f32,
                out.vertices[vi][2] as f32,
            ];
            let next = if mode == "UNIFORM" {
                add3(mean_center, mul3(sub3(pos, mean_center), mean_scale))
            } else {
                scale_single_axis_point(pos, mean_center, mean_axis, mean_scale)
            };
            out.vertices[vi] = [next[0] as f64, next[1] as f64, next[2] as f64];
        }
    }
    out.analytical_source = None;
    out.recompute_normals();
    Ok(out)
}

fn int_in(p: &P, k: &str, d: i32) -> i32 {
    match p.get(k) {
        Some(V::Int(v)) => *v as i32,
        Some(V::Float(v)) => *v as i32,
        _ => d,
    }
}

fn text_in<'a>(p: &'a P, k: &str, d: &'a str) -> &'a str {
    match p.get(k) {
        Some(V::Text(s)) => s.as_str(),
        _ => d,
    }
}

fn mesh_in<'a>(p: &'a P) -> Option<&'a Mesh> {
    match p.get("Geometry").or_else(|| p.get("Mesh")) {
        Some(V::Geometry(m)) => Some(m),
        _ => None,
    }
}

fn f32_list(p: &P, k: &str) -> Option<Vec<f32>> {
    match p.get(k) {
        Some(V::List { values, .. }) => values
            .iter()
            .map(|v| match v {
                V::Float(x) => Some(*x as f32),
                V::Int(x) => Some(*x as f32),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

fn bool_list(p: &P, k: &str) -> Option<Vec<bool>> {
    match p.get(k) {
        Some(V::List { values, .. }) => values
            .iter()
            .map(|v| match v {
                V::Bool(x) => Some(*x),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}


pub(crate) fn route(bl_idname: &str, p: &P) -> Option<V> {
    match bl_idname {
        "GeometryNodeEdgesOfVertex" => {
            let m = mesh_in(p)?;
            let vi = int_in(p, "Vertex Index", 0);
            let si = int_in(p, "Sort Index", 0);
            let ws = f32_list(p, "Weights");
            let (ei, total) = edges_of_vertex(m, vi, si, ws.as_deref());
            Some(if text_in(p, "Output", "Edge Index") == "Total" {
                V::Int(total as i64)
            } else {
                V::Int(ei as i64)
            })
        }
        "GeometryNodeInputMeshEdgeVertices" => {
            let m = mesh_in(p)?;
            let ei = int_in(p, "Edge Index", 0);
            let (v1, v2, p1, p2) = input_mesh_edge_vertices(m, ei);
            Some(match text_in(p, "Output", "Vertex Index 1") {
                "Vertex Index 2" => V::Int(v2 as i64),
                "Position 1" => V::Vec3(p1),
                "Position 2" => V::Vec3(p2),
                _ => V::Int(v1 as i64),
            })
        }
        "GeometryNodeCornersOfEdge" => {
            let m = mesh_in(p)?;
            let ei = int_in(p, "Edge Index", 0);
            let si = int_in(p, "Sort Index", 0);
            let ws = f32_list(p, "Weights");
            let (ci, total) = corners_of_edge(m, ei, si, ws.as_deref());
            Some(if text_in(p, "Output", "Corner Index") == "Total" {
                V::Int(total as i64)
            } else {
                V::Int(ci as i64)
            })
        }
        "GeometryNodeEdgesOfCorner" => {
            let m = mesh_in(p)?;
            let ci = int_in(p, "Corner Index", 0);
            let (next_e, prev_e) = edges_of_corner(m, ci);
            Some(if text_in(p, "Output", "Next Edge Index") == "Previous Edge Index" {
                V::Int(prev_e as i64)
            } else {
                V::Int(next_e as i64)
            })
        }
        "GeometryNodeOffsetCornerInFace" => {
            let m = mesh_in(p)?;
            let ci = int_in(p, "Corner Index", 0);
            let off = int_in(p, "Offset", 0);
            Some(V::Int(offset_corner_in_face(m, ci, off) as i64))
        }
        "GeometryNodeInputEdgeSmooth" => {
            let m = mesh_in(p)?;
            let ei = int_in(p, "Index", int_in(p, "Edge Index", 0));
            Some(V::Bool(input_edge_smooth(m, ei)))
        }
        "GeometryNodeInputShadeSmooth" => {
            let m = mesh_in(p)?;
            let fi = int_in(p, "Index", int_in(p, "Face Index", 0));
            Some(V::Bool(input_shade_smooth(m, fi)))
        }
        "GeometryNodeInputMaterialIndex" => {
            let m = mesh_in(p)?;
            let fi = int_in(p, "Index", int_in(p, "Face Index", 0));
            Some(V::Int(input_material_index(m, fi) as i64))
        }
        "GeometryNodeMaterialSelection" => {
            let m = mesh_in(p)?;
            if let Some(V::Text(mat_name)) = p.get("Material") {
                let sel = material_selection(m, mat_name);
                let fi = int_in(p, "Face Index", int_in(p, "Index", 0)).max(0) as usize;
                return Some(V::Bool(sel.get(fi).copied().unwrap_or(false)));
            }
            None
        }
        "GeometryNodeSetMaterial" => {
            let m = mesh_in(p)?;
            let mat = p.get("Material")?;
            let V::Text(mat_name) = mat else {
                return None;
            };
            let sel = bool_list(p, "Selection").or_else(|| match p.get("Selection") {
                Some(V::Bool(b)) => Some(vec![*b; m.faces.len()]),
                _ => None,
            });
            Some(set_material(m, sel.as_deref(), mat_name).map(V::Geometry).unwrap_or_else(V::InvalidInput))
        }
        "GeometryNodeReplaceMaterial" => {
            let m = mesh_in(p)?;
            let (Some(V::Text(old)), Some(V::Text(new_m))) = (p.get("Old"), p.get("New")) else {
                return None;
            };
            Some(V::Geometry(replace_material(m, old, new_m)))
        }
        "GeometryNodeSetShadeSmooth" => {
            let m = mesh_in(p)?;
            if !p.contains_key("Domain") && !matches!(p.get("Selection"), Some(V::List { .. })) && !matches!(p.get("Shade Smooth"), Some(V::List { .. })) {
                return None;
            }
            let dom = text_in(p, "Domain", "FACE");
            let count = if dom == "EDGE" {
                mesh_corner_edges(m).0.len()
            } else {
                m.faces.len()
            };
            let sel = bool_list(p, "Selection").or_else(|| match p.get("Selection") {
                Some(V::Bool(b)) => Some(vec![*b; count]),
                _ => None,
            });
            let vals = bool_list(p, "Shade Smooth").unwrap_or_else(|| match p.get("Shade Smooth") {
                Some(V::Bool(b)) => vec![*b; count],
                _ => vec![true; count],
            });
            Some(set_shade_smooth(m, dom, sel.as_deref(), &vals).map(V::Geometry).unwrap_or_else(V::InvalidInput))
        }
        "GeometryNodeScaleElements" => {
            let m = mesh_in(p)?;
            let dom = text_in(p, "Domain", "FACE");
            let mode = text_in(p, "Scale Mode", "UNIFORM");
            let count = if dom == "EDGE" {
                mesh_corner_edges(m).0.len()
            } else {
                m.faces.len()
            };
            let sel = bool_list(p, "Selection").or_else(|| match p.get("Selection") {
                Some(V::Bool(b)) => Some(vec![*b; count]),
                _ => None,
            });
            let scales = f32_list(p, "Scale").unwrap_or_else(|| match p.get("Scale") {
                Some(V::Float(s)) => vec![*s as f32; count],
                Some(V::Int(s)) => vec![*s as f32; count],
                _ => vec![1.0; count],
            });
            let centers = match p.get("Center") {
                Some(V::Vec3(c)) => Some(vec![[c[0] as f32, c[1] as f32, c[2] as f32]; count]),
                Some(V::List { values, .. }) => values
                    .iter()
                    .map(|v| match v {
                        V::Vec3(c) => Some([c[0] as f32, c[1] as f32, c[2] as f32]),
                        _ => None,
                    })
                    .collect(),
                _ => None,
            };
            let axes = match p.get("Axis") {
                Some(V::Vec3(a)) => Some(vec![[a[0] as f32, a[1] as f32, a[2] as f32]; count]),
                _ => None,
            };
            Some(
                scale_elements(
                    m,
                    dom,
                    mode,
                    sel.as_deref(),
                    &scales,
                    centers.as_deref(),
                    axes.as_deref(),
                )
                .map(V::Geometry)
                .unwrap_or_else(V::InvalidInput),
            )
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::Face;

    fn unit_quad_pair() -> Mesh {
        let mut m = Mesh::new(
            "QuadPair",
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [2.0, 1.0, 0.0],
            ],
            vec![
                Face { vertices: vec![0, 1, 4, 3], material_index: 0, smooth: true },
                Face { vertices: vec![1, 2, 5, 4], material_index: 1, smooth: false },
            ],
        );
        m.edges = mesh_corner_edges(&m).0;
        m.material_slots = vec!["A".into(), "B".into()];
        m
    }

    #[test]
    fn topology_queries_and_scale_elements() {
        let m = unit_quad_pair();
        let (e_idx, total) = edges_of_vertex(&m, 1, -1, None);
        assert_eq!(total, 3);
        assert!((e_idx as usize) < m.edges.len());

        let (v1, v2, p1, p2) = input_mesh_edge_vertices(&m, 0);
        assert_eq!(v1, 0);
        assert_eq!(v2, 1);
        assert_eq!(p1, [0.0, 0.0, 0.0]);
        assert_eq!(p2, [1.0, 0.0, 0.0]);

        let (next_e, prev_e) = edges_of_corner(&m, 0);
        assert_ne!(next_e, prev_e);
        assert_eq!(offset_corner_in_face(&m, 0, -1), 3);
        assert_eq!(offset_corner_in_face(&m, 4, 1), 5);

        let scaled = scale_elements(&m, "FACE", "UNIFORM", Some(&[true, false]), &[0.5, 1.0], None, None).unwrap();
        assert!((scaled.vertices[0][0] - 0.25).abs() < 1e-6);
        assert_eq!(scaled.vertices[2], [2.0, 0.0, 0.0]);
    }
}


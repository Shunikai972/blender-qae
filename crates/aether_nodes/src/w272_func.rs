#![forbid(unsafe_code)]
//! Wave 272 Lot C: Pure-Rust Blender 5.2.2 LTS `FunctionNode*` verification & geometry utility
//! kernels (`GeometryNodeIndexOfNearest` with Group ID & self-exclusion, `GeometryNodeAttributeDomainSize`
//! covering Mesh + Curve + Instance, `GeometryNodeGeometryToInstance` multi-input wrapper,
//! and typed helpers for `SampleIndex` / `FieldAtIndex`).

use crate::curve_eval::ranges;
use crate::CatalogValue as V;
use aether_geometry::Mesh;
use std::collections::BTreeMap;

type P = BTreeMap<String, V>;

/// `GeometryNodeIndexOfNearest` ported from `node_geo_index_of_nearest.cc`:
/// excludes self (`other == i`), partitions by `Group ID`, returns `(Index, Has Neighbor)`.
pub fn index_of_nearest(positions: &[[f32; 3]], group_ids: &[i32]) -> Result<(Vec<i32>, Vec<bool>), String> {
    let n = positions.len();
    if group_ids.len() != n {
        return Err("IndexOfNearest length mismatch".into());
    }
    let mut indices = vec![-1i32; n];
    let mut has_neighbor = vec![false; n];
    let mut groups: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
    for (i, &g) in group_ids.iter().enumerate() {
        groups.entry(g).or_default().push(i);
    }
    for members in groups.values() {
        if members.len() <= 1 {
            continue;
        }
        for &i in members {
            let p = positions[i];
            let mut best_j = 0usize;
            let mut best_d2 = f32::INFINITY;
            for &j in members {
                if j == i {
                    continue;
                }
                let q = positions[j];
                let dx = p[0] - q[0];
                let dy = p[1] - q[1];
                let dz = p[2] - q[2];
                let d2 = dx * dx + dy * dy + dz * dz;
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_j = j;
                }
            }
            indices[i] = best_j as i32;
            has_neighbor[i] = true;
        }
    }
    Ok((indices, has_neighbor))
}

/// `GeometryNodeAttributeDomainSize` supporting Mesh, Curve, and Instances components.
pub fn attribute_domain_size(v: &V, component: &str, output: &str) -> Option<i64> {
    match (v, component.to_ascii_uppercase().as_str()) {
        (V::Geometry(m), "CURVE") => match output {
            "Point Count" => Some(m.vertices.len() as i64),
            "Spline Count" => Some(ranges(m).len() as i64),
            _ => None,
        },
        (V::Geometry(m), "POINTCLOUD") => match output {
            "Point Count" => Some(m.vertices.len() as i64),
            _ => None,
        },
        (V::Geometry(m), _) => match output {
            "Point Count" => Some(m.vertices.len() as i64),
            "Edge Count" => Some(m.edges.len() as i64),
            "Face Count" => Some(m.faces.len() as i64),
            "Face Corner Count" => Some(m.faces.iter().map(|f| f.vertices.len()).sum::<usize>() as i64),
            _ => None,
        },
        (V::Instances { locations, .. }, _) => match output {
            "Instance Count" => Some(locations.len() as i64),
            _ => Some(0),
        },
        _ => None,
    }
}

/// `GeometryNodeGeometryToInstance` supporting single or multiple geometries.
pub fn geometry_to_instance(inputs: &P) -> V {
    let mut parts: Vec<&Mesh> = Vec::new();
    for (k, v) in inputs {
        if k == "Geometry" || k.starts_with("Geometry_") {
            if let V::Geometry(m) = v {
                parts.push(m);
            }
        }
    }
    let count = parts.len();
    let mesh = parts
        .first()
        .map(|m| (*m).clone())
        .unwrap_or_else(|| Mesh::new("Empty", vec![], vec![]));
    V::Instances {
        mesh,
        locations: vec![[0.0; 3]; count],
        rotations: vec![[0.0; 3]; count],
        scales: vec![[1.0; 3]; count],
    }
}

/// Exact homogeneous perspective divide matching Blender `math::project_point(float4x4, float3)` (`w.abs()`).
pub fn project_point_abs_w(m: [f64; 16], v: [f64; 3]) -> Result<[f64; 3], String> {
    let x = m[0] * v[0] + m[1] * v[1] + m[2] * v[2] + m[3];
    let y = m[4] * v[0] + m[5] * v[1] + m[6] * v[2] + m[7];
    let z = m[8] * v[0] + m[9] * v[1] + m[10] * v[2] + m[11];
    let w = (m[12] * v[0] + m[13] * v[1] + m[14] * v[2] + m[15]).abs();
    if w == 0.0 {
        return Err("project point at zero homogeneous W".into());
    }
    Ok([x / w, y / w, z / w])
}

pub(crate) fn route(bl_idname: &str, p: &P) -> Option<V> {
    match bl_idname {
        "GeometryNodeIndexOfNearest" => {
            let V::Geometry(m) = p.get("Geometry")? else {
                return None;
            };
            let pos: Vec<[f32; 3]> = m
                .vertices
                .iter()
                .map(|v| [v[0] as f32, v[1] as f32, v[2] as f32])
                .collect();
            let gids: Vec<i32> = match p.get("Group ID") {
                Some(V::List { values, .. }) => values
                    .iter()
                    .filter_map(|v| match v {
                        V::Int(i) => Some(*i as i32),
                        _ => None,
                    })
                    .collect(),
                Some(V::Int(i)) => vec![*i as i32; pos.len()],
                _ => vec![0; pos.len()],
            };
            let (idxs, has) = match index_of_nearest(&pos, &gids) {
                Ok(v) => v,
                Err(e) => return Some(V::InvalidInput(e)),
            };
            let query = match p.get("Index") {
                Some(V::Int(i)) => (*i).max(0) as usize,
                _ => 0,
            };
            let out_name = match p.get("Output") {
                Some(V::Text(s)) => s.as_str(),
                _ => "Index",
            };
            if out_name == "Has Neighbor" {
                Some(V::Bool(has.get(query).copied().unwrap_or(false)))
            } else {
                Some(V::Int(idxs.get(query).copied().unwrap_or(-1) as i64))
            }
        }
        "GeometryNodeAttributeDomainSize" if p.contains_key("Component") || matches!(p.get("Geometry"), Some(V::Instances { .. })) => {
            let geom = p.get("Geometry")?;
            let comp = match p.get("Component") {
                Some(V::Text(s)) => s.as_str(),
                _ => "MESH",
            };
            let out_name = match p.get("Output") {
                Some(V::Text(s)) => s.as_str(),
                _ => "Point Count",
            };
            Some(V::Int(attribute_domain_size(geom, comp, out_name)?))
        }
        "GeometryNodeGeometryToInstance" if p.keys().any(|k| k.starts_with("Geometry_")) => {
            Some(geometry_to_instance(p))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_of_nearest_and_project_point_signed() {
        let pos = [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [10.0, 0.0, 0.0]];
        let gid = [0, 0, 1];
        let (idx, has) = index_of_nearest(&pos, &gid).unwrap();
        assert_eq!(idx, vec![1, 0, -1]);
        assert_eq!(has, vec![true, true, false]);

        let mp = [
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, -1.0, 0.0,
        ];
        // Blender 5.2.2 LTS `math::project_point` divides by `abs(w)` -> (0.5, 1.0, 1.0)
        let res = project_point_abs_w(mp, [1.0, 2.0, 2.0]).unwrap();
        assert!((res[0] - 0.5).abs() < 1e-12 && (res[1] - 1.0).abs() < 1e-12 && (res[2] - 1.0).abs() < 1e-12);
    }
}


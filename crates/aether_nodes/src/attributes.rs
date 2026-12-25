//! Carry geometry attributes through splits, reordering and removal.
use aether_core::AetherError;
use aether_geometry::{AttributeValues as A, CustomAttribute, Mesh, UvLayer};
use std::collections::BTreeMap;

fn invalid() -> AetherError {
    AetherError::InvalidInput("Inconsistent mesh attribute domain or indices".into())
}

fn gather<T: Copy>(values: &[T], ids: &[usize]) -> Result<Vec<T>, AetherError> {
    ids.iter()
        .map(|&i| values.get(i).copied().ok_or_else(invalid))
        .collect()
}

/// Source vertex and polygon indices, then the original local corner of each output loop.
pub(crate) fn transfer(
    src: &Mesh,
    out: &mut Mesh,
    points: &[usize],
    faces: &[usize],
    loops: &[usize],
) -> Result<(), AetherError> {
    let mut offsets = vec![0];
    for f in &src.faces {
        offsets.push(offsets.last().unwrap() + f.vertices.len());
    }
    let mut corners = Vec::with_capacity(loops.len());
    let mut local = loops.iter();
    for (f, &id) in out.faces.iter().zip(faces) {
        let original = src.faces.get(id).ok_or_else(invalid)?;
        for _ in &f.vertices {
            let &j = local.next().ok_or_else(invalid)?;
            if j >= original.vertices.len() {
                return Err(invalid());
            }
            corners.push(offsets[id] + j);
        }
    }
    if corners.len() != loops.len()
        || faces.len() != out.faces.len()
        || points.len() != out.vertices.len()
    {
        return Err(invalid());
    }
    out.source_precision = src.source_precision;
    out.material_slots = src.material_slots.clone();
    for layer in &src.uv_layers {
        let mut start = 0;
        let mut rows = Vec::with_capacity(faces.len());
        for (f, &id) in out.faces.iter().zip(faces) {
            let end = start + f.vertices.len();
            rows.push(gather(
                layer.face_corner_uvs.get(id).ok_or_else(invalid)?,
                &loops[start..end],
            )?);
            start = end;
        }
        out.uv_layers.push(UvLayer {
            name: layer.name.clone(),
            face_corner_uvs: rows,
        });
    }
    for (name, colors) in &src.vertex_colors {
        out.vertex_colors
            .insert(name.clone(), gather(colors, points)?);
    }
    for k in &src.shape_keys {
        out.shape_keys.push(aether_geometry::ShapeKey {
            name: k.name.clone(),
            value: k.value,
            offsets: gather(&k.offsets, points)?,
        });
    }
    for g in &src.vertex_groups {
        let weights: BTreeMap<_, _> = g.weights.iter().copied().collect();
        let data = points
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| weights.get(&(p as u32)).map(|&w| (i as u32, w)))
            .collect();
        out.vertex_groups.push(aether_geometry::VertexGroup {
            name: g.name.clone(),
            weights: data,
        });
    }
    for r in &src.regions {
        let set: std::collections::BTreeSet<_> = r.face_indices.iter().copied().collect();
        let mut region = r.clone();
        region.face_indices = faces
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| set.contains(&(p as u32)).then_some(i as u32))
            .collect();
        out.regions.push(region);
    }
    let mut edges = None;
    for attr in &src.custom_attributes {
        let ids = match attr.domain.as_str() {
            "POINT" => points,
            "FACE" => faces,
            "CORNER" => &corners,
            "EDGE" => edges
                .get_or_insert_with(|| {
                    let key = |a: usize, b: usize| (a.min(b), a.max(b));
                    let map: BTreeMap<_, _> = src
                        .edges
                        .iter()
                        .enumerate()
                        .map(|(i, &[a, b])| (key(a as usize, b as usize), i))
                        .collect();
                    out.edges
                        .iter()
                        .map(|&[a, b]| {
                            map.get(&key(points[a as usize], points[b as usize]))
                                .copied()
                                .unwrap_or(usize::MAX)
                        })
                        .collect::<Vec<_>>()
                })
                .as_slice(),
            _ => return Err(invalid()),
        };
        // A newly created diagonal has no source edge.
        macro_rules! copy_attr {
            ($values:expr,$kind:ident) => {
                A::$kind(
                    ids.iter()
                        .map(|&i| {
                            if i == usize::MAX {
                                Ok(Default::default())
                            } else {
                                $values.get(i).copied().ok_or_else(invalid)
                            }
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                )
            };
        }
        let values = match &attr.values {
            A::Float(v) => copy_attr!(v, Float),
            A::Int(v) => copy_attr!(v, Int),
            A::Bool(v) => copy_attr!(v, Bool),
            A::Vec3(v) => copy_attr!(v, Vec3),
        };
        out.custom_attributes.push(CustomAttribute {
            name: attr.name.clone(),
            domain: attr.domain.clone(),
            values,
        });
    }
    Ok(())
}

pub(crate) fn flip(m: &mut Mesh) -> Result<(), AetherError> {
    for layer in &mut m.uv_layers {
        for row in &mut layer.face_corner_uvs {
            row.reverse();
        }
    }
    for attr in &mut m.custom_attributes {
        if attr.domain != "CORNER" {
            continue;
        }
        let mut start = 0;
        for f in &m.faces {
            let end = start + f.vertices.len();
            macro_rules! rev {
                ($v:expr) => {
                    $v.get_mut(start..end).ok_or_else(invalid)?.reverse()
                };
            }
            match &mut attr.values {
                A::Float(v) => rev!(v),
                A::Bool(v) => rev!(v),
                A::Int(v) => rev!(v),
                A::Vec3(v) => rev!(v),
            }
            start = end;
        }
    }
    for f in &mut m.faces {
        f.vertices.reverse();
    }
    m.recompute_normals();
    Ok(())
}

pub(crate) fn triangulate(m: &Mesh) -> Result<Mesh, AetherError> {
    let mut polygons = vec![];
    let mut ids = vec![];
    let mut loops = vec![];
    for (i, f) in m.faces.iter().enumerate() {
        if f.vertices.len() < 3 || f.vertices.iter().any(|&v| v as usize >= m.vertices.len()) {
            return Err(invalid());
        }
        for j in 1..f.vertices.len() - 1 {
            let corners = [0, j, j + 1];
            polygons.push(aether_geometry::Face {
                vertices: corners.map(|k| f.vertices[k]).to_vec(),
                material_index: f.material_index,
                smooth: f.smooth,
            });
            ids.push(i);
            loops.extend(corners);
        }
    }
    let mut out = Mesh::new(&m.name, m.vertices.clone(), polygons);
    transfer(
        m,
        &mut out,
        &(0..m.vertices.len()).collect::<Vec<_>>(),
        &ids,
        &loops,
    )?;
    Ok(out)
}

/// Point-domain filtering keeps surviving loose edges even if their face is removed.
pub(crate) fn separate_points(src: &Mesh, mask: &[bool], inverted: bool) -> Option<Mesh> {
    if mask.len() != src.vertices.len() {
        return None;
    }
    let mut map = vec![None; mask.len()];
    let mut ids = vec![];
    for (i, &keep) in mask.iter().enumerate() {
        if keep != inverted {
            map[i] = Some(u32::try_from(ids.len()).ok()?);
            ids.push(i)
        }
    }
    let mut faces = vec![];
    let mut polygons = vec![];
    let mut loops = vec![];
    for (i, f) in src.faces.iter().enumerate() {
        if let Some(vertices) = f
            .vertices
            .iter()
            .map(|&j| map.get(j as usize).copied().flatten())
            .collect::<Option<Vec<_>>>()
        {
            polygons.push(aether_geometry::Face {
                vertices,
                ..f.clone()
            });
            faces.push(i);
            loops.extend(0..f.vertices.len());
        }
    }
    let mut out = Mesh::new(
        &src.name,
        ids.iter().map(|&j| src.vertices[j]).collect(),
        polygons,
    );
    out.edges = src
        .edges
        .iter()
        .filter_map(|&[a, b]| Some([(*map.get(a as usize)?)?, (*map.get(b as usize)?)?]))
        .collect();
    transfer(src, &mut out, &ids, &faces, &loops).ok()?;
    Some(out)
}

/// Concatenate matching point fields and fill absent values with their type default.
pub(crate) fn join_points(parts: &[&Mesh], out: &mut Mesh) -> Option<()> {
    let mut types = BTreeMap::new();
    for part in parts {
        for a in &part.custom_attributes {
            if a.domain == "POINT" {
                types.insert(&a.name, &a.values);
            }
        }
    }
    for (name, kind) in types {
        macro_rules! concat_field {
            ($ty:ident) => {{
                let mut result = Vec::with_capacity(out.vertices.len());
                for m in parts {
                    match m
                        .custom_attributes
                        .iter()
                        .find(|a| a.name == *name && a.domain == "POINT")
                        .map(|a| &a.values)
                    {
                        Some(A::$ty(v)) if v.len() == m.vertices.len() => {
                            result.extend_from_slice(v)
                        }
                        None => result.resize(result.len() + m.vertices.len(), Default::default()),
                        _ => return None,
                    }
                }
                A::$ty(result)
            }};
        }
        let values = match kind {
            A::Float(_) => concat_field!(Float),
            A::Int(_) => concat_field!(Int),
            A::Vec3(_) => concat_field!(Vec3),
            A::Bool(_) => concat_field!(Bool),
        };
        out.custom_attributes.push(CustomAttribute {
            name: name.clone(),
            domain: "POINT".into(),
            values,
        });
    }
    Some(())
}

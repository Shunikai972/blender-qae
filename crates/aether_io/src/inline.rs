//! In-memory numeric CSV and ASCII STL. No filesystem access.
use aether_core::AetherError;
use aether_geometry::{AttributeValues, CustomAttribute, Face, Mesh};

fn bad() -> AetherError {
    AetherError::ParseError("Invalid inline geometry".into())
}

/// Header x,y,z (any order), with optional scalar columns.
pub fn import_csv_points(text: &str) -> Result<Mesh, AetherError> {
    let mut rows = text.lines().filter(|s| !s.trim().is_empty());
    let names: Vec<_> = rows.next().ok_or_else(bad)?.split(',').map(str::trim).collect();
    if names.len() > 256
        || names
            .iter()
            .enumerate()
            .any(|(i, k)| k.is_empty() || names[..i].contains(k))
    {
        return Err(bad());
    }
    let col = |key: &str| {
        names
            .iter()
            .position(|k| k.eq_ignore_ascii_case(key))
            .ok_or_else(bad)
    };
    let xyz = [col("x")?, col("y")?, col("z")?];
    let mut attrs = vec![Vec::new(); names.len()];
    let mut points = Vec::new();
    for row in rows {
        let data: Vec<_> = row
            .split(',')
            .map(|x| x.trim().parse::<f64>().map_err(|_| bad()))
            .collect::<Result<_, _>>()?;
        if data.len() != names.len() || data.iter().any(|&v| !(v as f32).is_finite()) {
            return Err(bad());
        }
        points.push(xyz.map(|i| data[i]));
        for (i, x) in data.into_iter().enumerate() {
            if !xyz.contains(&i) {
                attrs[i].push(x as f32);
            }
        }
    }
    if points.is_empty() {
        return Err(bad());
    }
    let mut m = Mesh::new("CSV", points, Vec::new());
    for (name, values) in names.into_iter().zip(attrs) {
        if !values.is_empty() {
            m.custom_attributes.push(CustomAttribute {
                name: name.into(),
                domain: "POINT".into(),
                values: AttributeValues::Float(values),
            });
        }
    }
    Ok(m)
}

pub fn import_stl_ascii(text: &str) -> Result<Mesh, AetherError> {
    let mut lines = text.lines().map(str::trim).filter(|s| !s.is_empty());
    if !lines.next().is_some_and(|s| s.starts_with("solid")) {
        return Err(bad());
    }
    let mut points = Vec::new();
    let mut faces = Vec::new();
    while let Some(line) = lines.next() {
        if line.starts_with("endsolid") && !faces.is_empty() && lines.next().is_none() {
            return Ok(Mesh::new("STL", points, faces));
        }
        if !line.starts_with("facet normal") || lines.next() != Some("outer loop") {
            return Err(bad());
        }
        let first = points.len() as u32;
        for _ in 0..3 {
            let mut parts = lines.next().ok_or_else(bad)?.split_whitespace();
            if parts.next() != Some("vertex") {
                return Err(bad());
            }
            let mut p = [0.; 3];
            for v in &mut p {
                *v = parts.next().ok_or_else(bad)?.parse::<f64>().map_err(|_| bad())?;
            }
            if parts.next().is_some() || p.iter().any(|x| !x.is_finite()) {
                return Err(bad());
            }
            points.push(p);
        }
        if lines.next() != Some("endloop") || lines.next() != Some("endfacet") {
            return Err(bad());
        }
        faces.push(Face {
            vertices: vec![first, first + 1, first + 2],
            material_index: 0,
            smooth: false,
        });
    }
    Err(bad())
}

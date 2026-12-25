use super::{cmp_f64, AetherError, Mesh, Vec3};
use aether_geometry::ir::{CompareOp, Literal, Predicate, SelectDomain};
use serde_json::{json, Value};

fn region([x, y, z]: [f64; 3]) -> Option<&'static str> {
    if [x, y, z] == [0.; 3] {
        return None;
    }
    Some(if z.abs() >= x.abs().max(y.abs()) {
        if z > 0. {
            "top"
        } else {
            "bottom"
        }
    } else if x.abs() >= y.abs() {
        if x > 0. {
            "right"
        } else {
            "left"
        }
    } else if y > 0. {
        "back"
    } else {
        "front"
    })
}

pub(super) fn select(
    mesh: &Mesh,
    object: &str,
    domain: &SelectDomain,
    predicates: &[Predicate],
) -> Result<Value, AetherError> {
    use SelectDomain::*;
    let (label, n) = match domain {
        Faces => ("faces", mesh.faces.len()),
        Edges => ("edges", mesh.edges.len()),
        Vertices => ("vertices", mesh.vertices.len()),
    };
    let curv = predicates
        .iter()
        .any(|p| p.field == "curvature")
        .then(|| mesh.vertex_curvatures());
    let vertex = |i: u32| Vec3::from_array(mesh.vertices[i as usize]);
    let invalid = || AetherError::InvalidInput("Invalid selection predicate".into());
    let mut count = 0usize;
    let mut sample = Vec::new();
    'element: for i in 0..n {
        let mut center = None;
        for p in predicates {
            let field = p.field.as_str();
            let value = match (&p.value, domain, field) {
                (Literal::Text(t), Faces, "region") => {
                    let Some(side) = region(mesh.face_normals[i]) else {
                        continue 'element;
                    };
                    if !match p.op {
                        CompareOp::Eq => side == t,
                        CompareOp::Neq => side != t,
                        _ => return Err(invalid()),
                    } {
                        continue 'element;
                    }
                    continue;
                }
                (Literal::Number(v), _, _) => *v,
                _ => return Err(invalid()),
            };
            let actual = match (domain, field) {
                (_, "index") => i as f64,
                (_, "x" | "y" | "z") => {
                    let c = center.get_or_insert_with(|| match domain {
                        Faces => mesh.face_centroid(i),
                        Vertices => Vec3::from_array(mesh.vertices[i]),
                        Edges => {
                            let [a, b] = mesh.edges[i];
                            (vertex(a) + vertex(b)) * 0.5
                        }
                    });
                    match field {
                        "x" => c.x,
                        "y" => c.y,
                        _ => c.z,
                    }
                }
                (Edges, "length") => {
                    let [a, b] = mesh.edges[i];
                    vertex(a).distance(vertex(b))
                }
                (Faces, "area") => mesh.polygon_area(i),
                (Faces, "sides") => mesh.faces[i].vertices.len() as f64,
                (Faces, "material_index") => mesh.faces[i].material_index as f64,
                (Faces, "normal_x" | "normal_y" | "normal_z") => {
                    mesh.face_normals[i][match field {
                        "normal_x" => 0,
                        "normal_y" => 1,
                        _ => 2,
                    }]
                }
                (Vertices, "curvature") => curv.as_ref().ok_or_else(invalid)?[i],
                (Faces, "curvature") => {
                    let values = curv.as_ref().ok_or_else(invalid)?;
                    let ids = &mesh.faces[i].vertices;
                    if ids.is_empty() {
                        continue 'element;
                    }
                    ids.iter().map(|&v| values[v as usize]).sum::<f64>() / ids.len() as f64
                }
                _ => return Err(invalid()),
            };
            if !cmp_f64(actual, &p.op, value) {
                continue 'element;
            }
        }
        count += 1;
        if sample.len() < 64 {
            sample.push(i)
        }
    }
    Ok(json!({"domain":label,"object":object,"matched_count":count,"sample_indices":sample}))
}

//! Foreach reduction for mesh POINT/EDGE/FACE, including the unchanged Main component and generated meshes.
use super::{Context, Data, Domain, Expr, Value};
use crate::zones::state::cost;
use crate::{AetherError, SocketValue};
use aether_geometry::{AttributeValues as A, CustomAttribute, Mesh};
use std::collections::{BTreeMap, BTreeSet};
type R<T> = Result<T, AetherError>;
fn bad(msg: &str) -> AetherError {
    AetherError::InvalidInput(format!("Foreach: {msg}"))
}
#[derive(Debug)]
pub struct Iteration<'a> {
    pub index: usize,
    pub element: Mesh,
    pub inputs: &'a [Value],
}
pub struct Outputs {
    pub main: Vec<Value>,
    pub generated: Mesh,
}
pub struct Reduced {
    pub main: Mesh,
    pub fields: Vec<Data>,
    pub generated: Mesh,
}
fn extract(m: &Mesh, d: Domain, i: usize) -> R<Mesh> {
    let points = match d {
        Domain::Point => vec![i],
        Domain::Edge => m.edges[i].iter().map(|&j| j as usize).collect(),
        Domain::Face => {
            return crate::zones::face(m, i).ok_or_else(|| bad("invalid face or attributes"))
        }
        _ => return Err(bad("corner extraction unsupported")),
    };
    let mut part = Mesh::new(
        "element",
        points.iter().map(|&j| m.vertices[j]).collect(),
        vec![],
    );
    if d == Domain::Edge {
        part.edges.push([0, 1])
    }
    crate::attributes::transfer(m, &mut part, &points, &[], &[])?;
    // Empty domains should not shadow the per-element inherited attribute on generated geometry.
    part.custom_attributes.retain(|a| match &a.values {
        A::Bool(v) => !v.is_empty(),
        A::Float(v) => !v.is_empty(),
        A::Vec3(v) => !v.is_empty(),
        A::Int(v) => !v.is_empty(),
    });
    Ok(part)
}
fn joined(parts: Vec<Mesh>) -> R<Mesh> {
    let mut result = Mesh::new("Foreach Generated", vec![], vec![]);
    let mut layout = BTreeMap::new();
    for m in &parts {
        if !m.uv_layers.is_empty()
            || !m.shape_keys.is_empty()
            || !m.vertex_colors.is_empty()
            || !m.vertex_groups.is_empty()
            || !m.regions.is_empty()
        {
            return Err(bad("joining generated UVs, colors, shape keys, vertex groups or regions is unsupported"));
        }
        if result.material_slots.is_empty() {
            result.material_slots = m.material_slots.clone()
        } else if m.material_slots != result.material_slots {
            return Err(bad("incompatible material slots"));
        }
        for a in &m.custom_attributes {
            let d = Domain::parse(&a.domain).ok_or_else(|| bad("domain"))?;
            let proto = match &a.values {
                A::Bool(_) => Value::Bool(false),
                A::Int(_) => Value::Int(0),
                A::Float(_) => Value::Float(0.),
                A::Vec3(_) => Value::Vector([0.; 3]),
            };
            if layout
                .insert(a.name.clone(), (d, proto))
                .is_some_and(|o| o != (d, proto))
            {
                return Err(bad("incompatible generated attribute types or domains"));
            }
        }
    }
    for (name, (d, ty)) in layout {
        let mut values = vec![];
        for m in &parts {
            let ctx = Context::new(m).ok_or_else(|| bad("invalid generated mesh"))?;
            if let Some(a) = m.custom_attributes.iter().find(|a| a.name == name) {
                let before = values.len();
                match &a.values {
                    A::Bool(v) => values.extend(v.iter().copied().map(Value::Bool)),
                    A::Int(v) => values.extend(v.iter().copied().map(Value::Int)),
                    A::Float(v) => values.extend(v.iter().copied().map(Value::Float)),
                    A::Vec3(v) => values.extend(v.iter().copied().map(Value::Vector)),
                }
                if values.len() - before != ctx.len(d) {
                    return Err(bad("generated attribute length mismatch"));
                }
            } else {
                values.resize(values.len() + ctx.len(d), ty)
            }
        }
        let a = Data::new(ty, values)
            .and_then(|d| d.to_attribute())
            .ok_or_else(|| bad("attribute value"))?;
        result.custom_attributes.push(CustomAttribute {
            name,
            domain: d.name().into(),
            values: a,
        });
    }
    for m in parts {
        let base = u32::try_from(result.vertices.len()).map_err(|_| bad("vertex overflow"))?;
        result.vertices.extend(m.vertices);
        result
            .edges
            .extend(m.edges.into_iter().map(|e| e.map(|v| v + base)));
        result.faces.extend(m.faces.into_iter().map(|mut f| {
            for p in &mut f.vertices {
                *p += base
            }
            f
        }));
    }
    result.recompute_normals();
    Ok(result)
}
/// Inputs are evaluated on the parent iteration domain once. The body operates on isolated geometry; no implicit translation.
pub fn run<F>(
    mesh: &Mesh,
    domain: Domain,
    selection: &Expr,
    inputs: &[Expr],
    main_types: &[Value],
    mut body: F,
) -> R<Reduced>
where
    F: FnMut(Iteration<'_>) -> R<Outputs>,
{
    if domain == Domain::Corner
        || inputs.len() > 32
        || main_types.len() > 32
        || mesh.custom_attributes.len() > 128
    {
        return Err(bad("domain or item count"));
    }
    let ctx = Context::new(mesh).ok_or_else(|| bad("invalid source geometry"))?;
    let n = ctx.len(domain);
    if n.saturating_mul(1 + inputs.len() + main_types.len() + mesh.custom_attributes.len())
        > 1_000_000
    {
        return Err(bad("field budget"));
    }
    let sel = ctx
        .evaluate(selection, domain)
        .filter(|v| matches!(v.prototype, Value::Bool(_)))
        .ok_or_else(|| bad("selection"))?;
    let fields = inputs
        .iter()
        .map(|v| ctx.evaluate(v, domain).ok_or_else(|| bad("input field")))
        .collect::<R<Vec<_>>>()?;
    let mut outputs: Vec<_> = main_types
        .iter()
        .map(|v| Data::constant(v.zero(), n))
        .collect();
    let mut parts = vec![];
    let mut total = 0usize;
    let mut source = BTreeMap::new();
    // Transfer builds corner offsets, vertex group maps, etc. Bound the total repeated extraction work.
    let selected = sel
        .values
        .iter()
        .filter(|v| **v == Value::Bool(true))
        .count();
    let mesh_units = crate::zones::state::mesh_cost(mesh)?;
    if mesh_units.saturating_mul(selected) > 16_000_000 {
        return Err(bad("extraction work budget"));
    }
    for (i, s) in sel.values.into_iter().enumerate() {
        if s != Value::Bool(true) {
            continue;
        }
        let local: Vec<_> = fields.iter().map(|v| v.values[i]).collect();
        let Outputs {
            main,
            mut generated,
        } = body(Iteration {
            index: i,
            element: extract(mesh, domain, i)?,
            inputs: &local,
        })?;
        if main.len() != outputs.len() {
            return Err(bad("main item count"));
        }
        for (out, v) in outputs.iter_mut().zip(main) {
            if !v.finite() || v.zero() != out.prototype {
                return Err(bad("main item type"));
            }
            out.values[i] = v
        }
        let nc = Context::new(&generated)
            .ok_or_else(|| bad("generated geometry"))?
            .len(Domain::Point);
        let present: BTreeSet<_> = generated
            .custom_attributes
            .iter()
            .filter(|a| match &a.values {
                A::Bool(v) => !v.is_empty(),
                A::Int(v) => !v.is_empty(),
                A::Float(v) => !v.is_empty(),
                A::Vec3(v) => !v.is_empty(),
            })
            .map(|a| a.name.clone())
            .collect();
        for a in &mesh.custom_attributes {
            if present.contains(&a.name) || super::is_anonymous_name(&a.name) {
                continue;
            }
            let cached = match source.entry(a.name.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => e.insert(
                    ctx.evaluate(&Expr::Named(a.name.clone()), domain)
                        .ok_or_else(|| bad("inherited attribute"))?,
                ),
            };
            generated.custom_attributes.retain(|x| x.name != a.name);
            let d = Data::constant(cached.values[i], nc);
            generated.custom_attributes.push(CustomAttribute {
                name: a.name.clone(),
                domain: "POINT".into(),
                values: d.to_attribute().ok_or_else(|| bad("inherited value"))?,
            });
        }
        let owned = SocketValue::Geometry(generated);
        total = total.saturating_add(cost(std::slice::from_ref(&owned))?);
        if total > 2_000_000 {
            return Err(bad("generated mesh budget"));
        }
        let SocketValue::Geometry(g) = owned else {
            unreachable!()
        };
        parts.push(g);
    }
    Ok(Reduced {
        main: mesh.clone(),
        fields: outputs,
        generated: joined(parts)?,
    })
}

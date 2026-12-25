use super::*;
fn field(v: &V) -> Option<Expr> {
    Some(match v {
        V::Text(s) => match s.as_str() {
            "Index" => Expr::Index,
            "Position" => Expr::Position,
            "Normal" => Expr::Normal,
            "ID" => Expr::Id,
            _ => Expr::Named(s.clone()),
        },
        V::Float(f) => Expr::Constant(Float(*f as f32)),
        V::Int(i) => Expr::Constant(Int(i32::try_from(*i).ok()?)),
        V::Bool(b) => Expr::Constant(Bool(*b)),
        V::Vec3(v) => Expr::Constant(Vector(v.map(|x| x as f32))),
        _ => return None,
    })
}
/// Geometry provides the source component; Context Domain/Context Index identify the observed socket element.
/// A malformed explicitly supplied context never falls through to a synthetic mesh.
pub fn catalog(id: &str, p: &BTreeMap<String, V>) -> Option<V> {
    if let Some(result) = super::circuit::catalog(id, p) {
        return Some(result);
    }
    let input_node = matches!(
        id,
        "GeometryNodeInputPosition"
            | "GeometryNodeInputNormal"
            | "GeometryNodeInputID"
            | "GeometryNodeInputIndex"
            | "GeometryNodeInputNamedAttribute"
    );
    if input_node && !p.contains_key("Context Domain") && !p.contains_key("Context Index") {
        return None;
    }
    if !input_node
        && !matches!(
            id,
            "GeometryNodeAttributeStatistic"
                | "GeometryNodeFieldAtIndex"
                | "GeometryNodeFieldOnDomain"
                | "GeometryNodeAccumulateField"
                | "GeometryNodeSampleIndex"
                | "GeometryNodeSampleNearest"
                | "GeometryNodeSampleNearestSurface"
        )
    {
        return None;
    }
    let Some(source) = p.get("Geometry").or_else(|| p.get("Mesh")) else {
        return None;
    };
    let attempt = || {
        let text = |k: &str, default: &str| -> Option<String> {
            match p.get(k) {
                None => Some(default.to_owned()),
                Some(V::Text(s)) => Some(s.clone()),
                _ => None,
            }
        };
        let domain = Domain::parse(&text("Domain", "POINT")?)?;
        let table;
        let cx = match source {
            V::Geometry(m)
                if matches!(p.get("Component"),Some(V::Text(s)) if s=="CURVE")
                    || domain == Curve =>
            {
                Context::curves(m)?
            }
            V::Geometry(m) => Context::new(m)?,
            V::Instances {
                locations,
                rotations,
                scales,
                ..
            } => {
                if locations.len() > MAX
                    || rotations.len() != locations.len()
                    || scales.len() != locations.len()
                {
                    return None;
                }
                table = Mesh::new("instance origins", locations.clone(), vec![]);
                Context::instances(&table)?
            }
            _ => return None,
        };
        let expr = |k: &str, d: Expr| -> Option<Expr> {
            match p.get(k) {
                None => Some(d),
                Some(v) => field(v),
            }
        };
        if matches!(
            id,
            "GeometryNodeSampleNearest" | "GeometryNodeSampleNearestSurface"
        ) {
            let q = match p.get("Sample Position") {
                Some(V::Vec3(v)) => *v,
                None => [0.; 3],
                _ => return None,
            };
            if id == "GeometryNodeSampleNearest" {
                return Some(V::Int(cx.nearest(domain, q)?.unwrap_or(0) as i64));
            }
            let gid = match p.get("Sample Group ID") {
                Some(V::Int(i)) => i32::try_from(*i).ok()?,
                None => 0,
                _ => return None,
            };
            let (v, ok) = cx.sample_surface(
                &expr("Value", Expr::Position)?,
                q,
                &expr("Group ID", Expr::Constant(Int(0)))?,
                gid,
            )?;
            return match text("Output", "Value")?.as_str() {
                "Value" => Some(v.catalog()),
                "Is Valid" => Some(V::Bool(ok)),
                _ => None,
            };
        }
        if id == "GeometryNodeAttributeStatistic" {
            let default = match text("Data Type", "FLOAT")?.as_str() {
                "FLOAT_VECTOR" => Vector([0.; 3]),
                "FLOAT" => Float(0.),
                _ => return None,
            };
            let mut value = expr("Attribute", Expr::Constant(default))?;
            if p.contains_key("Data Type") {
                value = match value {
                    Expr::Named(n) => Expr::NamedTyped(n, default),
                    v => Expr::Cast(Box::new(v), default),
                };
            }
            let selection = match expr("Selection", Expr::Constant(Bool(true)))? {
                Expr::Named(n) => Expr::NamedTyped(n, Bool(false)),
                v => Expr::Cast(Box::new(v), Bool(false)),
            };
            return Some(
                cx.statistic(&value, &selection, domain, &text("Output", "Mean")?)?
                    .catalog(),
            );
        }
        let ctx_domain = Domain::parse(&text("Context Domain", "POINT")?)?;
        let i = match p.get("Context Index") {
            Some(V::Int(i)) => usize::try_from(*i).ok()?,
            None => 0,
            _ => return None,
        };
        if input_node {
            let e = match id {
                "GeometryNodeInputPosition" => Expr::Position,
                "GeometryNodeInputNormal" => Expr::Normal,
                "GeometryNodeInputIndex" => Expr::Index,
                "GeometryNodeInputID" => Expr::Id,
                _ => {
                    let name = text("Name", "")?;
                    if text("Output", "Attribute")? == "Exists" {
                        if i >= cx.len(ctx_domain) {
                            return None;
                        }
                        return Some(V::Bool(
                            !is_anonymous_name(&name)
                                && (matches!(name.as_str(), "position")
                                    || cx.mesh.custom_attributes.iter().any(|a| a.name == name)),
                        ));
                    }
                    if text("Output", "Attribute")? != "Attribute" {
                        return None;
                    }
                    let ty = match text("Data Type", "FLOAT")?.as_str() {
                        "FLOAT" => Float(0.),
                        "INT" => Int(0),
                        "BOOLEAN" => Bool(false),
                        "FLOAT_VECTOR" => Vector([0.; 3]),
                        _ => return None,
                    };
                    if name == "position" {
                        Expr::Cast(Box::new(Expr::Position), ty)
                    } else {
                        Expr::NamedTyped(name, ty)
                    }
                }
            };
            return Some(cx.evaluate(&e, ctx_domain)?.values.get(i)?.catalog());
        }
        let value = Box::new(expr(
            "Value",
            if id == "GeometryNodeSampleIndex" {
                Expr::Position
            } else {
                Expr::Constant(Float(1.))
            },
        )?);
        let e = match id {
            "GeometryNodeFieldOnDomain" => Expr::On(domain, value),
            "GeometryNodeFieldAtIndex" | "GeometryNodeSampleIndex" => Expr::At {
                domain,
                value,
                index: Box::new(expr("Index", Expr::Constant(Int(0)))?),
                clamp: id == "GeometryNodeSampleIndex"
                    && matches!(p.get("Clamp"), Some(V::Bool(true))),
            },
            "GeometryNodeAccumulateField" => Expr::Accumulate {
                domain,
                value,
                group: Box::new(expr("Group ID", Expr::Constant(Int(0)))?),
                mode: match text("Output", "Leading")?.as_str() {
                    "Leading" => Accumulation::Leading,
                    "Trailing" => Accumulation::Trailing,
                    "Total" => Accumulation::Total,
                    _ => return None,
                },
            },
            _ => return None,
        };
        if id == "GeometryNodeSampleIndex" {
            if let Some(target) = p.get("Context Geometry") {
                let V::Geometry(m) = target else { return None };
                let Expr::At {
                    domain,
                    value,
                    index,
                    clamp,
                } = &e
                else {
                    return None;
                };
                let dest = Context::new(m)?;
                return Some(
                    cx.sample_index(*domain, value, &dest, ctx_domain, index, *clamp)?
                        .values
                        .get(i)?
                        .catalog(),
                );
            }
        }
        // For constant Sample Index the target component may be empty or absent. Read the source directly.
        if id == "GeometryNodeSampleIndex" {
            if let Expr::At {
                domain,
                value,
                index,
                clamp,
            } = &e
            {
                if let Expr::Constant(Int(j)) = index.as_ref() {
                    let a = cx.evaluate(value, *domain)?;
                    let j = if *clamp && !a.values.is_empty() {
                        (*j).clamp(0, a.values.len() as i32 - 1)
                    } else {
                        *j
                    };
                    return Some(
                        a.values
                            .get(usize::try_from(j).unwrap_or(usize::MAX))
                            .copied()
                            .unwrap_or(a.prototype)
                            .catalog(),
                    );
                }
            }
        }
        Some(cx.evaluate(&e, ctx_domain)?.values.get(i)?.catalog())
    };
    Some(attempt().unwrap_or_else(|| {
        V::InvalidInput(format!(
            "{id}: invalid or unsupported mesh field/domain/socket"
        ))
    }))
}

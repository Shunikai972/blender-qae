use super::*;
use aether_geometry::CustomAttribute;
use std::sync::atomic::{AtomicU64, Ordering};
const PREFIX: &str = ".aether$anonymous:";
static NEXT: AtomicU64 = AtomicU64::new(1);
/// Opaque per-capture identity. Cloning the geometry carries storage, cloning this handle does not recapture.
#[derive(Clone, Debug)]
pub struct Anonymous {
    pub(super) key: String,
    pub(super) default: Value,
}
pub fn is_anonymous_name(name: &str) -> bool {
    name.starts_with(PREFIX)
}
impl Domain {
    pub fn name(self) -> &'static str {
        match self {
            Point => "POINT",
            Edge => "EDGE",
            Face => "FACE",
            Corner => "CORNER",
            Curve => "CURVE",
            Instance => "INSTANCE",
        }
    }
}
impl Data {
    pub fn to_attribute(self) -> Option<A> {
        macro_rules! typed {
            ($v:ident,$k:ident) => {
                A::$k(
                    self.values
                        .into_iter()
                        .map(|x| match x {
                            Value::$v(v) => Some(v),
                            _ => None,
                        })
                        .collect::<Option<_>>()?,
                )
            };
        }
        Some(match self.prototype {
            Float(_) => typed!(Float, Float),
            Vector(_) => typed!(Vector, Vec3),
            Int(_) => typed!(Int, Int),
            Bool(_) => typed!(Bool, Bool),
        })
    }
}
/// An owned updated mesh plus handle, rather than a user-visible attribute name.
pub fn capture(mesh: &Mesh, domain: Domain, expr: &Expr) -> Option<(Mesh, Anonymous)> {
    let data = Context::new(mesh)?.evaluate(expr, domain)?;
    let proto = data.prototype;
    let key = loop {
        let mut current = NEXT.load(Ordering::Relaxed);
        let serial = loop {
            match NEXT.compare_exchange_weak(
                current,
                current.checked_add(1)?,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(old) => break old,
                Err(observed) => current = observed,
            }
        };
        let key = format!("{PREFIX}{serial:016x}");
        if !mesh.custom_attributes.iter().any(|a| a.name == key) {
            break key;
        }
    };
    let mut out = mesh.clone();
    out.custom_attributes.push(CustomAttribute {
        name: key.clone(),
        domain: domain.name().into(),
        values: data.to_attribute()?,
    });
    Some((
        out,
        Anonymous {
            key,
            default: proto,
        },
    ))
}

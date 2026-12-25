//! Adapt existing serializable NodeTree bodies and named state sockets to a synchronous multi-item zone.
use crate::zones::state::{self, Budget, State, StateTimeline, Step};
use crate::{AetherError, CatalogValue as V, NodeKind as K, NodeTree, SocketValue as S};
use std::collections::BTreeMap;
fn bad(msg: &str) -> AetherError {
    AetherError::InvalidInput(format!("Zone circuit: {msg}"))
}
fn socket(v: &V) -> Option<S> {
    Some(match v {
        V::Float(f) => S::Float(*f),
        V::Int(i) => S::Int(*i),
        V::Vec3(v) => S::Vector(*v),
        V::Bool(b) => S::Bool(*b),
        V::Geometry(m) => S::Geometry(m.clone()),
        _ => return None,
    })
}
fn catalog_value(v: S) -> V {
    match v {
        S::Float(f) => V::Float(f),
        S::Int(i) => V::Int(i),
        S::Vector(v) => V::Vec3(v),
        S::Bool(b) => V::Bool(b),
        S::Geometry(m) => V::Geometry(m),
    }
}
struct Circuit<'a> {
    tree: &'a NodeTree,
    nodes: Vec<usize>,
    links: BTreeMap<(&'a str, &'a str), (&'a str, &'a str)>,
    names: Vec<String>,
}
impl<'a> Circuit<'a> {
    fn new(tree: &'a NodeTree, names: Vec<String>) -> state::Result<Self> {
        if tree.nodes.is_empty()
            || tree.nodes.len() > 128
            || tree.links.len() > 256
            || names.len() > 64
        {
            return Err(bad("body size"));
        }
        let mut ids = BTreeMap::new();
        let mut src = 0;
        let mut dst = 0;
        for (i, n) in tree.nodes.iter().enumerate() {
            if ids.insert(n.id.as_str(), i).is_some() {
                return Err(bad("duplicate node"));
            }
            match n.kind {
                K::GroupInput => src += 1,
                K::GroupOutput => dst += 1,
                K::ValueFloat { .. }
                | K::MathAdd
                | K::MathMultiply
                | K::MathSubtract
                | K::MathDivide
                | K::MathSine
                | K::MathCosine
                | K::CombineXyz { .. }
                | K::SeparateXyz
                | K::VectorMathAdd
                | K::VectorMathMultiply
                | K::VectorMathScale { .. }
                | K::SetPosition { .. }
                | K::Triangulate
                | K::FlipFaces
                | K::Reroute => {}
                _ => return Err(bad("unsupported node opcode")),
            }
        }
        if src != 1 || dst != 1 {
            return Err(bad("expected one group input and output"));
        }
        let accepts = |kind: &K, port: &str, write: bool| {
            use K::*;
            match (kind, write) {
                (GroupInput, true) => {
                    names.iter().any(|n| n == port) || matches!(port, "Iteration" | "Delta Time")
                }
                (GroupOutput, false) => names.iter().any(|n| n == port),
                (ValueFloat { .. }, true)
                | (
                    MathAdd | MathSubtract | MathMultiply | MathDivide | MathSine | MathCosine,
                    true,
                ) => port == "Value",
                (MathAdd | MathSubtract | MathMultiply | MathDivide, false) => {
                    matches!(port, "A" | "B")
                }
                (MathSine | MathCosine, false) => port == "Value",
                (CombineXyz { .. }, false) | (SeparateXyz, true) => matches!(port, "X" | "Y" | "Z"),
                (CombineXyz { .. }, true)
                | (SeparateXyz, false)
                | (VectorMathAdd | VectorMathMultiply | VectorMathScale { .. }, true) => {
                    port == "Vector"
                }
                (VectorMathAdd | VectorMathMultiply, false) => matches!(port, "A" | "B"),
                (VectorMathScale { .. }, false) => port == "Vector",
                (SetPosition { .. }, false) => matches!(port, "Geometry" | "Offset"),
                (SetPosition { .. }, true) => port == "Geometry",
                (FlipFaces, false) => matches!(port, "Geometry" | "Mesh"),
                (FlipFaces, true) => port == "Geometry",
                (Triangulate, false) => matches!(port, "Geometry" | "Mesh"),
                (Triangulate, true) => port == "Mesh",
                (Reroute, false) => port == "Input",
                (Reroute, true) => port == "Output",
                _ => false,
            }
        };
        let mut links = BTreeMap::new();
        for l in &tree.links {
            let from = ids
                .get(l.from_node.as_str())
                .ok_or_else(|| bad("unknown source node"))?;
            let to = ids
                .get(l.to_node.as_str())
                .ok_or_else(|| bad("unknown destination node"))?;
            if !accepts(&tree.nodes[*from].kind, &l.from_socket, true)
                || !accepts(&tree.nodes[*to].kind, &l.to_socket, false)
            {
                return Err(bad("unknown source or destination socket"));
            }
            if links
                .insert(
                    (l.to_node.as_str(), l.to_socket.as_str()),
                    (l.from_node.as_str(), l.from_socket.as_str()),
                )
                .is_some()
            {
                return Err(bad("duplicate destination socket"));
            }
        }
        let nodes = tree
            .topological_order()?
            .iter()
            .map(|s| ids[s.as_str()])
            .collect();
        Ok(Self {
            tree,
            nodes,
            links,
            names,
        })
    }
    fn eval(&self, state: &[S], t: Step, b: &mut Budget) -> state::Result<State> {
        // Bound cloning of geometry over internal edges and accumulated intermediate outputs.
        b.spend(state::cost(state)?.saturating_mul(1 + self.tree.links.len()))?;
        let mut params: BTreeMap<(&str, &str), S> = BTreeMap::new();
        let mut result = None;
        for &idx in &self.nodes {
            let n = &self.tree.nodes[idx];
            let id = n.id.as_str();
            let get = |key: &str| self.links.get(&(id, key)).and_then(|k| params.get(k));
            let float = |key: &str, default: f64| match get(key) {
                None if !self.links.contains_key(&(id, key)) => Ok(default),
                Some(S::Float(v)) => Ok(*v),
                Some(S::Int(i)) => Ok(*i as f64),
                _ => Err(bad("float socket")),
            };
            let vector = |key: &str, default: [f64; 3]| match get(key) {
                None if !self.links.contains_key(&(id, key)) => Ok(default),
                Some(S::Vector(v)) => Ok(*v),
                _ => Err(bad("vector socket")),
            };
            let geom = || match get("Geometry").or_else(|| get("Mesh")) {
                Some(S::Geometry(m)) => Ok(m),
                _ => Err(bad("geometry socket")),
            };
            let mut out: Vec<(&str, S)> = vec![];
            match &n.kind {
                K::GroupInput => {
                    for (name, v) in self.names.iter().zip(state) {
                        out.push((name, v.clone()))
                    }
                    out.extend([
                        ("Iteration", S::Int(t.iteration as i64)),
                        ("Delta Time", S::Float(t.delta_time)),
                    ]);
                }
                K::GroupOutput => {
                    let mut items = vec![];
                    for (name, old) in self.names.iter().zip(state) {
                        let value = get(name).ok_or_else(|| bad("unlinked state output"))?;
                        let cast = match (old, value) {
                            (S::Int(_), S::Float(x)) => S::Int((*x as f32) as i32 as i64),
                            (S::Float(_), S::Int(i)) => S::Float(*i as f32 as f64),
                            _ => value.clone(),
                        };
                        items.push(cast);
                    }
                    result = Some(items)
                }
                K::ValueFloat { value } => out.push(("Value", S::Float(*value))),
                K::MathAdd | K::MathMultiply | K::MathSubtract | K::MathDivide => {
                    let a = float("A", 0.)? as f32;
                    let v = float(
                        "B",
                        if matches!(n.kind, K::MathMultiply | K::MathDivide) {
                            1.
                        } else {
                            0.
                        },
                    )? as f32;
                    let s = match n.kind {
                        K::MathAdd => a + v,
                        K::MathMultiply => a * v,
                        K::MathSubtract => a - v,
                        _ => {
                            if v == 0. {
                                0.
                            } else {
                                a / v
                            }
                        }
                    };
                    out.push(("Value", S::Float(s as f64)))
                }
                K::MathSine | K::MathCosine => {
                    let f = float("Value", 0.)? as f32;
                    out.push((
                        "Value",
                        S::Float(if matches!(n.kind, K::MathSine) {
                            f.sin()
                        } else {
                            f.cos()
                        } as f64),
                    ))
                }
                K::CombineXyz { x, y, z } => out.push((
                    "Vector",
                    S::Vector([float("X", *x)?, float("Y", *y)?, float("Z", *z)?]),
                )),
                K::SeparateXyz => {
                    let v = vector("Vector", [0.; 3])?;
                    for (key, x) in ["X", "Y", "Z"].into_iter().zip(v) {
                        out.push((key, S::Float(x)))
                    }
                }
                K::VectorMathAdd | K::VectorMathMultiply => {
                    let a = vector("A", [0.; 3])?;
                    let v = vector("B", [0.; 3])?;
                    out.push((
                        "Vector",
                        S::Vector(std::array::from_fn(|k| {
                            if matches!(n.kind, K::VectorMathAdd) {
                                (a[k] as f32 + v[k] as f32) as f64
                            } else {
                                (a[k] as f32 * v[k] as f32) as f64
                            }
                        })),
                    ))
                }
                K::VectorMathScale { scale } => out.push((
                    "Vector",
                    S::Vector(
                        vector("Vector", [0.; 3])?.map(|x| (x as f32 * *scale as f32) as f64),
                    ),
                )),
                K::SetPosition { offset } => {
                    let off = vector("Offset", *offset)?;
                    let mut m = geom()?.clone();
                    for p in &mut m.vertices {
                        for j in 0..3 {
                            p[j] = (p[j] as f32 + off[j] as f32) as f64
                        }
                    }
                    m.recompute_normals();
                    m.analytical_source = None;
                    out.push(("Geometry", S::Geometry(m)))
                }
                K::FlipFaces => {
                    let mut m = geom()?.clone();
                    crate::attributes::flip(&mut m)?;
                    out.push(("Geometry", S::Geometry(m)))
                }
                K::Triangulate => out.push((
                    "Mesh",
                    S::Geometry(crate::attributes::triangulate(geom()?)?),
                )),
                K::Reroute => out.push((
                    "Output",
                    get("Input").ok_or_else(|| bad("unlinked reroute"))?.clone(),
                )),
                _ => return Err(bad("unsupported node")),
            }
            for (key, v) in out {
                b.spend(state::cost(std::slice::from_ref(&v))?)?;
                params.insert((id, key), v);
            }
        }
        result.ok_or_else(|| bad("missing output"))
    }
}
/// Dedicated path only when named State.* items exist (the historical single-geometry ABI remains untouched).
pub(super) fn catalog(id: &str, p: &BTreeMap<String, V>) -> Option<V> {
    if !matches!(
        id,
        "GeometryNodeRepeatOutput" | "GeometryNodeSimulationOutput"
    ) || !p.keys().any(|k| k.starts_with("State."))
    {
        return None;
    }
    let run = || -> state::Result<V> {
        let Some(V::Body(tree)) = p.get("Body") else {
            return Err(bad("missing Body"));
        };
        let mut names = vec![];
        let mut initial = vec![];
        for (k, v) in p {
            if let Some(name) = k.strip_prefix("State.") {
                if name.is_empty() || matches!(name, "Iteration" | "Delta Time") {
                    return Err(bad("reserved state name"));
                }
                names.push(name.to_owned());
                initial.push(socket(v).ok_or_else(|| bad("unsupported state item"))?);
            }
        }
        let output = match p.get("Output") {
            Some(V::Text(name)) => name.as_str(),
            None => "Geometry",
            _ => return Err(bad("invalid output label")),
        };
        let j = names
            .iter()
            .position(|k| k == output)
            .ok_or_else(|| bad("unknown state output"))?;
        let circuit = Circuit::new(tree, names)?;
        let body = |s: &[S], t, b: &mut Budget| circuit.eval(s, t, b);
        let mut b = Budget::default();
        let count = |key: &str| match p.get(key) {
            None => Ok(1),
            Some(V::Int(n)) => i32::try_from(*n).map_err(|_| bad("iteration count")),
            _ => Err(bad("expected integer count")),
        };
        let out = if id == "GeometryNodeRepeatOutput" {
            b.repeat(initial, count("Iterations")?, body)?
        } else {
            let frame = count("Frames")?;
            let dt = match p.get("Delta Time") {
                Some(V::Float(x)) => *x,
                None => 1. / 24.,
                _ => return Err(bad("delta time")),
            };
            if frame < 1 {
                return Err(bad("frame must be >= 1"));
            }
            let first = body(
                &initial,
                Step {
                    iteration: 0,
                    delta_time: 0.,
                },
                &mut b,
            )?;
            let mut timeline = StateTimeline::new(first, dt, body)?;
            timeline.seek((frame - 1) as usize)?
        };
        Ok(catalog_value(
            out.into_iter()
                .nth(j)
                .ok_or_else(|| bad("missing output"))?,
        ))
    };
    Some(run().unwrap_or_else(|e| V::InvalidInput(format!("{e}"))))
}

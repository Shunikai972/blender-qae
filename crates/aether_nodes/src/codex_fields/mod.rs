//! Typed mesh fields: expressions do not capture a mesh or domain until evaluated.
//! Adaptation uses mesh incidence, not the ordinal of an element on an unrelated domain.
use crate::CatalogValue as V;
use aether_geometry::{AttributeValues as A, Mesh};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Domain {
    Point,
    Edge,
    Face,
    Corner,
    Curve,
    Instance,
}
use Domain::*;
impl Domain {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "POINT" => Point,
            "EDGE" => Edge,
            "FACE" => Face,
            "CORNER" => Corner,
            "CURVE" => Curve,
            "INSTANCE" => Instance,
            _ => return None,
        })
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Value {
    Float(f32),
    Int(i32),
    Bool(bool),
    Vector([f32; 3]),
}
use Value::*;
impl Value {
    fn zero(self) -> Self {
        match self {
            Float(_) => Float(0.),
            Int(_) => Int(0),
            Bool(_) => Bool(false),
            Vector(_) => Vector([0.; 3]),
        }
    }
    fn channels(self) -> [f64; 3] {
        match self {
            Vector(v) => v.map(f64::from),
            Float(f) => [f as f64; 3],
            Int(i) => [i as f64; 3],
            Bool(b) => [u8::from(b) as f64; 3],
        }
    }
    fn from_channels(self, v: [f64; 3]) -> Self {
        match self {
            Vector(_) => Vector(v.map(|s| s as f32)),
            Float(_) => Float(v[0] as f32),
            Int(_) => Int(v[0].round() as i32),
            Bool(_) => Bool(v[0] != 0.),
        }
    }
    pub fn cast(self, target: Value) -> Value {
        let v = match self {
            Int(x) => x as f32,
            Float(x) => x,
            Vector(v) => (v[0] + v[1] + v[2]) / 3.,
            Bool(b) => u8::from(b) as f32,
        };
        match target {
            Float(_) => Float(v),
            Int(_) => {
                if let Int(i) = self {
                    Int(i)
                } else {
                    Int(v as i32)
                }
            }
            Bool(_) => Bool(match self {
                Vector(v) => v.iter().any(|x| *x != 0.),
                _ => v > 0.,
            }),
            Vector(_) => {
                if let Vector(x) = self {
                    Vector(x)
                } else {
                    Vector([v; 3])
                }
            }
        }
    }
    fn finite(self) -> bool {
        self.channels().iter().all(|v| v.is_finite())
    }
    fn sum(self, b: Self) -> Option<Self> {
        Some(match (self, b) {
            (Int(a), Int(b)) => Int(a.wrapping_add(b)),
            (Float(a), Float(b)) => Float(a + b),
            (Vector(a), Vector(b)) => Vector(std::array::from_fn(|k| a[k] + b[k])),
            _ => return None,
        })
    }
    fn catalog(self) -> V {
        match self {
            Float(x) => V::Float(x.into()),
            Int(i) => V::Int(i.into()),
            Bool(b) => V::Bool(b),
            Vector(v) => V::Vec3(v.map(f64::from)),
        }
    }
}
#[derive(Clone, Debug)]
pub enum Expr {
    Constant(Value),
    Position,
    Normal,
    Index,
    Id,
    Named(String),
    NamedTyped(String, Value),
    Captured(Anonymous),
    Cast(Box<Expr>, Value),
    Switch {
        condition: Box<Expr>,
        yes: Box<Expr>,
        no: Box<Expr>,
    },
    On(Domain, Box<Expr>),
    At {
        domain: Domain,
        value: Box<Expr>,
        index: Box<Expr>,
        clamp: bool,
    },
    Accumulate {
        domain: Domain,
        value: Box<Expr>,
        group: Box<Expr>,
        mode: Accumulation,
    },
}
#[derive(Clone, Copy, Debug)]
pub enum Accumulation {
    Leading,
    Trailing,
    Total,
}

#[derive(Clone)]
pub struct Data {
    pub prototype: Value,
    pub values: Vec<Value>,
}
impl Data {
    fn constant(x: Value, n: usize) -> Self {
        Self {
            prototype: x.zero(),
            values: vec![x; n],
        }
    }
    fn new(proto: Value, values: Vec<Value>) -> Option<Self> {
        if !values.iter().all(|v| v.finite()) {
            return None;
        }
        Some(Self {
            prototype: proto.zero(),
            values,
        })
    }
}
const MAX: usize = 1_000_000;
enum Component {
    Mesh,
    Curves(Vec<std::ops::Range<usize>>),
    Instances,
}
pub struct Context<'a> {
    component: Component,
    mesh: &'a Mesh,
    corners: usize,
    edges: BTreeMap<(u32, u32), usize>,
}
fn key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}
impl<'a> Context<'a> {
    pub fn new(mesh: &'a Mesh) -> Option<Self> {
        let mut corners = 0usize;
        for f in &mesh.faces {
            corners = corners.checked_add(f.vertices.len())?;
            if f.vertices.len() < 3
                || f.vertices
                    .iter()
                    .any(|&v| v as usize >= mesh.vertices.len())
            {
                return None;
            }
        }
        if [
            mesh.vertices.len(),
            mesh.edges.len(),
            mesh.faces.len(),
            corners,
        ]
        .iter()
        .any(|n| *n > MAX)
            || mesh.vertices.iter().flatten().any(|v| !v.is_finite())
        {
            return None;
        }
        let mut edges = BTreeMap::new();
        for (i, &[a, b]) in mesh.edges.iter().enumerate() {
            if a == b
                || a as usize >= mesh.vertices.len()
                || b as usize >= mesh.vertices.len()
                || edges.insert(key(a, b), i).is_some()
            {
                return None;
            }
        }
        for f in &mesh.faces {
            for (k, &a) in f.vertices.iter().enumerate() {
                if !edges.contains_key(&key(a, f.vertices[(k + 1) % f.vertices.len()])) {
                    return None;
                }
            }
        }
        Some(Self {
            mesh,
            corners,
            edges,
            component: Component::Mesh,
        })
    }
    pub fn curves(mesh: &'a Mesh) -> Option<Self> {
        if !mesh.faces.is_empty() {
            return None;
        }
        let mut cx = Self::new(mesh)?;
        let ranges = crate::curve_eval::ranges(mesh)
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        cx.component = Component::Curves(ranges);
        Some(cx)
    }
    /// The table stores one reference transform origin per instance, unrelated to the referenced mesh vertices.
    pub fn instances(table: &'a Mesh) -> Option<Self> {
        if !table.edges.is_empty() || !table.faces.is_empty() {
            return None;
        }
        let mut cx = Self::new(table)?;
        cx.component = Component::Instances;
        Some(cx)
    }
    fn supports(&self, d: Domain) -> bool {
        match &self.component {
            Component::Mesh => matches!(d, Point | Edge | Face | Corner),
            Component::Curves(_) => matches!(d, Point | Curve),
            Component::Instances => d == Instance,
        }
    }
    pub fn len(&self, d: Domain) -> usize {
        if !self.supports(d) {
            return 0;
        }
        match d {
            Point | Instance => self.mesh.vertices.len(),
            Edge => self.mesh.edges.len(),
            Face => self.mesh.faces.len(),
            Corner => self.corners,
            Curve => match &self.component {
                Component::Curves(r) => r.len(),
                _ => 0,
            },
        }
    }
    pub(crate) fn adapt(&self, src: Domain, dst: Domain, data: Data) -> Option<Data> {
        if !self.supports(src) || !self.supports(dst) || self.len(src) != data.values.len() {
            return None;
        }
        if src == dst {
            return Some(data);
        }
        let n = self.len(dst);
        let mut sums = vec![[0.; 3]; n];
        let mut counts = vec![0usize; n];
        let mut contribute = |from: usize, to: usize| {
            for (s, x) in sums[to].iter_mut().zip(data.values[from].channels()) {
                *s += x
            }
            counts[to] += 1;
        };
        if let Component::Curves(ranges) = &self.component {
            for (i, r) in ranges.iter().enumerate() {
                for p in r.clone() {
                    match (src, dst) {
                        (Point, Curve) => contribute(p, i),
                        (Curve, Point) => contribute(i, p),
                        _ => return None,
                    }
                }
            }
        } else if (src, dst) == (Point, Edge) || (src, dst) == (Edge, Point) {
            for (e, vert) in self.mesh.edges.iter().enumerate() {
                for &p in vert {
                    if src == Point {
                        contribute(p as usize, e)
                    } else {
                        contribute(e, p as usize)
                    }
                }
            }
        } else {
            let mut off = 0;
            for (fi, face) in self.mesh.faces.iter().enumerate() {
                let vs = &face.vertices;
                for (j, &v) in vs.iter().enumerate() {
                    let c = off + j;
                    let following = (j + 1) % vs.len();
                    let p = v as usize;
                    let e = self.edges[&key(v, vs[following])];
                    match (src, dst) {
                        (Point, Face) => contribute(p, fi),
                        (Face, Point) => contribute(fi, p),
                        (Point, Corner) => contribute(p, c),
                        (Corner, Point) => contribute(c, p),
                        (Face, Corner) => contribute(fi, c),
                        (Corner, Face) => contribute(c, fi),
                        (Face, Edge) => contribute(fi, e),
                        (Edge, Face) => contribute(e, fi),
                        (Edge, Corner) => {
                            contribute(e, c);
                            contribute(e, off + following)
                        }
                        (Corner, Edge) => {
                            contribute(c, e);
                            contribute(off + following, e)
                        }
                        _ => return None,
                    }
                }
                off += vs.len();
            }
        }
        let any = matches!((src, dst), (Face, Point) | (Face, Edge) | (Edge, Point));
        let proto = data.prototype;
        // Blender's corner->point bool specialization starts true and clears only loose
        // vertices (no attached edge), not endpoints belonging solely to loose edges.
        let mut attached = Vec::new();
        if src == Corner && dst == Point && proto == Bool(false) {
            attached.resize(self.len(Point), false);
            for &[a, b] in &self.mesh.edges {
                attached[a as usize] = true;
                attached[b as usize] = true;
            }
        }
        Data::new(
            proto,
            sums.into_iter()
                .zip(counts)
                .enumerate()
                .map(|(i, (sum, n))| {
                    if n == 0 {
                        if !attached.is_empty() {
                            Bool(attached[i])
                        } else {
                            proto.zero()
                        }
                    } else if matches!(proto, Bool(_)) {
                        Bool(if any { sum[0] > 0. } else { sum[0] == n as f64 })
                    } else {
                        proto.from_channels(sum.map(|x| x / n as f64))
                    }
                })
                .collect(),
        )
    }
    /// Evaluate indices on the receiver, not the sampled component. Invalid indices return typed defaults.
    pub fn sample_index(
        &self,
        domain: Domain,
        expr: &Expr,
        receiver: &Context<'_>,
        context: Domain,
        index: &Expr,
        clamp: bool,
    ) -> Option<Data> {
        let source = self.evaluate(expr, domain)?;
        let indices = receiver.evaluate(index, context)?;
        if indices.prototype != Int(0) {
            return None;
        }
        let mut values = Vec::with_capacity(indices.values.len());
        for v in indices.values {
            let Int(j) = v else { return None };
            let j = if clamp && !source.values.is_empty() {
                j.clamp(0, source.values.len() as i32 - 1)
            } else {
                j
            };
            values.push(
                usize::try_from(j)
                    .ok()
                    .and_then(|k| source.values.get(k))
                    .copied()
                    .unwrap_or(source.prototype),
            );
        }
        Data::new(source.prototype, values)
    }
    pub fn evaluate(&self, e: &Expr, d: Domain) -> Option<Data> {
        let mut budget = 16_000_000;
        self.eval(e, d, 0, &mut budget)
    }
    fn eval(&self, e: &Expr, d: Domain, depth: u8, budget: &mut usize) -> Option<Data> {
        if !self.supports(d) {
            return None;
        }
        let n = self.len(d);
        let work = match e {
            Expr::Named(_)
            | Expr::Captured(_)
            | Expr::On(..)
            | Expr::Position
            | Expr::Normal
            | Expr::Accumulate { .. } => n
                .saturating_add(self.mesh.vertices.len())
                .saturating_add(self.mesh.edges.len())
                .saturating_add(self.mesh.faces.len())
                .saturating_add(self.corners),
            _ => n,
        };
        *budget = budget.checked_sub(work.max(1))?;
        if depth >= 48 {
            return None;
        };
        let mut child = |e: &Expr, d| self.eval(e, d, depth + 1, budget);
        match e {
            Expr::Index => Data::new(Int(0), (0..n as i32).map(Int).collect()),
            Expr::Id => {
                if matches!(d, Point | Instance)
                    && self.mesh.custom_attributes.iter().any(|a| a.name == "id")
                {
                    child(&Expr::Named("id".into()), d)
                } else {
                    child(&Expr::Index, d)
                }
            }
            Expr::Constant(v) => v.finite().then(|| Data::constant(*v, n)),
            Expr::Position => self.adapt(
                if matches!(self.component, Component::Instances) {
                    Instance
                } else {
                    Point
                },
                d,
                Data::new(
                    Vector([0.; 3]),
                    self.mesh
                        .vertices
                        .iter()
                        .map(|v| Vector(v.map(|x| x as f32)))
                        .collect(),
                )?,
            ),
            Expr::Normal if matches!(self.component, Component::Mesh) => self.normals(d),
            Expr::Normal => None,
            Expr::Cast(e, ty) => {
                let a = child(e, d)?;
                Data::new(*ty, a.values.into_iter().map(|v| v.cast(*ty)).collect())
            }
            Expr::Switch { condition, yes, no } => {
                let mask = child(condition, d)?;
                if mask.prototype != Bool(false) {
                    return None;
                }
                if mask.values.iter().all(|v| *v == Bool(true)) {
                    return child(yes, d);
                }
                if mask.values.iter().all(|v| *v == Bool(false)) {
                    return child(no, d);
                }
                let a = child(yes, d)?;
                let b = child(no, d)?;
                if a.prototype != b.prototype {
                    return None;
                }
                Data::new(
                    a.prototype,
                    mask.values
                        .into_iter()
                        .zip(a.values)
                        .zip(b.values)
                        .map(|((v, a), b)| if v == Bool(true) { a } else { b })
                        .collect(),
                )
            }
            Expr::NamedTyped(name, ty) => {
                if is_anonymous_name(name) {
                    return None;
                }
                if !self.mesh.custom_attributes.iter().any(|a| a.name == *name) {
                    return Some(Data::constant(ty.zero(), n));
                }
                child(&Expr::Cast(Box::new(Expr::Named(name.clone())), *ty), d)
            }
            Expr::Named(_) | Expr::Captured(_) => {
                let (name, missing) = match e {
                    Expr::Named(n) if !is_anonymous_name(n) => (n, None),
                    Expr::Captured(h) => (&h.key, Some(h.default)),
                    _ => return None,
                };
                let Some(a) = self.mesh.custom_attributes.iter().find(|a| a.name == *name) else {
                    return missing.map(|x| Data::constant(x, n));
                };
                let src = Domain::parse(&a.domain)?;
                macro_rules! read {
                    ($v:expr,$ty:ident,$p:expr) => {{
                        if $v.len() != self.len(src) {
                            return None;
                        }
                        Data::new($p, $v.iter().copied().map($ty).collect())?
                    }};
                }
                let data = match &a.values {
                    A::Bool(v) => read!(v, Bool, Bool(false)),
                    A::Int(v) => read!(v, Int, Int(0)),
                    A::Float(v) => read!(v, Float, Float(0.)),
                    A::Vec3(v) => read!(v, Vector, Vector([0.; 3])),
                };
                self.adapt(src, d, data)
            }
            Expr::On(s, v) => self.adapt(*s, d, child(v, *s)?),
            Expr::At {
                domain,
                value,
                index,
                clamp,
            } => {
                let src = child(value, *domain)?;
                let indices = child(index, d)?;
                let mut out = Vec::with_capacity(n);
                for i in indices.values {
                    let Int(i) = i else { return None };
                    let j = if *clamp && !src.values.is_empty() {
                        i.clamp(0, src.values.len() as i32 - 1)
                    } else {
                        i
                    };
                    out.push(
                        usize::try_from(j)
                            .ok()
                            .and_then(|k| src.values.get(k))
                            .copied()
                            .unwrap_or(src.prototype),
                    )
                }
                Data::new(src.prototype, out)
            }
            Expr::Accumulate {
                domain,
                value,
                group,
                mode,
            } => {
                let input = child(value, *domain)?;
                let ids = child(group, *domain)?;
                let mut groups = BTreeMap::new();
                let mut output = Vec::with_capacity(input.values.len());
                for (v, g) in input.values.into_iter().zip(&ids.values) {
                    let Int(i) = g else { return None };
                    let sum = groups.entry(*i).or_insert(input.prototype);
                    let prev = *sum;
                    *sum = (*sum).sum(v)?;
                    output.push(match mode {
                        Accumulation::Trailing => prev,
                        _ => *sum,
                    });
                }
                if matches!(mode, Accumulation::Total) {
                    for (v, g) in output.iter_mut().zip(ids.values) {
                        let Int(i) = g else { return None };
                        *v = groups[&i];
                    }
                }
                self.adapt(*domain, d, Data::new(input.prototype, output)?)
            }
        }
    }
    pub fn statistic(
        &self,
        value: &Expr,
        selection: &Expr,
        d: Domain,
        mode: &str,
    ) -> Option<Value> {
        self.statistics(value, selection, d, &[mode])?.remove(mode)
    }

    /// Blender uses different float32 reduction order when a sorting output is demanded.
    /// Keep a shared demand set and one selected population for all outputs of a node instance.
    pub fn statistics(
        &self,
        value: &Expr,
        selection: &Expr,
        d: Domain,
        outputs: &[&str],
    ) -> Option<BTreeMap<String, Value>> {
        let slot = |s: &str| {
            [
                "Mean",
                "Median",
                "Sum",
                "Min",
                "Max",
                "Range",
                "Variance",
                "Standard Deviation",
            ]
            .iter()
            .position(|v| *v == s)
        };
        if outputs.is_empty() || outputs.len() > 8 || outputs.iter().any(|s| slot(s).is_none()) {
            return None;
        }
        let values = self.evaluate(value, d)?;
        let mask = self.evaluate(selection, d)?;
        let p = values.prototype;
        if !matches!(p, Float(_) | Vector(_)) || mask.prototype != Bool(false) {
            return None;
        }
        let data: Vec<_> = values
            .values
            .iter()
            .zip(mask.values)
            .filter_map(|(v, s)| (s == Bool(true)).then_some(v.channels().map(|x| x as f32)))
            .collect();
        let sort = outputs
            .iter()
            .any(|s| matches!(*s, "Median" | "Min" | "Max" | "Range"));
        let sum_needed = outputs
            .iter()
            .any(|s| matches!(*s, "Mean" | "Sum" | "Variance" | "Standard Deviation"));
        let variance_needed = outputs
            .iter()
            .any(|s| matches!(*s, "Variance" | "Standard Deviation"));
        let mut result = [[0f32; 3]; 8];
        if !data.is_empty() {
            let len = data.len();
            let components = if matches!(p, Vector(_)) { 3 } else { 1 };
            fn sum_chunks(values: &[f32]) -> f32 {
                values
                    .chunks(1024)
                    .map(|v| v.iter().copied().fold(0.0, |s, x| s + x))
                    .fold(0.0, |s, x| s + x)
            }
            for k in 0..components {
                let mut axis: Vec<_> = data.iter().map(|v| v[k]).collect();
                // For vectors the component arrays are sorted independently of the original
                // unsorted float3 array used to sum. For scalars Blender sorts the data itself.
                let unsorted_sum = if components == 3 && sum_needed {
                    sum_chunks(&axis)
                } else {
                    0.
                };
                if sort {
                    axis.sort_unstable_by(f32::total_cmp);
                    let lo = axis[0];
                    let hi = axis[len - 1];
                    result[1][k] = if len % 2 == 0 {
                        (axis[len / 2] + axis[len / 2 - 1]) * 0.5
                    } else {
                        axis[len / 2]
                    };
                    result[3][k] = lo;
                    result[4][k] = hi;
                    result[5][k] = hi - lo;
                }
                if sum_needed {
                    let sum = if components == 3 {
                        unsorted_sum
                    } else {
                        sum_chunks(&axis)
                    };
                    let mean = sum / (len as f32);
                    result[0][k] = mean;
                    result[2][k] = sum;
                    if variance_needed && len > 1 {
                        let sum_sq = axis.iter().copied().fold(0f32, |acc, v| {
                            let diff = mean - v;
                            acc + diff * diff
                        });
                        let variance = sum_sq / (len as f32);
                        result[6][k] = variance;
                        result[7][k] = variance.sqrt();
                    }
                }
            }
        }
        let mut out = BTreeMap::new();
        for &name in outputs {
            let value = p.from_channels(result[slot(name)?].map(f64::from));
            if !value.finite() {
                return None;
            }
            out.insert(name.to_owned(), value);
        }
        Some(out)
    }
}
mod capture;
pub use capture::{capture, is_anonymous_name, Anonymous};
mod circuit;
pub mod foreach;
mod normals;
mod route;
mod spatial;
pub use route::catalog;

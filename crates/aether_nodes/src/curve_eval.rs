//! Ordered, open or periodic splines. Keep control points separate from the sampled polyline.
#[path = "codex_geometry/nurbs.rs"]
mod nurbs;
use crate::CatalogValue as V;
use aether_geometry::{AttributeValues as A, CustomAttribute, Mesh};
use aether_math::Vec3;
use std::collections::BTreeMap;

fn attr<'a>(m: &'a Mesh, name: &str) -> Option<&'a A> {
    m.custom_attributes
        .iter()
        .find(|a| a.name == name)
        .map(|a| &a.values)
}
fn put(m: &mut Mesh, name: &str, domain: &str, values: A) {
    m.custom_attributes.retain(|a| a.name != name);
    m.custom_attributes.push(CustomAttribute {
        name: name.into(),
        domain: domain.into(),
        values,
    });
}
fn setting(m: &Mesh, name: &str, default: i32) -> i32 {
    match attr(m, name) {
        Some(A::Int(v)) => v.first().copied().unwrap_or(default),
        _ => default,
    }
}
fn handles(m: &Mesh, right: bool) -> Vec<[f32; 3]> {
    let name = if right { "handle_right" } else { "handle_left" };
    match attr(m, name) {
        Some(A::Vec3(v)) if v.len() == m.vertices.len() => v.clone(),
        _ => m.vertices.iter().map(|p| p.map(|x| x as f32)).collect(),
    }
}

pub(crate) fn curve(id: &str, inputs: &BTreeMap<String, V>) -> Option<V> {
    let mesh = |k: &str| match inputs.get(k) {
        Some(V::Geometry(m)) => Some(m),
        _ => None,
    };
    let mut m = ["Curve", "Curves", "Geometry", "Guide Curves"]
        .iter()
        .find_map(|k| mesh(k))?
        .clone();
    let n = m.vertices.len();
    let int = |k: &str, d: i64| match inputs.get(k) {
        Some(V::Int(i)) => *i,
        _ => d,
    };
    let scalar = |k: &str, d: f64| match inputs.get(k) {
        Some(V::Float(x)) => *x,
        _ => d,
    };
    let vector = |k: &str| match inputs.get(k) {
        Some(V::Vec3(x)) => Some(Vec3::from_array(*x)),
        _ => None,
    };
    let text = |k: &str| match inputs.get(k) {
        Some(V::Text(x)) => x.as_str(),
        _ => "",
    };
    let idx = usize::try_from(int("Index", 0)).ok()?;
    if idx >= n {
        return None;
    }
    let selected = |i: usize| {
        (!inputs.contains_key("Index") || idx == i)
            && !matches!(inputs.get("Selection"), Some(V::Bool(false)))
    };
    let right = text("Side") != "LEFT";
    let side = if right { "handle_right" } else { "handle_left" };
    let kind = if right {
        "handle_type_right"
    } else {
        "handle_type_left"
    };
    let mode = match text("Type") {
        "AUTO" => 1,
        "VECTOR" => 2,
        "ALIGNED" => 3,
        _ => 0,
    };
    match id {
        "GeometryNodeSetSplineResolution" => put(
            &mut m,
            "resolution",
            "CURVE",
            A::Int(vec![int("Resolution", 12).clamp(1, 1024) as i32]),
        ),
        "GeometryNodeSetNURBSOrder" => {
            put(
                &mut m,
                "nurbs_order",
                "CURVE",
                A::Int(vec![int("Order", 4).clamp(2, 6) as i32]),
            );
            put(&mut m, "curve_type", "CURVE", A::Int(vec![2]));
        }
        "GeometryNodeSetNURBSWeight" => {
            let mut w = match attr(&m, "nurbs_weight") {
                Some(A::Float(v)) if v.len() == n => v.clone(),
                _ => vec![1.; n],
            };
            for (i, x) in w.iter_mut().enumerate() {
                if selected(i) {
                    *x = scalar("Weight", 1.).max(0.000001) as f32;
                }
            }
            put(&mut m, "nurbs_weight", "POINT", A::Float(w));
        }
        "GeometryNodeCurveSplineType" => {
            let t = match text("Type") {
                "BEZIER" => 1,
                "NURBS" => 2,
                "CATMULL_ROM" => 3,
                "POLY" => 0,
                _ => return None,
            };
            put(&mut m, "curve_type", "CURVE", A::Int(vec![t]));
        }
        "GeometryNodeInputCurveHandlePositions" => {
            return Some(V::Vec3(handles(&m, right)[idx].map(f64::from)))
        }
        "GeometryNodeCurveHandleTypeSelection" => {
            let t = match attr(&m, kind) {
                Some(A::Int(v)) => *v.get(idx)?,
                _ => 0,
            };
            return Some(V::Bool(t == mode));
        }
        "GeometryNodeCurveSetHandles" | "GeometryNodeSetCurveHandlePositions" => {
            let mut positions = handles(&m, right);
            let mut types = match attr(&m, kind) {
                Some(A::Int(v)) if v.len() == n => v.clone(),
                _ => vec![0; n],
            };
            let other_handles = handles(&m, !right);
            for (range, cyclic) in ranges(&m) {
                for i in range.clone() {
                    if !selected(i) {
                        continue;
                    }
                    let p = Vec3::from_array(m.vertices[i]);
                    let prev = Vec3::from_array(
                        m.vertices[if i > range.start {
                            i - 1
                        } else if cyclic {
                            range.end - 1
                        } else {
                            i
                        }],
                    );
                    let next = Vec3::from_array(
                        m.vertices[if i + 1 < range.end {
                            i + 1
                        } else if cyclic {
                            range.start
                        } else {
                            i
                        }],
                    );
                    let prev=if !cyclic && i==range.start && range.len()>1 {p*2.-next}else{prev};
                    let next=if !cyclic && i+1==range.end && range.len()>1 {p*2.-prev}else{next};
                    let neighbor = if right { next } else { prev };
                    let old = Vec3::from_array(positions[i].map(f64::from));
                    let value = if id.ends_with("Positions") {
                        types[i] = 0;
                        vector("Position").unwrap_or(old) + vector("Offset").unwrap_or(Vec3::ZERO)
                    } else {
                        types[i] = mode;
                        match mode {
                            1 => {
                                auto_handle(p,prev,next,right,old)
                            }
                            2 => p + (neighbor - p) / 3.,
                            3 => {
                                let opposite = Vec3::from_array(other_handles[i].map(f64::from));
                                p + (p - opposite).normalize() * old.distance(p)
                            }
                            _ => old,
                        }
                    };
                    positions[i] = value.to_array().map(|x| x as f32);
                }
            }
            put(&mut m, kind, "POINT", A::Int(types));
            put(&mut m, side, "POINT", A::Vec3(positions));
            put(&mut m, "curve_type", "CURVE", A::Int(vec![1]));
        }
        "GeometryNodeSetCurveNormal" => {
            let normal = vector("Normal")
                .unwrap_or(Vec3::Z)
                .normalize()
                .to_array()
                .map(|x| x as f32);
            put(&mut m, "custom_normal", "POINT", A::Vec3(vec![normal; n]));
        }
        "GeometryNodeDeformCurvesOnSurface" => {
            let rest = mesh("Rest Surface")?;
            let surface = mesh("Surface")?;
            if rest.vertices.len() != surface.vertices.len() {
                return None;
            }
            for (range, _) in ranges(&m) {
                let root = Vec3::from_array(m.vertices[range.start]);
                let delta = surface_delta(root, rest, surface)?;
                for p in &mut m.vertices[range.clone()] {
                    *p = (Vec3::from_array(*p) + delta).to_array();
                }
                for a in &mut m.custom_attributes {
                    if matches!(a.name.as_str(), "handle_left" | "handle_right") {
                        if let A::Vec3(h) = &mut a.values {
                            for p in h.get_mut(range.clone())? {
                                *p = (Vec3::from_array(p.map(f64::from)) + delta)
                                    .to_array()
                                    .map(|x| x as f32);
                            }
                        }
                    }
                }
            }
        }
        "GeometryNodeInterpolateCurves" => {
            let other = mesh("Guide B").or_else(|| mesh("Other"))?;
            if other.vertices.len() != n {
                return None;
            }
            let t = scalar("Factor", 0.5).clamp(0., 1.);
            for (p, q) in m.vertices.iter_mut().zip(&other.vertices) {
                for k in 0..3 {
                    p[k] += t * (q[k] - p[k]);
                }
            }
        }
        _ => return None,
    }
    Some(V::Geometry(m))
}

/// Ordered points separated by missing consecutive edges. An edgeless point list
/// is treated as one control polygon for compatibility with the curve input API.
/// Walk each edge once, splitting splines at branch vertices. Remaining runs are rings.
pub(crate) fn mesh_curves(m: &Mesh) -> Option<Mesh> {
    let mut adj = vec![Vec::new(); m.vertices.len()];
    for (i, &[a, b]) in m.edges.iter().enumerate() {
        if a == b {
            return None;
        }
        adj.get_mut(a as usize)?.push((b as usize, i));
        adj.get_mut(b as usize)?.push((a as usize, i));
    }
    let mut used = vec![false; m.edges.len()];
    let mut ids = vec![];
    let mut edges = vec![];
    for rings in [false, true] {
        for (start, list) in adj.iter().enumerate() {
            if (list.len() == 2) != rings {
                continue;
            }
            for &(mut next, mut edge) in list {
                if used[edge] {
                    continue;
                }
                let base = ids.len() as u32;
                ids.push(start);
                loop {
                    used[edge] = true;
                    let end = ids.len() as u32;
                    if next == start && rings {
                        edges.push([end - 1, base]);
                        break;
                    }
                    if ids.len() >= 1_000_000 {
                        return None;
                    }
                    ids.push(next);
                    edges.push([end - 1, end]);
                    if adj[next].len() != 2 {
                        break;
                    }
                    let Some(&pair) = adj[next].iter().find(|p| !used[p.1]) else {
                        break;
                    };
                    (next, edge) = pair;
                }
            }
        }
    }
    let mut out = Mesh::new(
        "MeshCurve",
        ids.iter().map(|&i| m.vertices[i]).collect(),
        vec![],
    );
    out.edges = edges;
    crate::attributes::transfer(m, &mut out, &ids, &[], &[]).ok()?;
    out.custom_attributes.retain(|a| a.domain == "POINT");
    Some(out)
}

pub(crate) fn ranges(m: &Mesh) -> Vec<(std::ops::Range<usize>, bool)> {
    let edges: std::collections::BTreeSet<_> =
        m.edges.iter().map(|&[a, b]| (a.min(b), a.max(b))).collect();
    let mut start = 0;
    let mut runs = Vec::new();
    for end in 1..=m.vertices.len() {
        if end == m.vertices.len()
            || (!edges.is_empty() && !edges.contains(&(end as u32 - 1, end as u32)))
        {
            let cyclic = end - start >= 3 && edges.contains(&(start as u32, end as u32 - 1));
            runs.push((start..end, cyclic));
            start = end;
        }
    }
    runs
}

// Nearest point on each rest triangle, including projections onto its edges.
// Apply the same barycentric weights to the deformed triangle.
fn surface_delta(root: Vec3, rest: &Mesh, target: &Mesh) -> Option<Vec3> {
    let mut best = f64::INFINITY;
    let mut result = None;
    let mut test = |ix: [usize; 3], w: [f64; 3]| {
        let at = |mesh: &Mesh| {
            (0..3).fold(Vec3::ZERO, |p, k| {
                p + Vec3::from_array(mesh.vertices[ix[k]]) * w[k]
            })
        };
        let q = at(rest);
        let distance = root.distance(q);
        if distance < best {
            best = distance;
            result = Some(at(target) - q);
        }
    };
    if rest.faces.is_empty() {
        for i in 0..rest.vertices.len() {
            test([i; 3], [1., 0., 0.]);
        }
    }
    for f in &rest.faces {
        for i in 2..f.vertices.len() {
            let ix = [f.vertices[0], f.vertices[i - 1], f.vertices[i]].map(|x| x as usize);
            if ix.iter().any(|&v| v >= rest.vertices.len()) {
                return None;
            }
            let p = ix.map(|k| Vec3::from_array(rest.vertices[k]));
            let (u, v, r) = (p[1] - p[0], p[2] - p[0], root - p[0]);
            let (a, b, c) = (u.dot(u), u.dot(v), v.dot(v));
            let det = a * c - b * b;
            if det > 1e-20 {
                let x = (r.dot(u) * c - r.dot(v) * b) / det;
                let y = (r.dot(v) * a - r.dot(u) * b) / det;
                if x >= 0. && y >= 0. && x + y <= 1. {
                    test(ix, [1. - x - y, x, y]);
                }
            }
            for j in 0..3 {
                let k = (j + 1) % 3;
                let d = p[k] - p[j];
                let t = ((root - p[j]).dot(d) / d.dot(d).max(1e-20)).clamp(0., 1.);
                let mut w = [0.; 3];
                w[j] = 1. - t;
                w[k] = t;
                test(ix, w);
            }
        }
    }
    result
}

fn auto_handle(p:Vec3,prev:Vec3,next:Vec3,right:bool,unchanged:Vec3)->Vec3{
    let a=p-prev;let b=next-p;
    let la=if a.length()==0.{1.}else{a.length()};let lb=if b.length()==0.{1.}else{b.length()};
    let dir=a/la+b/lb;let den=dir.length()*2.5614;
    if den==0.{unchanged}else{p+dir*(if right{lb.min(la*5.)}else{-la.min(lb*5.)}/den)}
}
pub fn evaluate_spline(m: &Mesh) -> Option<Mesh> {
    let runs = ranges(m);
    if runs.len() <= 1 {
        return evaluate_one(m, runs.first().is_some_and(|x| x.1));
    }
    let mut result = Mesh::new(&m.name, vec![], vec![]);
    for (index, (r, cyclic)) in runs.into_iter().enumerate() {
        let mut part = Mesh::new(&m.name, m.vertices[r.clone()].to_vec(), vec![]);
        for a in &m.custom_attributes {
            let values = match &a.values {
                A::Vec3(v) if a.domain == "POINT" => A::Vec3(v.get(r.clone())?.to_vec()),
                A::Float(v) if a.domain == "POINT" => A::Float(v.get(r.clone())?.to_vec()),
                A::Int(v) if a.domain == "CURVE" => {
                    A::Int(vec![*v.get(index).or_else(|| v.first())?])
                }
                _ => continue,
            };
            put(&mut part, &a.name, &a.domain, values);
        }
        let line = evaluate_one(&part, cyclic)?;
        let base = result.vertices.len() as u32;
        if result.vertices.len() + line.vertices.len() > 1_000_000 {
            return None;
        }
        result.vertices.extend(line.vertices);
        result
            .edges
            .extend(line.edges.into_iter().map(|[a, b]| [base + a, base + b]));
    }
    result.recompute_normals();
    Some(result)
}

fn evaluate_one(m: &Mesh, cyclic: bool) -> Option<Mesh> {
    let ty = setting(m, "curve_type", 0);
    let n = m.vertices.len();
    if ty == 0 || n < 2 {
        let mut line = m.clone();
        if line.edges.is_empty() {
            line.edges = (1..n as u32).map(|i| [i - 1, i]).collect();
            if cyclic {
                line.edges.push([n as u32 - 1, 0]);
            }
        }
        return Some(line);
    }
    let resolution = setting(m, "resolution", 12).clamp(1, 1024) as usize;
    if ty==2 {
        return nurbs::evaluate(m,cyclic,setting(m,"nurbs_order",4).clamp(2,6) as usize,resolution,
            setting(m,"nurbs_knots_mode",if cyclic{0}else{1}),attr(m,"nurbs_knots"),attr(m,"nurbs_weight"));
    }
    let spans=if cyclic{n}else{n-1};
    let count = spans.checked_mul(resolution)?;
    if count > 1_000_000 {
        return None;
    }
    let mut out = Vec::with_capacity(count + 1);
    let mut left = handles(m, false);
    let mut right = handles(m, true);
    let htype=|side:&str,i:usize|match attr(m,side){Some(A::Int(t))=>t.get(i).copied().unwrap_or(0),_=>0};
    if ty==1{
        for i in 0..n{
            let p=Vec3::from_array(m.vertices[i]);let last=Vec3::from_array(m.vertices[(i+n-1)%n]);let next=Vec3::from_array(m.vertices[(i+1)%n]);
            let prev=if !cyclic&&i==0{p*2.-next}else{last};let next=if !cyclic&&i+1==n{p*2.-prev}else{next};
            let lt=htype("handle_type_left",i);let rt=htype("handle_type_right",i);
            let mut l=Vec3::from_array(left[i].map(f64::from));let mut r=Vec3::from_array(right[i].map(f64::from));
            l=match lt{1=>auto_handle(p,prev,next,false,l),2=>p+(prev-p)/3.,_=>l};
            r=match rt{1=>auto_handle(p,prev,next,true,r),2=>p+(next-p)/3.,_=>r};
            if lt==3&&rt!=3{l=p+(p-r).normalize()*l.distance(p)}else if rt==3&&lt!=3{r=p+(p-l).normalize()*r.distance(p);}
            left[i]=l.to_array().map(|x|x as f32);right[i]=r.to_array().map(|x|x as f32);
        }
    }
    for span in 0..spans {
      let steps=if ty==1&&htype("handle_type_right",span)==2&&htype("handle_type_left",(span+1)%n)==2{1}else{resolution};
      for j in 0..steps{
        let t = j as f64 / steps as f64;
        if ty == 1 {
            let u = 1. - t;
            out.push(std::array::from_fn(|k| {
                u * u * u * m.vertices[span][k]
                    + 3. * u * u * t * right[span][k] as f64
                    + 3. * u * t * t * left[(span + 1) % n][k] as f64
                    + t * t * t * m.vertices[(span + 1) % n][k]
            }));
        } else if ty == 3 {
            // Uniform Catmull-Rom. Open ends repeat the control point, not
            // an extrapolated handle. A two-point cycle has two eased spans.
            let k0 = if n == 2 { span } else if cyclic { (span + n - 1) % n } else { span.saturating_sub(1) };
            let k1 = span;
            let k2 = (span+1)%n;
            let k3 = if n == 2 { k2 } else if cyclic { (span+2)%n } else { (span+2).min(n-1) };
            let s=1.-t;
            let w=[-t*s*s,2.+t*t*(3.*t-5.),2.+s*s*(3.*s-5.),-s*t*t];
            out.push(std::array::from_fn(|k|0.5*(w[0]*m.vertices[k0][k]+w[1]*m.vertices[k1][k]+w[2]*m.vertices[k2][k]+w[3]*m.vertices[k3][k])));
        } else {
            return None;
        }
    }
    }
    if !cyclic {
        out.push(m.vertices[n - 1]);
    }
    let count=out.len()-usize::from(!cyclic);
    let mut result = Mesh::new(&m.name, out, vec![]);
    result.edges = (0..count as u32)
        .map(|i| [i, (i + 1) % result.vertices.len() as u32])
        .collect();
    Some(result)
}

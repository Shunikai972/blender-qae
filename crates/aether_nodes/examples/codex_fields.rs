//! Read independently specified mesh/catalog workloads as JSON from stdin. No oracle values are inputs.
#![forbid(unsafe_code)]
use aether_geometry::{AttributeValues, CustomAttribute, Face, Mesh};
use aether_nodes::{eval_blender_node, CatalogValue as V};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
#[derive(Deserialize)]
struct Case {
    id: String,
    node: String,
    inputs: BTreeMap<String, V>,
    contexts: Option<Vec<usize>>,
}
#[derive(Deserialize)]
struct Input {
    vertices: Vec<[f64; 3]>,
    edges: Vec<[u32; 2]>,
    faces: Vec<Vec<u32>>,
    attributes: Vec<(String, String, AttributeValues)>,
    cases: Vec<Case>,
    #[serde(default)]
    zones: Vec<ZoneCase>,
    #[serde(default)]
    quads: Vec<Quad>,
    #[serde(default)]
    stress: Vec<Stress>,
    #[serde(default)]
    nested_sims: Vec<NestedSim>,
    #[serde(default)]
    foreach: Vec<ForeachCase>,
    #[serde(default)]
    captures: Vec<CaptureCase>,
    #[serde(default)]
    component: Vec<ComponentCase>,
}
fn raw(v: V) -> Value {
    match v {
        V::Int(i) => json!(i),
        V::Float(f) => json!(f),
        V::Vec3(v) => json!(v),
        V::Bool(b) => json!(b),
        V::InvalidInput(s) => json!({"error":s}),
        _ => panic!("unsupported diagnostic socket"),
    }
}
use aether_nodes::{
    zones::state::{Budget, Result as ZoneResult, State, StateTimeline, Step},
    SocketValue as S,
};
#[derive(Deserialize)]
struct ZoneCase {
    id: String,
    kind: String,
    counts: Vec<usize>,
    initial_i: i64,
    initial_f: f64,
    initial_v: [f64; 3],
    nested: i32,
    fps: u32,
}
fn zone_case(case: &ZoneCase, m: &Mesh) -> Value {
    let initial = vec![
        S::Geometry(m.clone()),
        S::Int(case.initial_i),
        S::Float(case.initial_f),
        S::Vector(case.initial_v),
    ];
    let body = |old: &[S], step: Step, b: &mut Budget| -> ZoneResult<State> {
        let [S::Geometry(m), S::Int(i), S::Float(x), S::Vector(v)] = old else {
            panic!("typed circuit")
        };
        let mut next = m.clone();
        for p in &mut next.vertices {
            for k in 0..3 {
                p[k] = (p[k] as f32 + v[k] as f32) as f64;
            }
        }
        next.recompute_normals();
        next.analytical_source = None;
        let y = (*x as f32 * 0.5 + *i as f32) as f64;
        let inner = b.repeat(vec![S::Float(y)], case.nested, |state, _, _| {
            let S::Float(s) = state[0] else { panic!() };
            Ok(vec![S::Float((s as f32 * 2. + 1.) as f64)])
        })?;
        let S::Float(y) = inner[0] else { panic!() };
        Ok(vec![
            S::Geometry(next),
            S::Int(i + 2),
            S::Float(y),
            S::Vector(
                [v[0] + *i as f64, v[1] + *x, v[2] + step.delta_time].map(|x| (x as f32) as f64),
            ),
        ])
    };
    let snapshot = |s: State| {
        let [S::Geometry(m), S::Int(i), S::Float(x), S::Vector(v)] = &s[..] else {
            panic!()
        };
        json!({"vertices":m.vertices,"i":i,"f":x,"v":v})
    };
    let mut res = vec![];
    if case.kind == "Repeat" {
        for &n in &case.counts {
            res.push(snapshot(
                Budget::default()
                    .repeat(initial.clone(), n as i32, body)
                    .unwrap(),
            ));
        }
    } else {
        let first = body(
            &initial,
            Step {
                iteration: 0,
                delta_time: 0.,
            },
            &mut Budget::default(),
        )
        .unwrap();
        let mut timeline = StateTimeline::new(first, 1. / case.fps as f64, body).unwrap();
        for &n in &case.counts {
            res.push(snapshot(timeline.seek(n - 1).unwrap()));
        }
    }
    if case.nested == 0 {
        use aether_nodes::{NodeKind as K, NodeTree};
        let mut tree = NodeTree::new("coupled zone", "GeometryNodeTree");
        for (id, k) in [
            ("in", K::GroupInput),
            ("out", K::GroupOutput),
            ("offset", K::SetPosition { offset: [0.; 3] }),
            ("two", K::ValueFloat { value: 2. }),
            ("half", K::ValueFloat { value: 0.5 }),
            ("i2", K::MathAdd),
            ("factor", K::MathMultiply),
            ("x2", K::MathAdd),
            (
                "components",
                K::CombineXyz {
                    x: 0.,
                    y: 0.,
                    z: 0.,
                },
            ),
            ("v2", K::VectorMathAdd),
        ] {
            tree.add_node(id, id, k);
        }
        for (a, o, b, i) in [
            ("in", "Geometry", "offset", "Geometry"),
            ("in", "v", "offset", "Offset"),
            ("offset", "Geometry", "out", "Geometry"),
            ("in", "i", "i2", "A"),
            ("two", "Value", "i2", "B"),
            ("i2", "Value", "out", "i"),
            ("half", "Value", "factor", "A"),
            ("in", "f", "factor", "B"),
            ("factor", "Value", "x2", "A"),
            ("in", "i", "x2", "B"),
            ("x2", "Value", "out", "f"),
            ("in", "i", "components", "X"),
            ("in", "f", "components", "Y"),
            ("in", "Delta Time", "components", "Z"),
            ("in", "v", "v2", "A"),
            ("components", "Vector", "v2", "B"),
            ("v2", "Vector", "out", "v"),
        ] {
            tree.link(a, o, b, i);
        }
        let mut p = BTreeMap::from([
            ("Body".into(), V::Body(tree)),
            ("State.Geometry".into(), V::Geometry(m.clone())),
            ("State.i".into(), V::Int(case.initial_i)),
            ("State.f".into(), V::Float(case.initial_f)),
            ("State.v".into(), V::Vec3(case.initial_v)),
            ("Delta Time".into(), V::Float(1. / case.fps as f64)),
        ]);
        let id = format!("GeometryNode{}Output", case.kind);
        for (&n, expected) in case.counts.iter().zip(&res) {
            p.insert(
                if case.kind == "Repeat" {
                    "Iterations"
                } else {
                    "Frames"
                }
                .into(),
                V::Int(n as i64),
            );
            for (name, key) in [("Geometry", "vertices"), ("i", "i"), ("f", "f"), ("v", "v")] {
                p.insert("Output".into(), V::Text(name.into()));
                let v = eval_blender_node(&id, &p).unwrap();
                let value = match v {
                    V::Geometry(m) => json!(m.vertices),
                    other => raw(other),
                };
                assert_eq!(
                    value, expected[key],
                    "serialized catalog circuit disagrees with timeline: {} {n} {name}",
                    case.kind
                );
            }
        }
    }
    json!(res)
}
use aether_nodes::fields::mesh_fields::{self as mf, Domain, Expr, Value as Mv};
#[derive(Deserialize)]
struct ForeachCase {
    id: String,
    domain: String,
}
fn foreach_case(case: &ForeachCase, m: &Mesh) -> Value {
    let domain = Domain::parse(&case.domain).unwrap();
    let field = Expr::Named(format!("{}Float", case.domain));
    let out = mf::foreach::run(
        m,
        domain,
        &Expr::Named(format!("{}Bool", case.domain)),
        &[field],
        &[Mv::Float(0.)],
        |item| {
            let Mv::Float(w) = item.inputs[0] else {
                panic!()
            };
            let mut g = item.element;
            for v in &mut g.vertices {
                *v = [0.5 * v[0] + w as f64, 1.5 * v[1] + 0.25, -v[2]];
            }
            g.recompute_normals();
            g.analytical_source = None;
            Ok(mf::foreach::Outputs {
                main: vec![Mv::Float(w * w + 0.125)],
                generated: g,
            })
        },
    )
    .unwrap();
    let vals: Vec<_> = out.fields[0]
        .values
        .iter()
        .map(|v| match v {
            Mv::Float(x) => *x,
            _ => panic!(),
        })
        .collect();
    let g = &out.generated;
    let a = g
        .custom_attributes
        .iter()
        .find(|a| a.name == "POINTFloat")
        .unwrap();
    let AttributeValues::Float(point) = &a.values else {
        panic!()
    };
    json!({"main":vals,"main_vertices":out.main.vertices,"vertices":g.vertices,"edges":g.edges,"faces":g.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),"point":point})
}
#[derive(Deserialize)]
struct CaptureCase {
    id: String,
    domain: String,
    offset: [f64; 3],
    #[serde(default)]
    separate: bool,
}
fn capture_case(c: &CaptureCase, m: &Mesh) -> Value {
    let d = Domain::parse(&c.domain).unwrap();
    let (mut after, h) = mf::capture(m, d, &Expr::Position).unwrap();
    for p in &mut after.vertices {
        for j in 0..3 {
            p[j] += c.offset[j]
        }
    }
    after.recompute_normals();
    if c.separate {
        let p = BTreeMap::from([
            ("Geometry".into(), V::Geometry(after)),
            ("Selection".into(), V::Text("keep".into())),
        ]);
        let Some(V::Geometry(filtered)) = eval_blender_node("GeometryNodeSeparateGeometry", &p)
        else {
            panic!("Separate Geometry failed")
        };
        after = filtered;
    }
    let ctx = mf::Context::new(&after).unwrap();
    let vecs = |e: &Expr| {
        ctx.evaluate(e, d)
            .unwrap()
            .values
            .into_iter()
            .map(|v| match v {
                Mv::Vector(v) => v,
                _ => panic!(),
            })
            .collect::<Vec<_>>()
    };
    json!({"captured":vecs(&Expr::Captured(h)),"current":vecs(&Expr::Position)})
}
#[derive(Deserialize)]
struct ComponentCase {
    id: String,
    kind: String,
    chains: Vec<Vec<[f64; 3]>>,
    domain: String,
    field: String,
    op: String,
}
fn component_case(c: &ComponentCase) -> Value {
    let positions: Vec<_> = c.chains.iter().flatten().copied().collect();
    let source = if c.kind == "CURVE" {
        let mut m = Mesh::new("poly splines", positions, vec![]);
        let mut base = 0u32;
        for chain in &c.chains {
            for i in 1..chain.len() as u32 {
                m.edges.push([base + i - 1, base + i]);
            }
            base += chain.len() as u32;
        }
        V::Geometry(m)
    } else {
        let n = positions.len();
        V::Instances {
            mesh: Mesh::new("prototype", vec![[0.; 3]], vec![]),
            locations: positions,
            rotations: vec![[0.; 3]; n],
            scales: vec![[1.; 3]; n],
        }
    };
    let p = BTreeMap::from([
        ("Geometry".into(), source),
        ("Domain".into(), V::Text(c.domain.clone())),
        ("Component".into(), V::Text(c.kind.clone())),
        ("Attribute".into(), V::Text(c.field.clone())),
        ("Output".into(), V::Text(c.op.clone())),
    ]);
    raw(eval_blender_node("GeometryNodeAttributeStatistic", &p).unwrap())
}
#[derive(Deserialize)]
struct NestedSim {
    id: String,
    epochs: Vec<[f64; 2]>,
    frames: Vec<usize>,
}
fn nested_sim(c: &NestedSim) -> Value {
    // Separate caches for the two distinct zone identities. Outer lookups replay inner snapshots by absolute frame.
    let amount = std::cell::Cell::new(0.0);
    let inner_body = |s: &[S], _: Step, _: &mut Budget| -> ZoneResult<State> {
        let S::Float(x) = s[0] else { panic!() };
        Ok(vec![S::Float(x + amount.get())])
    };
    let inner = std::cell::RefCell::new(
        StateTimeline::new(vec![S::Float(0.)], 1. / 24., inner_body).unwrap(),
    );
    let outer_body = |s: &[S], step: Step, _: &mut Budget| -> ZoneResult<State> {
        let S::Float(previous) = s[0] else { panic!() };
        let values = inner.borrow_mut().seek(step.iteration + 1)?;
        let S::Float(inside) = values[0] else {
            panic!()
        };
        Ok(vec![S::Float(previous + inside), S::Float(inside)])
    };
    let mut outer =
        StateTimeline::new(vec![S::Float(0.), S::Float(0.)], 1. / 24., outer_body).unwrap();
    let mut result = vec![];
    for &[seed, d] in &c.epochs {
        amount.set(d);
        let x = seed + d;
        inner
            .borrow_mut()
            .replace(vec![S::Float(x)], 1. / 24., inner_body)
            .unwrap();
        outer
            .replace(vec![S::Float(seed + x), S::Float(x)], 1. / 24., outer_body)
            .unwrap();
        let mut epoch = vec![];
        for &f in &c.frames {
            let s = outer.seek(f - 1).unwrap();
            let [S::Float(a), S::Float(b)] = &s[..] else {
                panic!()
            };
            epoch.push(json!([a, b]));
        }
        result.push(epoch)
    }
    json!(result)
}
#[derive(Deserialize)]
struct Stress {
    id: String,
    count: usize,
    seed: u32,
    probes: Vec<usize>,
    outputs: Vec<String>,
}
fn stress_case(c: &Stress) -> Value {
    assert!((1..=100_000).contains(&c.count));
    let mut state = c.seed;
    let mut weights = vec![];
    let mut masks = vec![];
    let mut groups = vec![];
    for _ in 0..c.count {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        weights.push(((state >> 28) as i32 - 8) as f32 / 8.);
        masks.push((state >> 8) % 5 == 0);
        groups.push(((state >> 16) % 37) as i32 - 18);
    }
    let mut m = Mesh::new(
        "measurement",
        (0..c.count).map(|i| [i as f64, 0., 0.]).collect(),
        vec![],
    );
    for (name, values) in [
        ("weights", AttributeValues::Float(weights)),
        ("mask", AttributeValues::Bool(masks)),
        ("groups", AttributeValues::Int(groups)),
    ] {
        m.custom_attributes.push(CustomAttribute {
            name: name.into(),
            domain: "POINT".into(),
            values,
        })
    }
    let ctx = mf::Context::new(&m).unwrap();
    let w = Expr::Named("weights".into());
    let mask = Expr::Named("mask".into());
    let mut output = json!({});
    let ops: Vec<_> = c.outputs.iter().map(String::as_str).collect();
    for (op, val) in ctx.statistics(&w, &mask, Domain::Point, &ops).unwrap() {
        let Mv::Float(v) = val else { panic!() };
        output[op] = json!(v);
    }
    let field = Expr::Accumulate {
        domain: Domain::Point,
        value: Box::new(w),
        group: Box::new(Expr::Named("groups".into())),
        mode: mf::Accumulation::Leading,
    };
    let sums = ctx.evaluate(&field, Domain::Point).unwrap();
    output["Leading"] = json!(c
        .probes
        .iter()
        .map(|&i| match sums.values[i] {
            Mv::Float(v) => v,
            _ => panic!(),
        })
        .collect::<Vec<_>>());
    output
}
#[derive(Deserialize)]
struct Quad {
    id: String,
    points: Vec<[f64; 3]>,
    values: Vec<f32>,
    queries: Vec<[f64; 3]>,
}
fn quad_case(c: &Quad) -> Value {
    let mut m = Mesh::new(
        "source quad",
        c.points.clone(),
        vec![Face {
            vertices: vec![0, 1, 2, 3],
            material_index: 0,
            smooth: false,
        }],
    );
    m.custom_attributes.push(CustomAttribute {
        name: "corners".into(),
        domain: "CORNER".into(),
        values: AttributeValues::Float(c.values.clone()),
    });
    json!(c
        .queries
        .iter()
        .map(|q| {
            let p = BTreeMap::from([
                ("Mesh".into(), V::Geometry(m.clone())),
                ("Sample Position".into(), V::Vec3(*q)),
                ("Value".into(), V::Text("corners".into())),
            ]);
            raw(eval_blender_node("GeometryNodeSampleNearestSurface", &p).unwrap())
        })
        .collect::<Vec<_>>())
}
fn main() {
    let input: Input = serde_json::from_reader(std::io::stdin().lock()).unwrap();
    let mut m = Mesh::new(
        "source",
        input.vertices,
        input
            .faces
            .into_iter()
            .map(|vertices| Face {
                vertices,
                material_index: 0,
                smooth: false,
            })
            .collect(),
    );
    m.edges = input.edges;
    m.custom_attributes = input
        .attributes
        .into_iter()
        .map(|(name, domain, values)| CustomAttribute {
            name,
            domain,
            values,
        })
        .collect();
    let mut output = BTreeMap::new();
    let mut times = BTreeMap::new();
    for case in input.cases {
        let start = std::time::Instant::now();
        let mut p = case.inputs;
        if let Some(V::Int(c)) = p.remove("Target Count") {
            assert!((1..=1000).contains(&c));
            let points = (0..c).map(|k| [k as f64, 0., 0.]).collect();
            p.insert(
                "Context Geometry".into(),
                V::Geometry(Mesh::new("target", points, vec![])),
            );
        }
        let mesh = if matches!(p.remove("Empty"), Some(V::Bool(true))) {
            Mesh::new("empty", vec![], vec![])
        } else {
            m.clone()
        };
        p.insert("Geometry".into(), V::Geometry(mesh));
        let mut call = |i: Option<usize>| {
            if let Some(i) = i {
                p.insert("Context Index".into(), V::Int(i as i64));
            }
            raw(eval_blender_node(&case.node, &p).expect("routed Blender catalog node"))
        };
        let result = if let Some(ctx) = case.contexts {
            Value::Array(ctx.into_iter().map(|i| call(Some(i))).collect())
        } else {
            call(None)
        };
        times.insert(case.id.clone(), start.elapsed().as_secs_f64() * 1000.);
        assert!(output.insert(case.id, result).is_none());
    }
    for c in input.component {
        let start = std::time::Instant::now();
        assert!(output.insert(c.id.clone(), component_case(&c)).is_none());
        times.insert(c.id, start.elapsed().as_secs_f64() * 1000.);
    }
    for c in input.captures {
        let start = std::time::Instant::now();
        assert!(output.insert(c.id.clone(), capture_case(&c, &m)).is_none());
        times.insert(c.id, start.elapsed().as_secs_f64() * 1000.);
    }
    for c in input.foreach {
        let start = std::time::Instant::now();
        assert!(output.insert(c.id.clone(), foreach_case(&c, &m)).is_none());
        times.insert(c.id, start.elapsed().as_secs_f64() * 1000.);
    }
    for c in input.nested_sims {
        let start = std::time::Instant::now();
        assert!(output.insert(c.id.clone(), nested_sim(&c)).is_none());
        times.insert(c.id, start.elapsed().as_secs_f64() * 1000.);
    }
    for c in input.stress {
        let start = std::time::Instant::now();
        assert!(output.insert(c.id.clone(), stress_case(&c)).is_none());
        times.insert(c.id, start.elapsed().as_secs_f64() * 1000.);
    }
    for c in input.quads {
        let start = std::time::Instant::now();
        assert!(output.insert(c.id.clone(), quad_case(&c)).is_none());
        times.insert(c.id, start.elapsed().as_secs_f64() * 1000.);
    }
    for c in input.zones {
        let start = std::time::Instant::now();
        assert!(output.insert(c.id.clone(), zone_case(&c, &m)).is_none());
        times.insert(c.id, start.elapsed().as_secs_f64() * 1000.);
    }
    output.insert("_timing_ms".into(), json!(times));
    println!("{}", serde_json::to_string(&output).unwrap());
}

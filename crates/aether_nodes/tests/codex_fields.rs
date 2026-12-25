#![forbid(unsafe_code)]
#[test]
fn corner_boolean_distinguishes_loose_vertices_and_loose_edge_endpoints() {
    let mut m = mesh();
    m.vertices.push([4., 0., 1.]);
    m.edges.push([1, 3]);
    m.recompute_normals();
    m.custom_attributes.push(CustomAttribute {
        name: "cornermask".into(),
        domain: "CORNER".into(),
        values: A::Bool(vec![true, false, true]),
    });
    assert_eq!(
        Context::new(&m)
            .unwrap()
            .evaluate(&E::Named("cornermask".into()), Point)
            .unwrap()
            .values,
        [Bool(true), Bool(false), Bool(true), Bool(true), Bool(false)]
    );
}
#[test]
fn statistics_honor_sorted_and_unsorted_demand_sets() {
    let mut seed = 54019u32;
    let mut data = vec![];
    for _ in 0..16384 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        if (seed >> 8) % 5 == 0 {
            data.push(((seed >> 28) as i32 - 8) as f32 / 8.)
        }
    }
    assert_eq!(data.len(), 3274);
    let mut m = Mesh::new("order", vec![[0.; 3]; data.len()], vec![]);
    m.custom_attributes.push(CustomAttribute {
        name: "w".into(),
        domain: "POINT".into(),
        values: A::Float(data),
    });
    let ctx = Context::new(&m).unwrap();
    let e = E::Named("w".into());
    let s = E::Constant(Bool(true));
    let only = ctx.statistic(&e, &s, Point, "Variance").unwrap();
    let both = ctx
        .statistics(&e, &s, Point, &["Median", "Variance"])
        .unwrap();
    // Independently observed from the pinned Blender graph. Float32 reduction order matters here.
    assert_eq!(only, Float(0.32378333806991577));
    assert_eq!(both["Variance"], Float(0.32378143072128296));
}
#[test]
fn legacy_quad_surface_position_explicit_output() {
    use aether_nodes::{eval_blender_node, CatalogValue as V};
    let m = Mesh::new(
        "base",
        vec![[0., 0., 0.], [2., 0., 0.], [2., 1., 0.], [0., 1., 0.]],
        vec![Face {
            vertices: vec![0, 1, 2, 3],
            material_index: 0,
            smooth: false,
        }],
    );
    let p = std::collections::BTreeMap::from([
        ("Mesh".into(), V::Geometry(m)),
        ("Sample Position".into(), V::Vec3([0.75, 0.25, 2.])),
        ("Value".into(), V::Text("Position".into())),
        ("Output".into(), V::Text("Value".into())),
    ]);
    assert!(matches!(
        eval_blender_node("GeometryNodeSampleNearestSurface", &p),
        Some(V::Vec3([0.75, 0.25, 0.]))
    ));
}
use aether_nodes::fields::mesh_fields::{capture, foreach};
use aether_nodes::{
    zones::state::{Budget, State, StateTimeline, Step},
    SocketValue as S,
};
#[test]
fn timeline_replace_atomic_seek_and_invalidate() {
    fn counter(s: &[S], t: Step, _: &mut Budget) -> Result<State, aether_core::AetherError> {
        let [S::Float(n), S::Int(i)] = s else {
            panic!()
        };
        Ok(vec![S::Float(n + t.delta_time), S::Int(i + 1)])
    }
    let initial = vec![S::Float(1.), S::Int(3)];
    let mut t = StateTimeline::new(initial, 0.5, counter).unwrap();
    assert!(matches!(
        t.seek(4).unwrap().as_slice(),
        [S::Float(3.), S::Int(7)]
    ));
    assert!(matches!(t.seek(1).unwrap()[0], S::Float(1.5)));
    t.invalidate();
    assert_eq!(t.cached_count(), 0);
    assert!(matches!(t.seek(1).unwrap()[0], S::Float(1.5)));
    assert!(t.replace(vec![], 0.1, counter).is_err());
    assert!(matches!(t.seek(2).unwrap()[0], S::Float(2.)));
    t.replace(vec![S::Float(4.), S::Int(5)], 0.25, counter)
        .unwrap();
    assert_eq!(t.cached_count(), 0);
    assert!(matches!(
        t.seek(2).unwrap().as_slice(),
        [S::Float(4.5), S::Int(7)]
    ));
    assert!(t.seek(usize::MAX).is_err());
}
#[test]
fn reject_bad_zone_body_types_and_counts() {
    let mut b = Budget::default();
    assert!(b
        .repeat(vec![S::Int(1)], 2, |_, _, _| Ok(vec![S::Float(0.)]))
        .is_err());
    assert!(b.repeat(vec![S::Int(1)], 2, |_, _, _| Ok(vec![])).is_err());
    assert!(b
        .repeat(vec![S::Float(f64::NAN)], 0, |_, _, _| unreachable!())
        .is_err());
    assert!(b
        .repeat(vec![S::Bool(false)], 100001, |_, _, _| unreachable!())
        .is_err());
    assert!(matches!(
        b.repeat(vec![S::Int(1)], -4, |_, _, _| unreachable!())
            .unwrap()[0],
        S::Int(1)
    ));
}
#[test]
fn capture_is_opaque_and_scoped() {
    let m = mesh();
    let (m1, a) = capture(&m, Point, &E::Position).unwrap();
    let (m2, b) = capture(&m1, Point, &E::Index).unwrap();
    let c = Context::new(&m2).unwrap();
    assert_eq!(
        c.evaluate(&E::Captured(a.clone()), Point).unwrap().values[1],
        Vector([1., 0., 0.])
    );
    assert_eq!(
        c.evaluate(&E::Captured(b), Point).unwrap().values[1],
        Int(1)
    );
    let name = m1.custom_attributes.last().unwrap().name.clone();
    assert!(c.evaluate(&E::Named(name), Point).is_none());
    assert_eq!(
        Context::new(&m)
            .unwrap()
            .evaluate(&E::Captured(a), Point)
            .unwrap()
            .values,
        vec![Vector([0.; 3]); 4]
    );
}
#[test]
fn rejects_bad_foreach_output_and_unsupported_domains() {
    let m = mesh();
    assert!(foreach::run(
        &m,
        Corner,
        &E::Constant(Bool(false)),
        &[],
        &[],
        |_| unreachable!()
    )
    .is_err());
    assert!(foreach::run(
        &m,
        Point,
        &E::Constant(Bool(true)),
        &[],
        &[Int(0)],
        |item| Ok(foreach::Outputs {
            main: vec![Bool(false)],
            generated: item.element
        })
    )
    .is_err());
}

use aether_geometry::{AttributeValues as A, CustomAttribute, Face, Mesh};
use aether_nodes::fields::mesh_fields::{Accumulation, Context, Domain::*, Expr as E, Value::*};
fn mesh() -> Mesh {
    let mut m = Mesh::new(
        "triangle",
        vec![[0., 0., 0.], [1., 0., 0.], [1., 2., 0.], [4., 5., 6.]],
        vec![Face {
            vertices: vec![0, 1, 2],
            smooth: false,
            material_index: 0,
        }],
    );
    m.custom_attributes.push(CustomAttribute {
        name: "a".into(),
        domain: "POINT".into(),
        values: A::Float(vec![3., 4., 8., 1.]),
    });
    m.custom_attributes.push(CustomAttribute {
        name: "g".into(),
        domain: "POINT".into(),
        values: A::Int(vec![4, -6, 4, -6]),
    });
    m
}
#[test]
fn lazy_branch_and_typed_absence() {
    let m = mesh();
    let c = Context::new(&m).unwrap();
    let choose = E::Switch {
        condition: Box::new(E::Constant(Bool(false))),
        yes: Box::new(E::Named("unresolved".into())),
        no: Box::new(E::Id),
    };
    assert_eq!(
        c.evaluate(&choose, Point).unwrap().values,
        [Int(0), Int(1), Int(2), Int(3)]
    );
    assert_eq!(
        c.evaluate(&E::NamedTyped("none".into(), Vector([1.; 3])), Face)
            .unwrap()
            .values,
        [Vector([0.; 3])]
    );
}
#[test]
fn bad_catalog_circuit_never_becomes_a_translation() {
    use aether_nodes::{eval_blender_node, CatalogValue as V, NodeKind as K, NodeTree};
    use std::collections::BTreeMap;
    let mut t = NodeTree::new("negative", "GeometryNodeTree");
    t.add_node("a", "", K::GroupInput);
    t.add_node("z", "", K::GroupOutput);
    t.link("a", "x", "z", "x");
    let mut p = BTreeMap::from([
        ("State.x".into(), V::Int(5)),
        ("Body".into(), V::Body(t.clone())),
        ("Output".into(), V::Text("x".into())),
    ]);
    let run = |p: &_| eval_blender_node("GeometryNodeRepeatOutput", p).unwrap();
    assert!(matches!(run(&p), V::Int(5)));
    t.link("a", "ghost", "z", "y");
    p.insert("Body".into(), V::Body(t));
    assert!(matches!(run(&p), V::InvalidInput(_)));
}
#[test]
fn grouped_pre_and_post() {
    let m = mesh();
    let c = Context::new(&m).unwrap();
    for (mode, values) in [
        (Accumulation::Leading, [3., 4., 11., 5.]),
        (Accumulation::Trailing, [0., 0., 3., 4.]),
        (Accumulation::Total, [11., 5., 11., 5.]),
    ] {
        let f = E::Accumulate {
            domain: Point,
            value: Box::new(E::Named("a".into())),
            group: Box::new(E::Named("g".into())),
            mode,
        };
        assert_eq!(c.evaluate(&f, Point).unwrap().values, values.map(Float));
    }
}
#[test]
fn fail_closed_malformed_mesh_attribute_and_depth() {
    let mut m = mesh();
    m.edges.push([3, 5]);
    assert!(Context::new(&m).is_none());
    m.edges.pop();
    m.custom_attributes[0].values = A::Float(vec![4.]);
    let c = Context::new(&m).unwrap();
    assert!(c.evaluate(&E::Named("a".into()), Face).is_none());
    let mut x = E::Index;
    for _ in 0..55 {
        x = E::On(Point, Box::new(x));
    }
    assert!(c.evaluate(&x, Point).is_none());
    assert!(c
        .statistic(&E::Position, &E::Constant(Int(1)), Point, "Mean")
        .is_none());
}
#[test]
fn domain_then_sample_is_not_sample_then_domain() {
    let m = mesh();
    let c = Context::new(&m).unwrap();
    let mut idx = E::At {
        domain: Face,
        value: Box::new(E::Position),
        index: Box::new(E::Constant(Int(-1))),
        clamp: false,
    };
    assert_eq!(
        c.evaluate(&idx, Corner).unwrap().values,
        vec![Vector([0.; 3]); 3]
    );
    if let E::At { clamp, .. } = &mut idx {
        *clamp = true;
    }
    assert_eq!(
        c.evaluate(&idx, Corner).unwrap().values,
        vec![Vector([2. / 3., 2. / 3., 0.]); 3]
    );
    assert_eq!(
        c.evaluate(&E::On(Face, Box::new(E::Constant(Float(6.)))), Point)
            .unwrap()
            .values,
        vec![Float(6.), Float(6.), Float(6.), Float(0.)]
    );
}

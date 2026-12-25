#![forbid(unsafe_code)]
use aether_geometry::Mesh;
use aether_nodes::{eval_blender_node, evaluate_spline, CatalogValue as V};

fn main() {
    let initial = V::Geometry(Mesh::new("C", vec![[0.; 3], [1., 0., 0.]], vec![]));
    let mut curve = initial.clone();
    for (id, key, value) in [
        (
            "GeometryNodeSetCurveHandlePositions",
            "Position",
            V::Vec3([0., 2., 0.]),
        ),
        ("GeometryNodeSetSplineResolution", "Resolution", V::Int(4)),
    ] {
        curve = eval_blender_node(
            id,
            &[
                ("Curve".into(), curve),
                (key.into(), value),
                ("Index".into(), V::Int(0)),
            ]
            .into(),
        )
        .unwrap();
    }
    let V::Geometry(c) = curve else { panic!() };
    let repeat = eval_blender_node(
        "GeometryNodeRepeatOutput",
        &[
            ("Geometry".into(), initial),
            ("Iterations".into(), V::Int(3)),
            ("Offset".into(), V::Vec3([1., 2., 0.])),
        ]
        .into(),
    )
    .unwrap();
    let V::Geometry(m) = repeat else { panic!() };
    println!(
        "{}",
        serde_json::json!([evaluate_spline(&c).unwrap().vertices, m.vertices])
    );
}

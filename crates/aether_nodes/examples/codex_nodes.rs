#![forbid(unsafe_code)]
use aether_geometry::{AttributeValues as A, CustomAttribute, Face, Mesh};
use aether_nodes::{eval_blender_node, CatalogValue as V};
use serde_json::{json, Value};

fn eval(id: &str, p: Vec<(&str, V)>) -> V {
    eval_blender_node(
        &format!("GeometryNode{id}"),
        &p.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
    )
    .unwrap_or_else(|| panic!("{id}"))
}
fn geo(v: V) -> Mesh {
    let V::Geometry(m) = v else { panic!("{v:?}") };
    m
}
fn data(m: &Mesh) -> Value {
    json!({"p":m.vertices,"edges":m.edges,"faces":m.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>()})
}
fn text(s: &str) -> V {
    V::Text(s.to_owned())
}
fn main() {
    let mut out = json!({});
    let plane = Mesh::new(
        "base",
        vec![[0., 0., 0.], [2., 0., 0.], [2., 1., 0.], [0., 1., 0.]],
        vec![Face {
            vertices: vec![0, 1, 2, 3],
            material_index: 0,
            smooth: false,
        }],
    );
    let q = V::Vec3([0.75, 0.25, 2.]);
    let base = V::Geometry(plane.clone());
    let mut stats = plane.clone();
    stats.custom_attributes.push(CustomAttribute {
        name: "weight".into(),
        domain: "POINT".into(),
        values: A::Float(vec![1., -2., 4., 8.]),
    });
    for (id, keys, params) in [
        (
            "Proximity",
            vec!["Position", "Distance", "Is Valid"],
            vec![("Geometry", base.clone()), ("Sample Position", q.clone())],
        ),
        (
            "Raycast",
            vec!["Is Hit", "Hit Position", "Hit Distance", "Hit Normal"],
            vec![
                ("Target Geometry", base.clone()),
                ("Source Position", q.clone()),
                ("Ray Direction", V::Vec3([0., 0., -1.])),
            ],
        ),
        (
            "SampleNearestSurface",
            vec!["Value"],
            vec![
                ("Mesh", base.clone()),
                ("Sample Position", q),
                ("Value", text("Position")),
            ],
        ),
        (
            "AttributeStatistic",
            vec![
                "Mean",
                "Median",
                "Sum",
                "Min",
                "Max",
                "Range",
                "Standard Deviation",
                "Variance",
            ],
            vec![
                ("Geometry", V::Geometry(stats)),
                ("Attribute", text("weight")),
            ],
        ),
    ] {
        let mut fields = json!({});
        for key in keys {
            let mut params = params.clone();
            params.push(("Output", text(key)));
            fields[key] = match eval(id, params) {
                V::Vec3(x) => json!(x),
                V::Float(x) => json!(x),
                V::Bool(x) => json!(x),
                _ => panic!(),
            };
        }
        out[id] = fields;
    }
    let cap = geo(eval(
        "CaptureAttribute",
        vec![("Geometry", base.clone()), ("Value", text("Index"))],
    ));
    let A::Int(ref values) = cap.custom_attributes[0].values else {
        panic!()
    };
    out["CaptureAttribute"] = json!(values);
    let mut selected = plane.clone();
    selected.custom_attributes.push(CustomAttribute {
        name: "mask".into(),
        domain: "POINT".into(),
        values: A::Bool(vec![true, false, false, true]),
    });
    let mut shifted = plane.clone();
    for p in &mut shifted.vertices {
        p[2] += 3.;
    }
    let mut cube2 = Mesh::create_box("b", [2.; 3]);
    for p in &mut cube2.vertices {
        p[0] += 1.;
    }
    let cube = V::Geometry(Mesh::create_box("a", [2.; 3]));
    let mut line = Mesh::new(
        "line",
        vec![[0., 0., 0.], [0., 0., 1.], [0., 0., 2.]],
        vec![],
    );
    line.edges = vec![[0, 1], [1, 2]];
    let line = V::Geometry(line);
    for (id, params) in [
        (
            "SeparateGeometry",
            vec![
                ("Geometry", V::Geometry(selected)),
                ("Selection", text("mask")),
                ("Inverted", V::Bool(true)),
            ],
        ),
        (
            "JoinGeometry",
            vec![
                ("Geometry", base.clone()),
                ("Geometry_001", V::Geometry(shifted)),
            ],
        ),
        ("Triangulate", vec![("Mesh", base.clone())]),
        (
            "SubdivisionSurface",
            vec![("Mesh", cube.clone()), ("Limit Surface", V::Bool(false))],
        ),
        (
            "MeshBoolean",
            vec![
                ("Mesh 1", cube),
                ("Mesh 2", V::Geometry(cube2)),
                ("Operation", text("INTERSECT")),
            ],
        ),
        ("MeshToCurve", vec![("Mesh", line.clone())]),
        (
            "CurveToMesh",
            vec![
                ("Curve", line.clone()),
                ("Profile Sides", V::Int(4)),
                ("Radius", V::Float(0.25)),
            ],
        ),
        ("CurveToPoints", vec![("Curve", line)]),
        (
            "DistributePointsOnFaces",
            vec![
                ("Mesh", base.clone()),
                ("Density", V::Float(4.5)),
                ("Seed", V::Int(7)),
            ],
        ),
        (
            "DistributePointsInVolume",
            vec![
                (
                    "Volume",
                    V::Grid {
                        dims: [3; 3],
                        voxel_size: 1.,
                        origin: [-1.5; 3],
                        values: vec![1.; 27],
                    },
                ),
                ("Spacing", V::Vec3([1.; 3])),
            ],
        ),
        (
            "ForeachGeometryElementOutput",
            vec![
                ("Geometry", base.clone()),
                ("Offset", V::Vec3([0., 0., 0.25])),
            ],
        ),
    ] {
        let m = geo(eval(id, params));
        out[id] = data(&m);
        if id == "MeshToCurve" {
            out[id]["curves"] = json!(aether_nodes::spline_count(&m));
        }
    }
    for id in ["Repeat", "Simulation"] {
        let state = eval(
            &format!("{id}Input"),
            vec![
                ("Geometry", base.clone()),
                ("Iterations", V::Int(3)),
                ("Frames", V::Int(3)),
                ("Velocity", V::Vec3([0., 0., 6.])),
            ],
        );
        let m = geo(eval(
            &format!("{id}Output"),
            vec![("State", state), ("Offset", V::Vec3([0., 0., 0.25]))],
        ));
        out[id] = data(&m);
    }
    for (id, ty) in [("Bezier", 1), ("NURBS", 2)] {
        let mut m = Mesh::new(
            "curve",
            vec![[0., 0., 0.], [1., 2., 0.], [3., 0., 0.]],
            vec![],
        );
        for (name, domain, values) in [
            ("curve_type", "CURVE", A::Int(vec![ty])),
            ("nurbs_order", "CURVE", A::Int(vec![3])),
            ("resolution", "CURVE", A::Int(vec![6])),
            ("nurbs_weight", "POINT", A::Float(vec![1., 2., 1.])),
            (
                "handle_left",
                "POINT",
                A::Vec3(vec![[-1., 0., 0.], [0.5, 2., 0.], [2., 1., 0.]]),
            ),
            (
                "handle_right",
                "POINT",
                A::Vec3(vec![[1., 0., 0.], [1.5, 2., 0.], [4., 0., 0.]]),
            ),
        ] {
            m.custom_attributes.push(CustomAttribute {
                name: name.into(),
                domain: domain.into(),
                values,
            });
        }
        out[id] = data(&geo(eval("CurveToPoints", vec![("Curve", V::Geometry(m))])));
    }
    println!("{out}");
}

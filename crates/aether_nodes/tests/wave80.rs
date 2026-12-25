#![forbid(unsafe_code)]
use aether_geometry::{AttributeValues, Mesh};
use aether_nodes::{eval_blender_node, evaluate_spline, CatalogValue as V};
fn node(id: &str, args: &[(&str, V)]) -> V {
    let inputs = args.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    eval_blender_node(&format!("GeometryNode{id}"), &inputs).unwrap()
}
fn geometry(value: V) -> Mesh {
    let V::Geometry(m) = value else {
        panic!("expected geometry, got {value:?}")
    };
    m
}
fn line() -> V {
    V::Geometry(Mesh::new("line", vec![[0.; 3], [1., 0., 0.]], vec![]))
}

#[test]
fn simulation_retains_velocity_between_calls() {
    let init = node(
        "SimulationInput",
        &[
            ("Geometry", line()),
            ("Frames", V::Int(2)),
            ("Velocity", V::Vec3([1., 0., 0.])),
        ],
    );
    let run = |s| {
        node(
            "SimulationOutput",
            &[
                ("State", s),
                ("Delta Time", V::Float(0.5)),
                ("Acceleration", V::Vec3([0., 0., -4.])),
            ],
        )
    };
    let a = run(init);
    assert_eq!(geometry(a.clone()).vertices[0], [1., 0., -3.]);
    assert_eq!(geometry(run(a)).vertices[1], [2.5, 0., -6.]);
}
#[test]
fn repeat_bounds_and_accumulation() {
    for (n, x) in [(0, 1.), (3, 15.)] {
        let init = node("RepeatInput", &[("Geometry", line()), ("Iterations", V::Int(n))]);
        let m = geometry(node(
            "RepeatOutput",
            &[
                ("State", init),
                ("Scale", V::Float(2.)),
                ("Offset", V::Vec3([1., 0., 0.])),
            ],
        ));
        assert_eq!(m.vertices[1], [x, 0., 0.]);
    }
    assert!(matches!(
        node(
            "RepeatInput",
            &[("Geometry", line()), ("Iterations", V::Int(i64::MAX))]
        ),
        V::InvalidInput(_)
    ));
}
#[test]
fn foreach_selects_and_maps_points_in_order() {
    let id = "ForeachGeometryElement";
    assert!(matches!(
        node(
            &format!("{id}Input"),
            &[("Geometry", line()), ("Index", V::Int(1))]
        ),
        V::Vec3([1., 0., 0.])
    ));
    let m = geometry(node(
        &format!("{id}Output"),
        &[("Geometry", line()), ("Index Offset", V::Vec3([0., 3., 1.]))],
    ));
    assert_eq!(m.vertices, [[0.; 3], [1., 3., 1.]]);
}
#[test]
fn rational_quadratic_and_normal() {
    let m = Mesh::new("Arc", vec![[1., 0., 0.], [1., 1., 0.], [0., 1., 0.]], vec![]);
    let v = node(
        "SetNURBSOrder",
        &[("Curve", V::Geometry(m)), ("Order", V::Int(3))],
    );
    let v = node(
        "SetNURBSWeight",
        &[
            ("Curve", v),
            ("Weight", V::Float(0.5_f64.sqrt())),
            ("Index", V::Int(1)),
        ],
    );
    let m = geometry(node(
        "SetCurveNormal",
        &[("Curve", v), ("Normal", V::Vec3([0., 3., 0.]))],
    ));
    assert!(
        matches!(&m.custom_attributes.last().unwrap().values,AttributeValues::Vec3(v) if v==&vec![[0.,1.,0.];3])
    );
    let p = evaluate_spline(&m).unwrap().vertices[6];
    for x in &p[..2] {
        assert!((x - 0.5_f64.sqrt()).abs() < 1e-6);
    }
}
#[test]
fn handles_and_resolution_change_length() {
    let v = node(
        "CurveSetHandles",
        &[("Curve", line()), ("Type", V::Text("VECTOR".into()))],
    );
    let V::Vec3(h) = node("InputCurveHandlePositions", &[("Curve", v.clone())]) else {
        panic!()
    };
    assert!((h[0] - 1. / 3.).abs() < 1e-6);
    let v = node(
        "SetCurveHandlePositions",
        &[
            ("Curve", v),
            ("Index", V::Int(0)),
            ("Position", V::Vec3([0., 2., 0.])),
        ],
    );
    let v = node("SetSplineResolution", &[("Curve", v), ("Resolution", V::Int(2))]);
    assert_eq!(
        evaluate_spline(&geometry(v.clone())).unwrap().vertices,
        [[0.; 3], [0.5, 0.75, 0.], [1., 0., 0.]]
    );
    assert!(matches!(node("CurveLength",&[("Curve",v)]),V::Float(l) if (l-3.25_f64.sqrt()).abs()<1e-8));
}
#[test]
fn surface_translation_and_guide_blend() {
    let other = V::Geometry(Mesh::new("moved", vec![[0., 0., 3.], [1., 0., 3.]], vec![]));
    let v = node(
        "DeformCurvesOnSurface",
        &[("Curves", line()), ("Rest Surface", line()), ("Surface", other)],
    );
    assert_eq!(geometry(v.clone()).vertices[1], [1., 0., 3.]);
    let m = geometry(node(
        "InterpolateCurves",
        &[
            ("Guide Curves", line()),
            ("Guide B", v),
            ("Factor", V::Float(0.25)),
        ],
    ));
    assert_eq!(m.vertices[0], [0., 0., 0.75]);
}
#[test]
fn inline_importers_parse_data_only() {
    let cube = Mesh::create_box("Cube", [2.; 3]);
    for (id, data, faces) in [
        ("OBJ", V::Text(aether_io::export_obj_string(&cube)), 6),
        ("PLY", V::Text(aether_io::export_ply_ascii(&cube)), 6),
        ("STL", V::Bytes(aether_io::export_stl_binary(&cube)), 12),
    ] {
        let m = geometry(node(&format!("Import{id}"), &[("Data", data)]));
        assert_eq!(m.faces.len(), faces);
        assert!((m.signed_volume().abs() - 8.).abs() < 1e-6);
    }
    let stl="solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t";
    let tri = geometry(node("ImportSTL", &[("Data", V::Text(stl.into()))]));
    assert_eq!(tri.faces[0].vertices, [0, 1, 2]);
    let csv = geometry(node("ImportCSV", &[("Data", V::Text("z,x,y,w\n3,1,2,7".into()))]));
    assert_eq!(csv.vertices, [[1., 2., 3.]]);
    assert!(matches!(&csv.custom_attributes[0].values,AttributeValues::Float(v) if v==&[7.]));
    for id in ["OBJ", "CSV", "PLY", "STL"] {
        assert!(matches!(
            node(
                &format!("Import{id}"),
                &[("Data", V::Text("Cargo.toml".into())), ("Geometry", line())]
            ),
            V::InvalidInput(_)
        ));
    }
}
#[test]
fn drawing_color_and_disconnected_strokes() {
    let d = node(
        "CurvesToGreasePencil",
        &[("Curves", line()), ("Frame", V::Int(6))],
    );
    let d = node("MergeLayers", &[("Grease Pencil", d.clone()), ("Other", d)]);
    let d = node(
        "SetGreasePencilColor",
        &[("Grease Pencil", d), ("Color", V::Color([1., 0., 0., 1.]))],
    );
    let d = node(
        "SetGreasePencilSoftness",
        &[("Grease Pencil", d), ("Softness", V::Float(0.4))],
    );
    let d = node(
        "SetGreasePencilDepth",
        &[("Grease Pencil", d), ("Depth 3D", V::Bool(true))],
    );
    assert!(
        matches!(&d,V::Drawing{drawing,depth_3d:true,softness} if drawing.frame==6 && softness==&[0.4,0.4])
    );
    let m = geometry(node("GreasePencilToCurves", &[("Grease Pencil", d)]));
    assert_eq!(m.edges, [[0, 1], [2, 3]]);
    assert_eq!(m.vertex_colors["Color"], vec![[1., 0., 0., 1.]; 4]);
}

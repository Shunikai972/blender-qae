#![forbid(unsafe_code)]
use aether_geometry::{Face, Mesh};
use aether_nodes::{eval_blender_node, zones, CatalogValue as V};
fn node(id: &str, args: &[(&str, V)]) -> V {
    eval_blender_node(
        &format!("GeometryNode{id}"),
        &args.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
    )
    .unwrap()
}
fn geo(v: V) -> Mesh {
    let V::Geometry(m) = v else { panic!("{v:?}") };
    m
}
fn graph() -> aether_nodes::NodeTree {
    use aether_nodes::{NodeKind as K, NodeTree};
    let mut t = NodeTree::new("Indexed", "GeometryNodeTree");
    t.add_node("in", "", K::GroupInput);
    t.add_node("v", "", K::CombineXyz { x: 0., y: 0., z: 0. });
    t.add_node("move", "", K::SetPosition { offset: [0.; 3] });
    t.add_node("out", "", K::GroupOutput);
    t.link("in", "Iteration", "v", "X");
    t.link("in", "Geometry", "move", "Geometry");
    t.link("v", "Vector", "move", "Offset");
    t.link("move", "Geometry", "out", "Geometry");
    t
}
fn line() -> Mesh {
    Mesh::new("line", vec![[0.; 3], [1., 0., 0.]], vec![])
}
#[test]
fn rewind_cycle_and_budget() {
    let mut time = zones::Timeline::new(graph(), line(), 0.25).unwrap();
    for (f, x) in [(4, 6.), (2, 1.), (4, 6.), (0, 0.)] {
        assert_eq!(time.seek(f).unwrap().vertices[0], [x, 0., 0.]);
    }
    assert!(time.seek(10001).is_err());
    let mut t = graph();
    t.link("out", "Geometry", "move", "Geometry");
    assert!(zones::Timeline::new(t, line(), 1.).is_err());
    let m = geo(node(
        "SimulationOutput",
        &[
            ("Body", V::Body(graph())),
            ("Geometry", V::Geometry(line())),
            ("Frames", V::Int(5)),
        ],
    ));
    assert_eq!(m.vertices[1], [11., 0., 0.]);
}
#[test]
fn foreach_faces_preserves_material_and_splits_shared_corners() {
    let mut cube = Mesh::create_box("box", [2.; 3]);
    cube.faces[2].material_index = 4;
    let m = geo(node(
        "ForeachGeometryElementOutput",
        &[
            ("Geometry", V::Geometry(cube.clone())),
            ("Domain", V::Text("FACE".into())),
            ("Body", V::Body(graph())),
        ],
    ));
    assert_eq!(m.vertices.len(), 24);
    assert_eq!(m.faces[2].material_index, 4);
    assert_eq!(
        m.vertices[8][0],
        cube.vertices[cube.faces[2].vertices[0] as usize][0] + 2.
    );
}
#[test]
fn two_splines_and_periodic_knots() {
    let mut m = Mesh::new(
        "curves",
        vec![
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            [10., 0., 0.],
            [13., 0., 0.],
        ],
        vec![],
    );
    m.edges = vec![[0, 1], [1, 2], [2, 3], [3, 0], [4, 5]];
    let out = geo(node(
        "ResampleCurve",
        &[("Curve", V::Geometry(m.clone())), ("Count", V::Int(4))],
    ));
    assert_eq!(out.vertices[5], [11., 0., 0.]);
    assert_eq!(&out.vertices[..4], &m.vertices[..4]);
    assert!(out.edges.contains(&[3, 0]) && !out.edges.contains(&[3, 4]));
    let controls = geo(node(
        "SetNURBSOrder",
        &[("Curve", V::Geometry(m)), ("Order", V::Int(3))],
    ));
    let samples = aether_nodes::evaluate_spline(&controls).unwrap();
    assert_eq!(samples.vertices[0], [0.5, 0., 0.]);
    assert!(samples.edges.contains(&[47, 0]));
}
#[test]
fn barycentric_attachment_translates_strand() {
    let rest = Mesh::new(
        "tri",
        vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]],
        vec![Face {
            vertices: vec![0, 1, 2],
            smooth: false,
            material_index: 0,
        }],
    );
    let mut target = rest.clone();
    target.vertices[2][2] = 4.;
    let strand = Mesh::new("strand", vec![[0.25, 0.5, 0.], [0.25, 0.5, 2.]], vec![]);
    let m = geo(node(
        "DeformCurvesOnSurface",
        &[
            ("Rest Surface", V::Geometry(rest)),
            ("Surface", V::Geometry(target)),
            ("Curves", V::Geometry(strand)),
        ],
    ));
    assert_eq!(m.vertices, [[0.25, 0.5, 2.], [0.25, 0.5, 4.]]);
}
#[test]
fn grease_keys_hold_and_merge_without_linking() {
    let layer = V::Text("Ink".into());
    let other = V::Text("Paint".into());
    let a = node(
        "CurvesToGreasePencil",
        &[("Layer", layer.clone()), ("Curve", V::Geometry(line()))],
    );
    let b = node(
        "CurvesToGreasePencil",
        &[
            ("Layers", a),
            ("Layer", other.clone()),
            ("Curve", V::Geometry(line())),
        ],
    );
    let c = node(
        "SetGreasePencilSoftness",
        &[
            ("Grease Pencil", b),
            ("Layer", layer.clone()),
            ("Frame", V::Int(4)),
            ("Softness", V::Float(0.75)),
        ],
    );
    let V::Layers(keys) = &c else { panic!() };
    assert_eq!(keys["Ink"][&1].softness, [0.]);
    assert_eq!(keys["Ink"][&4].softness, [0.75]);
    assert_eq!(keys["Paint"].len(), 1);
    let combined = node(
        "MergeLayers",
        &[
            ("Layers", c),
            ("Layer", layer.clone()),
            ("Frame", V::Int(6)),
            ("Other Layer", other),
        ],
    );
    let m = geo(node(
        "GreasePencilToCurves",
        &[("Layers", combined), ("Layer", layer), ("Frame", V::Int(8))],
    ));
    assert_eq!(m.edges, [[0, 1], [2, 3]]);
}
#[test]
fn bounded_vdb_inline_raw_zip_and_malformed() {
    let mut leaf = [0.; 512];
    leaf[64 + 16 + 3] = 0.75;
    let leaves = [([0, 0, 0], leaf), ([16, 0, 0], leaf)];
    for write in [
        aether_io::openvdb::write_vdb_zip,
        aether_io::write_vdb_multi_leaf_float_grid,
    ] {
        let mut bytes = write("density", 0.5, &leaves, 0.);
        let V::Grid {
            dims, values, origin, ..
        } = node("ImportVDB", &[("Data", V::Bytes(bytes.clone()))])
        else {
            panic!()
        };
        assert_eq!(dims, [136, 8, 8]);
        assert_eq!(origin, [-0.25; 3]);
        assert_eq!(values[129 + 136 * (2 + 8 * 3)], 0.75);
        assert_eq!(values.iter().sum::<f64>(), 1.5);
        bytes.pop();
        assert!(matches!(
            node("ImportVDB", &[("Data", V::Bytes(bytes))]),
            V::InvalidInput(_)
        ));
    }
}

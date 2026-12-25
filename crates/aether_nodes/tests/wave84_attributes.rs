#![forbid(unsafe_code)]
use aether_geometry::{AttributeValues as A, CustomAttribute, Mesh, UvLayer};
use aether_nodes::{
    zones::{foreach, Timeline},
    NodeKind as K, NodeTree,
};

fn cube() -> Mesh {
    let mut m = Mesh::create_box("Cube", [2.; 3]);
    m.uv_layers = vec![UvLayer {
        name: "seams".into(),
        face_corner_uvs: (0..6)
            .map(|i| (0..4).map(|j| [i as f32, j as f32]).collect())
            .collect(),
    }];
    m.custom_attributes = vec![
        CustomAttribute {
            name: "src".into(),
            domain: "CORNER".into(),
            values: A::Int((0..24).collect()),
        },
        CustomAttribute {
            name: "weight".into(),
            domain: "POINT".into(),
            values: A::Float((0..8).map(|x| x as f32).collect()),
        },
        CustomAttribute {
            name: "pick".into(),
            domain: "FACE".into(),
            values: A::Bool(vec![true, false, true, false, true, false]),
        },
        CustomAttribute {
            name: "edge".into(),
            domain: "EDGE".into(),
            values: A::Vec3(vec![[1.; 3]; 12]),
        },
    ];
    m
}
fn body(kind: K, socket: &str) -> NodeTree {
    let mut t = NodeTree::new("zone", "GeometryNodeTree");
    t.add_node("in", "", K::GroupInput);
    t.add_node("op", "", kind);
    t.add_node("out", "", K::GroupOutput);
    t.link("in", "Geometry", "op", socket);
    t.link("op", socket, "out", "Geometry");
    t
}

#[test]
fn split_and_triangulate_preserves_domains() {
    let m = cube();
    let out = foreach(&body(K::Triangulate, "Mesh"), &m, true).unwrap();
    assert_eq!(
        (out.vertices.len(), out.faces.len(), out.edges.len()),
        (24, 12, 30)
    );
    assert_eq!(
        out.uv_layers[0].face_corner_uvs[3],
        [[1., 0.], [1., 2.], [1., 3.]]
    );
    let A::Int(c) = &out.custom_attributes[0].values else {
        panic!()
    };
    assert_eq!(c[6..12], [4, 5, 6, 4, 6, 7]);
    let A::Float(v) = &out.custom_attributes[1].values else {
        panic!()
    };
    assert_eq!(v[4], m.faces[1].vertices[0] as f32);
    let A::Bool(f) = &out.custom_attributes[2].values else {
        panic!()
    };
    assert_eq!(f[..4], [true, true, false, false]);
    let A::Vec3(e) = &out.custom_attributes[3].values else {
        panic!()
    };
    assert_eq!(e.iter().filter(|v| **v == [0.; 3]).count(), 6);
}

#[test]
fn timeline_topology_changes_and_rewinds() {
    let mut t = Timeline::new(
        body(
            K::DeleteGeometry {
                z_min: Some(0.),
                z_max: None,
            },
            "Geometry",
        ),
        cube(),
        1.,
    )
    .unwrap();
    let top = t.seek(3).unwrap();
    assert_eq!(
        (
            top.vertices.len(),
            top.faces.len(),
            top.uv_layers[0].face_corner_uvs.len()
        ),
        (4, 1, 1)
    );
    assert_eq!(t.seek(0).unwrap().faces.len(), 6);
    let mut t = Timeline::new(body(K::Triangulate, "Mesh"), cube(), 1.).unwrap();
    assert_eq!(t.seek(5).unwrap().faces.len(), 12);
    assert_eq!(t.seek(0).unwrap().faces.len(), 6);
}
#[test]
fn reversal_keeps_uv_seams_and_rejects_missing_corners() {
    let mut m = cube();
    let graph = body(K::FlipFaces, "Mesh");
    let out = foreach(&graph, &m, true).unwrap();
    assert_eq!(out.uv_layers[0].face_corner_uvs[5][0], [5., 3.]);
    let A::Int(c) = &out.custom_attributes[0].values else {
        panic!()
    };
    assert_eq!(c[20..], [23, 22, 21, 20]);
    m.uv_layers[0].face_corner_uvs[0].pop();
    assert!(foreach(&graph, &m, true).is_err());
}

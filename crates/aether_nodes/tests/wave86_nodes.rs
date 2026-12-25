#![forbid(unsafe_code)]
use aether_geometry::{Mesh};
use aether_nodes::{eval_blender_node, wave86::parallel_transport_frames, zones::Timeline, CatalogValue as V, NodeKind, NodeTree};
use std::collections::BTreeMap;

#[test]
fn wave86_group_bake_viewer_warning_bundles_and_bishop_frames() {
    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    // Recursive NodeGroup body
    let mut tree = NodeTree::new("Shift", "GeometryNodeTree");
    tree.add_node("in", "Input", NodeKind::GroupInput);
    tree.add_node("mv", "Move", NodeKind::SetPosition { offset: [1.0, 2.0, 3.0] });
    tree.add_node("out", "Output", NodeKind::GroupOutput);
    tree.link("in", "Geometry", "mv", "Geometry");
    tree.link("mv", "Geometry", "out", "Geometry");
    let mut inp = BTreeMap::new();
    inp.insert("Geometry".into(), V::Geometry(cube.clone()));
    inp.insert("Body".into(), V::Body(tree.clone()));
    match eval_blender_node("GeometryNodeGroup", &inp) {
        Some(V::Geometry(m)) => assert!((m.bounds().center().x - 1.0).abs() < 1e-12),
        other => panic!("expected Geometry, got {other:?}"),
    }
    // Depth limit guard
    inp.insert("Depth".into(), V::Int(99));
    assert!(matches!(eval_blender_node("GeometryNodeGroup", &inp), Some(V::InvalidInput(_))));

    // Bake hash deterministic
    let mut b_in = BTreeMap::new();
    b_in.insert("Geometry".into(), V::Geometry(cube.clone()));
    let b1 = eval_blender_node("GeometryNodeBake", &b_in).unwrap();
    let b2 = eval_blender_node("GeometryNodeBake", &b_in).unwrap();
    match (b1, b2) {
        (V::Geometry(m1), V::Geometry(m2)) => {
            let h1 = m1.custom_attributes.iter().find(|a| a.name == "__aether_bake_hash").unwrap();
            let h2 = m2.custom_attributes.iter().find(|a| a.name == "__aether_bake_hash").unwrap();
            assert!(matches!((&h1.values, &h2.values), (aether_geometry::AttributeValues::Int(a), aether_geometry::AttributeValues::Int(b)) if a == b));
        }
        _ => panic!("expected Geometry"),
    }

    // Viewer returns real stats bundle
    match eval_blender_node("GeometryNodeViewer", &b_in) {
        Some(V::Bundle(map)) => {
            assert_eq!(map.get("vertices").map(String::as_str), Some("8"));
            assert_eq!(map.get("faces").map(String::as_str), Some("6"));
        }
        other => panic!("unexpected viewer {other:?}"),
    }

    // Warning ERROR returns InvalidInput
    let mut w_in = BTreeMap::new();
    w_in.insert("Warning Type".into(), V::Text("ERROR".into()));
    w_in.insert("Message".into(), V::Text("bad input".into()));
    assert!(matches!(eval_blender_node("GeometryNodeWarning", &w_in), Some(V::InvalidInput(_))));

    // Component extraction
    let mut c_in = BTreeMap::new();
    c_in.insert("Geometry".into(), V::Geometry(cube.clone()));
    c_in.insert("Component".into(), V::Text("POINTS".into()));
    assert!(matches!(eval_blender_node("GeometryNodeGetGeometryComponent", &c_in), Some(V::Geometry(m)) if m.faces.is_empty() && m.vertices.len() == 8));

    // CameraInfo FOV = 2*atan(18/50)
    let mut cam = BTreeMap::new();
    cam.insert("Focal Length".into(), V::Float(50.0));
    cam.insert("Sensor Width".into(), V::Float(36.0));
    assert!(matches!(eval_blender_node("GeometryNodeCameraInfo", &cam), Some(V::Float(fov)) if (fov - 2.0 * (18.0_f64 / 50.0).atan()).abs() < 1e-12));

    // ImportText rejects oversized/non-utf8
    let mut tx = BTreeMap::new();
    tx.insert("Data".into(), V::Bytes(vec![0xff, 0xfe]));
    assert!(matches!(eval_blender_node("GeometryNodeImportText", &tx), Some(V::InvalidInput(_))));

    // Timeline cache seek/rollback/invalidate
    let mut tl = Timeline::new(tree, cube, 1.0 / 24.0).unwrap();
    let f4 = tl.seek(4).unwrap().bounds().center().x;
    assert!((f4 - 4.0).abs() < 1e-12);
    assert!(tl.cached_frames() >= 5);
    let f2 = tl.seek(2).unwrap().bounds().center().x;
    assert!((f2 - 2.0).abs() < 1e-12);
    tl.invalidate_cache();
    assert_eq!(tl.cached_frames(), 1);

    // Parallel transport frames stay orthonormal
    let pts: Vec<[f64; 3]> = (0..16).map(|i| { let t = i as f64 * 0.2; [t.cos(), t.sin(), t * 0.5] }).collect();
    let frames = parallel_transport_frames(&pts, false);
    assert_eq!(frames.len(), 16);
    for (t, n, b) in frames {
        let dot_tn = t[0]*n[0] + t[1]*n[1] + t[2]*n[2];
        let dot_nb = n[0]*b[0] + n[1]*b[1] + n[2]*b[2];
        assert!(dot_tn.abs() < 1e-9 && dot_nb.abs() < 1e-9);
    }
}

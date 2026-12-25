#![forbid(unsafe_code)]
use aether_geometry::{AttributeValues, CustomAttribute, Mesh};
use aether_nodes::{
    eval_blender_node, evaluate_spline, wave86::parallel_transport_frames, zones::Timeline,
    CatalogValue as V, NodeKind, NodeTree,
};
use serde_json::json;
use std::collections::BTreeMap;

fn main() {
    // 1. Open Bézier curve exact evaluation (compare against Blender cubic Bezier)
    let mut bez = Mesh::new("Bez", vec![[0.0, 0.0, 0.0], [3.0, 0.0, 0.0]], vec![]);
    bez.edges = vec![[0, 1]];
    bez.custom_attributes.push(CustomAttribute {
        name: "curve_type".into(), domain: "CURVE".into(), values: AttributeValues::Int(vec![1]),
    });
    bez.custom_attributes.push(CustomAttribute {
        name: "resolution".into(), domain: "CURVE".into(), values: AttributeValues::Int(vec![8]),
    });
    bez.custom_attributes.push(CustomAttribute {
        name: "handle_right".into(), domain: "POINT".into(), values: AttributeValues::Vec3(vec![[1.0, 2.0, 0.0], [4.0, 0.0, 0.0]]),
    });
    bez.custom_attributes.push(CustomAttribute {
        name: "handle_left".into(), domain: "POINT".into(), values: AttributeValues::Vec3(vec![[-1.0, 0.0, 0.0], [2.0, -2.0, 1.0]]),
    });
    let bez_pts = evaluate_spline(&bez).unwrap().vertices;

    // 2. Open rational NURBS curve (order=4) exact De Boor evaluation
    let mut nurbs = Mesh::new(
        "Nurbs",
        vec![[0.0, 0.0, 0.0], [1.0, 2.0, 0.0], [2.0, 2.0, 1.0], [3.0, 0.0, 0.0]],
        vec![],
    );
    nurbs.edges = vec![[0, 1], [1, 2], [2, 3]];
    nurbs.custom_attributes.push(CustomAttribute {
        name: "curve_type".into(), domain: "CURVE".into(), values: AttributeValues::Int(vec![2]),
    });
    nurbs.custom_attributes.push(CustomAttribute {
        name: "nurbs_order".into(), domain: "CURVE".into(), values: AttributeValues::Int(vec![4]),
    });
    nurbs.custom_attributes.push(CustomAttribute {
        name: "resolution".into(), domain: "CURVE".into(), values: AttributeValues::Int(vec![8]),
    });
    nurbs.custom_attributes.push(CustomAttribute {
        name: "nurbs_weight".into(), domain: "POINT".into(), values: AttributeValues::Float(vec![1.0, 2.0, 1.5, 1.0]),
    });
    let nurbs_pts = evaluate_spline(&nurbs).unwrap().vertices;

    // 3. CameraInfo horizontal FOV vs Blender cam.data.angle_x
    let mut cam = BTreeMap::new();
    cam.insert("Focal Length".into(), V::Float(35.0));
    cam.insert("Sensor Width".into(), V::Float(36.0));
    let fov_x = match eval_blender_node("GeometryNodeCameraInfo", &cam).unwrap() {
        V::Float(x) => x,
        _ => panic!("expected Float"),
    };

    // 4. BoneInfo length vs Blender bone.length
    let mut bn = BTreeMap::new();
    bn.insert("Head".into(), V::Vec3([1.0, 2.0, 3.0]));
    bn.insert("Tail".into(), V::Vec3([4.0, 6.0, 3.0]));
    let bone_len = match eval_blender_node("GeometryNodeBoneInfo", &bn).unwrap() {
        V::Float(x) => x,
        _ => panic!("expected Float"),
    };

    // 5. Recursive Group + Timeline cache seek/rollback
    let cube = Mesh::create_box("Cube", [1.0, 1.0, 1.0]);
    let mut tree = NodeTree::new("Step", "GeometryNodeTree");
    tree.add_node("in", "Input", NodeKind::GroupInput);
    tree.add_node("mv", "Move", NodeKind::SetPosition { offset: [0.5, -0.25, 1.0] });
    tree.add_node("out", "Output", NodeKind::GroupOutput);
    tree.link("in", "Geometry", "mv", "Geometry");
    tree.link("mv", "Geometry", "out", "Geometry");
    let mut tl = Timeline::new(tree.clone(), cube.clone(), 1.0 / 24.0).unwrap();
    let f6 = tl.seek(6).unwrap().bounds().center().to_array();
    let f3 = tl.seek(3).unwrap().bounds().center().to_array();
    let cached = tl.cached_frames();

    // 6. Parallel transport frame orthonormality check
    let frames = parallel_transport_frames(&bez_pts, false);
    let max_ortho_err = frames
        .iter()
        .map(|(t, n, b)| {
            (t[0]*n[0] + t[1]*n[1] + t[2]*n[2]).abs()
                .max((n[0]*b[0] + n[1]*b[1] + n[2]*b[2]).abs())
        })
        .fold(0.0_f64, f64::max);

    // 7. Grease Pencil layer hold & merge
    let mut gp_a = BTreeMap::new();
    gp_a.insert("Curve".into(), V::Geometry(Mesh::new("L1", vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], vec![])));
    gp_a.insert("Layer".into(), V::Text("Ink".into()));
    gp_a.insert("Frame".into(), V::Int(1));
    let l1 = eval_blender_node("GeometryNodeCurvesToGreasePencil", &gp_a).unwrap();
    let mut gp_b = BTreeMap::new();
    gp_b.insert("Curve".into(), V::Geometry(Mesh::new("L2", vec![[0.0, 1.0, 0.0], [1.0, 1.0, 0.0]], vec![])));
    gp_b.insert("Layer".into(), V::Text("Fill".into()));
    gp_b.insert("Layers".into(), l1);
    gp_b.insert("Frame".into(), V::Int(1));
    let l2 = eval_blender_node("GeometryNodeCurvesToGreasePencil", &gp_b).unwrap();
    let mut mg = BTreeMap::new();
    mg.insert("Layers".into(), l2);
    mg.insert("Layer".into(), V::Text("Ink".into()));
    mg.insert("Other Layer".into(), V::Text("Fill".into()));
    mg.insert("Frame".into(), V::Int(5)); // held from frame 1!
    let merged_strokes = match eval_blender_node("GeometryNodeMergeLayers", &mg).unwrap() {
        V::Layers(map) => map["Ink"][&5].drawing.strokes.len(),
        other => panic!("unexpected {other:?}"),
    };

    println!("{}", json!({
        "bezier_pts": bez_pts,
        "nurbs_pts": nurbs_pts,
        "camera_fov_x": fov_x,
        "bone_len": bone_len,
        "timeline_f6": f6,
        "timeline_f3": f3,
        "timeline_cached": cached,
        "max_ortho_err": max_ortho_err,
        "gp_merged_strokes": merged_strokes,
    }));
}

#![forbid(unsafe_code)]
use aether_geometry::{Mesh, UvLayer};
use aether_io::*;
use aether_rigging::{Armature, Bone};
use std::fs;
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    if std::env::args().nth(2).is_some() {
        let (w, h, p) = import_exr_rgba_f16(&fs::read("tests/ref_f16_zip_522.exr").unwrap()).unwrap();
        println!("{}", serde_json::json!([w, h, p]));
        return;
    }
    let mut cube = Mesh::create_box("A", [2.; 3]);
    let mut other = Mesh::create_box("B", [4., 2., 1.]);
    fs::write(
        dir.join("scene.usdc"),
        export_usdc_binary_scene(&[("One", &cube, [-2., 0., 0.]), ("Two", &other, [3., 1., 0.])]),
    )
    .unwrap();
    let mut arm = Armature::new("Rig");
    arm.add_bone(Bone::new("Root", None, [0.; 3], [0., 1., 0.]));
    arm.add_bone(Bone::new("Tip", Some("Root".into()), [0., 1., 0.], [0., 2., 0.]));
    let weights = arm.auto_weights(&cube);
    fs::write(
        dir.join("bone.fbx"),
        fbx_binary::export_animated_bone_fbx_binary(
            "Box",
            &cube,
            &arm,
            &weights,
            "Root",
            &[(1., [0.; 3]), (13., [1., 0., 0.]), (25., [2., 0., 0.])],
            &[(1., [0.; 3]), (13., [0., 0., 30.]), (25., [0., 0., 60.])],
        )
        .unwrap(),
    )
    .unwrap();
    let leaves = [([16, 0, 0], [1.; 512]), ([0, 0, 0], [1.; 512])];
    fs::write(
        dir.join("tiles.vdb"),
        write_vdb_multi_leaf_float_grid("density", 1., &leaves, 0.01),
    )
    .unwrap();
    for (i, m) in [&mut cube, &mut other].into_iter().enumerate() {
        for v in &mut m.vertices {
            v[2] += 3. + i as f64;
        }
        m.vertex_normals = vec![[0.6, 0., 0.8]; m.vertices.len()];
        m.uv_layers = vec![UvLayer {
            name: "UVMap".into(),
            face_corner_uvs: vec![
                vec![
                    [0.125 + i as f32 * 0.25, 0.75],
                    [0.5, 0.25],
                    [0.75, 0.5],
                    [1., 1.]
                ];
                m.faces.len()
            ],
        }];
    }
    let tpl = fs::read("tests/ref_multi_uv_522.abc").unwrap();
    fs::write(
        dir.join("pair.abc"),
        alembic::export_alembic_scene_with_template(&tpl, &[cube, other]).unwrap(),
    )
    .unwrap();
}

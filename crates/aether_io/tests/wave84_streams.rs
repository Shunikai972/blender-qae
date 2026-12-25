#![forbid(unsafe_code)]
use aether_geometry::{Mesh, UvLayer};
use aether_io::{ogawa_scene::export_ogawa_scene, openvdb::*, usdc::*, vdb_dense::read_dense_grid};

#[test]
fn roots_cross_signed_boundaries_and_limit_sparse_expansion() {
    let leaves = [([512, 0, 0], [2.; 512]), ([511, 0, 0], [1.; 512])];
    for writer in [write_vdb_zip, write_vdb_multi_leaf_float_grid] {
        let bytes = writer("density", 0.5, &leaves, 0.);
        let g = read_dense_grid(&bytes, None).unwrap();
        assert_eq!(g.origin, [2043.75, -0.25, -0.25]);
        assert_eq!(g.dims, [16, 8, 8]);
        assert_eq!(g.values[7], 1.);
        assert_eq!(g.values[8], 2.);
        assert!(read_dense_grid(&bytes[..bytes.len() - 1], None).is_none());
    }
    let far = write_vdb_zip(
        "density",
        1.,
        &[([-50000; 3], [1.; 512]), ([50000; 3], [1.; 512])],
        0.,
    );
    assert!(read_dense_grid(&far, None).is_none());
}
#[test]
fn bad_samples_are_rejected() {
    let cube = Mesh::create_box("Cube", [2.; 3]);
    let k = TrsSample {
        frame: 1.,
        translation: [0.; 3],
        rotation_xyz: [0.; 3],
        scale: [1.; 3],
    };
    let items = [("Box", &cube, [0.; 3])];
    assert!(export_usdc_trs(&items, &[k, k]).is_err());
    assert!(export_usdc_trs(
        &items,
        &[
            k,
            TrsSample {
                frame: 2.,
                scale: [f64::NAN; 3],
                ..k
            }
        ]
    )
    .is_err());
    let mut other = cube.clone();
    other.uv_layers.push(UvLayer {
        name: "UV".into(),
        face_corner_uvs: vec![],
    });
    assert!(export_ogawa_scene(&[("Box", &[cube.clone(), other])], 24., 1).is_err());
    let mut other = cube.clone();
    other.faces[1].vertices[1] = 100;
    assert!(export_ogawa_scene(&[("Box", &[cube, other])], 24., 1).is_err());
}

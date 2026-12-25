#![forbid(unsafe_code)]
use aether_dna::{export_blend_scene, BlendFile, BlendMeshItem};
use aether_geometry::{Mesh, UvLayer};
#[test]
fn standalone_roundtrip() {
    let mut cube = Mesh::create_box("Box", [2.; 3]);
    cube.uv_layers = vec![UvLayer {
        name: "UV".into(),
        face_corner_uvs: vec![vec![[0.25, 0.5]; 4]; 6],
    }];
    cube.faces[2].smooth = true;
    let mut item = BlendMeshItem {
        name: "Été",
        mesh: &cube,
        transform: Default::default(),
    };
    item.transform.scale = [1., 2., 3.];
    for packed in [false, true] {
        let data = export_blend_scene(std::slice::from_ref(&item), 30, packed).unwrap();
        let doc = BlendFile::from_bytes(&data).unwrap();
        assert_eq!(doc.extract_objects()[0].transform.scale, [1., 2., 3.]);
        let mesh = doc.extract_meshes().remove(0).mesh.unwrap();
        assert_eq!(
            mesh.uv_layers[0].face_corner_uvs,
            cube.uv_layers[0].face_corner_uvs
        );
        assert!(mesh.faces[2].smooth);
        assert_eq!(mesh.faces[1].smooth, cube.faces[1].smooth);
        let links: std::collections::BTreeSet<_> = doc
            .blocks
            .iter()
            .filter(|b| b.old_ptr != 0)
            .map(|b| b.old_ptr)
            .collect();
        assert_eq!(links.len() + 1, doc.blocks.len());
    }
    item.transform.scale[2] = f64::NAN;
    assert!(export_blend_scene(&[item], 24, false).is_err());
}

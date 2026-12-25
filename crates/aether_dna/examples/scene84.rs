#![forbid(unsafe_code)]
use aether_dna::{export_blend_scene, BlendMeshItem};
use aether_geometry::Mesh;
use aether_math::Transform;
fn main() {
    let mut cube = Mesh::create_box("Box", [2.; 3]);
    cube.uv_layers = vec![aether_geometry::UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: (0..6)
            .map(|i| (0..4).map(|j| [i as f32 / 8., j as f32 / 4.]).collect())
            .collect(),
    }];
    cube.faces[2].smooth = true;
    let ball = Mesh::create_uv_sphere("Sphere", 1., 16, 8);
    let items = [
        BlendMeshItem {
            name: "Bloc",
            mesh: &cube,
            transform: Transform {
                location: [2., 1., 0.],
                rotation_euler: [0., 0., 0.5],
                scale: [2., 1., 1.],
                ..Default::default()
            },
        },
        BlendMeshItem {
            name: "Balle",
            mesh: &ball,
            transform: Transform {
                location: [-2., 0., 1.],
                ..Default::default()
            },
        },
    ];
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).unwrap());
    for (name, z) in [("scene.blend", false), ("packed.blend", true)] {
        let bytes = export_blend_scene(&items, 30, z).unwrap();
        std::fs::write(dir.join(name), bytes).unwrap();
    }
}

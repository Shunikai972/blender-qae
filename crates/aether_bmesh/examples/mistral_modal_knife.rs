#![forbid(unsafe_code)]
use aether_geometry::{Mesh, Face, TopologyGraph};
use aether_bmesh::modal_w2::knife_plane;

fn make_scene(name: &str) -> (Mesh, [f64; 3], [f64; 3]) {
    let mut v = vec![
        [0., 0., 0.], [4., 0., 0.], [4., 4., 0.], [3., 4., 0.],
        [3., 1., 0.], [1., 1., 0.], [1., 4., 0.], [0., 4., 0.],
    ];
    match name {
        "xy" | "reverse" => {}
        "yz" => for p in &mut v {
            let [x, y, z] = *p;
            *p = [10. - z, y - 3., x + 7.];
        },
        "tilt" => for p in &mut v {
            let [x, y, z] = *p;
            *p = [x, (3. * y - 4. * z) / 5., (4. * y + 3. * z) / 5.];
        },
        _ => panic!("unknown scene"),
    }
    let vertices = if name == "reverse" {
        (0..8).rev().collect()
    } else {
        (0..8).collect()
    };
    let m = Mesh::new(name, v, vec![Face {
        vertices,
        material_index: 0,
        smooth: true,
    }]);
    let (origin, normal) = match name {
        "yz" => ([10., -1., 7.], [0., 1., 0.]),
        "tilt" => ([0., 1.2, 1.6], [0., 0.6, 0.8]),
        _ => ([0., 2., 0.], [0., 1., 0.]),
    };
    (m, origin, normal)
}

fn main() {
    for scene in ["xy", "yz", "tilt", "reverse"] {
        for cache in ["normal", "empty", "wrong"] {
            let (mut m, origin, normal) = make_scene(scene);
            match cache {
                "empty" => m.face_normals.clear(),
                "wrong" => m.face_normals = vec![[99., 0., 0.]; m.faces.len()],
                _ => {}
            }
            let r = knife_plane(&m, origin, normal, 1e-8).unwrap();
            println!(
                "{{\"scene\":\"{}\",\"cache\":\"{}\",\"p\":{:?},\"f\":{:?},\"area\":{},\"euler\":{}}}",
                scene,
                cache,
                r.mesh.vertices,
                r.mesh.faces.iter().map(|f| &f.vertices).collect::<Vec<_>>(),
                r.mesh.polygon_area_sum(),
                TopologyGraph::from_mesh(&r.mesh).euler_characteristic
            );
        }
    }
}

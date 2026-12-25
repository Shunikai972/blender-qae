#![forbid(unsafe_code)]
use aether_geometry::Mesh;
use aether_io::{exr_codec::*, fbx_binary::*, openvdb, usdc};
use aether_rigging::{Armature, Bone};
use std::fs;

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    if std::env::args().nth(2).as_deref() == Some("sculpt") {
        use aether_sculpt::{apply_sculpt_stroke, BrushFalloff, SculptStrokeParams};
        let (points, polys): (Vec<[f64; 3]>, Vec<Vec<u32>>) =
            serde_json::from_slice(&fs::read(dir.join("sculpt.json")).unwrap()).unwrap();
        let faces = polys
            .into_iter()
            .map(|vertices| aether_geometry::Face {
                vertices,
                material_index: 0,
                smooth: true,
            })
            .collect();
        let mut mesh = Mesh::new("Sphere", points, faces);
        let params = SculptStrokeParams::inflate_dab(
            [0.70710678, 0., 0.70710678],
            0.75,
            0.5,
            BrushFalloff::Linear,
            [true, false, false],
        );
        apply_sculpt_stroke(&mut mesh, &mut [], &params);
        println!("{}", serde_json::json!(mesh.vertices));
        return;
    }
    let pixels: Vec<[f32; 4]> = (0..64 * 40)
        .map(|i| [(i % 64) as f32 / 64., (i / 64) as f32 / 64., 0.25, 1.])
        .collect();
    if std::env::args().nth(2).is_some() {
        let mut errors = vec![];
        for name in ["PIZ", "DWAA", "DWAB"] {
            let bytes = fs::read(dir.join(format!("bl{name}.exr"))).unwrap();
            let (w, h, read) = aether_io::import_exr_rgba_f16(&bytes).unwrap();
            assert_eq!((w, h, read.len()), (64, 40, 2560));
            let max = pixels
                .iter()
                .flatten()
                .zip(read.iter().flatten())
                .map(|(a, b)| (a - b).abs())
                .fold(0., f32::max);
            errors.push(max);
        }
        println!("{}", serde_json::json!(errors));
        return;
    }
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
    let mesh = Mesh::new("line", vec![[0.; 3], [1., 0., 0.]], vec![]);
    let mut timeline = aether_nodes::zones::Timeline::new(t, mesh, 1. / 24.).unwrap();
    let repeated = timeline.seek(4).unwrap().vertices.clone();
    let cube = Mesh::create_box("Box", [2.; 3]);
    fs::write(
        dir.join("static.abc"),
        aether_io::ogawa_scene::export_ogawa_scene(&[("Box", std::slice::from_ref(&cube))], 24., 1).unwrap(),
    )
    .unwrap();
    let sequence = |offset: f64| -> Vec<_> {
        (0..3)
            .map(|i| {
                let mut m = cube.clone();
                for p in &mut m.vertices {
                    p[0] += offset;
                    p[2] += i as f64 * (offset + 1.);
                }
                m.uv_layers.push(aether_geometry::UvLayer {
                    name: "UVMap".into(),
                    face_corner_uvs: vec![vec![[0.25, 0.5], [1., 0.], [1., 1.], [0., 1.]]; 6],
                });
                m.vertex_normals = vec![[0.6, 0., 0.8]; 8];
                m
            })
            .collect()
    };
    fs::write(
        dir.join("motion.abc"),
        aether_io::ogawa_scene::export_ogawa_scene(
            &[("Left", &sequence(0.)), ("Right", &sequence(3.))],
            24.,
            1,
        )
        .unwrap(),
    )
    .unwrap();
    let sphere = Mesh::create_uv_sphere("Sphere", 1., 32, 16);
    let packed_fbx = export_fbx_binary(&[("Sphere", &sphere)]);
    let restored = import_fbx_binary(&packed_fbx).unwrap();
    assert_eq!(restored[0].vertices, sphere.vertices);
    let compressed = [sphere.vertices.len(), sphere.faces.len()];
    fs::write(dir.join("compressed.fbx"), packed_fbx).unwrap();
    let keys = [(1., [0.; 3]), (13., [1., 2., 3.]), (25., [3., 4., 5.])];
    fs::write(
        dir.join("motion.usdc"),
        usdc::export_usdc_motion(&[("Box", &cube, [0.; 3])], &keys).unwrap(),
    )
    .unwrap();
    let mut arm = Armature::new("Rig");
    arm.add_bone(Bone::new("Root", None, [0.; 3], [0., 1., 0.]));
    arm.add_bone(Bone::new("Tip", Some("Root".into()), [0., 1., 0.], [0., 2., 0.]));
    let tracks = [
        BoneTrack {
            bone: "Root",
            translations: &keys,
            rotations: &[(1., [0.; 3]), (25., [0., 0., 60.])],
        },
        BoneTrack {
            bone: "Tip",
            translations: &[],
            rotations: &[(1., [0.; 3]), (13., [0., 0., -15.]), (25., [0., 0., -30.])],
        },
    ];
    fs::write(
        dir.join("rig.fbx"),
        export_fbx_bone_tracks("Box", &cube, &arm, &arm.auto_weights(&cube), &tracks).unwrap(),
    )
    .unwrap();
    let leaves = [([0, 0, 0], [1.; 512]), ([16, 0, 0], [1.; 512])];
    let packed = openvdb::write_vdb_zip("density", 1., &leaves, 0.);
    fs::write(dir.join("density.vdb"), packed).unwrap();
    for (name, codec) in [
        ("PIZ", HalfCodec::Piz),
        ("DWAA", HalfCodec::Dwaa),
        ("DWAB", HalfCodec::Dwab),
    ] {
        fs::write(
            dir.join(format!("rs{name}.exr")),
            export_half_codec(64, 40, &pixels, codec).unwrap(),
        )
        .unwrap();
    }
    let gpu = aether_render::gpu::VulkanTransform::new().unwrap();
    let points: Vec<_> = (0..129).map(|i| [i as f32, 2., 3.]).collect();
    let transformed = gpu
        .transform(&points, [[0., -2., 0., 1.], [1., 0., 0., -2.], [0., 0., 3., 1.]])
        .unwrap();
    println!(
        "{}",
        serde_json::json!({"compressed":compressed,"repeated":repeated,"gpu":gpu.adapter_name,"points":transformed})
    );
}

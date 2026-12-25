#![forbid(unsafe_code)]
use aether_geometry::{AttributeValues, CustomAttribute, Face, Mesh, ShapeKey, UvLayer};
use aether_io::{
    fbx_binary::{export_fbx_rig, BoneTrack},
    ogawa_scene::*,
    usda::{export_usda_rig, JointFrame},
    *,
};
use aether_rigging::{Armature, Bone, SkinWeights};
use serde_json::json;
use std::{fs, path::PathBuf};
fn main() {
    let d = PathBuf::from(std::env::args().nth(1).unwrap());
    let mut o = json!({});
    let p = vec![[0., 0., 0.], [1., 0., 0.], [1., 2., 0.], [0., 2., 0.]];
    let mut m = Mesh::new(
        "Body",
        p.clone(),
        vec![
            Face {
                vertices: vec![0, 1, 2],
                smooth: false,
                material_index: 0,
            },
            Face {
                vertices: vec![0, 2, 3],
                smooth: false,
                material_index: 1,
            },
        ],
    );
    for (i, name) in ["UVMap", "Detail"].into_iter().enumerate() {
        let face_corner_uvs = m
            .faces
            .iter()
            .map(|f| {
                f.vertices
                    .iter()
                    .map(|&j| {
                        [
                            p[j as usize][0] as f32 + i as f32 * 0.25,
                            p[j as usize][1] as f32 * 0.5,
                        ]
                    })
                    .collect()
            })
            .collect();
        m.uv_layers.push(UvLayer {
            name: name.into(),
            face_corner_uvs,
        });
    }
    m.vertex_colors.insert(
        "Tint".into(),
        vec![
            [1., 0., 0., 1.],
            [0., 1., 0., 1.],
            [0., 0., 1., 1.],
            [1.; 4],
        ],
    );
    m.custom_attributes.push(CustomAttribute {
        name: "heat".into(),
        domain: "POINT".into(),
        values: AttributeValues::Float(vec![0., 1., 2., 3.]),
    });
    let abc = export_ogawa_scene(&[("Panel", &[m.clone()])], 24., 1).unwrap();
    fs::write(d.join("panel.abc"), &abc).unwrap();
    let seq = import_alembic_ogawa_sequences(&abc).unwrap();
    let panel = &seq.meshes[0].frames[0];
    assert!(
        matches!(&panel.custom_attributes[0].values,AttributeValues::Float(v) if v==&[0.,1.,2.,3.])
    );
    o["abc_uv"] = json!(panel
        .uv_layers
        .iter()
        .map(|u| (
            &u.name,
            u.face_corner_uvs.iter().flatten().collect::<Vec<_>>()
        ))
        .collect::<std::collections::BTreeMap<_, _>>());
    o["abc_color"] = json!(panel
        .faces
        .iter()
        .flat_map(|f| &f.vertices)
        .map(|&i| panel.vertex_colors["Tint"][i as usize])
        .collect::<Vec<_>>());
    let pts: Vec<_> = [3, 4]
        .into_iter()
        .map(|n| AbcPointsSample {
            positions: p[..n].to_vec(),
            ids: (0..n as u64).collect(),
        })
        .collect();
    let curves: Vec<_> = pts
        .iter()
        .map(|x| AbcCurveSample {
            positions: x.positions.clone(),
            n_vertices: if x.positions.len() == 4 {
                vec![2, 2]
            } else {
                vec![x.positions.len() as i32]
            },
            orders: vec![],
            weights: vec![],
            knots: vec![],
        })
        .collect();
    for (name, stream) in [
        ("points", OgawaStream::Points(&pts)),
        ("curves", OgawaStream::Polylines(&curves)),
    ] {
        let bytes = export_ogawa_stream(name, stream, 24., 1).unwrap();
        fs::write(d.join(format!("{name}.abc")), &bytes).unwrap();
        let r = import_alembic_ogawa_sequences(&bytes).unwrap();
        o[name] = if name == "points" {
            json!(r.points[0]
                .samples
                .iter()
                .map(|s| &s.positions)
                .collect::<Vec<_>>())
        } else {
            json!(r.curves[0]
                .samples
                .iter()
                .map(|s| (&s.positions, &s.n_vertices))
                .collect::<Vec<_>>())
        };
    }
    let smoke = fs::read("tests/ref_smoke_522.vdb").unwrap();
    let density = vdb_dense::read_dense_grid(&smoke, Some("density")).unwrap();
    let velocity = vdb_dense::read_dense_vec3_grid(&smoke, Some("velocity")).unwrap();
    assert_eq!(density.dims, [8; 3]);
    assert_eq!(velocity.dims, [8; 3]);
    o["smoke_density"] = json!(density.values);
    o["smoke_velocity"] = json!(velocity.values);
    let v = fs::read(d.join("grid.vdb")).unwrap();
    let coords = [
        [0, 0, 0],
        [1, 2, 3],
        [-1, -1, -1],
        [1000000, 2, 3],
        [16, 18, 18],
        [4096, 4096, 4096],
    ];
    macro_rules! grid {
        ($n:literal,$name:literal) => {
            if let Some(g) = vdb_dense::read_sparse_grid::<$n>(&v, $name) {
                assert_eq!(g.leaf_count(), 3);
                o[$name] = json!(coords.map(|p| g.sample(p)));
                eprintln!("{} comp={} leaves={}", $name, g.compression, g.leaf_count());
            } else {
                o[$name] = json!(null);
            }
        };
    }
    grid!(1, "density");
    grid!(3, "velocity");
    let mut rig = Armature::new("Rig");
    rig.add_bone(Bone::new("Root", None, [0.; 3], [0., 1., 0.]));
    rig.add_bone(Bone::new(
        "Tip",
        Some("Root".into()),
        [0., 1., 0.],
        [0., 2., 0.],
    ));
    let skin = SkinWeights {
        vertex_influences: vec![vec![(0, 1.)], vec![(0, 1.)], vec![(1, 1.)], vec![(1, 1.)]],
    };
    m.material_slots = vec!["Clay".into(), "Gold".into()];
    m.shape_keys.push(ShapeKey {
        name: "Lift".into(),
        value: 0.,
        offsets: vec![[0.; 3], [0.; 3], [0., 0., 0.5], [0.; 3]],
    });
    let tracks = [
        BoneTrack {
            bone: "Root",
            translations: &[(1., [0.; 3]), (3., [0.5, 0., 0.])],
            rotations: &[],
        },
        BoneTrack {
            bone: "Tip",
            translations: &[(1., [0., 1., 0.]), (3., [0., 1.25, 0.])],
            rotations: &[],
        },
    ];
    let fbx = export_fbx_rig("Body", &m, &rig, &skin, &tracks, &[]).unwrap();
    fs::write(d.join("rig.fbx"), &fbx).unwrap();
    let f = import_fbx_scene(&fbx).unwrap();
    assert_eq!(f.clusters.len(), 2);
    assert_eq!(f.anim_curves.len(), 6);
    assert_eq!(f.blend_shapes.len(), 1);
    let mut offset_rig = Armature::new("Rig");
    offset_rig.add_bone(Bone::new("Root", None, [0.; 3], [0., 1., 0.]));
    offset_rig.add_bone(Bone::new(
        "Tip",
        Some("Root".into()),
        [0.5, 1., 0.],
        [0.5, 2., 0.],
    ));
    let offset = export_fbx_rig("Body", &m, &offset_rig, &skin, &tracks, &[]).unwrap();
    fs::write(d.join("offset.fbx"), offset).unwrap();
    let axes = export_fbx_rig(
        "Body",
        &m,
        &rig,
        &skin,
        &tracks,
        &[([0., 0., 35.], [0., 0., 15.]), ([0.; 3], [0.; 3])],
    )
    .unwrap();
    fs::write(d.join("axes.fbx"), &axes).unwrap();
    let a = import_fbx_scene(&axes).unwrap();
    let mat = fbx_bone_local_matrix(a.bones.iter().find(|b| b.name == "Root").unwrap());
    o["fbx_axes"] = json!([mat[0][0], mat[1][0], mat[2][0]]);
    let frames = [1, 3].map(|frame| {
        let k = (frame - 1) as f32 / 2.;
        JointFrame {
            frame,
            translations: vec![[k * 0.5, 0., 0.], [0., 1. + k * 0.25, 0.]],
            rotations: vec![[1., 0., 0., 0.]; 2],
        }
    });
    fs::write(
        d.join("rig.usda"),
        export_usda_rig(&m, &rig, &skin, &frames).unwrap(),
    )
    .unwrap();
    for fmt in ["fbx", "usd"] {
        o[format!("{fmt}_hierarchy")] = json!(rig
            .bones
            .iter()
            .map(|b| (&b.name, &b.parent))
            .collect::<std::collections::BTreeMap<_, _>>());
        o[format!("{fmt}_materials")] = json!(m
            .faces
            .iter()
            .map(|face| &m.material_slots[face.material_index as usize])
            .collect::<Vec<_>>());
        o[format!("{fmt}_skin")] = json!(skin
            .vertex_influences
            .iter()
            .map(|row| (&rig.bones[row[0].0].name, row[0].1))
            .collect::<Vec<_>>());
        o[format!("{fmt}_shape")] = json!(m.shape_keys[0].offsets);
        let translations: Vec<_> = frames.iter().map(|k| &k.translations).collect();
        o[format!("{fmt}_animation")] = json!(translations);
        if fmt == "fbx" {
            // Connected children keep their rest offset in Blender, even with location curves.
            let rel = rig.bones[1].head_rest;
            o["fbx_connected_pose"] = json!(frames
                .iter()
                .map(|k| (k.translations[0], rel))
                .collect::<Vec<_>>());
            o["fbx_connected_channels"] = json!(translations);
        }
    }
    println!("{o}");
}

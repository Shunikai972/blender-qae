#![forbid(unsafe_code)]
use aether_dna::writer::{export_full_blend_scene_with_world, BlendMaterialSpec, BlendWorldSpec};
use aether_dna::{BlendActionSpec, BlendFile, BlendFCurveSpec, BlendFullScene, BlendKeyframeItem, BlendMeshSpec};
use aether_geometry::Mesh;
use aether_math::Transform;
use std::path::Path;

fn name(suffix: &str) -> String { format!("{}{suffix}", "\u{754c}".repeat(84)) }

fn build(parent: &str, child: &str, col: &str, world: &str, material: &str, action: &str) -> Result<Vec<u8>, aether_core::AetherError> {
    let mesh = Mesh::create_box("source", [1.; 3]);
    let second = Mesh::create_box("second", [2.; 3]);
    let objects = [
        BlendMeshSpec { name: parent, mesh: &mesh, transform: Transform::default(), parent: None,
                        collection: Some(col), material_indices: &[0], modifiers: &[] },
        BlendMeshSpec { name: child, mesh: &second, transform: Transform::default(), parent: Some(parent),
                        collection: Some(col), material_indices: &[0], modifiers: &[] }
    ];
    let materials = [BlendMaterialSpec { name: material, base_color: [1.,0.,0.,1.], roughness: 0.5, metallic: 0. }];
    let keys = [BlendKeyframeItem { frame: 1., value: 3., left_handle: [0.,3.], right_handle: [2.,3.], ipo: 1 }];
    let curves = [BlendFCurveSpec { rna_path: "location", array_index: 0, keyframes: &keys }];
    let actions = [BlendActionSpec { name: action, target_object: parent, fcurves: &curves }];
    export_full_blend_scene_with_world(&BlendFullScene { fps: 24, compress_zstd: true,
        materials: &materials, meshes: &objects, cameras: &[], lights: &[], armatures: &[],
        actions: &actions, constraints: &[], nla_strips: &[], drivers: &[], geo_node_trees: &[], grease_pencils: &[],
    }, Some(&BlendWorldSpec { name: world, horizon_rgb: [0.125,0.25,0.5] }))
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 3, "use make/check then path");
    let file = Path::new(&args[2]);
    let (a,b,c,w,m,v) = (name("A01"),name("B02"),name("C03"),name("W04"),name("M05"),name("X06"));
    assert_eq!(a.len(),255);
    if args[1] == "make" {
        for bad in ["", "A\0B", &name("TOOO")] {
            assert!(build(bad,&b,&c,&w,&m,&v).is_err());
            assert!(build(&a,&b,bad,&w,&m,&v).is_err());
        }
        let bytes = build(&a,&b,&c,&w,&m,&v).expect("write full scene");
        std::fs::write(file,bytes).expect("save");
    } else { assert_eq!(args[1], "check"); }
    let blend = BlendFile::open(file).expect("read blend");
    let meshes = blend.extract_meshes();
    for (n, extent) in [(&a, 0.5), (&b, 1.0)] {
        let mesh = meshes.iter().find(|m| &m.name == n).unwrap().mesh.as_ref().unwrap();
        assert_eq!(mesh.vertices[0], [-extent; 3]);
    }
    for (ty, names) in [("OB",vec![&a,&b]),("ME",vec![&a,&b]),("GR",vec![&c]),("WO",vec![&w]),("MA",vec![&m]),("AC",vec![&v])] {
        let ids = blend.extract_named_blocks(ty);
        for n in names { assert!(ids.iter().any(|id| id.name == *n), "{ty} ID was not preserved: {n}"); }
    }
}

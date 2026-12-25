//! Wave 99 standalone template-free Blender 5.2.2 LTS `.blend` generator:
//! emits `Armature` (3-bone hierarchy), layered/slotted `bAction` + `FCurve` + `BezTriple`,
//! and Mesh `Key` / `KeyBlock` ShapeKeys (`Basis` + `Spike`) with ZERO template `.blend` file.
use aether_dna::{
    export_full_blend_scene, BlendActionSpec, BlendArmatureSpec, BlendBoneItem, BlendFCurveSpec,
    BlendFile, BlendFullScene, BlendKeyframeItem, BlendMeshSpec,
};
use aether_geometry::{Mesh, ShapeKey};
use aether_math::Transform;
use std::fs;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("output dir"));
    fs::create_dir_all(&dir).unwrap();

    let mut hero = Mesh::create_box("Hero", [2.0, 2.0, 2.0]);
    let mut offsets = vec![[0.0; 3]; hero.vertices.len()];
    for (i, v) in hero.vertices.iter().enumerate() {
        if v[2] > 0.0 {
            offsets[i] = [0.0, 0.0, 1.5];
        }
    }
    hero.shape_keys.push(ShapeKey { name: "Spike".into(), value: 0.5, offsets });

    let bones = [
        BlendBoneItem { name: "Pelvis", parent_index: None, head: [0.0, 0.0, 0.0], tail: [0.0, 0.0, 1.0] },
        BlendBoneItem { name: "Spine", parent_index: Some(0), head: [0.0, 0.0, 1.0], tail: [0.0, 0.0, 2.2] },
        BlendBoneItem { name: "Head", parent_index: Some(1), head: [0.0, 0.0, 2.2], tail: [0.0, 0.0, 2.9] },
    ];
    let arms = [BlendArmatureSpec {
        name: "HeroRig",
        transform: Transform::default(),
        parent: None,
        collection: Some("Rig"),
        bones: &bones,
        pose: &[],
    }];

    let kfs_x = [
        BlendKeyframeItem { frame: 1.0, value: 0.0, left_handle: [-1.0, 0.0], right_handle: [3.0, 0.0], ipo: 1 },
        BlendKeyframeItem { frame: 11.0, value: 10.0, left_handle: [9.0, 10.0], right_handle: [13.0, 10.0], ipo: 1 },
        BlendKeyframeItem { frame: 21.0, value: 2.0, left_handle: [19.0, 2.0], right_handle: [23.0, 2.0], ipo: 0 },
    ];
    let kfs_z = [
        BlendKeyframeItem { frame: 1.0, value: 1.0, left_handle: [-1.0, 1.0], right_handle: [3.0, 1.0], ipo: 1 },
        BlendKeyframeItem { frame: 11.0, value: 5.0, left_handle: [9.0, 5.0], right_handle: [13.0, 5.0], ipo: 1 },
    ];
    let fcs = [
        BlendFCurveSpec { rna_path: "location", array_index: 0, keyframes: &kfs_x },
        BlendFCurveSpec { rna_path: "location", array_index: 2, keyframes: &kfs_z },
    ];
    let actions = [BlendActionSpec {
        name: "HeroMove",
        target_object: "Hero",
        fcurves: &fcs,
    }];

    let meshes = [BlendMeshSpec {
        name: "Hero",
        mesh: &hero,
        transform: Transform::default(),
        parent: None,
        collection: Some("Chars"),
        material_indices: &[],
        modifiers: &[],
    }];

    for (fname, zstd) in [("rig_anim_raw.blend", false), ("rig_anim_zstd.blend", true)] {
        let bytes = export_full_blend_scene(&BlendFullScene {
            fps: 24,
            compress_zstd: zstd,
            materials: &[],
            meshes: &meshes,
            cameras: &[],
            lights: &[],
            armatures: &arms,
            actions: &actions,
            constraints: &[],
            nla_strips: &[],
            drivers: &[],
            geo_node_trees: &[],
            grease_pencils: &[],
        })
        .unwrap();
        let p = dir.join(fname);
        fs::write(&p, &bytes).unwrap();
        let parsed = BlendFile::from_bytes(&bytes).unwrap();
        let sum = parsed.summary();
        assert_eq!(parsed.extract_meshes().len(), 1);
        assert!(sum.armatures.iter().any(|a| a.name == "HeroRig"));
        assert!(sum.actions.iter().any(|a| a.name == "HeroMove"));
    }

    if let Some(check_path) = std::env::args().nth(2) {
        let p = PathBuf::from(check_path);
        if p.exists() {
            let parsed = BlendFile::open(&p).unwrap();
            assert!(!parsed.extract_meshes().is_empty());
            assert!(parsed.summary().armatures.iter().any(|a| a.name == "HeroRig"));
            assert!(parsed.summary().actions.iter().any(|a| a.name == "HeroMove"));
        }
    }
    println!("ok");
}

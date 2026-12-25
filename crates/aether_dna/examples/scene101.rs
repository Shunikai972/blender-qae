//! Wave 101 standalone template-free Blender 5.2.2 LTS `.blend` generator:
//! adds `ShaderNodeTree` (Principled BSDF -> Material Output), `bPose`/`bPoseChannel`,
//! `bConstraint` (`LIMIT_LOCATION`), and `NlaTrack`/`NlaStrip` — ZERO template `.blend`.
use aether_dna::{
    export_full_blend_scene, BlendActionSpec, BlendArmatureSpec, BlendBoneItem, BlendFCurveSpec,
    BlendFile, BlendFullScene, BlendKeyframeItem, BlendLimitLocSpec, BlendMaterialSpec,
    BlendMeshSpec, BlendNlaStripSpec, BlendPoseChannelSpec,
};
use aether_geometry::Mesh;
use aether_math::Transform;
use std::fs;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("output dir"));
    fs::create_dir_all(&dir).unwrap();

    let hero = Mesh::create_box("Hero", [2.0, 2.0, 2.0]);
    let mats = [BlendMaterialSpec {
        name: "PbrGold",
        base_color: [0.9, 0.7, 0.2, 1.0],
        metallic: 0.85,
        roughness: 0.3,
    }];
    let meshes = [BlendMeshSpec {
        name: "Hero",
        mesh: &hero,
        transform: Transform { location: [0.0, 0.0, -2.0], ..Default::default() },
        parent: None,
        collection: Some("Stage"),
        material_indices: &[0],
        modifiers: &[],
    }];
    let csts = [BlendLimitLocSpec {
        name: "KeepAboveZero",
        target_object: "Hero",
        min: [None, None, Some(0.5)],
        max: [Some(4.0), None, None],
        enforce: 1.0,
    }];
    let bones = [
        BlendBoneItem { name: "Root", parent_index: None, head: [0.0, 0.0, 0.0], tail: [0.0, 0.0, 1.0] },
        BlendBoneItem { name: "Arm", parent_index: Some(0), head: [0.0, 0.0, 1.0], tail: [0.0, 0.0, 2.0] },
    ];
    let poses = [
        BlendPoseChannelSpec { bone_name: "Root", loc: [0.0, 0.5, 0.0], eul: [0.0, 0.0, 0.0], size: [1.0; 3] },
        BlendPoseChannelSpec { bone_name: "Arm", loc: [0.0, 0.0, 0.0], eul: [0.25, 0.0, 0.0], size: [1.0; 3] },
    ];
    let arms = [BlendArmatureSpec {
        name: "Rig101",
        transform: Transform::default(),
        parent: None,
        collection: Some("Stage"),
        bones: &bones,
        pose: &poses,
    }];
    let kfs_x = [
        BlendKeyframeItem { frame: 1.0, value: 0.0, left_handle: [-1.0, 0.0], right_handle: [3.0, 0.0], ipo: 1 },
        BlendKeyframeItem { frame: 11.0, value: 8.0, left_handle: [9.0, 8.0], right_handle: [13.0, 8.0], ipo: 1 },
    ];
    let fcs = [BlendFCurveSpec { rna_path: "location", array_index: 0, keyframes: &kfs_x }];
    let actions = [BlendActionSpec { name: "SlideX", target_object: "Hero", fcurves: &fcs }];
    let nla = [BlendNlaStripSpec {
        track_name: "BaseTrack",
        strip_name: "SlideStrip",
        target_object: "Hero",
        action_name: "SlideX",
        frame_start: 1.0,
        frame_end: 21.0,
        act_start: 1.0,
        act_end: 11.0,
        scale: 1.0,
        repeat: 2.0,
        influence: 0.5,
    }];

    for (fname, zstd) in [("ext101_raw.blend", false), ("ext101_zstd.blend", true)] {
        let bytes = export_full_blend_scene(&BlendFullScene {
            fps: 24,
            compress_zstd: zstd,
            materials: &mats,
            meshes: &meshes,
            cameras: &[],
            lights: &[],
            armatures: &arms,
            actions: &actions,
            constraints: &csts,
            nla_strips: &nla,
            drivers: &[],
            geo_node_trees: &[],
            grease_pencils: &[],
        }).unwrap();
        let p = dir.join(fname);
        fs::write(&p, &bytes).unwrap();
        let parsed = BlendFile::from_bytes(&bytes).unwrap();
        assert_eq!(parsed.extract_meshes().len(), 1);
    }
    if let Some(rr) = std::env::args().nth(2) {
        let parsed = BlendFile::open(&PathBuf::from(rr)).unwrap();
        assert!(!parsed.extract_meshes().is_empty());
        assert!(parsed.summary().armatures.iter().any(|a| a.name == "Rig101"));
        assert!(parsed.summary().actions.iter().any(|a| a.name == "SlideX"));
    }
    println!("ok");
}

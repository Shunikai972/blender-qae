//! Wave 110 standalone template-free Blender 5.2.2 `.blend` generator:
//! emits `DriverSrc`, `Driven` (with live `AnimData.drivers` `DRIVER_TYPE_SUM = 2` reading `DriverSrc.location.x`),
//! and `GeoObj` (with standalone `GeometryNodeTree` `NodeGroupInput -> GeometryNodeTransform -> NodeGroupOutput`
//! translating geometry by `[0.0, 0.0, 1.5]` via a live `NodesModifierData`).

use aether_dna::{
    export_full_blend_scene, BlendActionSpec, BlendDriverSpec, BlendFCurveSpec, BlendFile,
    BlendFullScene, BlendGeoNodeTreeSpec, BlendKeyframeItem, BlendMeshSpec,
};
use aether_geometry::Mesh;
use aether_math::Transform;
use std::fs;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("dir"));
    let cube_src = Mesh::create_box("DriverSrc", [1.0, 1.0, 1.0]);
    let cube_drv = Mesh::create_box("Driven", [1.0, 1.0, 1.0]);
    let cube_geo = Mesh::create_box("GeoObj", [1.0, 1.0, 1.0]);

    let meshes = [
        BlendMeshSpec {
            name: "DriverSrc",
            mesh: &cube_src,
            transform: Transform { location: [2.25, 0.0, 0.0], rotation_euler: [0.0; 3], scale: [1.0; 3] },
            parent: None,
            collection: None,
            material_indices: &[],
            modifiers: &[],
        },
        BlendMeshSpec {
            name: "Driven",
            mesh: &cube_drv,
            transform: Transform::default(),
            parent: None,
            collection: None,
            material_indices: &[],
            modifiers: &[],
        },
        BlendMeshSpec {
            name: "GeoObj",
            mesh: &cube_geo,
            transform: Transform::default(),
            parent: None,
            collection: None,
            material_indices: &[],
            modifiers: &[],
        },
    ];

    let drivers = [BlendDriverSpec {
        target_object: "Driven",
        rna_path: "location",
        array_index: 2,
        source_object: "DriverSrc",
        trans_chan: 0, // DTAR_TRANSCHAN_LOCX
        driver_type: 2, // DRIVER_TYPE_SUM (safe zero-Python driver!)
        expression: "",
    }];

    let geo_trees = [BlendGeoNodeTreeSpec {
        name: "GeoShift",
        target_object: "GeoObj",
        modifier_name: "GeoNodes",
        translation: [0.0, 0.0, 1.5],
        scale: [1.0, 1.0, 1.0],
    }];

    let src_keys = [
        BlendKeyframeItem { frame: 1.0, value: 2.25, left_handle: [-1.0, 2.25], right_handle: [3.0, 2.25], ipo: 1 },
        BlendKeyframeItem { frame: 25.0, value: 4.0, left_handle: [23.0, 4.0], right_handle: [27.0, 4.0], ipo: 1 },
    ];
    let src_curves = [BlendFCurveSpec {
        rna_path: "location",
        array_index: 0,
        keyframes: &src_keys,
    }];
    let actions = [BlendActionSpec {
        name: "SrcMoveX",
        target_object: "DriverSrc",
        fcurves: &src_curves,
    }];

    for (fname, zstd) in [("ext110_raw.blend", false), ("ext110_zstd.blend", true)] {
        let bytes = export_full_blend_scene(&BlendFullScene {
            fps: 24,
            compress_zstd: zstd,
            materials: &[],
            meshes: &meshes,
            cameras: &[],
            lights: &[],
            armatures: &[],
            actions: &actions,
            constraints: &[],
            nla_strips: &[],
            drivers: &drivers,
            geo_node_trees: &geo_trees,
            grease_pencils: &[],
        })
        .unwrap();
        fs::write(dir.join(fname), &bytes).unwrap();
        let parsed = BlendFile::from_bytes(&bytes).unwrap();
        assert_eq!(parsed.extract_meshes().len(), 3);
    }
    if let Some(rr) = std::env::args().nth(2) {
        let parsed = BlendFile::open(&PathBuf::from(rr)).unwrap();
        assert_eq!(parsed.extract_meshes().len(), 3);
    }
    println!("ok");
}

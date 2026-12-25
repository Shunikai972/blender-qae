use aether_dna::{
    export_full_blend_scene, BlendCameraSpec, BlendFile, BlendFullScene, BlendLightKind,
    BlendLightSpec, BlendMaterialSpec, BlendMeshSpec, BlendModItem,
};
use aether_geometry::{Mesh, UvLayer};
use aether_math::Transform;
use std::fs;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("output dir"));
    let mut cube = Mesh::create_box("Hero", [2.0, 2.0, 2.0]);
    cube.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: (0..6)
            .map(|_| vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
            .collect(),
    });
    let child = Mesh::create_uv_sphere("Orb", 0.5, 16, 8);

    let mats = [
        BlendMaterialSpec {
            name: "ArmorGold",
            base_color: [0.9, 0.7, 0.2, 1.0],
            metallic: 0.9,
            roughness: 0.25,
        },
        BlendMaterialSpec {
            name: "CrystalBlue",
            base_color: [0.1, 0.4, 0.9, 1.0],
            metallic: 0.1,
            roughness: 0.1,
        },
    ];
    let hero_mods = [
        BlendModItem::Bevel { name: "HeroBevel", width: 0.2, segments: 2 },
        BlendModItem::Subsurf { name: "HeroSub", levels: 1, render_levels: 2 },
    ];
    let meshes = [
        BlendMeshSpec {
            name: "Hero",
            mesh: &cube,
            transform: Transform { location: [1.0, 0.0, 0.0], rotation_euler: [0.0; 3], scale: [1.0; 3] },
            parent: None,
            collection: Some("Props"),
            material_indices: &[0],
            modifiers: &hero_mods,
        },
        BlendMeshSpec {
            name: "Orb",
            mesh: &child,
            transform: Transform { location: [0.0, 0.0, 3.0], rotation_euler: [0.0; 3], scale: [1.0; 3] },
            parent: Some("Hero"),
            collection: Some("Props"),
            material_indices: &[1],
            modifiers: &[],
        },
    ];
    let cameras = [BlendCameraSpec {
        name: "MainCam",
        transform: Transform { location: [5.0, -5.0, 4.0], rotation_euler: [1.1, 0.0, 0.785], scale: [1.0; 3] },
        lens_mm: 35.0,
        sensor_width_mm: 36.0,
        orthographic: false,
        ortho_scale: 6.0,
        clip_start: 0.1,
        clip_end: 200.0,
        parent: None,
        collection: Some("Rig"),
    }];
    let lights = [BlendLightSpec {
        name: "KeySun",
        transform: Transform { location: [0.0, 0.0, 10.0], rotation_euler: [0.5, 0.2, 0.0], scale: [1.0; 3] },
        kind: BlendLightKind::Sun,
        color: [1.0, 0.95, 0.85],
        energy: 4.5,
        radius: 0.1,
        parent: None,
        collection: Some("Rig"),
    }];

    for (fname, compress) in [("full_raw.blend", false), ("full_zstd.blend", true)] {
        let bytes = export_full_blend_scene(&BlendFullScene {
            fps: 30,
            compress_zstd: compress,
            materials: &mats,
            meshes: &meshes,
            cameras: &cameras,
            lights: &lights,
            armatures: &[],
            actions: &[],
            constraints: &[],
            nla_strips: &[],
            drivers: &[],
            geo_node_trees: &[],
            grease_pencils: &[],
        })
        .unwrap();
        let p = dir.join(fname);
        fs::write(&p, &bytes).unwrap();
        // Verify Rust reader round-trips our own output!
        let parsed = BlendFile::from_bytes(&bytes).unwrap();
        assert_eq!(parsed.extract_meshes().len(), 2);
    }
    println!("ok");
}

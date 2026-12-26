#![forbid(unsafe_code)]
//! W273 differential runner for `dna.sdna`: standalone template-free Blender 5.2.2 LTS `.blend`
//! (multi-object, parent/child hierarchy, modifiers, named collection, Zstd) + live DNA1 parity check.
use aether_dna::{
    export_full_blend_scene, BlendFile, BlendFullScene, BlendMaterialSpec, BlendMeshSpec,
    BlendModItem,
};
use aether_geometry::Mesh;
use aether_math::Transform;
use std::fs;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out_raw = Path::new(&args[0]);
    let out_zstd = Path::new(&args[1]);
    let ref_blend = Path::new(&args[2]);

    let parent_mesh = Mesh::create_box("ParentBox", [2.0, 2.0, 2.0]);
    let child_mesh = Mesh::create_box("ChildBox", [1.0, 1.0, 1.0]);
    let mats = [BlendMaterialSpec {
        name: "RedMat",
        base_color: [0.8, 0.2, 0.1, 1.0],
        metallic: 0.25,
        roughness: 0.4,
    }];
    let parent_mods = [BlendModItem::Bevel { name: "HeroBevel", width: 0.15, segments: 2 }];
    let child_mods = [BlendModItem::Subsurf { name: "ChildSub", levels: 1, render_levels: 2 }];
    let meshes = [
        BlendMeshSpec {
            name: "ParentObj",
            mesh: &parent_mesh,
            transform: Transform { location: [1.0, 2.0, 3.0], rotation_euler: [0.0, 0.0, 0.0], scale: [1.0, 1.0, 1.0] },
            parent: None,
            collection: Some("PropsCol"),
            material_indices: &[0],
            modifiers: &parent_mods,
        },
        BlendMeshSpec {
            name: "ChildObj",
            mesh: &child_mesh,
            transform: Transform { location: [0.0, 0.0, 2.5], rotation_euler: [0.0, 0.0, 0.0], scale: [1.0, 1.0, 1.0] },
            parent: Some("ParentObj"),
            collection: Some("PropsCol"),
            material_indices: &[0],
            modifiers: &child_mods,
        },
    ];
    let make = |compress_zstd| BlendFullScene {
        fps: 30,
        compress_zstd,
        materials: &mats,
        meshes: &meshes,
        cameras: &[],
        lights: &[],
        armatures: &[],
        actions: &[],
        constraints: &[],
        nla_strips: &[],
        drivers: &[],
        geo_node_trees: &[],
        grease_pencils: &[],
    };
    let raw = export_full_blend_scene(&make(false)).unwrap();
    let zstd = export_full_blend_scene(&make(true)).unwrap();
    fs::write(out_raw, &raw).unwrap();
    fs::write(out_zstd, &zstd).unwrap();

    // Compare embedded blender522.sdna against the live DNA1 block emitted by Blender 5.2.2 LTS.
    let loaded_raw = BlendFile::open(out_raw).unwrap();
    let loaded_zstd = BlendFile::open(out_zstd).unwrap();
    let live_ref = BlendFile::open(ref_blend).unwrap();
    let key_structs = ["Object", "Mesh", "Collection", "BevelModifierData", "SubsurfModifierData", "Scene"];
    let mut layout_diffs = Vec::new();
    for sname in key_structs {
        let a = loaded_raw.sdna.get_struct(sname).unwrap();
        let b = live_ref.sdna.get_struct(sname).unwrap();
        if a.size != b.size || a.fields.len() != b.fields.len() {
            layout_diffs.push(format!("{sname}: size {} vs {}", a.size, b.size));
        } else {
            for (fa, fb) in a.fields.iter().zip(&b.fields) {
                if fa.field_name != fb.field_name || fa.offset != fb.offset || fa.size != fb.size {
                    layout_diffs.push(format!("{sname}.{}: off {} vs {}", fa.field_name, fa.offset, fb.offset));
                }
            }
        }
    }
    let diffs_json = layout_diffs
        .iter()
        .map(|s| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect::<Vec<_>>()
        .join(",");
    println!(
        "{{\"raw_bytes\":{},\"zstd_bytes\":{},\"raw_compressed\":\"{}\",\"zstd_compressed\":\"{}\",\"raw_objects\":{},\"zstd_objects\":{},\"live_sdna_structs\":{},\"embedded_sdna_structs\":{},\"key_struct_layout_diffs\":[{}]}}",
        raw.len(),
        zstd.len(),
        loaded_raw.header.compressed,
        loaded_zstd.header.compressed,
        loaded_raw.summary().objects.len(),
        loaded_zstd.summary().objects.len(),
        live_ref.sdna.structs.len(),
        loaded_raw.sdna.structs.len(),
        diffs_json
    );
}

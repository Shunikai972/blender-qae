#![forbid(unsafe_code)]
//! Wave 132: USDC recursive external composition, FBX pivots/constraints, Blosc ZLIB,
//! OpenEXR multipart deep/UINT/RLE/subsampled, and negative input validation.
use aether_io::usdc_composition::resolve_usdc_composition;
use aether_io::{
    blosc_decompress, evaluate_fbx_constraints, fbx_bone_local_matrix, import_exr_deep,
    import_exr_deep_multipart, import_exr_subsampled_scanline, import_fbx_binary,
    import_fbx_scene, import_glb_scene, import_usdc_binary, parse_vdb_header,
    zlib_compress_fixed_lz77, FbxBone, FbxConstraint, FbxScene,
};
use std::collections::BTreeMap;
use std::path::Path;

fn main() {
    let dir = std::env::args().nth(1).expect("usage: wave132_io <dir>");
    let root = Path::new(&dir);

    // 1. USDC external composition via caller-supplied resolver (no ambient FS inside parser).
    let mut layer_bytes = BTreeMap::<String, Vec<u8>>::new();
    let root_usdc_path = root.join("root_comp.usdc");
    let ref_usdc_path = root.join("ref_asset.usdc");
    let root_bytes = std::fs::read(&root_usdc_path).unwrap_or_default();
    let ref_bytes = std::fs::read(&ref_usdc_path).unwrap_or_default();
    if !ref_bytes.is_empty() {
        layer_bytes.insert("ref_asset.usdc".to_string(), ref_bytes.clone());
        layer_bytes.insert("./ref_asset.usdc".to_string(), ref_bytes);
    }
    let comp = resolve_usdc_composition(&root_bytes, &|k| layer_bytes.get(k).cloned(), 4).unwrap();

    // 2. FBX pivots & constraint evaluation (Position, Rotation, Parent, Aim, Scale).
    let bone_a = FbxBone {
        id: 1,
        name: "PivotBone".into(),
        parent: None,
        local_translation: [2.0, -1.0, 0.5],
        local_rotation_deg: [0.0, 0.0, 90.0],
        pre_rotation_deg: [15.0, 0.0, 0.0],
        post_rotation_deg: [0.0, 10.0, 0.0],
        rotation_pivot: [1.0, 0.5, 0.0],
        scaling_pivot: [0.0, 0.0, 0.0],
        rotation_order: 0,
        local_scale: [1.0, 1.0, 1.0],
    };
    let bone_b = FbxBone {
        id: 2,
        name: "TargetBone".into(),
        parent: None,
        local_translation: [10.0, 3.0, 4.5],
        local_rotation_deg: [0.0; 3],
        pre_rotation_deg: [0.0; 3],
        post_rotation_deg: [0.0; 3],
        rotation_pivot: [0.0; 3],
        scaling_pivot: [0.0; 3],
        rotation_order: 0,
        local_scale: [2.0, 2.0, 2.0],
    };
    let local_a = fbx_bone_local_matrix(&bone_a);
    let scene = FbxScene {
        constraints: vec![
            FbxConstraint {
                id: 10,
                name: "Pos50".into(),
                kind: "Position".into(),
                active: true,
                weight: 50.0,
                links: vec![("Constrained object (Child)".into(), 1), ("Source".into(), 2)],
            },
            FbxConstraint {
                id: 11,
                name: "Scale50".into(),
                kind: "Scale".into(),
                active: true,
                weight: 50.0,
                links: vec![("Constrained object (Child)".into(), 1), ("Source".into(), 2)],
            },
        ],
        meshes: vec![],
        bones: vec![bone_a, bone_b],
        clusters: vec![],
        anim_curves: vec![],
        materials: vec![],
        blend_shapes: vec![],
    };
    let solved = evaluate_fbx_constraints(&scene).unwrap();
    let solved_a = solved["PivotBone"];

    // 3. Blosc1 BLOSC_ZLIB (0x40) roundtrip test.
    let payload: Vec<u8> = (0..1024).map(|i| ((i / 4) % 97) as u8).collect();
    let z = zlib_compress_fixed_lz77(&payload);
    let mut blosc = Vec::with_capacity(24 + z.len());
    blosc.extend_from_slice(&[2, 1, 0x40 | 0x10, 4]); // v2, BLOSC_ZLIB, no split
    blosc.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    blosc.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    let total_cb = (20 + 4 + z.len()) as u32;
    blosc.extend_from_slice(&total_cb.to_le_bytes());
    blosc.extend_from_slice(&20u32.to_le_bytes());
    blosc.extend_from_slice(&(z.len() as u32).to_le_bytes());
    blosc.extend_from_slice(&z);
    let blosc_ok = blosc_decompress(&blosc, payload.len()).unwrap() == payload;

    // 4. Reject invalid/truncated inputs across every binary parser.
    let corrupt_ok = import_exr_deep(b"BAD").is_err()
        && import_exr_deep_multipart(b"BAD").is_err()
        && import_exr_subsampled_scanline(b"BAD").is_err()
        && import_fbx_binary(b"BAD").is_err()
        && import_fbx_scene(b"BAD").is_err()
        && import_glb_scene(b"BAD").is_err()
        && import_usdc_binary(b"BAD", "bad").is_err()
        && parse_vdb_header(b"BAD").is_err()
        && blosc_decompress(&blosc[..10], 1024).is_err();

    let mut prims: Vec<String> = comp
        .prim_types
        .iter()
        .map(|(k, v)| format!("\"{k}\":\"{v}\""))
        .collect();
    prims.sort();
    let unres: Vec<String> = comp.unresolved_assets.iter().map(|s| format!("\"{s}\"")).collect();
    println!(
        "{{\"usdc_prims\":{{{}}},\"usdc_unresolved\":[{}],\"fbx_local_a\":{local_a:?},\"fbx_solved_a\":{solved_a:?},\"blosc_zlib_ok\":{blosc_ok},\"corrupt_rejected\":{corrupt_ok}}}",
        prims.join(","),
        unres.join(","),
    );
}

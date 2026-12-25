# VALIDATION_WAVE118

## Objectif
Combler les principaux écarts d'importation I/O restants vérifiés directement contre **Blender 5.2.2 LTS** (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) :
1. **FBX binaire BlendShapes** (`Geometry/Shape` + `Deformer/BlendShapeChannel` `DeformPercent`).
2. **USDC `UsdShade` & `UsdSkel`** (`Principled_BSDF` PBR + `Skeleton` `joints`/`bindTransforms`/`restTransforms` + poids de skinning).
3. **OpenVDB v225 Mantaflow `velocity` `ZIP + ACTIVE_VALUES`** en `float32` (`Tree_vec3s_5_4_3`) et `half-float` (`Tree_vec3s_5_4_3_HalfFloat`).

## Fichiers modifiés / créés
- `crates/aether_io/src/fbx_import.rs` (`FbxBlendShape`, `FbxScene.blend_shapes`)
- `crates/aether_io/src/usdc.rs` (helpers Crate `pub(crate)`)
- `crates/aether_io/src/usdc_ext.rs` (nouveau : `import_usdc_shade_and_skel`, `UsdcMaterial`, `UsdcSkeleton`, `UsdcShadeSkel`)
- `crates/aether_io/src/vdb_dense.rs` (OpenVDB v224/v225, `comp=0..=3` `ZIP + ACTIVE_VALUES`, `RootNode` `vec3s` 12 B, `Tree_vec3s_5_4_3_HalfFloat` 6 B/voxel, détection `!is_half` sur le `cnt=0` des nœuds internes vides)
- `crates/aether_io/src/lib.rs` (ré-exports)
- `crates/aether_io/examples/wave118_io.rs` (nouveau)
- `tests/differential/verify_wave118.py` (nouveau)
- `mapping/wave118_parity_report.json` (nouveau)

## Résultats (`python tests/differential/verify_wave118.py` — **5/5 PASS**, `EXIT=0`)
- `fbx_binary_blendshape_talltop_and_deform_percent` : `TallTop`, indices `[1, 3, 5, 7]`, deltas `[0, 0, 0.75]` ×4, `deform_percent = 64.999998`.
- `usdc_usdshade_principled_bsdf_goldmat` : `GoldMat`, `diffuse = [0.9, 0.7, 0.2]`, `metallic = 0.85`, `roughness = 0.25`, `ior = 1.5`, `opacity = 1.0`.
- `usdc_usdskel_joints_transforms_and_skin_weights` : `joints = ["Root", "Root/Tip"]`, `bind1_z = 0.5`, `rest1_y = 0.5`, `ji_len = 8`, `jw_len = 8`.
- `openvdb_v225_mantaflow_vec3_f32_zip` : `dims = [16, 16, 16]`, `voxel_size = 0.125`, `nonzero = 501`, `max_mag = 8.77392`.
- `openvdb_v225_mantaflow_vec3_f16_zip` : `dims = [16, 16, 16]`, `voxel_size = 0.125`, `nonzero = 501`, `max_mag = 8.77318` (écart `7.4e-4` conforme à la quantification `binary16`).

## Limites connues
- OpenVDB Blosc non implémenté (décompression pure-Rust `ZIP`/`ACTIVE_VALUES` et `raw` vérifiées).
- EXR deep data / tiled et import de contraintes FBX (non exportées nativement par Blender) restent hors périmètre.

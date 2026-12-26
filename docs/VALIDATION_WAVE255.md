# Validation Vague 255 — `CameraData`, `NewGeometry`, `LightPath` & correctif `BsdfDiffuse` `1/π`

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Backend** : `wgpu 24.0.5` Vulkan (AMD Radeon RX 6600)
- **Rapport JSON** : `mapping/wave255_parity_report.json` (`15/15 PASS`, `0` échec)
- **Exemple / Test** : `crates/aether_render/examples/wave255_cam_geom_lp.rs`, `tests/differential/verify_wave255.py`

## Modifications

1. **`crates/aether_materials/src/shader_graph.rs`** : variantes additives non cassantes `ShaderNodeKind::CameraData`, `ShaderNodeKind::NewGeometry`, `ShaderNodeKind::LightPath` (aucun crate Codex ne matche `ShaderNodeKind` ; `aether_materials --lib` `4/4 PASS`).
2. **`crates/aether_render/src/gpu/pathtrace/tree.rs`** : helpers WGSL à la demande `CAMERA_DATA_WGSL` (`svm/camera.h:14-35`), `NEW_GEOMETRY_WGSL` (`svm/geometry.h:20-85`) et `LIGHT_PATH_WGSL` (`svm/light_path.h:14-106`, 14 sorties : drapeaux `0..7`, `Ray Length`, `Ray/Diffuse/Glossy/Transparent/Transmission Depth`).
3. **`crates/aether_render/src/gpu/pathtrace.rs`** : structure locale `RayInfo` passée à `shade(...)`, suivi exact des drapeaux et profondeurs de rebond (volume scatter, alpha/mix/transparent, glass, coat, thin-wall glass, transmission, hair Chiang/Huang, metal GGX, diffuse/specular, et rayons d'ombre `shadow_visibility` avec `LP_SHADOW = 2u`, `ray_depth = 1u`).
4. **Correctif réel découvert par `lp_shadow_passes`** : `pathtrace.rs:2701` appliquait `0.25` au lieu de `1/π` (`0.318309886`) en soleil direct sur `ShaderNodeBsdfDiffuse` (`surface.kind == 6u`, `roughness = 0.0`). Corrigé uniquement pour `surface.kind == 6u` (`select(0.25, 0.318309886, surface.kind == 6u)`), préservant `bump_g` et les rendus legacy `kind == 0u`.

## Résultats différentiels (`15/15 PASS`, `tol = 0.005`)

| Cas | Aether | Blender 5.2.2 LTS | Erreur max abs |
| --- | --- | --- | --- |
| `cam_view_vec` | `[0.502292, 0.497772, 0.999986]` | `[0.502155, 0.497819, 0.999987]` | `0.000137` |
| `cam_z_depth` | `4.235561` | `4.235247` | `0.000314` |
| `cam_dist` | `4.235679` | `4.235355` | `0.000324` |
| `geom_pos` | `[0.667582, 0.604540, 0.582650]` | `[0.666991, 0.604442, 0.582858]` | `0.000590` |
| `geom_normal` | `[0.637718, 0.054795, 0.681179]` | `[0.637718, 0.054795, 0.681179]` | **`1.87e-8`** |
| `geom_incoming` | `[0.460437, 0.003140, 0.539511]` | `[0.460573, 0.003125, 0.539465]` | `0.000136` |
| `geom_backfacing` | `1.0` | `1.0` | **`0.0`** |
| `lp_cam_ray` | `1.0` | `1.0` | **`0.0`** |
| `lp_ray_len` (`clip_start=1e-5`) | `4.235680` | `4.235343` | `0.000336` |
| `lp_refl_ray` | `1.0000001` | `1.0` | `1.00e-7` |
| `lp_refl_cam` | `0.0` | `0.0` | **`0.0`** |
| `lp_refl_ray_depth` | `1.0000001` | `1.0` | `1.00e-7` |
| `lp_refl_glossy_depth` | `1.0000001` | `1.0` | `1.00e-7` |
| `lp_shadow_blocks` | `0.0` | `0.0` | **`0.0`** |
| `lp_shadow_passes` | **`0.54018986`** | **`0.54018986`** | **`2.25e-9`** |

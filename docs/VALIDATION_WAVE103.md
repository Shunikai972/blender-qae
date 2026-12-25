# VALIDATION_WAVE103 — Importeur glTF 2.0 / `.glb` complet en pur Rust

- **Blender de référence** : `5.2.2 LTS`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`
- **Date** : 2026-12-24
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_io/src/gltf_import.rs` : `import_glb_scene` (multi-nœuds TRS/matrice hiérarchiques, multi-primitives, `POSITION`/`TEXCOORD_0`/indices `u8`/`u16`/`u32` ou non indexés, matériaux PBR `pbrMetallicRoughness`, validations strictes de bornes contre tout dépassement de chunk/buffer).
  - `crates/aether_io/examples/wave103_glb.rs` & `tests/differential/verify_wave103.py`.

## Différentiel Blender 5.2.2 LTS (`mapping/wave103_parity_report.json`)

- **`3 / 3 PASS — 0 FAIL`** :
  - `glb_crate_mesh_uv_transform` : `Crate`, `12` faces, `36` coins UV, translation `[3.0, 0.0, 0.0]`.
  - `glb_orb_mesh_uv_transform` : `Orb`, `168` faces, `504` coins UV, translation `[0.0, 2.0, 1.0]`.
  - `glb_pbr_materials` : `Copper` (`metallic=0.9`, `roughness=0.2`), `GlassMat` (`metallic=0.0`, `roughness=0.1`).

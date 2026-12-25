# VALIDATION_WAVE115 — Import pur Rust `.glb` textures PNG embarquées et morph targets (`ShapeKeys`)

- **Date** : 2026-12-24
- **Référence** : Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** : `crates/aether_io/src/gltf_import.rs`
  - Extraction des images binaires embarquées (`GlbImage`: `name`, `mime_type`, `bytes`) et liaison `GlbMaterial.base_color_image_index` via `textures[].source`.
  - Extraction des cibles morph (`targets[].POSITION`, `extras.targetNames`, `weights`) converties en `Mesh.shape_keys` (`Basis` + formes relatives).
- **Résultats (`tests/differential/verify_wave115.py` → `mapping/wave115_parity_report.json`) : `2 / 2 PASS`** :
  - `glb_embedded_png_texture_import` : `CheckerTex` (`image/png`, `260` B, magic PNG valide, `base_color_image_index = 0`).
  - `glb_morph_target_shapekey_import` : `Basis` (`1.0`, delta `0.0`) + `StretchZ` (`0.40000001`, delta max **`0.750000`** exact).
- **Non-régressions** : `verify_wave103.py` **`3/3 PASS`**, `verify_wave109.py` **`5/5 PASS`**.

# Validation — Vague 264 (`aether_io::obj_mtl` — roundtrip bidirectionnel OBJ/MTL/couleurs sRGB)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), zéro dépendance externe ajoutée.

## Implémentation & conformité `upstream/blender/source/blender/io/wavefront_obj/`
- Nouveau module `crates/aether_io/src/obj_mtl.rs` (câblé via `pub mod obj_mtl;` dans `crates/aether_io/src/lib.rs`) :
  - Support complet `mtllib`, `usemtl`, `s 0`/`s 1`, `vt`, `vn`, indices négatifs, propriétés PBR MTL (`Kd`, `Ks`, `Ka`, `Ke`, `Ns`, `Ni`, `d`/`Tr`, `illum`, `Pm`, `Pr`, `Ps`, `Pcr`, `map_*`, `norm`, `bump`).
  - Conversion exacte IEC 61966-2-1 `linear_to_srgb` à l'export (`obj_export_file_writer.cc:304-306`) et `srgb_to_linear` à l'import (`obj_import_file_reader.cc:99-101`).
  - Émission de `s 0`/`s 1` et omission de `vn` lorsque le maillage contient des faces plates afin de respecter `obj_import_mesh.cc:235-254` (`set_face_sharpness = !has_normals()`), garantissant un roundtrip exact des drapeaux `use_smooth`.

## Fichiers ajoutés
- `crates/aether_io/src/obj_mtl.rs`
- `crates/aether_io/examples/wave264_obj_mtl.rs`
- `tests/differential/verify_wave264.py`
- `mapping/wave264_parity_report.json`

## Vérification
- `cargo test -p aether_io --lib --offline --quiet` : **EXIT 0** — **73/73 PASS** (`0.04s`).
- `python tests/differential/verify_wave264.py` : **EXIT 0** — **21/21 PASS, 0 FAIL** (`Blender → AETHER → Blender` : sommets, faces, UV, matériaux, alpha MTL, groupes smooth `3/3`, couleurs sRGB `roundtrip.rust_vs_blender_colors < 1e-6`, tolérance `2e-4` vs source justifiée par l'arrondi `%.4f` de Blender).

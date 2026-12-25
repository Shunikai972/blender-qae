# Validation Wave 144 — OpenEXR SDK Deep Multipart, Thumbnail `.blend` Live, Multi-Images Shader GPU

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Périmètre** :
  1. Fixture C++ réelle générée avec le SDK OpenEXR de Blender (`upstream/blender/lib/windows_x64/openexr`, compilée via MSVC `target/win-build/VC/Tools/MSVC/14.44.35207/bin/Hostx64/x64/cl.exe` et exécutée avec `target/blender522/install/blender.shared`) : fichier multipart `deepscanline` 4×2 à 2 parties (`deep_rle` en `RLE_COMPRESSION` avec canaux `FLOAT Z`, `HALF A`, `UINT ID`, et `deep_zips` en `ZIPS_COMPRESSION` avec `FLOAT Z`), incluant un pixel vide `(1, 0)`. Décodé en pur Rust par `aether_io::exr_deep::import_exr_deep_multipart`.
  2. Extraction réelle d'une miniature `TEST` depuis le fichier Zstd officiel Blender 5.2.2 LTS `geometry_nodes_essentials.blend` en pur Rust via `aether_dna::extract_blend_thumbnail`.
  3. Support **multi-images par objet** dans le compilateur WGSL (`crates/aether_render/src/gpu/pathtrace/tree.rs` : `compile_tree_multi`, `compile_shader_trees_multi_image`, `render_gpu_shader_trees_multi_image`, test `naga` `multi_image_per_object_binds_distinct_atlas_rects`).
- **Résultats** (`mapping/wave144_parity_report.json`) : **2/2 PASS**
  - `openexr_sdk_multipart_deep_rle_zips` : `err_z0 = 0.0`, `err_a0 = 0.0` (half-float), `err_z1 = 0.0`, `id_exact = true`, `offsets = [0, 1, 1, 4, 5, 7, 10, 11, 13]`
  - `live_blender_blend_test_thumbnail_decode` : `geometry_nodes_essentials.blend` (`128×67`, `34304` octets RGBA8, checksum `2186880`)
- **Tests Cargo** : `aether_render --all-features` **`14/14 PASS`** (0 avertissement).

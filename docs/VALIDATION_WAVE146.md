# Validation Wave 146 — OpenEXR SDK Deep Tiled, Library Override `.blend`, Animation USDC Multi-Prim & Groupes Shader

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Périmètre** :
  1. Fixture C++ `DEEPTILED` réelle ([wave146_exr_tiled_gen.cpp](file:///<AETHER_ROOT>/tests/wave146_exr_tiled_gen.cpp)) `4×3`, tuiles `3×2` (tuiles de bord partielles `1×2`, `3×1`, `1×1`, pixel vide `(3, 2)`), `NO_COMPRESSION` (`FLOAT Z`, `HALF A`, `UINT ID`) + `ZIPS_COMPRESSION` (`FLOAT Z`) → décodé en pur Rust par `import_exr_deep_multipart`.
  2. Lecteur pur Rust de bibliothèques `LI` et surcharges `ID.override_library` ([override_lib.rs](file:///<AETHER_ROOT>/crates/aether_dna/src/override_lib.rs)) testé contre un vrai `override.blend` Blender 5.2.2 LTS liant `lib.blend`.
  3. Importeur pur Rust d'animation USDC multi-prim ([usdc_anim.rs](file:///<AETHER_ROOT>/crates/aether_io/src/usdc_anim.rs)), gérant `DoubleVector` (`tid=48`), `FloatVector` (`tid=47`), et les vecteurs `Vec3d`/`Vec3f` *inline* `[i8; 3]` (`tid=23/24`) de USD Crate 0.8.0.
  4. Expansion récursive de groupes de nœuds shader ([shader_group.rs](file:///<AETHER_ROOT>/crates/aether_materials/src/shader_group.rs)) avec détection de cycles et profondeur bornée (`aether_materials` `4/4 PASS`).
- **Résultats différentiels** (`mapping/wave146_parity_report.json`) : **3/3 PASS**
  - `openexr_sdk_deeptile_multipart_none_zips` : `err_z0 = 0.0`, `err_a0 = 0.0`, `err_z1 = 0.0`, `id_exact = true`
  - `live_blender_library_override_decode` : `lib.blend` (`//lib.blend`), override `OB LibCube` (`props=true`, `location=[3.5, -1.25, 2.0]`)
  - `usdc_multi_prim_animation_import_vs_blender` : `6` pistes extraites sur `/root/BoxA` et `/root/BoxB`, erreur max **`0.0`**

# Validation W273 — A5 Rigs, Animation, DNA & I/O Parity

Cible de référence : `Blender 5.2.2 LTS` (`hash d13f752e3b9c`).
Périmètre : `crates/aether_io`, `crates/aether_rigging`, `crates/aether_dna`, `crates/aether_animation`, `tests/differential/verify_w273_*.py`, `mapping/w273_*_parity_report.json`.
Aucune nouvelle dépendance Cargo (`Cargo.toml`/`Cargo.lock` inchangés), `#![forbid(unsafe_code)]`, 0 avertissement.

## Résultats Cargo (`--target-dir target/sub_io_rig`)

`cargo test --offline --target-dir target/sub_io_rig --lib -p aether_io -p aether_rigging -p aether_dna -p aether_animation --quiet` :
- 4 suites exécutées (`2 + 7 + 73 + 2`), **84/84 PASS, 0 FAIL, 0 ignored**, code de sortie `0`.

## Résultats différentiels W273 (105/105 PASS)

| Suite | Rapport | Résultat | Erreur max | Notes |
|---|---|---:|---:|---|
| `verify_w273_drivers.py` | `mapping/w273_drivers_parity_report.json` | 19/19 PASS | `1.21e-8` | AST paresseux (`1.0 / 0.0 if False else 2.0`, `x if False else 2.0`), court-circuit `and`/`or`/chaînes, modulo float Python, erreurs actives/syntaxe/injection rejetées. |
| `verify_w273_other_io.py` | `mapping/w273_other_io_parity_report.json` | 31/31 PASS | `2.48e-9` | Roundtrip Blender ↔ AETHER : `PC2`, `MDD`, `STL` bin/ASCII, `PLY` bin LE/ASCII (avec propriétés extra sur cube 14 sommets couture) + 12 gardes durcissement (truncation, overflow, NaN, OOB). |
| `verify_w273_fbx.py` | `mapping/w273_fbx_parity_report.json` | 10/10 PASS | `3.20e-5` | `fbx.multilayer` (poids, mute, solo, `BlendMode`, accumulation rot/scale + ordre `Connections`), `fbx.blends.inbetween` (`FullWeights=[50,100]` piecewise `ufbx.c`, importé par `wm.fbx_import`), `fbx.normals.smooth` (éventails lisses partagés + auto-split `1 - 1e-4` vs `me.corner_normals`). |
| `verify_w273_usd.py` | `mapping/w273_usd_parity_report.json` | 8/8 PASS | `1.79e-8` | LIVRPS (`variantSet` imbriqué, `payload` chargé/non chargé, `inheritPaths`, `specializes`, `active=false`), `UsdSkel` remap (`geomBindTransform`, `skel:joints` permuté, `elementSize=2`), `BlendShape` clairsemé + `inbetweens:half`. |
| `verify_w273_gltf.py` | `mapping/w273_gltf_parity_report.json` | 21/21 PASS | `2.38e-8` | Roundtrip bidirectionnel : `KHR_materials_emissive_strength`, `KHR_materials_clearcoat`, `KHR_materials_transmission`, `KHR_materials_ior`, `KHR_texture_transform`, `KHR_lights_punctual` + rejet extension requise inconnue. |
| `verify_w273_dna.py` | `mapping/w273_dna_parity_report.json` | 16/16 PASS | `0.0` | `.blend` autonome (raw + Zstd) : multi-objets, parent/enfant, `Bevel` + `Subsurf`, collection `PropsCol`, matériau + comparaison `DNA1` live sur 6 structs clés (`Object`, `Mesh`, `Collection`, `BevelModifierData`, `SubsurfModifierData`, `Scene`). |
| `verify_w273_freestyle.py` | `mapping/w273_freestyle_parity_report.json` | 17/17 PASS | `9.07e-5 px` | View map Freestyle avec occlusion BVH (`aether_geometry::Bvh`), silhouettes/plis/frontières/non-manifold, découpage occlusion partielle (`vis|hid|vis`), tri profondeur peintre et styles SVG (`stroke`, `stroke-width`, `stroke-opacity`, `stroke-dasharray`) vs `world_to_camera_view` + `scene.ray_cast`. |

## Bugs réels corrigés

1. `crates/aether_rigging/src/constraints.rs` :
   - Évaluation anticipée du ternary `t_val` avant lecture de `if cond else ...` → refactorisé en AST + évaluation paresseuse (`eval_ast`).
   - Signe du modulo float Python incorrect (`1.0 % -3.0` donnait `-1.0` au lieu de `-2.0`).
2. `crates/aether_io/src/{pc2.rs,mdd.rs,lib.rs}` :
   - Risques d'overflow entier sur les calculs de taille (`nf * nv * 12`, `tri_count * 50`) et absence de validation `is_finite()` / troncature sur `PLY` ASCII.
   - Ajout de `export_stl_ascii`, `export_ply_binary_le`, `import_ply_binary` (LE/BE, propriétés arbitraires).
3. `crates/aether_io/src/usdc_composition.rs` :
   - `SdfPayload` lisait à tort un compteur `customData` (`u64`) réservé à `SdfReference` (écart réel de 8 octets observé sur `PXR-USDC` 5.2.2 LTS).
4. `crates/aether_io/src/codex_rigs/usdc_skel_anim.rs` :
   - `Matrix4d` scalaire encodé avec `tid = 15` (OpenUSD `Sdf/crateDataTypes.h`), pas `34`.
5. `crates/aether_io/src/codex_rigs/blender_normals.rs` :
   - Absence du découpage automatique d'arêtes vives à `LNOR_SPACE_TRIGO_THRESHOLD = 1.0 - 1e-4` (`mesh_normals.cc:1505-1538`), qui provoquait un écart de `0.589` sur normales divergentes face à Blender 5.2.2 LTS.

## Statut honnête des 13 entrées `PARTIAL` de `mapping/codex_w2_rigs_ledger.json`

Le registre `mapping/codex_w2_rigs_ledger.json` n'est pas modifié ici (hors périmètre) et compte **13** entrées `PARTIAL` :

- `rigging.drivers` : vérifié `NUMERICAL_MATCH` (19/19, `1.21e-8`).
- `io.other` : vérifié `NUMERICAL_MATCH` borné (31/31, `2.48e-9` ; interpolation sub-frame PC2/MDD et export couleurs/UV PLY non certifiés).
- `fbx.normals.smooth` : vérifié `NUMERICAL_MATCH` borné (10/10 avec multilayer/inbetween, `3.20e-5`).
- `fbx.multilayer` : vérifié `NUMERICAL_MATCH` borné contre formule `ufbx.c` + chargement `wm.fbx_import` (poids animés / bypass par propriété non certifiés).
- `fbx.blends.inbetween` : vérifié `NUMERICAL_MATCH` borné contre formule `ufbx.c` + chargement `wm.fbx_import` (`import_scene.fbx` Python refuse toujours `#84111`).
- `usd.comp.variant` : vérifié `EXACT_MATCH` borné (scalaires LIVRPS + nested variants + payload chargé/non chargé + inherits + specializes + `active=false` ; `instanceable`/`relocates`/`clips` généraux restent ouverts).
- `usd.skel.remap` : vérifié `NUMERICAL_MATCH` borné (4/4, `1.79e-8` vs PXR `GfMatrix4d`).
- `usd.skel.inbetween` : vérifié `EXACT_MATCH` borné (1/1, `0.0` sur delta clairsemé + `inbetweens:half`).
- `gltf.extensions` : vérifié `NUMERICAL_MATCH` borné (21/21, `2.38e-8`, 6 extensions KHR + `KHR_mesh_quantization` W2-R10 ; autres extensions matériaux/Draco non couvertes).
- `dna.sdna` : vérifié `EXACT_MATCH` borné sur écriture autonome 64-bit Blender 5.2.2 (raw + Zstd + diff `DNA1` live sur 6 structs clés ; régénération C-header automatique et évolution 32/64 générique restent `PARTIAL`).
## Mise à jour `w273_freestyle`

- Ajout dans `crates/aether_io/src/svg_freestyle.rs` (sans toucher `lib.rs` ni `Cargo.toml`) : `FreestyleEdgeKind`, `FreestyleStyle`, `FreestyleSegment`, `FreestyleViewMapOptions`, `build_view_map`, `export_svg_view_map`, `export_svg_styled`.
- Test unitaire `svg_freestyle` : **3/3 PASS** (`0.00s`, 0 warning ; `aether_io --lib` passe à 74 tests).
- Vérificateur différentiel `tests/differential/verify_w273_freestyle.py` : **17/17 PASS, 0 FAIL**, `max_proj_err = 9.074e-05 px` (`mapping/w273_freestyle_parity_report.json`), total W273 A5 : **122/122 PASS** sur 7 suites.
- Statut honnête `io.freestyle` : **`NUMERICAL_MATCH` borné** (view map multi-mesh BVH par échantillonnage d'arêtes, découpage vis/hid, tri profondeur et styles SVG ; pas d'intersections surface-surface analytiques `FEdgeX` ni de chaînage/modificateurs de trait procéduraux Blender).

- `io.obj_mtl` : toujours `PARTIAL` (non touché en W273 ; déjà couvert par `verify_wave264.py` existant).
- `io.images` : toujours `PARTIAL` (non touché en W273 ; DPX10 couvert précédemment, AVIF/JPEG2000/WebP absents).

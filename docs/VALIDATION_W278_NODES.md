# Validation Wave 278 — Remaining `FunctionNode*` & `TextureNode*` Parity

Référence : **Blender 5.2.2 LTS** (hash `d13f752e3b9c`), évalué en headless (`--background --factory-startup --python-exit-code 1 --python <tmp_script>`) via vrais modificateurs Geometry Nodes (`evaluated_get(depsgraph).to_mesh()`, `mod.node_warnings` pour la lecture exacte de chaînes UTF-8 via `GeometryNodeWarning`) et `bpy.data.textures.new(..., type='NONE').evaluate(co)`.

Périmètre strict : `crates/aether_nodes/` (`#![forbid(unsafe_code)]`, 0 nouvelle dépendance Cargo, 0 avertissement), `tests/differential/verify_w278_*.py`, `mapping/w278_*_parity_report.json`, `docs/VALIDATION_W278_NODES.md`.

## Synthèse des résultats

| Lot | Module(s) Rust | Pilote | Vérificateur | Rapport | Nœuds | Cas | `max_abs_error` |
|---|---|---|---|---|---:|---:|---:|
| `func` | `crates/aether_nodes/src/w278_func.rs` (+ audit des noyaux existants `codex_w2/{math,functions,dynamics,lists}.rs`) | `examples/w278_func.rs` | `tests/differential/verify_w278_func.py` | `mapping/w278_func_parity_report.json` | 37 | **46/46 PASS** | `9.537e-07` |
| `tex` | `crates/aether_nodes/src/w278_tex.rs`, `crates/aether_nodes/src/w278_tex_tables.rs` | `examples/w278_tex.rs` | `tests/differential/verify_w278_tex.py` | `mapping/w278_tex_parity_report.json` | 18 | **18/18 PASS** | `2.384e-07` |
| **Total W278** | | | | | **55 `bl_idname`** | **64/64 PASS** | **`9.537e-07`** |

### Régressions & checks Rust

- `cargo test --offline --target-dir target/sub_nodes -p aether_nodes --quiet` → **119/119 PASS** (16 lib + 103 tests d'intégration sur 17 binaires, 0 doc-test, 0 échec).
- `cargo check --offline --target-dir target/sub_nodes -p aether_nodes --all-targets` → **0 avertissement**.
- `tests/differential/verify_w272_func.py` → **33/33 PASS**, 0 échec.
- `tests/differential/verify_w272_tex.py` → **18/18 PASS**, 0 échec.

## Corrections et découvertes vérifiées sur `upstream/blender` & Blender 5.2.2 LTS

1. **`TextureNodeTexMusgrave` — inversion d'enum `TEX_FBM` / `TEX_HTERRAIN`** (`crates/aether_nodes/src/w278_tex.rs`) : le premier portage attribuait `3 = TEX_HTERRAIN` et `4 = TEX_FBM`. Vérifié contre `upstream/blender/source/blender/makesdna/DNA_texture_types.h:83-89` (`TEX_FBM = 3`, `TEX_HTERRAIN = 4`), corrigé et verrouillé par test unitaire (`w278_tex_smoke` : 0 octave → `0.0` pour `stype=3`, non nul pour `stype=4`).
2. **Tables exactes de `noise_c.cc`** (`crates/aether_nodes/src/w278_tex_tables.rs`) : `HASHPNTF` (768), `HASH_512` (512), `HASHVECTF` (768), `PERLIN_DATA_UB` (514 en `u8`, évitant l'indexation négative de `char` signé) et `PERLIN_DATA_V3` (514×3) extraites verbatim depuis `upstream/blender/source/blender/blenlib/intern/noise_c.cc`.
3. **`TextureNodeCurveRGB` & `TextureNodeCurveTime`** (`w278_tex.rs`) : portage fidèle de `calchandle_curvemap`, `BKE_curve_correct_bezpart`, `curvemap_make_table` (`CM_RESOL = 32`, `CM_TABLE = 256`), `curvemap_calc_extend` et `BKE_curvemapping_evaluateRGBF` (courbe combinée `cm[3]` appliquée avant `cm[0..3]`), validé sur courbes non linéaires `AUTO` et `VECTOR` (`max_abs_error = 2.384e-07` pour `CurveRGB`, `0.0` pour `CurveTime`).
4. **`TextureNodeAt` + remapping `tex_input_rgba`** : confirmé dans `node_texture_util.cc:92-97` que connecter `TextureNodeCoordinates` (`SOCK_VECTOR`) dans un socket `SOCK_RGBA` (`TextureNodeTranslate.Color`) applique `0.5 * v + 0.5` avant passage à `TextureNodeAt.Coordinates`. Concordance exacte (`max_abs_error = 0.0`).
5. **`TextureNodeTexNoise`** : `texture_procedural.cc:559` appelle `BLI_rng_thread_rand()` initialisé par `uint(clock())` (`blenlib/intern/rand.cc:186`). La sortie dépend du PRNG global et non de la coordonnée ; la formule d'extraction de bits et la quantification exacte sur le réseau `/27` (`depth = 2`) sont implémentées (`tex_noise_from_rand`) et vérifiées structurellement sur Blender (`[0.3333, 0.0, 0.1481, 0.0, 0.1111, 0.0]`, tous multiples exacts de `1/27`).
6. **`FunctionNodeTrimString`** : confirmé dans `node_fn_trim_string.cc:49-60` que Blender laisse `start = 0, end = len` lorsque tous les caractères sont à rogner (ex. `"   "` → `"   "`). `codex_w2/functions.rs` reproduit déjà exactement ce comportement.
7. **Couverture d'évaluation réelle pour `FunctionNode*`** :
   - Les sorties `STRING` (`FormatString`, `InputSpecialCharacters`, `InputString`, `ReplaceString`, `ReverseString`, `SetStringCase`, `SliceString`, `SplitString`, `TrimString`, `ValueToString`) ont été extraites directement depuis Blender via `GeometryNodeWarning` (`mod.node_warnings` sur le modificateur source).
   - `FunctionNodeSplitString` a été vérifié via `GeometryNodeListLength(data_type="STRING")` et `GeometryNodeListGetItem(socket_type="STRING")`.
   - `FunctionNodeMatrixSVD` a été vérifié sur matrice plein rang et matrice singulière (reconstruction `U diag(S) V^T` + orthogonalité `U^T U = V^T V = I` à `<= 5.28e-07`, valeurs singulières à `<= 9.54e-07`).

## Éléments honnêtement classés `CONTEXT_REQUIRED` / limites résiduelles

- **`FunctionNodeInputIntVector`** : pure constante `mf::CustomMF_Constant<int2/int3>` (`node_fn_input_int_vector.cc`). Dans Blender 5.2.2 LTS Geometry Nodes, aucun nœud consommateur ne déclare d'entrée `INT_VECTOR` (sondage exhaustif des nœuds `GeometryNode*`, `FunctionNode*`, `ShaderNode*` → 0 résultat). Contrat RNA (`vector_dimensions` 2 et 3, `vector`, socket `INT_VECTOR`) vérifié en direct et conforme à `codex_w2/dynamics.rs`.
- **`TextureNodeTexNoise`** : non déterministe inter-exécutions côté Blender car amorcé par `clock()` (`CLOCK_SEEDED_RNG_VERIFIED_STRUCTURALLY`).
- **`TextureNodeViewer`** : puits d'aperçu UI sans effet sur `tex.evaluate()` (`CONTEXT_REQUIRED_UI_PREVIEW_SINK`, vérifié sans effet de bord à `1.19e-08`).
- **`TextureNodeImage` & `TextureNodeTexture`** : requièrent un datablock externe (`Image` / `Tex`) au runtime ; implémentés (`tex_image_sample`, `tex_texture_wrap`) et vérifiés en direct dans Blender 5.2.2 LTS avec une image float 2×2 en mémoire et une texture `CLOUDS` (`max_abs_error = 0.0` et `8.94e-08`).
- **`TextureNodeGroup`** : vérifié en direct avec un sous-graphe `TextureNodeTree` contenant un `TextureNodeChecker` rouge/bleu (`max_abs_error = 0.0`).
- **Sous-modes `TextureNodeTex*` non exposés en RNA** : `TextureNodeTex*` encapsulent une structure interne `Tex` non exposée via propriétés RNA Python sur le nœud. Les valeurs par défaut exécutables de Blender 5.2.2 LTS ont été vérifiées en différentiel direct ; les variantes additionnelles (`Blend` `QUAD`/`EASE`/`DIAG`/`SPHERE`/`HALO`/`RAD`, `Wood` `BAND`/`RING`/`RINGNOISE` + `SAW`/`TRI`, `Marble` `SHARP`/`SHARPER`, `Stucci` `WALLIN`/`WALLOUT`, `Musgrave` `RIDGEDMF`/`HYBRIDMF`/`FBM`/`HTERRAIN`, `Voronoi` `COL1`/`COL2`/`COL3` et métriques `0..=6`, `Clouds` couleur) sont portées directement depuis `texture_procedural.cc` et `noise_c.cc` (dont `TEX_FBM`/`TEX_HTERRAIN` couvert par test unitaire).

## Liste exhaustive des `bl_idname` vérifiés (55)

- **`FunctionNode*` (37)** : `FunctionNodeAlignEulerToVector`, `FunctionNodeAxesToRotation`, `FunctionNodeBitMath`, `FunctionNodeCombineColor`, `FunctionNodeCombineMatrix`, `FunctionNodeCombineTransform`, `FunctionNodeFindInString`, `FunctionNodeFloatToInt`, `FunctionNodeFormatString`, `FunctionNodeInputBool`, `FunctionNodeInputColor`, `FunctionNodeInputInt`, `FunctionNodeInputIntVector`, `FunctionNodeInputMenu`, `FunctionNodeInputRotation`, `FunctionNodeInputSpecialCharacters`, `FunctionNodeInputString`, `FunctionNodeInputVector`, `FunctionNodeInvertRotation`, `FunctionNodeMatchString`, `FunctionNodeMatrixSVD`, `FunctionNodeReplaceString`, `FunctionNodeReverseString`, `FunctionNodeRotateRotation`, `FunctionNodeRotationToAxisAngle`, `FunctionNodeRotationToEuler`, `FunctionNodeRotationToQuaternion`, `FunctionNodeSeparateColor`, `FunctionNodeSeparateMatrix`, `FunctionNodeSeparateTransform`, `FunctionNodeSetStringCase`, `FunctionNodeSliceString`, `FunctionNodeSplitString`, `FunctionNodeStringLength`, `FunctionNodeStringToValue`, `FunctionNodeTrimString`, `FunctionNodeValueToString`.
- **`TextureNode*` (18)** : `TextureNodeAt`, `TextureNodeCurveRGB`, `TextureNodeCurveTime`, `TextureNodeOutput`, `TextureNodeTexBlend`, `TextureNodeTexClouds`, `TextureNodeTexDistNoise`, `TextureNodeTexMagic`, `TextureNodeTexMarble`, `TextureNodeTexMusgrave`, `TextureNodeTexNoise`, `TextureNodeTexStucci`, `TextureNodeTexVoronoi`, `TextureNodeTexWood`, `TextureNodeGroup`, `TextureNodeImage`, `TextureNodeTexture`, `TextureNodeViewer`.

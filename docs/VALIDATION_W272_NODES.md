# Validation Wave 272 — Geometry, Function & Legacy Texture Nodes Parity

Référence : **Blender 5.2.2 LTS** (hash `d13f752e3b9c`) évalué via vrais modificateurs Geometry Nodes (`evaluated_get(depsgraph).to_mesh()`) et `texture.evaluate(co)` en headless (`--background --factory-startup`).

Périmètre : `crates/aether_nodes/` (`#![forbid(unsafe_code)]`, 0 nouvelle dépendance Cargo, 0 avertissement), `tests/differential/verify_w272_*.py`, `mapping/w272_*_parity_report.json`.

## Synthèse des résultats

| Lot | Module Rust | Pilote | Vérificateur | Rapport | Nœuds | Cas | `max_abs_error` |
|---|---|---|---|---|---:|---:|---:|
| A (`topo`) | `crates/aether_nodes/src/w272_topo.rs` | `examples/w272_topo.rs` | `tests/differential/verify_w272_topo.py` | `mapping/w272_topo_parity_report.json` | 18 | **60/60 PASS** | `2.384e-07` |
| B (`curves`) | `crates/aether_nodes/src/w272_curves.rs` | `examples/w272_curves.rs` | `tests/differential/verify_w272_curves.py` | `mapping/w272_curves_parity_report.json` | 18 | **33/33 PASS** | `8.910e-07` |
| C (`func`) | `crates/aether_nodes/src/w272_func.rs` | `examples/w272_func.rs` | `tests/differential/verify_w272_func.py` | `mapping/w272_func_parity_report.json` | 23 | **33/33 PASS** | `7.984e-07` |
| D (`tex`) | `crates/aether_nodes/src/w272_tex.rs` | `examples/w272_tex.rs` | `tests/differential/verify_w272_tex.py` | `mapping/w272_tex_parity_report.json` | 18 | **18/18 PASS** | `5.960e-08` |
| **Total** | | | | | **77 `bl_idname`** | **144/144 PASS** | **`8.910e-07`** |

Tests Cargo : `cargo test --offline --target-dir target/sub_nodes -p aether_nodes --lib --quiet` → **15/15 PASS**, 0 avertissement ; suite complète `cargo test --offline --target-dir target/sub_nodes -p aether_nodes --quiet` → **118/118 PASS** (15 lib + 103 tests d'intégration sur 17 binaires, 0 doc-test, 0 échec, 0 avertissement).

## Bugs réels identifiés et corrigés

1. **`GeometryNodeEdgesOfCorner`** (`catalog_geom.rs:134`) : retournait l'indice local du coin au lieu de `(Next Edge Index, Previous Edge Index)`. Corrigé par portage de `node_geo_mesh_topology_edges_of_corner.cc` dans `w272_topo.rs` et câblage prioritaire dans `eval_blender_node`.
2. **`GeometryNodeEdgesOfVertex` / `GeometryNodeCornersOfEdge` / `GeometryNodeInputMeshEdgeVertices`** (`catalog_geom.rs:60-133`) : tri par `Weights`, `Sort Index` négatif, sortie `Total`, `Vertex Index 2`, `Position 1/2` et `Corner Index` ajoutés dans `w272_topo.rs`.
3. **`GeometryNodeInputEdgeSmooth` / `GeometryNodeInputShadeSmooth` / `GeometryNodeSetShadeSmooth`** (`catalog_geom.rs:159`, `catalog.rs:839`) : `InputEdgeSmooth` lisait `face.smooth` au lieu de `!sharp_edge` ; `SetShadeSmooth` ignorait `Domain` (`FACE`/`EDGE`) et `Selection`. Corrigé selon `node_geo_input_edge_smooth.cc` et `node_geo_set_shade_smooth.cc`.
4. **`GeometryNodeMaterialSelection` / `GeometryNodeSetMaterial` / `GeometryNodeReplaceMaterial`** (`catalog_geom.rs:191-207`) : gestion complète des noms/slots matériaux (`material_slots`), slot par défaut `""` sur sélection partielle (`node_geo_set_material.cc`), et mise à jour de l'attribut `material_index` (`FACE`).
5. **`GeometryNodeScaleElements`** (`catalog.rs:417`) : mettait à l'échelle tous les sommets autour du centre de la bounding box au lieu de regrouper les îlots connectés sélectionnés (`FACE`/`EDGE`) et d'appliquer la moyenne de `Scale`/`Center`/`Axis` en modes `UNIFORM` et `SINGLE_AXIS` (`node_geo_scale_elements.cc`).
6. **`GeometryNodeReverseCurve`** (`catalog.rs:602`) : inversait tous les sommets globalement sans respecter les splines ni la sélection, et n'échangeait pas `handle_left`/`handle_right` ni `handle_type_left`/`handle_type_right`. Corrigé dans `w272_curves.rs` selon `CurvesGeometry::reverse_curves`.
7. **`GeometryNodeFilletCurve`** (`catalog_extra.rs:269`) : chanfrein linéaire fixe remplacé par le portage exact de `geometry/intern/fillet_curves.cc` (`POLY` et `BEZIER`, `Count`, `Limit Radius`, courbes ouvertes et cycliques).
8. **`GeometryNodeFillCurve`** (`catalog_geom.rs:296`) : ne produisait qu'une seule face naïve `(0..n)`. Remplacé par projection XY, règle `EVEN_ODD`/`NON_ZERO`, modes `TRIANGLES`/`NGONS`, pontage rayon +X des trous et ear-clipping tolérant aux sommets dupliqués de pont (zone exacte `32.0` sur carré avec trou vs Blender 5.2.2 LTS).
9. **`GeometryNodeCurveToPoints`** (`w272_curves.rs`) : transmission manquante de `Curve` + interpolation directe des tangentes/normales évaluées de la courbe source (`resample_curves.cc:192`) au lieu de redériver sur la polyligne rééchantillonnée.
10. **`GeometryNodeIndexOfNearest`** (`catalog.rs:758`, `w272_func.rs`) : ignorait `Group ID`, l'exclusion de soi-même et retournait `0` au lieu de `-1` pour un point isolé sans voisin (`kdtree_find_nearest_cb`).
11. **`GeometryNodeAttributeDomainSize` & `GeometryNodeGeometryToInstance`** (`w272_func.rs`) : prise en charge de `CURVE` (`Spline Count`), `POINTCLOUD`, `INSTANCE` (`Instance Count`) et entrées multiples `Geometry_*`.
12. **`TextureNodeMath` (`PINGPONG`)** (`w272_tex.rs`) : décalage `x = a - b` corrigé (`PINGPONG(1.7, 0.6) = 0.5` exact vs Blender 5.2.2 LTS).

*(Note : `FunctionNodeProjectPoint` dans `w2_math.rs` utilise bien `abs(w)`, confirmé en direct sur Blender 5.2.2 LTS : pour `w = -3` et `(4, 1, 3)` Blender retourne `[1.333333, 0.333333, 1.0]`, en accord avec `tests/codex_w2_nodes_r5.rs`.)*

## Note sur les `TextureNode*` hérités

16 des 18 `TextureNode*` demandés ont été vérifiés en direct via `bpy.data.textures.new().evaluate(co)` dans Blender 5.2.2 LTS (`TextureNodeOutput` mappe les sorties `VECTOR` via `0.5 * v + 0.5`). Les deux types hérités `TextureNodeCompose` et `TextureNodeDecompose` ne sont plus enregistrés dans Blender 5.2.2 LTS (`Error: Node type TextureNodeCompose undefined`) et sont implémentés/testés comme identités pack/unpack RGBA dans `w272_tex.rs`.

## Liste exhaustive des `bl_idname` vérifiés (77)

- **Lot A (18)** : `GeometryNodeEdgesOfVertex`, `GeometryNodeInputMeshEdgeVertices`, `GeometryNodeCornersOfEdge`, `GeometryNodeEdgesOfCorner`, `GeometryNodeOffsetCornerInFace`, `GeometryNodeInputEdgeSmooth`, `GeometryNodeInputShadeSmooth`, `GeometryNodeInputMaterialIndex`, `GeometryNodeMaterialSelection`, `GeometryNodeSetMaterial`, `GeometryNodeReplaceMaterial`, `GeometryNodeSplitEdges`, `GeometryNodeFlipFaces`, `GeometryNodeTriangulate`, `GeometryNodeScaleElements`, `GeometryNodeSetShadeSmooth`, `GeometryNodeSetPosition`, `GeometryNodeDeleteGeometry`.
- **Lot B (18)** : `GeometryNodeCurveLength`, `GeometryNodeSplineLength`, `GeometryNodeSplineParameter`, `GeometryNodeInputSplineCyclic`, `GeometryNodeInputSplineResolution`, `GeometryNodeCurveEndpointSelection`, `GeometryNodeCurveOfPoint`, `GeometryNodePointsOfCurve`, `GeometryNodeOffsetPointInCurve`, `GeometryNodeReverseCurve`, `GeometryNodeSetCurveRadius`, `GeometryNodeSetCurveTilt`, `GeometryNodeResampleCurve`, `GeometryNodeTrimCurve`, `GeometryNodeCurveToPoints`, `GeometryNodeFillCurve`, `GeometryNodeFilletCurve`, `GeometryNodeCurveSplineType`.
- **Lot C (23)** : `FunctionNodeCompare`, `FunctionNodeBooleanMath`, `FunctionNodeRandomValue`, `FunctionNodeHashValue`, `FunctionNodeIntegerMath`, `FunctionNodeRotateEuler`, `FunctionNodeRotateVector`, `FunctionNodeQuaternionToRotation`, `FunctionNodeEulerToRotation`, `FunctionNodeAxisAngleToRotation`, `FunctionNodeAlignRotationToVector`, `FunctionNodeMatrixMultiply`, `FunctionNodeInvertMatrix`, `FunctionNodeTransformPoint`, `FunctionNodeTransformDirection`, `FunctionNodeProjectPoint`, `FunctionNodeTransposeMatrix`, `FunctionNodeMatrixDeterminant`, `GeometryNodeSampleIndex`, `GeometryNodeFieldAtIndex`, `GeometryNodeIndexOfNearest`, `GeometryNodeGeometryToInstance`, `GeometryNodeAttributeDomainSize`.
- **Lot D (18)** : `TextureNodeChecker`, `TextureNodeBricks`, `TextureNodeDistance`, `TextureNodeInvert`, `TextureNodeMath`, `TextureNodeMixRGB`, `TextureNodeRGBToBW`, `TextureNodeHueSaturation`, `TextureNodeCombineColor`, `TextureNodeSeparateColor`, `TextureNodeCompose`, `TextureNodeDecompose`, `TextureNodeValToRGB`, `TextureNodeTranslate`, `TextureNodeScale`, `TextureNodeRotate`, `TextureNodeCoordinates`, `TextureNodeValToNor`.

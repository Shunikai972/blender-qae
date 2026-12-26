# Validation — Vague 263 (`aether_nodes` — parité différentielle Geometry Nodes Blender 5.2.2 LTS)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), tests différentiels contre de vrais modificateurs Geometry Nodes évalués par Blender depsgraph.

## Bogues réels corrigés contre `upstream/blender`
1. **`GeometryNodeBoundBox`** (`crates/aether_nodes/src/catalog.rs:744`) : la boîte englobante était centrée à `(0,0,0)` au lieu du centre réel `(bb.min + bb.max) * 0.5`.
2. **`GeometryNodeCurveSpiral`** (`crates/aether_nodes/src/catalog.rs:553`, réf. `node_geo_curve_primitive_spiral.cc:48-67`) : utilisait `res` points au lieu de `max(int(res * rotations), 1) + 1`, ignorait `Reverse` (sens horaire par défaut `-1.0`) et le cas `rotations == 0.0`.
3. **`GeometryNodeConvexHull`** (`crates/aether_nodes/src/catalog_extra.rs:78`) : émettait 12 triangles au lieu de fusionner les facettes coplanaires en n-gons convexes (3 quads + 6 tris = 9 faces comme Blender).
4. **`GeometryNodeInputMeshFaceArea`** (`crates/aether_nodes/src/catalog.rs:663`) : utilisait la somme d'un éventail de triangles au lieu de la formule de Newell (`area_poly_v3`, exacte sur les quads non planaires).

## Fichiers ajoutés
- `crates/aether_nodes/examples/wave263_geonodes.rs`
- `tests/differential/verify_wave263.py`
- `mapping/wave263_parity_report.json`

## Vérification
- `cargo test -p aether_nodes --lib --offline --quiet` : **EXIT 0** — **10/10 PASS**.
- `python tests/differential/verify_wave263.py` : **EXIT 0** — **40/40 PASS, 0 FAIL** (`CurveQuadraticBezier`, `CurveSpiral`, `CurveStar`, `CurveLength`, `BoundBox`, `ConvexHull`, `DualMesh`, `VertexNeighbors`, `CornersOfVertex`, `FaceIsPlanar`, `CornersOfFace`, `FaceOfCorner`, `VertexOfCorner`, `EdgeNeighbors`, `EdgeAngle`, `FaceArea`, `Island`).

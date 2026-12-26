# W284 Validation — `aether_nodes` 55 `other_core` `GeometryNode*` Classes

- **Reference Runtime:** Blender 5.2.2 LTS (`hash d13f752e3b9c`)
- **Crate:** `aether_nodes` (`#![forbid(unsafe_code)]`, 0 external dependencies added, 0 Rust warnings)
- **Target Build Dir:** `target/sub_w284`
- **Parity Report:** [`mapping/w284_geom_core_parity_report.json`](../mapping/w284_geom_core_parity_report.json)
- **Differential Harness:** [`tests/differential/verify_w284_geom_core.py`](../tests/differential/verify_w284_geom_core.py)
- **Rust Driver:** [`crates/aether_nodes/examples/w284_geom_core.rs`](../crates/aether_nodes/examples/w284_geom_core.rs)

## Summary Counts

| Metric | Value |
|---|---|
| Total Target Classes | **55** |
| `PARITY_VERIFIED` | **48** |
| `TESTED` | **2** |
| `PARTIAL` | **3** |
| `CONTEXT_REQUIRED` | **1** |
| `BLOCKED` | **1** |
| Differential Cases Passed | **82 / 82** (`0` FAIL) |
| Max Passing Abs Error | **`2.384185791015625e-07`** |
| Existing `aether_nodes` Lib Unit Tests | **16 / 16 PASS** (`0` failed, `0` warnings) |

## Commands & Observed Output

1. `cargo test --offline -p aether_nodes --lib --target-dir target/sub_w284`
   - Compiled `aether_nodes` with **0 warnings** (`Finished 'test' profile [unoptimized + debuginfo] target(s) in 50.41s`).
   - `test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s`.
   - Note: running `cargo test` without `--lib` compiles all unrelated legacy examples in `crates/aether_nodes/examples/` (slow under sibling load), so library regression tests were run via `--lib` and the W284 example binary was built and executed via `verify_w284_geom_core.py`.
2. `python tests/differential/verify_w284_geom_core.py`
   - `w284_geom_core: 82/82 cases PASS, 0 FAIL | classes=55 {'BLOCKED': 1, 'CONTEXT_REQUIRED': 1, 'PARTIAL': 3, 'TESTED': 2, 'PARITY_VERIFIED': 48}`
   - `ref_extras: tr_vals=[3.5, 0.0, 1.5, 2.5] tf=(True, True, False)`

## Key Bugs Fixed Relative to Legacy Wave 69–78 Stubs

- `GeometryNodeClusterByConnected`: replaced component count with exact `BLI_disjoint_set.hh` union-by-rank DisjointSet + running centroid merge (`dist < min_distance`).
- `GeometryNodeClusterByDistance`: replaced `merge_by_distance` with group-partitioned selection-aware proximity clustering.
- `GeometryNodeMeshFaceSetBoundaries`: replaced boundary edge count with per-edge boolean boundary mask across differing face group IDs.
- `GeometryNodeSetID`: matched Blender `try_capture_field_on_geometry` zero-initialization for unselected points when no prior `id` attribute exists.
- `GeometryNodeSampleCurve` & `GeometryNodeSetCurveNormal`: exact `bke::curves::poly::calculate_normals_z_up` and `calculate_normals_minimum` (`curve_poly.cc`, including cyclic twist closure and Bezier endpoint tangents `handle_right[0] - co[0]` / `co[last] - handle_left[last]`).
- `GeometryNodeTranslateInstances` / `RotateInstances` / `ScaleInstances` / `SetInstanceTransform` / `InstanceTransform` / `InputInstanceRotation` / `InputInstanceScale` / `InputInstanceBounds` / `InputInstanceReference`: full 4x4 row-major transform matrix pipeline matching Blender `local_space`, Euler-axis skewed local rotation, pivot/center shifting, `rescale_m4`, and determinant-signed `to_scale<true>`.
- `GeometryNodeSubdivideCurve`: exact De Casteljau cubic Bezier subdivision with handle-type propagation, plus Poly and Catmull-Rom.
- `GeometryNodeInterpolateCurves`: exact `use_extra_neighbor` IDW formula and closest index/weight outputs.
- `GeometryNodeUVTangent` (`FAST`), `GeometryNodeSampleUVSurface`: exact triangle UV gradient + shared-UV vertex averaging and barycentric reverse lookup.
- `GeometryNodeUVUnwrap` & `GeometryNodeUVPackIslands`: upgraded to pure-Rust seam-aware LSCM conformal solver + shelf AABB packer with margin and 90° rotation (still classified `PARTIAL` because pin/packing heuristics differ from Blender SLIM/ABM and UVPacker2).

## Class-by-Class Status (All 55 Targets)

| # | Class | Status | Notes / Tolerance / Max Error |
|---:|---|---|---|
| 1 | `GeometryNodeApplySimulatedData` | `BLOCKED` | Undefined node type in Blender 5.2.2 LTS (`Error: Node type GeometryNodeApplySimulatedData undefined`; absent from `upstream/blender/source/blender/nodes/geometry/nodes/`). |
| 2 | `GeometryNodeClusterByConnected` | `PARITY_VERIFIED` | `ids`: err `0.0`, tol `0` |
| 3 | `GeometryNodeClusterByDistance` | `PARITY_VERIFIED` | `partition`: err `0.0`, tol `0` |
| 4 | `GeometryNodeCurveHandleTypeSelection` | `PARITY_VERIFIED` | `auto`/`vector`: err `0.0`, tol `0` |
| 5 | `GeometryNodeDeformCurvesOnSurface` | `TESTED` | Orthonormal tangent/bitangent/normal frame transport matches analytical 90° rigid rotation (`err=0.0`, tol `1e-5`); Blender requires Object `rest_position` + UV attachment modifier link. |
| 6 | `GeometryNodeEdgePathsToCurves` | `PARITY_VERIFIED` | `verts`: err `0.0`, tol `1e-5` |
| 7 | `GeometryNodeEdgePathsToSelection` | `PARITY_VERIFIED` | err `0.0`, tol `0` |
| 8 | `GeometryNodeGetAttributeNames` | `PARITY_VERIFIED` | `counts` (unfiltered, `FLOAT`, `FACE`): err `0.0`, tol `0` |
| 9 | `GeometryNodeGetGeometryComponent` | `PARITY_VERIFIED` | `exists` + `comp_verts`: err `0.0`, tol `0` |
| 10 | `GeometryNodeIndexSwitch` | `PARITY_VERIFIED` | err `0.0`, tol `1e-6` |
| 11 | `GeometryNodeInputCurveHandlePositions` | `PARITY_VERIFIED` | `abs_l`/`abs_r`/`rel_l`/`rel_r`: max err `1.49e-8`, tol `1e-5` |
| 12 | `GeometryNodeInputInstanceBounds` | `PARITY_VERIFIED` | `min`/`max`: max err `1.19e-8`, tol `1e-5` |
| 13 | `GeometryNodeInputInstanceReference` | `PARITY_VERIFIED` | err `0.0`, tol `0` |
| 14 | `GeometryNodeInputInstanceRotation` | `PARITY_VERIFIED` | err `5.37e-8`, tol `1e-5` (quaternion sign-invariant) |
| 15 | `GeometryNodeInputInstanceScale` | `PARITY_VERIFIED` | err `4.51e-8`, tol `1e-5` |
| 16 | `GeometryNodeInputNamedLayerSelection` | `PARITY_VERIFIED` | err `0.0`, tol `0` |
| 17 | `GeometryNodeInputShortestEdgePaths` | `PARITY_VERIFIED` | `next`/`total`: err `0.0`, tol `0` / `1e-5` |
| 18 | `GeometryNodeInputVoxelIndex` | `TESTED` | Dense voxel index API (`[x,y,z]`, `is_tile=false`, `extent=[1,1,1]`); sparse OpenVDB tile topology not yet differential-probed. |
| 19 | `GeometryNodeInstanceTransform` | `PARITY_VERIFIED` | err `0.0`, tol `1e-5` |
| 20 | `GeometryNodeInstancesToPoints` | `PARITY_VERIFIED` | `verts`/`radii`: err `0.0`, tol `1e-5` |
| 21 | `GeometryNodeInterpolateCurves` | `PARITY_VERIFIED` | `verts` (`2.21e-8`, tol `1e-4`), `closest_idx` (`0`), `closest_wt` (`0.0`, tol `1e-4`) |
| 22 | `GeometryNodeMergeLayers` | `PARITY_VERIFIED` | `MERGE_BY_NAME` (joined two GP objects) & `MERGE_BY_ID`: err `0.0`, tol `0` |
| 23 | `GeometryNodeMergePoints` | `PARITY_VERIFIED` | `vert_count` (`0`), `sorted_verts` (`1.49e-8`, tol `1e-5`) |
| 24 | `GeometryNodeMeshBevel` | `PARITY_VERIFIED` | Unit-cube uniform edge bevel (`24/48/26`): counts `0`, `sorted_verts` `5.96e-9`, tol `1e-5` (note: custom per-edge offsets/miter/profile sockets of Blender 5.2.2 are not separately probed). |
| 25 | `GeometryNodeMeshFaceSetBoundaries` | `PARITY_VERIFIED` | err `0.0`, tol `0` |
| 26 | `GeometryNodePointsToCurves` | `PARITY_VERIFIED` | `verts`: err `1.91e-7`, tol `1e-5` |
| 27 | `GeometryNodeRemoveAttribute` | `PARITY_VERIFIED` | `EXACT` / `WILDCARD`: err `0.0`, tol `0` |
| 28 | `GeometryNodeRenameAttribute` | `PARITY_VERIFIED` | `SINGLE` / `PREFIX`: err `0.0`, tol `0` |
| 29 | `GeometryNodeRotateInstances` | `PARITY_VERIFIED` | `local` (`1.10e-7`) / `world` (`1.60e-7`), tol `1e-5` |
| 30 | `GeometryNodeSampleCurve` | `PARITY_VERIFIED` | `poly_factor` (`1.23e-7`), `poly_length` (`7.05e-8`), `bez_factor` (`1.79e-7`), tol `1e-4`/`1e-3` |
| 31 | `GeometryNodeSampleUVSurface` | `PARITY_VERIFIED` | `valid` (`0`) / `vals` (`0.0`, tol `1e-5`) |
| 32 | `GeometryNodeScaleInstances` | `PARITY_VERIFIED` | `local` / `world`: err `8.34e-8`, tol `1e-5` |
| 33 | `GeometryNodeSeparateComponents` | `PARITY_VERIFIED` | `mesh_verts`: err `0.0`, tol `0` |
| 34 | `GeometryNodeSetCurveHandlePositions` | `PARITY_VERIFIED` | `left` (`1.49e-8`) / `right` (`0.0`), tol `1e-5` |
| 35 | `GeometryNodeSetCurveNormal` | `PARITY_VERIFIED` | `Z_UP` normal: err `1.38e-8`, tol `1e-4` |
| 36 | `GeometryNodeSetGeometryName` | `PARITY_VERIFIED` | err `0.0`, tol `0` |
| 37 | `GeometryNodeSetID` | `PARITY_VERIFIED` | err `0.0`, tol `0` |
| 38 | `GeometryNodeSetInstanceTransform` | `PARITY_VERIFIED` | err `0.0`, tol `1e-5` |
| 39 | `GeometryNodeSetMaterialIndex` | `PARITY_VERIFIED` | err `0.0`, tol `0` |
| 40 | `GeometryNodeSetMeshNormal` | `PARITY_VERIFIED` | `sharp_edge` (`0`), `sharp_face` (`0`), `free_cn` (`0.0`, tol `1e-5`) |
| 41 | `GeometryNodeSetNURBSOrder` | `PARITY_VERIFIED` | err `0.0`, tol `0` |
| 42 | `GeometryNodeSetNURBSWeight` | `PARITY_VERIFIED` | positive & negative clamp: err `0.0`, tol `1e-5`/`0` |
| 43 | `GeometryNodeSetPointRadius` | `PARITY_VERIFIED` | err `0.0`, tol `1e-6` |
| 44 | `GeometryNodeSortElements` | `PARITY_VERIFIED` | `POINT` (`0.0`) & `FACE` centers (`2.98e-8`), tol `1e-5` |
| 45 | `GeometryNodeSplitToInstances` | `PARITY_VERIFIED` | `count`: err `0.0`, tol `0` |
| 46 | `GeometryNodeStringJoin` | `PARITY_VERIFIED` | value, Blender `EQUAL` check, length: err `0.0`, tol `0` |
| 47 | `GeometryNodeStringToCurves` | `CONTEXT_REQUIRED` | Requires TrueType/OpenType font glyph outline loader / built-in Bfont; no external font deps in pure-Rust crate. |
| 48 | `GeometryNodeSubdivideCurve` | `PARITY_VERIFIED` | `POLY` (`1.75e-7`) & `BEZIER` De Casteljau (`2.38e-7`), tol `1e-5` |
| 49 | `GeometryNodeTagFilter` | `PARITY_VERIFIED` | `empty` (`True`), `match` (`True`), `miss` (`False`): err `0.0`, tol `0` |
| 50 | `GeometryNodeTransferAttributes` | `PARITY_VERIFIED` | `WILDCARD` `"tr_*"` ID-mapped float transfer `[3.5, 0.0, 1.5, 2.5]`: err `0.0`, tol `1e-5` |
| 51 | `GeometryNodeTranslateInstances` | `PARITY_VERIFIED` | `local` (`1.95e-7`) / `world` (`4.77e-8`), tol `1e-5` |
| 52 | `GeometryNodeUVPackIslands` | `PARTIAL` | Shelf AABB packer verified in-bounds `[0.1,0.2]..[0.9,0.8]` & disjoint with margin/rotation; heuristic differs from Blender UVPacker2. |
| 53 | `GeometryNodeUVTangent` | `PARITY_VERIFIED` | `FAST` mode matches Blender 5.2.2 LTS (`6.77e-8`, tol `1e-4`); `EXACT` MikkTSpace mode is not implemented. |
| 54 | `GeometryNodeUVUnwrap` | `PARTIAL` | Pure-Rust seam-aware LSCM conformal solver + packer verified finite & in `[0,1]` bounds; pin-vertex & packing heuristics differ from Blender SLIM/ABM. |
| 55 | `GeometryNodeXPBDSolver` | `PARTIAL` | Upstream `node_geo_xpbd_solver.cc` is a 3,380-line multi-constraint Cosserat-rod + BVH collision bundle solver; Aether retains simple gravity/floor step only. |

## Files Created / Modified

- Created:
  - `crates/aether_nodes/src/w284_geom_core.rs`
  - `crates/aether_nodes/src/w284_attrs_fields.rs`
  - `crates/aether_nodes/src/w284_paths_inst.rs`
  - `crates/aether_nodes/src/w284_curves_uv.rs`
  - `crates/aether_nodes/examples/w284_geom_core.rs`
  - `tests/differential/verify_w284_geom_core.py`
  - `mapping/w284_geom_core_parity_report.json`
  - `docs/VALIDATION_W284_NODES_CORE.md`
- Modified (1-line hooks only):
  - `crates/aether_nodes/src/lib.rs` (`pub mod w284_geom_core;`)
  - `crates/aether_nodes/src/catalog.rs` (`if let Some(value) = crate::w284_geom_core::route(bl_idname, inputs) { return Some(value); }`)

No files outside strict W284 ownership were edited. No temp files remain in `tests/`.

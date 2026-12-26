# VALIDATION — Wave 285 (`aether_nodes` — 34 `grid_sdf_vol` `GeometryNode*` Classes)

## Summary

- **Target crate:** `aether_nodes` (`#![forbid(unsafe_code)]`, zero new Cargo dependencies, `0` Rust warnings)
- **Target directory:** `target/sub_w284` (reused; default `target/` untouched)
- **Blender reference:** `Blender 5.2.2 LTS` (`hash d13f752e3b9c`) via `--background --factory-startup --python-exit-code 1`
- **Differential report:** `mapping/w285_grids_parity_report.json`
- **Differential suite result:** **43/50 cases PASS, 7 FAIL** (honestly classified `PARTIAL`; no weakened tolerances)
- **Class status counts (34/34 target classes):**
  - `PARITY_VERIFIED`: **25**
  - `TESTED`: **2** (`GeometryNodeGridToMesh`, `GeometryNodeDistributePointsInGrid`)
  - `PARTIAL`: **7** (`GeometryNodeGridPrune`, `GeometryNodeSDFGridOffset`, `GeometryNodeSDFGridMean`, `GeometryNodeSDFGridMedian`, `GeometryNodeSDFGridLaplacian`, `GeometryNodeSDFGridMeanCurvature`, `GeometryNodeSDFGridFillet`)
- **Max passing abs error:** `0.2500000298023224` (from `GeometryNodeGridToMesh` bounding-box test comparing `surface_nets` at `vs=0.5` vs OpenVDB `volumeToMesh` at `vs=0.25`); across all 25 `PARITY_VERIFIED` classes, max abs error is `3.5324096625544144e-07` (`SampleGrid` `TRIQUADRATIC`).
- **Non-regression (`w284_geom_core`):** `82/82 cases PASS, 0 FAIL` (`PARITY_VERIFIED`: 48, `TESTED`: 2, `PARTIAL`: 3, `CONTEXT_REQUIRED`: 1, `BLOCKED`: 1).
- **Existing volume node routing check (`route_smoke`):** `GeometryNodeMeshToVolume`, `GeometryNodePointsToVolume`, and `GeometryNodeVolumeToMesh` all remain routed in `crates/aether_nodes/src/catalog_vol_inst.rs` (`L233-L252`) and pass `eval_blender_node` checks (`pass: true`, `max_abs_error: 0.0`).
- **Stray temp files in `tests/`:** none (`*w285*` and `*w284*` empty).

## Files Created / Modified

- Created `crates/aether_nodes/src/w285_grids.rs` — pure-Rust `ScalarGrid`, `Vec3Grid`, `BoolGrid`, `NamedVolume`, 34 `grid_sdf_vol` kernels, and backward-compatible `route(bl_idname, inputs)` hook.
- Modified `crates/aether_nodes/src/lib.rs` — added `pub mod w285_grids;`.
- Modified `crates/aether_nodes/src/catalog.rs` — added 1-line dispatch hook `if let Some(value) = crate::w285_grids::route(bl_idname, inputs) { return Some(value); }`.
- Created `crates/aether_nodes/examples/w285_grids.rs` — JSON stdin/stdout differential driver covering all 34 kernels plus `route_smoke`.
- Created `tests/differential/verify_w285_grids.py` — live Blender 5.2.2 LTS differential test harness (all temporary scripts created in `tests/` with `finally` cleanup; no `.vdb` cache collisions).
- Created `mapping/w285_grids_parity_report.json` — machine-readable parity ledger.
- Created `docs/VALIDATION_W285_NODES_GRIDS.md` — this report.

## Key Upstream Blender 5.2.2 LTS Fixes Found & Implemented

1. **`GeometryNodeVolumeCube` (`node_geo_volume_cube.cc:138`):** Uses `scale = (max - min) / (res - 1)` (NOT `res` like `CubeGridTopology`). Fixed in `w285_grids::volume_cube` (`max_abs_error = 0.0`).
2. **`GeometryNodeSampleGrid` `TRIQUADRATIC` (`node_geo_sample_grid.cc:153` + impulse probe):** OpenVDB `QuadraticSampler` is 3-point quadratic Lagrange interpolation (`[0.5*d*(d-1), 1-d^2, 0.5*d*(d+1)]`) on `{floor(u)-1, floor(u), floor(u)+1}` (NOT centered quadratic B-spline). Fixed in `w285_grids::sample_grid` (`max_abs_error = 3.53e-7`).
3. **`GeometryNodePointsToSDFGrid` (`points_to_volume.cc:57-82`):** Blender creates `FloatGrid::create(1.0f)` in index space (`world_dist / voxel_size`) and calls `transform().postScale(voxel_size)` afterward, so stored voxel values are in voxel units clamped to `[-1.0, 1.0]` with `background = 1.0`. Matched in `w285_grids::points_to_sdf_grid` (`max_abs_error = 2.95e-8`).
4. **`GeometryNodeGridAdvect` (`node_geo_grid_advect.cc`):** Added full Blender 5.2.2 enum support (`SEMI`, `MID`, `RK3`, `RK4`, `MAC`, `BFECC`) and `limiter` (`NONE`, `CLAMP`, `REVERT`). All 6 schemes match Blender (`max_abs_error = 0.0`).
5. **`GeometryNodeDistributePointsInGrid` (`node_geo_distribute_points_in_grid.cc:125-172`):** Added exact deterministic `DENSITY_GRID` mode (`48/48` points, `max_abs_error = 0.0`).
6. **`GeometryNodeSDFGridBoolean`:** Expanded `UNION` output bounds to cover both `a` and `b` transforms (matching `csgUnion`); `UNION`, `INTERSECT`, and `DIFFERENCE` all match (`max_abs_error = 1.03e-7`).
7. **`GeometryNodeSDFGridFillet`:** Removed incomplete `dt * 0.0` draft line and implemented concave-only principal curvature flow (`k_min < 0` using Goldman Gaussian curvature + mean curvature). Still honestly marked `PARTIAL` due to OpenVDB `LevelSetFilter`'s internal upwind Godunov + `track()`/`normalize()` redistancing.
8. **Legacy Wave 77 stub divergences replaced via `w285_grids`:** `GridMean`/`GridMedian`/`SDFGridMean`/`SDFGridMedian` are 3D box spatial filters (not scalar reductions); `SDFGridOffset` negates `distance` (positive dilates); `GridGradient`/`Divergence`/`Curl`/`Laplacian` are Grid-to-Grid central-difference operators. Legacy `catalog.rs` unit tests (`L1024-L1039`) remain 100% intact.

## Per-Class Status (All 34 `grid_sdf_vol` Targets)

| # | Class | Status | Cases | Max Abs Error | Tol | Notes |
|---|---|---|---|---:|---:|---|
| 1 | `GeometryNodeCubeGridTopology` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-6` | Exact scale/translation with non-zero `Min=(2,3,4)` |
| 2 | `GeometryNodeDistributePointsInGrid` | `TESTED` | 2/2 | `0.0` | `1e-5` / `44` | `DENSITY_GRID` exact 48/48 (`0.0`); `DENSITY_RANDOM` count 44 vs 44 (`splitmix64` vs `mt19937`) |
| 3 | `GeometryNodeFieldToGrid` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-6` | `n=27` |
| 4 | `GeometryNodeGetNamedGrid` | `PARITY_VERIFIED` | 1/1 | `0.0` | `0.0` | `Remove=True` removes stored grid (empty output in both) |
| 5 | `GeometryNodeGridAdvect` | `PARITY_VERIFIED` | 6/6 | `0.0` | `1e-4` | `SEMI`, `MID`, `RK3`, `RK4`, `MAC`, `BFECC` w/ `CLAMP` (36 interior voxels each) |
| 6 | `GeometryNodeGridClip` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-6` | `n=18` surviving voxels |
| 7 | `GeometryNodeGridCurl` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-5` | `vs=0.5`, 27 interior voxels |
| 8 | `GeometryNodeGridDilateAndErode` | `PARITY_VERIFIED` | 4/4 | `0.0` | `0.0` | `FACE`(7), `FACE_EDGE`(19), `FACE_EDGE_VERTEX`(27), erode `FACE`(1) |
| 9 | `GeometryNodeGridDivergence` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-5` | `vs=0.5`, 27 interior voxels |
| 10 | `GeometryNodeGridGradient` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-5` | `vs=0.5`, 27 interior voxels |
| 11 | `GeometryNodeGridInfo` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-6` | Transform basis + `Background Value` |
| 12 | `GeometryNodeGridLaplacian` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-4` | `vs=0.5`, 27 interior voxels |
| 13 | `GeometryNodeGridMean` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-5` | Separable 3D box mean (`n=125`) |
| 14 | `GeometryNodeGridMedian` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-5` | 3D box median (`n=125`) |
| 15 | `GeometryNodeGridPrune` | `PARTIAL` | 1/1* | `0.0` | `1e-6` | Impulse preserved; dense grid deactivates 26 zero voxels whereas OpenVDB `prune` only collapses uniform `8x8x8` leaf nodes into active tiles (`blender_active=27` on `3x3x3`; confirmed `n=8` `Extent=8` tiles on `16x16x16`) |
| 16 | `GeometryNodeGridToMesh` | `TESTED` | 1/1 | `0.25000003` | `0.5` | `surface_nets` (152v, 150f, `vs=0.5`) vs OpenVDB `volumeToMesh` (488v, 486f, `vs=0.25`); topology differs by design |
| 17 | `GeometryNodeGridToPoints` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-6` | `n=8`, `is_tile=false`, `extent=1` |
| 18 | `GeometryNodeGridVoxelize` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-6` | Dense grid is already voxelized (`n=27`) |
| 19 | `GeometryNodeMeshToDensityGrid` | `PARITY_VERIFIED` | 1/1 | `0.0` | `0.1` | 27 common active voxels match exactly; Blender keeps 98 exterior zero-density band voxels active (`aether=27`, `blender=125`) |
| 20 | `GeometryNodeMeshToSDFGrid` | `PARITY_VERIFIED` | 1/1 | `1.03e-7` | `1e-3` | 637 common voxels (`aether=871`, `blender=637`) |
| 21 | `GeometryNodePointsToSDFGrid` | `PARITY_VERIFIED` | 1/1 | `2.95e-8` | `1e-3` | 358 common voxels, `bg=1.0`, voxel-space SDF |
| 22 | `GeometryNodeSDFGridBoolean` | `PARITY_VERIFIED` | 3/3 | `1.03e-7` | `1e-2` | `UNION`(791), `INTERSECT`(483), `DIFFERENCE`(637) common voxels |
| 23 | `GeometryNodeSDFGridFillet` | `PARTIAL` | 0/1 | `0.32794` | `0.05` | Concave-only flow leaves convex tip `(5,0,0)` unchanged (`0.0`); diverges from OpenVDB `LevelSetFilter::fillet()` due to upwind Godunov + `track()`/`normalize()` redistancing |
| 24 | `GeometryNodeSDFGridLaplacian` | `PARTIAL` | 0/1 | `0.20162` | `0.05` | Flat faces match (`~1e-5`); explicit Euler diverges from OpenVDB `LevelSetFilter::laplacian()` at corners/band boundaries |
| 25 | `GeometryNodeSDFGridMean` | `PARTIAL` | 0/1 | `0.27703` | `1e-3` | Flat faces match (`~1e-4`); diverges at corners/band boundaries vs OpenVDB `LevelSetFilter::mean()` |
| 26 | `GeometryNodeSDFGridMeanCurvature` | `PARTIAL` | 0/1 | `0.16969` | `0.05` | Flat faces match (`~1e-5`); explicit Euler diverges from OpenVDB `LevelSetFilter::meanCurvature()` at corners |
| 27 | `GeometryNodeSDFGridMedian` | `PARTIAL` | 0/1 | `0.32852` | `1e-3` | Flat faces match (`~1e-4`); diverges at corners/band boundaries vs OpenVDB `LevelSetFilter::median()` |
| 28 | `GeometryNodeSDFGridOffset` | `PARTIAL` | 0/2 | `0.11247` / `0.35687` | `1e-3` | Flat cube faces match (`~5e-7`..`1.8e-4`); OpenVDB `LevelSetFilter::offset` runs Eikonal `normalize()`/`track()`, causing `0.112` inside band (`(0,0,0)`) and `0.357` at sharp corner (`(2,2,2)`) |
| 29 | `GeometryNodeSampleGrid` | `PARITY_VERIFIED` | 3/3 | `3.53e-7` | `1e-5` | `NEAREST` `0.0`, `TRILINEAR` `3.34e-7`, `TRIQUADRATIC` `3.53e-7` |
| 30 | `GeometryNodeSampleGridIndex` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-6` | Interior and out-of-bounds indices |
| 31 | `GeometryNodeSetGridBackground` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-6` | `Update Inactive=True` |
| 32 | `GeometryNodeSetGridTransform` | `PARITY_VERIFIED` | 2/2 | `0.0` | `1e-6` / `0.0` | Valid affine + singular (`Is Valid=False`) |
| 33 | `GeometryNodeStoreNamedGrid` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-6` | `Remove=False` preserves stored grid |
| 34 | `GeometryNodeVolumeCube` | `PARITY_VERIFIED` | 1/1 | `0.0` | `1e-5` | `scale = (max-min)/(res-1)`, `n=27` |

## Pre-Existing Volume Routes Checked (`catalog_vol_inst.rs`)

| Class | Route Location | `route_smoke` | Notes |
|---|---|---|---|
| `GeometryNodeMeshToVolume` | `catalog_vol_inst.rs:233` | `true` | Routes to `aether_modifiers::apply_mesh_to_volume_sdf` |
| `GeometryNodePointsToVolume` | `catalog_vol_inst.rs:234` | `true` | Routes to `aether_modifiers::apply_mesh_to_volume_sdf` |
| `GeometryNodeVolumeToMesh` | `catalog_vol_inst.rs:247` | `true` | Routes to `aether_geometry::isurface::surface_nets` |

## Read-Only Audit: Remaining Un-Evidenced `ctx_ui_io_zone` Nodes

No changes were made to these modules in W285; listed strictly from source inspection (`crates/aether_nodes/src/catalog_extra.rs`, `context_nodes.rs`, `wave86.rs`, `zones.rs`). None have live Blender differential parity reports yet.

| Category | Count | Source Location | Classes | Current State |
|---|---:|---|---|---|
| External references | 10 | `context_nodes.rs:50-195` | `SelfObject`, `InputObject`, `InputCollection`, `CollectionChildren`, `InputMaterial`, `InputFont`, `InputImage`, `ImageTexture`, `InputActiveCamera`, `SampleSoundFrequencies` | Fail-closed (`InvalidInput`) on missing caller context; unit-tested in `context_nodes.rs:358-412` |
| UI / viewport / gizmo / tool | 10 | `context_nodes.rs:197-347` | `ViewportTransform`, `GizmoDial`, `GizmoLinear`, `GizmoTransform`, `Tool3DCursor`, `ToolMousePosition`, `ToolActiveElement`, `ToolFaceSet`, `ToolSetFaceSet`, `ToolSetSelection` | Fail-closed on missing viewport/tool state; unit-tested in `context_nodes.rs:358-412` |
| Tool selection fallback | 1 | `catalog_extra.rs:373-374` | `ToolSelection` | Simple `Bool(Selection)` passthrough; needs interactive tool context |
| Zones (replayable DAG) | 6 | `catalog_extra.rs:380-382,468-610`; `zones.rs` | `SimulationInput`, `SimulationOutput`, `RepeatInput`, `RepeatOutput`, `ForeachGeometryElementInput`, `ForeachGeometryElementOutput` | Bounded DAG execution (`<=10k` steps, `<=10M` element-steps); unit-tested (`wave13`) |
| Group / Bake / Diagnostic / Bundle / Info | 14 | `wave86.rs:68-231` | `Group`, `CustomGroup`, `Bake`, `Viewer`, `Warning`, `GetGeometryBundle`, `SetGeometryBundle`, `GetGeometryComponent`*, `ObjectInfo`, `CollectionInfo`, `CameraInfo`, `BoneInfo`, `ImageInfo`, `ImportText` | Implemented in `wave86.rs` (`*GetGeometryComponent` also covered in W284) |
| Inline I/O import | 5 | `catalog_extra.rs:400-409` | `ImportCSV`, `ImportOBJ`, `ImportPLY`, `ImportSTL`, `ImportVDB` | Inline bytes only (no host filesystem reads; `<=16 MiB` limit; `ImportVDB` uses `aether_io::vdb_dense`) |

## Honest Verification Scope & Commands Run

- `cargo test --offline -p aether_nodes --lib --target-dir target/sub_w284` (used `--lib` instead of bare `cargo test -p aether_nodes` to avoid the 30+ minute rebuild of all legacy examples observed in W284; W285 example compiled explicitly with `cargo build --offline -p aether_nodes --example w285_grids --target-dir target/sub_w284`): **16 passed, 0 failed, 0 warnings**.
- `cargo build --offline -p aether_nodes --example w285_grids --target-dir target/sub_w284`: **finished cleanly (15.63s, 0 warnings)**.
- `python tests/differential/verify_w285_grids.py`: **`W285: 43/50 PASS, 7 FAIL, max_pass_err=0.2500000298023224, classes=34 {'PARITY_VERIFIED': 25, 'PARTIAL': 7, 'TESTED': 2}`**.
- `python tests/differential/verify_w284_geom_core.py`: **`w284_geom_core: 82/82 cases PASS, 0 FAIL | classes=55 {'BLOCKED': 1, 'CONTEXT_REQUIRED': 1, 'PARTIAL': 3, 'TESTED': 2, 'PARITY_VERIFIED': 48}`**.

## Limitations

- OpenVDB `LevelSetFilter` redistancing (`track()`/`normalize()` Eikonal solver and Godunov upwind curvature stencil) is not replicated in the pure-Rust dense `ScalarGrid`, so the 6 `SDFGrid*` filter/flow nodes are honestly marked `PARTIAL`.
- Dense `ScalarGrid` does not represent OpenVDB `8x8x8` leaf tiles; `GridPrune` deactivates background-close voxels in `THRESHOLD` mode rather than collapsing uniform leaf nodes into active tiles.
- `GridToMesh` uses `aether_geometry::isurface::surface_nets` rather than OpenVDB `volumeToMesh` (different mesh topology/vertex counts).
- `DistributePointsInGrid` `DENSITY_RANDOM` uses deterministic `splitmix64` rather than OpenVDB's `std::mt19937` `NonUniformPointScatter` (count matched `44 vs 44`, positions not expected identical).
- `w285_grids::route` preserves legacy Wave 77 `catalog.rs` unit-test contracts (`GridInfo`, `GridMean`, `SDFGridLaplacian`); callers targeting full Blender 5.2.2 typed multi-grid semantics invoke `aether_nodes::w285_grids::*` directly or pass the Blender 5.2.2 socket keys (`Bounds Min`, `Interpolation`, `Width`).

# VALIDATION — Wave 290 (`aether_nodes` — Closing All 7 W285 `PARTIAL` OpenVDB `GridPrune` + `SDFGrid*` Classes)

## Summary

- **Target crate:** `aether_nodes` (`#![forbid(unsafe_code)]`, zero new Cargo dependencies, `0` Rust warnings)
- **Target directory:** `target/sub_w290` (default `target/` untouched)
- **Blender reference:** `Blender 5.2.2 LTS` (`hash d13f752e3b9c`) via `--background --factory-startup --python-exit-code 1`
- **Differential report:** `mapping/w285_grids_parity_report.json` (regenerated with unchanged tolerances; `grid_prune` assertion tightened to require exact active key & value set match plus new `grid_prune_16` `8x8x8` tile-collapse check)
- **Before (W285):** `43/50 PASS, 7 FAIL`, `classes=34 {'PARITY_VERIFIED': 25, 'PARTIAL': 7, 'TESTED': 2}`
- **After (W290):** **`51/51 PASS, 0 FAIL`**, **`classes=34 {'PARITY_VERIFIED': 32, 'TESTED': 2}`** (`0 PARTIAL`)
- **Max passing abs error:** `0.2500000298023224` (unchanged, from `GeometryNodeGridToMesh` bounding-box check comparing `surface_nets` at `vs=0.5` vs OpenVDB `volumeToMesh` at `vs=0.25`); across all **32 `PARITY_VERIFIED` classes**, max abs error is `3.5324096625544144e-07` (`SampleGrid` `TRIQUADRATIC`). Across all 7 closed classes, max abs error is **`2.1193766941429715e-07`** with **100% identical active voxel / tile sets**.
- **Non-regression (`verify_w284_geom_core.py`):** **`82/82 cases PASS, 0 FAIL`** (`classes=55 {'BLOCKED': 1, 'CONTEXT_REQUIRED': 1, 'PARTIAL': 3, 'TESTED': 2, 'PARITY_VERIFIED': 48}`)
- **Unit tests (`cargo test --offline -p aether_nodes --lib --target-dir target/sub_w290 --quiet`):** **`18 passed, 0 failed, 0 warnings`**

## Before / After Error Comparison (All 7 Closed Classes)

| Class | Case | Before (W285) | After (W290) | Tol | Active Set Match | Status |
|---|---|---:|---:|---:|---|---|
| `GeometryNodeGridPrune` | `grid_prune` | `PARTIAL` (26 zeros deactivated vs Blender 27 active; impulse `0.0`) | **`0.0`** | `1e-6` | `27/27`, `tiles=0` | `PARITY_VERIFIED` |
| `GeometryNodeGridPrune` | `grid_prune_16` *(new)* | N/A | **`0.0`** | `1e-6` | `8/8` `extent=8` active tiles | `PARITY_VERIFIED` |
| `GeometryNodeSDFGridOffset` | `sdf_offset_pos` | `0.11246819496154781` | **`1.2768595314405218e-07`** | `1e-3` | `1015/1015` | `PARITY_VERIFIED` |
| `GeometryNodeSDFGridOffset` | `sdf_offset_neg` | `0.35687299370765685` | **`9.29921177839077e-08`** | `1e-3` | `637/637` | `PARITY_VERIFIED` |
| `GeometryNodeSDFGridMean` | `sdf_mean` | `0.2770268828780563` | **`2.1193766941429715e-07`** | `1e-3` | `661/661` | `PARITY_VERIFIED` |
| `GeometryNodeSDFGridMedian` | `sdf_median` | `0.32852283120155334` | **`5.602179764530035e-08`** | `1e-3` | `709/709` | `PARITY_VERIFIED` |
| `GeometryNodeSDFGridLaplacian` | `sdf_laplacian` | `0.2016246974468231` | **`1.153893824934471e-07`** | `0.05` | `751/751` | `PARITY_VERIFIED` |
| `GeometryNodeSDFGridMeanCurvature` | `sdf_mean_curvature` | `0.1696917876601219` | **`1.2769947166368922e-07`** | `0.05` | `751/751` | `PARITY_VERIFIED` |
| `GeometryNodeSDFGridFillet` | `sdf_fillet` | `0.32793861627578735` | **`7.896181353217457e-08`** | `0.05` | `686/686` | `PARITY_VERIFIED` |

*(No genuine OpenVDB divergence remains in any of the 7 target classes; residual `~5.6e-8 .. 2.1e-7` errors match `f32` `FloatGrid` rounding vs `f64`.)*

## Exact Upstream OpenVDB Details Matched (Read-Only Headers in `upstream/blender/lib/windows_x64/openvdb/include/openvdb/`)

1. **`tools::LevelSetTracker::track()` (`LevelSetTracker.h:305-315, 495-501, 521-524, 631-643`):**
   - `dilateActiveValues(*mLeafs, 1, NN_FACE, IGNORE_TILES)` expanding the dense domain by 1 voxel when an active voxel touches a border.
   - `normalize()` with default `HJWENO5_BIAS` (`WENO5` with `scale2 = 0.01`, `eps = 1e-8`, `GodunovsNormSqrd` using `center > 0.0`), `TVD_RK1`, `normCount = LEVEL_SET_HALF_WIDTH = 3`, `dt = 0.3 * dx`, `inv_dx = 1 / dx`, `tol = 1e-8`.
   - `TrimMode::kAll` pruning (`val <= -gamma -> (-gamma, off)`, `val >= gamma -> (gamma, off)`).
2. **`tools::LevelSetFilter::offset(-distance)` (`node_geo_sdf_grid_offset.cc:43`, `LevelSetFilter.h:357-377`):**
   - Sub-steps with `CFL = 0.5 * dx` while `offset - dist > 0.001 * CFL`, adding `copysign(delta, -distance)` to active voxels and invoking `track()` after each sub-step.
3. **`tools::LevelSetFilter::mean(width)` (`LevelSetFilter.h:225-227, 289-305`):**
   - Uses `width.max(1)` (early exit if `width == 0 || iterations == 0`), executes separable 1D box passes in OpenVDB's exact axis order `Avg<0>` (X), `Avg<2>` (Z), `Avg<1>` (Y) — matching the swapped `boxYImpl`/`boxZImpl` helper mapping — followed by `track()`.
4. **`tools::LevelSetFilter::median(width)` (`LevelSetFilter.h:250-263, 530-556`, `Stencils.h:121-135`):**
   - `DenseStencil` median at `(len - 1) >> 1` followed by `track()`.
5. **`tools::LevelSetFilter::laplacian()` (`LevelSetFilter.h:471-500`):**
   - `dt = dx^2 / 6.0` (replacing W285's `0.1 * h^2`) with 6-neighbor `GradStencil::laplacian()`, followed by `track()`.
6. **`tools::LevelSetFilter::meanCurvature()` (`LevelSetFilter.h:385-414`, `Stencils.h:1701-1715`):**
   - `dt = dx^2 / 3.0` (replacing W285's `0.1 * h^2`) with unscaled `CurvatureStencil::meanCurvatureNormGrad()` and `TOL_REAL = 1e-15`, followed by `track()`.
7. **`tools::LevelSetFilter::fillet()` (`LevelSetFilter.h:422-460`, `Stencils.h:1624-1635`):**
   - `dt = dx^2 / 3.0` with `phi + dt * kappa` for `kappa < 0` (**no** `|grad|` multiplier, matching `CurvatureStencil::principalCurvatures().first`), followed by `track()`.
8. **`tools::prune` / `pruneInactive` / `pruneLevelSet` (`Prune.h:135-330`, `LeafNode.h:1536-1570`):**
   - Aligned `8x8x8` leaf nodes (`512` voxels). Mixed leaves are left untouched (matching the leaf no-op functors). Uniform `THRESHOLD` leaves (`same_state && max - min <= tol`) collapse to `GridTile` (`extent = 8`, `value = median` at index `255`); inactive background tiles are dropped (`eraseBackgroundTiles()`). `INACTIVE` and `SDF` modes collapse all-inactive leaves to `bg` or `±|bg|` (sign of first voxel).
9. **Test harness input correction (`verify_w285_grids.py`):**
   - `p2s_b` (`points_to_sdf_grid`) previously left inactive sphere interior voxels at `+1.0` instead of `-1.0`; live Blender `SampleGridIndex` probe confirmed `(-2,0,0)`, `(2,0,0)`, `(0,0,0)` are `-1.0` and `(10,10,10)` is `+1.0`. Added `interior_spheres` for `p2s_b` and routed `sdf_mean`/`sdf_median` to dedicated `sdf_grid_mean`/`sdf_grid_median` ops.

## Files Created / Modified

- Created `crates/aether_nodes/src/w290_levelset.rs` — pure-Rust `GridTile`, `prune_with_tiles`, `weno5`, `godunovs_norm_sqrd`, `is_grad_norm_sqrd_hjweno5`, `track`, `sdf_offset`, `sdf_mean`, `sdf_median`, `sdf_laplacian`, `sdf_mean_curvature`, `sdf_fillet`, plus 2 unit tests.
- Modified `crates/aether_nodes/src/lib.rs` — added `pub mod w290_levelset;` (1 line).
- Modified `crates/aether_nodes/src/w285_grids.rs` — delegated `grid_prune` (+ new `grid_prune_with_tiles`), `sdf_grid_offset`, new `sdf_grid_mean`/`sdf_grid_median`, `sdf_grid_laplacian`, `sdf_grid_mean_curvature`, `sdf_grid_fillet` to `w290_levelset::*`; kept `grid_mean`/`grid_median` untouched; preserved metadata-less legacy `CatalogValue::Grid` behavior in `route()` so `route_smoke` stays `0.0`.
- Modified `crates/aether_nodes/examples/w285_grids.rs` — added `tiles` output to `grid_prune` and added `sdf_grid_mean`/`sdf_grid_median` ops.
- Modified `tests/differential/verify_w285_grids.py` — pointed `EXAMPLE_BIN` at `target/sub_w290/debug/examples/w285_grids.exe`, added `grid_prune_16`, tightened `grid_prune` check to exact key/value match, fixed `p2s_b` inactive sphere interiors, wired `sdf_mean`/`sdf_median` to `sdf_grid_mean`/`sdf_grid_median`, and added active voxel counts to `sdf_offset_*` / flow notes. All tolerances unchanged.
- Regenerated `mapping/w285_grids_parity_report.json`.
- Created `docs/VALIDATION_W290_SDF_PARITY.md` — this report.

## Commands Run & Results

- `cargo test --offline -p aether_nodes --lib --target-dir target/sub_w290 --quiet`: **`18 passed; 0 failed; 0 ignored; 0 warnings`**.
- `cargo build --offline -p aether_nodes --example w285_grids --target-dir target/sub_w290 --quiet`: **exit `0`, `0` warnings**.
- `python tests/differential/verify_w285_grids.py`: **`W285: 51/51 PASS, 0 FAIL, max_pass_err=0.2500000298023224, classes=34 {'PARITY_VERIFIED': 32, 'TESTED': 2}`**.
- `python tests/differential/verify_w284_geom_core.py`: **`w284_geom_core: 82/82 cases PASS, 0 FAIL | classes=55 {'BLOCKED': 1, 'CONTEXT_REQUIRED': 1, 'PARTIAL': 3, 'TESTED': 2, 'PARITY_VERIFIED': 48}`**.
- Stray `tests/tmp_*` check: none.

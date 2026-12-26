#![forbid(unsafe_code)]
//! Wave 290: Exact pure-Rust ports of OpenVDB `tools::LevelSetTracker`, `tools::LevelSetFilter`,
//! and `8x8x8` leaf-tile `tools::prune*` semantics matching Blender 5.2.2 LTS.
//!
//! Reference headers (read-only):
//! - `openvdb/tools/LevelSetFilter.h` (`mean`, `median`, `laplacian`, `meanCurvature`, `fillet`, `offset`)
//! - `openvdb/tools/LevelSetTracker.h` (`track`, `normalize`, `prune`, `TrimMode::kAll`)
//! - `openvdb/math/FiniteDifference.h` (`WENO5`, `FD_HJWENO5`, `BD_HJWENO5`, `GodunovsNormSqrd`)
//! - `openvdb/math/Stencils.h` (`GradStencil`, `CurvatureStencil`, `DenseStencil::median`)
//! - `openvdb/tools/Prune.h` (`TolerancePruneOp`, `InactivePruneOp`, `LevelSetPruneOp`)

use crate::w285_grids::ScalarGrid;
use aether_math::Mat4;

const LEAF_DIM: i32 = 8;
const LEAF_VOXELS: usize = 512;
const LEVEL_SET_HALF_WIDTH: usize = 3;
const TOL_FLOAT: f64 = 1e-8;
const TOL_REAL: f64 = 1e-15;
const WENO5_SCALE2: f64 = 0.01;

/// OpenVDB-compatible uniform tile emitted when pruning collapses an `8x8x8` leaf node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridTile {
    pub origin: [i32; 3],
    pub extent: i32,
    pub value: f64,
    pub active: bool,
}

#[inline]
fn lin(dims: [usize; 3], x: usize, y: usize, z: usize) -> usize {
    z * dims[1] * dims[0] + y * dims[0] + x
}

#[inline]
fn voxel_size(tf: Mat4) -> f64 {
    (tf.m[0][0] * tf.m[0][0] + tf.m[1][0] * tf.m[1][0] + tf.m[2][0] * tf.m[2][0])
        .sqrt()
        .max(1e-9)
}

#[inline]
fn get_val_state(grid: &ScalarGrid, x: i32, y: i32, z: i32) -> (f64, bool) {
    let lx = x - grid.min_coord[0];
    let ly = y - grid.min_coord[1];
    let lz = z - grid.min_coord[2];
    if lx < 0
        || ly < 0
        || lz < 0
        || lx as usize >= grid.dims[0]
        || ly as usize >= grid.dims[1]
        || lz as usize >= grid.dims[2]
    {
        return (grid.background, false);
    }
    let i = lin(grid.dims, lx as usize, ly as usize, lz as usize);
    (grid.values[i], grid.active[i])
}

/// Exact OpenVDB `tools::prune` / `pruneInactive` / `pruneLevelSet` operating on aligned `8x8x8`
/// leaf nodes (`LeafNode<T, 3>`).
///
/// Mixed leaf nodes are left completely intact (matching `TolerancePruneOp`, `InactivePruneOp`,
/// and `LevelSetPruneOp`, whose leaf functors are no-ops). Constant `8x8x8` leaves are collapsed
/// into `GridTile` entries with `extent = 8`; inactive background tiles are omitted (matching
/// `RootNode::eraseBackgroundTiles()`). For active collapsed leaves, the dense backing buffer is
/// filled with the leaf median so dense sampling stays consistent with the active tile.
pub fn prune_with_tiles(grid: &ScalarGrid, mode: &str, threshold: f64) -> (ScalarGrid, Vec<GridTile>) {
    let mut out = grid.clone();
    let bg = grid.background;
    let tol = threshold.abs();
    let mut tiles = Vec::new();

    if grid.dims[0] == 0 || grid.dims[1] == 0 || grid.dims[2] == 0 {
        return (out, tiles);
    }

    let max_coord = [
        grid.min_coord[0] + grid.dims[0] as i32 - 1,
        grid.min_coord[1] + grid.dims[1] as i32 - 1,
        grid.min_coord[2] + grid.dims[2] as i32 - 1,
    ];
    let lmin = [
        grid.min_coord[0].div_euclid(LEAF_DIM),
        grid.min_coord[1].div_euclid(LEAF_DIM),
        grid.min_coord[2].div_euclid(LEAF_DIM),
    ];
    let lmax = [
        max_coord[0].div_euclid(LEAF_DIM),
        max_coord[1].div_euclid(LEAF_DIM),
        max_coord[2].div_euclid(LEAF_DIM),
    ];

    let mut leaf_vals = Vec::with_capacity(LEAF_VOXELS);

    for lz in lmin[2]..=lmax[2] {
        let oz = lz * LEAF_DIM;
        for ly in lmin[1]..=lmax[1] {
            let oy = ly * LEAF_DIM;
            for lx in lmin[0]..=lmax[0] {
                let ox = lx * LEAF_DIM;
                leaf_vals.clear();
                let mut first_state = false;
                let mut same_state = true;
                let mut min_v = f64::INFINITY;
                let mut max_v = f64::NEG_INFINITY;
                let mut any_in_bounds = false;
                let mut first_val = bg;

                for dz in 0..LEAF_DIM {
                    for dy in 0..LEAF_DIM {
                        for dx in 0..LEAF_DIM {
                            let x = ox + dx;
                            let y = oy + dy;
                            let z = oz + dz;
                            let (v, a) = get_val_state(grid, x, y, z);
                            let in_b = x >= grid.min_coord[0]
                                && y >= grid.min_coord[1]
                                && z >= grid.min_coord[2]
                                && x <= max_coord[0]
                                && y <= max_coord[1]
                                && z <= max_coord[2];
                            if in_b {
                                any_in_bounds = true;
                            }
                            if leaf_vals.is_empty() {
                                first_state = a;
                                first_val = v;
                            } else if a != first_state {
                                same_state = false;
                            }
                            if v < min_v {
                                min_v = v;
                            }
                            if v > max_v {
                                max_v = v;
                            }
                            leaf_vals.push(v);
                        }
                    }
                }

                if !any_in_bounds {
                    continue;
                }

                let collapsed: Option<(f64, bool)> = match mode {
                    "INACTIVE" => (!first_state && same_state).then_some((bg, false)),
                    "SDF" => {
                        if !first_state && same_state {
                            let val = if first_val < 0.0 { -bg.abs() } else { bg.abs() };
                            Some((val, false))
                        } else {
                            None
                        }
                    }
                    _ => {
                        // THRESHOLD: OpenVDB LeafNode::isConstant(min, max, state, tol) + medianAll
                        if same_state && (max_v - min_v) <= tol {
                            let mid = (LEAF_VOXELS - 1) >> 1;
                            leaf_vals.select_nth_unstable_by(mid, f64::total_cmp);
                            Some((leaf_vals[mid], first_state))
                        } else {
                            None
                        }
                    }
                };

                if let Some((tile_val, tile_active)) = collapsed {
                    // Fill any in-bounds voxels with the collapsed tile value/state.
                    for dz in 0..LEAF_DIM {
                        let z = oz + dz;
                        if z < grid.min_coord[2] || z > max_coord[2] {
                            continue;
                        }
                        for dy in 0..LEAF_DIM {
                            let y = oy + dy;
                            if y < grid.min_coord[1] || y > max_coord[1] {
                                continue;
                            }
                            for dx in 0..LEAF_DIM {
                                let x = ox + dx;
                                if x < grid.min_coord[0] || x > max_coord[0] {
                                    continue;
                                }
                                let i = lin(
                                    out.dims,
                                    (x - out.min_coord[0]) as usize,
                                    (y - out.min_coord[1]) as usize,
                                    (z - out.min_coord[2]) as usize,
                                );
                                out.values[i] = tile_val;
                                out.active[i] = tile_active;
                            }
                        }
                    }
                    // RootNode::eraseBackgroundTiles() drops inactive background tiles.
                    if tile_active || tile_val != bg {
                        tiles.push(GridTile {
                            origin: [ox, oy, oz],
                            extent: LEAF_DIM,
                            value: tile_val,
                            active: tile_active,
                        });
                    }
                }
            }
        }
    }

    (out, tiles)
}

/// Exact OpenVDB `math::WENO5` (`FiniteDifference.h:302-321`) with default `scale2 = 0.01`.
#[inline]
fn weno5(v1: f64, v2: f64, v3: f64, v4: f64, v5: f64) -> f64 {
    const C: f64 = 13.0 / 12.0;
    let eps = 1.0e-6 * WENO5_SCALE2;
    let b1 = C * (v1 - 2.0 * v2 + v3).powi(2) + 0.25 * (v1 - 4.0 * v2 + 3.0 * v3).powi(2) + eps;
    let b2 = C * (v2 - 2.0 * v3 + v4).powi(2) + 0.25 * (v2 - v4).powi(2) + eps;
    let b3 = C * (v3 - 2.0 * v4 + v5).powi(2) + 0.25 * (3.0 * v3 - 4.0 * v4 + v5).powi(2) + eps;
    let a1 = 0.1 / (b1 * b1);
    let a2 = 0.6 / (b2 * b2);
    let a3 = 0.3 / (b3 * b3);
    (a1 * (2.0 * v1 - 7.0 * v2 + 11.0 * v3)
        + a2 * (5.0 * v3 - v2 + 2.0 * v4)
        + a3 * (2.0 * v3 + 5.0 * v4 - v5))
        / (6.0 * (a1 + a2 + a3))
}

/// Exact OpenVDB `math::GodunovsNormSqrd` (`FiniteDifference.h:325-346`).
#[inline]
fn godunovs_norm_sqrd(
    is_outside: bool,
    dm_x: f64,
    dp_x: f64,
    dm_y: f64,
    dp_y: f64,
    dm_z: f64,
    dp_z: f64,
) -> f64 {
    if is_outside {
        dm_x.max(0.0).powi(2).max(dp_x.min(0.0).powi(2))
            + dm_y.max(0.0).powi(2).max(dp_y.min(0.0).powi(2))
            + dm_z.max(0.0).powi(2).max(dp_z.min(0.0).powi(2))
    } else {
        dm_x.min(0.0).powi(2).max(dp_x.max(0.0).powi(2))
            + dm_y.min(0.0).powi(2).max(dp_y.max(0.0).powi(2))
            + dm_z.min(0.0).powi(2).max(dp_z.max(0.0).powi(2))
    }
}

/// Index-space `ISGradientNormSqrd<HJWENO5_BIAS>` (`Operators.h:229-261`, `FiniteDifference.h:1178-1389`).
#[inline]
fn is_grad_norm_sqrd_hjweno5(grid: &ScalarGrid, x: i32, y: i32, z: i32, center: f64) -> f64 {
    let axis = |dx: i32, dy: i32, dz: i32| -> (f64, f64) {
        let vm3 = grid.get_index(x - 3 * dx, y - 3 * dy, z - 3 * dz);
        let vm2 = grid.get_index(x - 2 * dx, y - 2 * dy, z - 2 * dz);
        let vm1 = grid.get_index(x - dx, y - dy, z - dz);
        let vp1 = grid.get_index(x + dx, y + dy, z + dz);
        let vp2 = grid.get_index(x + 2 * dx, y + 2 * dy, z + 2 * dz);
        let vp3 = grid.get_index(x + 3 * dx, y + 3 * dy, z + 3 * dz);
        let v1 = vm2 - vm3;
        let v2 = vm1 - vm2;
        let v3 = center - vm1;
        let v4 = vp1 - center;
        let v5 = vp2 - vp1;
        let v6 = vp3 - vp2;
        // BD_HJWENO5 = -FD_HJWENO5(xm3,xm2,xm1,x0,xp1,xp2) = WENO5(v1,v2,v3,v4,v5)
        // FD_HJWENO5 = WENO5(v6,v5,v4,v3,v2)
        (weno5(v1, v2, v3, v4, v5), weno5(v6, v5, v4, v3, v2))
    };
    let (dm_x, dp_x) = axis(1, 0, 0);
    let (dm_y, dp_y) = axis(0, 1, 0);
    let (dm_z, dp_z) = axis(0, 0, 1);
    godunovs_norm_sqrd(center > 0.0, dm_x, dp_x, dm_y, dp_y, dm_z, dp_z)
}

/// Expand dense grid bounds by 1 voxel on any side containing an active voxel so `NN_FACE`
/// dilation never clips at the grid border.
fn dilate_active_values_face(grid: &ScalarGrid) -> ScalarGrid {
    let mut need_lo = [false; 3];
    let mut need_hi = [false; 3];
    for lz in 0..grid.dims[2] {
        for ly in 0..grid.dims[1] {
            for lx in 0..grid.dims[0] {
                if grid.active[lin(grid.dims, lx, ly, lz)] {
                    if lx == 0 { need_lo[0] = true; }
                    if ly == 0 { need_lo[1] = true; }
                    if lz == 0 { need_lo[2] = true; }
                    if lx + 1 == grid.dims[0] { need_hi[0] = true; }
                    if ly + 1 == grid.dims[1] { need_hi[1] = true; }
                    if lz + 1 == grid.dims[2] { need_hi[2] = true; }
                }
            }
        }
    }
    let src = if need_lo.iter().any(|&b| b) || need_hi.iter().any(|&b| b) {
        let min_coord = [
            grid.min_coord[0] - i32::from(need_lo[0]),
            grid.min_coord[1] - i32::from(need_lo[1]),
            grid.min_coord[2] - i32::from(need_lo[2]),
        ];
        let dims = [
            grid.dims[0] + usize::from(need_lo[0]) + usize::from(need_hi[0]),
            grid.dims[1] + usize::from(need_lo[1]) + usize::from(need_hi[1]),
            grid.dims[2] + usize::from(need_lo[2]) + usize::from(need_hi[2]),
        ];
        let n = dims[0] * dims[1] * dims[2];
        let mut values = vec![grid.background; n];
        let mut active = vec![false; n];
        let ox = usize::from(need_lo[0]);
        let oy = usize::from(need_lo[1]);
        let oz = usize::from(need_lo[2]);
        for lz in 0..grid.dims[2] {
            for ly in 0..grid.dims[1] {
                for lx in 0..grid.dims[0] {
                    let si = lin(grid.dims, lx, ly, lz);
                    let di = lin(dims, lx + ox, ly + oy, lz + oz);
                    values[di] = grid.values[si];
                    active[di] = grid.active[si];
                }
            }
        }
        ScalarGrid {
            min_coord,
            dims,
            transform: grid.transform,
            background: grid.background,
            values,
            active,
        }
    } else {
        grid.clone()
    };

    let mut out = src.clone();
    let dirs = [[1i32, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
    for lz in 0..src.dims[2] {
        for ly in 0..src.dims[1] {
            for lx in 0..src.dims[0] {
                let idx = lin(src.dims, lx, ly, lz);
                if src.active[idx] {
                    continue;
                }
                for &[dx, dy, dz] in &dirs {
                    let nx = lx as i32 + dx;
                    let ny = ly as i32 + dy;
                    let nz = lz as i32 + dz;
                    if nx >= 0
                        && ny >= 0
                        && nz >= 0
                        && (nx as usize) < src.dims[0]
                        && (ny as usize) < src.dims[1]
                        && (nz as usize) < src.dims[2]
                        && src.active[lin(src.dims, nx as usize, ny as usize, nz as usize)]
                    {
                        out.active[idx] = true;
                        break;
                    }
                }
            }
        }
    }
    out
}

/// Exact OpenVDB `LevelSetTracker::normalize()` with default `HJWENO5_BIAS` + `TVD_RK1`
/// and `normCount = LEVEL_SET_HALF_WIDTH` (`3`).
fn normalize_levelset(grid: &mut ScalarGrid, norm_count: usize) {
    let dx = voxel_size(grid.transform);
    let dt = dx * 0.3;
    let inv_dx = 1.0 / dx;
    let mut next = grid.values.clone();
    for _ in 0..norm_count {
        for lz in 0..grid.dims[2] {
            let z = grid.min_coord[2] + lz as i32;
            for ly in 0..grid.dims[1] {
                let y = grid.min_coord[1] + ly as i32;
                for lx in 0..grid.dims[0] {
                    let x = grid.min_coord[0] + lx as i32;
                    let idx = lin(grid.dims, lx, ly, lz);
                    if !grid.active[idx] {
                        next[idx] = grid.values[idx];
                        continue;
                    }
                    let phi0 = grid.values[idx];
                    let norm_sq = is_grad_norm_sqrd_hjweno5(grid, x, y, z, phi0);
                    let v = phi0 / ((phi0 * phi0 + norm_sq).sqrt() + TOL_FLOAT);
                    next[idx] = phi0 - dt * v * (norm_sq.sqrt() * inv_dx - 1.0);
                }
            }
        }
        std::mem::swap(&mut grid.values, &mut next);
    }
}

/// Exact OpenVDB `LevelSetTracker::prune()` with `TrimMode::kAll` (`LevelSetTracker.h:495-501`).
fn trim_levelset(grid: &mut ScalarGrid) {
    let gamma = grid.background;
    for (v, a) in grid.values.iter_mut().zip(grid.active.iter_mut()) {
        if !*a {
            continue;
        }
        if *v <= -gamma {
            *v = -gamma;
            *a = false;
        } else if *v >= gamma {
            *v = gamma;
            *a = false;
        }
    }
}

/// Exact OpenVDB `LevelSetTracker::track()` (`LevelSetTracker.h:305-315`).
pub fn track(grid: &ScalarGrid) -> ScalarGrid {
    let mut out = dilate_active_values_face(grid);
    normalize_levelset(&mut out, LEVEL_SET_HALF_WIDTH);
    trim_levelset(&mut out);
    out
}

/// Exact OpenVDB `LevelSetFilter::offset(-distance)` (`node_geo_sdf_grid_offset.cc:43`,
/// `LevelSetFilter.h:357-377`).
pub fn sdf_offset(grid: &ScalarGrid, distance: f64) -> ScalarGrid {
    let value = -distance;
    let dx = voxel_size(grid.transform);
    let cfl = 0.5 * dx;
    let offset = value.abs();
    let mut out = grid.clone();
    let mut dist = 0.0;
    while offset - dist > 0.001 * cfl {
        let delta = (offset - dist).min(cfl);
        dist += delta;
        let signed_delta = if value < 0.0 { -delta } else { delta };
        for (v, &a) in out.values.iter_mut().zip(out.active.iter()) {
            if a {
                *v += signed_delta;
            }
        }
        out = track(&out);
    }
    out
}

/// Exact OpenVDB `LevelSetFilter::mean(width)` (`LevelSetFilter.h:225-227, 289-305`).
/// Note: OpenVDB invokes `Avg<0>` (X), then `Avg<2>` (Z), then `Avg<1>` (Y) before `track()`.
pub fn sdf_mean(grid: &ScalarGrid, width: usize, iterations: usize) -> ScalarGrid {
    if width == 0 || iterations == 0 {
        return grid.clone();
    }
    let w = (width.max(1)) as i32;
    let frac = 1.0 / (2 * w + 1) as f64;
    let mut out = grid.clone();
    for _ in 0..iterations {
        for axis in [0usize, 2usize, 1usize] {
            let src = out.clone();
            for lz in 0..out.dims[2] {
                let z = out.min_coord[2] + lz as i32;
                for ly in 0..out.dims[1] {
                    let y = out.min_coord[1] + ly as i32;
                    for lx in 0..out.dims[0] {
                        let x = out.min_coord[0] + lx as i32;
                        let idx = lin(out.dims, lx, ly, lz);
                        if !src.active[idx] {
                            continue;
                        }
                        let mut sum = 0.0;
                        for k in -w..=w {
                            let sx = x + if axis == 0 { k } else { 0 };
                            let sy = y + if axis == 1 { k } else { 0 };
                            let sz = z + if axis == 2 { k } else { 0 };
                            sum += src.get_index(sx, sy, sz);
                        }
                        out.values[idx] = sum * frac;
                    }
                }
            }
        }
        out = track(&out);
    }
    out
}

/// Exact OpenVDB `LevelSetFilter::median(width)` (`LevelSetFilter.h:250-263, 530-556`).
pub fn sdf_median(grid: &ScalarGrid, width: usize, iterations: usize) -> ScalarGrid {
    if width == 0 || iterations == 0 {
        return grid.clone();
    }
    let w = (width.max(1)) as i32;
    let side = (2 * w as usize + 1).pow(3);
    let mid = (side - 1) >> 1;
    let mut buf = Vec::with_capacity(side);
    let mut out = grid.clone();
    for _ in 0..iterations {
        let src = out.clone();
        for lz in 0..out.dims[2] {
            let z = out.min_coord[2] + lz as i32;
            for ly in 0..out.dims[1] {
                let y = out.min_coord[1] + ly as i32;
                for lx in 0..out.dims[0] {
                    let x = out.min_coord[0] + lx as i32;
                    let idx = lin(out.dims, lx, ly, lz);
                    if !src.active[idx] {
                        continue;
                    }
                    buf.clear();
                    for dx in -w..=w {
                        for dy in -w..=w {
                            for dz in -w..=w {
                                buf.push(src.get_index(x + dx, y + dy, z + dz));
                            }
                        }
                    }
                    buf.select_nth_unstable_by(mid, f64::total_cmp);
                    out.values[idx] = buf[mid];
                }
            }
        }
        out = track(&out);
    }
    out
}

/// Exact OpenVDB `LevelSetFilter::laplacian()` (`LevelSetFilter.h:471-500`).
pub fn sdf_laplacian(grid: &ScalarGrid, iterations: usize) -> ScalarGrid {
    if iterations == 0 {
        return grid.clone();
    }
    let dx = voxel_size(grid.transform);
    let inv_dx2 = 1.0 / (dx * dx);
    let dt = dx * dx / 6.0;
    let mut out = grid.clone();
    for _ in 0..iterations {
        let src = out.clone();
        for lz in 0..out.dims[2] {
            let z = out.min_coord[2] + lz as i32;
            for ly in 0..out.dims[1] {
                let y = out.min_coord[1] + ly as i32;
                for lx in 0..out.dims[0] {
                    let x = out.min_coord[0] + lx as i32;
                    let idx = lin(out.dims, lx, ly, lz);
                    if !src.active[idx] {
                        continue;
                    }
                    let c = src.values[idx];
                    let lap = inv_dx2
                        * (src.get_index(x - 1, y, z)
                            + src.get_index(x + 1, y, z)
                            + src.get_index(x, y - 1, z)
                            + src.get_index(x, y + 1, z)
                            + src.get_index(x, y, z - 1)
                            + src.get_index(x, y, z + 1)
                            - 6.0 * c);
                    out.values[idx] = c + dt * lap;
                }
            }
        }
        out = track(&out);
    }
    out
}

/// Unscaled finite differences matching OpenVDB `math::CurvatureStencil` (`Stencils.h:1691-1750`).
#[inline]
fn curvature_terms(src: &ScalarGrid, x: i32, y: i32, z: i32, c: f64) -> Option<(f64, f64, f64)> {
    let xm = src.get_index(x - 1, y, z);
    let xp = src.get_index(x + 1, y, z);
    let ym = src.get_index(x, y - 1, z);
    let yp = src.get_index(x, y + 1, z);
    let zm = src.get_index(x, y, z - 1);
    let zp = src.get_index(x, y, z + 1);
    let dx = 0.5 * (xp - xm);
    let dy = 0.5 * (yp - ym);
    let dz = 0.5 * (zp - zm);
    let dx2 = dx * dx;
    let dy2 = dy * dy;
    let dz2 = dz * dz;
    let norm_grad2 = dx2 + dy2 + dz2;
    if norm_grad2 <= TOL_REAL {
        return None;
    }
    let dxx = xp - 2.0 * c + xm;
    let dyy = yp - 2.0 * c + ym;
    let dzz = zp - 2.0 * c + zm;
    let dxy = 0.25
        * (src.get_index(x + 1, y + 1, z) - src.get_index(x + 1, y - 1, z)
            + src.get_index(x - 1, y - 1, z)
            - src.get_index(x - 1, y + 1, z));
    let dxz = 0.25
        * (src.get_index(x + 1, y, z + 1) - src.get_index(x + 1, y, z - 1)
            + src.get_index(x - 1, y, z - 1)
            - src.get_index(x - 1, y, z + 1));
    let dyz = 0.25
        * (src.get_index(x, y + 1, z + 1) - src.get_index(x, y + 1, z - 1)
            + src.get_index(x, y - 1, z - 1)
            - src.get_index(x, y - 1, z + 1));
    let alpha_m = dx2 * (dyy + dzz) + dy2 * (dxx + dzz) + dz2 * (dxx + dyy)
        - 2.0 * (dx * (dy * dxy + dz * dxz) + dy * dz * dyz);
    let alpha_g = dx2 * (dyy * dzz - dyz * dyz)
        + dy2 * (dxx * dzz - dxz * dxz)
        + dz2 * (dxx * dyy - dxy * dxy)
        + 2.0
            * (dy * dz * (dxy * dxz - dyz * dxx)
                + dx * dz * (dxy * dyz - dxz * dyy)
                + dx * dy * (dxz * dyz - dxy * dzz));
    Some((alpha_m, alpha_g, norm_grad2))
}

/// Exact OpenVDB `LevelSetFilter::meanCurvature()` (`LevelSetFilter.h:385-414`).
pub fn sdf_mean_curvature(grid: &ScalarGrid, iterations: usize) -> ScalarGrid {
    if iterations == 0 {
        return grid.clone();
    }
    let dx = voxel_size(grid.transform);
    let inv_dx2 = 1.0 / (dx * dx);
    let dt = dx * dx / 3.0;
    let mut out = grid.clone();
    for _ in 0..iterations {
        let src = out.clone();
        for lz in 0..out.dims[2] {
            let z = out.min_coord[2] + lz as i32;
            for ly in 0..out.dims[1] {
                let y = out.min_coord[1] + ly as i32;
                for lx in 0..out.dims[0] {
                    let x = out.min_coord[0] + lx as i32;
                    let idx = lin(out.dims, lx, ly, lz);
                    if !src.active[idx] {
                        continue;
                    }
                    let c = src.values[idx];
                    let h_norm_grad = match curvature_terms(&src, x, y, z, c) {
                        Some((alpha_m, _, norm_grad2)) => alpha_m * inv_dx2 / (2.0 * norm_grad2),
                        None => 0.0,
                    };
                    out.values[idx] = c + dt * h_norm_grad;
                }
            }
        }
        out = track(&out);
    }
    out
}

/// Exact OpenVDB `LevelSetFilter::fillet()` (`LevelSetFilter.h:422-460`).
/// Uses `phi + dt * min(kappa_min, 0)` with `dt = dx^2 / 3.0` (NO `|grad|` factor, matching
/// OpenVDB `CurvatureStencil::principalCurvatures().first`).
pub fn sdf_fillet(grid: &ScalarGrid, iterations: usize) -> ScalarGrid {
    if iterations == 0 {
        return grid.clone();
    }
    let dx = voxel_size(grid.transform);
    let inv_2dx = 0.5 / dx;
    let inv_dx2 = 1.0 / (dx * dx);
    let dt = dx * dx / 3.0;
    let mut out = grid.clone();
    for _ in 0..iterations {
        let src = out.clone();
        for lz in 0..out.dims[2] {
            let z = out.min_coord[2] + lz as i32;
            for ly in 0..out.dims[1] {
                let y = out.min_coord[1] + ly as i32;
                for lx in 0..out.dims[0] {
                    let x = out.min_coord[0] + lx as i32;
                    let idx = lin(out.dims, lx, ly, lz);
                    if !src.active[idx] {
                        continue;
                    }
                    let c = src.values[idx];
                    if let Some((alpha_m, alpha_g, norm_grad2)) = curvature_terms(&src, x, y, z, c) {
                        let norm_grad = norm_grad2.sqrt();
                        let ng3 = norm_grad * norm_grad2;
                        let ng4 = norm_grad2 * norm_grad2;
                        let mean = alpha_m * inv_2dx / ng3;
                        let disc = (mean * mean - alpha_g * inv_dx2 / ng4).max(0.0).sqrt();
                        let kappa = mean - disc;
                        if kappa < 0.0 {
                            out.values[idx] = c + dt * kappa;
                        }
                    }
                }
            }
        }
        out = track(&out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prune_keeps_non_uniform_leaf_and_collapses_uniform_16_cube() {
        let mut vals = vec![0.0; 27];
        vals[26] = 27.0;
        let g3 = ScalarGrid {
            min_coord: [0, 0, 0],
            dims: [3, 3, 3],
            transform: Mat4::IDENTITY,
            background: 0.0,
            values: vals,
            active: vec![true; 27],
        };
        let (p3, t3) = prune_with_tiles(&g3, "THRESHOLD", 0.05);
        assert_eq!(p3.active_count(), 27);
        assert!(t3.is_empty());
        assert_eq!(p3.get_index(2, 2, 2), 27.0);

        let n16 = 16 * 16 * 16;
        let g16 = ScalarGrid {
            min_coord: [0, 0, 0],
            dims: [16, 16, 16],
            transform: Mat4::IDENTITY,
            background: 0.0,
            values: vec![5.0; n16],
            active: vec![true; n16],
        };
        let (p16, t16) = prune_with_tiles(&g16, "THRESHOLD", 0.05);
        assert_eq!(p16.active_count(), n16);
        assert_eq!(t16.len(), 8);
        assert!(t16.iter().all(|t| t.active && t.extent == 8 && (t.value - 5.0).abs() < 1e-12));

        let g16_inact = ScalarGrid {
            min_coord: [0, 0, 0],
            dims: [16, 16, 16],
            transform: Mat4::IDENTITY,
            background: 1.5,
            values: vec![-1.5; n16],
            active: vec![false; n16],
        };
        let (_, t_sdf) = prune_with_tiles(&g16_inact, "SDF", 0.0);
        assert_eq!(t_sdf.len(), 8);
        assert!(t_sdf.iter().all(|t| !t.active && t.extent == 8 && t.value == -1.5));
        let (_, t_in) = prune_with_tiles(&g16_inact, "INACTIVE", 0.0);
        assert!(t_in.is_empty(), "background inactive tiles should be erased");
    }

    #[test]
    fn weno5_exact_on_linear_ramp() {
        assert!((weno5(2.0, 2.0, 2.0, 2.0, 2.0) - 2.0).abs() < 1e-12);
        assert!((weno5(-0.5, -0.5, -0.5, -0.5, -0.5) + 0.5).abs() < 1e-12);
    }
}

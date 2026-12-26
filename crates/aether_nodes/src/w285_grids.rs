#![forbid(unsafe_code)]
//! Wave 285: Pure-Rust Blender 5.2.2 LTS Geometry Nodes `grid_sdf_vol` kernels (34 target classes).
//!
//! Conventions match Blender 5.2.2 LTS + OpenVDB:
//! - Index-to-world transform `M` maps integer voxel coord `(i, j, k)` to world space `M * [i, j, k, 1]`.
//! - `CubeGridTopology`: `scale = (bmax - bmin) / res`, `translation = bmin - scale * min_coord`.
//! - `SampleGrid`: `NEAREST` (round), `TRILINEAR` (BoxSampler), `TRIQUADRATIC` (QuadraticSampler).
//! - `GridGradient`, `GridDivergence`, `GridCurl`, `GridLaplacian`: central differences scaled by `1/h` (`1/h^2`).
//! - `GridMean` / `SDFGridMean`, `GridMedian` / `SDFGridMedian`: 3D `(2w+1)^3` spatial filters, NOT scalar reductions.
//! - `SDFGridOffset`: `filter.offset(-distance)` (positive `distance` dilates, subtracting from SDF values).
//! - `SDFGridBoolean`: `INTERSECT=max(a,b)`, `UNION=min(a,b)`, `DIFFERENCE=max(a,-b)`.
//! - `SDFGridLaplacian`, `SDFGridMeanCurvature`, `SDFGridFillet`: iterative level-set flows.

use crate::CatalogValue as V;
use aether_geometry::{Bvh, Mesh};
use aether_math::{Mat4, Ray, Vec3};
use std::collections::BTreeMap;

/// Dense-backed OpenVDB-semantics scalar grid.
#[derive(Debug, Clone)]
pub struct ScalarGrid {
    pub min_coord: [i32; 3],
    pub dims: [usize; 3],
    pub transform: Mat4,
    pub background: f64,
    pub values: Vec<f64>,
    pub active: Vec<bool>,
}

/// Dense-backed OpenVDB-semantics vector grid.
#[derive(Debug, Clone)]
pub struct Vec3Grid {
    pub min_coord: [i32; 3],
    pub dims: [usize; 3],
    pub transform: Mat4,
    pub background: [f64; 3],
    pub values: Vec<[f64; 3]>,
    pub active: Vec<bool>,
}

/// Dense-backed OpenVDB-semantics boolean topology grid.
#[derive(Debug, Clone)]
pub struct BoolGrid {
    pub min_coord: [i32; 3],
    pub dims: [usize; 3],
    pub transform: Mat4,
    pub background: bool,
    pub values: Vec<bool>,
    pub active: Vec<bool>,
}

/// Named grid container matching Blender volume geometry grid maps.
pub type NamedVolume = BTreeMap<String, ScalarGrid>;

#[inline]
fn lin(dims: [usize; 3], x: usize, y: usize, z: usize) -> usize {
    z * dims[1] * dims[0] + y * dims[0] + x
}

#[inline]
fn voxel_spacing(tf: Mat4) -> [f64; 3] {
    let col_len = |c: usize| {
        (tf.m[0][c] * tf.m[0][c] + tf.m[1][c] * tf.m[1][c] + tf.m[2][c] * tf.m[2][c])
            .sqrt()
            .max(1e-9)
    };
    [col_len(0), col_len(1), col_len(2)]
}

#[inline]
fn world_to_index(tf: Mat4, p: [f64; 3]) -> [f64; 3] {
    let inv = tf.inverse_affine().unwrap_or(Mat4::IDENTITY);
    inv.transform_point(Vec3::from_array(p)).to_array()
}

#[inline]
fn index_to_world(tf: Mat4, ijk: [f64; 3]) -> [f64; 3] {
    tf.transform_point(Vec3::from_array(ijk)).to_array()
}

impl ScalarGrid {
    pub fn get_index(&self, x: i32, y: i32, z: i32) -> f64 {
        let lx = x - self.min_coord[0];
        let ly = y - self.min_coord[1];
        let lz = z - self.min_coord[2];
        if lx < 0
            || ly < 0
            || lz < 0
            || lx as usize >= self.dims[0]
            || ly as usize >= self.dims[1]
            || lz as usize >= self.dims[2]
        {
            return self.background;
        }
        self.values[lin(self.dims, lx as usize, ly as usize, lz as usize)]
    }

    pub fn is_active(&self, x: i32, y: i32, z: i32) -> bool {
        let lx = x - self.min_coord[0];
        let ly = y - self.min_coord[1];
        let lz = z - self.min_coord[2];
        if lx < 0
            || ly < 0
            || lz < 0
            || lx as usize >= self.dims[0]
            || ly as usize >= self.dims[1]
            || lz as usize >= self.dims[2]
        {
            return false;
        }
        self.active[lin(self.dims, lx as usize, ly as usize, lz as usize)]
    }

    pub fn active_count(&self) -> usize {
        self.active.iter().filter(|&&a| a).count()
    }
}

impl Vec3Grid {
    pub fn get_index(&self, x: i32, y: i32, z: i32) -> [f64; 3] {
        let lx = x - self.min_coord[0];
        let ly = y - self.min_coord[1];
        let lz = z - self.min_coord[2];
        if lx < 0
            || ly < 0
            || lz < 0
            || lx as usize >= self.dims[0]
            || ly as usize >= self.dims[1]
            || lz as usize >= self.dims[2]
        {
            return self.background;
        }
        self.values[lin(self.dims, lx as usize, ly as usize, lz as usize)]
    }
}

/// 1. `GeometryNodeCubeGridTopology` (`node_geo_cube_grid_topology.cc`).
pub fn cube_grid_topology(
    bounds_min: [f64; 3],
    bounds_max: [f64; 3],
    res: [usize; 3],
    min_coord: [i32; 3],
) -> Result<BoolGrid, String> {
    if res.iter().any(|&r| r == 0) {
        return Err("Resolution must be positive".into());
    }
    if bounds_min[0] >= bounds_max[0]
        || bounds_min[1] >= bounds_max[1]
        || bounds_min[2] >= bounds_max[2]
    {
        return Err("Bounding box volume must be greater than 0".into());
    }
    let scale = [
        (bounds_max[0] - bounds_min[0]) / res[0] as f64,
        (bounds_max[1] - bounds_min[1]) / res[1] as f64,
        (bounds_max[2] - bounds_min[2]) / res[2] as f64,
    ];
    let tr = [
        bounds_min[0] - scale[0] * min_coord[0] as f64,
        bounds_min[1] - scale[1] * min_coord[1] as f64,
        bounds_min[2] - scale[2] * min_coord[2] as f64,
    ];
    let tf = Mat4 {
        m: [
            [scale[0], 0.0, 0.0, tr[0]],
            [0.0, scale[1], 0.0, tr[1]],
            [0.0, 0.0, scale[2], tr[2]],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };
    let n = res[0] * res[1] * res[2];
    Ok(BoolGrid {
        min_coord,
        dims: res,
        transform: tf,
        background: false,
        values: vec![true; n],
        active: vec![true; n],
    })
}

/// 2. `GeometryNodeFieldToGrid`.
pub fn field_to_grid(topo: &BoolGrid, values: &[f64], background: f64) -> ScalarGrid {
    let n = topo.dims[0] * topo.dims[1] * topo.dims[2];
    let mut out = vec![background; n];
    let mut active = vec![false; n];
    let mut k = 0usize;
    for i in 0..n {
        if topo.active[i] && topo.values[i] {
            out[i] = values.get(k).copied().unwrap_or(background);
            active[i] = true;
            k += 1;
        }
    }
    ScalarGrid {
        min_coord: topo.min_coord,
        dims: topo.dims,
        transform: topo.transform,
        background,
        values: out,
        active,
    }
}

/// 3. `GeometryNodeVolumeCube` (`node_geo_volume_cube.cc:138`: `scale = (max - min) / (res - 1)`).
pub fn volume_cube(
    density: &[f64],
    background: f64,
    bmin: [f64; 3],
    bmax: [f64; 3],
    res: [usize; 3],
) -> Result<ScalarGrid, String> {
    if res.iter().any(|&r| r < 2) {
        return Err("Resolution must be greater than 1".into());
    }
    if bmin[0] == bmax[0] || bmin[1] == bmax[1] || bmin[2] == bmax[2] {
        return Err("Bounding box volume must be greater than 0".into());
    }
    let scale = [
        (bmax[0] - bmin[0]) / (res[0] - 1) as f64,
        (bmax[1] - bmin[1]) / (res[1] - 1) as f64,
        (bmax[2] - bmin[2]) / (res[2] - 1) as f64,
    ];
    let tf = Mat4 {
        m: [
            [scale[0], 0.0, 0.0, bmin[0]],
            [0.0, scale[1], 0.0, bmin[1]],
            [0.0, 0.0, scale[2], bmin[2]],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };
    let n = res[0] * res[1] * res[2];
    let mut values = vec![background; n];
    for i in 0..n {
        if let Some(&v) = density.get(i) {
            values[i] = v;
        }
    }
    Ok(ScalarGrid {
        min_coord: [0, 0, 0],
        dims: res,
        transform: tf,
        background,
        values,
        active: vec![true; n],
    })
}

/// 4. `GeometryNodeGridInfo` (`node_geo_grid_info.cc`).
pub fn grid_info(grid: &ScalarGrid) -> (Mat4, f64) {
    (grid.transform, grid.background)
}

/// 5. `GeometryNodeSetGridBackground` (`node_geo_set_grid_background.cc`).
pub fn set_grid_background(grid: &ScalarGrid, background: f64, update_inactive: bool) -> ScalarGrid {
    let mut out = grid.clone();
    out.background = background;
    if update_inactive {
        for (v, &a) in out.values.iter_mut().zip(&out.active) {
            if !a {
                *v = background;
            }
        }
    }
    out
}

/// 6. `GeometryNodeSetGridTransform` (`node_geo_set_grid_transform.cc`).
pub fn set_grid_transform(grid: &ScalarGrid, transform: Mat4) -> (bool, ScalarGrid) {
    let det = transform.determinant_3x3();
    let valid = det.is_finite() && det.abs() > 1e-12;
    let mut out = grid.clone();
    if valid {
        out.transform = transform;
    }
    (valid, out)
}

/// 7. `GeometryNodeSampleGridIndex`.
pub fn sample_grid_index(grid: &ScalarGrid, x: i32, y: i32, z: i32) -> f64 {
    grid.get_index(x, y, z)
}

/// 8. `GeometryNodeSampleGrid` (`NEAREST`, `TRILINEAR`, `TRIQUADRATIC`).
pub fn sample_grid(grid: &ScalarGrid, world_pos: [f64; 3], interpolation: &str) -> f64 {
    let u = world_to_index(grid.transform, world_pos);
    match interpolation {
        "NEAREST" => {
            let ix = u[0].round() as i32;
            let iy = u[1].round() as i32;
            let iz = u[2].round() as i32;
            grid.get_index(ix, iy, iz)
        }
        "TRIQUADRATIC" => {
            // OpenVDB QuadraticSampler: 3-point quadratic Lagrange interpolation on {floor(u)-1, floor(u), floor(u)+1}.
            let base = [u[0].floor() as i32, u[1].floor() as i32, u[2].floor() as i32];
            let mut idx0 = [0i32; 3];
            let mut w = [[0.0f64; 3]; 3];
            for k in 0..3 {
                let d = u[k] - base[k] as f64;
                idx0[k] = base[k] - 1;
                w[k] = [
                    0.5 * d * (d - 1.0),
                    1.0 - d * d,
                    0.5 * d * (d + 1.0),
                ];
            }
            let mut acc = 0.0;
            for dz in 0..3 {
                for dy in 0..3 {
                    let wyz = w[1][dy] * w[2][dz];
                    for dx in 0..3 {
                        acc += w[0][dx]
                            * wyz
                            * grid.get_index(idx0[0] + dx as i32, idx0[1] + dy as i32, idx0[2] + dz as i32);
                    }
                }
            }
            acc
        }
        _ => {
            // TRILINEAR (OpenVDB BoxSampler)
            let ix = u[0].floor() as i32;
            let iy = u[1].floor() as i32;
            let iz = u[2].floor() as i32;
            let fx = u[0] - ix as f64;
            let fy = u[1] - iy as f64;
            let fz = u[2] - iz as f64;
            let c000 = grid.get_index(ix, iy, iz);
            let c100 = grid.get_index(ix + 1, iy, iz);
            let c010 = grid.get_index(ix, iy + 1, iz);
            let c110 = grid.get_index(ix + 1, iy + 1, iz);
            let c001 = grid.get_index(ix, iy, iz + 1);
            let c101 = grid.get_index(ix + 1, iy, iz + 1);
            let c011 = grid.get_index(ix, iy + 1, iz + 1);
            let c111 = grid.get_index(ix + 1, iy + 1, iz + 1);
            let c00 = c000 + (c100 - c000) * fx;
            let c10 = c010 + (c110 - c010) * fx;
            let c01 = c001 + (c101 - c001) * fx;
            let c11 = c011 + (c111 - c011) * fx;
            let c0 = c00 + (c10 - c00) * fy;
            let c1 = c01 + (c11 - c01) * fy;
            c0 + (c1 - c0) * fz
        }
    }
}

fn sample_vec3_trilinear(grid: &Vec3Grid, world_pos: [f64; 3]) -> [f64; 3] {
    let u = world_to_index(grid.transform, world_pos);
    let ix = u[0].floor() as i32;
    let iy = u[1].floor() as i32;
    let iz = u[2].floor() as i32;
    let fx = u[0] - ix as f64;
    let fy = u[1] - iy as f64;
    let fz = u[2] - iz as f64;
    let mut out = [0.0; 3];
    for c in 0..3 {
        let g = |dx, dy, dz| grid.get_index(ix + dx, iy + dy, iz + dz)[c];
        let c00 = g(0, 0, 0) + (g(1, 0, 0) - g(0, 0, 0)) * fx;
        let c10 = g(0, 1, 0) + (g(1, 1, 0) - g(0, 1, 0)) * fx;
        let c01 = g(0, 0, 1) + (g(1, 0, 1) - g(0, 0, 1)) * fx;
        let c11 = g(0, 1, 1) + (g(1, 1, 1) - g(0, 1, 1)) * fx;
        let c0 = c00 + (c10 - c00) * fy;
        let c1 = c01 + (c11 - c01) * fy;
        out[c] = c0 + (c1 - c0) * fz;
    }
    out
}

/// 9. `GeometryNodeGridClip` (`node_geo_grid_clip.cc`).
pub fn grid_clip(grid: &ScalarGrid, min_idx: [i32; 3], max_idx: [i32; 3]) -> ScalarGrid {
    let mut out = grid.clone();
    for lz in 0..out.dims[2] {
        let z = out.min_coord[2] + lz as i32;
        for ly in 0..out.dims[1] {
            let y = out.min_coord[1] + ly as i32;
            for lx in 0..out.dims[0] {
                let x = out.min_coord[0] + lx as i32;
                let inside = x >= min_idx[0]
                    && x <= max_idx[0]
                    && y >= min_idx[1]
                    && y <= max_idx[1]
                    && z >= min_idx[2]
                    && z <= max_idx[2];
                if !inside {
                    let i = lin(out.dims, lx, ly, lz);
                    out.active[i] = false;
                    out.values[i] = out.background;
                }
            }
        }
    }
    out
}

/// 10. `GeometryNodeGridPrune` (`node_geo_grid_prune.cc` + OpenVDB `Prune.h` `8x8x8` leaf tiles).
pub fn grid_prune(grid: &ScalarGrid, mode: &str, threshold: f64) -> ScalarGrid {
    crate::w290_levelset::prune_with_tiles(grid, mode, threshold).0
}

/// 10b. `GeometryNodeGridPrune` returning both dense values and collapsed OpenVDB `8x8x8` tiles.
pub fn grid_prune_with_tiles(
    grid: &ScalarGrid,
    mode: &str,
    threshold: f64,
) -> (ScalarGrid, Vec<crate::w290_levelset::GridTile>) {
    crate::w290_levelset::prune_with_tiles(grid, mode, threshold)
}

/// 11. `GeometryNodeGridDilateAndErode` (`FACE`=6, `FACE_EDGE`=18, `FACE_EDGE_VERTEX`=26).
pub fn grid_dilate_and_erode(grid: &ScalarGrid, connectivity: &str, steps: i32) -> ScalarGrid {
    let mut out = grid.clone();
    if steps == 0 {
        return out;
    }
    let dilate = steps > 0;
    let max_manhattan = match connectivity {
        "FACE_EDGE_VERTEX" | "FACE_EDGE_VERT" => 3,
        "FACE_EDGE" => 2,
        _ => 1,
    };
    let mut offsets = Vec::new();
    for dz in -1i32..=1 {
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let m = dx.abs() + dy.abs() + dz.abs();
                if m >= 1 && m <= max_manhattan {
                    offsets.push([dx, dy, dz]);
                }
            }
        }
    }
    for _ in 0..steps.abs() {
        let prev = out.active.clone();
        for lz in 0..out.dims[2] {
            for ly in 0..out.dims[1] {
                for lx in 0..out.dims[0] {
                    let idx = lin(out.dims, lx, ly, lz);
                    let mut hit = prev[idx];
                    for &[dx, dy, dz] in &offsets {
                        let nx = lx as i32 + dx;
                        let ny = ly as i32 + dy;
                        let nz = lz as i32 + dz;
                        let nbr = if nx >= 0
                            && ny >= 0
                            && nz >= 0
                            && (nx as usize) < out.dims[0]
                            && (ny as usize) < out.dims[1]
                            && (nz as usize) < out.dims[2]
                        {
                            prev[lin(out.dims, nx as usize, ny as usize, nz as usize)]
                        } else {
                            false
                        };
                        if dilate && nbr {
                            hit = true;
                            break;
                        }
                        if !dilate && !nbr {
                            hit = false;
                            break;
                        }
                    }
                    out.active[idx] = hit;
                    if !hit {
                        out.values[idx] = out.background;
                    }
                }
            }
        }
    }
    out
}

/// 12. `GeometryNodeGridMean` / 28. `GeometryNodeSDFGridMean` (OpenVDB separable box mean filter).
pub fn grid_mean(grid: &ScalarGrid, width: usize, iterations: usize) -> ScalarGrid {
    let mut out = grid.clone();
    if width == 0 || iterations == 0 {
        return out;
    }
    let w = width as i32;
    let inv = 1.0 / (2 * w + 1) as f64;
    for _ in 0..iterations {
        for axis in 0..3 {
            let src = out.clone();
            for lz in 0..out.dims[2] {
                for ly in 0..out.dims[1] {
                    for lx in 0..out.dims[0] {
                        let idx = lin(out.dims, lx, ly, lz);
                        if !src.active[idx] {
                            continue;
                        }
                        let mut sum = 0.0;
                        for k in -w..=w {
                            let x = src.min_coord[0] + lx as i32 + if axis == 0 { k } else { 0 };
                            let y = src.min_coord[1] + ly as i32 + if axis == 1 { k } else { 0 };
                            let z = src.min_coord[2] + lz as i32 + if axis == 2 { k } else { 0 };
                            sum += src.get_index(x, y, z);
                        }
                        out.values[idx] = sum * inv;
                    }
                }
            }
        }
    }
    out
}

/// 13. `GeometryNodeGridMedian` / 29. `GeometryNodeSDFGridMedian` (3D box median filter).
pub fn grid_median(grid: &ScalarGrid, width: usize, iterations: usize) -> ScalarGrid {
    let mut out = grid.clone();
    if width == 0 || iterations == 0 {
        return out;
    }
    let w = width as i32;
    let side = (2 * width + 1) * (2 * width + 1) * (2 * width + 1);
    let mut buf = Vec::with_capacity(side);
    for _ in 0..iterations {
        let src = out.clone();
        for lz in 0..out.dims[2] {
            for ly in 0..out.dims[1] {
                for lx in 0..out.dims[0] {
                    let idx = lin(out.dims, lx, ly, lz);
                    if !src.active[idx] {
                        continue;
                    }
                    buf.clear();
                    for dz in -w..=w {
                        for dy in -w..=w {
                            for dx in -w..=w {
                                buf.push(src.get_index(
                                    src.min_coord[0] + lx as i32 + dx,
                                    src.min_coord[1] + ly as i32 + dy,
                                    src.min_coord[2] + lz as i32 + dz,
                                ));
                            }
                        }
                    }
                    buf.sort_by(f64::total_cmp);
                    out.values[idx] = buf[buf.len() / 2];
                }
            }
        }
    }
    out
}

/// 14. `GeometryNodeGridGradient` (central differences matching `openvdb::tools::gradient`).
pub fn grid_gradient(grid: &ScalarGrid) -> Vec3Grid {
    let h = voxel_spacing(grid.transform);
    let inv2 = [0.5 / h[0], 0.5 / h[1], 0.5 / h[2]];
    let n = grid.dims[0] * grid.dims[1] * grid.dims[2];
    let mut vals = vec![[0.0; 3]; n];
    for lz in 0..grid.dims[2] {
        let z = grid.min_coord[2] + lz as i32;
        for ly in 0..grid.dims[1] {
            let y = grid.min_coord[1] + ly as i32;
            for lx in 0..grid.dims[0] {
                let x = grid.min_coord[0] + lx as i32;
                let idx = lin(grid.dims, lx, ly, lz);
                if !grid.active[idx] {
                    continue;
                }
                vals[idx] = [
                    (grid.get_index(x + 1, y, z) - grid.get_index(x - 1, y, z)) * inv2[0],
                    (grid.get_index(x, y + 1, z) - grid.get_index(x, y - 1, z)) * inv2[1],
                    (grid.get_index(x, y, z + 1) - grid.get_index(x, y, z - 1)) * inv2[2],
                ];
            }
        }
    }
    Vec3Grid {
        min_coord: grid.min_coord,
        dims: grid.dims,
        transform: grid.transform,
        background: [0.0; 3],
        values: vals,
        active: grid.active.clone(),
    }
}

/// 15. `GeometryNodeGridDivergence` (central differences matching `openvdb::tools::divergence`).
pub fn grid_divergence(grid: &Vec3Grid) -> ScalarGrid {
    let h = voxel_spacing(grid.transform);
    let inv2 = [0.5 / h[0], 0.5 / h[1], 0.5 / h[2]];
    let n = grid.dims[0] * grid.dims[1] * grid.dims[2];
    let mut vals = vec![0.0; n];
    for lz in 0..grid.dims[2] {
        let z = grid.min_coord[2] + lz as i32;
        for ly in 0..grid.dims[1] {
            let y = grid.min_coord[1] + ly as i32;
            for lx in 0..grid.dims[0] {
                let x = grid.min_coord[0] + lx as i32;
                let idx = lin(grid.dims, lx, ly, lz);
                if !grid.active[idx] {
                    continue;
                }
                let dvx = (grid.get_index(x + 1, y, z)[0] - grid.get_index(x - 1, y, z)[0]) * inv2[0];
                let dvy = (grid.get_index(x, y + 1, z)[1] - grid.get_index(x, y - 1, z)[1]) * inv2[1];
                let dvz = (grid.get_index(x, y, z + 1)[2] - grid.get_index(x, y, z - 1)[2]) * inv2[2];
                vals[idx] = dvx + dvy + dvz;
            }
        }
    }
    ScalarGrid {
        min_coord: grid.min_coord,
        dims: grid.dims,
        transform: grid.transform,
        background: 0.0,
        values: vals,
        active: grid.active.clone(),
    }
}

/// 16. `GeometryNodeGridCurl` (central differences matching `openvdb::tools::curl`).
pub fn grid_curl(grid: &Vec3Grid) -> Vec3Grid {
    let h = voxel_spacing(grid.transform);
    let inv2 = [0.5 / h[0], 0.5 / h[1], 0.5 / h[2]];
    let n = grid.dims[0] * grid.dims[1] * grid.dims[2];
    let mut vals = vec![[0.0; 3]; n];
    for lz in 0..grid.dims[2] {
        let z = grid.min_coord[2] + lz as i32;
        for ly in 0..grid.dims[1] {
            let y = grid.min_coord[1] + ly as i32;
            for lx in 0..grid.dims[0] {
                let x = grid.min_coord[0] + lx as i32;
                let idx = lin(grid.dims, lx, ly, lz);
                if !grid.active[idx] {
                    continue;
                }
                let dvz_dy = (grid.get_index(x, y + 1, z)[2] - grid.get_index(x, y - 1, z)[2]) * inv2[1];
                let dvy_dz = (grid.get_index(x, y, z + 1)[1] - grid.get_index(x, y, z - 1)[1]) * inv2[2];
                let dvx_dz = (grid.get_index(x, y, z + 1)[0] - grid.get_index(x, y, z - 1)[0]) * inv2[2];
                let dvz_dx = (grid.get_index(x + 1, y, z)[2] - grid.get_index(x - 1, y, z)[2]) * inv2[0];
                let dvy_dx = (grid.get_index(x + 1, y, z)[1] - grid.get_index(x - 1, y, z)[1]) * inv2[0];
                let dvx_dy = (grid.get_index(x, y + 1, z)[0] - grid.get_index(x, y - 1, z)[0]) * inv2[1];
                vals[idx] = [dvz_dy - dvy_dz, dvx_dz - dvz_dx, dvy_dx - dvx_dy];
            }
        }
    }
    Vec3Grid {
        min_coord: grid.min_coord,
        dims: grid.dims,
        transform: grid.transform,
        background: [0.0; 3],
        values: vals,
        active: grid.active.clone(),
    }
}

/// 17. `GeometryNodeGridLaplacian` (6-neighbor stencil matching `openvdb::tools::laplacian`).
pub fn grid_laplacian(grid: &ScalarGrid) -> ScalarGrid {
    let h = voxel_spacing(grid.transform);
    let inv2 = [1.0 / (h[0] * h[0]), 1.0 / (h[1] * h[1]), 1.0 / (h[2] * h[2])];
    let n = grid.dims[0] * grid.dims[1] * grid.dims[2];
    let mut vals = vec![0.0; n];
    for lz in 0..grid.dims[2] {
        let z = grid.min_coord[2] + lz as i32;
        for ly in 0..grid.dims[1] {
            let y = grid.min_coord[1] + ly as i32;
            for lx in 0..grid.dims[0] {
                let x = grid.min_coord[0] + lx as i32;
                let idx = lin(grid.dims, lx, ly, lz);
                if !grid.active[idx] {
                    continue;
                }
                let c = grid.values[idx];
                let dxx = (grid.get_index(x + 1, y, z) - 2.0 * c + grid.get_index(x - 1, y, z)) * inv2[0];
                let dyy = (grid.get_index(x, y + 1, z) - 2.0 * c + grid.get_index(x, y - 1, z)) * inv2[1];
                let dzz = (grid.get_index(x, y, z + 1) - 2.0 * c + grid.get_index(x, y, z - 1)) * inv2[2];
                vals[idx] = dxx + dyy + dzz;
            }
        }
    }
    ScalarGrid {
        min_coord: grid.min_coord,
        dims: grid.dims,
        transform: grid.transform,
        background: 0.0,
        values: vals,
        active: grid.active.clone(),
    }
}

/// 18. `GeometryNodeGridAdvect` (`node_geo_grid_advect.cc`).
/// Supports `SEMI`, `MID`/`MIDPOINT`/`RUNGE_KUTTA_2`, `RK3`/`RUNGE_KUTTA_3`, `RK4`/`RUNGE_KUTTA_4`,
/// `MAC` (MacCormack), and `BFECC`, plus limiters `NONE`, `CLAMP`, `REVERT`.
pub fn grid_advect(
    grid: &ScalarGrid,
    vel: &Vec3Grid,
    dt: f64,
    scheme: &str,
    limiter: &str,
) -> ScalarGrid {
    let mut out = grid.clone();
    let sub = |a: [f64; 3], b: [f64; 3], s: f64| [a[0] - b[0] * s, a[1] - b[1] * s, a[2] - b[2] * s];
    let trace = |p: [f64; 3], step: f64, sname: &str| -> [f64; 3] {
        match sname {
            "MID" | "RUNGE_KUTTA_2" | "MIDPOINT" => {
                let v1 = sample_vec3_trilinear(vel, p);
                let v2 = sample_vec3_trilinear(vel, sub(p, v1, 0.5 * step));
                sub(p, v2, step)
            }
            "RK3" | "RUNGE_KUTTA_3" => {
                let v1 = sample_vec3_trilinear(vel, p);
                let v2 = sample_vec3_trilinear(vel, sub(p, v1, 0.5 * step));
                let v3 = sample_vec3_trilinear(
                    vel,
                    sub(p, [2.0 * v2[0] - v1[0], 2.0 * v2[1] - v1[1], 2.0 * v2[2] - v1[2]], step),
                );
                let avg = [
                    (v1[0] + 4.0 * v2[0] + v3[0]) / 6.0,
                    (v1[1] + 4.0 * v2[1] + v3[1]) / 6.0,
                    (v1[2] + 4.0 * v2[2] + v3[2]) / 6.0,
                ];
                sub(p, avg, step)
            }
            "RK4" | "RUNGE_KUTTA_4" => {
                let v1 = sample_vec3_trilinear(vel, p);
                let v2 = sample_vec3_trilinear(vel, sub(p, v1, 0.5 * step));
                let v3 = sample_vec3_trilinear(vel, sub(p, v2, 0.5 * step));
                let v4 = sample_vec3_trilinear(vel, sub(p, v3, step));
                let avg = [
                    (v1[0] + 2.0 * v2[0] + 2.0 * v3[0] + v4[0]) / 6.0,
                    (v1[1] + 2.0 * v2[1] + 2.0 * v3[1] + v4[1]) / 6.0,
                    (v1[2] + 2.0 * v2[2] + 2.0 * v3[2] + v4[2]) / 6.0,
                ];
                sub(p, avg, step)
            }
            _ => {
                let v = sample_vec3_trilinear(vel, p);
                sub(p, v, step)
            }
        }
    };
    let stencil_minmax = |world_pos: [f64; 3]| -> (f64, f64) {
        let u = world_to_index(grid.transform, world_pos);
        let ix = u[0].floor() as i32;
        let iy = u[1].floor() as i32;
        let iz = u[2].floor() as i32;
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for dz in 0..=1 {
            for dy in 0..=1 {
                for dx in 0..=1 {
                    let v = grid.get_index(ix + dx, iy + dy, iz + dz);
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
        }
        (lo, hi)
    };
    let semi_step = if matches!(scheme, "MAC" | "BFECC") {
        Some(grid_advect(grid, vel, dt, "SEMI", "NONE"))
    } else {
        None
    };
    for lz in 0..out.dims[2] {
        let z = out.min_coord[2] + lz as i32;
        for ly in 0..out.dims[1] {
            let y = out.min_coord[1] + ly as i32;
            for lx in 0..out.dims[0] {
                let x = out.min_coord[0] + lx as i32;
                let idx = lin(out.dims, lx, ly, lz);
                if !out.active[idx] {
                    continue;
                }
                let p = index_to_world(out.transform, [x as f64, y as f64, z as f64]);
                let back_semi = trace(p, dt, "SEMI");
                let v_semi = sample_grid(grid, back_semi, "TRILINEAR");
                let (val, back_ref) = if let Some(ref fwd_src) = semi_step {
                    let p_fwd = trace(p, -dt, "SEMI");
                    let phi_hat = sample_grid(fwd_src, p_fwd, "TRILINEAR");
                    let err = 0.5 * (grid.values[idx] - phi_hat);
                    if scheme == "BFECC" {
                        let p_b = trace(p, dt, "SEMI");
                        let b_val = sample_grid(grid, p_b, "TRILINEAR");
                        (b_val + err, p_b)
                    } else {
                        (v_semi + err, back_semi)
                    }
                } else {
                    let back = trace(p, dt, scheme);
                    (sample_grid(grid, back, "TRILINEAR"), back)
                };
                out.values[idx] = match limiter {
                    "CLAMP" => {
                        let (lo, hi) = stencil_minmax(back_ref);
                        val.clamp(lo, hi)
                    }
                    "REVERT" => {
                        let (lo, hi) = stencil_minmax(back_ref);
                        if val < lo || val > hi { v_semi } else { val }
                    }
                    _ => val,
                };
            }
        }
    }
    out
}

/// 19. `GeometryNodeGridVoxelize` (dense representation is already voxelized).
pub fn grid_voxelize(grid: &ScalarGrid) -> ScalarGrid {
    grid.clone()
}

/// 20. `GeometryNodeGridToPoints` -> `(world_pos, value, xyz, is_tile, extent)`.
pub fn grid_to_points(grid: &ScalarGrid) -> Vec<([f64; 3], f64, [i32; 3], bool, i32)> {
    let mut out = Vec::new();
    for lz in 0..grid.dims[2] {
        let z = grid.min_coord[2] + lz as i32;
        for ly in 0..grid.dims[1] {
            let y = grid.min_coord[1] + ly as i32;
            for lx in 0..grid.dims[0] {
                let x = grid.min_coord[0] + lx as i32;
                let idx = lin(grid.dims, lx, ly, lz);
                if grid.active[idx] {
                    let wp = index_to_world(grid.transform, [x as f64, y as f64, z as f64]);
                    out.push((wp, grid.values[idx], [x, y, z], false, 1));
                }
            }
        }
    }
    out
}

/// Iterates explicit active VDB regions as voxel-index context entries.
///
/// Each item is `(origin, is_tile, extent)`, where `origin` is the region's
/// minimum coordinate and `extent` is `[side; 3]` for a tile side of 8, 128,
/// or 4096, or a leaf voxel of side 1. Active background is included and
/// inactive regions are excluded. This describes active-region context only:
/// it does not include Blender FieldToGrid's implicit infinite background,
/// graph field dispatch, or an OpenVDB iteration ordering guarantee.
pub fn input_voxel_index_sparse<const N: usize, T: Copy>(
    grid: &aether_io::vdb_dense::SparseGrid<N, T>,
) -> impl Iterator<Item = ([i32; 3], bool, [i32; 3])> + '_ {
    grid.active_regions()
        .map(|(origin, side, _values)| (origin, side != 1, [side; 3]))
}

#[cfg(test)]
mod sparse_voxel_index_tests {
    use super::input_voxel_index_sparse;
    use aether_io::vdb_dense::{
        read_sparse_grid, write_sparse_archive, SparseArchiveGrid, SparseEncoding, SparseGrid,
    };

    type Row = ([i32; 3], bool, [i32; 3]);

    fn empty_grid() -> SparseGrid<1, f32> {
        SparseGrid::from_background(
            [0.0],
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        )
        .unwrap()
    }

    fn round_trip(grid: &SparseGrid<1, f32>) -> SparseGrid<1, f32> {
        let bytes = write_sparse_archive(
            &[SparseArchiveGrid::Float("density", grid)],
            SparseEncoding::ZipActive,
        )
        .unwrap();
        read_sparse_grid::<1>(&bytes, "density").unwrap()
    }

    fn sorted_rows(rows: impl Iterator<Item = Row>) -> Vec<Row> {
        let mut rows: Vec<Row> = rows.collect();
        rows.sort_by_key(|row| row.0);
        rows
    }

    // Actual Blender 5.2.2 d13f752e3b9c oracle results: GeometryNodeInputVoxelIndex
    // (seven outputs) through FieldToGrid -> GridToPoints readback. Expected
    // tuples are independent coordinate-sorted sets, not output-order claims.

    #[test]
    fn dense_signed_voxels_round_trip() {
        // min [-2, 3, -4], dims [2, 2, 2].
        let mut grid = empty_grid();
        for z in -4_i32..-2 {
            for y in 3_i32..5 {
                for x in -2_i32..0 {
                    let value = if [x, y, z] == [-2, 3, -4] {
                        0.0 // active background voxel
                    } else {
                        1.0
                    };
                    grid.set_voxel([x, y, z], [value], true).unwrap();
                }
            }
        }

        let read = round_trip(&grid);
        let actual = sorted_rows(input_voxel_index_sparse(&read));
        let mut expected = Vec::new();
        for z in -4_i32..-2 {
            for y in 3_i32..5 {
                for x in -2_i32..0 {
                    expected.push(([x, y, z], false, [1; 3]));
                }
            }
        }
        let expected = sorted_rows(expected.into_iter());

        assert_eq!(actual.len(), 8);
        assert!(actual.iter().all(|row| !row.1 && row.2 == [1; 3]));
        assert_eq!(actual, expected);
    }

    #[test]
    fn mixed_pruned_regions_round_trip() {
        // min [-8, -8, -8], dims [9, 8, 8]: one 8-tile and 64 x=0 leaves.
        let mut grid = empty_grid();
        grid.insert_tile([-8, -8, -8], 8, [0.0], true)
            .unwrap();
        for y in -8_i32..0 {
            for z in -8_i32..0 {
                let value = if y == -8 && z == -8 { 0.0 } else { 1.0 };
                grid.set_voxel([0, y, z], [value], true).unwrap();
            }
        }

        let read = round_trip(&grid);
        let actual = sorted_rows(input_voxel_index_sparse(&read));
        let mut expected = vec![([-8, -8, -8], true, [8; 3])];
        for y in -8_i32..0 {
            for z in -8_i32..0 {
                expected.push(([0, y, z], false, [1; 3]));
            }
        }

        assert_eq!(actual.len(), 65);
        assert_eq!(actual, sorted_rows(expected.into_iter()));
    }

    #[test]
    fn isolated_tile_excludes_inactive_nonbackground_leaf() {
        let mut grid = empty_grid();
        grid.insert_tile([8, -16, 0], 8, [3.0], true)
            .unwrap();
        grid.set_voxel([0, 0, 0], [9.0], false).unwrap();

        let expected = vec![([8, -16, 0], true, [8; 3])];
        assert_eq!(sorted_rows(input_voxel_index_sparse(&grid)), expected);
        let read = round_trip(&grid);
        assert_eq!(sorted_rows(input_voxel_index_sparse(&read)), expected);
    }

    #[test]
    fn large_tiles_keep_two_source_regions() {
        let mut grid = empty_grid();
        grid.insert_tile([0, 0, 0], 128, [1.0], true)
            .unwrap();
        grid.insert_tile([4096, 0, 0], 4096, [2.0], true)
            .unwrap();

        // Source semantics only; this is not a Blender oracle check.
        let actual = sorted_rows(input_voxel_index_sparse(&grid));
        assert_eq!(actual.len(), 2);
        assert_eq!(
            actual,
            vec![
                ([0, 0, 0], true, [128; 3]),
                ([4096, 0, 0], true, [4096; 3]),
            ]
        );
    }
}

/// 21. `GeometryNodeGridToMesh` (reuses `aether_geometry::isurface::surface_nets`).
pub fn grid_to_mesh(grid: &ScalarGrid, threshold: f64) -> Option<Mesh> {
    if grid.background == 0.0
        && threshold > 0.0
        && grid.values.iter().all(|&v| v.is_finite() && v >= 0.0)
    {
        let origin = grid.min_coord.map(|c| c as f64 - 0.5);
        let mut mesh = aether_geometry::isurface::surface_nets(
            &grid.values,
            grid.dims,
            1.0,
            origin,
            threshold,
            false,
        )?;
        for v in &mut mesh.vertices {
            let world = index_to_world(grid.transform, *v).map(|x| x as f32 as f64);
            if world.iter().any(|x| !x.is_finite()) {
                return None;
            }
            *v = world;
        }
        mesh.recompute_normals();
        return Some(mesh);
    }
    let h = voxel_spacing(grid.transform);
    let orig = index_to_world(
        grid.transform,
        [grid.min_coord[0] as f64, grid.min_coord[1] as f64, grid.min_coord[2] as f64],
    );
    let is_sdf = grid.values.iter().any(|&v| v < 0.0);
    aether_geometry::isurface::surface_nets(&grid.values, grid.dims, h[0], orig, threshold, is_sdf)
}

/// 22. `GeometryNodeDistributePointsInGrid` (deterministic MT19937; dense x/y/z order, 64-point cap).
pub fn distribute_points_in_grid(
    grid: &ScalarGrid,
    density: f64,
    seed: u64,
    threshold: f64,
) -> Vec<[f64; 3]> {
    struct Mt19937 {
        state: [u32; 624],
        index: usize,
    }

    impl Mt19937 {
        fn new(seed: u32) -> Self {
            let mut state = [0u32; 624];
            state[0] = seed;
            for i in 1..624 {
                state[i] = 1_812_433_253u32
                    .wrapping_mul(state[i - 1] ^ (state[i - 1] >> 30))
                    .wrapping_add(i as u32);
            }
            Self { state, index: 624 }
        }

        fn twist(&mut self) {
            for i in 0..624 {
                let y = (self.state[i] & 0x8000_0000)
                    | (self.state[(i + 1) % 624] & 0x7fff_ffff);
                let mut x = y >> 1;
                if y & 1 != 0 {
                    x ^= 0x9908_b0df;
                }
                self.state[i] = self.state[(i + 397) % 624] ^ x;
            }
            self.index = 0;
        }

        fn next_u32(&mut self) -> u32 {
            if self.index >= 624 {
                self.twist();
            }
            let mut y = self.state[self.index];
            self.index += 1;
            y ^= y >> 11;
            y ^= (y << 7) & 0x9d2c_5680;
            y ^= (y << 15) & 0xefc6_0000;
            y ^= y >> 18;
            y
        }

        fn next_f64(&mut self) -> f64 {
            let a = self.next_u32() as f64;
            let b = self.next_u32() as f64;
            let value = (a + b * 4_294_967_296.0) / 18_446_744_073_709_551_616.0;
            if value >= 1.0 {
                f64::from_bits(1.0f64.to_bits() - 1)
            } else {
                value
            }
        }
    }

    let total = match grid.dims[0]
        .checked_mul(grid.dims[1])
        .and_then(|n| n.checked_mul(grid.dims[2]))
    {
        Some(total) => total,
        None => return Vec::new(),
    };
    if grid.active.len() < total || grid.values.len() < total {
        return Vec::new();
    }

    let h = voxel_spacing(grid.transform);
    let vol = h[0] * h[1] * h[2];
    if !vol.is_finite() || vol <= 0.0 {
        return Vec::new();
    }

    let mut rng = Mt19937::new(seed as u32);
    let mut pts = Vec::new();
    let emit_point = |rng: &mut Mt19937,
                      pts: &mut Vec<[f64; 3]>,
                      x: i32,
                      y: i32,
                      z: i32| {
        let zdraw = rng.next_f64();
        let ydraw = rng.next_f64();
        let xdraw = rng.next_f64();
        let p = index_to_world(
            grid.transform,
            [
                x as f64 - 0.5 + xdraw,
                y as f64 - 0.5 + ydraw,
                z as f64 - 0.5 + zdraw,
            ],
        );
        let rounded = [p[0] as f32 as f64, p[1] as f32 as f64, p[2] as f32 as f64];
        if rounded.iter().all(|v| v.is_finite()) {
            pts.push(rounded);
        }
    };

    // Dense index order matches OpenVDB within one leaf. Sparse multi-leaf / tile
    // traversal, and densities above the local cap, remain outside exact parity.
    for lx in 0..grid.dims[0] {
        for ly in 0..grid.dims[1] {
            for lz in 0..grid.dims[2] {
                let (Ok(dx), Ok(dy), Ok(dz)) = (
                    i32::try_from(lx),
                    i32::try_from(ly),
                    i32::try_from(lz),
                ) else {
                    return pts;
                };
                let Some(x) = grid.min_coord[0].checked_add(dx) else {
                    return pts;
                };
                let Some(y) = grid.min_coord[1].checked_add(dy) else {
                    return pts;
                };
                let Some(z) = grid.min_coord[2].checked_add(dz) else {
                    return pts;
                };
                let idx = lin(grid.dims, lx, ly, lz);
                if !grid.active[idx] {
                    continue;
                }
                if grid.values[idx] <= threshold {
                    let _ = rng.next_f64();
                    continue;
                }

                let expected = (grid.values[idx] as f32 as f64)
                    * (density.max(0.0) as f32 as f64)
                    * vol;
                if !expected.is_finite() || expected < 0.0 {
                    let _ = rng.next_f64();
                    continue;
                }

                let capped = expected.min(64.0);
                let base = capped.floor() as usize;
                for _ in 0..base {
                    emit_point(&mut rng, &mut pts, x, y, z);
                }
                let extra = rng.next_f64() < capped - base as f64;
                if extra {
                    emit_point(&mut rng, &mut pts, x, y, z);
                }
            }
        }
    }
    pts
}

/// 22b. `GeometryNodeDistributePointsInGrid` (`DENSITY_GRID` mode, exact match to
/// `node_geo_distribute_points_in_grid.cc:125-172`).
pub fn distribute_points_in_grid_grid_mode(
    grid: &ScalarGrid,
    spacing: [f64; 3],
    threshold: f64,
) -> Vec<[f64; 3]> {
    let vs = voxel_spacing(grid.transform);
    let sx = (spacing[0] / vs[0]).abs();
    let sy = (spacing[1] / vs[1]).abs();
    let sz = (spacing[2] / vs[2]).abs();
    if sx.min(sy).min(sz) < 0.0001 {
        return Vec::new();
    }
    let mut pts = Vec::new();
    for lz in 0..grid.dims[2] {
        let iz = grid.min_coord[2] + lz as i32;
        for ly in 0..grid.dims[1] {
            let iy = grid.min_coord[1] + ly as i32;
            for lx in 0..grid.dims[0] {
                let ix = grid.min_coord[0] + lx as i32;
                let idx = lin(grid.dims, lx, ly, lz);
                if !grid.active[idx] || grid.values[idx] < threshold {
                    continue;
                }
                let bx0 = ix as f64 - 0.5;
                let by0 = iy as f64 - 0.5;
                let bz0 = iz as f64 - 0.5;
                let bx1 = ix as f64 + 0.5;
                let by1 = iy as f64 + 0.5;
                let bz1 = iz as f64 + 0.5;
                let mut x = (bx0 / sx).ceil() * sx;
                while x < bx1 {
                    let mut y = (by0 / sy).ceil() * sy;
                    while y < by1 {
                        let mut z = (bz0 / sz).ceil() * sz;
                        while z < bz1 {
                            pts.push(index_to_world(grid.transform, [x, y, z]));
                            z += sz;
                        }
                        y += sy;
                    }
                    x += sx;
                }
            }
        }
    }
    pts
}

fn is_inside_mesh(bvh: &Bvh, p: Vec3) -> bool {
    let dir = Vec3::new(0.812341, 0.427189, 0.396811).normalize();
    let mut hits = 0usize;
    let mut orig = p;
    for _ in 0..16 {
        let Some(hit) = bvh.raycast(Ray { origin: orig, direction: dir }) else {
            break;
        };
        hits += 1;
        orig = Vec3::from_array(hit.point) + dir * 1e-4;
    }
    hits % 2 == 1
}

/// 23. `GeometryNodeMeshToSDFGrid` (`node_geo_mesh_to_sdf_grid.cc`).
pub fn mesh_to_sdf_grid(mesh: &Mesh, voxel_size: f64, band_width: i32) -> ScalarGrid {
    let vs = voxel_size.max(1e-4);
    let bw = band_width.max(1);
    let bb = mesh.bounds();
    let pad = (bw as f64 + 1.0) * vs;
    let min_i = [
        ((bb.min.x - pad) / vs).floor() as i32,
        ((bb.min.y - pad) / vs).floor() as i32,
        ((bb.min.z - pad) / vs).floor() as i32,
    ];
    let max_i = [
        ((bb.max.x + pad) / vs).ceil() as i32,
        ((bb.max.y + pad) / vs).ceil() as i32,
        ((bb.max.z + pad) / vs).ceil() as i32,
    ];
    let dims = [
        (max_i[0] - min_i[0] + 1).max(1) as usize,
        (max_i[1] - min_i[1] + 1).max(1) as usize,
        (max_i[2] - min_i[2] + 1).max(1) as usize,
    ];
    let bg = bw as f64 * vs;
    let tf = Mat4 {
        m: [
            [vs, 0.0, 0.0, 0.0],
            [0.0, vs, 0.0, 0.0],
            [0.0, 0.0, vs, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };
    let bvh = Bvh::from_mesh(mesh);
    let n = dims[0] * dims[1] * dims[2];
    let mut values = vec![bg; n];
    let mut active = vec![false; n];
    for lz in 0..dims[2] {
        let z = min_i[2] + lz as i32;
        for ly in 0..dims[1] {
            let y = min_i[1] + ly as i32;
            for lx in 0..dims[0] {
                let x = min_i[0] + lx as i32;
                let p = Vec3::new(x as f64 * vs, y as f64 * vs, z as f64 * vs);
                if let Some(hit) = bvh.nearest_point(p) {
                    let sign = if is_inside_mesh(&bvh, p) { -1.0 } else { 1.0 };
                    let sd = hit.distance * sign;
                    let idx = lin(dims, lx, ly, lz);
                    if sd.abs() <= bg {
                        values[idx] = sd;
                        active[idx] = true;
                    } else {
                        values[idx] = if sd < 0.0 { -bg } else { bg };
                    }
                }
            }
        }
    }
    ScalarGrid { min_coord: min_i, dims, transform: tf, background: bg, values, active }
}

/// 24. `GeometryNodeMeshToDensityGrid`.
pub fn mesh_to_density_grid(
    mesh: &Mesh,
    density: f64,
    voxel_size: f64,
    gradient_width: f64,
) -> ScalarGrid {
    let bw = ((gradient_width / voxel_size.max(1e-4)).ceil() as i32).max(2);
    let sdf = mesh_to_sdf_grid(mesh, voxel_size, bw);
    let gw = gradient_width.max(voxel_size * 0.5).max(1e-6);
    let mut vals = vec![0.0; sdf.values.len()];
    let mut active = vec![false; sdf.values.len()];
    for (i, &sd) in sdf.values.iter().enumerate() {
        let t = (-sd / gw).clamp(0.0, 1.0);
        if t > 0.0 {
            vals[i] = t * density;
            active[i] = true;
        }
    }
    ScalarGrid {
        min_coord: sdf.min_coord,
        dims: sdf.dims,
        transform: sdf.transform,
        background: 0.0,
        values: vals,
        active,
    }
}

/// 25. `GeometryNodePointsToSDFGrid` (`node_geo_points_to_sdf_grid.cc` + `points_to_volume.cc:57-82`).
/// Note: Blender 5.2.2 LTS runs `ParticlesToLevelSet` in index space with background `1.0`
/// and calls `transform().postScale(voxel_size)` afterwards, so stored values are
/// `world_dist / voxel_size` clamped to `[-1.0, 1.0]` with `background = 1.0`.
pub fn points_to_sdf_grid(points: &[[f64; 3]], radii: &[f64], voxel_size: f64) -> ScalarGrid {
    let vs = voxel_size.max(1e-4);
    let bg = 1.0;
    if points.is_empty() {
        return ScalarGrid {
            min_coord: [0, 0, 0],
            dims: [1, 1, 1],
            transform: Mat4::from_scale(Vec3::new(vs, vs, vs)),
            background: bg,
            values: vec![bg],
            active: vec![false],
        };
    }
    let mut bmin = [f64::INFINITY; 3];
    let mut bmax = [f64::NEG_INFINITY; 3];
    for (i, p) in points.iter().enumerate() {
        let r = radii.get(i).or_else(|| radii.first()).copied().unwrap_or(0.5).max(0.0) / vs + bg;
        for k in 0..3 {
            bmin[k] = bmin[k].min(p[k] / vs - r);
            bmax[k] = bmax[k].max(p[k] / vs + r);
        }
    }
    let min_i = [
        bmin[0].floor() as i32,
        bmin[1].floor() as i32,
        bmin[2].floor() as i32,
    ];
    let max_i = [
        bmax[0].ceil() as i32,
        bmax[1].ceil() as i32,
        bmax[2].ceil() as i32,
    ];
    let dims = [
        (max_i[0] - min_i[0] + 1).max(1) as usize,
        (max_i[1] - min_i[1] + 1).max(1) as usize,
        (max_i[2] - min_i[2] + 1).max(1) as usize,
    ];
    let tf = Mat4 {
        m: [
            [vs, 0.0, 0.0, 0.0],
            [0.0, vs, 0.0, 0.0],
            [0.0, 0.0, vs, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };
    let n = dims[0] * dims[1] * dims[2];
    let mut values = vec![bg; n];
    let mut active = vec![false; n];
    for lz in 0..dims[2] {
        let z = min_i[2] + lz as i32;
        for ly in 0..dims[1] {
            let y = min_i[1] + ly as i32;
            for lx in 0..dims[0] {
                let x = min_i[0] + lx as i32;
                let p = Vec3::new(x as f64, y as f64, z as f64);
                let mut best = f64::INFINITY;
                for (i, pt) in points.iter().enumerate() {
                    let r = radii.get(i).or_else(|| radii.first()).copied().unwrap_or(0.5).max(0.0) / vs;
                    let q = Vec3::new(pt[0] / vs, pt[1] / vs, pt[2] / vs);
                    best = best.min(p.distance(q) - r);
                }
                let idx = lin(dims, lx, ly, lz);
                if best.abs() < bg {
                    values[idx] = best;
                    active[idx] = true;
                } else {
                    values[idx] = if best < 0.0 { -bg } else { bg };
                }
            }
        }
    }
    ScalarGrid { min_coord: min_i, dims, transform: tf, background: bg, values, active }
}

/// 26. `GeometryNodeSDFGridBoolean` (`INTERSECT`, `UNION`, `DIFFERENCE`).
pub fn sdf_grid_boolean(a: &ScalarGrid, b: &ScalarGrid, op: &str) -> ScalarGrid {
    let (min_coord, dims) = if op == "UNION" {
        let mut lo = a.min_coord;
        let mut hi = [
            a.min_coord[0] + a.dims[0] as i32 - 1,
            a.min_coord[1] + a.dims[1] as i32 - 1,
            a.min_coord[2] + a.dims[2] as i32 - 1,
        ];
        for cz in [0, 1] {
            for cy in [0, 1] {
                for cx in [0, 1] {
                    let bi = [
                        b.min_coord[0] + cx * (b.dims[0].saturating_sub(1) as i32),
                        b.min_coord[1] + cy * (b.dims[1].saturating_sub(1) as i32),
                        b.min_coord[2] + cz * (b.dims[2].saturating_sub(1) as i32),
                    ];
                    let wp = index_to_world(b.transform, [bi[0] as f64, bi[1] as f64, bi[2] as f64]);
                    let ai = world_to_index(a.transform, wp);
                    for k in 0..3 {
                        lo[k] = lo[k].min(ai[k].floor() as i32);
                        hi[k] = hi[k].max(ai[k].ceil() as i32);
                    }
                }
            }
        }
        (
            lo,
            [
                (hi[0] - lo[0] + 1).max(1) as usize,
                (hi[1] - lo[1] + 1).max(1) as usize,
                (hi[2] - lo[2] + 1).max(1) as usize,
            ],
        )
    } else {
        (a.min_coord, a.dims)
    };
    let n = dims[0] * dims[1] * dims[2];
    let mut values = vec![a.background; n];
    let mut active = vec![false; n];
    for lz in 0..dims[2] {
        let z = min_coord[2] + lz as i32;
        for ly in 0..dims[1] {
            let y = min_coord[1] + ly as i32;
            for lx in 0..dims[0] {
                let x = min_coord[0] + lx as i32;
                let idx = lin(dims, lx, ly, lz);
                let wp = index_to_world(a.transform, [x as f64, y as f64, z as f64]);
                let va = a.get_index(x, y, z);
                let vb = sample_grid(b, wp, "TRILINEAR");
                let v = match op {
                    "INTERSECT" => va.max(vb),
                    "DIFFERENCE" => va.max(-vb),
                    _ => va.min(vb),
                };
                values[idx] = v;
                active[idx] = v.abs() < a.background.abs();
            }
        }
    }
    ScalarGrid { min_coord, dims, transform: a.transform, background: a.background, values, active }
}

/// 27. `GeometryNodeSDFGridOffset` (`node_geo_sdf_grid_offset.cc`: OpenVDB `LevelSetFilter::offset(-distance)`).
pub fn sdf_grid_offset(grid: &ScalarGrid, distance: f64) -> ScalarGrid {
    crate::w290_levelset::sdf_offset(grid, distance)
}

/// 28. `GeometryNodeSDFGridMean` (OpenVDB `LevelSetFilter::mean(width)` with `track()`).
pub fn sdf_grid_mean(grid: &ScalarGrid, width: usize, iterations: usize) -> ScalarGrid {
    crate::w290_levelset::sdf_mean(grid, width, iterations)
}

/// 29. `GeometryNodeSDFGridMedian` (OpenVDB `LevelSetFilter::median(width)` with `track()`).
pub fn sdf_grid_median(grid: &ScalarGrid, width: usize, iterations: usize) -> ScalarGrid {
    crate::w290_levelset::sdf_median(grid, width, iterations)
}

/// 30. `GeometryNodeSDFGridLaplacian` (OpenVDB `LevelSetFilter::laplacian()` with `track()`).
pub fn sdf_grid_laplacian(grid: &ScalarGrid, iterations: usize) -> ScalarGrid {
    crate::w290_levelset::sdf_laplacian(grid, iterations)
}

/// 31. `GeometryNodeSDFGridMeanCurvature` (OpenVDB `LevelSetFilter::meanCurvature()` with `track()`).
pub fn sdf_grid_mean_curvature(grid: &ScalarGrid, iterations: usize) -> ScalarGrid {
    crate::w290_levelset::sdf_mean_curvature(grid, iterations)
}

/// 32. `GeometryNodeSDFGridFillet` (OpenVDB `LevelSetFilter::fillet()` with `track()`).
pub fn sdf_grid_fillet(grid: &ScalarGrid, iterations: usize) -> ScalarGrid {
    crate::w290_levelset::sdf_fillet(grid, iterations)
}

/// 33. `GeometryNodeStoreNamedGrid`.
pub fn store_named_grid(volume: &mut NamedVolume, name: &str, grid: ScalarGrid) {
    volume.insert(name.to_string(), grid);
}

/// 34. `GeometryNodeGetNamedGrid`.
pub fn get_named_grid(volume: &mut NamedVolume, name: &str, remove: bool) -> Option<ScalarGrid> {
    if remove {
        volume.remove(name)
    } else {
        volume.get(name).cloned()
    }
}

/// Optional router invoked from `catalog::eval_blender_node`.
/// Preserves legacy Wave 77 `catalog_vol_inst.rs` tests while enabling Blender 5.2.2 LTS sockets.
pub(crate) fn route(bl_idname: &str, inputs: &BTreeMap<String, V>) -> Option<V> {
    let g_in = |k: &str| match inputs.get(k) {
        Some(V::Grid { dims, voxel_size, origin, values }) => Some(ScalarGrid {
            min_coord: [0, 0, 0],
            dims: *dims,
            transform: Mat4 {
                m: [
                    [*voxel_size, 0.0, 0.0, origin[0]],
                    [0.0, *voxel_size, 0.0, origin[1]],
                    [0.0, 0.0, *voxel_size, origin[2]],
                    [0.0, 0.0, 0.0, 1.0],
                ],
            },
            background: 0.0,
            values: values.clone(),
            active: vec![true; values.len()],
        }),
        _ => None,
    };
    let to_v = |g: ScalarGrid| V::Grid {
        dims: g.dims,
        voxel_size: voxel_spacing(g.transform)[0],
        origin: [g.transform.m[0][3], g.transform.m[1][3], g.transform.m[2][3]],
        values: g.values,
    };
    match bl_idname {
        "GeometryNodeCubeGridTopology" if inputs.contains_key("Bounds Min") => {
            let Some(V::Vec3(bmin)) = inputs.get("Bounds Min") else { return None };
            let bmax = match inputs.get("Bounds Max") { Some(V::Vec3(v)) => *v, _ => [1.0; 3] };
            let rx = match inputs.get("Resolution X") { Some(V::Int(i)) => (*i).max(1) as usize, _ => 4 };
            let ry = match inputs.get("Resolution Y") { Some(V::Int(i)) => (*i).max(1) as usize, _ => 4 };
            let rz = match inputs.get("Resolution Z") { Some(V::Int(i)) => (*i).max(1) as usize, _ => 4 };
            let topo = cube_grid_topology(*bmin, bmax, [rx, ry, rz], [0, 0, 0]).ok()?;
            let g = field_to_grid(&topo, &vec![1.0; rx * ry * rz], 0.0);
            Some(to_v(g))
        }
        "GeometryNodeSampleGrid" if inputs.contains_key("Interpolation") => {
            let g = g_in("Grid")?;
            let pos = match inputs.get("Position") { Some(V::Vec3(v)) => *v, _ => [0.0; 3] };
            let mode = match inputs.get("Interpolation") { Some(V::Text(s)) => s.as_str(), _ => "TRILINEAR" };
            Some(V::Float(sample_grid(&g, pos, mode)))
        }
        "GeometryNodeSDFGridOffset" => {
            // Legacy `CatalogValue::Grid` has no narrow-band background/active metadata;
            // shift values directly (`-distance`) while typed `sdf_grid_offset` runs OpenVDB `LevelSetFilter::offset`.
            let mut g = g_in("Grid")?;
            let dist = match inputs.get("Distance") { Some(V::Float(d)) => *d, _ => 0.1 };
            for v in &mut g.values {
                *v -= dist;
            }
            Some(to_v(g))
        }
        "GeometryNodeGridMean" | "GeometryNodeSDFGridMean" if inputs.contains_key("Width") => {
            // Legacy `CatalogValue::Grid` has no narrow-band background/active metadata;
            // typed `sdf_grid_mean` runs OpenVDB `LevelSetFilter::mean` with `track()`.
            let g = g_in("Grid")?;
            let w = match inputs.get("Width") { Some(V::Int(i)) => (*i).max(0) as usize, _ => 1 };
            let it = match inputs.get("Iterations") { Some(V::Int(i)) => (*i).max(0) as usize, _ => 1 };
            Some(to_v(grid_mean(&g, w, it)))
        }
        "GeometryNodeGridMedian" | "GeometryNodeSDFGridMedian" if inputs.contains_key("Width") => {
            // Legacy `CatalogValue::Grid` has no narrow-band background/active metadata;
            // typed `sdf_grid_median` runs OpenVDB `LevelSetFilter::median` with `track()`.
            let g = g_in("Grid")?;
            let w = match inputs.get("Width") { Some(V::Int(i)) => (*i).max(0) as usize, _ => 1 };
            let it = match inputs.get("Iterations") { Some(V::Int(i)) => (*i).max(0) as usize, _ => 1 };
            Some(to_v(grid_median(&g, w, it)))
        }
        _ => None,
    }
}

use crate::w285_grids::ScalarGrid;
use aether_math::Mat4;

fn transpose_matrix(matrix: [[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let mut transposed = [[0.0; 4]; 4];
    for row in 0..4 {
        for col in 0..4 {
            transposed[col][row] = matrix[row][col];
        }
    }
    transposed
}

impl ScalarGrid {
    /// Builds a bounded dense crop of a one-channel sparse grid.
    ///
    /// This is a bounded dense crop only: it is not topology-preserving sparse
    /// tile traversal, does not create halos, and does not guarantee arbitrary
    /// VDB parity. Both endpoints are inclusive, and `budget` limits the number
    /// of requested voxels.
    pub fn from_sparse_window(
        grid: &aether_io::vdb_dense::SparseGrid<1>,
        min: [i32; 3],
        max: [i32; 3],
        budget: usize,
    ) -> Result<Self, &'static str> {
        if grid.frustum.is_some() {
            return Err("frustum grids are not supported");
        }

        for row in &grid.index_to_world {
            for value in row {
                if !value.is_finite() {
                    return Err("nonfinite index-to-world matrix");
                }
            }
        }
        if !grid.background[0].is_finite() {
            return Err("nonfinite background");
        }

        // The sparse grid uses row vectors, so its homogeneous column is the
        // last column of index_to_world.
        if grid.index_to_world[0][3] != 0.0
            || grid.index_to_world[1][3] != 0.0
            || grid.index_to_world[2][3] != 0.0
            || grid.index_to_world[3][3] != 1.0
        {
            return Err("non-affine index-to-world matrix");
        }

        let transform = Mat4 { m: transpose_matrix(grid.index_to_world) };
        let determinant = transform.determinant_3x3();
        if !determinant.is_finite() {
            return Err("nonfinite affine determinant");
        }
        let inverse = transform.inverse_affine().ok_or("singular or ill-conditioned index-to-world matrix")?;
        if !inverse.m.iter().flatten().all(|value| value.is_finite()) {
            return Err("nonfinite inverse matrix");
        }

        let mut dims = [0usize; 3];
        for axis in 0..3 {
            let low = min[axis] as i64;
            let high = max[axis] as i64;
            if low > high {
                return Err("reversed window bounds");
            }
            let offset = high - low;
            if offset > i32::MAX as i64 {
                return Err("window offset exceeds i32");
            }
            dims[axis] = (offset + 1) as usize;
        }

        let voxel_count = dims[0]
            .checked_mul(dims[1])
            .and_then(|count| count.checked_mul(dims[2]))
            .ok_or("window voxel count overflow")?;
        if voxel_count > budget {
            return Err("window exceeds voxel budget");
        }

        let mut values = Vec::new();
        values
            .try_reserve_exact(voxel_count)
            .map_err(|_| "unable to allocate window values")?;
        let mut active = Vec::new();
        active
            .try_reserve_exact(voxel_count)
            .map_err(|_| "unable to allocate window active flags")?;

        // i64 ranges make the inclusive increments safe even at i32::MAX.
        // The loop order gives x-fastest, then y, then z linear layout.
        for z in min[2] as i64..=max[2] as i64 {
            for y in min[1] as i64..=max[1] as i64 {
                for x in min[0] as i64..=max[0] as i64 {
                    let (sample, is_active) =
                        grid.sample([x as i32, y as i32, z as i32]);
                    if !sample[0].is_finite() {
                        return Err("nonfinite sample");
                    }
                    values.push(sample[0] as f64);
                    active.push(is_active);
                }
            }
        }

        Ok(Self {
            min_coord: min,
            dims,
            transform,
            background: grid.background[0] as f64,
            values,
            active,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_io::vdb_dense::{
        read_sparse_grid, write_sparse_archive, FrustumTransform, SparseArchiveGrid,
        SparseEncoding, SparseGrid,
    };
    use aether_math::Vec3;

    fn identity_matrix() -> [[f64; 4]; 4] {
        [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]
    }

    fn test_grid() -> SparseGrid<1> {
        SparseGrid::from_background([1.0], identity_matrix()).unwrap()
    }

    fn assert_crop_matches_samples(
        grid: &SparseGrid<1>,
        min: [i32; 3],
        max: [i32; 3],
        budget: usize,
    ) -> ScalarGrid {
        let dense = ScalarGrid::from_sparse_window(grid, min, max, budget).unwrap();
        let expected_dims = [
            (max[0] as i64 - min[0] as i64 + 1) as usize,
            (max[1] as i64 - min[1] as i64 + 1) as usize,
            (max[2] as i64 - min[2] as i64 + 1) as usize,
        ];
        assert_eq!(dense.min_coord, min);
        assert_eq!(dense.dims, expected_dims);
        assert_eq!(dense.background, grid.background[0] as f64);
        let expected_len = expected_dims[0] * expected_dims[1] * expected_dims[2];
        assert_eq!(dense.values.len(), expected_len);
        assert_eq!(dense.active.len(), expected_len);

        let mut index = 0;
        for z in min[2] as i64..=max[2] as i64 {
            for y in min[1] as i64..=max[1] as i64 {
                for x in min[0] as i64..=max[0] as i64 {
                    let (value, active) =
                        grid.sample([x as i32, y as i32, z as i32]);
                    assert_eq!(dense.values[index], value[0] as f64);
                    assert_eq!(dense.active[index], active);
                    index += 1;
                }
            }
        }
        assert_eq!(index, expected_len);
        dense
    }

    fn assert_transform_matches_position_to_world(grid: &SparseGrid<1>) {
        let point = [0.25, -1.5, 2.0];
        let dense = ScalarGrid::from_sparse_window(grid, [0; 3], [0; 3], 1).unwrap();
        let expected = grid.position_to_world(point).unwrap();
        let actual = dense.transform.transform_point(Vec3::from_array(point)).to_array();
        for axis in 0..3 {
            assert!((expected[axis] - actual[axis]).abs() <= 1e-10);
        }
    }

    #[test]
    fn round_trips_all_encodings_and_dense_crops() {
        let matrix = [
            [1.0, 0.25, 0.0, 0.0],
            [-0.5, 2.0, 0.0, 0.0],
            [0.0, 0.0, 1.5, 0.0],
            [2.0, -3.0, 4.0, 1.0],
        ];
        let mut original = SparseGrid::from_background([0.25], matrix).unwrap();

        // Active background, inactive nonbackground, and a signed leaf point.
        original.set_voxel([0, 0, 0], [0.25], true).unwrap();
        original.set_voxel([1, 0, 0], [2.0], false).unwrap();
        original.set_voxel([-3, 2, -1], [-4.5], true).unwrap();
        // These tiles are disjoint from one another and from the leaf points.
        original.insert_tile([16, 0, 0], 8, [3.0], true).unwrap();
        original
            .insert_tile([16, 16, 0], 8, [-2.0], false)
            .unwrap();

        for encoding in vec![
            SparseEncoding::Raw,
            SparseEncoding::Zip,
            SparseEncoding::Active,
            SparseEncoding::ZipActive,
        ] {
            let bytes = write_sparse_archive(
                &[SparseArchiveGrid::Float("density", &original)],
                encoding,
            )
            .unwrap();
            let grid = read_sparse_grid::<1>(&bytes, "density").unwrap();

            let (value, active) = grid.sample([0, 0, 0]);
            assert_eq!(value, [0.25]);
            assert!(active);
            let (value, active) = grid.sample([1, 0, 0]);
            assert_eq!(value, [2.0]);
            assert!(!active);
            let (value, active) = grid.sample([-3, 2, -1]);
            assert_eq!(value, [-4.5]);
            assert!(active);
            let (value, _) = grid.sample([100, 100, 100]);
            assert_eq!(value, [0.25]);
            let (value, active) = grid.sample([16, 0, 0]);
            assert_eq!(value, [3.0]);
            assert!(active);
            let (value, active) = grid.sample([16, 16, 0]);
            assert_eq!(value, [-2.0]);
            assert!(!active);

            assert_crop_matches_samples(&grid, [0, 0, 0], [1, 0, 0], 2);
            assert_crop_matches_samples(&grid, [-3, 2, -1], [-3, 2, -1], 1);
            assert_crop_matches_samples(&grid, [100, 100, 100], [100, 100, 100], 1);
            assert_crop_matches_samples(&grid, [16, 0, 0], [17, 1, 1], 8);
            assert_crop_matches_samples(&grid, [16, 16, 0], [17, 17, 1], 8);
            assert_transform_matches_position_to_world(&grid);
        }
    }

    #[test]
    fn dense_layout_matches_node_getters() {
        let mut grid = test_grid();
        for z in -1..=0 {
            for y in 2..=3 {
                for x in -2..=-1 {
                    let n = (x + 2) + 2 * (y - 2) + 4 * (z + 1);
                    grid.set_voxel([x, y, z], [n as f32], n % 2 == 0).unwrap();
                }
            }
        }
        let dense = ScalarGrid::from_sparse_window(&grid, [-2, 2, -1], [-1, 3, 0], 8).unwrap();
        assert_eq!(dense.values, vec![0., 1., 2., 3., 4., 5., 6., 7.]);
        assert_eq!(dense.active, vec![true, false, true, false, true, false, true, false]);
        assert_eq!(dense.get_index(-1, 3, 0), 7.);
        assert!(!dense.is_active(-1, 3, 0));
        assert_eq!(dense.get_index(-2, 3, 0), 6.);
        assert!(dense.is_active(-2, 3, 0));
    }

    #[test]
    fn rejects_invalid_windows_and_grids() {
        let grid = test_grid();
        assert!(ScalarGrid::from_sparse_window(&grid, [0, 0, 0], [1, 0, 0], 1).is_err());
        assert!(ScalarGrid::from_sparse_window(&grid, [1, 0, 0], [0, 0, 0], 2).is_err());
        assert!(ScalarGrid::from_sparse_window(
            &grid,
            [i32::MIN, 0, 0],
            [i32::MAX, 0, 0],
            usize::MAX,
        )
        .is_err());
        assert!(ScalarGrid::from_sparse_window(
            &grid,
            [0, 0, 0],
            [i32::MAX, i32::MAX, i32::MAX],
            usize::MAX,
        )
        .is_err());

        let mut bad = test_grid();
        bad.index_to_world[0][0] = f64::NAN;
        assert!(ScalarGrid::from_sparse_window(&bad, [0, 0, 0], [0, 0, 0], 1).is_err());

        let mut bad = test_grid();
        bad.background[0] = f32::INFINITY;
        assert!(ScalarGrid::from_sparse_window(&bad, [0, 0, 0], [0, 0, 0], 1).is_err());

        let mut bad = test_grid();
        bad.index_to_world[0][3] = 1.0;
        assert!(ScalarGrid::from_sparse_window(&bad, [0, 0, 0], [0, 0, 0], 1).is_err());

        let mut bad = test_grid();
        bad.index_to_world[0][0] = 0.0;
        assert!(ScalarGrid::from_sparse_window(&bad, [0, 0, 0], [0, 0, 0], 1).is_err());

        let frustum = SparseGrid::from_frustum(
            [1.0],
            identity_matrix(),
            FrustumTransform {
                min: [-1.0; 3],
                max: [1.0; 3],
                taper: 1.0,
                depth: 1.0,
            },
        )
        .unwrap();
        assert!(ScalarGrid::from_sparse_window(&frustum, [0, 0, 0], [0, 0, 0], 1).is_err());
    }

    #[test]
    fn inclusive_i32_max_endpoint_does_not_overflow() {
        let mut grid = test_grid();
        grid.set_voxel([i32::MAX, 0, 0], [7.0], true)
            .unwrap();
        let min = [i32::MAX - 1, 0, 0];
        let max = [i32::MAX, 0, 0];
        let dense = assert_crop_matches_samples(&grid, min, max, 2);
        assert_eq!(dense.dims, [2, 1, 1]);
        assert_eq!(dense.values[1], 7.0);
        assert!(dense.active[1]);
    }
}

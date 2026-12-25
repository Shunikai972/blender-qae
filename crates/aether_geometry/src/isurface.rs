//! Uniform scalar grid isosurfaces via surface nets. One vertex per mixed cell,
//! one quad per crossing edge. Zero background for fog, positive exterior for SDF.
use crate::{Face, Mesh};

pub fn surface_nets(
    values: &[f64],
    dims: [usize; 3],
    vs: f64,
    origin: [f64; 3],
    iso: f64,
    sdf: bool,
) -> Option<Mesh> {
    let len = dims.iter().try_fold(1usize, |n, &d| n.checked_mul(d))?;
    if dims.contains(&0)
        || len != values.len()
        || len > 4_194_304
        || vs <= 0.
        || !vs.is_finite()
        || !iso.is_finite()
        || values.iter().chain(&origin).any(|x| !x.is_finite())
    {
        return None;
    }
    let extent = dims.map(|n| n + 1);
    let stride = [1, extent[0], extent[0] * extent[1]];
    // Per-cell vertex index per cube corner (8 slots), so ambiguous saddle cells with
    // disconnected positive corner components emit manifold separate vertices instead of bowties.
    let mut cell_corner_vid = vec![u32::MAX; extent.iter().product::<usize>() * 8];
    let mut points = vec![];
    let mut faces = vec![];
    let sample = |[x, y, z]: [usize; 3]| {
        if x == 0 || y == 0 || z == 0 || x > dims[0] || y > dims[1] || z > dims[2] {
            if sdf {
                -vs
            } else {
                -iso.max(0.)
            }
        } else {
            let value = values[(x - 1) + dims[0] * ((y - 1) + dims[1] * (z - 1))];
            if sdf {
                iso - value
            } else {
                value - iso
            }
        }
    };
    for z in 0..extent[2] {
        for y in 0..extent[1] {
            for x in 0..extent[0] {
                let p = [x, y, z];
                let index = x + y * stride[1] + z * stride[2];
                let cube: [f64; 8] =
                    std::array::from_fn(|k| sample([x + (k & 1), y + ((k >> 1) & 1), z + (k >> 2)]));
                if cube.iter().all(|v| (*v > 0.) == (cube[0] > 0.)) {
                    continue;
                }
                // Connected components of positive corners along the 12 cube edges.
                let mut parent = [0u8, 1, 2, 3, 4, 5, 6, 7];
                let find = |par: &mut [u8; 8], mut a: usize| -> usize {
                    while par[a] as usize != a {
                        a = par[a] as usize;
                    }
                    a
                };
                for axis in 0..3 {
                    let bit = 1 << axis;
                    for k in 0..8 {
                        if k & bit != 0 {
                            continue;
                        }
                        if cube[k] > 0. && cube[k | bit] > 0. {
                            let ra = find(&mut parent, k);
                            let rb = find(&mut parent, k | bit);
                            if ra != rb {
                                parent[rb] = ra as u8;
                            }
                        }
                    }
                }
                let mut root_vid = [u32::MAX; 8];
                let mut root_sum = [[0.0f64; 3]; 8];
                let mut root_cnt = [0.0f64; 8];
                for axis in 0..3 {
                    let bit = 1 << axis;
                    for k in 0..8 {
                        if k & bit != 0 {
                            continue;
                        }
                        let (a, b) = (cube[k], cube[k | bit]);
                        if (a > 0.) == (b > 0.) {
                            continue;
                        }
                        let pos_c = if a > 0. { k } else { k | bit };
                        let r = find(&mut parent, pos_c);
                        for j in 0..3 {
                            root_sum[r][j] += if axis == j {
                                a / (a - b)
                            } else {
                                ((k >> j) & 1) as f64
                            };
                        }
                        root_cnt[r] += 1.;
                    }
                }
                for r in 0..8 {
                    if root_cnt[r] == 0. {
                        continue;
                    }
                    if points.len() >= 500_000 {
                        return None;
                    }
                    let vid = points.len() as u32;
                    let v: [f64; 3] = std::array::from_fn(|i| {
                        origin[i] + (p[i] as f64 - 0.5 + root_sum[r][i] / root_cnt[r]) * vs
                    });
                    if v.iter().any(|a| !a.is_finite()) {
                        return None;
                    }
                    points.push(v);
                    root_vid[r] = vid;
                }
                for c in 0..8 {
                    if cube[c] > 0. {
                        let r = find(&mut parent, c);
                        cell_corner_vid[index * 8 + c] = root_vid[r];
                    }
                }
                for axis in 0..3 {
                    let bit = 1 << axis;
                    if (cube[0] > 0.) == (cube[bit] > 0.) {
                        continue;
                    }
                    let (j, k) = ((axis + 1) % 3, (axis + 2) % 3);
                    if p[j] == 0 || p[k] == 0 {
                        continue;
                    }
                    let (a, b) = (stride[j], stride[k]);
                    let pos_off = if cube[0] > 0. { 0 } else { bit };
                    let mut corners = vec![
                        cell_corner_vid[index * 8 + pos_off],
                        cell_corner_vid[(index - a) * 8 + pos_off + (1 << j)],
                        cell_corner_vid[(index - a - b) * 8 + pos_off + (1 << j) + (1 << k)],
                        cell_corner_vid[(index - b) * 8 + pos_off + (1 << k)],
                    ];
                    if cube[0] <= 0. {
                        corners.reverse();
                    }
                    if corners.contains(&u32::MAX) || faces.len() >= 500_000 {
                        return None;
                    }
                    faces.push(Face {
                        vertices: corners,
                        material_index: 0,
                        smooth: true,
                    });
                }
            }
        }
    }
    Some(Mesh::new("Isosurface", points, faces))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_voxels_preserve_gap() {
        let m = surface_nets(&[1., 0., 0., 1.], [4, 1, 1], 1., [-0.5; 3], 0.5, false).unwrap();
        assert_eq!((m.vertices.len(), m.faces.len()), (16, 12));
        assert!(m.signed_volume() > 0.);
        assert!(m.vertices.iter().all(|p| p[0] < 0.2 || p[0] > 2.8));
        assert!(surface_nets(&[], [1; 3], 1., [0.; 3], 0.5, false).is_none());
    }
}

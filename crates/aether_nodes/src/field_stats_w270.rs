//! Pure-Rust Blender 5.2.2 LTS Geometry Nodes field statistics & attribute blur ported directly from:
//! - `nodes/geometry/nodes/node_geo_blur_attribute.cc`
//! - `nodes/geometry/nodes/node_geo_field_average.cc` (`Mean`, `Median`)
//! - `nodes/geometry/nodes/node_geo_field_min_and_max.cc` (`Min`, `Max`)
//! - `nodes/geometry/nodes/node_geo_field_variance.cc` (`Standard Deviation`, `Variance`)
//! - `nodes/geometry/nodes/node_geo_accumulate_field.cc` (`Leading`, `Trailing`, `Total`)
use aether_geometry::{Mesh, TopologyGraph};
use std::collections::BTreeMap;

/// `GeometryNodeBlurAttribute` (POINT domain, float values, edge-connected neighbor average).
/// Matches Blender `blur_attribute`: each iteration mixes `val[i]` with mean of neighbors by `weight[i]`.
pub fn blur_float_attribute_point(
    mesh: &Mesh,
    values: &[f64],
    iterations: usize,
    weights: &[f64],
) -> Result<Vec<f64>, String> {
    let n = mesh.vertices.len();
    if values.len() != n || weights.len() != n {
        return Err("BlurAttribute slice length mismatch".into());
    }
    let topo = TopologyGraph::from_mesh(mesh);
    let neighbors: Vec<Vec<usize>> = (0..n)
        .map(|vi| {
            topo.vertex_to_edges[vi]
                .iter()
                .map(|&ei| {
                    let [a, b] = topo.edge_keys[ei];
                    if a as usize == vi { b as usize } else { a as usize }
                })
                .collect()
        })
        .collect();
    let mut cur = values.to_vec();
    let mut next = vec![0.0; n];
    for _ in 0..iterations {
        for vi in 0..n {
            let nbrs = &neighbors[vi];
            if nbrs.is_empty() {
                next[vi] = cur[vi];
                continue;
            }
            let w = weights[vi].clamp(0.0, 1.0);
            let sum: f64 = nbrs.iter().map(|&j| cur[j]).sum();
            // Matches `node_geo_blur_attribute.cc:249-254` (`DefaultMixer`: self weight 1.0, each neighbor weight `w`).
            let denom = 1.0 + w * nbrs.len() as f64;
            next[vi] = (cur[vi] + w * sum) / denom;
        }
        cur.copy_from_slice(&next);
    }
    Ok(cur)
}

/// `GeometryNodeFieldAverage` (`Mean`, `Median`) with arbitrary integer `Group ID`.
pub fn field_average_grouped(values: &[f64], groups: &[i32]) -> Result<(Vec<f64>, Vec<f64>), String> {
    if values.len() != groups.len() {
        return Err("FieldAverage length mismatch".into());
    }
    let mut buckets: BTreeMap<i32, Vec<f64>> = BTreeMap::new();
    for (&v, &g) in values.iter().zip(groups) {
        buckets.entry(g).or_default().push(v);
    }
    let mut stats: BTreeMap<i32, (f64, f64)> = BTreeMap::new();
    for (g, mut vals) in buckets {
        let mean = vals.iter().sum::<f64>() / vals.len() as f64;
        vals.sort_by(|a, b| a.total_cmp(b));
        let mid = vals.len() / 2;
        let median = if vals.len() % 2 == 0 {
            0.5 * (vals[mid - 1] + vals[mid])
        } else {
            vals[mid]
        };
        stats.insert(g, (mean, median));
    }
    let means = groups.iter().map(|g| stats[g].0).collect();
    let medians = groups.iter().map(|g| stats[g].1).collect();
    Ok((means, medians))
}

/// `GeometryNodeFieldMinAndMax` (`Min`, `Max`) with arbitrary integer `Group ID`.
pub fn field_min_max_grouped(values: &[f64], groups: &[i32]) -> Result<(Vec<f64>, Vec<f64>), String> {
    if values.len() != groups.len() {
        return Err("FieldMinAndMax length mismatch".into());
    }
    let mut stats: BTreeMap<i32, (f64, f64)> = BTreeMap::new();
    for (&v, &g) in values.iter().zip(groups) {
        let e = stats.entry(g).or_insert((v, v));
        e.0 = e.0.min(v);
        e.1 = e.1.max(v);
    }
    let mins = groups.iter().map(|g| stats[g].0).collect();
    let maxs = groups.iter().map(|g| stats[g].1).collect();
    Ok((mins, maxs))
}

/// `GeometryNodeFieldVariance` (`Standard Deviation`, `Variance` — population divisor `N`).
pub fn field_variance_grouped(values: &[f64], groups: &[i32]) -> Result<(Vec<f64>, Vec<f64>), String> {
    if values.len() != groups.len() {
        return Err("FieldVariance length mismatch".into());
    }
    let mut sums: BTreeMap<i32, (f64, usize)> = BTreeMap::new();
    for (&v, &g) in values.iter().zip(groups) {
        let e = sums.entry(g).or_insert((0.0, 0));
        e.0 += v;
        e.1 += 1;
    }
    let mut devs: BTreeMap<i32, f64> = BTreeMap::new();
    for (&v, &g) in values.iter().zip(groups) {
        let mean = sums[&g].0 / sums[&g].1 as f64;
        *devs.entry(g).or_insert(0.0) += (mean - v) * (mean - v);
    }
    let vars: Vec<f64> = groups.iter().map(|g| devs[g] / sums[g].1 as f64).collect();
    let stds: Vec<f64> = vars.iter().map(|v| v.sqrt()).collect();
    Ok((stds, vars))
}

/// `GeometryNodeAccumulateField` (`Leading`, `Trailing`, `Total`) with arbitrary `Group ID`.
pub fn accumulate_field_grouped(
    values: &[f64],
    groups: &[i32],
) -> Result<(Vec<f64>, Vec<f64>, Vec<f64>), String> {
    if values.len() != groups.len() {
        return Err("AccumulateField length mismatch".into());
    }
    let mut acc: BTreeMap<i32, f64> = BTreeMap::new();
    let mut leading = Vec::with_capacity(values.len());
    let mut trailing = Vec::with_capacity(values.len());
    for (&v, &g) in values.iter().zip(groups) {
        let s = acc.entry(g).or_insert(0.0);
        trailing.push(*s);
        *s += v;
        leading.push(*s);
    }
    let total = groups.iter().map(|g| acc[g]).collect();
    Ok((leading, trailing, total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_stats_grouped_exact() {
        let vals = [1.0, 3.0, 5.0, 2.0, 10.0];
        let grp = [0, 0, 0, 1, 1];
        let (mean, med) = field_average_grouped(&vals, &grp).unwrap();
        assert_eq!(mean, vec![3.0, 3.0, 3.0, 6.0, 6.0]);
        assert_eq!(med, vec![3.0, 3.0, 3.0, 6.0, 6.0]);
        let (mn, mx) = field_min_max_grouped(&vals, &grp).unwrap();
        assert_eq!(mn, vec![1.0, 1.0, 1.0, 2.0, 2.0]);
        assert_eq!(mx, vec![5.0, 5.0, 5.0, 10.0, 10.0]);
        let (sd, var) = field_variance_grouped(&vals, &grp).unwrap();
        assert!((var[0] - 8.0 / 3.0).abs() < 1e-12 && (sd[3] - 4.0).abs() < 1e-12);
        let (lead, trail, tot) = accumulate_field_grouped(&vals, &grp).unwrap();
        assert_eq!(lead, vec![1.0, 4.0, 9.0, 2.0, 12.0]);
        assert_eq!(trail, vec![0.0, 1.0, 4.0, 0.0, 2.0]);
        assert_eq!(tot, vec![9.0, 9.0, 9.0, 12.0, 12.0]);
    }
}

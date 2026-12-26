#![forbid(unsafe_code)]
//! Wave 270 differential runner for `BlurAttribute`, `FieldAverage`,
//! `FieldMinAndMax`, `FieldVariance`, and `AccumulateField` against Blender 5.2.2 LTS.
use aether_geometry::{Face, Mesh};
use aether_nodes::field_stats_w270::{
    accumulate_field_grouped, blur_float_attribute_point, field_average_grouped,
    field_min_max_grouped, field_variance_grouped,
};
use serde_json::{json, Value};

fn main() {
    let input: Value = serde_json::from_reader(std::io::stdin()).unwrap();
    let verts: Vec<[f64; 3]> = serde_json::from_value(input["verts"].clone()).unwrap();
    let faces: Vec<Vec<u32>> = serde_json::from_value(input["faces"].clone()).unwrap();
    let values: Vec<f64> = serde_json::from_value(input["values"].clone()).unwrap();
    let groups: Vec<i32> = serde_json::from_value(input["groups"].clone()).unwrap();
    let weights: Vec<f64> = serde_json::from_value(input["weights"].clone()).unwrap();

    let mesh = Mesh::new(
        "W270",
        verts,
        faces
            .into_iter()
            .map(|vs| Face { vertices: vs, material_index: 0, smooth: false })
            .collect(),
    );
    let blur = blur_float_attribute_point(&mesh, &values, 3, &weights).unwrap();
    let (mean, median) = field_average_grouped(&values, &groups).unwrap();
    let (fmin, fmax) = field_min_max_grouped(&values, &groups).unwrap();
    let (stddev, variance) = field_variance_grouped(&values, &groups).unwrap();
    let (leading, trailing, total) = accumulate_field_grouped(&values, &groups).unwrap();
    println!(
        "{}",
        json!({
            "blur_3": blur,
            "avg_mean": mean,
            "avg_median": median,
            "min_val": fmin,
            "max_val": fmax,
            "std_dev": stddev,
            "variance": variance,
            "acc_leading": leading,
            "acc_trailing": trailing,
            "acc_total": total,
        })
    );
}

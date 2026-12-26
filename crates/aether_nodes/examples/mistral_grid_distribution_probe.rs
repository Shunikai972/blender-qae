#![forbid(unsafe_code)]
//! Differential probe for the existing public `distribute_points_in_grid` kernel.
//! Reads JSON cases from stdin and emits complete raw point sets to stdout.

use aether_math::Mat4;
use aether_nodes::w285_grids::{distribute_points_in_grid, ScalarGrid};
use serde_json::{Map, Value};
use std::io::Read;

fn as_i32_3(v: &Value) -> [i32; 3] {
    let a = v.as_array().expect("ivec3 array");
    [
        a[0].as_i64().unwrap() as i32,
        a[1].as_i64().unwrap() as i32,
        a[2].as_i64().unwrap() as i32,
    ]
}

fn as_usize_3(v: &Value) -> [usize; 3] {
    let a = v.as_array().expect("uvec3 array");
    [
        a[0].as_u64().unwrap() as usize,
        a[1].as_u64().unwrap() as usize,
        a[2].as_u64().unwrap() as usize,
    ]
}

fn as_mat4(v: &Value) -> Mat4 {
    let rows = v.as_array().expect("mat4 rows");
    let mut m = [[0.0f64; 4]; 4];
    for r in 0..4 {
        let row = rows[r].as_array().unwrap();
        for c in 0..4 {
            m[r][c] = row[c].as_f64().unwrap();
        }
    }
    Mat4 { m }
}

fn parse_scalar_grid(v: &Value) -> ScalarGrid {
    let min_coord = as_i32_3(&v["min_coord"]);
    let dims = as_usize_3(&v["dims"]);
    let transform = as_mat4(&v["transform"]);
    let background = v["background"].as_f64().unwrap_or(0.0);
    let n = dims[0] * dims[1] * dims[2];
    let mut values = vec![background; n];
    let mut active = vec![false; n];

    if let Some(arr) = v.get("values").and_then(|x| x.as_array()) {
        for (i, x) in arr.iter().enumerate().take(n) {
            values[i] = x.as_f64().unwrap_or(background);
        }
    }
    if let Some(arr) = v.get("active").and_then(|x| x.as_array()) {
        for (i, x) in arr.iter().enumerate().take(n) {
            active[i] = x.as_bool().unwrap_or(false);
        }
    }
    if let Some(entries) = v.get("entries").and_then(|x| x.as_array()) {
        for e in entries {
            let x = e[0].as_i64().unwrap() as i32 - min_coord[0];
            let y = e[1].as_i64().unwrap() as i32 - min_coord[1];
            let z = e[2].as_i64().unwrap() as i32 - min_coord[2];
            if x >= 0
                && y >= 0
                && z >= 0
                && (x as usize) < dims[0]
                && (y as usize) < dims[1]
                && (z as usize) < dims[2]
            {
                let idx = (z as usize) * dims[1] * dims[0]
                    + (y as usize) * dims[0]
                    + (x as usize);
                values[idx] = e[3].as_f64().unwrap();
                active[idx] = true;
            }
        }
    }

    ScalarGrid {
        min_coord,
        dims,
        transform,
        background,
        values,
        active,
    }
}

fn points_to_json(points: &[[f64; 3]]) -> Value {
    Value::Array(
        points
            .iter()
            .map(|p| {
                Value::Array(vec![
                    Value::from(p[0]),
                    Value::from(p[1]),
                    Value::from(p[2]),
                ])
            })
            .collect(),
    )
}

fn run_case(c: &Value) -> Value {
    let grid = parse_scalar_grid(&c["grid"]);
    let density = c["density"].as_f64().unwrap_or(1.0);
    let seed = c["seed"].as_u64().unwrap_or(0);
    let threshold = c["threshold"].as_f64().unwrap_or(0.0);

    let points = distribute_points_in_grid(&grid, density, seed, threshold);
    let repeated = distribute_points_in_grid(&grid, density, seed, threshold);
    let repeat_points_equal = points == repeated;
    let mut repeat_max_abs_error: f64 = 0.0;
    if points.len() == repeated.len() {
        for (a, b) in points.iter().zip(&repeated) {
            for k in 0..3 {
                repeat_max_abs_error = repeat_max_abs_error.max((a[k] - b[k]).abs());
            }
        }
    } else {
        repeat_max_abs_error = -1.0;
    }

    let mut out = Map::new();
    out.insert("count".into(), Value::from(points.len() as u64));
    out.insert("points".into(), points_to_json(&points));
    out.insert("repeat_count".into(), Value::from(repeated.len() as u64));
    out.insert("repeat_points".into(), points_to_json(&repeated));
    out.insert("repeat_points_equal".into(), Value::from(repeat_points_equal));
    out.insert(
        "repeat_max_abs_error".into(),
        Value::from(repeat_max_abs_error),
    );
    Value::Object(out)
}

fn main() {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .expect("read stdin");
    let request: Value = serde_json::from_str(&input).expect("parse request JSON");
    let mut results = Map::new();
    for case in request["cases"]
        .as_array()
        .expect("cases array")
    {
        let id = case["id"].as_str().expect("case id").to_string();
        results.insert(id, run_case(case));
    }
    let mut root = Map::new();
    root.insert("results".into(), Value::Object(results));
    println!(
        "{}",
        serde_json::to_string(&Value::Object(root)).expect("serialize results")
    );
}

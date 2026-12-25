//! Wave 105 live Blender 5.2.2 Kelvinlet `Elastic Grab` differential check.
use aether_geometry::{Face, Mesh};
use aether_sculpt::apply_elastic_grab_kelvinlet;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("cases dir"));
    let cases: Vec<Value> = serde_json::from_str(&fs::read_to_string(dir.join("cases.json")).unwrap()).unwrap();
    let mut out = Vec::new();
    for c in cases {
        let pts: Vec<[f64; 3]> = serde_json::from_value(c["positions"].clone()).unwrap();
        let polys: Vec<Vec<u32>> = serde_json::from_value(c["polys"].clone()).unwrap();
        let mask: Vec<f32> = serde_json::from_value(c["mask"].clone()).unwrap();
        let center: [f64; 3] = serde_json::from_value(c["center"].clone()).unwrap();
        let delta: [f64; 3] = serde_json::from_value(c["delta"].clone()).unwrap();
        let radius = c["radius"].as_f64().unwrap();
        let bstrength = c["bstrength"].as_f64().unwrap();
        let nu = c["poisson"].as_f64().unwrap();
        let faces = polys.into_iter().map(|vs| Face { vertices: vs, material_index: 0, smooth: true }).collect();
        let mut m = Mesh::new("Grid", pts, faces);
        apply_elastic_grab_kelvinlet(&mut m, &mask, center, delta, radius, bstrength, nu);
        out.push(json!({ "positions": m.vertices }));
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}

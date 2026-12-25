#![forbid(unsafe_code)]
use aether_geometry::{quad_remesh, Face, Mesh, QuadOptions};
use serde::Deserialize;
use serde_json::json;
#[derive(Deserialize)]
struct Case {
    p: Vec<[f64; 3]>,
    f: Vec<Vec<u32>>,
    target: usize,
}
fn main() {
    let cases: std::collections::BTreeMap<String, Case> =
        serde_json::from_slice(&std::fs::read(std::env::args().nth(1).unwrap()).unwrap()).unwrap();
    let mut out = json!({});
    for (k, c) in cases {
        let m = Mesh::new(
            &k,
            c.p,
            c.f.into_iter()
                .map(|vertices| Face {
                    vertices,
                    material_index: 0,
                    smooth: false,
                })
                .collect(),
        );
        let r = quad_remesh(
            &m,
            QuadOptions {
                target_faces: c.target,
                ..Default::default()
            },
        )
        .unwrap();
        out[k] = json!({"p":r.vertices,"f":r.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>()});
    }
    println!("{out}");
}

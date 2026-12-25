//! Wave 100 live Blender 5.2.2 sculpt brush differential driver
//! (`Draw Sharp`, `Blob`, `Crease Sharp` — unmasked & masked).
use aether_geometry::{Face, Mesh};
use aether_sculpt::{apply_sculpt_stroke_with_hardness, BrushFalloff, SculptStrokeParams};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("cases dir"));
    let cases: Vec<Value> = serde_json::from_str(&fs::read_to_string(dir.join("cases.json")).unwrap()).unwrap();
    let mut results = Vec::new();
    for c in cases {
        let pts: Vec<[f64; 3]> = serde_json::from_value(c["positions"].clone()).unwrap();
        let polys: Vec<Vec<u32>> = serde_json::from_value(c["polys"].clone()).unwrap();
        let brush = c["brush"].as_str().unwrap();
        let center: [f64; 3] = serde_json::from_value(c["center"].clone()).unwrap();
        let diam = c["diameter"].as_f64().unwrap();
        let alpha = c["alpha"].as_f64().unwrap();
        let pinch = c["pinch_factor"].as_f64().unwrap();
        let hardness = c["hardness"].as_f64().unwrap();
        let mut mask: Vec<f32> = serde_json::from_value(c["mask"].clone()).unwrap();
        let faces = polys.into_iter().map(|vs| Face { vertices: vs, material_index: 0, smooth: true }).collect();
        let mut mesh = Mesh::new("Grid", pts, faces);
        let p = match brush {
            "Draw Sharp" => SculptStrokeParams::draw_sharp_dab(center, diam, alpha, BrushFalloff::Linear, [false; 3]),
            "Blob" => SculptStrokeParams::blob_dab(center, diam, alpha, pinch, BrushFalloff::Linear, [false; 3]),
            "Crease Sharp" => SculptStrokeParams::crease_dab(center, diam, alpha, pinch, BrushFalloff::Linear, [false; 3]),
            "Clay" => SculptStrokeParams::clay_dab(center, diam, alpha, c["plane_offset"].as_f64().unwrap_or(0.1), BrushFalloff::Linear, [false; 3]),
            other => panic!("Unknown brush {other}"),
        };
        apply_sculpt_stroke_with_hardness(&mut mesh, &mut mask, &p, hardness);
        results.push(json!({ "positions": mesh.vertices, "mask": mask }));
    }
    println!("{}", serde_json::to_string(&results).unwrap());
}

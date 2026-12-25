//! Wave 108 CLI runner for live Blender 5.2.2 LTS multi-point sculpt brush parity:
//! Pinch/Magnify, Flatten/Contrast, Scrape/Fill, Fill/Deepen, and Clay Strips.

use aether_geometry::{Face, Mesh};
use aether_sculpt::{apply_clay_strips_dab, apply_pinch_dab, apply_plane_dab, BrushFalloff};
use serde_json::{json, Value};
use std::path::Path;

fn arr3(v: &Value) -> [f64; 3] {
    [
        v[0].as_f64().unwrap(),
        v[1].as_f64().unwrap(),
        v[2].as_f64().unwrap(),
    ]
}

fn falloff_of(s: &str) -> BrushFalloff {
    match s {
        "SMOOTHER" => BrushFalloff::Smoother,
        "LIN" | "LINEAR" => BrushFalloff::Linear,
        "SHARP" => BrushFalloff::Sharp,
        "SPHERE" => BrushFalloff::Sphere,
        _ => BrushFalloff::Smooth,
    }
}

fn main() {
    let dir = std::env::args().nth(1).expect("case dir");
    let text = std::fs::read_to_string(Path::new(&dir).join("cases.json")).expect("read cases.json");
    let cases: Vec<Value> = serde_json::from_str(&text).expect("parse cases.json");
    let mut out = Vec::new();
    for c in cases {
        let positions: Vec<[f64; 3]> = serde_json::from_value(c["positions"].clone()).unwrap();
        let polys: Vec<Vec<u32>> = serde_json::from_value(c["polys"].clone()).unwrap();
        let mask: Vec<f32> = serde_json::from_value(c["mask"].clone()).unwrap();
        let faces = polys
            .into_iter()
            .map(|vs| Face { vertices: vs, material_index: 0, smooth: true })
            .collect();
        let mut mesh = Mesh::new(c["name"].as_str().unwrap_or("Grid"), positions, faces);
        let brush = c["brush"].as_str().unwrap();
        let center = arr3(&c["center"]);
        let normal = arr3(&c["normal"]);
        let radius = c["radius"].as_f64().unwrap();
        let bstrength = c["bstrength"].as_f64().unwrap();
        let falloff = falloff_of(c["falloff"].as_str().unwrap_or("SMOOTH"));
        let touched = match brush {
            "pinch" => apply_pinch_dab(&mut mesh, &mask, center, arr3(&c["grab_delta"]), normal, radius, bstrength, falloff),
            "plane" => apply_plane_dab(
                &mut mesh,
                &mask,
                center,
                normal,
                radius,
                bstrength,
                c["height"].as_f64().unwrap(),
                c["depth"].as_f64().unwrap(),
                c["offset"].as_f64().unwrap_or(0.0),
                c["flip"].as_bool().unwrap_or(false),
                falloff,
            ),
            "clay_strips" => apply_clay_strips_dab(
                &mut mesh,
                &mask,
                center,
                normal,
                arr3(&c["grab_delta"]),
                radius,
                bstrength,
                c["offset"].as_f64().unwrap_or(0.15),
                c["tip_roundness"].as_f64().unwrap_or(0.15),
                c["tip_scale_x"].as_f64().unwrap_or(1.0),
                c["plane_trim"].as_f64(),
                falloff,
            ),
            other => panic!("unknown brush {other}"),
        };
        out.push(json!({ "name": c["name"], "touched": touched, "positions": mesh.vertices }));
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}

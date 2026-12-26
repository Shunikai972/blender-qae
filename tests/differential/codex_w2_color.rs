#![forbid(unsafe_code)]
#[path = "../../crates/aether_sculpt/src/color_w2.rs"]
mod color_w2;
use color_w2::{color_stroke, ColorBrush};
use serde_json::{json, Value};

fn main() {
    let inputs:Value=serde_json::from_reader(std::io::stdin()).unwrap();
    let mut out=json!({});
    for (name,row) in inputs.as_object().unwrap(){
        let positions:Vec<[f32;3]>=serde_json::from_value(row["positions"].clone()).unwrap();
        let mask:Vec<f32>=serde_json::from_value(row["mask"].clone()).unwrap();
        let edges:Vec<[usize;2]>=serde_json::from_value(row["edges"].clone()).unwrap();
        let colors:Vec<[f32;4]>=serde_json::from_value(row["before"].clone()).unwrap();
        let alpha=row["alpha"].as_f64().unwrap() as f32;
        let steps=row["steps"].as_u64().unwrap() as usize;
        let brush=match row["kind"].as_str().unwrap(){
            "PAINT"=>ColorBrush::Paint{rgb:serde_json::from_value(row["color"].clone()).unwrap(),flow:1.},
            "BLUR"=>ColorBrush::Blur,
            "SMEAR"=>ColorBrush::SmearPinch{center:[0.;3]},
            _=>panic!("unsupported brush")
        };
        let normals=vec![[0.,0.,1.];positions.len()];
        out[name]=json!(color_stroke(&positions,&normals,&edges,&colors,&mask,brush,alpha,steps).unwrap());
    }
    println!("{}",out);
}

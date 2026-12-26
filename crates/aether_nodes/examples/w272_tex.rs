#![forbid(unsafe_code)]
//! Wave 272 Lot D example driver: evaluates all 18 legacy `TextureNode*` procedural,
//! color, math, and coordinate-transform functions on JSON stdin -> JSON stdout.

use aether_nodes::w272_tex;
use serde_json::{json, Value};
use std::io::Read;

fn v3(v: &Value) -> [f32; 3] {
    [v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32, v[2].as_f64().unwrap() as f32]
}
fn c4(v: &Value) -> [f32; 4] {
    [v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32, v[2].as_f64().unwrap() as f32, v[3].as_f64().unwrap() as f32]
}

fn main() {
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf).unwrap();
    let inp: Value = serde_json::from_str(&buf).unwrap();
    let pts: Vec<[f32; 3]> = inp["pts"].as_array().unwrap().iter().map(v3).collect();

    let col1 = [0.2f32, 0.4, 0.8, 1.0];
    let col2 = [0.9f32, 0.1, 0.3, 1.0];
    let mortar = [0.05f32, 0.05, 0.08, 1.0];
    let c_in = c4(&inp["color_a"]);
    let c_in2 = c4(&inp["color_b"]);

    let checker: Vec<[f32; 4]> = pts.iter().map(|&p| w272_tex::tex_checker(p, col1, col2, 0.5)).collect();
    let bricks: Vec<[f32; 4]> = pts
        .iter()
        .map(|&p| w272_tex::tex_bricks(p, col1, col2, mortar, 0.02, 0.0, 0.5, 0.25, 0.5, 2, 1.0, 2))
        .collect();
    let distance: Vec<f32> = pts.iter().map(|&p| w272_tex::tex_distance(p, [0.3, -0.4, 0.2])).collect();
    let invert = w272_tex::tex_invert(c_in);
    let math_ops = [
        ("ADD", 1.25f32, -0.5, 0.0),
        ("SUBTRACT", 1.25, -0.5, 0.0),
        ("MULTIPLY", 1.25, -0.5, 0.0),
        ("DIVIDE", 1.25, -0.5, 0.0),
        ("SINE", 0.7, 0.0, 0.0),
        ("COSINE", 0.7, 0.0, 0.0),
        ("POWER", 2.5, 1.3, 0.0),
        ("FLOORED_MODULO", -1.3, 0.5, 0.0),
        ("ROUND", -2.6, 0.0, 0.0),
        ("PINGPONG", 1.7, 0.6, 0.0),
        ("WRAP", 2.3, 1.5, 0.2),
        ("SMOOTH_MIN", 0.4, 0.6, 0.5),
    ];
    let math_res: Vec<f32> = math_ops
        .iter()
        .map(|&(op, a, b, c)| w272_tex::tex_math(op, a, b, c, false).unwrap())
        .collect();
    let mix_ops = ["MIX", "ADD", "MULTIPLY", "SCREEN", "DIFFERENCE", "OVERLAY"];
    let mix_res: Vec<[f32; 4]> = mix_ops
        .iter()
        .map(|&op| w272_tex::tex_mix_rgb(op, 0.4, c_in, c_in2, false))
        .collect();
    let rgb2bw = w272_tex::tex_rgb_to_bw(c_in);
    let hsv_adj = w272_tex::tex_hue_saturation(0.15, 0.8, 1.1, 0.7, c_in);
    let comb_hsv = w272_tex::tex_combine_color("HSV", [0.3, 0.6, 0.8, 0.9]).unwrap();
    let sep_hsv = w272_tex::tex_separate_color("HSV", c_in).unwrap();
    let compose = w272_tex::tex_compose(c_in[0], c_in[1], c_in[2], c_in[3]);
    let decompose = w272_tex::tex_decompose(c_in);
    let ramp: Vec<[f32; 4]> = [0.0f32, 0.25, 0.5, 0.85, 1.0]
        .iter()
        .map(|&t| w272_tex::tex_val_to_rgb(t, &[(0.0, [0.1, 0.2, 0.3, 1.0]), (1.0, [0.9, 0.7, 0.2, 0.5])]))
        .collect();
    let translate: Vec<[f32; 4]> = pts
        .iter()
        .map(|&p| w272_tex::tex_checker(w272_tex::tex_translate_co(p, [0.2, -0.1, 0.05]), col1, col2, 0.5))
        .collect();
    let scale: Vec<[f32; 4]> = pts
        .iter()
        .map(|&p| w272_tex::tex_checker(w272_tex::tex_scale_co(p, [1.7, 0.8, 1.2]), col1, col2, 0.5))
        .collect();
    let rotate: Vec<[f32; 4]> = pts
        .iter()
        .map(|&p| w272_tex::tex_checker(w272_tex::tex_rotate_co(p, 0.125, [0.0, 0.0, 1.0]), col1, col2, 0.5))
        .collect();
    let coords: Vec<[f32; 3]> = pts.iter().map(|&p| w272_tex::tex_coordinates(p)).collect();
    let val_to_nor: Vec<[f32; 3]> = pts
        .iter()
        .map(|&p| w272_tex::tex_val_to_nor(p, 0.025, |q| w272_tex::tex_distance(q, [0.3, -0.4, 0.2])))
        .collect();

    let out = json!({
        "checker": checker,
        "bricks": bricks,
        "distance": distance,
        "invert": invert,
        "math": math_res,
        "mix_rgb": mix_res,
        "rgb_to_bw": rgb2bw,
        "hue_sat": hsv_adj,
        "combine_hsv": comb_hsv,
        "separate_hsv": sep_hsv,
        "compose": compose,
        "decompose": decompose,
        "val_to_rgb": ramp,
        "translate": translate,
        "scale": scale,
        "rotate": rotate,
        "coordinates": coords,
        "val_to_nor": val_to_nor,
    });
    println!("{}", serde_json::to_string(&out).unwrap());
}

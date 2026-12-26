#![forbid(unsafe_code)]
//! Wave 278 TextureNode driver: evaluates all 18 remaining `TextureNode*` classes
//! on JSON stdin -> JSON stdout for differential verification against Blender 5.2.2 LTS.

use aether_nodes::w272_tex;
use aether_nodes::w278_tex::{self, CurvePt, CurveTable};
use serde_json::{json, Value};
use std::io::Read;

fn v3(v: &Value) -> [f32; 3] {
    [v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32, v[2].as_f64().unwrap() as f32]
}
fn c4(v: &Value) -> [f32; 4] {
    [
        v[0].as_f64().unwrap() as f32,
        v[1].as_f64().unwrap() as f32,
        v[2].as_f64().unwrap() as f32,
        v[3].as_f64().unwrap() as f32,
    ]
}

fn main() {
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf).unwrap();
    let inp: Value = serde_json::from_str(&buf).unwrap();
    let pts: Vec<[f32; 3]> = inp["pts"].as_array().unwrap().iter().map(v3).collect();
    let c1 = c4(&inp["col1"]);
    let c2 = c4(&inp["col2"]);

    // 1. TextureNodeAt (Coordinates SOCK_VECTOR -> Translate(Color) triggers `tex_input_rgba` 0.5*v + 0.5 remap)
    let at_res: Vec<[f32; 4]> = pts
        .iter()
        .map(|&p| {
            let shifted = [
                0.5 * (p[0] + 0.5) + 0.5,
                0.5 * (p[1] - 0.25) + 0.5,
                0.5 * p[2] + 0.5,
            ];
            w278_tex::tex_output_eval(w278_tex::tex_at(shifted, |q| w272_tex::tex_checker(q, c1, c2, 0.5)))
        })
        .collect();

    // 2. TextureNodeCurveRGB (identity + custom nonlinear AUTO curve on C & R)
    let id_t = CurveTable::build(
        &[CurvePt { x: 0.0, y: 0.0, is_vector: false }, CurvePt { x: 1.0, y: 1.0, is_vector: false }],
        0.0,
        1.0,
    );
    let r_t = CurveTable::build(
        &[
            CurvePt { x: 0.0, y: 0.1, is_vector: false },
            CurvePt { x: 0.5, y: 0.85, is_vector: false },
            CurvePt { x: 1.0, y: 0.95, is_vector: false },
        ],
        0.0,
        1.0,
    );
    let g_t = CurveTable::build(
        &[
            CurvePt { x: 0.0, y: 0.0, is_vector: true },
            CurvePt { x: 0.4, y: 0.2, is_vector: true },
            CurvePt { x: 1.0, y: 1.0, is_vector: true },
        ],
        0.0,
        1.0,
    );
    let c_t = CurveTable::build(
        &[
            CurvePt { x: 0.0, y: 0.0, is_vector: false },
            CurvePt { x: 0.6, y: 0.35, is_vector: false },
            CurvePt { x: 1.0, y: 1.0, is_vector: false },
        ],
        0.0,
        1.0,
    );
    let crgb_pts: Vec<[f32; 4]> = inp["curve_colors"].as_array().unwrap().iter().map(c4).collect();
    let curve_rgb: Vec<[f32; 4]> = crgb_pts
        .iter()
        .map(|&c| w278_tex::tex_output_eval(w278_tex::tex_curve_rgb(c, &[r_t.clone(), g_t.clone(), id_t.clone(), c_t.clone()], true)))
        .collect();

    // 3. TextureNodeCurveTime (Blender multitex evaluates cfra=1.0, start=1, end=250 -> fac=0.0)
    let time_t = CurveTable::build(
        &[
            CurvePt { x: 0.0, y: 0.35, is_vector: false },
            CurvePt { x: 0.5, y: 0.8, is_vector: false },
            CurvePt { x: 1.0, y: 0.9, is_vector: false },
        ],
        0.0,
        1.0,
    );
    let ct_val = w278_tex::tex_curve_time(1.0, 1, 250, &time_t);
    let curve_time = w278_tex::tex_output_eval([ct_val, ct_val, ct_val, 1.0]);

    // 4. TextureNodeOutput (verifies tin = (r+g+b)/3)
    let output_res = w278_tex::tex_output_eval([0.24, 0.51, 0.75, 0.9]);

    // 5-14. Procedural textures
    let blend: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w278_tex::tex_blend(p, 0, false, c1, c2))).collect();
    let clouds: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w278_tex::tex_clouds(p, 0.35, 2, false, 0, false, c1, c2))).collect();
    let dist_noise: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w278_tex::tex_dist_noise(p, 0.3, 1.35, 0, 0, c1, c2))).collect();
    let magic: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w278_tex::tex_magic(p, 2, 6.5))).collect();
    let marble: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w278_tex::tex_marble(p, 0.3, 7.0, 2, 0, 0, 0, false, c1, c2))).collect();
    let musgrave: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w278_tex::tex_musgrave(p, 0.4, 1.1, 2.1, 2.5, 1.0, 1.0, 0.85, 0, 0, c1, c2))).collect();
    let stucci: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w278_tex::tex_stucci(p, 0.3, 8.0, 0, 0, false, c1, c2))).collect();
    let voronoi: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w278_tex::tex_voronoi(p, 0.3, [1.0, -0.35, 0.2, 0.0], 0.9, 2.5, 0, 0, c1, c2))).collect();
    let wood: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w278_tex::tex_wood(p, 0.35, 6.0, 0, 0, 2, false, c1, c2))).collect();

    // 15. TextureNodeGroup (wrapping Checker with c1, c2)
    let group_res: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w272_tex::tex_checker(p, c1, c2, 0.5))).collect();

    // 16. TextureNodeImage (2x2 float image wrapped lookup)
    let img_px: Vec<[f32; 4]> = vec![
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        [1.0, 1.0, 0.0, 1.0],
    ];
    let img_res: Vec<[f32; 4]> = pts.iter().map(|&p| w278_tex::tex_output_eval(w278_tex::tex_image_sample(p, 2, 2, &img_px))).collect();

    // 17. TextureNodeTexture (wrapping CLOUDS datablock with default Color1=white, Color2=black)
    let tex_wrap: Vec<[f32; 4]> = pts
        .iter()
        .map(|&p| {
            let tin = w278_tex::bli_generic_turbulence(0.25, p[0], p[1], p[2], 2, false, 0);
            w278_tex::tex_output_eval(w278_tex::tex_texture_wrap([1.0, 1.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0], tin, None))
        })
        .collect();

    // 18. TextureNodeTexNoise structural check: exact discrete formula produces vals in [0, 1] and multiples of 1/27 for depth=2
    let noise_sample = w278_tex::tex_output_eval(w278_tex::tex_noise_from_rand(2, 0x7A3C_915E, c1, c2));

    let out = json!({
        "at": at_res,
        "curve_rgb": curve_rgb,
        "curve_time": curve_time,
        "output": output_res,
        "blend": blend,
        "clouds": clouds,
        "dist_noise": dist_noise,
        "magic": magic,
        "marble": marble,
        "musgrave": musgrave,
        "stucci": stucci,
        "voronoi": voronoi,
        "wood": wood,
        "group": group_res,
        "image": img_res,
        "texture_wrap": tex_wrap,
        "noise_sample": noise_sample,
    });
    println!("{}", serde_json::to_string(&out).unwrap());
}

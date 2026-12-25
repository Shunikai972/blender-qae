//! Pure-Rust `TextureNodeTree` DAG evaluator modeled on `source/blender/nodes/texture/`.
//! Evaluates procedural 2D/3D texture node graphs (`TexCoord`, `Noise`, `Voronoi`, `Checker`,
//! `Brick`, `GradientLinear`, `ColorRamp`, `MixRgb`, `Invert`, `MathAdd`, `MathMultiply`, `Output`).

use crate::{checker_3d, noise_3d, voronoi_f1_3d};
use aether_math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TextureNodeKind {
    TexCoord,
    Noise { scale: f64 },
    Voronoi { scale: f64 },
    Checker { scale: f64 },
    Brick { scale: f64, mortar_size: f64, color1: [f32; 3], color2: [f32; 3], mortar_color: [f32; 3] },
    GradientLinear,
    ColorRamp { stops: Vec<(f32, [f32; 3])> },
    MixRgb { factor: f32, a: [f32; 3], b: [f32; 3] },
    Invert,
    MathAdd { constant: f32 },
    MathMultiply { constant: f32 },
    Wave { scale: f64, distortion: f64 },
    WhiteNoise,
    BrightContrast { bright: f32, contrast: f32 },
    Gamma { gamma: f32 },
    Clamp { min: f32, max: f32 },
    MathSubtract { constant: f32 },
    MathDivide { constant: f32 },
    CombineRgb { r: f32, g: f32, b: f32 },
    SeparateRgb { channel: usize },
    HueSat { sat: f32, val: f32 },
    MapRange { from_min: f32, from_max: f32, to_min: f32, to_max: f32 },
    MathMin { constant: f32 },
    MathMax { constant: f32 },
    MathPower { exponent: f32 },
    MathAbs,
    MathSine,
    MathCosine,
    MathFloor,
    MathCeil,
    MathFract,
    RgbToBw,
    Distance,
    Rotate2D { angle_rad: f64 },
    Translate2D { offset: [f64; 2] },
    Output,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextureNode {
    pub id: String,
    pub kind: TextureNodeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextureLink {
    pub from: String,
    pub to: String,
    pub to_socket: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextureNodeTree {
    pub name: String,
    pub nodes: Vec<TextureNode>,
    pub links: Vec<TextureLink>,
}

impl TextureNodeTree {
    pub fn evaluate_at(&self, p: Vec3) -> [f32; 4] {
        let mut scalars = BTreeMap::<String, f32>::new();
        let mut colors = BTreeMap::<String, [f32; 4]>::new();
        let mut done = BTreeSet::<String>::new();
        let mut out_col = [0.0_f32, 0.0, 0.0, 1.0];

        let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| {
            let u = t.clamp(0.0, 1.0);
            [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u]
        };

        for _ in 0..self.nodes.len() {
            let mut progressed = false;
            for node in &self.nodes {
                if done.contains(&node.id) { continue; }
                let ready = self.links.iter().filter(|l| l.to == node.id).all(|l| done.contains(&l.from));
                if !ready { continue; }
                let in_scalar = |sock: &str, sc: &BTreeMap<String, f32>, col: &BTreeMap<String, [f32; 4]>| {
                    self.links
                        .iter()
                        .find(|l| l.to == node.id && l.to_socket == sock)
                        .and_then(|l| sc.get(&l.from).copied().or_else(|| col.get(&l.from).map(|c| c[0])))
                };
                let in_color = |sock: &str, sc: &BTreeMap<String, f32>, col: &BTreeMap<String, [f32; 4]>| {
                    self.links
                        .iter()
                        .find(|l| l.to == node.id && l.to_socket == sock)
                        .and_then(|l| col.get(&l.from).copied().or_else(|| sc.get(&l.from).map(|v| [*v, *v, *v, 1.0])))
                };
                match &node.kind {
                    TextureNodeKind::TexCoord => {
                        colors.insert(node.id.clone(), [p.x as f32, p.y as f32, p.z as f32, 1.0]);
                    }
                    TextureNodeKind::Noise { scale } => {
                        let v = noise_3d(p, *scale) as f32;
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v, 1.0]);
                    }
                    TextureNodeKind::Voronoi { scale } => {
                        let v = voronoi_f1_3d(p, *scale).clamp(0.0, 1.0) as f32;
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v, 1.0]);
                    }
                    TextureNodeKind::Checker { scale } => {
                        let v = checker_3d(p, *scale) as f32;
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v, 1.0]);
                    }
                    TextureNodeKind::Brick { scale, mortar_size, color1, color2, mortar_color } => {
                        let row = (p.y * scale).floor();
                        let fx = (p.x * scale + if (row as i64) & 1 == 1 { 0.5 } else { 0.0 }).rem_euclid(1.0);
                        let fy = (p.y * scale).rem_euclid(1.0);
                        let ms = mortar_size.clamp(0.0, 0.45);
                        let col = if fx < ms || fy < ms {
                            *mortar_color
                        } else if ((p.x * scale).floor() as i64 + row as i64) & 1 == 0 {
                            *color1
                        } else {
                            *color2
                        };
                        colors.insert(node.id.clone(), [col[0], col[1], col[2], 1.0]);
                    }
                    TextureNodeKind::GradientLinear => {
                        let v = p.x.clamp(0.0, 1.0) as f32;
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v, 1.0]);
                    }
                    TextureNodeKind::ColorRamp { stops } => {
                        let t = in_scalar("Fac", &scalars, &colors).unwrap_or(0.5);
                        let col = if stops.is_empty() {
                            [t, t, t]
                        } else if t <= stops[0].0 {
                            stops[0].1
                        } else {
                            let mut c = stops.last().unwrap().1;
                            for w in stops.windows(2) {
                                if t >= w[0].0 && t <= w[1].0 {
                                    c = lerp3(w[0].1, w[1].1, (t - w[0].0) / (w[1].0 - w[0].0).max(1e-6));
                                    break;
                                }
                            }
                            c
                        };
                        colors.insert(node.id.clone(), [col[0], col[1], col[2], 1.0]);
                    }
                    TextureNodeKind::MixRgb { factor, a, b } => {
                        let f = in_scalar("Factor", &scalars, &colors).unwrap_or(*factor);
                        let ca = in_color("Color1", &scalars, &colors).map(|c| [c[0], c[1], c[2]]).unwrap_or(*a);
                        let cb = in_color("Color2", &scalars, &colors).map(|c| [c[0], c[1], c[2]]).unwrap_or(*b);
                        let rgb = lerp3(ca, cb, f);
                        colors.insert(node.id.clone(), [rgb[0], rgb[1], rgb[2], 1.0]);
                    }
                    TextureNodeKind::Invert => {
                        let c = in_color("Color", &scalars, &colors).unwrap_or([0.0, 0.0, 0.0, 1.0]);
                        colors.insert(node.id.clone(), [1.0 - c[0], 1.0 - c[1], 1.0 - c[2], c[3]]);
                    }
                    TextureNodeKind::MathAdd { constant } => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        let b = in_scalar("Value2", &scalars, &colors).unwrap_or(*constant);
                        scalars.insert(node.id.clone(), a + b);
                    }
                    TextureNodeKind::MathMultiply { constant } => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(1.0);
                        let b = in_scalar("Value2", &scalars, &colors).unwrap_or(*constant);
                        scalars.insert(node.id.clone(), a * b);
                    }
                    TextureNodeKind::Wave { scale, distortion } => {
                        let n = noise_3d(p, *scale) * distortion;
                        let v = (0.5 + 0.5 * (p.x * scale * std::f64::consts::PI + n).sin()) as f32;
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v, 1.0]);
                    }
                    TextureNodeKind::WhiteNoise => {
                        let h = ((p.x * 12.9898 + p.y * 78.233 + p.z * 37.719).sin() * 43758.5453).fract().abs() as f32;
                        scalars.insert(node.id.clone(), h);
                        colors.insert(node.id.clone(), [h, h, h, 1.0]);
                    }
                    TextureNodeKind::BrightContrast { bright, contrast } => {
                        let c = in_color("Color", &scalars, &colors).unwrap_or([0.5, 0.5, 0.5, 1.0]);
                        let k = 1.0 + contrast;
                        colors.insert(node.id.clone(), [((c[0] - 0.5) * k + 0.5 + bright).max(0.0), ((c[1] - 0.5) * k + 0.5 + bright).max(0.0), ((c[2] - 0.5) * k + 0.5 + bright).max(0.0), c[3]]);
                    }
                    TextureNodeKind::Gamma { gamma } => {
                        let c = in_color("Color", &scalars, &colors).unwrap_or([0.5, 0.5, 0.5, 1.0]);
                        colors.insert(node.id.clone(), [c[0].max(0.0).powf(*gamma), c[1].max(0.0).powf(*gamma), c[2].max(0.0).powf(*gamma), c[3]]);
                    }
                    TextureNodeKind::Clamp { min, max } => {
                        let v = in_scalar("Value", &scalars, &colors).unwrap_or(0.0).clamp(*min, *max);
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v, 1.0]);
                    }
                    TextureNodeKind::MathSubtract { constant } => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        let b = in_scalar("Value2", &scalars, &colors).unwrap_or(*constant);
                        scalars.insert(node.id.clone(), a - b);
                    }
                    TextureNodeKind::MathDivide { constant } => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        let b = in_scalar("Value2", &scalars, &colors).unwrap_or(*constant);
                        scalars.insert(node.id.clone(), if b.abs() > 1e-8 { a / b } else { 0.0 });
                    }
                    TextureNodeKind::CombineRgb { r, g, b } => {
                        let cr = in_scalar("Red", &scalars, &colors).unwrap_or(*r);
                        let cg = in_scalar("Green", &scalars, &colors).unwrap_or(*g);
                        let cb = in_scalar("Blue", &scalars, &colors).unwrap_or(*b);
                        colors.insert(node.id.clone(), [cr, cg, cb, 1.0]);
                    }
                    TextureNodeKind::SeparateRgb { channel } => {
                        let c = in_color("Color", &scalars, &colors).unwrap_or([0.0, 0.0, 0.0, 1.0]);
                        let v = c[(*channel).min(2)];
                        scalars.insert(node.id.clone(), v);
                        colors.insert(node.id.clone(), [v, v, v, 1.0]);
                    }
                    TextureNodeKind::HueSat { sat, val } => {
                        let c = in_color("Color", &scalars, &colors).unwrap_or([0.5, 0.5, 0.5, 1.0]);
                        let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                        colors.insert(node.id.clone(), [((l + (c[0] - l) * sat) * val).max(0.0), ((l + (c[1] - l) * sat) * val).max(0.0), ((l + (c[2] - l) * sat) * val).max(0.0), c[3]]);
                    }
                    TextureNodeKind::MapRange { from_min, from_max, to_min, to_max } => {
                        let v = in_scalar("Value", &scalars, &colors).unwrap_or(*from_min);
                        let t = (v - from_min) / (from_max - from_min).max(1e-6);
                        let r = to_min + (to_max - to_min) * t;
                        scalars.insert(node.id.clone(), r);
                        colors.insert(node.id.clone(), [r, r, r, 1.0]);
                    }
                    TextureNodeKind::MathMin { constant } => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.min(*constant));
                    }
                    TextureNodeKind::MathMax { constant } => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.max(*constant));
                    }
                    TextureNodeKind::MathPower { exponent } => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.max(0.0).powf(*exponent));
                    }
                    TextureNodeKind::MathAbs => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.abs());
                    }
                    TextureNodeKind::MathSine => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.sin());
                    }
                    TextureNodeKind::MathCosine => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.cos());
                    }
                    TextureNodeKind::MathFloor => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.floor());
                    }
                    TextureNodeKind::MathCeil => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.ceil());
                    }
                    TextureNodeKind::MathFract => {
                        let a = in_scalar("Value", &scalars, &colors).unwrap_or(0.0);
                        scalars.insert(node.id.clone(), a.rem_euclid(1.0));
                    }
                    TextureNodeKind::RgbToBw => {
                        let c = in_color("Color", &scalars, &colors).unwrap_or([0.0, 0.0, 0.0, 1.0]);
                        let bw = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                        scalars.insert(node.id.clone(), bw);
                        colors.insert(node.id.clone(), [bw, bw, bw, c[3]]);
                    }
                    TextureNodeKind::Distance => {
                        let a = in_color("Vector1", &scalars, &colors).unwrap_or([0.0, 0.0, 0.0, 1.0]);
                        let b = in_color("Vector2", &scalars, &colors).unwrap_or([p.x as f32, p.y as f32, p.z as f32, 1.0]);
                        let d = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
                        scalars.insert(node.id.clone(), d);
                        colors.insert(node.id.clone(), [d, d, d, 1.0]);
                    }
                    TextureNodeKind::Rotate2D { angle_rad } => {
                        let c = in_color("Color", &scalars, &colors).unwrap_or([p.x as f32, p.y as f32, p.z as f32, 1.0]);
                        let (cs, sn) = (angle_rad.cos() as f32, angle_rad.sin() as f32);
                        colors.insert(node.id.clone(), [c[0] * cs - c[1] * sn, c[0] * sn + c[1] * cs, c[2], c[3]]);
                    }
                    TextureNodeKind::Translate2D { offset } => {
                        let c = in_color("Color", &scalars, &colors).unwrap_or([p.x as f32, p.y as f32, p.z as f32, 1.0]);
                        colors.insert(node.id.clone(), [c[0] + offset[0] as f32, c[1] + offset[1] as f32, c[2], c[3]]);
                    }
                    TextureNodeKind::Output => {
                        out_col = in_color("Color", &scalars, &colors).unwrap_or([0.0, 0.0, 0.0, 1.0]);
                    }
                }
                done.insert(node.id.clone());
                progressed = true;
            }
            if !progressed { break; }
        }
        out_col
    }
}

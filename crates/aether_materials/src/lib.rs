#![forbid(unsafe_code)]
//! Physically-based materials (Principled BSDF defaults matching Blender 5.2),
//! procedural textures (value/gradient noise, Voronoi F1, Checker), and color management
//! (sRGB <-> Linear, AgX-inspired tone mapping curve).

pub mod shader_curves;
pub mod shader_graph;
pub mod shader_group;
pub mod texture_graph;
pub use shader_curves::{
    bake_float_curve_table, bake_rgb_curve_table, bake_vector_curve_table,
    eval_float_ramp_lookup, eval_rgb_ramp_lookup, ShaderCurveHandle, ShaderCurvePoint,
};
pub use shader_graph::{ProceduralMaterial, ShaderLink, ShaderNode, ShaderNodeKind, ShaderNodeTree, ShaderPattern};
pub use shader_group::{
    flatten_shader_node_groups, flatten_shader_node_groups_with_defaults, ShaderGroupCall,
    ShaderGroupDef, ShaderGroupInputDefault,
};
pub use texture_graph::{TextureLink, TextureNode, TextureNodeKind, TextureNodeTree};

use aether_math::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrincipledBsdf {
    pub name: String,
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub ior: f32,
    pub alpha: f32,
    pub emission_color: [f32; 3],
    pub emission_strength: f32,
    pub subsurface_weight: f32,
    pub transmission_weight: f32,
    pub coat_weight: f32,
    pub sheen_weight: f32,
}

impl Default for PrincipledBsdf {
    fn default() -> Self {
        Self {
            name: "Material".into(),
            base_color: [0.8, 0.8, 0.8],
            metallic: 0.0,
            roughness: 0.5,
            ior: 1.5,
            alpha: 1.0,
            emission_color: [1.0, 1.0, 1.0],
            emission_strength: 0.0,
            subsurface_weight: 0.0,
            transmission_weight: 0.0,
            coat_weight: 0.0,
            sheen_weight: 0.0,
        }
    }
}

pub fn srgb_to_linear(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

pub fn linear_to_srgb(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

/// AgX-inspired compressed contrast curve (keeps highlights from harshly clipping).
pub fn tonemap_agx(rgb: [f32; 3], exposure: f32) -> [f32; 3] {
    let e = 2.0_f32.powf(exposure);
    let curve = |v: f32| -> f32 {
        let x = (v * e).max(0.0);
        // Smooth Reinhard/AgX shoulder approximation
        let num = x * (2.51 * x + 0.03);
        let den = x * (2.43 * x + 0.59) + 0.14;
        linear_to_srgb((num / den).clamp(0.0, 1.0))
    };
    [curve(rgb[0]), curve(rgb[1]), curve(rgb[2])]
}

fn hash3(x: i32, y: i32, z: i32) -> f64 {
    let mut n = (x.wrapping_mul(374761393))
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add(z.wrapping_mul(2147483647));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    let u = (n ^ (n >> 16)) as u32;
    (u as f64) / (u32::MAX as f64)
}

/// Smooth 3D value noise in `[0.0, 1.0]`.
pub fn noise_3d(p: Vec3, scale: f64) -> f64 {
    let q = p * scale;
    let ix = q.x.floor() as i32;
    let iy = q.y.floor() as i32;
    let iz = q.z.floor() as i32;
    let fx = q.x - ix as f64;
    let fy = q.y - iy as f64;
    let fz = q.z - iz as f64;
    let u = fx * fx * (3.0 - 2.0 * fx);
    let v = fy * fy * (3.0 - 2.0 * fy);
    let w = fz * fz * (3.0 - 2.0 * fz);
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let c000 = hash3(ix, iy, iz);
    let c100 = hash3(ix + 1, iy, iz);
    let c010 = hash3(ix, iy + 1, iz);
    let c110 = hash3(ix + 1, iy + 1, iz);
    let c001 = hash3(ix, iy, iz + 1);
    let c101 = hash3(ix + 1, iy, iz + 1);
    let c011 = hash3(ix, iy + 1, iz + 1);
    let c111 = hash3(ix + 1, iy + 1, iz + 1);
    lerp(
        lerp(lerp(c000, c100, u), lerp(c010, c110, u), v),
        lerp(lerp(c001, c101, u), lerp(c011, c111, u), v),
        w,
    )
}

/// 3D Voronoi F1 distance in `[0.0, ~1.73]`.
pub fn voronoi_f1_3d(p: Vec3, scale: f64) -> f64 {
    let q = p * scale;
    let ix = q.x.floor() as i32;
    let iy = q.y.floor() as i32;
    let iz = q.z.floor() as i32;
    let mut best = f64::INFINITY;
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let cx = ix + dx;
                let cy = iy + dy;
                let cz = iz + dz;
                let pt = Vec3::new(
                    cx as f64 + hash3(cx, cy, cz),
                    cy as f64 + hash3(cx + 17, cy, cz),
                    cz as f64 + hash3(cx, cy + 31, cz),
                );
                best = best.min(q.distance(pt));
            }
        }
    }
    best
}

pub fn checker_3d(p: Vec3, scale: f64) -> f64 {
    let x = (p.x * scale).floor() as i64;
    let y = (p.y * scale).floor() as i64;
    let z = (p.z * scale).floor() as i64;
    if ((x + y + z) & 1) == 0 { 1.0 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_textures_and_color_management_are_bounded() {
        let n = noise_3d(Vec3::new(1.2, 3.4, -0.5), 2.0);
        assert!((0.0..=1.0).contains(&n));
        let v = voronoi_f1_3d(Vec3::new(0.2, 0.7, 0.1), 4.0);
        assert!(v >= 0.0 && v < 2.0);
        assert_eq!(checker_3d(Vec3::new(0.1, 0.1, 0.1), 1.0), 1.0);
        let tm = tonemap_agx([2.0, 0.5, 0.0], 0.0);
        assert!(tm[0] > tm[1] && tm[1] > tm[2] && tm[0] <= 1.0);

        let pm = ProceduralMaterial {
            bsdf: PrincipledBsdf::default(),
            albedo_node: ShaderPattern::Checker { scale: 2.0, color_a: [0.0; 3], color_b: [1.0; 3] },
            roughness_scale: Some(1.0),
        };
        let ev = pm.evaluate_at(Vec3::new(0.1, 0.1, 0.1));
        assert_eq!(ev.base_color, [1.0, 1.0, 1.0]);

        let tree = ShaderNodeTree {
            name: "MetalRock".into(),
            nodes: vec![
                ShaderNode { id: "tc".into(), kind: ShaderNodeKind::TexCoordObject },
                ShaderNode { id: "mp".into(), kind: ShaderNodeKind::Mapping { offset: [0.0; 3], scale: [2.0; 3] } },
                ShaderNode { id: "ns".into(), kind: ShaderNodeKind::TexNoise { scale: 1.5 } },
                ShaderNode { id: "cr".into(), kind: ShaderNodeKind::ColorRamp { stops: vec![(0.0, [0.1, 0.1, 0.1]), (1.0, [0.9, 0.5, 0.2])] } },
                ShaderNode { id: "bsdf".into(), kind: ShaderNodeKind::PrincipledBsdf { metallic: 0.8, roughness: 0.3, emission_strength: 0.0 } },
            ],
            links: vec![
                ShaderLink { from: "tc".into(), to: "mp".into(), to_socket: "Vector".into() },
                ShaderLink { from: "mp".into(), to: "ns".into(), to_socket: "Vector".into() },
                ShaderLink { from: "ns".into(), to: "cr".into(), to_socket: "Fac".into() },
                ShaderLink { from: "cr".into(), to: "bsdf".into(), to_socket: "Base Color".into() },
                ShaderLink { from: "ns".into(), to: "bsdf".into(), to_socket: "Roughness".into() },
            ],
            output_node: Some("bsdf".into()),
        };
        let bs = tree.evaluate_at(Vec3::new(0.3, 0.4, 0.5));
        assert!((bs.metallic - 0.8).abs() < 1e-6);
        assert!(bs.base_color[0] >= 0.1 && bs.base_color[0] <= 0.9);
        assert!(bs.roughness >= 0.0 && bs.roughness <= 1.0);
    }

    #[test]
    fn texture_node_tree_evaluates_brick_and_invert() {
        let tt = TextureNodeTree {
            name: "BrickTex".into(),
            nodes: vec![
                TextureNode { id: "br".into(), kind: TextureNodeKind::Brick { scale: 2.0, mortar_size: 0.05, color1: [0.8, 0.2, 0.1], color2: [0.6, 0.15, 0.1], mortar_color: [0.9, 0.9, 0.9] } },
                TextureNode { id: "inv".into(), kind: TextureNodeKind::Invert },
                TextureNode { id: "out".into(), kind: TextureNodeKind::Output },
            ],
            links: vec![
                TextureLink { from: "br".into(), to: "inv".into(), to_socket: "Color".into() },
                TextureLink { from: "inv".into(), to: "out".into(), to_socket: "Color".into() },
            ],
        };
        let c = tt.evaluate_at(Vec3::new(0.25, 0.25, 0.0));
        assert!((c[0] - 0.2).abs() < 1e-5 && (c[1] - 0.8).abs() < 1e-5);
        let mortar = tt.evaluate_at(Vec3::new(0.01, 0.01, 0.0));
        assert!((mortar[0] - 0.1).abs() < 1e-5);
    }

    #[test]
    fn wave36_shader_24_and_texture_20_nodes_evaluate_blackbody_wave_and_gamma() {
        let st = ShaderNodeTree {
            name: "W36Shader".into(),
            nodes: vec![
                ShaderNode { id: "bb".into(), kind: ShaderNodeKind::Blackbody { temperature_k: 6500.0 } },
                ShaderNode { id: "gm".into(), kind: ShaderNodeKind::Gamma { gamma: 2.2 } },
                ShaderNode { id: "bsdf".into(), kind: ShaderNodeKind::PrincipledBsdf { metallic: 0.2, roughness: 0.4, emission_strength: 0.0 } },
            ],
            links: vec![
                ShaderLink { from: "bb".into(), to: "gm".into(), to_socket: "Color".into() },
                ShaderLink { from: "gm".into(), to: "bsdf".into(), to_socket: "Base Color".into() },
            ],
            output_node: Some("bsdf".into()),
        };
        let b = st.evaluate_at(Vec3::ZERO);
        assert!(b.base_color[0] > 0.9 && b.base_color[2] > 0.8);

        let tt = TextureNodeTree {
            name: "W36Tex".into(),
            nodes: vec![
                TextureNode { id: "wv".into(), kind: TextureNodeKind::Wave { scale: 1.0, distortion: 0.0 } },
                TextureNode { id: "cl".into(), kind: TextureNodeKind::Clamp { min: 0.2, max: 0.8 } },
                TextureNode { id: "out".into(), kind: TextureNodeKind::Output },
            ],
            links: vec![
                TextureLink { from: "wv".into(), to: "cl".into(), to_socket: "Value".into() },
                TextureLink { from: "cl".into(), to: "out".into(), to_socket: "Color".into() },
            ],
        };
        let c = tt.evaluate_at(Vec3::new(0.5, 0.0, 0.0));
        assert!((c[0] - 0.8).abs() < 1e-5);
    }
}
